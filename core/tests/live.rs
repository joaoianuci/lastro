//! Testes contra a WAX testnet (só leitura; nada é transmitido).
//! Rodar com: cargo test --test live -- --ignored

use serde_json::json;
use lastro_core::{chain, http, keys, tx, ActionRequest};

const NODE: &str = "https://waxtestnet.greymass.com";
const ATOMIC: &str = "https://test.wax.api.atomicassets.io";
const CHAIN_ID: &str = "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12";

fn s(v: &serde_json::Value) -> String {
    v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())
}

/// Compara os nossos bytes com transações reais já gravadas na testnet: o nó devolve cada ação
/// decodificada (`data`) e em bytes (`hex_data`). Também recupera a chave pública das
/// assinaturas reais usando o nosso digest e confere que ela pertence a quem autorizou.
#[test]
#[ignore]
fn matches_real_transactions() {
    let recent = http::get(
        ATOMIC,
        "/atomicassets/v1/transfers",
        &[("limit", "12".into()), ("order", "desc".into()), ("sort", "created".into())],
    )
    .unwrap();
    let chain_id = tx::parse_chain_id(CHAIN_ID).unwrap();
    let mut blocks: Vec<String> =
        recent["data"].as_array().unwrap().iter().map(|t| s(&t["created_at_block"])).collect();
    blocks.dedup();
    let (mut nft, mut token, mut burn, mut sigs) = (0, 0, 0, 0);
    for block_num in blocks.iter().take(8) {
        let block = http::post(NODE, "/v1/chain/get_block", &json!({ "block_num_or_id": block_num })).unwrap();
        for t in block["transactions"].as_array().unwrap() {
            let trx = &t["trx"];
            let Some(actions) = trx["transaction"]["actions"].as_array() else { continue };
            let mut ours = false;
            for a in actions {
                let (code, name, d) = (s(&a["account"]), s(&a["name"]), &a["data"]);
                let Some(hex_data) = a["hex_data"].as_str() else { continue };
                let req = match (code.as_str(), name.as_str()) {
                    ("atomicassets", "transfer") => {
                        nft += 1;
                        ActionRequest::NftTransfer {
                            from: s(&d["from"]),
                            to: s(&d["to"]),
                            asset_ids: d["asset_ids"].as_array().unwrap().iter().map(|i| s(i).parse().unwrap()).collect(),
                            memo: s(&d["memo"]),
                        }
                    }
                    ("atomicassets", "burnasset") => {
                        burn += 1;
                        ActionRequest::NftBurn { owner: s(&d["asset_owner"]), asset_id: s(&d["asset_id"]).parse().unwrap() }
                    }
                    ("eosio.token", "transfer") => {
                        token += 1;
                        ActionRequest::TokenTransfer {
                            contract: code.clone(),
                            from: s(&d["from"]),
                            to: s(&d["to"]),
                            quantity: s(&d["quantity"]),
                            memo: s(&d["memo"]),
                        }
                    }
                    _ => continue,
                };
                let signer = req.signer().to_string();
                let built = req.build(&signer, "active").unwrap();
                assert_eq!(hex::encode(&built.data), hex_data, "{code}::{name} no bloco {block_num}");
                ours = true;
            }
            if !ours || !s(&trx["packed_context_free_data"]).is_empty() {
                continue;
            }
            // Assinaturas reais: a chave recuperada tem de estar em alguma conta que autorizou.
            let packed = hex::decode(trx["packed_trx"].as_str().unwrap()).unwrap();
            assert_eq!(tx::transaction_id(&packed), s(&trx["id"]));
            let digest = tx::signing_digest(&chain_id, &packed);
            let mut actors: Vec<String> = actions
                .iter()
                .flat_map(|a| a["authorization"].as_array().unwrap().iter().map(|x| s(&x["actor"])))
                .collect();
            actors.sort();
            actors.dedup();
            let mut account_keys = Vec::new();
            for actor in &actors {
                for p in chain::get_account(NODE, actor).unwrap().permissions {
                    for k in p.keys {
                        if let Ok(k) = keys::PublicKey::parse(&k) {
                            account_keys.push(k);
                        }
                    }
                }
            }
            for sig in trx["signatures"].as_array().unwrap() {
                let Ok(recovered) = keys::recover(sig.as_str().unwrap(), &digest) else { continue };
                if account_keys.contains(&recovered) {
                    sigs += 1;
                }
            }
        }
    }
    println!("conferidos: {nft} transfer de NFT, {burn} burn, {token} transfer de token, {sigs} assinaturas");
    assert!(nft > 0, "nenhum transfer de NFT conferido");
    assert!(sigs > 0, "nenhuma assinatura real conferida");
}

#[test]
#[ignore]
fn prepare_and_sign_offline_check() {
    let prepared = chain::prepare(
        NODE,
        CHAIN_ID,
        "lastrotest11",
        "active",
        &[ActionRequest::NftBurn { owner: "lastrotest11".into(), asset_id: 5 }],
        120,
    )
    .unwrap();
    assert_eq!(prepared.actions.len(), 1);
    let key = keys::PrivateKey::generate();
    let signed = lastro_core::sign_with(&prepared, &key).unwrap();
    let digest = tx::signing_digest(
        &tx::parse_chain_id(CHAIN_ID).unwrap(),
        &hex::decode(&prepared.packed_hex).unwrap(),
    );
    assert_eq!(keys::recover(&signed.signatures[0], &digest).unwrap(), key.public());

    // Rede errada é recusada antes de montar qualquer coisa.
    assert!(chain::prepare(NODE, &"00".repeat(32), "lastrotest11", "active", &[], 120).is_err());
}

#[test]
#[ignore]
fn reads_chain_and_atomic() {
    let info = chain::get_info(NODE).unwrap();
    assert_eq!(info.chain_id, CHAIN_ID);
    let acct = chain::get_account(NODE, "atomicassets").unwrap();
    assert!(acct.permissions.iter().any(|p| p.name == "active"));
    assert!(acct.ram.max > 0);

    let any = http::get(ATOMIC, "/atomicassets/v1/assets", &[("limit", "1".into())]).unwrap();
    let owner = any["data"][0]["owner"].as_str().unwrap().to_string();
    let transfers = lastro_core::atomic::transfers(ATOMIC, Some(owner.clone()), None, 1, 5).unwrap();
    assert!(!transfers.is_empty());
    assert!(transfers.iter().all(|t| t.sender == owner || t.recipient == owner));
    let assets = lastro_core::atomic::assets(ATOMIC, &owner, None, None, 1, 5).unwrap();
    assert!(!assets.is_empty());
    assert!(!assets[0].asset_id.is_empty());
}

/// Normaliza para comparar com o JSON do nó: números viram texto; floats são comparados à parte.
fn norm(v: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Number(n) => Value::String(n.to_string()),
        // o nó mostra bool como 0/1
        Value::Bool(b) => Value::String(if *b { "1" } else { "0" }.into()),
        Value::String(t) if t == "true" => Value::String("1".into()),
        Value::String(t) if t == "false" => Value::String("0".into()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        other => other.clone(),
    }
}

fn same(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (a, b) {
        (Value::String(x), Value::String(y)) => {
            x == y || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(p), Ok(q)) if (p - q).abs() <= 1e-6 * p.abs().max(1.0))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            // campos de extensão ausentes podem não aparecer num dos lados
            x.iter().all(|(k, p)| y.get(k).map(|q| same(p, q)).unwrap_or(p.is_null()))
                && y.iter().all(|(k, q)| x.contains_key(k) || q.is_null())
        }
        _ => a == b,
    }
}

/// Decodifica ações reais da WAX com o ABI de cada contrato e compara com o JSON do próprio nó.
#[test]
#[ignore]
fn abi_decoder_matches_node() {
    const MAINNET: &str = "https://wax.greymass.com";
    let head = chain::get_info(MAINNET).unwrap().last_irreversible_block_num;
    let mut abis: std::collections::HashMap<String, Option<lastro_core::abi::Abi>> = Default::default();
    let (mut ok, mut refused, mut wrong) = (0, 0, 0);
    let mut kinds = std::collections::BTreeSet::new();
    for n in 0..14u64 {
        let block = http::post(MAINNET, "/v1/chain/get_block", &json!({ "block_num_or_id": head - n * 7 })).unwrap();
        for t in block["transactions"].as_array().unwrap() {
            let Some(actions) = t["trx"]["transaction"]["actions"].as_array() else { continue };
            for a in actions {
                let (code, name) = (s(&a["account"]), s(&a["name"]));
                let (Some(hex_data), true) = (a["hex_data"].as_str(), a["data"].is_object()) else { continue };
                let abi = abis.entry(code.clone()).or_insert_with(|| chain::get_abi(MAINNET, &code).ok());
                let Some(abi) = abi else { continue };
                match abi.decode_action(&name, &hex::decode(hex_data).unwrap()) {
                    Ok((value, _)) => {
                        if same(&norm(&value), &norm(&a["data"])) {
                            ok += 1;
                            kinds.insert(format!("{code}::{name}"));
                        } else {
                            wrong += 1;
                            if wrong <= 3 {
                                println!("DIFERENTE {code}::{name}\n  nosso: {value}\n  nó:    {}", a["data"]);
                            }
                        }
                    }
                    Err(e) => {
                        refused += 1;
                        if refused <= 5 {
                            println!("recusada {code}::{name}: {e}");
                        }
                    }
                }
            }
        }
    }
    println!("ABI: {ok} ações iguais ao nó em {} tipos de ação, {refused} recusadas, {wrong} diferentes", kinds.len());
    assert_eq!(wrong, 0, "há ações decodificadas diferente do nó");
    assert!(ok >= 30 && kinds.len() >= 5, "amostra pequena demais");
}

/// Pedido de site resolvido de ponta a ponta contra a WAX real (sem assinar nem transmitir).
#[test]
#[ignore]
fn esr_resolves_against_real_chain() {
    use base64::Engine;
    use lastro_core::{esr, ser::Writer};
    const MAINNET: &str = "https://wax.greymass.com";
    const WAX: &str = "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4";
    let n = |x: &str| lastro_core::ser::name_to_u64(x).unwrap();
    let mut data = Writer::new();
    data.u64(1); // from = marcador de conta
    data.u64(n("atomicmarket"));
    data.varuint(2);
    data.u64(1099511627776);
    data.u64(1099511627777);
    data.string("teste");
    let mut w = Writer::new();
    w.u8(2); // versão 2, sem compressão
    w.varuint(1);
    w.buf.extend_from_slice(&hex::decode(WAX).unwrap());
    w.varuint(0);
    w.u64(n("atomicassets"));
    w.u64(n("transfer"));
    w.varuint(1);
    w.u64(1);
    w.u64(2);
    w.bytes(&data.buf);
    w.u8(0);
    w.string("https://example.com/cb?tx={{tx}}");
    w.varuint(0);
    let uri = format!("esr://{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&w.buf));

    let info = esr::inspect(&uri).unwrap();
    assert_eq!((info.is_identity, info.chain_ids, info.callback_host.as_str()), (false, vec![WAX.to_string()], "example.com"));
    let r = esr::resolve(&uri, MAINNET, WAX, "lastrotest11", "active").unwrap();
    let a = &r.prepared.actions[0];
    println!("ESR: {}::{} por {} -> {:?}", a.contract, a.action, a.authorization, a.fields.iter().map(|f| format!("{}={}", f.name, f.value)).collect::<Vec<_>>());
    assert_eq!(a.authorization, "lastrotest11@active");
    assert_eq!(a.fields[0].value, "lastrotest11");
    assert_eq!(a.fields[1].value, "atomicmarket");
    assert_eq!(a.fields[2].value, r#"["1099511627776","1099511627777"]"#);
    // rede errada é recusada antes de qualquer coisa
    assert!(esr::resolve(&uri, "https://waxtestnet.greymass.com", WAX, "lastrotest11", "active").is_err());
}
