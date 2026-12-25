//! Reader for GGUF headers. Works on whole files and on the first bytes of a remote file.
//! Input is untrusted: every length is bounded and nothing is executed or allocated from
//! a claimed size.
use crate::error::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GgufMeta {
    pub version: u32,
    pub architecture: Option<String>,
    pub name: Option<String>,
    pub license: Option<String>,
    pub size_label: Option<String>,
    pub params: Option<u64>,
    pub quant: Option<String>,
    pub context_length: Option<u64>,
    pub block_count: Option<u64>,
    pub embedding_length: Option<u64>,
    pub head_count: Option<u64>,
    /// Key/value heads summed over all layers (some models vary them per layer).
    pub kv_heads_total: Option<u64>,
    pub key_length: Option<u64>,
    pub value_length: Option<u64>,
    pub expert_count: Option<u64>,
    pub expert_used: Option<u64>,
    pub has_chat_template: bool,
    /// False when the data ended before the header did.
    pub complete: bool,
}

impl GgufMeta {
    /// Bytes of f16 key/value cache per context token, computed from the header.
    pub fn kv_bytes_per_token(&self) -> Option<f64> {
        let heads = self.head_count.filter(|h| *h > 0)?;
        let head_dim = self.embedding_length? as f64 / heads as f64;
        let total = self.kv_heads_total.or_else(|| Some(heads.checked_mul(self.block_count?)?))? as f64;
        let k = self.key_length.map(|v| v as f64).unwrap_or(head_dim);
        let v = self.value_length.map(|v| v as f64).unwrap_or(head_dim);
        Some(total * (k + v) * 2.0)
    }
}

enum Val {
    Num(u64),
    Str(String),
    /// Sum of integer elements.
    Arr(u64),
    Other,
}

struct Rd<R: Read>(R);

const MAX_STR: u64 = 16 << 20;

impl<R: Read> Rd<R> {
    fn n<const N: usize>(&mut self) -> std::io::Result<[u8; N]> {
        let mut b = [0; N];
        self.0.read_exact(&mut b)?;
        Ok(b)
    }
    fn u32(&mut self) -> std::io::Result<u32> {
        Ok(u32::from_le_bytes(self.n()?))
    }
    fn u64(&mut self) -> std::io::Result<u64> {
        Ok(u64::from_le_bytes(self.n()?))
    }
    fn skip(&mut self, n: u64) -> std::io::Result<()> {
        if std::io::copy(&mut (&mut self.0).take(n), &mut std::io::sink())? < n {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }
    fn str(&mut self, keep: usize) -> std::io::Result<String> {
        let n = self.u64()?;
        if n > MAX_STR {
            return Err(ErrorKind::InvalidData.into());
        }
        let take = n.min(keep as u64);
        let mut b = vec![];
        (&mut self.0).take(take).read_to_end(&mut b)?;
        if (b.len() as u64) < take {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        self.skip(n - take)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
    fn val(&mut self, ty: u32, depth: u8) -> std::io::Result<Val> {
        Ok(match ty {
            0 | 1 | 7 => Val::Num(self.n::<1>()?[0] as u64),
            2 | 3 => Val::Num(u16::from_le_bytes(self.n()?) as u64),
            4 | 5 => Val::Num(self.u32()? as u64),
            6 => {
                self.u32()?;
                Val::Other
            }
            8 => Val::Str(self.str(4096)?),
            9 if depth < 2 => {
                let t = self.u32()?;
                let n = self.u64()?;
                let fixed = match t { 0 | 1 | 7 => 1, 2 | 3 => 2, 6 => 4, 12 => 8, _ => 0 };
                let mut sum = 0u64;
                if fixed > 0 {
                    self.skip(n.checked_mul(fixed).ok_or(ErrorKind::InvalidData)?)?;
                } else {
                    for _ in 0..n {
                        if let Val::Num(v) = self.val(t, depth + 1)? {
                            sum = sum.saturating_add(v);
                        }
                    }
                }
                Val::Arr(sum)
            }
            10 | 11 => Val::Num(self.u64()?),
            12 => {
                self.u64()?;
                Val::Other
            }
            _ => return Err(ErrorKind::InvalidData.into()),
        })
    }
}

pub fn parse(r: impl Read) -> Result<GgufMeta> {
    let mut r = Rd(r);
    let not = || Error::Invalid("This is not a GGUF model file.".into());
    if &r.n::<4>().map_err(|_| not())? != b"GGUF" {
        return Err(not());
    }
    let mut m = GgufMeta { version: r.u32().map_err(|_| not())?, ..Default::default() };
    if !(2..=3).contains(&m.version) {
        return Err(Error::Invalid(format!("GGUF version {} is not supported.", m.version)));
    }
    let tensors = r.u64().map_err(|_| not())?;
    let kvs = r.u64().map_err(|_| not())?;
    if tensors > 1_000_000 || kvs > 100_000 {
        return Err(Error::Invalid("The GGUF header is damaged.".into()));
    }
    let mut nums = BTreeMap::<String, Val>::new();
    let mut read = || -> std::io::Result<Option<u64>> {
        for _ in 0..kvs {
            let k = r.str(256)?;
            let ty = r.u32()?;
            let v = r.val(ty, 0)?;
            nums.insert(k, v);
        }
        let mut params = 0u64;
        for _ in 0..tensors {
            r.str(256)?;
            let dims = r.u32()?;
            if dims > 8 {
                return Err(ErrorKind::InvalidData.into());
            }
            let mut n = 1u64;
            for _ in 0..dims {
                n = n.saturating_mul(r.u64()?);
            }
            params = params.saturating_add(n);
            r.u32()?;
            r.u64()?;
        }
        Ok(Some(params))
    };
    match read() {
        Ok(p) => {
            m.complete = true;
            m.params = p.filter(|p| *p > 0);
        }
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => {}
        Err(_) => return Err(Error::Invalid("The GGUF header is damaged.".into())),
    }
    let s = |k: &str| match nums.get(k) { Some(Val::Str(s)) if !s.is_empty() => Some(s.clone()), _ => None };
    m.architecture = s("general.architecture");
    m.name = s("general.name");
    m.license = s("general.license");
    m.size_label = s("general.size_label");
    m.has_chat_template = nums.contains_key("tokenizer.chat_template");
    let a = m.architecture.clone().unwrap_or_default();
    let n = |k: &str| match nums.get(&format!("{a}.{k}")) { Some(Val::Num(v)) => Some(*v), _ => None };
    m.context_length = n("context_length");
    m.block_count = n("block_count");
    m.embedding_length = n("embedding_length");
    m.head_count = n("attention.head_count");
    m.kv_heads_total = match nums.get(&format!("{a}.attention.head_count_kv")) {
        Some(Val::Num(v)) => m.block_count.and_then(|b| b.checked_mul(*v)),
        Some(Val::Arr(sum)) => Some(*sum),
        _ => None,
    };
    m.key_length = n("attention.key_length");
    m.value_length = n("attention.value_length");
    m.expert_count = n("expert_count");
    m.expert_used = n("expert_used_count");
    if m.params.is_none() {
        if let Some(Val::Num(p)) = nums.get("general.parameter_count") {
            m.params = Some(*p);
        }
    }
    m.quant = match nums.get("general.file_type") { Some(Val::Num(t)) => file_type(*t).map(String::from), _ => None };
    Ok(m)
}

/// Read a local file's header and check that the data it promises could be there.
pub fn read_file(p: &Path) -> Result<GgufMeta> {
    let mut f = std::fs::File::open(p)?;
    let len = f.seek(SeekFrom::End(0))?;
    f.seek(SeekFrom::Start(0))?;
    let m = parse(BufReader::with_capacity(1 << 20, f))?;
    if !m.complete {
        return Err(Error::Invalid(format!("The file is cut short ({}).", crate::util::human_bytes(len))));
    }
    Ok(m)
}

fn file_type(t: u64) -> Option<&'static str> {
    Some(match t {
        0 => "F32", 1 => "F16", 2 => "Q4_0", 3 => "Q4_1", 7 => "Q8_0", 8 => "Q5_0", 9 => "Q5_1", 10 => "Q2_K",
        11 => "Q3_K_S", 12 => "Q3_K_M", 13 => "Q3_K_L", 14 => "Q4_K_S", 15 => "Q4_K_M", 16 => "Q5_K_S", 17 => "Q5_K_M",
        18 => "Q6_K", 19 => "IQ2_XXS", 20 => "IQ2_XS", 21 => "Q2_K_S", 22 => "IQ3_XS", 23 => "IQ3_XXS", 24 => "IQ1_S",
        25 => "IQ4_NL", 26 => "IQ3_S", 27 => "IQ3_M", 28 => "IQ2_S", 29 => "IQ2_M", 30 => "IQ4_XS", 31 => "IQ1_M",
        32 => "BF16", 36 => "TQ1_0", 37 => "TQ2_0",
        _ => return None,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A tiny but well-formed GGUF header (no weights), used by several test suites.
    pub fn sample() -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        let s = |b: &mut Vec<u8>, t: &str| {
            b.extend((t.len() as u64).to_le_bytes());
            b.extend(t.as_bytes());
        };
        b.extend(3u32.to_le_bytes());
        b.extend(1u64.to_le_bytes());
        b.extend(8u64.to_le_bytes());
        s(&mut b, "general.architecture");
        b.extend(8u32.to_le_bytes());
        s(&mut b, "llama");
        for (k, v) in [("llama.context_length", 131072u32), ("llama.block_count", 32), ("llama.embedding_length", 4096), ("llama.attention.head_count", 32), ("llama.attention.head_count_kv", 8), ("general.file_type", 15)] {
            s(&mut b, k);
            b.extend(4u32.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        s(&mut b, "tokenizer.ggml.tokens");
        b.extend(9u32.to_le_bytes());
        b.extend(8u32.to_le_bytes());
        b.extend(3u64.to_le_bytes());
        for t in ["a", "b", "c"] {
            s(&mut b, t);
        }
        s(&mut b, "token_embd.weight");
        b.extend(2u32.to_le_bytes());
        b.extend(4096u64.to_le_bytes());
        b.extend(1000u64.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b
    }

    #[test]
    fn full_header() {
        let m = parse(&sample()[..]).unwrap();
        assert!(m.complete);
        assert_eq!(m.architecture.as_deref(), Some("llama"));
        assert_eq!((m.context_length, m.quant.as_deref(), m.params), (Some(131072), Some("Q4_K_M"), Some(4_096_000)));
        // Llama 3 8B: 32 layers x 8 kv heads x 128 dims x 2 (k+v) x 2 bytes = 128 KiB per token
        assert_eq!(m.kv_bytes_per_token(), Some(131072.0));
    }

    #[test]
    fn truncated_header_keeps_what_was_read() {
        let s = sample();
        let m = parse(&s[..s.len() - 60]).unwrap();
        assert!(!m.complete);
        assert_eq!(m.context_length, Some(131072));
    }

    #[test]
    fn never_panics_on_hostile_input() {
        assert!(parse(&b"PK\x03\x04zip"[..]).is_err());
        let s = sample();
        for i in 0..s.len() {
            for x in [0x00, 0x7f, 0xff] {
                let mut t = s.clone();
                t[i] = x;
                let _ = parse(&t[..]).map(|m| m.kv_bytes_per_token());
            }
            let _ = parse(&s[..i]);
        }
    }
}
