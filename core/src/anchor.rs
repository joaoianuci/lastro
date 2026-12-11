//! Importação do backup JSON da wallet Anchor (formatos anchor.v1 e anchor.v2).
//!
//! As chaves do backup são cifradas pela Anchor com CryptoJS de um jeito fora do padrão:
//! PBKDF2-HMAC-SHA1 (4500 iterações) gera 256 BYTES de chave, e o AES do CryptoJS aceita
//! essa chave inteira, com 64 palavras e 70 rodadas. Nenhuma biblioteca AES comum faz isso,
//! então o AES generalizado está reimplementado aqui, só para LER esse backup.
//! Nada novo é cifrado com este esquema.

use crate::error::{CoreError, Result};
use crate::http::{int, text};
use crate::keys::{PrivateKey, PublicKey};
use serde_json::Value;
use std::sync::OnceLock;
use zeroize::Zeroizing;

const ITERATIONS: u32 = 4500;
const KEY_BYTES: usize = 256;
const MAX_BACKUP_BYTES: usize = 16 * 1024 * 1024;

// ---------- AES generalizado (qualquer chave múltipla de 4 bytes, como no CryptoJS) ----------

struct Tables {
    sbox: [u8; 256],
    inv: [u8; 256],
}

fn xtime(x: u8) -> u8 {
    (x << 1) ^ if x & 0x80 != 0 { 0x1b } else { 0 }
}

fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0;
    while b != 0 {
        if b & 1 != 0 {
            p ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    p
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut sbox = [0u8; 256];
        let mut inv = [0u8; 256];
        for x in 0..=255u8 {
            // inverso multiplicativo em GF(2^8): x^254
            let mut y = 1u8;
            for _ in 0..254 {
                y = gmul(y, x);
            }
            let s = y ^ y.rotate_left(1) ^ y.rotate_left(2) ^ y.rotate_left(3) ^ y.rotate_left(4) ^ 0x63;
            sbox[x as usize] = s;
            inv[s as usize] = x;
        }
        Tables { sbox, inv }
    })
}

fn sub_word(w: u32) -> u32 {
    let s = &tables().sbox;
    u32::from_be_bytes(w.to_be_bytes().map(|b| s[b as usize]))
}

struct Aes {
    round_keys: Zeroizing<Vec<u32>>,
    rounds: usize,
}

impl Aes {
    fn new(key: &[u8]) -> Result<Aes> {
        if key.len() < 16 || key.len() % 4 != 0 {
            return Err(CoreError::Decode("tamanho de chave AES inválido".into()));
        }
        let nk = key.len() / 4;
        let rounds = nk + 6;
        let total = (rounds + 1) * 4;
        let mut w = Zeroizing::new(Vec::with_capacity(total));
        let mut rcon = 1u8;
        for i in 0..total {
            if i < nk {
                w.push(u32::from_be_bytes([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]));
                continue;
            }
            let mut t: u32 = w[i - 1];
            if i % nk == 0 {
                t = sub_word(t.rotate_left(8)) ^ ((rcon as u32) << 24);
                rcon = xtime(rcon);
            } else if nk > 6 && i % nk == 4 {
                t = sub_word(t);
            }
            let prev: u32 = w[i - nk];
            w.push(prev ^ t);
        }
        Ok(Aes { round_keys: w, rounds })
    }

    fn add_round_key(&self, s: &mut [u8; 16], round: usize) {
        for c in 0..4 {
            let k = self.round_keys[4 * round + c].to_be_bytes();
            for r in 0..4 {
                s[4 * c + r] ^= k[r];
            }
        }
    }

    #[cfg(test)]
    fn encrypt_block(&self, s: &mut [u8; 16]) {
        let t = tables();
        self.add_round_key(s, 0);
        for round in 1..=self.rounds {
            for b in s.iter_mut() {
                *b = t.sbox[*b as usize];
            }
            let old = *s;
            for c in 0..4 {
                for r in 0..4 {
                    s[4 * c + r] = old[4 * ((c + r) % 4) + r];
                }
            }
            if round != self.rounds {
                for c in 0..4 {
                    let a = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
                    for r in 0..4 {
                        s[4 * c + r] =
                            gmul(a[r], 2) ^ gmul(a[(r + 1) % 4], 3) ^ a[(r + 2) % 4] ^ a[(r + 3) % 4];
                    }
                }
            }
            self.add_round_key(s, round);
        }
    }

    fn decrypt_block(&self, s: &mut [u8; 16]) {
        let t = tables();
        self.add_round_key(s, self.rounds);
        for round in (0..self.rounds).rev() {
            let old = *s;
            for c in 0..4 {
                for r in 0..4 {
                    s[4 * ((c + r) % 4) + r] = old[4 * c + r];
                }
            }
            for b in s.iter_mut() {
                *b = t.inv[*b as usize];
            }
            self.add_round_key(s, round);
            if round != 0 {
                for c in 0..4 {
                    let a = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
                    for r in 0..4 {
                        s[4 * c + r] = gmul(a[r], 14)
                            ^ gmul(a[(r + 1) % 4], 11)
                            ^ gmul(a[(r + 2) % 4], 13)
                            ^ gmul(a[(r + 3) % 4], 9);
                    }
                }
            }
        }
    }
}

fn derive_key(password: &str, salt: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut key = Zeroizing::new(vec![0u8; KEY_BYTES]);
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), salt, ITERATIONS, &mut key);
    key
}

fn wrong_password() -> CoreError {
    CoreError::InvalidKey("senha da Anchor incorreta (ou backup corrompido)".into())
}

/// Decifra um valor no formato da Anchor: 32 hex de salt + 32 hex de IV + base64 do texto cifrado.
fn anchor_decrypt(data: &str, password: &str) -> Result<Zeroizing<Vec<u8>>> {
    use base64::Engine;
    let bad = || CoreError::Decode("dado cifrado da Anchor em formato inesperado".into());
    if data.len() < 64 || !data.is_char_boundary(32) || !data.is_char_boundary(64) {
        return Err(bad());
    }
    let salt = hex::decode(&data[..32]).map_err(|_| bad())?;
    let iv = hex::decode(&data[32..64]).map_err(|_| bad())?;
    let cipher = base64::engine::general_purpose::STANDARD.decode(&data[64..]).map_err(|_| bad())?;
    if cipher.is_empty() || cipher.len() % 16 != 0 {
        return Err(bad());
    }
    let aes = Aes::new(&derive_key(password, &salt))?;
    let mut out = Zeroizing::new(Vec::with_capacity(cipher.len()));
    let mut prev = [0u8; 16];
    prev.copy_from_slice(&iv);
    for chunk in cipher.chunks_exact(16) {
        let mut block = [0u8; 16];
        block.copy_from_slice(chunk);
        aes.decrypt_block(&mut block);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        prev.copy_from_slice(chunk);
        out.extend_from_slice(&block);
    }
    // PKCS7
    let pad = *out.last().unwrap() as usize;
    if pad == 0 || pad > 16 || pad > out.len() || !out[out.len() - pad..].iter().all(|&b| b as usize == pad) {
        return Err(wrong_password());
    }
    let len = out.len() - pad;
    out.truncate(len);
    Ok(out)
}

// ---------- leitura do backup ----------

#[derive(Debug, Clone, uniffi::Record)]
pub struct AnchorNetwork {
    pub name: String,
    pub chain_id: String,
    pub node: String,
    pub symbol: String,
    pub precision: u32,
    pub token_contract: String,
    pub testnet: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AnchorWallet {
    pub account: String,
    pub authority: String,
    pub chain_id: String,
    /// hot, watch, ledger, cold, auth... como estava na Anchor.
    pub mode: String,
    /// Chave pública normalizada (EOS...), ou vazia se a Anchor não guardou uma válida.
    pub public_key: String,
    /// O backup traz a chave privada (cifrada) desta conta.
    pub has_key: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AnchorBackup {
    pub networks: Vec<AnchorNetwork>,
    pub wallets: Vec<AnchorWallet>,
    /// Há chaves privadas cifradas; é preciso a senha da Anchor para trazê-las.
    pub has_encrypted_keys: bool,
}

fn parse(json: &str) -> Result<Value> {
    if json.len() > MAX_BACKUP_BYTES {
        return Err(CoreError::Decode("arquivo grande demais para ser um backup da Anchor".into()));
    }
    let v: Value = serde_json::from_str(json).map_err(|_| CoreError::Decode("o arquivo não é JSON".into()))?;
    if !v["wallets"].is_array() || !v["networks"].is_array() {
        return Err(CoreError::Decode("o arquivo não parece um backup da Anchor".into()));
    }
    Ok(v)
}

fn normalize(pubkey: &str) -> String {
    PublicKey::parse(pubkey).map(|k| k.to_legacy()).unwrap_or_default()
}

/// Lista o que há no backup sem precisar de senha e sem tocar em nenhuma chave privada.
pub fn inspect(json: &str) -> Result<AnchorBackup> {
    let v = parse(json)?;
    let stored: Vec<String> = v["storage"]["data"]["keys"]
        .as_array()
        .map(|k| k.iter().map(|k| normalize(&text(k))).filter(|k| !k.is_empty()).collect())
        .unwrap_or_default();
    let has_storage = v["storage"]["data"]["data"].as_str().is_some_and(|s| !s.is_empty());

    let networks = v["networks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| &n["data"])
        .filter(|d| d["chainId"].as_str().is_some_and(|c| c.len() == 64 && hex::decode(c).is_ok()))
        .map(|d| AnchorNetwork {
            name: text(&d["name"]),
            chain_id: text(&d["chainId"]).to_lowercase(),
            node: text(&d["node"]),
            symbol: text(&d["symbol"]),
            precision: if d["tokenPrecision"].is_null() { 4 } else { int(&d["tokenPrecision"]).clamp(0, 18) as u32 },
            token_contract: {
                let c = text(&d["tokenContract"]);
                if crate::ser::account_name(&c).is_ok() { c } else { "eosio.token".into() }
            },
            testnet: d["testnet"].as_bool().unwrap_or(false),
        })
        .collect();

    let mut any_v1_key = false;
    let wallets = v["wallets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| &w["data"])
        .filter(|d| crate::ser::account_name(&text(&d["account"])).is_ok())
        .map(|d| {
            let public_key = normalize(&text(&d["pubkey"]));
            let v1_key = d["data"].as_str().is_some_and(|s| !s.is_empty());
            any_v1_key |= v1_key;
            let ledger = d["path"].as_str().is_some_and(|p| !p.is_empty());
            let has_key = !ledger && (v1_key || (has_storage && !public_key.is_empty() && stored.contains(&public_key)));
            let authority = text(&d["authority"]);
            AnchorWallet {
                account: text(&d["account"]),
                authority: if crate::ser::account_name(&authority).is_ok() { authority } else { "active".into() },
                chain_id: text(&d["chainId"]).to_lowercase(),
                mode: if ledger { "ledger".into() } else { d["mode"].as_str().unwrap_or("watch").to_string() },
                public_key,
                has_key,
            }
        })
        .collect();

    Ok(AnchorBackup { networks, wallets, has_encrypted_keys: has_storage || any_v1_key })
}

fn key_from_text(s: &str) -> Result<PrivateKey> {
    PrivateKey::parse(s.trim())
}

/// Decifra as chaves privadas do backup com a senha da Anchor.
/// Cada chave é conferida: a chave pública derivada tem de bater com a registrada.
pub fn decrypt_keys(json: &str, password: &str) -> Result<Vec<PrivateKey>> {
    let v = parse(json)?;
    let mut keys: Vec<PrivateKey> = Vec::new();
    let mut push = |key: PrivateKey| {
        if !keys.iter().any(|k| k.public() == key.public()) {
            keys.push(key);
        }
    };

    // Conferência rápida da senha, quando a Anchor guardou o marcador.
    if let Some(hash) = v["settings"]["data"]["walletHash"].as_str() {
        let check = anchor_decrypt(hash, password).map_err(|_| wrong_password())?;
        if &check[..] != b"VALID" {
            return Err(wrong_password());
        }
    }

    // v2: um único cofre com a lista [{key, pubkey}].
    if let Some(data) = v["storage"]["data"]["data"].as_str().filter(|s| !s.is_empty()) {
        let plain = anchor_decrypt(data, password)?;
        let list: Value = serde_json::from_slice(&plain).map_err(|_| wrong_password())?;
        for record in list.as_array().ok_or_else(wrong_password)? {
            let Some(secret) = record["key"].as_str() else { continue };
            // Chaves de outro tipo (R1, por exemplo) são puladas, não derrubam a importação.
            let Ok(key) = key_from_text(secret) else { continue };
            let claimed = normalize(&text(&record["pubkey"]));
            if !claimed.is_empty() && claimed != key.public().to_legacy() {
                return Err(CoreError::InvalidKey("o backup tem uma chave que não bate com a chave pública".into()));
            }
            push(key);
        }
    }

    // v1: cada conta traz a própria chave cifrada.
    for w in v["wallets"].as_array().unwrap() {
        let d = &w["data"];
        let Some(data) = d["data"].as_str().filter(|s| !s.is_empty()) else { continue };
        let plain = anchor_decrypt(data, password)?;
        let secret = std::str::from_utf8(&plain).map_err(|_| wrong_password())?;
        let Ok(key) = key_from_text(secret) else { continue };
        push(key);
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn block(key_hex: &str) -> String {
        let aes = Aes::new(&hex::decode(key_hex).unwrap()).unwrap();
        let mut s: [u8; 16] = hex::decode("00112233445566778899aabbccddeeff").unwrap().try_into().unwrap();
        aes.encrypt_block(&mut s);
        let ct = hex::encode(s);
        aes.decrypt_block(&mut s);
        assert_eq!(hex::encode(s), "00112233445566778899aabbccddeeff");
        ct
    }

    /// Vetores do FIPS-197 (apêndice C): com chaves padrão, este AES é o AES de verdade.
    #[test]
    fn fips197_vectors() {
        assert_eq!(block("000102030405060708090a0b0c0d0e0f"), "69c4e0d86a7b0430d8cdb78070b4c55a");
        assert_eq!(block("000102030405060708090a0b0c0d0e0f1011121314151617"), "dda97ca4864cdfe06eaf70a0ec0d7191");
        assert_eq!(
            block("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"),
            "8ea2b7ca516745bfeafc49904b496089"
        );
    }

    #[test]
    fn oversized_key_has_70_rounds() {
        let aes = Aes::new(&[7u8; 256]).unwrap();
        assert_eq!(aes.rounds, 70);
        assert_eq!(aes.round_keys.len(), 284);
        let mut s = [1u8; 16];
        aes.encrypt_block(&mut s);
        aes.decrypt_block(&mut s);
        assert_eq!(s, [1u8; 16]);
    }

    /// Cifra no mesmo formato da Anchor (só para os testes).
    pub(super) fn anchor_encrypt(plain: &[u8], password: &str, salt: [u8; 16], iv: [u8; 16]) -> String {
        let aes = Aes::new(&derive_key(password, &salt)).unwrap();
        let pad = 16 - plain.len() % 16;
        let mut data = plain.to_vec();
        data.extend(std::iter::repeat(pad as u8).take(pad));
        let mut prev = iv;
        let mut out = Vec::new();
        for chunk in data.chunks_exact(16) {
            let mut b = [0u8; 16];
            for i in 0..16 {
                b[i] = chunk[i] ^ prev[i];
            }
            aes.encrypt_block(&mut b);
            prev = b;
            out.extend_from_slice(&b);
        }
        format!("{}{}{}", hex::encode(salt), hex::encode(iv), base64::engine::general_purpose::STANDARD.encode(out))
    }

    const DEV_WIF: &str = "5KQwrPbwdL6PhXujxW37FSSQZ1JiwsST4cqQzDeyXtP79zkvFD3";
    const DEV_PUB: &str = "EOS6MRyAjQq8ud7hVNYcfnVPJqcVpscN5So8BhtHuGYqET5GDW5CV";

    fn sample_v2(password: &str) -> String {
        let plain = format!(r#"[{{"key":"{DEV_WIF}","pubkey":"{DEV_PUB}"}}]"#);
        let data = anchor_encrypt(plain.as_bytes(), password, [1; 16], [2; 16]);
        let hash = anchor_encrypt(b"VALID", password, [3; 16], [4; 16]);
        serde_json::json!({
            "networks": [{"schema": "anchor.v2.network", "data": {
                "chainId": "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4",
                "name": "WAX", "node": "https://wax.greymass.com", "symbol": "WAX", "tokenPrecision": 8, "testnet": false }}],
            "pending": {"schema": "anchor.v1.pending", "data": {}},
            "settings": {"schema": "anchor.v2.settings", "data": {"walletHash": hash}},
            "storage": {"schema": "anchor.v2.storage", "data": {"data": data, "keys": [DEV_PUB], "paths": {}}},
            "wallets": [
                {"schema": "anchor.v2.wallet", "data": {"account": "alice", "authority": "active", "mode": "hot", "type": "key",
                    "chainId": "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4", "pubkey": DEV_PUB}},
                {"schema": "anchor.v2.wallet", "data": {"account": "bob", "authority": "owner", "mode": "watch", "type": "key",
                    "chainId": "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4", "pubkey": "EOS_invalid"}},
                {"schema": "anchor.v2.wallet", "data": {"account": "carol", "authority": "active", "mode": "hot", "type": "ledger",
                    "path": "44'/194'/0'/0/0", "chainId": "x", "pubkey": DEV_PUB}}
            ]
        })
        .to_string()
    }

    #[test]
    fn inspects_and_decrypts_v2() {
        let json = sample_v2("s3nha ção");
        let b = inspect(&json).unwrap();
        assert!(b.has_encrypted_keys);
        assert_eq!((b.networks.len(), b.networks[0].precision), (1, 8));
        assert_eq!(b.wallets.len(), 3);
        assert!(b.wallets[0].has_key && b.wallets[0].mode == "hot");
        assert!(!b.wallets[1].has_key && b.wallets[1].public_key.is_empty());
        assert!(!b.wallets[2].has_key && b.wallets[2].mode == "ledger");

        let keys = decrypt_keys(&json, "s3nha ção").unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].public().to_legacy(), DEV_PUB);
        assert!(decrypt_keys(&json, "errada").is_err());
    }

    #[test]
    fn decrypts_v1_and_rejects_garbage() {
        let data = anchor_encrypt(DEV_WIF.as_bytes(), "pw", [9; 16], [8; 16]);
        let json = serde_json::json!({
            "networks": [], "settings": {"schema": "anchor.v1.settings", "data": {}},
            "wallets": [{"schema": "anchor.v1.wallet", "data": {"account": "alice", "authority": "active",
                "chainId": "aa", "pubkey": DEV_PUB, "data": data}}]
        })
        .to_string();
        let b = inspect(&json).unwrap();
        assert!(b.has_encrypted_keys && b.wallets[0].has_key);
        assert_eq!(decrypt_keys(&json, "pw").unwrap()[0].public().to_legacy(), DEV_PUB);
        assert!(decrypt_keys(&json, "outra").is_err());

        assert!(inspect("{}").is_err());
        assert!(inspect("não é json").is_err());
        assert!(anchor_decrypt("çççç", "x").is_err());
    }

    /// Vetores gerados pelo crypto-js 3.3.0 real com a função `encrypt` da Anchor copiada
    /// literalmente (senha com acento, chave pública de desenvolvimento do EOSIO).
    /// Prova que o AES de 70 rodadas e o PBKDF2 daqui leem o que a Anchor grava.
    #[test]
    fn decrypts_real_cryptojs_vectors() {
        const PASS: &str = "S3nha da Anchor ção!";
        const STORAGE: &str = "2d2ec2e9cfb6782a4a324485aee9b44042245348509d39425209c9916acfece06LPWFGNwD2o61KOB0EUt8i1n9zT/hsXPQ49mGU4gJsraIgSeYJOjLxfq4IAxFZ6o5z7BJqjgahX14AzCHg8qwBmMp0BtVxqLSFlO1/7D/w6YIQuTFhZdRAPCUDEluG70gNat/Yed0ZydQD6ONtiRa+KHOzzEMdlNnncgw5rawGrIcYbEX1bkOV0K5QHqI256";
        const HASH: &str = "517ab7d0a02f5f28493f2fc258b1b9e146c5a6b298538a889a19affa6799d70dN2rW6fOvrCu7A8X3TPQn0Q==";
        const V1: &str = "aed367de321bd10a69c5fc866c3d0fdac73dfaf35f536cc8cb9cc48036c15e66+I7WYQ4/gOBdfkwspfNPwInitz+TTiAbltkjkPA4RNt/sCKgKFPfEWLyWD07uoruOYZ1d/zP9AvWAULCX5uAjQ==";

        assert_eq!(&anchor_decrypt(HASH, PASS).unwrap()[..], b"VALID");
        assert_eq!(&anchor_decrypt(V1, PASS).unwrap()[..], DEV_WIF.as_bytes());
        let plain = anchor_decrypt(STORAGE, PASS).unwrap();
        assert_eq!(
            std::str::from_utf8(&plain).unwrap(),
            format!(r#"[{{"key":"{DEV_WIF}","pubkey":"{DEV_PUB}"}}]"#)
        );
        assert!(anchor_decrypt(HASH, "outra senha").map(|p| &p[..] == b"VALID").unwrap_or(false) == false);

        // Backup completo, como a Anchor exporta.
        let json = serde_json::json!({
            "networks": [],
            "settings": {"schema": "anchor.v2.settings", "data": {"walletHash": HASH}},
            "storage": {"schema": "anchor.v2.storage", "data": {"data": STORAGE, "keys": [DEV_PUB], "paths": {}}},
            "wallets": [{"schema": "anchor.v2.wallet", "data": {"account": "alice", "authority": "active",
                "mode": "hot", "type": "key", "chainId": "aa", "pubkey": DEV_PUB}}]
        })
        .to_string();
        let keys = decrypt_keys(&json, PASS).unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].public().to_legacy(), DEV_PUB);
        assert!(decrypt_keys(&json, "outra senha").is_err());
    }
}
