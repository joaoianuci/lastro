//! Cliente da API pública do AtomicAssets (a mesma que o AtomicHub usa).
//! Tudo que vem daqui é dado de terceiros: só texto e identificadores, nunca código.

use crate::error::{CoreError, Result};
use crate::http::{get, int, text};
use crate::ser::account_name;
use serde_json::Value;

#[derive(Debug, Clone, uniffi::Record)]
pub struct NftAsset {
    pub asset_id: String,
    pub owner: String,
    pub name: String,
    pub collection: String,
    pub collection_title: String,
    pub schema: String,
    pub template_id: String,
    pub mint: String,
    /// Hash IPFS ou URL https da imagem, como veio nos dados do NFT.
    pub image: String,
    pub is_transferable: bool,
    pub is_burnable: bool,
    pub burned: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct NftTransfer {
    pub transfer_id: String,
    pub txid: String,
    pub sender: String,
    pub recipient: String,
    pub memo: String,
    pub timestamp_ms: i64,
    pub assets: Vec<NftAsset>,
}

fn parse_asset(a: &Value) -> NftAsset {
    let data = &a["data"];
    NftAsset {
        asset_id: text(&a["asset_id"]),
        owner: text(&a["owner"]),
        name: {
            let n = text(&a["name"]);
            if n.is_empty() { format!("#{}", text(&a["asset_id"])) } else { n }
        },
        collection: text(&a["collection"]["collection_name"]),
        collection_title: text(&a["collection"]["name"]),
        schema: text(&a["schema"]["schema_name"]),
        template_id: text(&a["template"]["template_id"]),
        mint: text(&a["template_mint"]),
        image: text(&data["img"]),
        is_transferable: a["is_transferable"].as_bool().unwrap_or(false),
        is_burnable: a["is_burnable"].as_bool().unwrap_or(false),
        burned: !a["burned_by_account"].is_null(),
    }
}

fn data_array(v: Value) -> Result<Vec<Value>> {
    if v["success"].as_bool() != Some(true) {
        return Err(CoreError::Chain(text(&v["message"])));
    }
    match v {
        Value::Object(mut m) => match m.remove("data") {
            Some(Value::Array(a)) => Ok(a),
            _ => Err(CoreError::Decode("campo data ausente".into())),
        },
        _ => Err(CoreError::Decode("resposta não é objeto".into())),
    }
}

fn paging(page: u32, limit: u32) -> [(&'static str, String); 2] {
    [("page", page.max(1).to_string()), ("limit", limit.clamp(1, 100).to_string())]
}

/// Inventário de uma conta, do mais recente para o mais antigo.
pub fn assets(
    api: &str,
    owner: &str,
    collection: Option<String>,
    search: Option<String>,
    page: u32,
    limit: u32,
) -> Result<Vec<NftAsset>> {
    account_name(owner)?;
    let mut q: Vec<(&str, String)> = paging(page, limit).to_vec();
    q.push(("owner", owner.to_string()));
    q.push(("order", "desc".into()));
    q.push(("sort", "transferred".into()));
    if let Some(c) = collection.filter(|c| !c.is_empty()) {
        account_name(&c)?;
        q.push(("collection_name", c));
    }
    if let Some(s) = search.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        q.push(("match", s.chars().take(64).collect()));
    }
    let v = get(api, "/atomicassets/v1/assets", &q)?;
    Ok(data_array(v)?.iter().map(parse_asset).collect())
}

/// Histórico de envios e recebimentos de uma conta, ou de um NFT específico.
pub fn transfers(
    api: &str,
    account: Option<String>,
    asset_id: Option<String>,
    page: u32,
    limit: u32,
) -> Result<Vec<NftTransfer>> {
    let mut q: Vec<(&str, String)> = paging(page, limit).to_vec();
    q.push(("order", "desc".into()));
    q.push(("sort", "created".into()));
    if let Some(a) = account.filter(|a| !a.is_empty()) {
        account_name(&a)?;
        q.push(("account", a));
    }
    if let Some(id) = asset_id.filter(|a| !a.is_empty()) {
        if !id.bytes().all(|c| c.is_ascii_digit()) {
            return Err(CoreError::InvalidTransaction("id de NFT inválido".into()));
        }
        q.push(("asset_id", id));
    }
    if q.len() == 4 {
        return Err(CoreError::InvalidTransaction("informe a conta ou o NFT".into()));
    }
    let v = get(api, "/atomicassets/v1/transfers", &q)?;
    Ok(data_array(v)?
        .iter()
        .map(|t| NftTransfer {
            transfer_id: text(&t["transfer_id"]),
            txid: text(&t["txid"]),
            sender: text(&t["sender_name"]),
            recipient: text(&t["recipient_name"]),
            memo: text(&t["memo"]),
            timestamp_ms: int(&t["created_at_time"]),
            assets: t["assets"].as_array().map(|a| a.iter().map(parse_asset).collect()).unwrap_or_default(),
        })
        .collect())
}

/// Transforma o campo de imagem de um NFT em URL https, ou nada se não for confiável.
pub fn image_url(image: &str, ipfs_gateway: &str) -> Option<String> {
    let s = image.trim();
    if s.is_empty() {
        return None;
    }
    // URLs diretas ficam de fora: o servidor escolhido por quem criou o NFT veria o IP
    // de quem abre a wallet. Só conteúdo IPFS, pelo gateway configurado.
    if s.starts_with("https://") || s.starts_with("http://") {
        return None;
    }
    let hash = s.strip_prefix("ipfs://").unwrap_or(s);
    let ok = hash.len() >= 46
        && hash.len() <= 200
        && hash.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'.' | b'-' | b'_'))
        && !hash.contains("..")
        && (hash.starts_with("Qm") || hash.starts_with("baf"));
    if !ok || !ipfs_gateway.starts_with("https://") {
        return None;
    }
    // O gateway pode ser um modelo com {hash} (redimensionador) ou uma base à qual o hash é anexado.
    Some(if ipfs_gateway.contains("{hash}") {
        ipfs_gateway.replace("{hash}", hash)
    } else {
        format!("{}/{}", ipfs_gateway.trim_end_matches('/'), hash)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images() {
        let g = "https://ipfs.io/ipfs";
        assert_eq!(
            image_url("bafybeia5kewtrwjxaka2jopuubww2dvrk4q4nbx4uqqx3rax3rkr3xv7pm", g).unwrap(),
            "https://ipfs.io/ipfs/bafybeia5kewtrwjxaka2jopuubww2dvrk4q4nbx4uqqx3rax3rkr3xv7pm"
        );
        assert_eq!(
            image_url("ipfs://QmXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX", "https://r.io/p?ipfs={hash}&size=370").unwrap(),
            "https://r.io/p?ipfs=QmXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX&size=370"
        );
        assert!(image_url("http://evil/x.png", g).is_none());
        assert!(image_url("https://tracker.example/pixel.png", g).is_none());
        assert!(image_url("javascript:alert(1)", g).is_none());
        assert!(image_url("QmXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX/../../x", g).is_none());
        assert!(image_url("", g).is_none());
    }

    #[test]
    fn parses_asset() {
        let v: Value = serde_json::from_str(
            r#"{"asset_id":"1","owner":"a","name":"X","is_transferable":true,"is_burnable":false,
            "collection":{"collection_name":"c","name":"C"},"schema":{"schema_name":"s"},
            "template":{"template_id":"9"},"template_mint":"3","burned_by_account":null,"data":{"img":"Qm"}}"#,
        )
        .unwrap();
        let a = parse_asset(&v);
        assert_eq!((a.name.as_str(), a.mint.as_str(), a.burned, a.is_burnable), ("X", "3", false, false));
    }
}
