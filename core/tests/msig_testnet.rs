//! Multisig de ponta a ponta no WAX Testnet: TRANSMITE transações no testnet.
//! Só roda pedido explicitamente:
//!   LASTRO_E2E_DIR=<pasta temporária> LASTRO_FAUCET_JSON=<resposta do faucet> \
//!   cargo test --test msig_testnet -- --ignored --nocapture
//! As chaves geradas ficam no Keychain de desenvolvimento `app.lastro.wallet.dev.msig`.
//!
//! Contas: A = lastromsig1a (proponente e aprovador), B = lastromsig1b (aprovador),
//! V = lastromsig1v, cujo active é 2 de (A@active, B@active). A proposta tira 1 WAX de V para A.

use lastro_core::chain::{self, PreparedTx};
use lastro_core::keys::{PrivateKey, PublicKey};
use lastro_core::ser::{name_to_u64, Asset, Writer};
use lastro_core::tx::{Action, ActionSummary};
use lastro_core::{msig, vault, ActionRequest, MsigInnerAction, MsigOp};

const NODE: &str = "https://waxtestnet.greymass.com";
const CHAIN_ID: &str = "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12";
const A: &str = "lastromsig1a";
const B: &str = "lastromsig1b";
const V: &str = "lastromsig1v";

fn n(s: &str) -> u64 {
    name_to_u64(s).unwrap()
}

fn action(contract: &str, name: &str, w: Writer) -> Action {
    Action {
        account: contract.into(),
        name: name.into(),
        data: w.buf,
        summary: ActionSummary {
            contract: contract.into(),
            action: name.into(),
            authorization: String::new(),
            fields: vec![],
            irreversible: false,
        },
    }
}

/// authority { threshold, keys[{key, weight}], accounts[{permission, weight}], waits[] }
fn authority(w: &mut Writer, threshold: u32, keys: &[&PublicKey], accounts: &[(&str, &str)]) {
    w.u32(threshold);
    w.varuint(keys.len() as u32);
    for k in keys {
        w.u8(0);
        w.buf.extend_from_slice(&k.0);
        w.u16(1);
    }
    let mut sorted: Vec<_> = accounts.to_vec();
    sorted.sort_by_key(|(a, p)| (n(a), n(p)));
    w.varuint(sorted.len() as u32);
    for (a, p) in sorted {
        w.u64(n(a));
        w.u64(n(p));
        w.u16(1);
    }
    w.varuint(0);
}

fn newaccount(creator: &str, name: &str, owner: &PublicKey, active: &PublicKey) -> Action {
    let mut w = Writer::new();
    w.u64(n(creator));
    w.u64(n(name));
    authority(&mut w, 1, &[owner], &[]);
    authority(&mut w, 1, &[active], &[]);
    action("eosio", "newaccount", w)
}

fn buyram(payer: &str, receiver: &str, bytes: u32) -> Action {
    let mut w = Writer::new();
    w.u64(n(payer));
    w.u64(n(receiver));
    w.u32(bytes);
    action("eosio", "buyrambytes", w)
}

fn delegate(from: &str, to: &str, net: &str, cpu: &str) -> Action {
    let mut w = Writer::new();
    w.u64(n(from));
    w.u64(n(to));
    w.asset(&Asset::parse(net).unwrap());
    w.asset(&Asset::parse(cpu).unwrap());
    w.u8(0);
    action("eosio", "delegatebw", w)
}

fn transfer(from: &str, to: &str, quantity: &str) -> Action {
    ActionRequest::TokenTransfer {
        contract: "eosio.token".into(),
        from: from.into(),
        to: to.into(),
        quantity: quantity.into(),
        memo: "lastro e2e".into(),
    }
    .build(from, "active")
    .unwrap()
}

fn updateauth(account: &str, perm: &str, parent: &str, threshold: u32, keys: &[&PublicKey], accounts: &[(&str, &str)]) -> Action {
    let mut w = Writer::new();
    w.u64(n(account));
    w.u64(n(perm));
    w.u64(n(parent));
    authority(&mut w, threshold, keys, accounts);
    action("eosio", "updateauth", w)
}

fn send(prepared: &PreparedTx, key: &PrivateKey) -> String {
    let signed = lastro_core::sign_with(prepared, key).unwrap();
    let id = chain::broadcast(NODE, &signed).unwrap();
    println!("  transmitida {id}");
    std::thread::sleep(std::time::Duration::from_secs(2));
    id
}

fn push(actor: &str, perm: &str, actions: Vec<Action>, key: &PrivateKey) -> String {
    let info = chain::checked_info(NODE, CHAIN_ID).unwrap();
    let p = chain::prepare_built(&info, actor, perm, actions, 120).unwrap();
    send(&p, key)
}

/// Chave guardada no Keychain de desenvolvimento; a pública fica num arquivo da pasta de teste.
fn key(dir: &str, label: &str) -> PrivateKey {
    let file = format!("{dir}/{label}.pub");
    if let Ok(public) = std::fs::read_to_string(&file) {
        return vault::load(public.trim()).unwrap();
    }
    let k = PrivateKey::generate();
    let public = vault::save(&k).unwrap().to_legacy();
    std::fs::write(&file, &public).unwrap();
    k
}

fn exists(name: &str) -> bool {
    chain::get_account(NODE, name).is_ok()
}

fn balance(name: &str) -> String {
    chain::get_balances(NODE, "eosio.token", name).unwrap().first().cloned().unwrap_or_default()
}

#[test]
#[ignore]
fn multisig_end_to_end_on_testnet() {
    std::env::set_var("LASTRO_KEYCHAIN_SERVICE", "app.lastro.wallet.dev.msig");
    let dir = std::env::var("LASTRO_E2E_DIR").expect("LASTRO_E2E_DIR");
    let faucet: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(std::env::var("LASTRO_FAUCET_JSON").unwrap()).unwrap()).unwrap();
    let wif = |k: &str| PrivateKey::parse(faucet["keys"][k]["private"].as_str().unwrap()).unwrap();
    let (faucet_active, faucet_owner) = (wif("active_key"), wif("owner_key"));
    let (ka, kb, kv) = (key(&dir, "a"), key(&dir, "b"), key(&dir, "v"));

    // 1. Trocar as chaves de A (que vieram do servidor do faucet) por chaves geradas aqui.
    let a_info = chain::get_account(NODE, A).unwrap();
    let a_active = &a_info.permissions.iter().find(|p| p.name == "active").unwrap().keys;
    let ka_pub = ka.public().to_legacy();
    if !a_active.contains(&ka_pub) {
        println!("1. troca de chaves de {A}");
        push(A, "active", vec![delegate(A, A, "5.00000000 WAX", "50.00000000 WAX")], &faucet_active);
        push(A, "owner", vec![
            updateauth(A, "active", "owner", 1, &[&ka.public()], &[]),
            updateauth(A, "owner", "", 1, &[&ka.public()], &[]),
        ], &faucet_owner);
    }

    // 2. Criar B e V; V passa a ser 2 de (A@active, B@active).
    if !exists(B) {
        println!("2. cria {B}");
        push(A, "active", vec![
            newaccount(A, B, &kb.public(), &kb.public()),
            buyram(A, B, 4000),
            delegate(A, B, "2.00000000 WAX", "20.00000000 WAX"),
        ], &ka);
    }
    if !exists(V) {
        println!("2. cria {V}");
        push(A, "active", vec![
            newaccount(A, V, &kv.public(), &kv.public()),
            buyram(A, V, 4000),
            delegate(A, V, "1.00000000 WAX", "1.00000000 WAX"),
            transfer(A, V, "10.00000000 WAX"),
        ], &ka);
        push(V, "owner", vec![updateauth(V, "active", "owner", 2, &[], &[(A, "active"), (B, "active")])], &kv);
    }

    // 3. Plano: pede A e B.
    let plan = msig::plan_for(NODE, V, "active").unwrap();
    println!("3. plano {plan:?}");
    assert!(plan.can_propose);
    assert_eq!(plan.requested, [format!("{A}@active"), format!("{B}@active")]);

    // 4. Propor (como A): tira 1 WAX de V para A, válida por 7 dias.
    let name = msig::random_name();
    let before = balance(V);
    let actions = [MsigInnerAction::Typed {
        request: ActionRequest::TokenTransfer {
            contract: "eosio.token".into(), from: V.into(), to: A.into(),
            quantity: "1.00000000 WAX".into(), memo: "lastro msig e2e".into(),
        },
    }];
    let proposed = msig::prepare_propose(NODE, CHAIN_ID, A, "active", V, "active", &actions, &name, msig::DEFAULT_EXPIRE).unwrap();
    println!("4. propose {A}/{name} hash {}", proposed.proposal_hash);
    send(&proposed.prepared, &ka);

    let p = msig::proposal(NODE, CHAIN_ID, A, &name).unwrap();
    assert_eq!(p.proposal_hash, proposed.proposal_hash, "a proposta na rede é a que foi revisada");
    assert!(!p.executable && p.requested.len() == 2);

    // 5. Aprovar com A e com B, cada um com o hash; depois disso a prévia diz que dá para executar.
    for (who, k) in [(A, &ka), (B, &kb)] {
        let op = MsigOp::Approve { proposer: A.into(), proposal_name: name.clone(), proposal_hash: p.proposal_hash.clone() };
        let m = msig::prepare(NODE, CHAIN_ID, who, "active", &op).unwrap();
        assert_eq!(m.proposal_hash, p.proposal_hash);
        println!("5. approve por {who}");
        send(&m.prepared, k);
    }
    let p = msig::proposal(NODE, CHAIN_ID, A, &name).unwrap();
    println!("   aprovadas {:?} limiar {:?}", p.provided.iter().map(|a| &a.level).collect::<Vec<_>>(),
        p.auth.iter().map(|s| (s.approved_weight, s.threshold)).collect::<Vec<_>>());
    assert!(p.executable, "a prévia deveria permitir executar");

    // 6. Um approve com hash errado é recusado pela própria rede (montado à mão, sem a checagem do núcleo).
    let bad = msig::pack_approve(n(A), n(&name), msig::Level::new(B, "active").unwrap(), Some(&[0u8; 32]));
    let info = chain::checked_info(NODE, CHAIN_ID).unwrap();
    let mut act = action("eosio.msig", "approve", Writer::new());
    act.data = bad;
    let prepared = chain::prepare_built(&info, B, "active", vec![act], 120).unwrap();
    let err = chain::broadcast(NODE, &lastro_core::sign_with(&prepared, &kb).unwrap()).unwrap_err();
    println!("6. approve com hash errado recusado: {err}");

    // 7. Executar (como B) e conferir o saldo e que a proposta sumiu.
    let op = MsigOp::Exec { proposer: A.into(), proposal_name: name.clone(), proposal_hash: p.proposal_hash.clone() };
    let m = msig::prepare(NODE, CHAIN_ID, B, "active", &op).unwrap();
    println!("7. exec por {B}");
    send(&m.prepared, &kb);
    std::thread::sleep(std::time::Duration::from_secs(3));
    let after = balance(V);
    println!("   saldo de {V}: {before} -> {after}");
    assert_ne!(before, after);
    assert!(msig::proposal(NODE, CHAIN_ID, A, &name).is_err(), "a proposta deveria ter saído da tabela");

    // 8. Propor de novo e cancelar como proponente.
    let name2 = msig::random_name();
    let proposed = msig::prepare_propose(NODE, CHAIN_ID, A, "active", V, "active", &actions, &name2, msig::MIN_EXPIRE).unwrap();
    send(&proposed.prepared, &ka);
    let m = msig::prepare(NODE, CHAIN_ID, A, "active", &MsigOp::Cancel { proposer: A.into(), proposal_name: name2.clone() }).unwrap();
    println!("8. cancel {A}/{name2}");
    send(&m.prepared, &ka);
    assert!(msig::proposal(NODE, CHAIN_ID, A, &name2).is_err());
}

/// Deixa uma proposta aberta (1 de 2: só A aprova) para as capturas de tela. Transmite no testnet.
///   cargo test --test msig_testnet open_proposal -- --ignored --nocapture
#[test]
#[ignore]
fn open_proposal_for_screenshots() {
    std::env::set_var("LASTRO_KEYCHAIN_SERVICE", "app.lastro.wallet.dev.msig");
    let a_info = chain::get_account(NODE, A).unwrap();
    let public = a_info.permissions.iter().find(|p| p.name == "active").unwrap().keys[0].clone();
    let ka = vault::load(&public).unwrap();
    let name = msig::random_name();
    let actions = [MsigInnerAction::Typed {
        request: ActionRequest::TokenTransfer {
            contract: "eosio.token".into(), from: V.into(), to: A.into(),
            quantity: "1.00000000 WAX".into(), memo: "lastro screenshots".into(),
        },
    }];
    let proposed = msig::prepare_propose(NODE, CHAIN_ID, A, "active", V, "active", &actions, &name, msig::DEFAULT_EXPIRE).unwrap();
    send(&proposed.prepared, &ka);
    let op = MsigOp::Approve { proposer: A.into(), proposal_name: name.clone(), proposal_hash: proposed.proposal_hash.clone() };
    send(&msig::prepare(NODE, CHAIN_ID, A, "active", &op).unwrap().prepared, &ka);
    let p = msig::proposal(NODE, CHAIN_ID, A, &name).unwrap();
    println!("open proposal {A}/{name}: {:?}", p.auth.iter().map(|s| (s.approved_weight, s.threshold)).collect::<Vec<_>>());
    assert!(!p.executable);
}

/// Acrescenta uma chave gerada no celular (app de teste) a lastromsig1b@active, para aprovar e
/// executar pelos botões com a digital. A chave do Mac continua valendo. Transmite no testnet.
///   LASTRO_PHONE_KEY=EOS... cargo test --test msig_testnet add_phone_key -- --ignored --nocapture
#[test]
#[ignore]
fn add_phone_key_to_b() {
    std::env::set_var("LASTRO_KEYCHAIN_SERVICE", "app.lastro.wallet.dev.msig");
    let phone = PublicKey::parse(&std::env::var("LASTRO_PHONE_KEY").expect("LASTRO_PHONE_KEY")).unwrap();
    let b_info = chain::get_account(NODE, B).unwrap();
    let current = b_info.permissions.iter().find(|p| p.name == "active").unwrap().keys.clone();
    let has_phone = current.contains(&phone.to_legacy());
    let kb = vault::load(&current[0]).unwrap();
    // B não tinha WAX: 1 WAX de A, para os pedidos de site no celular poderem transferir.
    if balance(B).is_empty() {
        let a_info = chain::get_account(NODE, A).unwrap();
        let ka = vault::load(&a_info.permissions.iter().find(|p| p.name == "active").unwrap().keys[0]).unwrap();
        push(A, "active", vec![transfer(A, B, "1.00000000 WAX")], &ka);
    }
    if has_phone {
        println!("a chave do celular já está em {B}@active; saldo {}", balance(B));
        return;
    }
    let mut keys = vec![kb.public(), phone];
    keys.sort_by(|x, y| x.0.cmp(&y.0));
    let refs: Vec<&PublicKey> = keys.iter().collect();
    push(B, "owner", vec![updateauth(B, "active", "owner", 1, &refs, &[])], &kb);
    let after = chain::get_account(NODE, B).unwrap();
    println!("{B}@active: {:?}", after.permissions.iter().find(|p| p.name == "active").unwrap().keys);
}
