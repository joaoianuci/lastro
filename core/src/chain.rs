//! Cliente da API de um nó Antelope (v1/chain).

use crate::error::{CoreError, Result};
use crate::http::{int, post, text};
use crate::keys::PublicKey;
use crate::ser::account_name;
use crate::tx::{self, ActionRequest, ActionSummary, TxHeader};
use serde_json::{json, Value};

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChainInfo {
    pub chain_id: String,
    pub head_block_num: u64,
    pub last_irreversible_block_num: u64,
    pub last_irreversible_block_id: String,
    pub head_block_time: String,
    pub server_version: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ResourceUsage {
    pub used: i64,
    pub max: i64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PermissionInfo {
    pub name: String,
    pub parent: String,
    pub threshold: u32,
    pub keys: Vec<String>,
    pub accounts: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AccountInfo {
    pub name: String,
    pub core_balance: Option<String>,
    pub ram: ResourceUsage,
    pub cpu: ResourceUsage,
    pub net: ResourceUsage,
    pub permissions: Vec<PermissionInfo>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct KeyAccount {
    pub account: String,
    pub permission: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PreparedTx {
    pub chain_id: String,
    pub packed_hex: String,
    pub tx_id: String,
    pub expiration: String,
    pub actions: Vec<ActionSummary>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SignedTx {
    pub chain_id: String,
    pub packed_hex: String,
    pub tx_id: String,
    pub signatures: Vec<String>,
}

pub fn get_info(endpoint: &str) -> Result<ChainInfo> {
    let v = post(endpoint, "/v1/chain/get_info", &json!({}))?;
    let chain_id = text(&v["chain_id"]);
    tx::parse_chain_id(&chain_id)?;
    Ok(ChainInfo {
        chain_id,
        head_block_num: int(&v["head_block_num"]) as u64,
        last_irreversible_block_num: int(&v["last_irreversible_block_num"]) as u64,
        last_irreversible_block_id: text(&v["last_irreversible_block_id"]),
        head_block_time: text(&v["head_block_time"]),
        server_version: text(&v["server_version_string"]),
    })
}

fn resource(v: &Value) -> ResourceUsage {
    ResourceUsage { used: int(&v["used"]), max: int(&v["max"]) }
}

pub fn get_account(endpoint: &str, name: &str) -> Result<AccountInfo> {
    account_name(name)?;
    let v = post(endpoint, "/v1/chain/get_account", &json!({ "account_name": name }))?;
    let permissions = v["permissions"]
        .as_array()
        .map(|ps| {
            ps.iter()
                .map(|p| {
                    let auth = &p["required_auth"];
                    PermissionInfo {
                        name: text(&p["perm_name"]),
                        parent: text(&p["parent"]),
                        threshold: int(&auth["threshold"]) as u32,
                        keys: auth["keys"]
                            .as_array()
                            .map(|k| k.iter().map(|k| text(&k["key"])).collect())
                            .unwrap_or_default(),
                        accounts: auth["accounts"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .map(|a| {
                                        format!(
                                            "{}@{}",
                                            text(&a["permission"]["actor"]),
                                            text(&a["permission"]["permission"])
                                        )
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(AccountInfo {
        name: text(&v["account_name"]),
        core_balance: v["core_liquid_balance"].as_str().map(str::to_string),
        ram: ResourceUsage { used: int(&v["ram_usage"]), max: int(&v["ram_quota"]) },
        cpu: resource(&v["cpu_limit"]),
        net: resource(&v["net_limit"]),
        permissions,
    })
}

pub fn get_balances(endpoint: &str, contract: &str, account: &str) -> Result<Vec<String>> {
    account_name(contract)?;
    account_name(account)?;
    let v = post(
        endpoint,
        "/v1/chain/get_currency_balance",
        &json!({ "code": contract, "account": account }),
    )?;
    Ok(v.as_array().map(|a| a.iter().map(text).collect()).unwrap_or_default())
}

pub fn accounts_for_key(endpoint: &str, public_key: &str) -> Result<Vec<KeyAccount>> {
    let key = PublicKey::parse(public_key)?;
    let v = post(
        endpoint,
        "/v1/chain/get_accounts_by_authorizers",
        &json!({ "keys": [key.to_legacy()] }),
    )?;
    Ok(v["accounts"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| KeyAccount {
                    account: text(&x["account_name"]),
                    permission: text(&x["permission_name"]),
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Busca o ABI de um contrato no nó.
pub fn get_abi(endpoint: &str, account: &str) -> Result<crate::abi::Abi> {
    crate::abi::Abi::from_json(&get_abi_json(endpoint, account)?)
}

pub fn get_abi_json(endpoint: &str, account: &str) -> Result<serde_json::Value> {
    account_name(account)?;
    let mut v = post(endpoint, "/v1/chain/get_abi", &json!({ "account_name": account }))?;
    Ok(v["abi"].take())
}

/// "2026-12-10T15:54:13.500" -> segundos desde 1970 (UTC).
pub fn parse_time(s: &str) -> Result<i64> {
    let bad = || CoreError::Decode(format!("data inválida: {s}"));
    let num = |r: std::ops::Range<usize>| -> Result<i64> {
        s.get(r).and_then(|t| t.parse::<i64>().ok()).ok_or_else(bad)
    };
    if s.len() < 19 {
        return Err(bad());
    }
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hh, mm, ss) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return Err(bad());
    }
    // dias desde 1970-01-01 (algoritmo civil de Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Ok(days * 86400 + hh * 3600 + mm * 60 + ss)
}

pub fn format_time(epoch: i64) -> String {
    let days = epoch.div_euclid(86400);
    let rem = epoch.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn header_from_info(info: &ChainInfo, expire_seconds: u32) -> Result<TxHeader> {
    let id = hex::decode(&info.last_irreversible_block_id)
        .map_err(|_| CoreError::Decode("id de bloco inválido".into()))?;
    if id.len() != 32 {
        return Err(CoreError::Decode("id de bloco com tamanho errado".into()));
    }
    let expiration = parse_time(&info.head_block_time)? + expire_seconds as i64;
    Ok(TxHeader {
        expiration: u32::try_from(expiration).map_err(|_| CoreError::Decode("data fora do limite".into()))?,
        ref_block_num: (info.last_irreversible_block_num & 0xffff) as u16,
        ref_block_prefix: u32::from_le_bytes([id[8], id[9], id[10], id[11]]),
    })
}

/// Monta a transação sem assinar. Recusa se o nó não for da rede esperada.
pub fn prepare(
    endpoint: &str,
    expected_chain_id: &str,
    actor: &str,
    permission: &str,
    requests: &[ActionRequest],
    expire_seconds: u32,
) -> Result<PreparedTx> {
    if !(30..=3600).contains(&expire_seconds) {
        return Err(CoreError::InvalidTransaction("validade entre 30 s e 1 h".into()));
    }
    let info = get_info(endpoint)?;
    if !info.chain_id.eq_ignore_ascii_case(expected_chain_id) {
        return Err(CoreError::ChainMismatch {
            expected: expected_chain_id.to_string(),
            got: info.chain_id,
        });
    }
    let actions = requests
        .iter()
        .map(|r| r.build(actor, permission))
        .collect::<Result<Vec<_>>>()?;
    prepare_built(&info, actor, permission, actions, expire_seconds)
}

/// Busca a rede e confere o chain id (passo comum a toda transação montada aqui).
pub fn checked_info(endpoint: &str, expected_chain_id: &str) -> Result<ChainInfo> {
    let info = get_info(endpoint)?;
    if !info.chain_id.eq_ignore_ascii_case(expected_chain_id) {
        return Err(CoreError::ChainMismatch { expected: expected_chain_id.to_string(), got: info.chain_id });
    }
    Ok(info)
}

/// Empacota ações já montadas com TAPoS de `info`. A revisão sai das mesmas ações.
pub fn prepare_built(
    info: &ChainInfo,
    actor: &str,
    permission: &str,
    actions: Vec<tx::Action>,
    expire_seconds: u32,
) -> Result<PreparedTx> {
    if !(30..=3600).contains(&expire_seconds) {
        return Err(CoreError::InvalidTransaction("validade entre 30 s e 1 h".into()));
    }
    let header = header_from_info(info, expire_seconds)?;
    let packed = tx::pack_transaction(&header, &actions, actor, permission)?;
    Ok(PreparedTx {
        chain_id: info.chain_id.to_lowercase(),
        tx_id: tx::transaction_id(&packed),
        packed_hex: hex::encode(&packed),
        expiration: format_time(header.expiration as i64),
        actions: actions.into_iter().map(|a| a.summary).collect(),
    })
}

/// Envia uma transação já assinada. É um passo separado da assinatura.
pub fn broadcast(endpoint: &str, signed: &SignedTx) -> Result<String> {
    let info = get_info(endpoint)?;
    if !info.chain_id.eq_ignore_ascii_case(&signed.chain_id) {
        return Err(CoreError::ChainMismatch { expected: signed.chain_id.clone(), got: info.chain_id });
    }
    let v = post(
        endpoint,
        "/v1/chain/send_transaction",
        &json!({
            "signatures": signed.signatures,
            "compression": 0,
            "packed_context_free_data": "",
            "packed_trx": signed.packed_hex,
        }),
    )?;
    let id = text(&v["transaction_id"]);
    if id.is_empty() {
        return Err(CoreError::Decode("o nó não devolveu o id da transação".into()));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_roundtrip() {
        assert_eq!(parse_time("1970-01-01T00:00:00.000").unwrap(), 0);
        assert_eq!(parse_time("2000-03-01T00:00:00").unwrap(), 951868800);
        assert_eq!(parse_time("2024-02-29T12:34:56.500").unwrap(), 1709210096);
        for t in [0, 951868800, 1709210096, 1796918053] {
            assert_eq!(parse_time(&format_time(t)).unwrap(), t);
        }
        assert!(parse_time("ontem").is_err());
    }

    #[test]
    fn header() {
        let info = ChainInfo {
            chain_id: String::new(),
            head_block_num: 0,
            last_irreversible_block_num: 441967952,
            last_irreversible_block_id:
                "1a57e550559d918a038235d1f653db3d5349f6df5be2ca020cbafe0646ff906d".into(),
            head_block_time: "1970-01-01T00:00:10.000".into(),
            server_version: String::new(),
        };
        let h = header_from_info(&info, 120).unwrap();
        assert_eq!(h.expiration, 130);
        assert_eq!(h.ref_block_num, 0xe550);
        assert_eq!(h.ref_block_prefix, u32::from_le_bytes([0x03, 0x82, 0x35, 0xd1]));
    }
}
