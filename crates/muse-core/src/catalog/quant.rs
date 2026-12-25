//! Quantisation labels and their average bits per weight, as published in the
//! llama.cpp quantize documentation. Used only when a real file size is not known yet.
use regex::Regex;
use std::sync::LazyLock;

const BITS: &[(&str, f64)] = &[
    ("IQ1_S", 2.01), ("IQ1_M", 2.15), ("IQ2_XXS", 2.38), ("IQ2_XS", 2.59), ("IQ2_S", 2.74), ("IQ2_M", 2.93),
    ("Q2_K_S", 2.97), ("Q2_K_L", 3.2), ("Q2_K", 3.16), ("IQ3_XXS", 3.25), ("IQ3_XS", 3.5), ("IQ3_S", 3.66), ("IQ3_M", 3.76),
    ("Q3_K_S", 3.64), ("Q3_K_M", 4.0), ("Q3_K_L", 4.3), ("Q3_K_XL", 4.4), ("IQ4_XS", 4.46), ("IQ4_NL", 4.68), ("Q4_0", 4.66),
    ("Q4_1", 5.15), ("Q4_K_S", 4.67), ("Q4_K_M", 4.89), ("Q4_K_L", 5.0), ("Q4_K_XL", 5.0), ("Q5_0", 5.61), ("Q5_1", 6.0),
    ("Q5_K_S", 5.57), ("Q5_K_M", 5.7), ("Q5_K_L", 5.8), ("Q5_K_XL", 5.8), ("Q6_K_L", 6.7), ("Q6_K_XL", 6.7), ("Q6_K", 6.56),
    ("Q8_0", 8.5), ("Q8_K_XL", 9.5), ("BF16", 16.0), ("F16", 16.0), ("F32", 32.0), ("TQ1_0", 1.69), ("TQ2_0", 2.06), ("MXFP4", 4.6),
];

static RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[-._/ ])((?:UD-)?(?:IQ\d_[A-Z]+|Q\d_K(?:_(?:XL|S|M|L))?|Q\d_[01]|TQ\d_0|BF16|F16|F32|MXFP4))(?:[-._/ ]|$)").unwrap()
});

/// Find the quantisation label in a file name or path. The last match wins.
pub fn from_filename(path: &str) -> Option<String> {
    let base = path.rsplit('/').next().unwrap_or(path);
    let find = |s: &str| RE.captures_iter(s).last().map(|c| c[1].to_uppercase());
    find(base).or_else(|| find(path))
}

pub fn bits(label: &str) -> Option<f64> {
    let l = label.to_uppercase();
    let l = l.trim_start_matches("UD-");
    BITS.iter().find(|(n, _)| *n == l).map(|(_, b)| *b)
}

pub fn estimate_size(params: u64, label: &str) -> Option<u64> {
    bits(label).map(|b| (params as f64 * b / 8.0) as u64)
}

/// "7B", "1.5b", "270M", "8x7B" -> parameter count. Only as reliable as the name it came from.
pub fn params_from_name(name: &str) -> Option<u64> {
    static P: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:^|[-_ .:/])(?:(\d{1,2})x)?e?(\d{1,4}(?:\.\d{1,2})?)([bm])(?:[-_ .:/]|$)").unwrap());
    let c = P.captures(name)?;
    let n: f64 = c[2].parse().ok()?;
    let mul = c.get(1).and_then(|m| m.as_str().parse::<f64>().ok()).unwrap_or(1.0);
    let unit = if c[3].eq_ignore_ascii_case("b") { 1e9 } else { 1e6 };
    Some((n * mul * unit) as u64).filter(|p| *p >= 1_000_000)
}

/// Mixture-of-experts names state the active size: "30B-A3B" -> 3 billion.
pub fn active_params(name: &str) -> Option<u64> {
    static A: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)-A(\d{1,3}(?:\.\d+)?)B(?:[-_.]|$)").unwrap());
    A.captures(name)?[1].parse::<f64>().ok().map(|n| (n * 1e9) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels() {
        for (f, q) in [
            ("Llama-3.2-1B-Instruct-Q4_K_M.gguf", Some("Q4_K_M")), ("model.IQ2_XXS.gguf", Some("IQ2_XXS")),
            ("Qwen3-UD-Q4_K_XL.gguf", Some("UD-Q4_K_XL")), ("BF16/x-BF16-00001-of-00002.gguf", Some("BF16")),
            ("gemma-3-4b-it-q8_0.gguf", Some("Q8_0")), ("x-Q2_K_L.gguf", Some("Q2_K_L")), ("x-Q6_K.gguf", Some("Q6_K")),
            ("mystery.gguf", None), ("README.md", None),
        ] {
            assert_eq!(from_filename(f).as_deref(), q, "{f}");
            if let Some(q) = q { assert!(bits(q).is_some(), "{q}"); }
        }
    }
    #[test]
    fn sizes() {
        assert_eq!(params_from_name("bartowski/Llama-3.2-1B-Instruct-GGUF"), Some(1_000_000_000));
        assert_eq!(params_from_name("Mixtral-8x7B-v0.1"), Some(56_000_000_000));
        assert_eq!(params_from_name("Qwen2.5-0.5B"), Some(500_000_000));
        assert_eq!(params_from_name("gemma-3-270m-it"), Some(270_000_000));
        assert_eq!(params_from_name("phi-4"), None);
        assert_eq!(active_params("Qwen3-30B-A3B-Instruct"), Some(3_000_000_000));
        let gb = estimate_size(8_030_000_000, "Q4_K_M").unwrap() as f64 / 1e9;
        assert!((4.8..5.0).contains(&gb), "{gb}"); // published file: 4.92 GB
    }
}
