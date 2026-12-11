//! HTTP mínimo: só HTTPS (ou localhost), com tempo limite e tamanho de resposta limitado.

use crate::error::{CoreError, Result};
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

const MAX_BODY: u64 = 8 * 1024 * 1024;

pub fn check_endpoint(endpoint: &str) -> Result<String> {
    let e = endpoint.trim().trim_end_matches('/');
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| e == *p || e.starts_with(&format!("{p}:")) || e.starts_with(&format!("{p}/")));
    if !(e.starts_with("https://") || local) {
        return Err(CoreError::Endpoint("use um endereço https://".into()));
    }
    if e.contains('@') || e.contains(char::is_whitespace) || e.contains('?') || e.contains('#') {
        return Err(CoreError::Endpoint("endereço com caracteres não permitidos".into()));
    }
    Ok(e.to_string())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .redirects(0)
        .user_agent("lastro-wallet")
        .build()
}

fn read_json(resp: ureq::Response) -> Result<Value> {
    let mut body = Vec::new();
    resp.into_reader()
        .take(MAX_BODY + 1)
        .read_to_end(&mut body)
        .map_err(|e| CoreError::Network(e.to_string()))?;
    if body.len() as u64 > MAX_BODY {
        return Err(CoreError::Decode("resposta grande demais".into()));
    }
    serde_json::from_slice(&body).map_err(|e| CoreError::Decode(e.to_string()))
}

fn chain_error(v: &Value) -> String {
    let details = v["error"]["details"]
        .as_array()
        .and_then(|d| d.first())
        .and_then(|d| d["message"].as_str());
    details
        .or_else(|| v["error"]["what"].as_str())
        .or_else(|| v["message"].as_str())
        .unwrap_or("erro desconhecido")
        .to_string()
}

fn handle(r: std::result::Result<ureq::Response, ureq::Error>) -> Result<Value> {
    match r {
        Ok(resp) => read_json(resp),
        Err(ureq::Error::Status(code, resp)) => {
            let msg = read_json(resp).map(|v| chain_error(&v)).unwrap_or_default();
            Err(CoreError::Chain(format!("HTTP {code}: {msg}")))
        }
        Err(e) => Err(CoreError::Network(e.to_string())),
    }
}

pub fn post(endpoint: &str, path: &str, body: &Value) -> Result<Value> {
    let base = check_endpoint(endpoint)?;
    handle(agent().post(&format!("{base}{path}")).send_json(body))
}

pub fn get(endpoint: &str, path: &str, query: &[(&str, String)]) -> Result<Value> {
    let base = check_endpoint(endpoint)?;
    let mut req = agent().get(&format!("{base}{path}"));
    for (k, v) in query {
        req = req.query(k, v);
    }
    handle(req.call())
}

/// Entrega a resposta de um pedido de assinatura ao site. O endereço vem de fora:
/// só https://, sem exceção para localhost, sem seguir redirecionamentos, e a resposta não é lida.
pub fn post_callback(url: &str, body: &Value) -> Result<()> {
    if !url.starts_with("https://") || url.contains(char::is_whitespace) {
        return Err(CoreError::Endpoint("o endereço de resposta precisa ser https://".into()));
    }
    match agent().post(url).send_json(body) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, _)) => Err(CoreError::Network(format!("o site respondeu HTTP {code}"))),
        Err(e) => Err(CoreError::Network(e.to_string())),
    }
}

/// Lê um inteiro que a API pode mandar como número ou como texto.
pub fn int(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

pub fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        assert!(check_endpoint("https://wax.greymass.com/").is_ok());
        assert!(check_endpoint("http://localhost:8888").is_ok());
        assert!(check_endpoint("http://wax.greymass.com").is_err());
        assert!(check_endpoint("http://localhost.evil.com").is_err());
        assert!(check_endpoint("https://user@host").is_err());
        assert!(check_endpoint("file:///etc/passwd").is_err());
    }
}
