//! Serialização binária Antelope: name, asset, varuint e os tipos básicos.

use crate::error::{CoreError, Result};

const NAME_CHARS: &[u8; 32] = b".12345abcdefghijklmnopqrstuvwxyz";

fn char_to_symbol(c: u8) -> Option<u64> {
    match c {
        b'.' => Some(0),
        b'1'..=b'5' => Some((c - b'1') as u64 + 1),
        b'a'..=b'z' => Some((c - b'a') as u64 + 6),
        _ => None,
    }
}

/// Converte um nome Antelope (até 12 caracteres `.12345a-z`, 13º restrito) em u64.
pub fn name_to_u64(s: &str) -> Result<u64> {
    let bytes = s.as_bytes();
    if bytes.len() > 13 {
        return Err(CoreError::InvalidName(s.to_string()));
    }
    let mut value: u64 = 0;
    for (i, &c) in bytes.iter().enumerate() {
        let sym = char_to_symbol(c).ok_or_else(|| CoreError::InvalidName(s.to_string()))?;
        if i < 12 {
            value |= (sym & 0x1f) << (64 - 5 * (i as u32 + 1));
        } else {
            if sym > 0x0f {
                return Err(CoreError::InvalidName(s.to_string()));
            }
            value |= sym & 0x0f;
        }
    }
    // Um nome válido volta a ser o mesmo texto (recusa pontos no fim, por exemplo).
    if u64_to_name(value) != s {
        return Err(CoreError::InvalidName(s.to_string()));
    }
    Ok(value)
}

pub fn u64_to_name(value: u64) -> String {
    let mut out = [b'.'; 13];
    let mut tmp = value;
    for i in 0..13 {
        let (mask, shift) = if i == 0 { (0x0f, 4) } else { (0x1f, 5) };
        out[12 - i] = NAME_CHARS[(tmp & mask) as usize];
        tmp >>= shift;
    }
    let s = String::from_utf8_lossy(&out).to_string();
    s.trim_end_matches('.').to_string()
}

/// Nome de conta que uma pessoa pode digitar: não vazio e válido.
pub fn account_name(s: &str) -> Result<u64> {
    if s.is_empty() {
        return Err(CoreError::InvalidName("vazio".into()));
    }
    name_to_u64(s)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub amount: i64,
    pub precision: u8,
    pub symbol: String,
}

impl Asset {
    /// Lê "1.00000000 WAX". A precisão vem do número de casas decimais escritas.
    pub fn parse(s: &str) -> Result<Asset> {
        let bad = || CoreError::InvalidAsset(s.to_string());
        let (num, sym) = s.trim().split_once(' ').ok_or_else(bad)?;
        if sym.is_empty() || sym.len() > 7 || !sym.bytes().all(|c| c.is_ascii_uppercase()) {
            return Err(bad());
        }
        let (int_part, frac_part) = match num.split_once('.') {
            Some((i, f)) => (i, f),
            None => (num, ""),
        };
        if int_part.is_empty()
            || !int_part.bytes().all(|c| c.is_ascii_digit())
            || !frac_part.bytes().all(|c| c.is_ascii_digit())
            || frac_part.len() > 18
            || (num.contains('.') && frac_part.is_empty())
        {
            return Err(bad());
        }
        let digits = format!("{int_part}{frac_part}");
        let amount: i64 = digits.parse().map_err(|_| bad())?;
        // Limite do protocolo: |amount| <= 2^62 - 1
        if amount > (1i64 << 62) - 1 {
            return Err(bad());
        }
        Ok(Asset { amount, precision: frac_part.len() as u8, symbol: sym.to_string() })
    }

    pub fn symbol_code(&self) -> u64 {
        let mut v: u64 = self.precision as u64;
        for (i, c) in self.symbol.bytes().enumerate() {
            v |= (c as u64) << (8 * (i + 1));
        }
        v
    }
}

impl std::fmt::Display for Asset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let p = self.precision as usize;
        let digits = format!("{:0>width$}", self.amount, width = p + 1);
        let (i, fr) = digits.split_at(digits.len() - p);
        if p == 0 {
            write!(f, "{} {}", i, self.symbol)
        } else {
            write!(f, "{}.{} {}", i, fr, self.symbol)
        }
    }
}

#[derive(Default)]
pub struct Writer {
    pub buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn varuint(&mut self, mut v: u32) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            self.buf.push(b);
            if v == 0 {
                break;
            }
        }
    }
    pub fn name(&mut self, s: &str) -> Result<()> {
        self.u64(name_to_u64(s)?);
        Ok(())
    }
    pub fn asset(&mut self, a: &Asset) {
        self.i64(a.amount);
        self.u64(a.symbol_code());
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.varuint(b.len() as u32);
        self.buf.extend_from_slice(b);
    }
    pub fn string(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(name_to_u64("eosio").unwrap(), 0x5530EA0000000000);
        assert_eq!(name_to_u64("eosio.token").unwrap(), 0x5530EA033482A600);
        for n in ["atomicassets", "a", "transfer", "active", "zzzzzzzzzzzzj", "a.b.c"] {
            assert_eq!(u64_to_name(name_to_u64(n).unwrap()), n);
        }
        for bad in ["Eosio", "abc6", "abcdefghijklmn", "abc.", "zzzzzzzzzzzzz", "a b"] {
            assert!(name_to_u64(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn assets() {
        let a = Asset::parse("1.00000000 WAX").unwrap();
        assert_eq!((a.amount, a.precision), (100_000_000, 8));
        assert_eq!(a.to_string(), "1.00000000 WAX");
        assert_eq!(a.symbol_code().to_le_bytes(), [8, b'W', b'A', b'X', 0, 0, 0, 0]);
        assert_eq!(Asset::parse("0.0001 EOS").unwrap().to_string(), "0.0001 EOS");
        assert_eq!(Asset::parse("5 TOK").unwrap().to_string(), "5 TOK");
        for bad in ["1.0", "1.0 wax", "-1.0 WAX", "1. WAX", ".5 WAX", "1,0 WAX", "1.0 TOOLONGXX", "9999999999999999999 WAX"] {
            assert!(Asset::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn varuint() {
        let mut w = Writer::new();
        w.varuint(0);
        w.varuint(127);
        w.varuint(128);
        w.varuint(300);
        assert_eq!(w.buf, vec![0, 127, 0x80, 1, 0xAC, 2]);
    }
}
