//! Propostas multisig do contrato `eosio.msig` (ver design/multisig.md).
//!
//! Regras:
//! - o que a pessoa revisa é a transação interna, decodificada ação por ação pelo ABI de cada contrato,
//!   a partir dos mesmos bytes cujo hash vai no `approve`; o que não decodifica é recusado;
//! - o hash da proposta é sha256 dos bytes de `packed_transaction` como estão na tabela;
//! - a avaliação do limiar é uma prévia (um nível de recursão, sem chaves nem esperas): quem decide é a rede.

use crate::abi::{display, Abi, Reader};
use crate::chain::{self, format_time, parse_time, ChainInfo, PreparedTx};
use crate::error::{CoreError, Result};
use crate::esr::takeover_warning;
use crate::http::{int, post, text};
use crate::ser::{account_name, name_to_u64, u64_to_name, Writer};
use crate::tx::{self, Action, ActionRequest, ActionSummary, SummaryField};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const CONTRACT: &str = "eosio.msig";
/// Validade da transação interna escolhida pela pessoa.
pub const MIN_EXPIRE: u32 = 3600;
pub const MAX_EXPIRE: u32 = 30 * 86400;
pub const DEFAULT_EXPIRE: u32 = 7 * 86400;
/// Validade da transação externa (a que leva propose/approve/...).
const OUTER_EXPIRE: u32 = 120;
const MAX_ROWS: usize = 500;
const EOSIO_CODE: &str = "eosio.code";

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::InvalidTransaction(format!("multisig: {}", msg.into()))
}

// ---------- tipos ----------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Level {
    pub actor: u64,
    pub permission: u64,
}

impl Level {
    pub fn new(actor: &str, permission: &str) -> Result<Level> {
        Ok(Level { actor: account_name(actor)?, permission: account_name(permission)? })
    }
    pub fn text(&self) -> String {
        format!("{}@{}", u64_to_name(self.actor), u64_to_name(self.permission))
    }
    fn from_json(v: &Value) -> Result<Level> {
        Level::new(&text(&v["actor"]), &text(&v["permission"]))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Authority {
    pub threshold: u32,
    pub keys: Vec<(String, u32)>,
    pub accounts: Vec<(Level, u32)>,
    pub waits: Vec<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub struct Perm {
    pub name: u64,
    pub parent: u64,
    pub auth: Authority,
}

pub fn parse_permissions(account: &Value) -> Result<Vec<Perm>> {
    let mut out = Vec::new();
    for p in account["permissions"].as_array().cloned().unwrap_or_default() {
        let a = &p["required_auth"];
        let list = |k: &str| a[k].as_array().cloned().unwrap_or_default();
        let parent = text(&p["parent"]);
        out.push(Perm {
            name: account_name(&text(&p["perm_name"]))?,
            parent: if parent.is_empty() { 0 } else { account_name(&parent)? },
            auth: Authority {
                threshold: int(&a["threshold"]) as u32,
                keys: list("keys").iter().map(|k| (text(&k["key"]), int(&k["weight"]) as u32)).collect(),
                accounts: list("accounts")
                    .iter()
                    .map(|x| Ok((Level::from_json(&x["permission"])?, int(&x["weight"]) as u32)))
                    .collect::<Result<_>>()?,
                waits: list("waits").iter().map(|w| (int(&w["wait_sec"]) as u32, int(&w["weight"]) as u32)).collect(),
            },
        });
    }
    Ok(out)
}

/// Permissões de uma conta, com cache. Nos testes vem de dados fixos; no app, de `get_account`.
pub struct Lookup<'a> {
    fetch: Box<dyn FnMut(u64) -> Result<Vec<Perm>> + 'a>,
    cache: HashMap<u64, Vec<Perm>>,
}

impl<'a> Lookup<'a> {
    pub fn new(fetch: impl FnMut(u64) -> Result<Vec<Perm>> + 'a) -> Self {
        Lookup { fetch: Box::new(fetch), cache: HashMap::new() }
    }
    fn perms(&mut self, actor: u64) -> Result<&Vec<Perm>> {
        if !self.cache.contains_key(&actor) {
            let p = (self.fetch)(actor)?;
            self.cache.insert(actor, p);
        }
        Ok(&self.cache[&actor])
    }
    fn authority(&mut self, level: Level) -> Result<Authority> {
        self.perms(level.actor)?
            .iter()
            .find(|p| p.name == level.permission)
            .map(|p| p.auth.clone())
            .ok_or_else(|| bad(format!("a permissão {} não existe", level.text())))
    }
    /// `level` ou uma permissão-mãe dela (owner satisfaz active) está entre as aprovações?
    fn approved_directly(&mut self, level: Level, provided: &[Level]) -> Result<bool> {
        let perms = self.perms(level.actor)?;
        let mut current = level.permission;
        for _ in 0..16 {
            if provided.contains(&Level { actor: level.actor, permission: current }) {
                return Ok(true);
            }
            match perms.iter().find(|p| p.name == current) {
                Some(p) if p.parent != 0 => current = p.parent,
                _ => break,
            }
        }
        Ok(false)
    }
}

// ---------- transação interna ----------

#[derive(Clone, Debug)]
pub struct RawAct {
    pub account: u64,
    pub name: u64,
    pub auth: Vec<Level>,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct InnerTx {
    pub expiration: u32,
    pub ref_block_num: u16,
    pub ref_block_prefix: u32,
    pub delay_sec: u32,
    pub context_free_actions: usize,
    pub actions: Vec<RawAct>,
    pub extensions: usize,
}

fn read_actions(r: &mut Reader) -> Result<Vec<RawAct>> {
    let n = r.varuint()? as usize;
    if n > r.remaining() {
        return Err(bad("lista de ações maior que os dados"));
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let account = r.u64()?;
        let name = r.u64()?;
        let na = r.varuint()? as usize;
        if na > r.remaining() {
            return Err(bad("lista de autorizações maior que os dados"));
        }
        let mut auth = Vec::with_capacity(na);
        for _ in 0..na {
            auth.push(Level { actor: r.u64()?, permission: r.u64()? });
        }
        out.push(RawAct { account, name, auth, data: r.bytes()?.to_vec() });
    }
    Ok(out)
}

/// Lê uma transação empacotada. Sobras de bytes são erro.
pub fn parse_transaction(bytes: &[u8]) -> Result<InnerTx> {
    let mut r = Reader::new(bytes);
    let expiration = r.u32()?;
    let ref_block_num = r.u16()?;
    let ref_block_prefix = r.u32()?;
    r.varuint()?; // max_net_usage_words
    r.u8()?; // max_cpu_usage_ms
    let delay_sec = r.varuint()?;
    let cfa = read_actions(&mut r)?;
    let actions = read_actions(&mut r)?;
    let ne = r.varuint()? as usize;
    for _ in 0..ne {
        r.u16()?;
        r.bytes()?;
    }
    if r.remaining() != 0 {
        return Err(bad("sobraram bytes depois da transação"));
    }
    Ok(InnerTx {
        expiration,
        ref_block_num,
        ref_block_prefix,
        delay_sec,
        context_free_actions: cfa.len(),
        actions,
        extensions: ne,
    })
}

/// sha256 dos bytes da transação: o `proposal_hash` do `approve` (e também o id da transação).
pub fn proposal_hash(packed: &[u8]) -> String {
    tx::transaction_id(packed)
}

pub struct Decoded {
    pub summaries: Vec<ActionSummary>,
    pub warnings: Vec<String>,
}

fn push_unique(list: &mut Vec<String>, w: String) {
    if !list.contains(&w) {
        list.push(w);
    }
}

/// Decodifica a transação interna para a revisão. Qualquer ação ilegível recusa tudo.
pub fn decode_inner(inner: &InnerTx, abi_for: &mut dyn FnMut(&str) -> Result<Abi>) -> Result<Decoded> {
    if inner.context_free_actions > 0 {
        return Err(bad("a proposta tem ações livres de contexto; o Lastro não aprova isso"));
    }
    if inner.extensions > 0 {
        return Err(bad("a proposta tem extensões de transação; o Lastro não aprova isso"));
    }
    if inner.actions.is_empty() {
        return Err(bad("a proposta não tem ações"));
    }
    let mut warnings = Vec::new();
    if inner.delay_sec > 0 {
        warnings.push(if crate::english() {
            format!(
                "The inner transaction has a delay of {} s: once executed, it only takes effect after that time.",
                inner.delay_sec
            )
        } else {
            format!(
                "A transação interna tem atraso de {} s: depois de executada, ela só acontece depois desse tempo.",
                inner.delay_sec
            )
        });
    }
    let mut summaries = Vec::new();
    for a in &inner.actions {
        if a.auth.is_empty() {
            return Err(bad("ação interna sem autorização"));
        }
        let account = u64_to_name(a.account);
        let name = u64_to_name(a.name);
        let abi = abi_for(&account)?;
        let (decoded, _) = abi.decode_action(&name, &a.data)?;
        let fields = decoded
            .as_object()
            .map(|o| o.iter().map(|(k, v)| SummaryField { name: k.clone(), value: display(v) }).collect())
            .unwrap_or_default();
        if let Some(w) = takeover_warning(&account, &name) {
            warnings.insert(0, w);
        }
        if account == CONTRACT || account == "eosio.wrap" {
            push_unique(
                &mut warnings,
                if crate::english() {
                    format!("{account}::{name} inside the proposal acts on another proposal or transaction that is not shown on this screen.")
                } else {
                    format!("{account}::{name} dentro da proposta age sobre outra proposta ou transação que não aparece nesta tela.")
                },
            );
        }
        summaries.push(ActionSummary {
            irreversible: account == "atomicassets" && name == "burnasset",
            contract: account,
            action: name,
            authorization: a.auth.iter().map(Level::text).collect::<Vec<_>>().join(", "),
            fields,
        });
    }
    Ok(Decoded { summaries, warnings })
}

// ---------- ações do eosio.msig ----------

fn level(w: &mut Writer, l: Level) {
    w.u64(l.actor);
    w.u64(l.permission);
}

/// `propose(proposer, proposal_name, requested, trx)`: `trx` vai inteiro, sem prefixo de tamanho.
pub fn pack_propose(proposer: u64, name: u64, requested: &[Level], trx: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    w.u64(proposer);
    w.u64(name);
    w.varuint(requested.len() as u32);
    for l in requested {
        level(&mut w, *l);
    }
    w.buf.extend_from_slice(trx);
    w.buf
}

/// `approve(proposer, proposal_name, level, proposal_hash$)`: o hash é extensão binária (32 bytes, sem marcador).
pub fn pack_approve(proposer: u64, name: u64, l: Level, hash: Option<&[u8; 32]>) -> Vec<u8> {
    let mut w = Writer::new();
    w.u64(proposer);
    w.u64(name);
    level(&mut w, l);
    if let Some(h) = hash {
        w.buf.extend_from_slice(h);
    }
    w.buf
}

pub fn pack_unapprove(proposer: u64, name: u64, l: Level) -> Vec<u8> {
    pack_approve(proposer, name, l, None)
}

/// `cancel(proposer, proposal_name, canceler)` e `exec(proposer, proposal_name, executer)` têm o mesmo formato.
pub fn pack_three_names(proposer: u64, name: u64, who: u64) -> Vec<u8> {
    let mut w = Writer::new();
    w.u64(proposer);
    w.u64(name);
    w.u64(who);
    w.buf
}

// ---------- avaliação do limiar ----------

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigEntry {
    /// "conta@permissão" ou a chave pública.
    pub label: String,
    pub weight: u32,
    pub approved: bool,
    /// Por que a entrada não conta, ou como foi satisfeita ("" se nada a dizer).
    pub note: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigAuthStatus {
    pub authority: String,
    pub threshold: u32,
    pub approved_weight: u32,
    pub satisfied: bool,
    pub entries: Vec<MsigEntry>,
}

/// Uma entrada de conta está satisfeita? `depth` 1 = entrada da autoridade principal; desce até 2.
fn entry_satisfied(level: Level, provided: &[Level], lookup: &mut Lookup, depth: usize) -> Result<bool> {
    if u64_to_name(level.permission) == EOSIO_CODE {
        return Ok(false);
    }
    if lookup.approved_directly(level, provided)? {
        return Ok(true);
    }
    if depth >= 2 {
        return Ok(false);
    }
    let auth = lookup.authority(level)?;
    let mut weight = 0u32;
    for (l, w) in &auth.accounts {
        if entry_satisfied(*l, provided, lookup, depth + 1)? {
            weight = weight.saturating_add(*w);
        }
    }
    Ok(auth.threshold > 0 && weight >= auth.threshold)
}

fn tr(en: &str, pt: &str) -> String {
    (if crate::english() { en } else { pt }).to_string()
}

pub fn evaluate(target: Level, provided: &[Level], lookup: &mut Lookup) -> Result<MsigAuthStatus> {
    let mut entries = Vec::new();
    let mut approved_weight = 0u32;
    if lookup.approved_directly(target, provided)? {
        // a própria permissão (ou a mãe dela) aprovou
        let auth = lookup.authority(target)?;
        return Ok(MsigAuthStatus {
            authority: target.text(),
            threshold: auth.threshold,
            approved_weight: auth.threshold,
            satisfied: true,
            entries: vec![MsigEntry { label: target.text(), weight: auth.threshold, approved: true, note: tr("approved directly", "aprovou direto") }],
        });
    }
    let auth = lookup.authority(target)?;
    for (l, w) in &auth.accounts {
        let label = l.text();
        if u64_to_name(l.permission) == EOSIO_CODE {
            entries.push(MsigEntry { label, weight: *w, approved: false, note: tr("contract: does not approve", "contrato: não aprova") });
            continue;
        }
        let direct = lookup.approved_directly(*l, provided)?;
        let ok = direct || entry_satisfied(*l, provided, lookup, 1)?;
        if ok {
            approved_weight = approved_weight.saturating_add(*w);
        }
        let note = if ok && !direct { tr("through the accounts that control it", "pelas contas que a controlam") } else { String::new() };
        entries.push(MsigEntry { label, weight: *w, approved: ok, note });
    }
    for (k, w) in &auth.keys {
        entries.push(MsigEntry { label: k.clone(), weight: *w, approved: false, note: tr("key: does not count in multisig", "chave: não conta em multisig") });
    }
    for (s, w) in &auth.waits {
        entries.push(MsigEntry { label: if crate::english() { format!("wait of {s} s") } else { format!("espera de {s} s") }, weight: *w, approved: false, note: tr("not supported", "não suportado") });
    }
    Ok(MsigAuthStatus {
        authority: target.text(),
        threshold: auth.threshold,
        approved_weight,
        satisfied: auth.threshold > 0 && approved_weight >= auth.threshold,
        entries,
    })
}

// ---------- aprovações pedidas para uma nova proposta ----------

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigPlan {
    pub authority: String,
    pub threshold: u32,
    /// Maior peso de uma única chave: se alcança o limiar, quem tem essa chave assina sozinho.
    pub key_weight: u32,
    /// Peso que as contas pedidas podem alcançar.
    pub reachable_weight: u32,
    pub requested: Vec<String>,
    pub can_propose: bool,
    pub notes: Vec<String>,
}

pub fn max_key_weight(auth: &Authority) -> u32 {
    auth.keys.iter().map(|(_, w)| *w).max().unwrap_or(0)
}

/// Validade escolhida para a transação interna.
pub fn check_expire(seconds: u32) -> Result<()> {
    if !(MIN_EXPIRE..=MAX_EXPIRE).contains(&seconds) {
        return Err(bad("a validade da proposta vai de 1 hora a 30 dias"));
    }
    Ok(())
}

pub fn plan(target: Level, lookup: &mut Lookup) -> Result<(MsigPlan, Vec<Level>)> {
    let auth = lookup.authority(target)?;
    let mut requested: Vec<Level> = Vec::new();
    let mut notes = Vec::new();
    let mut reachable = 0u32;
    let add = |list: &mut Vec<Level>, l: Level| {
        if !list.contains(&l) {
            list.push(l);
        }
    };
    for (l, w) in &auth.accounts {
        if u64_to_name(l.permission) == EOSIO_CODE {
            notes.push(if crate::english() {
                format!("{} is a contract permission and does not approve proposals.", l.text())
            } else {
                format!("{} é permissão de contrato e não aprova propostas.", l.text())
            });
            continue;
        }
        let sub = lookup.authority(*l)?;
        if !sub.keys.is_empty() {
            add(&mut requested, *l);
            reachable = reachable.saturating_add(*w);
            continue;
        }
        let children: Vec<Level> =
            sub.accounts.iter().map(|(c, _)| *c).filter(|c| u64_to_name(c.permission) != EOSIO_CODE).collect();
        if children.is_empty() {
            notes.push(if crate::english() {
                format!("{} has no keys and no accounts that can approve.", l.text())
            } else {
                format!("{} não tem chaves nem contas que possam aprovar.", l.text())
            });
            continue;
        }
        let controllers = children.iter().map(Level::text).collect::<Vec<_>>().join(", ");
        notes.push(if crate::english() {
            format!(
                "{} has no keys: the request goes to whoever controls it ({}). Lastro does not go deeper than this level.",
                l.text(),
                controllers
            )
        } else {
            format!(
                "{} não tem chaves: o pedido vai para quem a controla ({}). O Lastro não desce mais que esse nível.",
                l.text(),
                controllers
            )
        });
        for c in children {
            add(&mut requested, c);
        }
        reachable = reachable.saturating_add(*w);
    }
    let key_weight = max_key_weight(&auth);
    if !auth.keys.is_empty() {
        notes.push(if crate::english() {
            format!("The keys of {} do not count: in eosio.msig only accounts approve.", target.text())
        } else {
            format!("As chaves de {} não contam: no eosio.msig só contas aprovam.", target.text())
        });
    }
    if !auth.waits.is_empty() {
        notes.push(if crate::english() {
            "The waits of this permission do not count: the proposal has no delay.".into()
        } else {
            "As esperas (waits) da permissão não contam: a proposta não tem atraso.".into()
        });
    }
    let can = auth.threshold > 0 && reachable >= auth.threshold && !requested.is_empty();
    if !can {
        notes.push(if crate::english() {
            format!(
                "With accounts alone the threshold {} cannot be reached (maximum {reachable}). Multisig through eosio.msig cannot satisfy this permission.",
                auth.threshold
            )
        } else {
            format!(
                "Só com contas o limiar {} não é alcançado (máximo {reachable}). Multisig pelo eosio.msig não resolve esta permissão.",
                auth.threshold
            )
        });
    }
    Ok((
        MsigPlan {
            authority: target.text(),
            threshold: auth.threshold,
            key_weight,
            reachable_weight: reachable,
            requested: requested.iter().map(Level::text).collect(),
            can_propose: can,
            notes,
        },
        requested,
    ))
}

// ---------- tabelas ----------

pub struct ProposalRow {
    pub name: u64,
    pub packed: Vec<u8>,
    /// `Some(None)`: proposta nova ainda sem aprovações suficientes; `None`: proposta antiga.
    pub earliest_exec_time: Option<Option<String>>,
}

pub fn parse_proposal_row(v: &Value) -> Result<ProposalRow> {
    let packed = hex::decode(text(&v["packed_transaction"]))
        .map_err(|_| bad("packed_transaction não é hexadecimal"))?;
    let earliest = match v.get("earliest_exec_time") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(other) => Some(Some(other.to_string())),
    };
    Ok(ProposalRow { name: account_name(&text(&v["proposal_name"]))?, packed, earliest_exec_time: earliest })
}

pub struct ApprovalsRow {
    pub name: u64,
    pub requested: Vec<(Level, String)>,
    pub provided: Vec<(Level, String)>,
}

/// Linha de `approvals2` (com hora) ou da tabela antiga `approvals` (sem hora).
pub fn parse_approvals_row(v: &Value) -> Result<ApprovalsRow> {
    let list = |k: &str| -> Result<Vec<(Level, String)>> {
        v[k].as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|a| {
                if a.get("level").is_some() {
                    Ok((Level::from_json(&a["level"])?, text(&a["time"])))
                } else {
                    Ok((Level::from_json(a)?, String::new()))
                }
            })
            .collect()
    };
    Ok(ApprovalsRow {
        name: account_name(&text(&v["proposal_name"]))?,
        requested: list("requested_approvals")?,
        provided: list("provided_approvals")?,
    })
}

/// "2024-01-02T03:04:05.500" -> milissegundos.
fn time_ms(s: &str) -> Option<i64> {
    let secs = parse_time(s).ok()?;
    let frac = s.get(20..).map(|f| format!("{:0<3}", &f[..f.len().min(3)])).unwrap_or_default();
    Some(secs * 1000 + frac.parse::<i64>().unwrap_or(0))
}

/// Aprovações que ainda contam: as dadas depois do último `invalidate` da conta.
pub fn filter_invalidated(provided: &[(Level, String)], invalidations: &HashMap<u64, String>) -> Vec<Level> {
    provided
        .iter()
        .filter(|(l, time)| match invalidations.get(&l.actor) {
            None => true,
            Some(inv) => match (time_ms(time), time_ms(inv)) {
                (Some(t), Some(i)) => i < t,
                _ => false,
            },
        })
        .map(|(l, _)| *l)
        .collect()
}

fn rows(endpoint: &str, table: &str, scope: u64, bounds: Option<u64>, lower: Option<String>) -> Result<(Vec<Value>, Option<String>)> {
    // Escopo e limites vão como número: nomes só de dígitos seriam lidos como número pelo nó.
    let mut body = json!({
        "code": CONTRACT, "table": table, "scope": scope.to_string(), "json": true, "limit": 100,
    });
    if let Some(b) = bounds {
        body["lower_bound"] = json!(b.to_string());
        body["upper_bound"] = json!(b.to_string());
    } else if let Some(l) = lower {
        body["lower_bound"] = json!(l);
    }
    let v = post(endpoint, "/v1/chain/get_table_rows", &body)?;
    let list = v["rows"].as_array().cloned().unwrap_or_default();
    let next = if v["more"].as_bool() == Some(true) || v["more"].as_str().is_some_and(|s| !s.is_empty()) {
        let k = text(&v["next_key"]);
        (!k.is_empty()).then_some(k)
    } else {
        None
    };
    Ok((list, next))
}

fn all_rows(endpoint: &str, table: &str, scope: u64) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    let mut next = None;
    loop {
        let (r, n) = rows(endpoint, table, scope, None, next)?;
        out.extend(r);
        if n.is_none() || out.len() >= MAX_ROWS {
            break;
        }
        next = n;
    }
    Ok(out)
}

fn approvals_of(endpoint: &str, proposer: u64, name: u64) -> Result<Option<ApprovalsRow>> {
    for table in ["approvals2", "approvals"] {
        if let Some(r) = rows(endpoint, table, proposer, Some(name), None)?.0.first() {
            return Ok(Some(parse_approvals_row(r)?));
        }
    }
    Ok(None)
}

fn invalidations(endpoint: &str, actors: &[u64]) -> Result<HashMap<u64, String>> {
    let mut out = HashMap::new();
    let scope = name_to_u64(CONTRACT)?;
    for a in actors {
        if let Some(r) = rows(endpoint, "invals", scope, Some(*a), None)?.0.first() {
            out.insert(*a, text(&r["last_invalidation_time"]));
        }
    }
    Ok(out)
}

fn fetch_perms(endpoint: &str) -> impl FnMut(u64) -> Result<Vec<Perm>> + '_ {
    move |actor| {
        let v = post(endpoint, "/v1/chain/get_account", &json!({ "account_name": u64_to_name(actor) }))?;
        parse_permissions(&v)
    }
}

// ---------- API para o app ----------

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigProposalRow {
    pub proposer: String,
    pub proposal_name: String,
    pub proposal_hash: String,
    pub expiration: String,
    pub expired: bool,
    pub requested: u32,
    pub provided: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigApproval {
    pub level: String,
    pub time: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigProposal {
    pub proposer: String,
    pub proposal_name: String,
    pub proposal_hash: String,
    /// A transação interna como revisão: `tx_id` é o próprio hash da proposta.
    pub inner: PreparedTx,
    /// `false` quando alguma ação interna não pôde ser lida: aí só dá para cancelar ou retirar a aprovação.
    pub decoded: bool,
    pub warnings: Vec<String>,
    pub requested: Vec<MsigApproval>,
    pub provided: Vec<MsigApproval>,
    /// Aprovações dadas que não contam mais (`invalidate`).
    pub invalidated: Vec<String>,
    pub auth: Vec<MsigAuthStatus>,
    pub expired: bool,
    pub executable: bool,
    pub earliest_exec_time: Option<String>,
    pub delay_sec: u32,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum MsigOp {
    Approve { proposer: String, proposal_name: String, proposal_hash: String },
    Unapprove { proposer: String, proposal_name: String },
    Exec { proposer: String, proposal_name: String, proposal_hash: String },
    Cancel { proposer: String, proposal_name: String },
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum MsigInnerAction {
    Typed { request: ActionRequest },
    /// Ação crua: os dados (hex) precisam decodificar por inteiro pelo ABI do contrato.
    Raw { contract: String, action: String, data_hex: String },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MsigPrepared {
    /// A transação externa a assinar (propose/approve/unapprove/exec/cancel).
    pub prepared: PreparedTx,
    /// A transação interna da proposta, decodificada dos bytes cujo hash vale.
    pub inner: PreparedTx,
    pub warnings: Vec<String>,
    /// Hash que vai dentro do `approve` (lido dos bytes montados) ou o da proposta nos outros casos.
    pub proposal_hash: String,
}

pub fn list(endpoint: &str, proposer: &str) -> Result<Vec<MsigProposalRow>> {
    let p = account_name(proposer)?;
    let now = parse_time(&chain::get_info(endpoint)?.head_block_time)?;
    let mut approvals: HashMap<u64, ApprovalsRow> = HashMap::new();
    for table in ["approvals", "approvals2"] {
        for r in all_rows(endpoint, table, p)? {
            if let Ok(a) = parse_approvals_row(&r) {
                approvals.insert(a.name, a);
            }
        }
    }
    let mut out = Vec::new();
    for r in all_rows(endpoint, "proposal", p)? {
        let row = parse_proposal_row(&r)?;
        let exp = row.packed.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as i64).unwrap_or(0);
        let a = approvals.get(&row.name);
        out.push(MsigProposalRow {
            proposer: proposer.to_string(),
            proposal_name: u64_to_name(row.name),
            proposal_hash: proposal_hash(&row.packed),
            expiration: format_time(exp),
            expired: exp < now,
            requested: a.map(|a| (a.requested.len() + a.provided.len()) as u32).unwrap_or(0),
            provided: a.map(|a| a.provided.len() as u32).unwrap_or(0),
        });
    }
    Ok(out)
}

fn inner_prepared(chain_id: &str, packed: &[u8], expiration: u32, actions: Vec<ActionSummary>) -> PreparedTx {
    PreparedTx {
        chain_id: chain_id.to_lowercase(),
        packed_hex: hex::encode(packed),
        tx_id: proposal_hash(packed),
        expiration: format_time(expiration as i64),
        actions,
    }
}

fn abi_cache(endpoint: &str) -> impl FnMut(&str) -> Result<Abi> + '_ {
    let mut cache: HashMap<String, Value> = HashMap::new();
    move |account| {
        if !cache.contains_key(account) {
            cache.insert(account.to_string(), chain::get_abi_json(endpoint, account)?);
        }
        Abi::from_json(&cache[account])
    }
}

/// Monta a visão completa de uma proposta a partir das tabelas e de `now` (hora da rede).
pub fn build_proposal(
    chain_id: &str,
    proposer: u64,
    row: &ProposalRow,
    approvals: Option<&ApprovalsRow>,
    invalidations: &HashMap<u64, String>,
    now: i64,
    abi_for: &mut dyn FnMut(&str) -> Result<Abi>,
    lookup: &mut Lookup,
) -> Result<MsigProposal> {
    let inner = parse_transaction(&row.packed)?;
    let (summaries, mut warnings, decoded) = match decode_inner(&inner, abi_for) {
        Ok(d) => (d.summaries, d.warnings, true),
        Err(e) => (
            Vec::new(),
            vec![if crate::english() {
                format!("The inner transaction could not be read ({e}). Approving and executing are blocked; cancelling or withdrawing your approval is still possible.")
            } else {
                format!("Não foi possível ler a transação interna ({e}). Aprovar e executar estão bloqueados; cancelar ou retirar a aprovação continua possível.")
            }],
            false,
        ),
    };
    let provided_raw = approvals.map(|a| a.provided.clone()).unwrap_or_default();
    let provided = filter_invalidated(&provided_raw, invalidations);
    let invalidated: Vec<String> =
        provided_raw.iter().filter(|(l, _)| !provided.contains(l)).map(|(l, _)| l.text()).collect();
    let mut targets: Vec<Level> = Vec::new();
    for a in &inner.actions {
        for l in &a.auth {
            if !targets.contains(l) {
                targets.push(*l);
            }
        }
    }
    let mut auth = Vec::new();
    for t in targets {
        match evaluate(t, &provided, lookup) {
            Ok(s) => auth.push(s),
            Err(e) => warnings.push(if crate::english() {
                format!("Could not evaluate {}: {e}", t.text())
            } else {
                format!("Não foi possível avaliar {}: {e}", t.text())
            }),
        }
    }
    let expired = (inner.expiration as i64) < now;
    if expired {
        warnings.insert(0, if crate::english() {
            "The proposal has expired: it can no longer be approved or executed. Any account can cancel it.".into()
        } else {
            "A proposta expirou: não pode mais ser aprovada nem executada. Qualquer conta pode cancelá-la.".into()
        });
    }
    let earliest = row.earliest_exec_time.clone().flatten();
    let too_early = earliest.as_deref().and_then(|t| parse_time(t).ok()).is_some_and(|t| t > now);
    let all_ok = !auth.is_empty() && auth.iter().all(|s| s.satisfied);
    let to_list = |v: &[(Level, String)]| v.iter().map(|(l, t)| MsigApproval { level: l.text(), time: t.clone() }).collect();
    Ok(MsigProposal {
        proposer: u64_to_name(proposer),
        proposal_name: u64_to_name(row.name),
        proposal_hash: proposal_hash(&row.packed),
        inner: inner_prepared(chain_id, &row.packed, inner.expiration, summaries),
        decoded,
        warnings,
        requested: approvals.map(|a| to_list(&a.requested)).unwrap_or_default(),
        provided: to_list(&provided_raw),
        invalidated,
        executable: decoded && !expired && all_ok && !too_early,
        auth,
        expired,
        earliest_exec_time: earliest,
        delay_sec: inner.delay_sec,
    })
}

fn read(endpoint: &str, info: &ChainInfo, proposer: &str, name: &str) -> Result<(MsigProposal, Vec<u8>)> {
    let p = account_name(proposer)?;
    let n = account_name(name)?;
    let (r, _) = rows(endpoint, "proposal", p, Some(n), None)?;
    let row = parse_proposal_row(r.first().ok_or_else(|| bad(format!("proposta {proposer}/{name} não encontrada")))?)?;
    let approvals = approvals_of(endpoint, p, n)?;
    let mut actors: Vec<u64> = approvals.iter().flat_map(|a| a.provided.iter().map(|(l, _)| l.actor)).collect();
    actors.sort_unstable();
    actors.dedup();
    let invals = invalidations(endpoint, &actors)?;
    let now = parse_time(&info.head_block_time)?;
    let mut lookup = Lookup::new(fetch_perms(endpoint));
    let mut abi = abi_cache(endpoint);
    let proposal = build_proposal(&info.chain_id, p, &row, approvals.as_ref(), &invals, now, &mut abi, &mut lookup)?;
    Ok((proposal, row.packed))
}

pub fn proposal(endpoint: &str, chain_id: &str, proposer: &str, name: &str) -> Result<MsigProposal> {
    let info = chain::checked_info(endpoint, chain_id)?;
    Ok(read(endpoint, &info, proposer, name)?.0)
}

pub fn plan_for(endpoint: &str, actor: &str, permission: &str) -> Result<MsigPlan> {
    let mut lookup = Lookup::new(fetch_perms(endpoint));
    Ok(plan(Level::new(actor, permission)?, &mut lookup)?.0)
}

fn field(name: &str, value: impl Into<String>) -> SummaryField {
    SummaryField { name: name.into(), value: value.into() }
}

fn msig_action(name: &str, data: Vec<u8>, signer: Level, fields: Vec<SummaryField>) -> Action {
    Action {
        account: CONTRACT.into(),
        name: name.into(),
        data,
        summary: ActionSummary {
            contract: CONTRACT.into(),
            action: name.into(),
            authorization: signer.text(),
            fields,
            irreversible: false,
        },
    }
}

fn parse_hash(h: &str) -> Result<[u8; 32]> {
    hex::decode(h)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| bad("hash da proposta inválido"))
}

pub fn prepare(endpoint: &str, chain_id: &str, actor: &str, permission: &str, op: &MsigOp) -> Result<MsigPrepared> {
    let info = chain::checked_info(endpoint, chain_id)?;
    let signer = Level::new(actor, permission)?;
    let (proposer, name) = match op {
        MsigOp::Approve { proposer, proposal_name, .. }
        | MsigOp::Unapprove { proposer, proposal_name }
        | MsigOp::Exec { proposer, proposal_name, .. }
        | MsigOp::Cancel { proposer, proposal_name } => (proposer.as_str(), proposal_name.as_str()),
    };
    let (prop, packed) = read(endpoint, &info, proposer, name)?;
    let (action, warnings, packed_hash) = build_op(&prop, &packed, signer, op)?;
    let prepared = chain::prepare_built(&info, actor, permission, vec![action], OUTER_EXPIRE)?;
    Ok(MsigPrepared { prepared, inner: prop.inner, warnings, proposal_hash: packed_hash })
}

/// Regras de cada operação sobre a proposta relida, sem rede. Devolve a ação, os avisos e o hash
/// que vai na ação (lido dos bytes montados no caso do approve).
pub fn build_op(prop: &MsigProposal, packed: &[u8], signer: Level, op: &MsigOp) -> Result<(Action, Vec<String>, String)> {
    let p = account_name(&prop.proposer)?;
    let n = account_name(&prop.proposal_name)?;
    let actor = u64_to_name(signer.actor);
    let current = proposal_hash(packed);
    if current != prop.proposal_hash {
        return Err(bad("os bytes da proposta não batem com a leitura"));
    }
    let check_hash = |expected: &str| -> Result<()> {
        if !expected.eq_ignore_ascii_case(&current) {
            return Err(bad("a proposta mudou depois que você a leu. Abra de novo e revise."));
        }
        Ok(())
    };
    let base = vec![field("proposer", prop.proposer.clone()), field("proposal_name", prop.proposal_name.clone())];
    let mut warnings = prop.warnings.clone();
    let action = match op {
        MsigOp::Approve { proposal_hash: expected, .. } => {
            check_hash(expected)?;
            if !prop.decoded {
                return Err(bad("a transação interna não pôde ser lida; o Lastro não aprova"));
            }
            if prop.expired {
                return Err(bad("a proposta expirou"));
            }
            if !prop.requested.iter().any(|a| a.level == signer.text()) {
                return Err(bad(format!("{} não está na lista de aprovações pedidas", signer.text())));
            }
            let own = format!("{actor}@");
            if prop.inner.actions.iter().any(|a| a.authorization.split(", ").any(|x| x.starts_with(&own))) {
                warnings.insert(0, if crate::english() {
                    format!(
                        "Some actions in the proposal are sent from your own account {actor}: approving is the same as signing them yourself."
                    )
                } else {
                    format!(
                        "Algumas ações da proposta saem da própria conta {actor}: aprovar equivale a assiná-las você mesmo."
                    )
                });
            }
            let h = parse_hash(&current)?;
            let mut f = base;
            f.push(field("level", signer.text()));
            f.push(field("proposal_hash", current.clone()));
            msig_action("approve", pack_approve(p, n, signer, Some(&h)), signer, f)
        }
        MsigOp::Unapprove { .. } => {
            if !prop.provided.iter().any(|a| a.level == signer.text()) {
                return Err(bad(format!("{} não aprovou esta proposta", signer.text())));
            }
            let mut f = base;
            f.push(field("level", signer.text()));
            msig_action("unapprove", pack_unapprove(p, n, signer), signer, f)
        }
        MsigOp::Exec { proposal_hash: expected, .. } => {
            check_hash(expected)?;
            if !prop.decoded {
                return Err(bad("a transação interna não pôde ser lida; o Lastro não executa"));
            }
            if prop.expired {
                return Err(bad("a proposta expirou"));
            }
            if !prop.executable {
                warnings.insert(0, if crate::english() {
                    "The preview says approvals are still missing; the network should reject it.".into()
                } else {
                    "A prévia diz que ainda faltam aprovações; a rede deve recusar.".into()
                });
            }
            let mut f = base;
            f.push(field("executer", actor.clone()));
            msig_action("exec", pack_three_names(p, n, signer.actor), signer, f)
        }
        MsigOp::Cancel { .. } => {
            if actor != prop.proposer && !prop.expired {
                return Err(bad("só quem propôs pode cancelar antes de expirar"));
            }
            let mut f = base;
            f.push(field("canceler", actor.clone()));
            msig_action("cancel", pack_three_names(p, n, signer.actor), signer, f)
        }
    };
    // O hash mostrado sai dos bytes montados (últimos 32 bytes do approve), não de uma cópia.
    let packed_hash = if action.name == "approve" { hex::encode(&action.data[32..]) } else { current };
    Ok((action, warnings, packed_hash))
}

fn raw_action(contract: &str, action: &str, data_hex: &str, abi_for: &mut dyn FnMut(&str) -> Result<Abi>) -> Result<Action> {
    account_name(contract)?;
    account_name(action)?;
    let data = hex::decode(data_hex.trim()).map_err(|_| bad("os dados da ação precisam ser hexadecimais"))?;
    abi_for(contract)?.decode_action(action, &data)?;
    Ok(Action {
        account: contract.into(),
        name: action.into(),
        data,
        summary: ActionSummary {
            contract: contract.into(),
            action: action.into(),
            authorization: String::new(),
            fields: Vec::new(),
            irreversible: false,
        },
    })
}

/// Monta a transação interna. Pura: os testes fixam o cabeçalho.
pub fn build_inner(
    header: &tx::TxHeader,
    target: Level,
    actions: &[MsigInnerAction],
    abi_for: &mut dyn FnMut(&str) -> Result<Abi>,
) -> Result<Vec<u8>> {
    let actor = u64_to_name(target.actor);
    let perm = u64_to_name(target.permission);
    let built = actions
        .iter()
        .map(|a| match a {
            MsigInnerAction::Typed { request } => request.build(&actor, &perm),
            MsigInnerAction::Raw { contract, action, data_hex } => raw_action(contract, action, data_hex, abi_for),
        })
        .collect::<Result<Vec<_>>>()?;
    tx::pack_transaction(header, &built, &actor, &perm)
}

pub fn random_name() -> String {
    use rand_core::RngCore;
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz12345";
    let mut bytes = [0u8; 6];
    rand_core::OsRng.fill_bytes(&mut bytes);
    let tail: String = bytes.iter().map(|b| CHARS[*b as usize % CHARS.len()] as char).collect();
    format!("lastro{tail}")
}

#[allow(clippy::too_many_arguments)]
pub fn prepare_propose(
    endpoint: &str,
    chain_id: &str,
    proposer: &str,
    proposer_permission: &str,
    target_actor: &str,
    target_permission: &str,
    actions: &[MsigInnerAction],
    proposal_name: &str,
    expire_seconds: u32,
) -> Result<MsigPrepared> {
    check_expire(expire_seconds)?;
    let info = chain::checked_info(endpoint, chain_id)?;
    let signer = Level::new(proposer, proposer_permission)?;
    let target = Level::new(target_actor, target_permission)?;
    let name = account_name(proposal_name)?;
    if !rows(endpoint, "proposal", signer.actor, Some(name), None)?.0.is_empty() {
        return Err(bad(format!("já existe a proposta {proposer}/{proposal_name}; escolha outro nome")));
    }
    let mut lookup = Lookup::new(fetch_perms(endpoint));
    // O propose em si é uma transação comum: o proponente precisa assinar sozinho com uma chave.
    let own = lookup.authority(signer)?;
    if max_key_weight(&own) < own.threshold || own.threshold == 0 {
        return Err(bad(format!(
            "{} não assina sozinha, então não pode ser a proponente. Escolha uma conta da wallet que assine sozinha.",
            signer.text()
        )));
    }
    let (plan, requested) = plan(target, &mut lookup)?;
    if !plan.can_propose {
        return Err(bad(plan.notes.join(" ")));
    }
    let mut abi = abi_cache(endpoint);
    let header = chain::header_from_info(&info, expire_seconds)?;
    let packed = build_inner(&header, target, actions, &mut abi)?;
    // A revisão sai dos bytes finais, decodificados como qualquer proposta de fora.
    let inner = parse_transaction(&packed)?;
    let decoded = decode_inner(&inner, &mut abi)?;
    let hash = proposal_hash(&packed);
    let mut warnings = decoded.warnings;
    warnings.extend(plan.notes.iter().cloned());
    let fields = vec![
        field("proposer", proposer),
        field("proposal_name", proposal_name),
        field("requested", plan.requested.join(", ")),
        field("trx", format!("{} ação(ões) abaixo, válida até {} UTC", inner.actions.len(), format_time(inner.expiration as i64))),
        field("proposal_hash", hash.clone()),
    ];
    let action = msig_action("propose", pack_propose(signer.actor, name, &requested, &packed), signer, fields);
    let prepared = chain::prepare_built(&info, proposer, proposer_permission, vec![action], OUTER_EXPIRE)?;
    Ok(MsigPrepared {
        prepared,
        inner: inner_prepared(&info.chain_id, &packed, inner.expiration, decoded.summaries),
        warnings,
        proposal_hash: hash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tx::TxHeader;

    const ALICE: &str = "0000000000855c34";
    const BOB: &str = "0000000000000e3d";
    const ACTIVE: &str = "00000000a8ed3232";
    const EOSIO: &str = "0000000000ea3055";

    fn n(s: &str) -> u64 {
        name_to_u64(s).unwrap()
    }
    fn lv(s: &str) -> Level {
        let (a, p) = s.split_once('@').unwrap();
        Level::new(a, p).unwrap()
    }
    fn msig_abi() -> Abi {
        Abi::from_json(&serde_json::from_str(include_str!("../testdata/eosio.msig.abi.json")).unwrap()).unwrap()
    }
    fn token_abi() -> Abi {
        Abi::from_json(&json!({
            "structs": [{"name": "transfer", "base": "", "fields": [
                {"name": "from", "type": "name"}, {"name": "to", "type": "name"},
                {"name": "quantity", "type": "asset"}, {"name": "memo", "type": "string"}]},
                {"name": "updateauth", "base": "", "fields": [{"name": "account", "type": "name"}]}],
            "actions": [{"name": "transfer", "type": "transfer"}, {"name": "updateauth", "type": "updateauth"}]
        }))
        .unwrap()
    }
    fn abis(account: &str) -> Result<Abi> {
        match account {
            "eosio.msig" => Ok(msig_abi()),
            "eosio.token" | "eosio" => Ok(token_abi()),
            other => Err(bad(format!("sem ABI para {other}"))),
        }
    }

    /// Proposta real lida do WAX (proponente .p2bu.wam, nome 2lkrmw): um transfer de TLM.
    const REAL: &str = "15730c691bd9cd5d10e100000000018053bc9483a95c34000000572d3ccdcd01a026bdaa2a05953a00000000a8ed323225a026bdaa2a05953a104208210484aacbc0ef0b080000000004544c4d00000000043336383700";

    #[test]
    fn approve_bytes_match_vector_and_abi() {
        let h = [0xabu8; 32];
        let data = pack_approve(n("alice"), n("bob"), lv("bob@active"), Some(&h));
        assert_eq!(hex::encode(&data), format!("{ALICE}{BOB}{BOB}{ACTIVE}{}", "ab".repeat(32)));
        let (v, _) = msig_abi().decode_action("approve", &data).unwrap();
        assert_eq!(v, json!({"proposer": "alice", "proposal_name": "bob",
            "level": {"actor": "bob", "permission": "active"}, "proposal_hash": "ab".repeat(32)}));
        // sem hash o campo some (extensão binária), que é o formato do unapprove
        let u = pack_unapprove(n("alice"), n("bob"), lv("bob@active"));
        assert_eq!(hex::encode(&u), format!("{ALICE}{BOB}{BOB}{ACTIVE}"));
        assert!(msig_abi().decode_action("unapprove", &u).is_ok());
    }

    #[test]
    fn exec_cancel_bytes() {
        let d = pack_three_names(n("alice"), n("bob"), n("eosio"));
        assert_eq!(hex::encode(&d), format!("{ALICE}{BOB}{EOSIO}"));
        let (v, _) = msig_abi().decode_action("exec", &d).unwrap();
        assert_eq!(v["executer"], "eosio");
        let (v, _) = msig_abi().decode_action("cancel", &d).unwrap();
        assert_eq!(v["canceler"], "eosio");
    }

    #[test]
    fn propose_bytes_inline_trx() {
        let trx = hex::decode(REAL).unwrap();
        let d = pack_propose(n("alice"), n("bob"), &[lv("alice@active"), lv("bob@active")], &trx);
        assert_eq!(hex::encode(&d), format!("{ALICE}{BOB}02{ALICE}{ACTIVE}{BOB}{ACTIVE}{REAL}"));
        let (v, _) = msig_abi().decode_action("propose", &d).unwrap();
        assert_eq!(v["requested"][1]["actor"], "bob");
        assert_eq!(v["trx"]["expiration"], format_time(0x690c7315));
        assert_eq!(v["trx"]["actions"][0]["name"], "transfer");
    }

    #[test]
    fn parses_real_proposal_and_hash() {
        let bytes = hex::decode(REAL).unwrap();
        let t = parse_transaction(&bytes).unwrap();
        assert_eq!(t.expiration, 0x690c7315);
        assert_eq!(t.ref_block_num, 0xd91b);
        assert_eq!(t.delay_sec, 0);
        assert_eq!(t.actions.len(), 1);
        assert_eq!(u64_to_name(t.actions[0].account), "alien.worlds");
        assert_eq!(u64_to_name(t.actions[0].name), "transfer");
        // calculado à parte com hashlib.sha256
        assert_eq!(proposal_hash(&bytes), "b74bf3bba559d0b0ed1404268cbe02073a44a33b355d23df516c2d1899af7d73");
        // sobra de bytes e dados cortados são recusados
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(parse_transaction(&longer).is_err());
        assert!(parse_transaction(&bytes[..bytes.len() - 1]).is_err());
    }

    fn header() -> TxHeader {
        TxHeader { expiration: 1_800_000_000, ref_block_num: 7, ref_block_prefix: 9 }
    }

    #[test]
    fn inner_transaction_roundtrip_and_review() {
        let actions = vec![
            MsigInnerAction::Typed {
                request: ActionRequest::TokenTransfer {
                    contract: "eosio.token".into(),
                    from: "alice".into(),
                    to: "bob".into(),
                    quantity: "1.0000 EOS".into(),
                    memo: "hi".into(),
                },
            },
            MsigInnerAction::Raw { contract: "eosio".into(), action: "updateauth".into(), data_hex: ALICE.into() },
        ];
        let packed = build_inner(&header(), lv("alice@active"), &actions, &mut abis).unwrap();
        let t = parse_transaction(&packed).unwrap();
        assert_eq!(t.expiration, 1_800_000_000);
        assert_eq!(t.actions.len(), 2);
        let d = decode_inner(&t, &mut abis).unwrap();
        assert_eq!(d.summaries[0].fields[2].value, "1.0000 EOS");
        assert_eq!(d.summaries[0].authorization, "alice@active");
        assert!(d.warnings[0].contains("updateauth"));
        // a transação interna vai byte a byte dentro do propose
        let p = pack_propose(n("alice"), n("bob"), &[lv("bob@active")], &packed);
        assert_eq!(&p[p.len() - packed.len()..], &packed[..]);
        // ação crua ilegível é recusada
        let bad_raw = [MsigInnerAction::Raw { contract: "eosio".into(), action: "updateauth".into(), data_hex: "00".into() }];
        assert!(build_inner(&header(), lv("alice@active"), &bad_raw, &mut abis).is_err());
        // ação de outra conta é recusada
        let other = [MsigInnerAction::Typed { request: ActionRequest::NftBurn { owner: "bob".into(), asset_id: 1 } }];
        assert!(build_inner(&header(), lv("alice@active"), &other, &mut abis).is_err());
    }

    #[test]
    fn refuses_hidden_or_unreadable_inner() {
        let packed = build_inner(
            &header(),
            lv("alice@active"),
            &[MsigInnerAction::Raw { contract: "eosio".into(), action: "updateauth".into(), data_hex: ALICE.into() }],
            &mut abis,
        )
        .unwrap();
        let mut t = parse_transaction(&packed).unwrap();
        t.context_free_actions = 1;
        assert!(decode_inner(&t, &mut abis).is_err());
        t.context_free_actions = 0;
        t.extensions = 1;
        assert!(decode_inner(&t, &mut abis).is_err());
        t.extensions = 0;
        t.delay_sec = 60;
        assert!(decode_inner(&t, &mut abis).unwrap().warnings.iter().any(|w| w.contains("atraso")));
        // contrato sem ABI conhecido: recusa
        t.actions[0].account = n("mystery");
        assert!(decode_inner(&t, &mut abis).is_err());
        // ação dentro do próprio eosio.msig ganha aviso
        t.actions[0].account = n("eosio.msig");
        t.actions[0].name = n("exec");
        t.actions[0].data = pack_three_names(n("alice"), n("bob"), n("alice"));
        assert!(decode_inner(&t, &mut abis).unwrap().warnings.iter().any(|w| w.contains("outra proposta")));
    }

    /// cofre@active: 2 de (ana@active 1, bia@active 1, grupo@active 1, cofre@eosio.code 1, chave 1)
    /// grupo@active: 2 de (caio@active, duda@active), sem chaves. ana tem owner > active.
    fn world() -> HashMap<u64, Vec<Perm>> {
        let key = |w| Authority { threshold: 1, keys: vec![("EOS_KEY".into(), w)], ..Default::default() };
        let mut m = HashMap::new();
        m.insert(n("cofre"), vec![Perm {
            name: n("active"),
            parent: n("owner"),
            auth: Authority {
                threshold: 2,
                keys: vec![("EOS_COFRE".into(), 1)],
                accounts: vec![(lv("ana@active"), 1), (lv("bia@active"), 1), (lv("cofre@eosio.code"), 1), (lv("grupo@active"), 1)],
                waits: vec![(3600, 1)],
            },
        }]);
        m.insert(n("ana"), vec![
            Perm { name: n("owner"), parent: 0, auth: key(1) },
            Perm { name: n("active"), parent: n("owner"), auth: key(1) },
        ]);
        m.insert(n("bia"), vec![Perm { name: n("active"), parent: n("owner"), auth: key(1) }]);
        m.insert(n("caio"), vec![Perm { name: n("active"), parent: n("owner"), auth: key(1) }]);
        m.insert(n("duda"), vec![Perm { name: n("active"), parent: n("owner"), auth: key(1) }]);
        m.insert(n("grupo"), vec![Perm {
            name: n("active"),
            parent: n("owner"),
            auth: Authority {
                threshold: 2,
                accounts: vec![(lv("caio@active"), 1), (lv("duda@active"), 1)],
                ..Default::default()
            },
        }]);
        m
    }

    fn lookup(world: &HashMap<u64, Vec<Perm>>) -> Lookup<'_> {
        Lookup::new(move |a| world.get(&a).cloned().ok_or_else(|| bad("conta não existe")))
    }

    #[test]
    fn plan_requests_accounts_one_level_deep() {
        let w = world();
        let (p, levels) = plan(lv("cofre@active"), &mut lookup(&w)).unwrap();
        assert_eq!(p.requested, ["ana@active", "bia@active", "caio@active", "duda@active"]);
        assert_eq!(levels.len(), 4);
        assert_eq!(p.reachable_weight, 3);
        assert_eq!(p.key_weight, 1);
        assert!(p.can_propose);
        assert!(p.notes.iter().any(|n| n.contains("eosio.code")));
        assert!(p.notes.iter().any(|n| n.contains("grupo@active não tem chaves")));
        // uma permissão só de chaves não dá para resolver com msig
        let (p, _) = plan(lv("bia@active"), &mut lookup(&w)).unwrap();
        assert!(!p.can_propose);
    }

    #[test]
    fn evaluates_thresholds() {
        let w = world();
        let mut l = lookup(&w);
        let none = evaluate(lv("cofre@active"), &[], &mut l).unwrap();
        assert!(!none.satisfied);
        assert_eq!(none.approved_weight, 0);
        // ana aprovou com owner (mãe de active) e caio sozinho não satisfaz grupo
        let s = evaluate(lv("cofre@active"), &[lv("ana@owner"), lv("caio@active")], &mut l).unwrap();
        assert_eq!(s.approved_weight, 1);
        assert!(!s.satisfied);
        // caio + duda satisfazem grupo, que soma com ana
        let s = evaluate(lv("cofre@active"), &[lv("ana@owner"), lv("caio@active"), lv("duda@active")], &mut l).unwrap();
        assert_eq!(s.approved_weight, 2);
        assert!(s.satisfied);
        assert!(s.entries.iter().any(|e| e.label == "grupo@active" && e.approved && e.note.contains("controlam")));
        assert!(s.entries.iter().any(|e| e.label == "cofre@eosio.code" && !e.approved));
        assert!(s.entries.iter().any(|e| e.label == "EOS_COFRE" && !e.approved));
        // active NÃO satisfaz owner
        let w2 = world();
        let mut l2 = lookup(&w2);
        assert!(!l2.approved_directly(lv("ana@owner"), &[lv("ana@active")]).unwrap());
    }

    #[test]
    fn tables_and_invalidations() {
        let row = parse_proposal_row(&json!({"proposal_name": "2lkrmw", "packed_transaction": REAL, "earliest_exec_time": null})).unwrap();
        assert_eq!(row.earliest_exec_time, Some(None));
        let old = parse_proposal_row(&json!({"proposal_name": "x", "packed_transaction": ""})).unwrap();
        assert_eq!(old.earliest_exec_time, None);
        let a = parse_approvals_row(&json!({"version": 1, "proposal_name": "2lkrmw",
            "requested_approvals": [{"level": {"actor": "bia", "permission": "active"}, "time": "1970-01-01T00:00:00.000"}],
            "provided_approvals": [
                {"level": {"actor": "ana", "permission": "active"}, "time": "2026-01-01T00:00:00.500"},
                {"level": {"actor": "caio", "permission": "active"}, "time": "2026-01-01T00:00:00.000"}]})).unwrap();
        assert_eq!(a.provided.len(), 2);
        let old = parse_approvals_row(&json!({"proposal_name": "x",
            "requested_approvals": [{"actor": "bia", "permission": "active"}], "provided_approvals": []})).unwrap();
        assert_eq!(old.requested[0].0, lv("bia@active"));
        // caio invalidou depois de aprovar; ana aprovou meio segundo depois da invalidação
        let mut inv = HashMap::new();
        inv.insert(n("caio"), "2026-01-01T00:00:00.000".to_string());
        inv.insert(n("ana"), "2026-01-01T00:00:00.000".to_string());
        assert_eq!(filter_invalidated(&a.provided, &inv), vec![lv("ana@active")]);
    }

    #[test]
    fn builds_full_proposal_view() {
        let w = world();
        let packed = build_inner(
            &header(),
            lv("cofre@active"),
            &[MsigInnerAction::Typed {
                request: ActionRequest::TokenTransfer {
                    contract: "eosio.token".into(),
                    from: "cofre".into(),
                    to: "bob".into(),
                    quantity: "1.0000 EOS".into(),
                    memo: String::new(),
                },
            }],
            &mut abis,
        )
        .unwrap();
        let row = ProposalRow { name: n("pagar"), packed: packed.clone(), earliest_exec_time: Some(None) };
        let approvals = ApprovalsRow {
            name: n("pagar"),
            requested: vec![(lv("bia@active"), String::new())],
            provided: vec![(lv("ana@active"), "2026-01-01T00:00:00.000".into()), (lv("caio@active"), "2026-01-01T00:00:00.000".into()), (lv("duda@active"), "2026-01-01T00:00:00.000".into())],
        };
        let p = build_proposal("AB", n("ana"), &row, Some(&approvals), &HashMap::new(), 1_700_000_000, &mut abis, &mut lookup(&w)).unwrap();
        assert!(p.decoded && !p.expired && p.executable);
        assert_eq!(p.inner.tx_id, p.proposal_hash);
        assert_eq!(p.inner.chain_id, "ab");
        // expirada: não executa
        let p = build_proposal("ab", n("ana"), &row, Some(&approvals), &HashMap::new(), 1_900_000_000, &mut abis, &mut lookup(&w)).unwrap();
        assert!(p.expired && !p.executable);
        // ilegível: aparece, mas bloqueada
        let mut broken = row;
        broken.packed = hex::decode(REAL).unwrap();
        let p = build_proposal("ab", n("ana"), &broken, None, &HashMap::new(), 0, &mut abis, &mut lookup(&w)).unwrap();
        assert!(!p.decoded && !p.executable);
    }

    #[test]
    fn expiry_bounds() {
        assert!(check_expire(3599).is_err());
        assert!(check_expire(3600).is_ok());
        assert!(check_expire(30 * 86400).is_ok());
        assert!(check_expire(30 * 86400 + 1).is_err());
    }

    fn sample() -> (MsigProposal, Vec<u8>) {
        let w = world();
        let packed = build_inner(
            &header(),
            lv("cofre@active"),
            &[MsigInnerAction::Typed {
                request: ActionRequest::TokenTransfer {
                    contract: "eosio.token".into(),
                    from: "cofre".into(),
                    to: "bob".into(),
                    quantity: "1.0000 EOS".into(),
                    memo: String::new(),
                },
            }],
            &mut abis,
        )
        .unwrap();
        let row = ProposalRow { name: n("pagar"), packed: packed.clone(), earliest_exec_time: None };
        let approvals = ApprovalsRow {
            name: n("pagar"),
            requested: vec![(lv("bia@active"), String::new())],
            provided: vec![(lv("ana@active"), "2026-01-01T00:00:00.000".into())],
        };
        // agora == expiração: ainda vale (o contrato usa expiration >= now)
        let p = build_proposal("ab", n("ana"), &row, Some(&approvals), &HashMap::new(), 1_800_000_000, &mut abis, &mut lookup(&w)).unwrap();
        assert!(!p.expired);
        (p, packed)
    }

    #[test]
    fn op_rules() {
        let (p, packed) = sample();
        let hash = p.proposal_hash.clone();
        let approve = |h: &str| MsigOp::Approve { proposer: "ana".into(), proposal_name: "pagar".into(), proposal_hash: h.into() };
        // aprovar: o hash dentro da ação é sha256 dos bytes da proposta
        let (a, _, h) = build_op(&p, &packed, lv("bia@active"), &approve(&hash)).unwrap();
        assert_eq!(hex::encode(&a.data[32..]), proposal_hash(&packed));
        assert_eq!(h, hash);
        // hash diferente do que a pessoa viu
        assert!(build_op(&p, &packed, lv("bia@active"), &approve(&"00".repeat(32))).is_err());
        // quem não foi pedido
        assert!(build_op(&p, &packed, lv("caio@active"), &approve(&hash)).is_err());
        // bytes trocados depois da leitura
        let mut other = packed.clone();
        other[0] ^= 1;
        assert!(build_op(&p, &other, lv("bia@active"), &approve(&hash)).is_err());
        // cancelar: só o proponente antes de expirar
        let cancel = MsigOp::Cancel { proposer: "ana".into(), proposal_name: "pagar".into() };
        assert!(build_op(&p, &packed, lv("bia@active"), &cancel).is_err());
        assert!(build_op(&p, &packed, lv("ana@active"), &cancel).is_ok());
        // retirar só quem aprovou
        let un = MsigOp::Unapprove { proposer: "ana".into(), proposal_name: "pagar".into() };
        assert!(build_op(&p, &packed, lv("bia@active"), &un).is_err());
        assert!(build_op(&p, &packed, lv("ana@active"), &un).is_ok());
        // executar sem aprovações suficientes: avisa, a rede decide
        let exec = MsigOp::Exec { proposer: "ana".into(), proposal_name: "pagar".into(), proposal_hash: hash.clone() };
        let (_, w, _) = build_op(&p, &packed, lv("bia@active"), &exec).unwrap();
        assert!(w[0].contains("faltam"));
        // expirada: não aprova nem executa; qualquer um cancela
        let mut old = p.clone();
        old.expired = true;
        assert!(build_op(&old, &packed, lv("bia@active"), &approve(&hash)).is_err());
        assert!(build_op(&old, &packed, lv("bia@active"), &exec).is_err());
        assert!(build_op(&old, &packed, lv("bia@active"), &cancel).is_ok());
        // ilegível: não aprova
        let mut unread = p.clone();
        unread.decoded = false;
        assert!(build_op(&unread, &packed, lv("bia@active"), &approve(&hash)).is_err());
    }

    #[test]
    fn warns_when_approver_is_the_actor() {
        let (mut p, packed) = sample();
        p.requested.push(MsigApproval { level: "cofre@active".into(), time: String::new() });
        let op = MsigOp::Approve { proposer: "ana".into(), proposal_name: "pagar".into(), proposal_hash: p.proposal_hash.clone() };
        let (_, w, _) = build_op(&p, &packed, lv("cofre@active"), &op).unwrap();
        assert!(w[0].contains("própria conta cofre"));
    }

    #[test]
    fn random_names_are_valid() {
        for _ in 0..50 {
            let s = random_name();
            assert_eq!(s.len(), 12);
            assert!(account_name(&s).is_ok());
        }
    }
}
