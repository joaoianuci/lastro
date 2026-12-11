//! Cofre de chaves privadas no Keychain do macOS.
//! A chave privada entra uma vez (importação ou geração) e nunca mais sai do núcleo Rust:
//! a interface só conhece a chave pública.

use crate::error::{CoreError, Result};
use crate::keys::{PrivateKey, PublicKey};

const SERVICE: &str = "app.lastro.wallet.keys";
const DEV_PREFIX: &str = "app.lastro.wallet.dev";

/// Serviço do Keychain. Execuções de desenvolvimento e teste usam um serviço separado
/// (`LASTRO_KEYCHAIN_SERVICE=app.lastro.wallet.dev…`) para nunca tocar nas chaves reais.
fn service() -> String {
    match std::env::var("LASTRO_KEYCHAIN_SERVICE") {
        Ok(s) if s.starts_with(DEV_PREFIX) => s,
        _ => SERVICE.to_string(),
    }
}

#[cfg(target_os = "macos")]
mod store {
    use super::*;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    fn err(e: security_framework::base::Error) -> CoreError {
        CoreError::Keychain(e.to_string())
    }
    pub fn set(account: &str, secret: &[u8]) -> Result<()> {
        set_generic_password(&service(), account, secret).map_err(err)
    }
    pub fn get(account: &str) -> Result<Vec<u8>> {
        get_generic_password(&service(), account).map_err(err)
    }
    pub fn delete(account: &str) -> Result<()> {
        delete_generic_password(&service(), account).map_err(err)
    }
}

#[cfg(not(target_os = "macos"))]
mod store {
    use super::*;
    fn no() -> CoreError {
        CoreError::Keychain("cofre disponível só no macOS".into())
    }
    pub fn set(_: &str, _: &[u8]) -> Result<()> {
        Err(no())
    }
    pub fn get(_: &str) -> Result<Vec<u8>> {
        Err(no())
    }
    pub fn delete(_: &str) -> Result<()> {
        Err(no())
    }
}

fn label(public: &PublicKey) -> String {
    public.to_legacy()
}

pub fn save(key: &PrivateKey) -> Result<PublicKey> {
    let public = key.public();
    store::set(&label(&public), &key.to_bytes()[..])?;
    Ok(public)
}

pub fn load(public_key: &str) -> Result<PrivateKey> {
    let public = PublicKey::parse(public_key)?;
    let raw = zeroize::Zeroizing::new(store::get(&label(&public))?);
    let key = PrivateKey::from_bytes(&raw)?;
    if key.public() != public {
        return Err(CoreError::Keychain("a chave guardada não corresponde à chave pública".into()));
    }
    Ok(key)
}

pub fn contains(public_key: &str) -> bool {
    load(public_key).is_ok()
}

pub fn delete(public_key: &str) -> Result<()> {
    let public = PublicKey::parse(public_key)?;
    store::delete(&label(&public))
}
