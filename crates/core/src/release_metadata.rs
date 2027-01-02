//! Parse only stable releases and compatible, digest-bearing assets from our repository.
use serde_json::Value;

pub const REPOSITORY: &str = "https://github.com/deco9er/volna-expressive-multiplatform";
pub const RELEASES: &str = "https://github.com/deco9er/volna-expressive-multiplatform/releases";
pub const LATEST_API: &str = "https://api.github.com/repos/deco9er/volna-expressive-multiplatform/releases/latest";
const MAX_ASSET: u64 = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform { ArchX64, LinuxX64, WindowsX64, AndroidArm64, AndroidX64, Unsupported }
impl Platform {
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::ArchX64 => &["Volna-Expensive-linux-x86_64.tar.gz", "volna-expressive-linux-x86_64.pkg.tar.zst", "volna-expressive-linux-x86_64.tar.gz"],
            Self::LinuxX64 => &["Volna-Expensive-linux-x86_64.tar.gz", "volna-expressive-linux-x86_64.tar.gz"],
            Self::WindowsX64 => &["Volna-Expensive.exe"],
            Self::AndroidArm64 => &["Volna-Expensive.apk"],
            Self::AndroidX64 => &["Volna-Expensive-x86_64.apk"],
            Self::Unsupported => &[],
        }
    }
}

pub fn arch_linux(os_release: &str) -> bool {
    os_release.lines().filter_map(|line| line.split_once('=')).any(|(key,value)| {
        let value = value.trim().trim_matches('"').trim_matches('\'');
        (key == "ID" && value == "arch") || (key == "ID_LIKE" && value.split_ascii_whitespace().any(|id| id == "arch"))
    })
}

pub fn platform() -> Platform {
    if cfg!(all(target_os = "android", target_arch = "aarch64")) { Platform::AndroidArm64 }
    else if cfg!(all(target_os = "android", target_arch = "x86_64")) { Platform::AndroidX64 }
    else if cfg!(all(target_os = "windows", target_arch = "x86_64")) { Platform::WindowsX64 }
    else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        if std::fs::read_to_string("/etc/os-release").is_ok_and(|s| arch_linux(&s)) { Platform::ArchX64 }
        else { Platform::LinuxX64 }
    } else { Platform::Unsupported }
}

#[derive(Clone, Debug)]
pub struct Asset {
    name: String,
    url: String,
    size: u64,
    sha256: String,
}
impl Asset {
    pub fn name(&self) -> &str { &self.name }
    pub fn url(&self) -> &str { &self.url }
    pub fn size(&self) -> u64 { self.size }
    pub fn sha256(&self) -> &str { &self.sha256 }
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub signature: String,
    pub page: String,
    pub asset: Option<Asset>,
    // Legacy desktop source in the Android archive has a Windows updater.
    // Always None: no executable replacement is offered by the Volna checker.
    pub exe: Option<(String, u64, String)>,
}

/// Strict SemVer stable core only, with an optional single v prefix. No suffix,
/// whitespace, missing parts, extra parts, overflow or leading zeros.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let v = s.strip_prefix('v').unwrap_or(s);
    let mut it = v.split('.');
    let part = |p: &str| {
        if p.is_empty() || (p.len() > 1 && p.starts_with('0')) || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse::<u32>().ok()
    };
    let value = (part(it.next()?)?, part(it.next()?)?, part(it.next()?)?);
    if it.next().is_some() { None } else { Some(value) }
}

pub fn changes_url(version: &str) -> String {
    // All versions are checked; never pass arbitrary tag/path segments.
    if parse_version(version).is_some() {
        format!("{RELEASES}/tag/v{}", version.strip_prefix('v').unwrap_or(version))
    } else {
        RELEASES.into()
    }
}

fn strip_inline_markdown(line: &str) -> String {
    let mut s = line.replace("**", "").replace("__", "").replace('`', "");
    // Convert markdown links [label](url) -> label.
    while let Some(open) = s.find('[') {
        let Some(mid) = s[open..].find("](").map(|i| open + i) else { break };
        let Some(close) = s[mid + 2..].find(')').map(|i| mid + 2 + i) else { break };
        let label = s[open + 1..mid].to_string();
        s.replace_range(open..=close, &label);
    }
    s
}

pub fn format_notes(body: &str) -> String {
    let mut out = Vec::new();
    let mut prev_blank = true;
    for raw in body.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("<!--") {
            continue;
        }
        if trimmed.is_empty() {
            if !prev_blank {
                out.push(String::new());
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;
        let leading_spaces = raw.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        let line = if trimmed.starts_with('#') {
            strip_inline_markdown(trimmed.trim_start_matches('#').trim())
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let content = strip_inline_markdown(rest.trim());
            if leading_spaces >= 2 {
                format!("   ◦ {content}")
            } else {
                format!("• {content}")
            }
        } else if let Some(rest) = trimmed.strip_prefix("• ") {
            let content = strip_inline_markdown(rest.trim());
            if leading_spaces >= 2 {
                format!("   ◦ {content}")
            } else {
                format!("• {content}")
            }
        } else {
            strip_inline_markdown(trimmed)
        };
        out.push(line);
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let joined = out.join("\n");
    if joined.trim().is_empty() {
        "Автор выпуска не добавил описание.".into()
    } else {
        joined.chars().take(5000).collect()
    }
}

pub fn parse_release(v: &Value, current: &str, platform: Platform) -> Result<Option<Release>, &'static str> {
    let current = parse_version(current).ok_or("Непонятная локальная версия")?;
    if v.get("draft").and_then(Value::as_bool) != Some(false) ||
        v.get("prerelease").and_then(Value::as_bool) != Some(false) { return Ok(None); }
    let tag = v.get("tag_name").and_then(Value::as_str).ok_or("В релизе нет версии")?;
    let latest = parse_version(tag).ok_or("Релиз не имеет стабильной версии X.Y.Z")?;
    if latest <= current { return Ok(None); }
    let canonical_page = format!("{RELEASES}/tag/{tag}");
    let assets = v.get("assets").and_then(Value::as_array);
    let asset = platform.names().iter().find_map(|name| {
        let mut matches = assets?.iter().filter(|a| a.get("name").and_then(Value::as_str) == Some(*name));
        let a = matches.next()?;
        if matches.next().is_some() || a.get("state").and_then(Value::as_str) != Some("uploaded") { return None; }
        let url = format!("{RELEASES}/download/{tag}/{name}");
        if a.get("browser_download_url").and_then(Value::as_str) != Some(url.as_str()) { return None; }
        let size = a.get("size").and_then(Value::as_u64)?;
        if size == 0 || size > MAX_ASSET { return None; }
        let digest = a.get("digest").and_then(Value::as_str)?.strip_prefix("sha256:")?;
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
        Some(Asset { name: name.to_string(), url, size, sha256: digest.to_ascii_lowercase() })
    });
    let body = v["body"].as_str().unwrap_or("");
    let signature = body.lines().find_map(|line|line.trim().strip_prefix("<!-- windows-rsa-sha256:")?.strip_suffix(" -->")).unwrap_or("").to_string();
    let notes = format_notes(body);
    Ok(Some(Release { notes, signature, version: tag.strip_prefix('v').unwrap_or(tag).into(), page: canonical_page, asset, exe: None }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn release(tag: &str) -> Value {
        json!({"tag_name": tag, "draft": false, "prerelease": false, "html_url": "https://evil.invalid/",
            "assets":[]})
    }
    fn asset(tag: &str, name: &str) -> Value {
        json!({"state":"uploaded","name":name,
            "browser_download_url":format!("{RELEASES}/download/{tag}/{name}"),
            "digest":format!("sha256:{}","aB".repeat(32)), "size":12345})
    }
    #[test] fn extracts_visible_notes_and_separate_signature() {
        let mut v=release("v1.2.25");
        v["body"]=json!("## Что добавлено\r\n• Прогресс\r\n\r\n<!-- windows-rsa-sha256:abc123== -->");
        let r=parse_release(&v,"1.2.24",Platform::WindowsX64).unwrap().unwrap();
        assert_eq!(r.notes,"Что добавлено\n• Прогресс");
        assert_eq!(r.signature,"abc123==");
        assert!(parse_release(&v,"1.2.25",Platform::WindowsX64).unwrap().is_none());
    }
    #[test] fn formats_markdown_release_notes() {
        let raw = "### Что нового в 1.2.43\n\n- **Скачивание треков:**\n  - Папка `Загрузки/Volna`\n  - Подробнее на [сайте](https://example.com)\n\n\n* Готово\n\n<!-- windows-rsa-sha256:sig -->";
        assert_eq!(
            format_notes(raw),
            "Что нового в 1.2.43\n\n• Скачивание треков:\n   ◦ Папка Загрузки/Volna\n   ◦ Подробнее на сайте\n\n• Готово"
        );
    }
    #[test] fn strict_versions() {
        assert_eq!(parse_version("v1.10.0"),Some((1,10,0)));
        assert!(parse_version("1.10.0") > parse_version("1.9.9"));
        for bad in ["1.2", "1.2.3.4", "v1.2.3-beta", "1.2.3+build", "vv1.2.3", " 1.2.3",
            "1.02.3","1.2.3/../../", "1.2.4294967296", "1.2.+3", ""] {
            assert!(parse_version(bad).is_none(),"{bad}");
        }
    }
    #[test] fn stable_and_newer_only() {
        let mut v = release("v1.2.10");
        assert!(parse_release(&v,"1.2.10",Platform::ArchX64).unwrap().is_none());
        assert!(parse_release(&v,"1.3.0",Platform::ArchX64).unwrap().is_none());
        assert_eq!(parse_release(&v,"1.2.9",Platform::ArchX64).unwrap().unwrap().page,format!("{RELEASES}/tag/v1.2.10"));
        v["prerelease"]=json!(true);
        assert!(parse_release(&v,"1.2.9",Platform::ArchX64).unwrap().is_none());
        v["prerelease"]=json!(false); v["draft"]=json!(true);
        assert!(parse_release(&v,"1.2.9",Platform::ArchX64).unwrap().is_none());
        v["draft"]=Value::Null;
        assert!(parse_release(&v,"1.2.9",Platform::ArchX64).unwrap().is_none());
    }
    #[test] fn selects_exact_platform_and_pins_url() {
        let mut v=release("v1.2.10");
        let arch="volna-expressive-linux-x86_64.pkg.tar.zst";
        let tar="volna-expressive-linux-x86_64.tar.gz";
        let apk="Volna-Expensive.apk";
        let win="Volna-Expensive.exe";
        v["assets"]=json!([asset("v1.2.10",apk),asset("v1.2.10",tar),asset("v1.2.10",arch),asset("v1.2.10",win)]);
        for (p,name) in [(Platform::AndroidArm64,apk),(Platform::ArchX64,arch),(Platform::LinuxX64,tar),(Platform::WindowsX64,win)]{
            let a=parse_release(&v,"1.2.9",p).unwrap().unwrap().asset.unwrap();
            assert_eq!(a.name(),name); assert_eq!(a.sha256(),"ab".repeat(32)); assert_eq!(a.size(),12345);
            assert_eq!(a.url(),format!("{RELEASES}/download/v1.2.10/{name}"));
        }
        assert!(parse_release(&v,"1.2.9",Platform::AndroidX64).unwrap().unwrap().asset.is_none());
        assert!(parse_release(&v,"1.2.9",Platform::Unsupported).unwrap().unwrap().asset.is_none());
    }
    #[test] fn rejects_missing_bad_digest_sizes_and_host() {
        let name="Volna-Expensive.apk";
        for field in ["digest","size","browser_download_url","state"] {
            let mut a=asset("v1.2.10",name); a[field]=Value::Null;
            let mut v=release("v1.2.10"); v["assets"]=json!([a]);
            assert!(parse_release(&v,"1.2.9",Platform::AndroidArm64).unwrap().unwrap().asset.is_none());
        }
        for bad_url in ["http://github.com/deco9er/volna-expressive-multiplatform/releases/download/v1.2.10/x",
            "https://github.com.example.invalid/foo","https://github.com/other/volna-expressive/releases/download/v1.2.10/x",
            "https://user@github.com/deco9er/volna-expressive-multiplatform/releases/download/v1.2.10/x"] {
            let mut a=asset("v1.2.10",name); a["browser_download_url"]=json!(bad_url);
            let mut v=release("v1.2.10");v["assets"]=json!([a]);
            assert!(parse_release(&v,"1.2.9",Platform::AndroidArm64).unwrap().unwrap().asset.is_none());
        }
        for bad_size in [0,MAX_ASSET+1] {
            let mut a=asset("v1.2.10",name);a["size"]=json!(bad_size);
            let mut v=release("v1.2.10");v["assets"]=json!([a]);
            assert!(parse_release(&v,"1.2.9",Platform::AndroidArm64).unwrap().unwrap().asset.is_none());
        }
        let mut a=asset("v1.2.10",name);a["digest"]=json!(format!("sha256:{}","z".repeat(64)));
        let mut v=release("v1.2.10");v["assets"]=json!([a]);
        assert!(parse_release(&v,"1.2.9",Platform::AndroidArm64).unwrap().unwrap().asset.is_none());
        v["assets"]=json!([asset("v1.2.10",name),asset("v1.2.10",name)]);
        assert!(parse_release(&v,"1.2.9",Platform::AndroidArm64).unwrap().unwrap().asset.is_none());
    }
    #[test] fn os_release_no_substring_match() {
        assert!(arch_linux("ID=arch")); assert!(arch_linux("ID=manjaro\nID_LIKE=\"arch linux\""));
        assert!(!arch_linux("ID=research\nID_LIKE=debian"));
    }
}
