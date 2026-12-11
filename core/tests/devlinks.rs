//! Gera material para testar a tela de pedidos no app de desenvolvimento:
//! uma chave descartável no Keychain de desenvolvimento e links esr:// de exemplo.
//! Rodar com: cargo test --test devlinks -- --ignored --nocapture

use base64::Engine;
use lastro_core::ser::{name_to_u64, Writer};
use lastro_core::{keys, vault};

const WAX_TESTNET: &str = "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12";

fn link(version: u8, w: Writer) -> String {
    let mut v = vec![version];
    v.extend_from_slice(&w.buf);
    format!("esr://{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v))
}

fn chain(w: &mut Writer) {
    w.varuint(1);
    w.buf.extend_from_slice(&hex::decode(WAX_TESTNET).unwrap());
}

#[test]
#[ignore]
fn print_dev_material() {
    std::env::set_var("LASTRO_KEYCHAIN_SERVICE", "app.lastro.wallet.dev.ui");
    let n = |x: &str| name_to_u64(x).unwrap();
    let public = vault::save(&keys::PrivateKey::generate()).unwrap().to_legacy();
    println!("PUBKEY {public}");

    // login (identidade v3), sem endereço de resposta
    let mut w = Writer::new();
    chain(&mut w);
    w.varuint(3);
    w.u64(n("lojadeteste"));
    w.u8(0);
    w.u8(0);
    w.string("");
    w.varuint(1);
    w.string("scope");
    w.bytes(b"Test Store");
    println!("LOGIN {}", link(3, w));

    // duas ações: enviar 2 NFTs a um contrato e 1.5 WAX
    let mut nft = Writer::new();
    nft.u64(1);
    nft.u64(n("atomicmarket"));
    nft.varuint(2);
    nft.u64(1099511627776);
    nft.u64(1099511627777);
    nft.string("deposit");
    let mut pay = Writer::new();
    pay.u64(1);
    pay.u64(n("atomicmarket"));
    pay.i64(150_000_000);
    pay.u64(0x0000_0000_5841_5708); // 8,WAX
    pay.string("deposit");
    let mut w = Writer::new();
    chain(&mut w);
    w.varuint(1);
    w.varuint(2);
    for (contract, data) in [("atomicassets", &nft), ("eosio.token", &pay)] {
        w.u64(n(contract));
        w.u64(n("transfer"));
        w.varuint(1);
        w.u64(1);
        w.u64(2);
        w.bytes(&data.buf);
    }
    w.u8(0);
    w.string("");
    w.varuint(0);
    println!("TX {}", link(2, w));

    // pedido perigoso: trocar a chave da conta
    let mut d = Writer::new();
    d.u64(1);
    d.u64(n("active"));
    d.u64(n("owner"));
    d.u32(1);
    d.varuint(1);
    d.u8(0);
    d.buf.extend_from_slice(&keys::PrivateKey::generate().public().0);
    d.u16(1);
    d.varuint(0);
    d.varuint(0);
    let mut w = Writer::new();
    chain(&mut w);
    w.varuint(0);
    w.u64(n("eosio"));
    w.u64(n("updateauth"));
    w.varuint(1);
    w.u64(1);
    w.u64(2);
    w.bytes(&d.buf);
    w.u8(0);
    w.string("");
    w.varuint(0);
    println!("TAKEOVER {}", link(2, w));
}

/// Links para provar no celular, pelos botões: login e uma transferência pequena no WAX Testnet
/// que o próprio app transmite (flag broadcast). O assinante é o placeholder do ESR (a conta escolhida).
#[test]
#[ignore]
fn print_phone_links() {
    let n = |x: &str| name_to_u64(x).unwrap();
    let mut w = Writer::new();
    chain(&mut w);
    w.varuint(3);
    w.u64(n("lojadeteste"));
    w.u8(0);
    w.u8(0);
    w.string("");
    w.varuint(1);
    w.string("scope");
    w.bytes(b"Lastro button test");
    println!("LOGIN {}", link(3, w));

    let mut pay = Writer::new();
    pay.u64(1);
    pay.u64(n("lastromsig1a"));
    pay.i64(10_000); // 0.00010000 WAX
    pay.u64(0x0000_0000_5841_5708); // 8,WAX
    pay.string("lastro esr button test");
    let mut w = Writer::new();
    chain(&mut w);
    w.varuint(0); // uma ação
    w.u64(n("eosio.token"));
    w.u64(n("transfer"));
    w.varuint(1);
    w.u64(1);
    w.u64(2);
    w.bytes(&pay.buf);
    w.u8(1); // broadcast
    w.string("");
    w.varuint(0);
    println!("TX {}", link(2, w));
}
