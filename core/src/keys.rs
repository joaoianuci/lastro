//! Chaves K1 (secp256k1) no formato Antelope e assinatura canônica.
//! A matemática da curva vem de `k256` (RustCrypto); aqui só há codificação e a regra canônica.

use crate::error::{CoreError, Result};
use k256::ecdsa::hazmat::SignPrimitive;
use k256::ecdsa::{RecoveryId, Signature, SigningKey, VerifyingKey};
use k256::FieldBytes;
use ripemd::Ripemd160;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

fn ripemd_check(data: &[u8], suffix: &[u8]) -> [u8; 4] {
    let mut h = Ripemd160::new();
    h.update(data);
    h.update(suffix);
    let out = h.finalize();
    [out[0], out[1], out[2], out[3]]
}

fn sha256d_check(data: &[u8]) -> [u8; 4] {
    let a = Sha256::digest(data);
    let b = Sha256::digest(a);
    [b[0], b[1], b[2], b[3]]
}

fn b58_decode(s: &str) -> Result<Zeroizing<Vec<u8>>> {
    bs58::decode(s)
        .into_vec()
        .map(Zeroizing::new)
        .map_err(|_| CoreError::InvalidKey("base58 inválido".into()))
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PublicKey(pub [u8; 33]);

impl PublicKey {
    /// Aceita `PUB_K1_...` e o formato antigo `EOS...`.
    pub fn parse(s: &str) -> Result<PublicKey> {
        let (body, suffix): (&str, &[u8]) = if let Some(rest) = s.strip_prefix("PUB_K1_") {
            (rest, b"K1")
        } else if s.starts_with("PUB_") {
            return Err(CoreError::InvalidKey("só chaves K1 são aceitas por enquanto".into()));
        } else if s.len() > 50 && s.is_char_boundary(s.len() - 50) {
            // formato antigo: prefixo de rede (EOS, por exemplo) + 50 caracteres base58
            (&s[s.len() - 50..], b"")
        } else {
            return Err(CoreError::InvalidKey("formato de chave pública desconhecido".into()));
        };
        let raw = b58_decode(body)?;
        if raw.len() != 37 {
            return Err(CoreError::InvalidKey("tamanho de chave pública errado".into()));
        }
        if ripemd_check(&raw[..33], suffix) != raw[33..] {
            return Err(CoreError::InvalidKey("checksum da chave pública não confere".into()));
        }
        let mut key = [0u8; 33];
        key.copy_from_slice(&raw[..33]);
        VerifyingKey::from_sec1_bytes(&key)
            .map_err(|_| CoreError::InvalidKey("ponto fora da curva".into()))?;
        Ok(PublicKey(key))
    }

    pub fn to_modern(&self) -> String {
        let mut v = self.0.to_vec();
        v.extend_from_slice(&ripemd_check(&self.0, b"K1"));
        format!("PUB_K1_{}", bs58::encode(v).into_string())
    }

    pub fn to_legacy(&self) -> String {
        let mut v = self.0.to_vec();
        v.extend_from_slice(&ripemd_check(&self.0, b""));
        format!("EOS{}", bs58::encode(v).into_string())
    }
}

/// Chave privada K1. `SigningKey` apaga o segredo da memória ao ser descartada.
pub struct PrivateKey(SigningKey);

impl PrivateKey {
    pub fn generate() -> PrivateKey {
        PrivateKey(SigningKey::random(&mut rand_core::OsRng))
    }

    pub fn from_bytes(b: &[u8]) -> Result<PrivateKey> {
        SigningKey::from_slice(b)
            .map(PrivateKey)
            .map_err(|_| CoreError::InvalidKey("chave privada inválida".into()))
    }

    pub fn to_bytes(&self) -> Zeroizing<[u8; 32]> {
        let mut out = Zeroizing::new([0u8; 32]);
        let mut fb = self.0.to_bytes();
        out.copy_from_slice(&fb);
        fb.zeroize();
        out
    }

    /// Aceita WIF (`5...`) e `PVT_K1_...`.
    pub fn parse(s: &str) -> Result<PrivateKey> {
        let s = s.trim();
        if let Some(rest) = s.strip_prefix("PVT_K1_") {
            let raw = b58_decode(rest)?;
            if raw.len() != 36 || ripemd_check(&raw[..32], b"K1") != raw[32..] {
                return Err(CoreError::InvalidKey("checksum da chave privada não confere".into()));
            }
            return Self::from_bytes(&raw[..32]);
        }
        if s.starts_with("PVT_") {
            return Err(CoreError::InvalidKey("só chaves K1 são aceitas por enquanto".into()));
        }
        let raw = b58_decode(s)?;
        if raw.len() != 37 || raw[0] != 0x80 || sha256d_check(&raw[..33]) != raw[33..] {
            return Err(CoreError::InvalidKey("chave privada WIF inválida".into()));
        }
        Self::from_bytes(&raw[1..33])
    }

    pub fn public(&self) -> PublicKey {
        let point = self.0.verifying_key().to_encoded_point(true);
        let mut key = [0u8; 33];
        key.copy_from_slice(point.as_bytes());
        PublicKey(key)
    }

    /// Assina um digest de 32 bytes e devolve a assinatura compacta de 65 bytes
    /// (`recid + 31`, r, s) na forma canônica que os nós Antelope exigem.
    pub fn sign_digest(&self, digest: &[u8; 32]) -> Result<[u8; 65]> {
        let z: FieldBytes = (*digest).into();
        let expected = *self.0.verifying_key();
        for nonce in 0u32..64 {
            // RFC 6979 determinístico; o contador entra como dado extra até sair canônica.
            let mut ad = [0u8; 32];
            ad[..4].copy_from_slice(&nonce.to_le_bytes());
            let extra: &[u8] = if nonce == 0 { &[] } else { &ad };
            let (mut sig, recid): (Signature, Option<RecoveryId>) = self
                .0
                .as_nonzero_scalar()
                .try_sign_prehashed_rfc6979::<Sha256>(&z, extra)
                .map_err(|e| CoreError::Signing(e.to_string()))?;
            let mut recid = recid.ok_or_else(|| CoreError::Signing("sem recovery id".into()))?;
            if let Some(low) = sig.normalize_s() {
                sig = low;
                recid = RecoveryId::new(!recid.is_y_odd(), recid.is_x_reduced());
            }
            let rs = sig.to_bytes();
            if !is_canonical(&rs) {
                continue;
            }
            // Só devolve uma assinatura que recupera exatamente a nossa chave pública.
            let recovered = VerifyingKey::recover_from_prehash(digest, &sig, recid)
                .map_err(|e| CoreError::Signing(e.to_string()))?;
            if recovered != expected {
                return Err(CoreError::Signing("assinatura não recupera a chave".into()));
            }
            let mut out = [0u8; 65];
            out[0] = recid.to_byte() + 27 + 4;
            out[1..].copy_from_slice(&rs);
            return Ok(out);
        }
        Err(CoreError::Signing("não foi possível gerar assinatura canônica".into()))
    }
}

/// Regra canônica do Antelope para r e s (64 bytes).
pub fn is_canonical(rs: &[u8]) -> bool {
    rs[0] & 0x80 == 0
        && !(rs[0] == 0 && rs[1] & 0x80 == 0)
        && rs[32] & 0x80 == 0
        && !(rs[32] == 0 && rs[33] & 0x80 == 0)
}

pub fn signature_to_string(sig: &[u8; 65]) -> String {
    let mut v = sig.to_vec();
    v.extend_from_slice(&ripemd_check(sig, b"K1"));
    format!("SIG_K1_{}", bs58::encode(v).into_string())
}

/// Recupera a chave pública de uma `SIG_K1_...` sobre um digest (para conferência).
pub fn recover(sig_str: &str, digest: &[u8; 32]) -> Result<PublicKey> {
    let body = sig_str
        .strip_prefix("SIG_K1_")
        .ok_or_else(|| CoreError::InvalidKey("assinatura sem prefixo SIG_K1_".into()))?;
    let raw = b58_decode(body)?;
    if raw.len() != 69 || ripemd_check(&raw[..65], b"K1") != raw[65..] {
        return Err(CoreError::InvalidKey("assinatura inválida".into()));
    }
    let recid = RecoveryId::from_byte(raw[0].wrapping_sub(31))
        .ok_or_else(|| CoreError::InvalidKey("recovery id inválido".into()))?;
    let sig = Signature::from_slice(&raw[1..65])
        .map_err(|_| CoreError::InvalidKey("assinatura inválida".into()))?;
    let vk = VerifyingKey::recover_from_prehash(digest, &sig, recid)
        .map_err(|_| CoreError::InvalidKey("não foi possível recuperar a chave".into()))?;
    let mut key = [0u8; 33];
    key.copy_from_slice(vk.to_encoded_point(true).as_bytes());
    Ok(PublicKey(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Par de desenvolvimento público e conhecido do EOSIO (não guarda valor).
    const DEV_WIF: &str = "5KQwrPbwdL6PhXujxW37FSSQZ1JiwsST4cqQzDeyXtP79zkvFD3";
    const DEV_PUB: &str = "EOS6MRyAjQq8ud7hVNYcfnVPJqcVpscN5So8BhtHuGYqET5GDW5CV";

    #[test]
    fn known_keypair() {
        let k = PrivateKey::parse(DEV_WIF).unwrap();
        assert_eq!(k.public().to_legacy(), DEV_PUB);
        let modern = k.public().to_modern();
        assert_eq!(PublicKey::parse(&modern).unwrap(), PublicKey::parse(DEV_PUB).unwrap());
    }

    #[test]
    fn rejects_bad_keys() {
        assert!(PrivateKey::parse("5KQwrPbwdL6PhXujxW37FSSQZ1JiwsST4cqQzDeyXtP79zkvFD4").is_err());
        assert!(PublicKey::parse("EOS6MRyAjQq8ud7hVNYcfnVPJqcVpscN5So8BhtHuGYqET5GDW5CW").is_err());
        assert!(PublicKey::parse("ação").is_err());
        assert!(PrivateKey::parse("").is_err());
    }

    #[test]
    fn sign_is_canonical_and_recovers() {
        let k = PrivateKey::parse(DEV_WIF).unwrap();
        for i in 0u32..300 {
            let digest: [u8; 32] = Sha256::digest(i.to_le_bytes()).into();
            let sig = k.sign_digest(&digest).unwrap();
            assert!(is_canonical(&sig[1..]));
            assert!(sig[0] == 31 || sig[0] == 32);
            let s = signature_to_string(&sig);
            assert_eq!(recover(&s, &digest).unwrap(), k.public());
        }
    }

    #[test]
    fn generated_keys_roundtrip() {
        let k = PrivateKey::generate();
        let again = PrivateKey::from_bytes(&k.to_bytes()[..]).unwrap();
        assert_eq!(k.public(), again.public());
    }
}
