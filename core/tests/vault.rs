//! Ida e volta no Keychain do macOS com uma chave descartável.
//! Rodar com: cargo test --test vault -- --ignored

use lastro_core::{keys, vault};

#[test]
#[ignore]
fn keychain_roundtrip() {
    std::env::set_var("LASTRO_KEYCHAIN_SERVICE", "app.lastro.wallet.dev.tests");
    let key = keys::PrivateKey::generate();
    let public = vault::save(&key).unwrap().to_legacy();
    assert!(vault::contains(&public));

    let loaded = vault::load(&public).unwrap();
    let digest = [7u8; 32];
    let sig = loaded.sign_digest(&digest).unwrap();
    let recovered = keys::recover(&keys::signature_to_string(&sig), &digest).unwrap();
    assert_eq!(recovered.to_legacy(), public);

    // Salvar de novo a mesma chave não pode falhar (reimportação).
    vault::save(&key).unwrap();

    vault::delete(&public).unwrap();
    assert!(!vault::contains(&public));
    assert!(vault::load(&public).is_err());
}
