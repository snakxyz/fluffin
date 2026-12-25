//! Hugging Face Hub, through its documented public API. No account or key is needed.
use super::{classify, quant, FileRef, ModelEntry, Page};
use crate::{error::*, net::*};
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Hf {
    pub net: Net,
    pub base: String,
}

const EXPAND: &[&str] = &["author", "downloads", "likes", "lastModified", "createdAt", "tags", "pipeline_tag", "gated", "gguf", "siblings", "safetensors", "trendingScore", "library_name"];

pub fn valid_repo_id(s: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.len() <= 96 && p != "." && p != ".." && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    matches!(s.split('/').collect::<Vec<_>>()[..], [a, b] if part(a) && part(b))
}

/// A repository path that is safe to recreate under a folder on Windows.
pub fn valid_file_path(p: &str) -> bool {
    const RESERVED: &[&str] = &["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];
    !p.is_empty()
        && p.len() <= 400
        && p.split('/').all(|s| {
            let stem = s.split('.').next().unwrap_or("").to_lowercase();
            !s.is_empty() && !s.starts_with('.') && !s.ends_with(['.', ' ']) && !RESERVED.contains(&stem.as_str()) && !s.chars().any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
        })
}

impl Hf {
    pub fn feed_url(&self, query: &[(&str, &str)], limit: u32) -> String {
        let mut u = url::Url::parse(&format!("{}/api/models", self.base)).expect("static base url");
        {
            let mut q = u.query_pairs_mut();
            for (k, v) in query {
                q.append_pair(k, v);
            }
            q.append_pair("limit", &limit.to_string());
            for e in EXPAND {
                q.append_pair("expand[]", e);
            }
        }
        u.into()
    }

    pub async fn page(&self, url: &str) -> Result<Page> {
        let resp = self.net.get_retry(url).await?;
        let next = resp.headers().get("link").and_then(|v| v.to_str().ok()).and_then(next_link);
        let body = read_capped(resp, 64 << 20).await?;
        let list: Vec<Value> = serde_json::from_slice(&body)?;
        Ok(Page { items: list.iter().filter_map(|v| parse_model(v, &self.base)).collect(), next })
    }

    pub async fn model(&self, id: &str) -> Result<ModelEntry> {
        if !valid_repo_id(id) {
            return Err(Error::Invalid("That is not a valid Hugging Face model name.".into()));
        }
        let mut u = url::Url::parse(&format!("{}/api/models/{id}", self.base)).map_err(|e| Error::Invalid(e.to_string()))?;
        for e in EXPAND {
            u.query_pairs_mut().append_pair("expand[]", e);
        }
        let b = read_capped(self.net.get_retry(u.as_str()).await?, 32 << 20).await?;
        parse_model(&serde_json::from_slice(&b)?, &self.base).ok_or_else(|| Error::NotFound(format!("{id} could not be read.")))
    }

    /// All files with real sizes and SHA-256 checksums.
    pub async fn files(&self, id: &str) -> Result<Vec<FileRef>> {
        if !valid_repo_id(id) {
            return Err(Error::Invalid("That is not a valid Hugging Face model name.".into()));
        }
        let mut url = Some(format!("{}/api/models/{id}/tree/main?recursive=true&limit=1000", self.base));
        let mut out = vec![];
        while let Some(u) = url.take() {
            let resp = self.net.get_retry(&u).await?;
            let next = resp.headers().get("link").and_then(|v| v.to_str().ok()).and_then(next_link);
            let list: Vec<Value> = serde_json::from_slice(&read_capped(resp, 32 << 20).await?)?;
            out.extend(list.iter().filter_map(|v| {
                let path = v["path"].as_str().filter(|p| v["type"] == "file" && valid_file_path(p))?;
                Some(FileRef {
                    path: path.into(),
                    size: v["lfs"]["size"].as_u64().or(v["size"].as_u64()).unwrap_or(0),
                    sha256: v["lfs"]["oid"].as_str().map(|s| s.trim_start_matches("sha256:").to_lowercase()).filter(|s| s.len() == 64),
                })
            }));
            if out.len() < 5000 {
                url = next;
            }
        }
        Ok(out)
    }

    pub fn file_url(&self, id: &str, path: &str) -> Result<String> {
        if !valid_repo_id(id) || !valid_file_path(path) {
            return Err(Error::Invalid("The model repository contains an unsafe file name.".into()));
        }
        let mut u = url::Url::parse(&self.base).map_err(|e| Error::Invalid(e.to_string()))?;
        u.path_segments_mut().map_err(|_| Error::Invalid("Bad address".into()))?.pop_if_empty().extend(id.split('/')).extend(["resolve", "main"]).extend(path.split('/'));
        Ok(u.into())
    }

    /// Read just the start of a GGUF file to get exact architecture data before downloading it.
    pub async fn header(&self, id: &str, path: &str) -> Result<crate::gguf::GgufMeta> {
        let rb = self.net.get(&self.file_url(id, path)?)?.header("Range", "bytes=0-524287").timeout(std::time::Duration::from_secs(25));
        let resp = send(rb).await?;
        if resp.status().as_u16() != 206 {
            return Err(Error::Invalid("The server does not support partial reads.".into()));
        }
        crate::gguf::parse(&read_capped(resp, 1 << 20).await?[..])
    }

    /// First real paragraph of the model card, as plain text.
    pub async fn summary(&self, id: &str) -> Result<Option<String>> {
        let url = self.file_url(id, "README.md")?;
        let b = read_capped(self.net.get_retry(&url).await?, 4 << 20).await?;
        Ok(first_paragraph(&String::from_utf8_lossy(&b)))
    }
}

pub fn next_link(h: &str) -> Option<String> {
    h.split(',').find(|p| p.contains("rel=\"next\"")).and_then(|p| Some(p.split_once('<')?.1.split_once('>')?.0.to_string()))
}

pub fn first_paragraph(md: &str) -> Option<String> {
    let body = md.strip_prefix("---").and_then(|r| r.split_once("\n---").map(|x| x.1)).unwrap_or(md);
    let tag = regex::Regex::new(r"<[^>]*>|!\[[^\]]*\]\([^)]*\)").unwrap();
    let link = regex::Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap();
    let mut code = false;
    for para in body.split("\n\n") {
        if para.matches("```").count() % 2 == 1 {
            code = !code;
            continue;
        }
        let t = tag.replace_all(para, " ");
        let t = link.replace_all(&t, "$1");
        let t = t.trim();
        if code || t.contains("```") || t.starts_with(['#', '|', '-', '*', '>', '=']) && !t.starts_with("**") {
            continue;
        }
        // A row of links is navigation, not a description.
        if para.matches("](").count() + para.matches("<a ").count() > 2 {
            continue;
        }
        let t = t.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'");
        let t = t.replace(['*', '`', '\\'], "").split_whitespace().collect::<Vec<_>>().join(" ");
        // How the files were made says nothing about what the model is for.
        let about_files = ["authors:", "imatrix", "quants made", "quantized using", "quantized with"].iter().any(|w| t.to_lowercase().contains(w));
        if !about_files && t.split(' ').count() >= 8 {
            let mut out: String = t.chars().take(420).collect();
            if out.len() < t.len() {
                out.truncate(out.rfind(' ').unwrap_or(out.len()));
                out.push('…');
            }
            return Some(out);
        }
    }
    None
}

fn is_mmproj(p: &str) -> bool {
    p.rsplit('/').next().unwrap_or(p).to_lowercase().contains("mmproj")
}

/// Statistics used while compressing a model. Never a model, whatever the file ending says.
fn is_imatrix(p: &str) -> bool {
    p.to_lowercase().contains("imatrix")
}

/// "E2B" states the effective size. The file holds up to about 2.5 times as many numbers.
fn is_effective(name: &str) -> bool {
    static R: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)(?:^|[-_ .])E\d+B(?:[-_ .]|$)").unwrap());
    R.is_match(name)
}

/// Draft models used to speed up another model. They cannot chat on their own.
fn is_draft(p: &str) -> bool {
    static R: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)(?:^|[-_./])(?:dflash\d*|eagle\d*|draft|mtp)(?:[-_.]|$)").unwrap());
    R.is_match(p.rsplit('/').next().unwrap_or(p))
}

/// The registry reads one file per repository, which may be a draft, a projector or the
/// first part of a split model. Believe its parameter count only when it can be the whole model.
fn trusted_params(total: Option<u64>, arch: Option<&str>, split: bool, named: Option<u64>) -> Option<u64> {
    let t = total.filter(|t| *t > 0)?;
    let whole = !split && arch.is_some_and(|a| !is_draft(a) && a != "clip");
    let agrees = named.is_none_or(|n| (0.5..2.0).contains(&(t as f64 / n as f64)));
    (whole && agrees).then_some(t)
}

pub fn parse_model(v: &Value, base: &str) -> Option<ModelEntry> {
    let id = v["id"].as_str().or(v["modelId"].as_str()).filter(|s| valid_repo_id(s))?;
    if v["private"].as_bool() == Some(true) || v["disabled"].as_bool() == Some(true) {
        return None;
    }
    let tags: Vec<String> = v["tags"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default();
    let tagged = |p: &str| tags.iter().find_map(|t| t.strip_prefix(p).map(String::from));
    let files: Vec<&str> = v["siblings"].as_array().map(|a| a.iter().filter_map(|s| s["rfilename"].as_str()).collect()).unwrap_or_default();
    let ggufs: Vec<&str> = files.iter().copied().filter(|f| f.to_lowercase().ends_with(".gguf")).collect();
    let is_gguf = !ggufs.is_empty() || tags.iter().any(|t| t == "gguf");
    let name = id.split('/').nth(1)?;
    let task = v["pipeline_tag"].as_str();
    let mut quants: Vec<String> = vec![];
    for f in ggufs.iter().filter(|f| !is_mmproj(f) && !is_draft(f) && !is_imatrix(f)) {
        if let Some(q) = quant::from_filename(f) {
            if !quants.contains(&q) {
                quants.push(q);
            }
        }
    }
    let projector = ggufs.iter().any(|f| is_mmproj(f));
    let architecture = v["gguf"]["architecture"].as_str().filter(|a| !is_draft(a) && *a != "clip").map(String::from).or_else(|| if is_gguf { None } else { v["config"]["model_type"].as_str().map(String::from) });
    let base_model = tags.iter().filter_map(|t| t.strip_prefix("base_model:")).map(|t| t.split_once(':').map(|x| x.1).unwrap_or(t)).find(|t| valid_repo_id(t)).map(String::from);
    let named = [Some(name), base_model.as_deref()].into_iter().flatten().filter(|n| !is_effective(n)).find_map(quant::params_from_name);
    let split = ggufs.iter().any(|f| f.contains("-of-0"));
    let published = if is_gguf { trusted_params(v["gguf"]["total"].as_u64(), architecture.as_deref(), split, named) } else { v["safetensors"]["total"].as_u64().filter(|p| *p > 0) };
    let params = published.or(named);
    let license = tagged("license:");
    let mut categories = classify::categories(task, &tags, name);
    if projector && !categories.iter().any(|c| c == "vision") {
        categories.insert(0, "vision".into());
    }
    let custom_code = tags.iter().any(|t| t == "custom_code");
    let chat_ok = is_gguf && !quants.is_empty() || is_gguf && !ggufs.is_empty();
    let non_chat = architecture.as_deref().is_some_and(classify::is_non_chat_arch) || categories.iter().any(|c| matches!(c.as_str(), "audio" | "embedding" | "image"));
    let task_text = task.map(|t| t.replace('-', " "));
    let description = match (&base_model, &task_text, is_gguf) {
        (Some(b), Some(t), true) => format!("GGUF build of {b} for {t}."),
        (Some(b), None, true) => format!("GGUF build of {b}."),
        (Some(b), Some(t), false) => format!("Based on {b}, for {t}."),
        (None, Some(t), true) => format!("GGUF model for {t}."),
        (None, Some(t), false) => format!("Model for {t}."),
        _ => "The publisher has not described this model.".into(),
    };
    Some(ModelEntry {
        key: format!("hf:{id}"),
        source: "huggingface".into(),
        id: id.into(),
        name: name.trim_end_matches("-GGUF").trim_end_matches("-gguf").into(),
        creator: id.split('/').next()?.into(),
        base_model,
        description,
        params,
        params_published: published.is_some(),
        active_params: quant::active_params(name),
        architecture,
        context_length: v["gguf"]["context_length"].as_u64().filter(|c| *c > 0),
        license_class: classify::license_class(license.as_deref()),
        license,
        gated: v["gated"].as_bool() == Some(true) || v["gated"].is_string(),
        cloud: false,
        downloads: v["downloads"].as_u64(),
        likes: v["likes"].as_u64(),
        trending: v["trendingScore"].as_f64(),
        updated_at: v["lastModified"].as_str().map(String::from),
        created_at: v["createdAt"].as_str().map(String::from),
        task: task.map(String::from),
        categories,
        capabilities: {
            let mut c = vec![];
            if projector || task == Some("image-text-to-text") { c.push("vision".to_string()); }
            if tags.iter().any(|t| t == "tools" || t == "function-calling" || t == "tool-use") { c.push("tools".into()); }
            c
        },
        format: if is_gguf { "gguf" } else if tags.iter().any(|t| t == "safetensors") { "safetensors" } else { "other" }.into(),
        runtimes: if chat_ok && !non_chat { vec!["llamacpp".into()] } else { vec![] },
        family: classify::family_key(id),
        url: format!("{base}/{id}"),
        custom_code,
        projector,
        quants,
    })
}

/// Group a repository's GGUF files into downloadable versions. Split files belong together.
pub fn variants(files: &[FileRef]) -> (Vec<super::Variant>, Option<FileRef>) {
    let split = regex::Regex::new(r"(?i)-(\d{5})-of-(\d{5})\.gguf$").unwrap();
    let mut groups: BTreeMap<String, Vec<FileRef>> = BTreeMap::new();
    let mut proj: Vec<&FileRef> = vec![];
    let ggufs = || files.iter().filter(|f| f.path.to_lowercase().ends_with(".gguf") && !is_imatrix(&f.path));
    // Leave draft files out, unless the whole repository is named that way.
    let has_main = ggufs().any(|f| !is_mmproj(&f.path) && !is_draft(&f.path));
    for f in ggufs().filter(|f| !has_main || !is_draft(&f.path)) {
        if is_mmproj(&f.path) {
            proj.push(f);
        } else {
            groups.entry(split.replace(&f.path, ".gguf").to_string()).or_default().push(f.clone());
        }
    }
    let mut out: Vec<super::Variant> = groups
        .into_iter()
        .filter_map(|(id, mut fs)| {
            fs.sort_by(|a, b| a.path.cmp(&b.path));
            // Offer a split model only when every part is present.
            if let Some(c) = split.captures(&fs[0].path) {
                if c[2].parse::<usize>().ok()? != fs.len() {
                    return None;
                }
            }
            let quant = quant::from_filename(&id);
            Some(super::Variant {
                label: quant.clone().unwrap_or_else(|| id.rsplit('/').next().unwrap_or(&id).trim_end_matches(".gguf").into()),
                bits: quant.as_deref().and_then(quant::bits),
                quant,
                size: Some(fs.iter().map(|f| f.size).sum()).filter(|s| *s > 0),
                size_exact: true,
                files: fs,
                id,
                params: None,
                compat: None,
            })
        })
        .collect();
    out.sort_by_key(|v| v.size.unwrap_or(0));
    // f16 projectors are the usual choice; otherwise the smallest one.
    proj.sort_by_key(|f| (!(f.path.to_lowercase().contains("f16") && !f.path.to_lowercase().contains("bf16")), f.size));
    (out, proj.first().map(|f| (*f).clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_listing_entry() {
        let v = json!({"id":"bartowski/Llama-3.2-1B-Instruct-GGUF","author":"bartowski","downloads":123456,"likes":99,"gated":false,"lastModified":"2024-10-08T19:38:20.000Z",
            "pipeline_tag":"text-generation","tags":["gguf","license:llama3.2","base_model:meta-llama/Llama-3.2-1B-Instruct","base_model:quantized:meta-llama/Llama-3.2-1B-Instruct"],
            "gguf":{"total":1235814432u64,"architecture":"llama","context_length":131072},
            "siblings":[{"rfilename":"Llama-3.2-1B-Instruct-Q4_K_M.gguf"},{"rfilename":"Llama-3.2-1B-Instruct-Q8_0.gguf"},{"rfilename":"README.md"}]});
        let m = parse_model(&v, "https://huggingface.co").unwrap();
        assert_eq!((m.params, m.params_published, m.context_length), (Some(1235814432), true, Some(131072)));
        assert_eq!(m.quants, ["Q4_K_M", "Q8_0"]);
        assert_eq!(m.base_model.as_deref(), Some("meta-llama/Llama-3.2-1B-Instruct"));
        assert_eq!(m.runtimes, ["llamacpp"]);
        assert_eq!(m.license_class, classify::LicenseClass::OpenWeight);
    }

    #[test]
    fn partial_sizes_are_not_believed() {
        // All three are real repositories, where the registry had read something else than the model.
        let split = json!({"id":"x/Qwen4-35B-A3B-GGUF","tags":["gguf"],"gguf":{"total":26817024u64,"architecture":"qwen4exp"},"siblings":[{"rfilename":"Qwen4-35B-A3B-Q4_K_M-00001-of-00002.gguf"}]});
        let m = parse_model(&split, "x").unwrap();
        assert_eq!((m.params, m.params_published), (Some(35_000_000_000), false));
        let draft = json!({"id":"x/Bonsai-2-9B-gguf","tags":["gguf"],"gguf":{"total":1470621184u64,"architecture":"dflash"},"siblings":[{"rfilename":"Bonsai-2-9B-DFlash2-Q8_0.gguf"},{"rfilename":"Bonsai-2-9B-Q2_0.gguf"}]});
        let m = parse_model(&draft, "x").unwrap();
        assert_eq!((m.params, m.architecture, m.quants), (Some(9_000_000_000), None, vec!["Q2_0".to_string()]));
        let unknown = json!({"id":"x/Flash-Next-GGUF","tags":["gguf"],"gguf":{"total":2988441600u64},"siblings":[{"rfilename":"a-IQ2_XS-00001-of-00002.gguf"}]});
        assert_eq!(parse_model(&unknown, "x").unwrap().params, None);
        // Gemma 4 E2B really holds 4.6 billion numbers. Without that figure the size is not known.
        let e = |total: u64| parse_model(&json!({"id":"x/gemma-4-E2B-it-GGUF","tags":["gguf"],"gguf":{"total":total,"architecture":"gemma4"},"siblings":[{"rfilename":"a-Q4_K_M.gguf"}]}), "x").unwrap().params;
        assert_eq!((e(4_647_450_147), e(0)), (Some(4_647_450_147), None));
        let f = |p: &str| FileRef { path: p.into(), size: 1, sha256: None };
        assert_eq!(variants(&[f("m-Q4_K_M.gguf"), f("m-DFlash2-Q8_0.gguf"), f("m-MTP-Q8_0.gguf"), f("m.imatrix.gguf"), f("m-imatrix.gguf")]).0.len(), 1);
        assert_eq!(variants(&[f("eagle-7b-Q4_K_M.gguf")]).0.len(), 1);
    }

    #[test]
    fn missing_data_stays_missing() {
        let m = parse_model(&json!({"id":"a/mystery"}), "https://huggingface.co").unwrap();
        assert!(m.params.is_none() && m.license.is_none() && m.downloads.is_none() && m.context_length.is_none() && m.runtimes.is_empty());
        for bad in [json!({}), json!({"id":"../../etc"}), json!({"id":"a/b","private":true}), json!([1]), json!(null)] {
            assert!(parse_model(&bad, "x").is_none());
        }
    }

    #[test]
    fn non_runnable_models_are_not_advertised() {
        let v = json!({"id":"a/whisper-large","pipeline_tag":"automatic-speech-recognition","tags":["safetensors"],"safetensors":{"total":1500000000u64}});
        assert!(parse_model(&v, "x").unwrap().runtimes.is_empty());
        let v = json!({"id":"a/nomic-embed-GGUF","tags":["gguf"],"gguf":{"architecture":"nomic-bert"},"siblings":[{"rfilename":"x-Q8_0.gguf"}]});
        assert!(parse_model(&v, "x").unwrap().runtimes.is_empty());
    }

    #[test]
    fn groups_split_files() {
        let f = |p: &str, s| FileRef { path: p.into(), size: s, sha256: None };
        let (v, mm) = variants(&[
            f("m-Q4_K_M.gguf", 10), f("Q8_0/m-Q8_0-00001-of-00002.gguf", 7), f("Q8_0/m-Q8_0-00002-of-00002.gguf", 8),
            f("F16/m-F16-00001-of-00003.gguf", 9), f("mmproj-m-f16.gguf", 2), f("mmproj-m-BF16.gguf", 1), f("README.md", 1),
        ]);
        assert_eq!(v.iter().map(|x| (x.label.as_str(), x.size, x.files.len())).collect::<Vec<_>>(), [("Q4_K_M", Some(10), 1), ("Q8_0", Some(15), 2)]);
        assert_eq!(mm.unwrap().path, "mmproj-m-f16.gguf");
    }

    #[test]
    fn unsafe_names() {
        for bad in ["../x.gguf", "a/../b", "/abs", "C:/x", "a\\b", "con.gguf", "x.gguf ", ".git/config", "a//b", "x\0y", ""] {
            assert!(!valid_file_path(bad), "{bad:?}");
        }
        assert!(valid_file_path("sub dir/Model-Q4_K_M.gguf"));
        for bad in ["a", "a/b/c", "../b", "a/..", "a b/c", "a/b?x"] {
            assert!(!valid_repo_id(bad), "{bad}");
        }
    }

    #[test]
    fn links_and_cards() {
        assert_eq!(next_link("<https://huggingface.co/api/models?cursor=abc>; rel=\"next\"").as_deref(), Some("https://huggingface.co/api/models?cursor=abc"));
        assert_eq!(next_link("<x>; rel=\"prev\""), None);
        let md = "---\nlicense: mit\n---\n# Title\n\n<img src=x>\n\n**Model** is a [small](http://x) language model that runs well on ordinary laptops today.\n";
        assert_eq!(first_paragraph(md).unwrap(), "Model is a small language model that runs well on ordinary laptops today.");
    }
}
