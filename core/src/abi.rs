//! Decodificador de dados de ação a partir do ABI do contrato (binário -> JSON).
//!
//! Serve para mostrar à pessoa, em campos legíveis, o que um pedido vindo de fora quer assinar.
//! Regra: se algum tipo não puder ser decodificado, a ação é recusada. Nunca se mostra hex
//! no lugar do conteúdo para depois assinar às cegas.

use crate::chain::format_time;
use crate::error::{CoreError, Result};
use crate::http::text;
use crate::keys::PublicKey;
use crate::ser::u64_to_name;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const MAX_DEPTH: usize = 32;

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::Decode(format!("ABI: {}", msg.into()))
}

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    /// Posições (em bytes) de todos os campos do tipo `name` encontrados.
    pub name_offsets: Vec<usize>,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0, name_offsets: Vec::new() }
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
    pub fn position(&self) -> usize {
        self.pos
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.remaining() {
            return Err(bad("dados terminaram antes do esperado"));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn varuint(&mut self) -> Result<u32> {
        let mut v: u64 = 0;
        for shift in (0..35).step_by(7) {
            let b = self.u8()?;
            v |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return u32::try_from(v).map_err(|_| bad("varuint32 fora do limite"));
            }
        }
        Err(bad("varuint32 longo demais"))
    }
    pub fn name(&mut self) -> Result<String> {
        self.name_offsets.push(self.pos);
        Ok(u64_to_name(self.u64()?))
    }
    pub fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = self.varuint()? as usize;
        self.take(n)
    }
    pub fn string(&mut self) -> Result<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| bad("texto não é UTF-8"))
    }
}

struct StructDef {
    base: String,
    fields: Vec<(String, String)>,
}

pub struct Abi {
    types: HashMap<String, String>,
    structs: HashMap<String, StructDef>,
    variants: HashMap<String, Vec<String>>,
    actions: HashMap<String, String>,
}

fn symbol_code(raw: u64) -> Result<String> {
    let mut s = String::new();
    let mut v = raw;
    while v != 0 {
        let c = (v & 0xff) as u8;
        if !c.is_ascii_uppercase() {
            return Err(bad("símbolo inválido"));
        }
        s.push(c as char);
        v >>= 8;
    }
    Ok(s)
}

fn asset(r: &mut Reader) -> Result<String> {
    let amount = i64::from_le_bytes(r.take(8)?.try_into().unwrap());
    let sym = r.u64()?;
    let precision = (sym & 0xff) as usize;
    if precision > 18 {
        return Err(bad("precisão de asset inválida"));
    }
    let code = symbol_code(sym >> 8)?;
    let digits = format!("{:0>width$}", amount.unsigned_abs(), width = precision + 1);
    let (int, frac) = digits.split_at(digits.len() - precision);
    let sign = if amount < 0 { "-" } else { "" };
    Ok(if precision == 0 { format!("{sign}{int} {code}") } else { format!("{sign}{int}.{frac} {code}") })
}

fn ripemd_suffix(data: &[u8], suffix: &[u8]) -> [u8; 4] {
    use ripemd::{Digest, Ripemd160};
    let mut h = Ripemd160::new();
    h.update(data);
    h.update(suffix);
    let o = h.finalize();
    [o[0], o[1], o[2], o[3]]
}

fn tagged(prefix: &str, suffix: &str, body: &[u8]) -> String {
    let mut v = body.to_vec();
    v.extend_from_slice(&ripemd_suffix(body, suffix.as_bytes()));
    format!("{prefix}_{suffix}_{}", bs58::encode(v).into_string())
}

fn millis(ms: i64) -> String {
    format!("{}.{:03}", format_time(ms.div_euclid(1000)), ms.rem_euclid(1000))
}

impl Abi {
    /// Lê o ABI no formato JSON devolvido por `/v1/chain/get_abi` (o objeto `abi`).
    pub fn from_json(abi: &Value) -> Result<Abi> {
        if !abi.is_object() {
            return Err(bad("o contrato não tem ABI"));
        }
        let list = |key: &str| abi[key].as_array().cloned().unwrap_or_default();
        let mut out = Abi {
            types: HashMap::new(),
            structs: HashMap::new(),
            variants: HashMap::new(),
            actions: HashMap::new(),
        };
        for t in list("types") {
            out.types.insert(text(&t["new_type_name"]), text(&t["type"]));
        }
        for s in list("structs") {
            let fields = s["fields"]
                .as_array()
                .map(|f| f.iter().map(|f| (text(&f["name"]), text(&f["type"]))).collect())
                .unwrap_or_default();
            out.structs.insert(text(&s["name"]), StructDef { base: text(&s["base"]), fields });
        }
        for v in list("variants") {
            let types = v["types"].as_array().map(|t| t.iter().map(text).collect()).unwrap_or_default();
            out.variants.insert(text(&v["name"]), types);
        }
        for a in list("actions") {
            out.actions.insert(text(&a["name"]), text(&a["type"]));
        }
        Ok(out)
    }

    pub fn action_type(&self, action: &str) -> Result<&str> {
        self.actions
            .get(action)
            .map(String::as_str)
            .ok_or_else(|| bad(format!("o contrato não tem a ação {action}")))
    }

    /// Decodifica os dados de uma ação inteira. Sobras de bytes são erro.
    pub fn decode_action(&self, action: &str, data: &[u8]) -> Result<(Value, Vec<usize>)> {
        let ty = self.action_type(action)?.to_string();
        let mut r = Reader::new(data);
        let value = self.decode(&ty, &mut r, 0)?;
        if r.remaining() != 0 {
            return Err(bad("sobraram bytes depois dos campos da ação"));
        }
        Ok((value, r.name_offsets))
    }

    pub fn decode(&self, ty: &str, r: &mut Reader, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(bad("tipos aninhados demais"));
        }
        if let Some(inner) = ty.strip_suffix('$') {
            // extensão binária: só existe se ainda houver bytes
            return if r.remaining() == 0 { Ok(Value::Null) } else { self.decode(inner, r, depth + 1) };
        }
        if let Some(inner) = ty.strip_suffix('?') {
            return match r.u8()? {
                0 => Ok(Value::Null),
                1 => self.decode(inner, r, depth + 1),
                _ => Err(bad("marcador de opcional inválido")),
            };
        }
        if let Some(inner) = ty.strip_suffix("[]") {
            let n = r.varuint()? as usize;
            if n > r.remaining() {
                return Err(bad("lista maior que os dados"));
            }
            let mut items = Vec::with_capacity(n);
            for _ in 0..n {
                items.push(self.decode(inner, r, depth + 1)?);
            }
            return Ok(Value::Array(items));
        }
        if let Some(alias) = self.types.get(ty) {
            return self.decode(alias, r, depth + 1);
        }
        if let Some(def) = self.structs.get(ty) {
            let mut map = Map::new();
            self.decode_struct(def, r, depth, &mut map)?;
            return Ok(Value::Object(map));
        }
        if let Some(options) = self.variants.get(ty) {
            let index = r.varuint()? as usize;
            let chosen = options.get(index).ok_or_else(|| bad("índice de variant inválido"))?;
            let value = self.decode(chosen, r, depth + 1)?;
            return Ok(json!([chosen, value]));
        }
        self.builtin(ty, r)
    }

    fn decode_struct(&self, def: &StructDef, r: &mut Reader, depth: usize, map: &mut Map<String, Value>) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(bad("tipos aninhados demais"));
        }
        if !def.base.is_empty() {
            let base = self.structs.get(&def.base).ok_or_else(|| bad("struct base desconhecida"))?;
            self.decode_struct(base, r, depth + 1, map)?;
        }
        for (name, ty) in &def.fields {
            if ty.ends_with('$') && r.remaining() == 0 {
                continue;
            }
            map.insert(name.clone(), self.decode(ty, r, depth + 1)?);
        }
        Ok(())
    }

    fn builtin(&self, ty: &str, r: &mut Reader) -> Result<Value> {
        Ok(match ty {
            "bool" => match r.u8()? {
                0 => json!(false),
                1 => json!(true),
                _ => return Err(bad("bool inválido")),
            },
            "int8" => json!(r.u8()? as i8),
            "uint8" => json!(r.u8()?),
            "int16" => json!(r.u16()? as i16),
            "uint16" => json!(r.u16()?),
            "int32" => json!(r.u32()? as i32),
            "uint32" => json!(r.u32()?),
            "int64" => json!((r.u64()? as i64).to_string()),
            "uint64" => json!(r.u64()?.to_string()),
            "int128" => json!(i128::from_le_bytes(r.take(16)?.try_into().unwrap()).to_string()),
            "uint128" => json!(u128::from_le_bytes(r.take(16)?.try_into().unwrap()).to_string()),
            "varuint32" => json!(r.varuint()?),
            "varint32" => {
                let v = r.varuint()?;
                json!(((v >> 1) as i32) ^ -((v & 1) as i32))
            }
            "float32" => json!(f32::from_le_bytes(r.take(4)?.try_into().unwrap()).to_string()),
            "float64" => json!(f64::from_le_bytes(r.take(8)?.try_into().unwrap()).to_string()),
            "float128" => json!(hex::encode(r.take(16)?)),
            "name" => json!(r.name()?),
            "string" => json!(r.string()?),
            "bytes" => json!(hex::encode(r.bytes()?)),
            "checksum160" => json!(hex::encode(r.take(20)?)),
            "checksum256" => json!(hex::encode(r.take(32)?)),
            "checksum512" => json!(hex::encode(r.take(64)?)),
            "time_point" => json!(millis(i64::from_le_bytes(r.take(8)?.try_into().unwrap()).div_euclid(1000))),
            "time_point_sec" => json!(format_time(r.u32()? as i64)),
            "block_timestamp_type" => json!(millis(r.u32()? as i64 * 500 + 946_684_800_000)),
            "symbol_code" => json!(symbol_code(r.u64()?)?),
            "symbol" => {
                let v = r.u64()?;
                json!(format!("{},{}", v & 0xff, symbol_code(v >> 8)?))
            }
            "asset" => json!(asset(r)?),
            "extended_asset" => {
                let quantity = asset(r)?;
                json!({ "quantity": quantity, "contract": r.name()? })
            }
            "public_key" => match r.u8()? {
                0 => {
                    let mut key = [0u8; 33];
                    key.copy_from_slice(r.take(33)?);
                    json!(PublicKey(key).to_legacy())
                }
                1 => json!(tagged("PUB", "R1", r.take(33)?)),
                _ => return Err(bad("tipo de chave pública não suportado")),
            },
            "signature" => match r.u8()? {
                0 => json!(tagged("SIG", "K1", r.take(65)?)),
                1 => json!(tagged("SIG", "R1", r.take(65)?)),
                _ => return Err(bad("tipo de assinatura não suportado")),
            },
            other => return Err(bad(format!("tipo desconhecido: {other}"))),
        })
    }
}

/// Texto curto de um valor decodificado, para a tela de revisão.
pub fn display(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_abi() -> Abi {
        Abi::from_json(&json!({
            "types": [{"new_type_name": "account_name", "type": "name"}],
            "structs": [
                {"name": "base", "base": "", "fields": [{"name": "from", "type": "account_name"}]},
                {"name": "transfer", "base": "base", "fields": [
                    {"name": "to", "type": "name"}, {"name": "quantity", "type": "asset"}, {"name": "memo", "type": "string"}]},
                {"name": "misc", "base": "", "fields": [
                    {"name": "ids", "type": "uint64[]"}, {"name": "maybe", "type": "name?"},
                    {"name": "v", "type": "choice"}, {"name": "ext", "type": "uint8$"}]}
            ],
            "variants": [{"name": "choice", "types": ["uint8", "string"]}],
            "actions": [{"name": "transfer", "type": "transfer"}, {"name": "misc", "type": "misc"}]
        }))
        .unwrap()
    }

    #[test]
    fn decodes_transfer_and_records_names() {
        let data = hex::decode("0000000000855c340000000000000e3d102700000000000004454f530000000002 6869".replace(' ', "")).unwrap();
        let (v, names) = token_abi().decode_action("transfer", &data).unwrap();
        assert_eq!(v, json!({"from": "alice", "to": "bob", "quantity": "1.0000 EOS", "memo": "hi"}));
        assert_eq!(names, vec![0, 8]);
        // a ordem dos campos é a do ABI (base primeiro)
        assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["from", "to", "quantity", "memo"]);
    }

    #[test]
    fn decodes_containers() {
        // ids=[1,2], maybe=None, v=string "x", sem extensão
        let data = hex::decode("02 0100000000000000 0200000000000000 00 01 0178".replace(' ', "")).unwrap();
        let (v, _) = token_abi().decode_action("misc", &data).unwrap();
        assert_eq!(v, json!({"ids": ["1", "2"], "maybe": null, "v": ["string", "x"]}));
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let abi = token_abi();
        assert!(abi.decode_action("nope", &[]).is_err());
        // bytes sobrando
        let mut data = hex::decode("0000000000855c340000000000000e3d102700000000000004454f530000000000").unwrap();
        data.push(0xff);
        assert!(abi.decode_action("transfer", &data).is_err());
        // dados curtos
        assert!(abi.decode_action("transfer", &data[..10]).is_err());
        // tipo desconhecido
        let weird = Abi::from_json(&json!({"structs": [{"name": "a", "base": "", "fields": [{"name": "x", "type": "mystery"}]}],
            "actions": [{"name": "a", "type": "a"}]})).unwrap();
        assert!(weird.decode_action("a", &[0]).is_err());
        // lista com tamanho absurdo
        assert!(abi.decode_action("misc", &[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());
    }

    #[test]
    fn negative_asset_and_times() {
        let abi = Abi::from_json(&json!({})).unwrap();
        let mut bytes = (-15000i64).to_le_bytes().to_vec();
        bytes.extend_from_slice(&[4, b'E', b'O', b'S', 0, 0, 0, 0]);
        assert_eq!(abi.decode("asset", &mut Reader::new(&bytes), 0).unwrap(), json!("-1.5000 EOS"));
        assert_eq!(
            abi.decode("time_point_sec", &mut Reader::new(&1709210096u32.to_le_bytes()), 0).unwrap(),
            json!("2024-02-29T12:34:56")
        );
        assert_eq!(
            abi.decode("time_point", &mut Reader::new(&1709210096500000i64.to_le_bytes()), 0).unwrap(),
            json!("2024-02-29T12:34:56.500")
        );
    }
}
