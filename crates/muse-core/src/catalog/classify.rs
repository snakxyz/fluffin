//! Sorting models into categories and licence groups using only what registries publish
//! (task tag, tags, name). Nothing here guesses quality.
use serde::{Deserialize, Serialize};

pub const CATEGORIES: &[&str] = &["chat", "reasoning", "coding", "vision", "audio", "embedding", "specialised", "image"];

pub fn categories(task: Option<&str>, tags: &[String], name: &str) -> Vec<String> {
    let n = name.to_lowercase();
    let words: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |xs: &[&str]| xs.iter().any(|x| words.contains(x) || tags.iter().any(|t| t.eq_ignore_ascii_case(x)));
    let sub = |xs: &[&str]| xs.iter().any(|x| n.contains(x));
    let mut c: Vec<&str> = vec![];
    match task.unwrap_or("") {
        "image-text-to-text" | "visual-question-answering" | "image-to-text" | "any-to-any" | "video-text-to-text" | "document-question-answering" => c.push("vision"),
        "automatic-speech-recognition" | "text-to-speech" | "text-to-audio" | "audio-text-to-text" | "audio-to-audio" | "audio-classification" => c.push("audio"),
        "feature-extraction" | "sentence-similarity" | "text-ranking" => c.push("embedding"),
        "text-to-image" | "image-to-image" | "text-to-video" | "image-to-video" | "image-text-to-image" => c.push("image"),
        "translation" => c.push("specialised"),
        _ => {}
    }
    // Video and image generators often ship a language model as a helper, so the name decides.
    if words.iter().any(|w| ["flux", "sdxl", "comfyui", "hunyuanvideo", "wan2", "ltxv", "ltx"].contains(w) || w.starts_with("wan2")) || sub(&["stable-diffusion", "text-to-video", "text-to-image", "-i2v", "-t2v"]) {
        return vec!["image".into()];
    }
    let other = c.iter().any(|x| matches!(*x, "audio" | "embedding" | "image"));
    if !other {
        if has(&["embedding", "embeddings", "embed", "reranker"]) || sub(&["-embed"]) {
            return vec!["embedding".into()];
        }
        if has(&["code", "coder", "coding", "codestral", "starcoder", "devstral", "codellama", "codegemma"]) || sub(&["coder", "codeqwen"]) {
            c.push("coding");
        }
        if has(&["reasoning", "thinking", "reasoner", "r1", "qwq", "magistral", "cot"]) {
            c.push("reasoning");
        }
        if has(&["math", "mathstral", "medical", "biology", "chemistry", "science", "translation", "roleplay", "creative-writing", "storywriting", "legal", "finance", "meditron", "medgemma"]) && !c.contains(&"specialised") {
            c.push("specialised");
        }
        if c.is_empty() || c == ["reasoning"] || c == ["vision"] {
            c.push("chat");
        }
    }
    c.dedup();
    c.into_iter().map(String::from).collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LicenseClass {
    /// OSI-style licence: use, change and share, including commercially.
    OpenSource,
    /// Weights are free to download under the maker's own terms.
    OpenWeight,
    /// Non-commercial or research-only terms.
    Restricted,
    #[default]
    Unknown,
}

pub fn license_class(l: Option<&str>) -> LicenseClass {
    let Some(l) = l.map(|l| l.to_lowercase()) else { return LicenseClass::Unknown };
    let any = |xs: &[&str]| xs.iter().any(|x| l.contains(x));
    if l.is_empty() || matches!(l.as_str(), "other" | "unknown") {
        LicenseClass::Unknown
    } else if any(&["-nc", "noncommercial", "non-commercial", "research", "mnpl", "mrl"]) {
        LicenseClass::Restricted
    } else if any(&["apache", "mit", "bsd", "isc", "cc0", "unlicense", "mpl", "lgpl", "gpl", "cc-by-4", "cc-by-sa", "wtfpl", "zlib", "artistic", "afl", "ecl", "bsl-1.0", "cdla-permissive"]) {
        LicenseClass::OpenSource
    } else {
        LicenseClass::OpenWeight
    }
}

/// llama.cpp architectures that are not text generators.
pub fn is_non_chat_arch(a: &str) -> bool {
    let a = a.to_lowercase();
    a.contains("bert") || a.contains("embedding") || matches!(a.as_str(), "clip" | "mmproj" | "t5encoder" | "whisper" | "flux" | "sd1" | "sdxl" | "sd3" | "wan" | "ltxv" | "hunyuan" | "hunyuan_video" | "qwen_image" | "wavtokenizer-dec" | "pig" | "cog" | "aura" | "hidream" | "cosmos" | "lumina2" | "z_image" | "chroma" | "snac")
}

/// Same model, different repackager: "bartowski/Llama-3.2-1B-Instruct-GGUF" and
/// "unsloth/Llama-3.2-1B-Instruct-GGUF" share a key.
pub fn family_key(id: &str) -> String {
    let n = id.rsplit('/').next().unwrap_or(id).to_lowercase();
    let mut n = n.replace(['_', '.', ' '], "-");
    loop {
        let before = n.len();
        for s in ["-gguf", "-imatrix", "-i1", "-qat", "-q4-0", "-q4-k-m", "-q8-0", "-quantized", "-unsloth", "-bnb-4bit", "-hf"] {
            if let Some(x) = n.strip_suffix(s) {
                n = x.to_string();
            }
        }
        for p in ["meta-llama-", "meta-", "google-", "mistralai-", "microsoft-", "nvidia-", "qwen-qwen", "openai-"] {
            if let Some(x) = n.strip_prefix(p) {
                n = if p == "qwen-qwen" { format!("qwen{x}") } else if p.starts_with("meta-llama") { format!("llama-{x}") } else { x.to_string() };
            }
        }
        if n.len() == before {
            // Registries disagree on whether a Muse name includes its size.
            static SIZE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^(muse-.+?)-\d+b(?:-a\d+b)?$").unwrap());
            return SIZE.captures(&n).map_or(n.clone(), |c| c[1].to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cat(t: &str, tags: &[&str], n: &str) -> Vec<String> {
        categories(Some(t).filter(|t| !t.is_empty()), &tags.iter().map(|s| s.to_string()).collect::<Vec<_>>(), n)
    }
    #[test]
    fn cats() {
        assert_eq!(cat("text-generation", &[], "Qwen2.5-Coder-7B-Instruct-GGUF"), ["coding"]);
        assert_eq!(cat("text-generation", &[], "DeepSeek-R1-Distill-Qwen-7B"), ["reasoning", "chat"]);
        assert_eq!(cat("image-text-to-text", &[], "gemma-3-4b-it-GGUF"), ["vision", "chat"]);
        assert_eq!(cat("", &[], "nomic-embed-text"), ["embedding"]);
        assert_eq!(cat("automatic-speech-recognition", &[], "whisper-large-v3"), ["audio"]);
        assert_eq!(cat("text-to-image", &["code"], "FLUX.1"), ["image"]);
        assert_eq!(cat("", &[], "Llama-3.2-1B"), ["chat"]);
    }
    #[test]
    fn licences() {
        use LicenseClass::*;
        for (l, c) in [("apache-2.0", OpenSource), ("mit", OpenSource), ("llama3.2", OpenWeight), ("gemma", OpenWeight), ("cc-by-nc-4.0", Restricted), ("cc-by-4.0", OpenSource), ("other", Unknown)] {
            assert_eq!(license_class(Some(l)), c, "{l}");
        }
        assert_eq!(license_class(None), Unknown);
    }
    #[test]
    fn families() {
        assert_eq!(family_key("meta-models/Muse-Glimmer-1.5-30B-GGUF"), family_key("muse-glimmer-1.5"));
        assert_eq!(family_key("ggml-org/Muse-Spark-Open-816B-A42B-GGUF"), "muse-spark-open");
        assert_ne!(family_key("muse-glimmer"), family_key("muse-glimmer-1.5"));
        assert_eq!(family_key("bartowski/Llama-3.2-1B-Instruct-GGUF"), family_key("unsloth/Llama-3.2-1B-Instruct-GGUF"));
        assert_eq!(family_key("bartowski/Meta-Llama-3.1-8B-Instruct-GGUF"), family_key("x/Llama-3.1-8B-Instruct-i1-GGUF"));
        assert_eq!(family_key("bartowski/google_gemma-3-4b-it-GGUF"), family_key("unsloth/gemma-3-4b-it-GGUF"));
        assert_ne!(family_key("a/Qwen3-8B-GGUF"), family_key("a/Qwen3-4B-GGUF"));
    }
}
