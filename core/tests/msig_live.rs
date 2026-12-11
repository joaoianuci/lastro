//! Multisig contra o WAX real, só leitura (nenhuma transação é assinada nem transmitida).
//! Rodar com: cargo test --test msig_live -- --ignored --nocapture

use lastro_core::{chain, http, msig, ser};
use serde_json::json;

const NODE: &str = "https://wax.greymass.com";
const CHAIN_ID: &str = "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4";

/// Os nossos bytes de approve/propose/exec batem com o ABI publicado do eosio.msig.
#[test]
#[ignore]
fn packing_matches_live_abi() {
    let abi = chain::get_abi(NODE, "eosio.msig").unwrap();
    let n = |s: &str| ser::name_to_u64(s).unwrap();
    let lvl = msig::Level::new("bob", "active").unwrap();
    let d = msig::pack_approve(n("alice"), n("prop1"), lvl, Some(&[7u8; 32]));
    let (v, _) = abi.decode_action("approve", &d).unwrap();
    assert_eq!(v["proposal_hash"], "07".repeat(32));
    assert_eq!(v["level"], json!({"actor": "bob", "permission": "active"}));
    let (v, _) = abi.decode_action("exec", &msig::pack_three_names(n("alice"), n("prop1"), n("bob"))).unwrap();
    assert_eq!(v["executer"], "bob");
}

/// Lê propostas reais: escopo numérico, linha de approvals2, transação interna e hash.
#[test]
#[ignore]
fn reads_real_proposals() {
    // Nome só de dígitos: o nó só acha as linhas se o escopo for mandado como número.
    let rows = msig::list(NODE, "112112112112").unwrap();
    println!("112112112112: {} propostas", rows.len());
    assert!(!rows.is_empty(), "escopo só de dígitos voltou vazio");

    let scopes = http::post(NODE, "/v1/chain/get_table_by_scope",
        &json!({"code": "eosio.msig", "table": "proposal", "limit": 60})).unwrap();
    let mut read = 0;
    let mut decoded = 0;
    for s in scopes["rows"].as_array().unwrap() {
        let proposer = s["scope"].as_str().unwrap();
        let Ok(list) = msig::list(NODE, proposer) else { continue };
        for row in list.iter().take(2) {
            match msig::proposal(NODE, CHAIN_ID, proposer, &row.proposal_name) {
                Ok(p) => {
                    read += 1;
                    assert_eq!(p.proposal_hash, row.proposal_hash);
                    assert_eq!(p.inner.tx_id, p.proposal_hash);
                    if p.decoded {
                        decoded += 1;
                        if decoded <= 3 {
                            println!("{proposer}/{} expira {} expirada={} hash={}", p.proposal_name, p.inner.expiration, p.expired, p.proposal_hash);
                            for a in &p.inner.actions {
                                println!("  {}::{} por {} {:?}", a.contract, a.action, a.authorization,
                                    a.fields.iter().map(|f| format!("{}={}", f.name, f.value)).collect::<Vec<_>>());
                            }
                            for s in &p.auth {
                                println!("  limiar {} {}/{} ok={}", s.authority, s.approved_weight, s.threshold, s.satisfied);
                            }
                            println!("  pedidas {} dadas {}", p.requested.len(), p.provided.len());
                        }
                    }
                }
                Err(e) => println!("{proposer}/{}: {e}", row.proposal_name),
            }
        }
        if decoded >= 3 && read >= 10 {
            break;
        }
    }
    println!("lidas {read}, decodificadas {decoded}");
    assert!(read > 0, "nenhuma proposta lida");
    assert!(decoded > 0, "nenhuma proposta decodificada");
}

/// Monta (sem assinar nem transmitir) um cancel de uma proposta real expirada: qualquer conta pode.
#[test]
#[ignore]
fn prepares_cancel_of_expired_proposal() {
    let p = msig::proposal(NODE, CHAIN_ID, ".5sqa.c.wam", "lhmcxb").unwrap();
    assert!(p.expired);
    let op = lastro_core::MsigOp::Cancel { proposer: ".5sqa.c.wam".into(), proposal_name: "lhmcxb".into() };
    let m = msig::prepare(NODE, CHAIN_ID, "112112112112", "active", &op).unwrap();
    assert_eq!(m.proposal_hash, p.proposal_hash);
    let outer = hex::decode(&m.prepared.packed_hex).unwrap();
    let data = msig::pack_three_names(ser::name_to_u64(".5sqa.c.wam").unwrap(), ser::name_to_u64("lhmcxb").unwrap(),
        ser::name_to_u64("112112112112").unwrap());
    assert!(outer.windows(data.len()).any(|w| w == data.as_slice()));
    // quem não propôs não cancela uma proposta ainda válida: coberto nos testes de unidade
}

/// Monta (sem assinar nem transmitir) um propose que age como eosio@active, que é controlada por
/// eosio.prods@active (sem chaves): o pedido desce um nível, até os produtores.
#[test]
#[ignore]
fn prepares_propose_for_account_controlled_permission() {
    let plan = msig::plan_for(NODE, "eosio", "active").unwrap();
    println!("{plan:?}");
    assert!(plan.can_propose && plan.requested.len() > 1);
    let info = chain::get_info(NODE).unwrap();
    let actions = [lastro_core::MsigInnerAction::Typed {
        request: lastro_core::ActionRequest::TokenTransfer {
            contract: "eosio.token".into(), from: "eosio".into(), to: "112112112112".into(),
            quantity: "1.00000000 WAX".into(), memo: "teste lastro, nunca transmitido".into(),
        },
    }];
    let name = msig::random_name();
    let m = msig::prepare_propose(NODE, CHAIN_ID, "112112112112", "active", "eosio", "active", &actions, &name, msig::DEFAULT_EXPIRE).unwrap();
    let inner = hex::decode(&m.inner.packed_hex).unwrap();
    let t = msig::parse_transaction(&inner).unwrap();
    let head = chain::parse_time(&info.head_block_time).unwrap();
    let exp = t.expiration as i64 - head;
    assert!((7 * 86400 - 5..=7 * 86400 + 30).contains(&exp), "validade interna {exp}");
    assert_eq!(m.proposal_hash, msig::proposal_hash(&inner));
    // a transação interna vai inteira no fim dos dados do propose, que fecha a transação externa
    let outer = hex::decode(&m.prepared.packed_hex).unwrap();
    assert!(outer.windows(inner.len()).any(|w| w == inner.as_slice()));
    assert_eq!(m.inner.actions[0].fields[2].value, "1.00000000 WAX");
    // e a proponente precisa assinar sozinha
    assert!(msig::prepare_propose(NODE, CHAIN_ID, ".5sqa.c.wam", "active", "eosio", "active", &actions, &name, msig::DEFAULT_EXPIRE).is_err());
}
