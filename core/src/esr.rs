//! Pedidos de assinatura vindos de sites (EOSIO Signing Request, o protocolo dos links `esr://`
//! usados pela Anchor Link e pelo WharfKit), do lado da wallet.
//!
//! Um pedido chega de fora, então as regras são mais duras que no resto do núcleo:
//! - a revisão mostrada à pessoa sai dos bytes finais que serão assinados;
//! - toda ação precisa ser decodificada por inteiro pelo ABI do contrato, senão é recusada;
//! - só se assina para a rede escolhida e em nome da conta escolhida;
//! - ações livres de contexto, extensões e atraso (`delay_sec`) são recusados;
//! - a resposta ao site só vai para endereços https://.

use crate::abi::{display, Abi, Reader};
use crate::chain::{self, format_time, PreparedTx, SignedTx};
use crate::error::{CoreError, Result};
use crate::http;
use crate::ser::{account_name, name_to_u64, u64_to_name, Writer};
use crate::tx::{self, ActionSummary, SummaryField, TxHeader};
use base64::Engine;
use serde_json::{json, Map, Value};

const MAX_URI: usize = 64 * 1024;
const MAX_INFLATED: usize = 1024 * 1024;
const MAX_ACTIONS: usize = 64;
const ACTOR_PLACEHOLDER: u64 = 1; // "............1"
const PERMISSION_PLACEHOLDER: u64 = 2; // "............2"
/// Validade dada a um pedido sem cabeçalho: tempo para ler, autorizar e o site transmitir.
const EXPIRE_SECONDS: u32 = 300;
const IDENTITY_EXPIRE_SECONDS: i64 = 120;

const FLAG_BROADCAST: u8 = 1;
const FLAG_BACKGROUND: u8 = 2;

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::InvalidTransaction(format!("pedido do site: {}", msg.into()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Auth {
    pub actor: u64,
    pub permission: u64,
}

impl Auth {
    fn text(&self) -> String {
        format!("{}@{}", u64_to_name(self.actor), u64_to_name(self.permission))
    }
}

#[derive(Clone, Debug)]
struct RawAction {
    account: u64,
    name: u64,
    auth: Vec<Auth>,
    data: Vec<u8>,
}

#[derive(Clone, Debug)]
struct RawTx {
    header: TxHeaderRaw,
    actions: Vec<RawAction>,
}

#[derive(Clone, Copy, Debug, Default)]
struct TxHeaderRaw {
    expiration: u32,
    ref_block_num: u16,
    ref_block_prefix: u32,
    max_net_usage_words: u32,
    max_cpu_usage_ms: u8,
}

#[derive(Clone, Debug)]
enum Req {
    Actions(Vec<RawAction>),
    Transaction(RawTx),
    Identity { scope: Option<u64>, permission: Option<Auth> },
}

pub struct Request {
    version: u8,
    /// Redes aceitas pelo pedido. Vazio = qualquer rede (pedido multi-rede sem lista).
    chains: Vec<[u8; 32]>,
    req: Req,
    flags: u8,
    callback: String,
    info: Vec<(String, Vec<u8>)>,
    /// O pedido como chegou (base64url), devolvido ao site na resposta.
    payload: String,
}

fn alias_chain(alias: u8) -> Result<[u8; 32]> {
    let hex_id = match alias {
        // Tabela de greymass/eosio-signing-request, src/chain-id.ts.
        1 => "aca376f206b8fc25a6ed44dbdc66547c36c6c33e3a119ffbeaef943642f0e906", // EOS
        2 => "4667b205c6838ef70ff7988f6e8257e8be0e1284a2f59699054a018f743b1d11", // Telos
        3 => "e70aaab8997e1dfce58fbfac80cbbb8fecec7b99cf982a9444273cbc64c41473", // Jungle
        4 => "5fff1dae8dc8e2fc4d5b23b2c7665c97f9e9d8edf2b6485a86ba311c25639191", // Kylin
        5 => "73647cde120091e0a4b85bced2f3cfdb3041e266cbbe95cee59b73235a1b3b6f", // Worbli
        6 => "d5a3d18fbb3c084e3b1f3fa98c21014b5f3db536cc15d08f9f6479517c6a3d86", // BOS
        7 => "cfe6486a83bad4962f232d48003b1824ab5665c36778141034d75e57b956e422", // MEET.ONE
        8 => "b042025541e25a472bffde2d62edd457b7e70cee943412b1ea0f044f88591664", // Insights
        9 => "b912d19a6abd2b1b05611ae5be473355d64d95aeff0c09bedc8c166cd6468fe4", // BEOS
        10 => "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4", // WAX
        11 => "384da888112027f0321850a169f737c33e53b388aad48b5adace4bab97f437e0", // Proton
        12 => "21dcae42c0182200e93f954a074011f9048a7624c6fe81d3c9541a614a88bd1c", // FIO
        other => return Err(bad(format!("atalho de rede {other} não é suportado"))),
    };
    tx::parse_chain_id(hex_id)
}

/// Lê `variant_id`: devolve None para o atalho 0 (multi-rede).
fn read_chain(r: &mut Reader) -> Result<Option<[u8; 32]>> {
    match r.varuint()? {
        0 => match r.u8()? {
            0 => Ok(None),
            alias => alias_chain(alias).map(Some),
        },
        1 => Ok(Some(r.take(32)?.try_into().unwrap())),
        _ => Err(bad("identificador de rede inválido")),
    }
}

fn read_auth(r: &mut Reader) -> Result<Auth> {
    Ok(Auth { actor: r.u64()?, permission: r.u64()? })
}

fn read_action(r: &mut Reader) -> Result<RawAction> {
    let account = r.u64()?;
    let name = r.u64()?;
    let n = r.varuint()? as usize;
    if n > 16 {
        return Err(bad("autorizações demais numa ação"));
    }
    let auth = (0..n).map(|_| read_auth(r)).collect::<Result<Vec<_>>>()?;
    Ok(RawAction { account, name, auth, data: r.bytes()?.to_vec() })
}

fn read_actions(r: &mut Reader) -> Result<Vec<RawAction>> {
    let n = r.varuint()? as usize;
    if n > MAX_ACTIONS {
        return Err(bad("ações demais"));
    }
    (0..n).map(|_| read_action(r)).collect()
}

fn read_transaction(r: &mut Reader) -> Result<RawTx> {
    let header = TxHeaderRaw {
        expiration: r.u32()?,
        ref_block_num: r.u16()?,
        ref_block_prefix: r.u32()?,
        max_net_usage_words: r.varuint()?,
        max_cpu_usage_ms: r.u8()?,
    };
    if r.varuint()? != 0 {
        return Err(bad("transação com atraso (delay_sec) não é aceita"));
    }
    if r.varuint()? != 0 {
        return Err(bad("ações livres de contexto não são aceitas"));
    }
    let actions = read_actions(r)?;
    if r.varuint()? != 0 {
        return Err(bad("extensões de transação não são aceitas"));
    }
    Ok(RawTx { header, actions })
}

fn scheme_ok(scheme: &str) -> bool {
    matches!(scheme.to_ascii_lowercase().as_str(), "esr" | "web+esr" | "esr-anchor")
}

/// Decodifica um link `esr:`. Não acessa a rede.
pub fn decode(uri: &str) -> Result<Request> {
    let uri = uri.trim();
    if uri.len() > MAX_URI {
        return Err(bad("link grande demais"));
    }
    let (scheme, rest) = uri.split_once(':').ok_or_else(|| bad("não é um link de assinatura"))?;
    if !scheme_ok(scheme) {
        return Err(bad("não é um link de assinatura"));
    }
    let payload: String = rest
        .strip_prefix("//")
        .unwrap_or(rest)
        .trim_end_matches('=')
        .chars()
        .map(|c| match c {
            '+' => '-',
            '/' => '_',
            c => c,
        })
        .collect();
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.as_bytes())
        .map_err(|_| bad("link corrompido"))?;
    let (&header, rest) = bytes.split_first().ok_or_else(|| bad("link vazio"))?;
    let version = header & 0x7f;
    if version != 2 && version != 3 {
        return Err(bad("versão do protocolo não suportada"));
    }
    let body = if header & 0x80 != 0 {
        miniz_oxide::inflate::decompress_to_vec_with_limit(rest, MAX_INFLATED)
            .map_err(|_| bad("link corrompido ou grande demais"))?
    } else {
        rest.to_vec()
    };

    let mut r = Reader::new(&body);
    let single_chain = read_chain(&mut r)?;
    let req = match r.varuint()? {
        0 => Req::Actions(vec![read_action(&mut r)?]),
        1 => Req::Actions(read_actions(&mut r)?),
        2 => Req::Transaction(read_transaction(&mut r)?),
        3 => {
            let scope = if version >= 3 { Some(r.u64()?) } else { None };
            let permission = match r.u8()? {
                0 => None,
                1 => Some(read_auth(&mut r)?),
                _ => return Err(bad("identidade inválida")),
            };
            Req::Identity { scope, permission }
        }
        _ => return Err(bad("tipo de pedido desconhecido")),
    };
    let flags = r.u8()?;
    let callback = r.string()?;
    let n = r.varuint()? as usize;
    if n > 64 {
        return Err(bad("metadados demais"));
    }
    let mut info = Vec::with_capacity(n);
    for _ in 0..n {
        let key = r.string()?;
        info.push((key, r.bytes()?.to_vec()));
    }
    // O que sobra é a assinatura opcional do próprio pedido; não é usada.

    let chains = match single_chain {
        Some(id) => vec![id],
        None => {
            if version < 3 {
                return Err(bad("pedido sem rede definida"));
            }
            match info.iter().find(|(k, _)| k == "chain_ids") {
                None => vec![],
                Some((_, value)) => {
                    let mut r = Reader::new(value);
                    let n = r.varuint()? as usize;
                    if n > 64 {
                        return Err(bad("redes demais"));
                    }
                    (0..n)
                        .map(|_| read_chain(&mut r)?.ok_or_else(|| bad("lista de redes inválida")))
                        .collect::<Result<Vec<_>>>()?
                }
            }
        }
    };

    match &req {
        Req::Identity { .. } if flags & FLAG_BROADCAST != 0 => {
            return Err(bad("pedido de identidade não pode ser transmitido"))
        }
        Req::Actions(a) if a.is_empty() => return Err(bad("pedido sem ações")),
        Req::Transaction(t) if t.actions.is_empty() => return Err(bad("pedido sem ações")),
        _ => {}
    }
    Ok(Request { version, chains, req, flags, callback, info, payload })
}

impl Request {
    pub fn is_identity(&self) -> bool {
        matches!(self.req, Req::Identity { .. })
    }
    pub fn broadcast(&self) -> bool {
        self.flags & FLAG_BROADCAST != 0
    }
    fn background(&self) -> bool {
        self.flags & FLAG_BACKGROUND != 0
    }
    fn info_text(&self, key: &str) -> Option<String> {
        let (_, v) = self.info.iter().find(|(k, _)| k == key)?;
        let s = std::str::from_utf8(v).ok()?;
        (!s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control)).then(|| s.to_string())
    }
    /// Nome que o site deu a si mesmo. É só um rótulo: o site escolhe o que quiser.
    pub fn app(&self) -> String {
        if let Some(s) = self.info_text("scope") {
            return s.chars().take(64).collect();
        }
        match self.req {
            Req::Identity { scope: Some(s), .. } if s != 0 && s != u64::MAX => u64_to_name(s),
            _ => String::new(),
        }
    }
    pub fn callback_host(&self) -> String {
        callback_host(&self.callback).unwrap_or_default()
    }
    /// Primeira conta que o pedido nomeia de forma concreta (sem marcador), se houver.
    fn named_signer(&self) -> Option<Auth> {
        let concrete = |a: &Auth| a.actor != ACTOR_PLACEHOLDER && a.actor != 0;
        match &self.req {
            Req::Identity { permission, .. } => permission.filter(concrete),
            Req::Actions(actions) | Req::Transaction(RawTx { actions, .. }) => {
                // A última ação costuma ser a da pessoa; as primeiras podem ser de quem paga os recursos.
                actions.iter().rev().flat_map(|a| a.auth.iter()).find(|a| concrete(a)).copied()
            }
        }
    }
    /// Endereço para voltar ao navegador depois de assinar (só http/https).
    fn return_path(&self) -> Option<String> {
        self.info_text("return_path").filter(|u| is_web_url(u))
    }
}

fn is_web_url(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://")) && !u.contains(char::is_whitespace)
}

/// Host de um endereço https://, ou None se o endereço não for aceito para resposta.
fn callback_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let ok = !authority.is_empty()
        && authority.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    (ok && !url.contains(char::is_whitespace)).then(|| authority.to_string())
}

pub struct Resolved {
    pub packed: Vec<u8>,
    pub expiration: u32,
    pub summaries: Vec<ActionSummary>,
    pub warnings: Vec<String>,
}

fn resolve_auth(a: Auth, signer: Auth) -> Auth {
    Auth {
        actor: if a.actor == ACTOR_PLACEHOLDER { signer.actor } else { a.actor },
        // compatibilidade: o marcador de conta no lugar da permissão também vira a permissão
        permission: if a.permission == PERMISSION_PLACEHOLDER || a.permission == ACTOR_PLACEHOLDER {
            signer.permission
        } else {
            a.permission
        },
    }
}

pub(crate) fn takeover_warning(account: &str, name: &str) -> Option<String> {
    if account != "eosio" {
        return None;
    }
    if crate::english() {
        let what = match name {
            "updateauth" | "deleteauth" => "changes the keys and permissions of your account",
            "linkauth" | "unlinkauth" => "changes which permission can run each action of your account",
            "setcode" | "setabi" => "installs a contract on your account",
            _ => return None,
        };
        return Some(format!("eosio::{name} {what}. Whoever controls this controls the account. Only sign if you asked for it."));
    }
    let what = match name {
        "updateauth" | "deleteauth" => "muda as chaves e permissões da sua conta",
        "linkauth" | "unlinkauth" => "muda qual permissão pode executar cada ação da sua conta",
        "setcode" | "setabi" => "instala um contrato na sua conta",
        _ => return None,
    };
    Some(format!("eosio::{name} {what}. Quem controla isso controla a conta. Só assine se foi você que pediu."))
}

fn pack(header: &TxHeaderRaw, actions: &[RawAction]) -> Vec<u8> {
    let mut w = Writer::new();
    w.u32(header.expiration);
    w.u16(header.ref_block_num);
    w.u32(header.ref_block_prefix);
    w.varuint(header.max_net_usage_words);
    w.u8(header.max_cpu_usage_ms);
    w.varuint(0); // delay_sec
    w.varuint(0); // context_free_actions
    w.varuint(actions.len() as u32);
    for a in actions {
        w.u64(a.account);
        w.u64(a.name);
        w.varuint(a.auth.len() as u32);
        for p in &a.auth {
            w.u64(p.actor);
            w.u64(p.permission);
        }
        w.bytes(&a.data);
    }
    w.varuint(0); // transaction_extensions
    w.buf
}

/// Monta os bytes finais e a revisão. `tapos` e `abi_for` são as duas únicas idas à rede.
pub fn resolve_with(
    request: &Request,
    chain_id: &[u8; 32],
    signer: Auth,
    now: i64,
    tapos: &mut dyn FnMut() -> Result<TxHeader>,
    abi_for: &mut dyn FnMut(&str) -> Result<Abi>,
) -> Result<Resolved> {
    if !request.chains.is_empty() && !request.chains.contains(chain_id) {
        return Err(bad("este pedido é para outra rede"));
    }
    let mut warnings = Vec::new();

    if let Req::Identity { scope, permission } = &request.req {
        let wanted = permission.map(|p| resolve_auth(p, signer)).unwrap_or(signer);
        if wanted != signer {
            return Err(bad(format!("o site pede a identidade de {}, não a da conta escolhida", wanted.text())));
        }
        let mut w = Writer::new();
        if let Some(scope) = scope {
            w.u64(*scope);
        }
        w.u8(1);
        w.u64(signer.actor);
        w.u64(signer.permission);
        let expiration = if request.version >= 3 {
            u32::try_from(now + IDENTITY_EXPIRE_SECONDS).map_err(|_| bad("data fora do limite"))?
        } else {
            0
        };
        let header = TxHeaderRaw { expiration, ..Default::default() };
        let action = RawAction { account: 0, name: name_to_u64("identity")?, auth: vec![signer], data: w.buf };
        let mut fields = vec![SummaryField { name: if crate::english() { "account" } else { "conta" }.into(), value: signer.text() }];
        let app = request.app();
        if !app.is_empty() {
            fields.push(SummaryField { name: "site".into(), value: app });
        }
        return Ok(Resolved {
            packed: pack(&header, &[action]),
            expiration,
            summaries: vec![ActionSummary {
                contract: String::new(),
                action: "identity".into(),
                authorization: signer.text(),
                fields,
                irreversible: false,
            }],
            warnings,
        });
    }

    let (mut header, raw_actions) = match &request.req {
        Req::Actions(a) => (TxHeaderRaw::default(), a.clone()),
        Req::Transaction(t) => (t.header, t.actions.clone()),
        Req::Identity { .. } => unreachable!(),
    };
    if header.expiration == 0 && header.ref_block_num == 0 && header.ref_block_prefix == 0 {
        let t = tapos()?;
        header.expiration = t.expiration;
        header.ref_block_num = t.ref_block_num;
        header.ref_block_prefix = t.ref_block_prefix;
    } else if (header.expiration as i64) <= now {
        return Err(bad("o pedido já expirou; peça de novo no site"));
    }

    let mut actions = Vec::with_capacity(raw_actions.len());
    let mut summaries = Vec::with_capacity(raw_actions.len());
    let mut mine = 0;
    for raw in raw_actions {
        if raw.account == 0 || raw.name == 0 {
            return Err(bad("ação sem contrato"));
        }
        if raw.auth.is_empty() {
            return Err(bad("ação sem autorização"));
        }
        let account = u64_to_name(raw.account);
        let name = u64_to_name(raw.name);
        let auth: Vec<Auth> = raw.auth.iter().map(|a| resolve_auth(*a, signer)).collect();
        for a in &auth {
            if *a == signer {
                mine += 1;
            } else if a.actor == signer.actor {
                return Err(bad(format!("o site pede a permissão {}, não a escolhida", a.text())));
            } else {
                let w = if crate::english() {
                    format!("{account}::{name} also requires the signature of {}. Lastro signs only for your account.", a.text())
                } else {
                    format!("{account}::{name} também exige a assinatura de {}. O Lastro assina só pela sua conta.", a.text())
                };
                if !warnings.contains(&w) {
                    warnings.push(w);
                }
            }
        }

        // Troca os marcadores dentro dos dados (só em campos do tipo name) e decodifica o resultado.
        let abi = abi_for(&account)?;
        let (_, name_offsets) = abi.decode_action(&name, &raw.data)?;
        let mut data = raw.data;
        for off in name_offsets {
            let slot: &mut [u8] = &mut data[off..off + 8];
            let replacement = match u64::from_le_bytes((&*slot).try_into().unwrap()) {
                ACTOR_PLACEHOLDER => signer.actor,
                PERMISSION_PLACEHOLDER => signer.permission,
                _ => continue,
            };
            slot.copy_from_slice(&replacement.to_le_bytes());
        }
        let (decoded, _) = abi.decode_action(&name, &data)?;
        let fields = decoded
            .as_object()
            .map(|o| o.iter().map(|(k, v)| SummaryField { name: k.clone(), value: display(v) }).collect())
            .unwrap_or_default();

        if let Some(w) = takeover_warning(&account, &name) {
            warnings.insert(0, w);
        }
        summaries.push(ActionSummary {
            irreversible: account == "atomicassets" && name == "burnasset",
            contract: account,
            action: name,
            authorization: auth.iter().map(Auth::text).collect::<Vec<_>>().join(", "),
            fields,
        });
        actions.push(RawAction { account: raw.account, name: raw.name, auth, data });
    }
    if mine == 0 {
        return Err(bad("nenhuma ação deste pedido é da conta escolhida"));
    }
    Ok(Resolved { packed: pack(&header, &actions), expiration: header.expiration, summaries, warnings })
}

// ---------- API usada pelo app ----------

#[derive(Debug, Clone, uniffi::Record)]
pub struct EsrInfo {
    pub is_identity: bool,
    /// Redes aceitas (chain id em hex). Vazio = o site aceita qualquer rede.
    pub chain_ids: Vec<String>,
    pub broadcast: bool,
    pub callback_host: String,
    pub app: String,
    /// Conta e permissão que o pedido nomeia ("" se o site deixou a escolha para a wallet).
    pub actor: String,
    pub permission: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EsrResolved {
    pub prepared: PreparedTx,
    pub is_identity: bool,
    pub broadcast: bool,
    pub callback_host: String,
    pub app: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EsrOutcome {
    /// A resposta foi entregue ao site em segundo plano.
    pub delivered: bool,
    /// Endereço https que o site pediu para abrir com a resposta.
    pub open_url: Option<String>,
    /// Endereço para voltar ao navegador.
    pub return_path: Option<String>,
}

pub fn inspect(uri: &str) -> Result<EsrInfo> {
    let r = decode(uri)?;
    let named = r.named_signer();
    let permission = named.filter(|a| a.permission != PERMISSION_PLACEHOLDER && a.permission != ACTOR_PLACEHOLDER);
    Ok(EsrInfo {
        actor: named.map(|a| u64_to_name(a.actor)).unwrap_or_default(),
        permission: permission.map(|a| u64_to_name(a.permission)).unwrap_or_default(),
        is_identity: r.is_identity(),
        chain_ids: r.chains.iter().map(hex::encode).collect(),
        broadcast: r.broadcast(),
        callback_host: r.callback_host(),
        app: r.app(),
    })
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn resolve(uri: &str, endpoint: &str, chain_id: &str, actor: &str, permission: &str) -> Result<EsrResolved> {
    let request = decode(uri)?;
    let id = tx::parse_chain_id(chain_id)?;
    let signer = Auth { actor: account_name(actor)?, permission: account_name(permission)? };

    let mut info = None;
    if !request.is_identity() {
        let i = chain::get_info(endpoint)?;
        if !i.chain_id.eq_ignore_ascii_case(chain_id) {
            return Err(CoreError::ChainMismatch { expected: chain_id.to_string(), got: i.chain_id });
        }
        info = Some(i);
    }
    let mut abis: std::collections::HashMap<String, Value> = Default::default();
    let resolved = resolve_with(
        &request,
        &id,
        signer,
        now(),
        &mut || chain::header_from_info(info.as_ref().expect("só pedidos de transação usam TAPoS"), EXPIRE_SECONDS),
        &mut |account| {
            if !abis.contains_key(account) {
                abis.insert(account.to_string(), chain::get_abi_json(endpoint, account)?);
            }
            Abi::from_json(&abis[account])
        },
    )?;
    Ok(EsrResolved {
        prepared: PreparedTx {
            chain_id: chain_id.to_lowercase(),
            tx_id: tx::transaction_id(&resolved.packed),
            packed_hex: hex::encode(&resolved.packed),
            expiration: format_time(resolved.expiration as i64),
            actions: resolved.summaries,
        },
        is_identity: request.is_identity(),
        broadcast: request.broadcast(),
        callback_host: request.callback_host(),
        app: request.app(),
        warnings: resolved.warnings,
    })
}

fn template(url: &str, payload: &Map<String, Value>) -> String {
    let mut out = String::with_capacity(url.len());
    let mut rest = url;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end)
                if end > 0 && after[..end].chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) =>
            {
                out.push_str(&rest[..start]);
                out.push_str(payload.get(&after[..end]).and_then(Value::as_str).unwrap_or(""));
                rest = &after[end + 2..];
            }
            _ => {
                out.push_str(&rest[..start + 2]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// O que a wallet devolve ao site depois de assinar.
pub fn callback_payload(request: &Request, signed: &SignedTx, actor: &str, permission: &str) -> Result<Map<String, Value>> {
    let packed = hex::decode(&signed.packed_hex).map_err(|_| bad("transação inválida"))?;
    let mut r = Reader::new(&packed);
    let (expiration, rbn, rid) = (r.u32()?, r.u16()?, r.u32()?);
    let sig = signed.signatures.first().ok_or_else(|| bad("transação sem assinatura"))?;
    let mut p = Map::new();
    p.insert("sig".into(), json!(sig));
    p.insert("tx".into(), json!(tx::transaction_id(&packed)));
    p.insert("rbn".into(), json!(rbn.to_string()));
    p.insert("rid".into(), json!(rid.to_string()));
    p.insert("ex".into(), json!(format_time(expiration as i64)));
    p.insert("req".into(), json!(format!("esr://{}", request.payload)));
    p.insert("sa".into(), json!(actor));
    p.insert("sp".into(), json!(permission));
    p.insert("cid".into(), json!(signed.chain_id.to_lowercase()));
    Ok(p)
}

/// Entrega a resposta ao site. Só fala com endereços https://.
pub fn complete(uri: &str, signed: &SignedTx, actor: &str, permission: &str) -> Result<EsrOutcome> {
    let request = decode(uri)?;
    let payload = callback_payload(&request, signed, actor, permission)?;
    let mut outcome = EsrOutcome { delivered: false, open_url: None, return_path: request.return_path() };
    if request.callback.is_empty() {
        return Ok(outcome);
    }
    let url = template(&request.callback, &payload);
    // O destino tem de ser https:// e o mesmo host mostrado na revisão (nada de host montado por modelo).
    let host = callback_host(&url);
    if host.is_none() || host != callback_host(&request.callback) {
        return Err(bad("o endereço de resposta do site não é um https:// válido; a resposta não foi enviada"));
    }
    if request.background() {
        http::post_callback(&url, &Value::Object(payload))?;
        outcome.delivered = true;
    } else {
        outcome.open_url = Some(url);
    }
    Ok(outcome)
}

/// Avisa o site de que a pessoa recusou. Falhas aqui não importam.
pub fn reject(uri: &str) {
    if let Ok(request) = decode(uri) {
        if request.background() && callback_host(&request.callback).is_some() && !request.callback.contains("{{") {
            let _ = http::post_callback(&request.callback, &json!({ "rejected": "Pedido recusado na wallet" }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys;

    const EOS: &str = "aca376f206b8fc25a6ed44dbdc66547c36c6c33e3a119ffbeaef943642f0e906";
    const WAX: &str = "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4";

    fn n(s: &str) -> u64 {
        name_to_u64(s).unwrap()
    }
    fn auth(a: &str, p: &str) -> Auth {
        Auth { actor: n(a), permission: n(p) }
    }
    fn token_abi() -> Abi {
        Abi::from_json(&json!({
            "structs": [{"name": "transfer", "base": "", "fields": [
                {"name": "from", "type": "name"}, {"name": "to", "type": "name"},
                {"name": "quantity", "type": "asset"}, {"name": "memo", "type": "string"}]},
              {"name": "voteproducer", "base": "", "fields": [
                {"name": "voter", "type": "name"}, {"name": "proxy", "type": "name"}, {"name": "producers", "type": "name[]"}]},
              {"name": "updateauth", "base": "", "fields": [{"name": "account", "type": "name"}]}],
            "actions": [{"name": "transfer", "type": "transfer"}, {"name": "voteproducer", "type": "voteproducer"},
                        {"name": "updateauth", "type": "updateauth"}]
        }))
        .unwrap()
    }
    fn header() -> TxHeader {
        TxHeader { expiration: 1_600_000_000, ref_block_num: 1234, ref_block_prefix: 56789 }
    }
    fn run(uri: &str, chain: &str, signer: Auth, now: i64) -> Result<Resolved> {
        let request = decode(uri)?;
        resolve_with(&request, &tx::parse_chain_id(chain).unwrap(), signer, now, &mut || Ok(header()), &mut |_| Ok(token_abi()))
    }
    /// Monta um link a partir de bytes crus (sem compressão).
    fn link(version: u8, body: &[u8]) -> String {
        let mut v = vec![version];
        v.extend_from_slice(body);
        format!("esr://{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v))
    }
    fn transfer_action(w: &mut Writer, actor: u64, perm: u64, from: u64) {
        w.u64(n("eosio.token"));
        w.u64(n("transfer"));
        w.varuint(1);
        w.u64(actor);
        w.u64(perm);
        let mut d = Writer::new();
        d.u64(from);
        d.u64(n("bob"));
        d.i64(10000);
        d.u64(0x0000_0000_534f_4504); // 4,EOS
        d.string("oi");
        w.bytes(&d.buf);
    }
    fn tx_link(f: impl FnOnce(&mut Writer)) -> String {
        let mut w = Writer::new();
        w.varuint(0);
        w.u8(1); // EOS
        f(&mut w);
        w.u8(0); // flags
        w.string("");
        w.varuint(0);
        link(2, &w.buf)
    }

    // Vetores do repositório greymass/eosio-signing-request (test/request.ts e README).
    const V1: &str = "esr://gmNgZGBY1mTC_MoglIGBIVzX5uxZRqAQGMBoExgDAjRi4fwAVz93ICUckpGYl12skJZfpFCSkaqQllmcwczAAAA";
    const V2: &str = "esr://AgABAwACJWh0dHBzOi8vY2guYW5jaG9yLmxpbmsvMTIzNC00NTY3LTg5MDAA";
    const V3: &str = "esr://g2NgZP4PBQxMwhklJQXFVvr6qRWJuQU5qXrJ-bkMAA";
    const V4: &str = "esr://gmNgZGBY1mTC_MoglIGBIVzX5uxZRqAQGDBBaUWYAARoxMIkGAJDIyAM9YySkoJiK3391IrE3IKcVL3k_Fz7kgrb6uqSitpataQ8ICspr7aWAQA";
    const V5: &str = "esr://AwAAAwAAAAAAAChdAAAVbXlhcHA6Ly9sb2dpbj17e2NpZH19AQljaGFpbl9pZHMFAgABAAo";
    const V6: &str = "esr://gmNgZGBY1mTC_MoglIGBIVzX5uxZRqAQGMBoExgDAjRi4fwAVz93ICUckpGYl12skJZfpFCSkaqQllmcwQxREVOsEcsgX-9-jqsy1EhNQM_GM_FkQMIziUU1VU4PsmOn_3r5hUMumeN3PXvdSuWMm1o9u6-FmCwtPvR0haqt12fNKtlWzTuiNwA";
    const V7: &str = "esr://gmNgZGRkAIFXBqEFopc6760yugsVYWBggtKCMIEFRnclpF9eTWUACgAA";

    #[test]
    fn decodes_official_transfer_with_placeholders() {
        for uri in [V1, V6, &V1.replace("esr://", "esr:"), &V1.replace("esr://", "esr-anchor:")] {
            let r = decode(uri).unwrap();
            assert_eq!(r.version, 2);
            assert_eq!(hex::encode(r.chains[0]), EOS);
            assert_eq!(r.flags, 3);
            assert_eq!(r.callback, "");
            let Req::Actions(a) = &r.req else { panic!() };
            assert_eq!(u64_to_name(a[0].account), "eosio.token");
            assert_eq!(u64_to_name(a[0].name), "transfer");
            assert_eq!(a[0].auth, vec![Auth { actor: 1, permission: 1 }]);
            assert_eq!(
                hex::encode(&a[0].data),
                "0100000000000000000000000000285d01000000000000000050454e47000000135468616e6b7320666f72207468652066697368"
            );
        }
        // resolvido: os marcadores viram a conta que assina, na autorização e nos dados
        let res = run(V1, EOS, auth("alice", "active"), 0).unwrap();
        assert_eq!(res.summaries[0].authorization, "alice@active");
        let f = &res.summaries[0].fields;
        assert_eq!((f[0].value.as_str(), f[1].value.as_str()), ("alice", "foo"));
        assert_eq!(f[2].value, "1 PENG");
        assert_eq!(f[3].value, "Thanks for the fish");
        assert!(res.warnings.is_empty());
        // outra rede: recusado
        assert!(run(V1, WAX, auth("alice", "active"), 0).is_err());
    }

    #[test]
    fn decodes_official_action_list() {
        let r = decode(V7).unwrap();
        assert_eq!(inspect(V7).unwrap().actor, "");
        assert_eq!((r.flags, r.broadcast()), (1, true));
        let Req::Actions(a) = &r.req else { panic!() };
        assert_eq!(a.len(), 1);
        assert_eq!((u64_to_name(a[0].account), u64_to_name(a[0].name)), ("eosio".into(), "voteproducer".into()));
        assert_eq!(a[0].auth, vec![Auth { actor: 1, permission: 2 }]);
        assert_eq!(hex::encode(&a[0].data), "0100000000000000a032dd181be9d56500");
        let res = run(V7, EOS, auth("alice", "owner"), 0).unwrap();
        assert_eq!(res.summaries[0].authorization, "alice@owner");
        assert_eq!(res.summaries[0].fields[0].value, "alice");
    }

    #[test]
    fn identity_v2_matches_official_resolution() {
        let r = decode(V2).unwrap();
        assert!(r.is_identity() && r.background() && !r.broadcast());
        assert_eq!(r.callback, "https://ch.anchor.link/1234-4567-8900");
        assert_eq!(r.callback_host(), "ch.anchor.link");
        let res = run(V2, EOS, auth("foo", "bar"), 1_700_000_000).unwrap();
        assert_eq!(res.expiration, 0);
        // cabeçalho zerado, 1 ação "identity" com dados 01 foo bar
        let mut expected = vec![0u8; 13];
        expected.extend_from_slice(&[0, 1]);
        expected.extend_from_slice(&[0; 8]);
        expected.extend_from_slice(&n("identity").to_le_bytes());
        expected.push(1);
        expected.extend_from_slice(&n("foo").to_le_bytes());
        expected.extend_from_slice(&n("bar").to_le_bytes());
        expected.push(17);
        expected.push(1);
        expected.extend_from_slice(&n("foo").to_le_bytes());
        expected.extend_from_slice(&n("bar").to_le_bytes());
        expected.push(0);
        assert_eq!(hex::encode(&res.packed), hex::encode(&expected));
    }

    #[test]
    fn identity_v3_matches_official_signing_digest() {
        let expiration = chain::parse_time("2020-07-10T08:40:20").unwrap();
        let res = run(V3, EOS, auth("foo", "active"), expiration - IDENTITY_EXPIRE_SECONDS).unwrap();
        let digest = tx::signing_digest(&tx::parse_chain_id(EOS).unwrap(), &res.packed);
        assert_eq!(hex::encode(digest), "70d1fd5bda1998135ed44cbf26bd1cc2ed976219b2b6913ac13f41d4dd013307");
    }

    #[test]
    fn multichain_identity_matches_official_callback() {
        let request = decode(V5).unwrap();
        assert_eq!(request.chains.iter().map(hex::encode).collect::<Vec<_>>(), vec![EOS.to_string(), WAX.to_string()]);
        let expiration = chain::parse_time("2020-07-10T08:40:20").unwrap();
        let res = run(V5, WAX, auth("foo", "active"), expiration - IDENTITY_EXPIRE_SECONDS).unwrap();
        assert_eq!(tx::transaction_id(&res.packed), "b8e921a7b68d7309847e633d74963f25eb5a7d0b15b1aceb143723c234686a8d");

        // a assinatura publicada no teste oficial recupera a chave do teste sobre o NOSSO digest
        let key = keys::PrivateKey::parse("PVT_K1_2wFL8Ne8JoGrxz6GdnfB7d4yhUYpqNgubHeKUC64qT3XE6Ro84").unwrap();
        let digest = tx::signing_digest(&tx::parse_chain_id(WAX).unwrap(), &res.packed);
        let official = "SIG_K1_K4nkCupUx3hDXSHq4rhGPpDMPPPjJyvmF3M6j7ppYUzkR3L93endwnxf3YhJSG4SSvxxU1ytD8hj39kukTeYxjwy5H3XNJ";
        assert_eq!(keys::recover(official, &digest).unwrap(), key.public());

        let signed = SignedTx {
            chain_id: WAX.into(),
            packed_hex: hex::encode(&res.packed),
            tx_id: tx::transaction_id(&res.packed),
            signatures: vec![keys::signature_to_string(&key.sign_digest(&digest).unwrap())],
        };
        let p = callback_payload(&request, &signed, "foo", "active").unwrap();
        let get = |k: &str| p[k].as_str().unwrap().to_string();
        assert_eq!(get("tx"), "b8e921a7b68d7309847e633d74963f25eb5a7d0b15b1aceb143723c234686a8d");
        assert_eq!((get("rbn"), get("rid"), get("ex")), ("0".into(), "0".into(), "2020-07-10T08:40:20".into()));
        assert_eq!((get("sa"), get("sp"), get("cid")), ("foo".into(), "active".into(), WAX.into()));
        assert_eq!(get("req"), V5);
        assert_eq!(keys::recover(&get("sig"), &digest).unwrap(), key.public());
        assert_eq!(template(&request.callback, &p), format!("myapp://login={WAX}"));
        // endereço de resposta que não é https não é aceito
        assert!(callback_host(&template(&request.callback, &p)).is_none());
        // outra rede fora da lista
        assert!(run(V5, "4667b205c6838ef70ff7988f6e8257e8be0e1284a2f59699054a018f743b1d11", auth("foo", "active"), 0).is_err());
    }

    #[test]
    fn templated_callback_matches_official_transaction_id() {
        let request = decode(V4).unwrap();
        let mut tapos = || {
            Ok(TxHeader {
                expiration: chain::parse_time("2018-02-15T00:00:00").unwrap() as u32,
                ref_block_num: 1234,
                ref_block_prefix: 56789,
            })
        };
        let res = resolve_with(&request, &tx::parse_chain_id(EOS).unwrap(), auth("foo", "bar"), 0, &mut tapos, &mut |_| Ok(token_abi())).unwrap();
        let signed = SignedTx {
            chain_id: EOS.into(),
            packed_hex: hex::encode(&res.packed),
            tx_id: String::new(),
            signatures: vec!["SIG_K1_x".into()],
        };
        let mut p = callback_payload(&request, &signed, "foo", "bar").unwrap();
        p.insert("bn".into(), json!("1234"));
        assert_eq!(
            template(&request.callback, &p),
            "https://example.com?tx=6aff5c203810ff6b40469fe20318856354889ff037f4cf5b89a157514a43e825&bn=1234"
        );
    }

    #[test]
    fn refuses_requests_for_someone_else() {
        // autorização concreta de outra conta, sem nada da conta escolhida
        let other = tx_link(|w| {
            w.varuint(0);
            transfer_action(w, n("carol"), n("active"), n("carol"));
        });
        assert!(run(&other, EOS, auth("alice", "active"), 0).is_err());
        let named = inspect(&other).unwrap();
        assert_eq!((named.actor.as_str(), named.permission.as_str()), ("carol", "active"));
        assert!(run(&other, EOS, auth("carol", "active"), 0).is_ok());
        // mesma conta, outra permissão
        assert!(run(&other, EOS, auth("carol", "owner"), 0).is_err());
        // cosigner: uma ação de outra conta + uma minha -> aceito com aviso
        let cosigned = tx_link(|w| {
            w.varuint(1);
            w.varuint(2);
            transfer_action(w, n("payer"), n("cosign"), n("payer"));
            transfer_action(w, 1, 2, 1);
        });
        assert_eq!(inspect(&cosigned).unwrap().actor, "payer"); // só há um nome concreto no pedido
        let res = run(&cosigned, EOS, auth("alice", "active"), 0).unwrap();
        assert_eq!(res.warnings.len(), 1);
        assert!(res.warnings[0].contains("payer@cosign"));
        assert_eq!(res.summaries[1].fields[0].value, "alice");
        // identidade pedida para outra conta
        let mut w = Writer::new();
        w.varuint(0);
        w.u8(1);
        w.varuint(3);
        w.u8(1);
        w.u64(n("carol"));
        w.u64(n("active"));
        w.u8(2);
        w.string("https://x.example/cb");
        w.varuint(0);
        assert!(run(&link(2, &w.buf), EOS, auth("alice", "active"), 0).is_err());
    }

    fn full_tx(expiration: u32, delay: u32, cfa: u32, ext: u32) -> String {
        tx_link(|w| {
            w.varuint(2);
            w.u32(expiration);
            w.u16(7);
            w.u32(9);
            w.varuint(0);
            w.u8(0);
            w.varuint(delay);
            w.varuint(cfa);
            w.varuint(1);
            transfer_action(w, 1, 2, 1);
            w.varuint(ext);
        })
    }

    #[test]
    fn full_transactions_and_policy() {
        // cabeçalho preenchido pelo site é mantido como está
        let res = run(&full_tx(2_000_000_000, 0, 0, 0), EOS, auth("alice", "active"), 1_900_000_000).unwrap();
        assert_eq!(&res.packed[..10], &[0x00, 0x94, 0x35, 0x77, 7, 0, 9, 0, 0, 0]);
        // expirado
        assert!(run(&full_tx(2_000_000_000, 0, 0, 0), EOS, auth("alice", "active"), 2_000_000_001).is_err());
        // atraso, ações livres de contexto e extensões são recusados
        assert!(decode(&full_tx(2_000_000_000, 5, 0, 0)).is_err());
        assert!(decode(&full_tx(2_000_000_000, 0, 1, 0)).is_err());
        assert!(decode(&full_tx(2_000_000_000, 0, 0, 1)).is_err());
        // expiração zero com referência de bloco preenchida não é "cabeçalho zerado": conta como expirado
        assert!(run(&full_tx(0, 0, 0, 0), EOS, auth("alice", "active"), 0).is_err());
    }

    #[test]
    fn warns_on_account_takeover_and_refuses_unreadable_data() {
        let takeover = tx_link(|w| {
            w.varuint(0);
            w.u64(n("eosio"));
            w.u64(n("updateauth"));
            w.varuint(1);
            w.u64(1);
            w.u64(2);
            w.bytes(&1u64.to_le_bytes());
        });
        let res = run(&takeover, EOS, auth("alice", "active"), 0).unwrap();
        assert!(res.warnings[0].contains("updateauth"));
        // dados que o ABI não lê por inteiro
        let junk = tx_link(|w| {
            w.varuint(0);
            w.u64(n("eosio"));
            w.u64(n("updateauth"));
            w.varuint(1);
            w.u64(1);
            w.u64(2);
            w.bytes(&[1, 2, 3]);
        });
        assert!(run(&junk, EOS, auth("alice", "active"), 0).is_err());
        // ação que o contrato não declara
        let unknown = tx_link(|w| {
            w.varuint(0);
            w.u64(n("eosio"));
            w.u64(n("mystery"));
            w.varuint(1);
            w.u64(1);
            w.u64(2);
            w.bytes(&[]);
        });
        assert!(run(&unknown, EOS, auth("alice", "active"), 0).is_err());
    }

    #[test]
    fn refuses_bad_links() {
        for uri in ["", "esr://", "https://example.com", "anchor://link", "esr://AQAB", "esr://!!!!", "esr://gmNg"] {
            assert!(decode(uri).is_err(), "{uri}");
        }
        assert!(decode(&format!("esr://{}", "A".repeat(MAX_URI))).is_err());
        // identidade com transmissão
        let mut w = Writer::new();
        w.varuint(0);
        w.u8(1);
        w.varuint(3);
        w.u8(0);
        w.u8(1);
        w.string("");
        w.varuint(0);
        assert!(decode(&link(2, &w.buf)).is_err());
    }

    #[test]
    fn callback_hosts() {
        assert_eq!(callback_host("https://cb.anchor.link/abc").as_deref(), Some("cb.anchor.link"));
        for bad in ["http://cb.anchor.link/x", "http://localhost:8080/x", "https://user@evil.com/x", "https:///x", "myapp://x", "https://a b/x"] {
            assert!(callback_host(bad).is_none(), "{bad}");
        }
        let mut p = Map::new();
        p.insert("tx".into(), json!("abc"));
        assert_eq!(template("https://x/{{tx}}/{{nope}}/{{BAD}}/{{", &p), "https://x/abc//{{BAD}}/{{");
    }
}
