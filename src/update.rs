//! GitHub Releases auto-updater and external URL helpers for desktop clients.
//! Uses only system curl (no external TLS crates) and sends zero account tokens.
use json::JsonValue;
#[cfg(any(windows, target_os = "linux"))]
use std::{fs, io::Read};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{channel, Receiver},
    thread,
};

pub const REPO_URL: &str = "https://github.com/boysplaydraw/crownsoid";
const RELEASES_API: &str =
    "https://api.github.com/repos/boysplaydraw/crownsoid/releases?per_page=15";
const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
#[cfg(any(windows, target_os = "linux"))]
const MAX_DOWNLOAD_BYTES: &str = "268435456"; // 256 MiB

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub html_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub sha256: Option<String>,
    pub size: u64,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub tag: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    #[allow(dead_code)]
    Downloading(ReleaseInfo),
    #[allow(dead_code)]
    Installing(ReleaseInfo),
    #[allow(dead_code)]
    RestartRequired(ReleaseInfo),
    Error(String),
}

enum Msg {
    Checked(Result<(Option<ReleaseInfo>, Vec<ChangelogEntry>), String>),
    #[cfg(any(windows, target_os = "linux"))]
    Downloaded(Result<ReleaseInfo, String>),
}

#[derive(Default)]
pub struct Updater {
    pub state: UpdateState,
    pub changelog: Vec<ChangelogEntry>,
    rx: Option<Receiver<Msg>>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self::Idle
    }
}

pub fn parse_version(raw: &str) -> Option<(u32, u32, u32, u32)> {
    let trimmed = raw.trim();
    let s = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let (core, android_build) = match s.split_once("-android.") {
        Some((c, b)) => (c, b.parse::<u32>().ok()?),
        None => {
            if s.contains('-') {
                return None;
            }
            (s, 0)
        }
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = match parts.next() {
        Some(p) => p.parse::<u32>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, android_build))
}

pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

fn extract_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    if url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return None;
    }
    let host_port = rest.split(['/', '?', '#']).next()?;
    if host_port.is_empty() || host_port.contains('@') {
        return None;
    }
    let host = host_port.split(':').next()?;
    if host.is_empty() {
        return None;
    }
    Some(host)
}

pub fn is_allowed_download_url(url: &str) -> bool {
    let Some(host) = extract_host(url) else {
        return false;
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

pub fn is_allowed_repo_url(url: &str) -> bool {
    if url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    if url == REPO_URL {
        return true;
    }
    url.strip_prefix(REPO_URL)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn parse_sha256_digest(digest: &str) -> Option<String> {
    let hex = digest.trim().strip_prefix("sha256:")?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

fn matches_arch(lower_name: &str, arch: &str) -> bool {
    match arch {
        "x86_64" => lower_name.contains("x64") || lower_name.contains("x86_64") || lower_name.contains("amd64"),
        "aarch64" => lower_name.contains("arm64") || lower_name.contains("aarch64"),
        _ => true,
    }
}

fn pick_asset<'a>(assets: &'a JsonValue, os: &str, arch: &str) -> Option<(String, String, Option<String>, u64)> {
    let mut best: Option<(i32, String, String, Option<String>, u64)> = None;
    for asset in assets.members() {
        let name = asset["name"].as_str().unwrap_or("").trim();
        let url = asset["browser_download_url"].as_str().unwrap_or("").trim();
        if name.is_empty() || !is_allowed_download_url(url) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let score = match os {
            "windows" => {
                if !lower.ends_with(".exe") {
                    continue;
                }
                let mut s = 1;
                if lower.contains("crownsoid") {
                    s += 2;
                }
                if lower.contains("setup") {
                    s += 4;
                }
                s
            }
            "linux" => {
                let mut s = if lower.ends_with(".appimage") {
                    6
                } else if lower.ends_with(".flatpak") {
                    5
                } else if lower.ends_with(".deb") {
                    4
                } else if lower.ends_with(".rpm") {
                    3
                } else if lower.ends_with(".tar.gz") {
                    2
                } else {
                    continue;
                };
                if matches_arch(&lower, arch) {
                    s += 10;
                }
                s
            }
            "macos" => {
                let mut s = if lower.ends_with(".dmg") {
                    5
                } else if lower.ends_with(".tar.gz") {
                    2
                } else {
                    continue;
                };
                if matches_arch(&lower, arch) {
                    s += 10;
                }
                s
            }
            _ => continue,
        };
        let digest = asset["digest"].as_str().and_then(parse_sha256_digest);
        let size = asset["size"].as_u64().unwrap_or(0);
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, name.to_owned(), url.to_owned(), digest, size));
        }
    }
    best.map(|(_, name, url, digest, size)| (name, url, digest, size))
}

fn strip_markdown_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(mid) = after_open.find("](") {
            let after_mid = &after_open[mid + 2..];
            if let Some(close) = after_mid.find(')') {
                out.push_str(&after_open[..mid]);
                rest = &after_mid[close + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

pub fn clean_changelog_lines(body: &str, max_lines: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for raw in body.lines() {
        if out.len() >= max_lines {
            break;
        }
        let mut t = raw.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || t.is_empty() || t.starts_with("<!--") {
            continue;
        }
        if t.len() >= 3 && t.bytes().all(|b| matches!(b, b'-' | b'*' | b'_')) {
            continue;
        }
        let mut is_heading = false;
        while let Some(rest) = t.strip_prefix('#') {
            is_heading = true;
            t = rest.trim_start();
        }
        if is_heading && t.is_empty() {
            continue;
        }
        let mut bullet = false;
        for prefix in ["- ", "* ", "+ ", "• "] {
            if let Some(rest) = t.strip_prefix(prefix) {
                t = rest.trim_start();
                bullet = true;
                break;
            }
        }
        let unlinked = strip_markdown_links(t);
        let cleaned = unlinked.replace("**", "").replace("__", "").replace('`', "");
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            continue;
        }
        let prefixed = if bullet || !is_heading {
            format!("• {trimmed}")
        } else {
            trimmed.to_owned()
        };
        let line = if prefixed.chars().count() > 112 {
            let mut s: String = prefixed.chars().take(109).collect();
            s.push_str("...");
            s
        } else {
            prefixed
        };
        out.push(line);
    }
    out
}

pub fn extract_changelog(raw_json: &str, max_releases: usize) -> Vec<ChangelogEntry> {
    let Ok(parsed) = json::parse(raw_json) else {
        return Vec::new();
    };
    if !parsed.is_array() || max_releases == 0 {
        return Vec::new();
    }
    let mut entries: Vec<((u32, u32, u32, u32), ChangelogEntry)> = Vec::new();
    for entry in parsed.members() {
        if entry["draft"].as_bool() == Some(true) || entry["prerelease"].as_bool() == Some(true) {
            continue;
        }
        let tag = entry["tag_name"].as_str().unwrap_or("").trim();
        let Some(ver) = parse_version(tag) else {
            continue;
        };
        let lines = clean_changelog_lines(entry["body"].as_str().unwrap_or(""), 6);
        if lines.is_empty() {
            continue;
        }
        entries.push((
            ver,
            ChangelogEntry {
                tag: tag.to_owned(),
                lines,
            },
        ));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    entries.into_iter().take(max_releases).map(|(_, e)| e).collect()
}

pub fn select_release(
    raw_json: &str,
    current_version: &str,
    os: &str,
    arch: &str,
) -> Option<ReleaseInfo> {
    let parsed = json::parse(raw_json).ok()?;
    if !parsed.is_array() {
        return None;
    }
    let mut best: Option<((u32, u32, u32, u32), ReleaseInfo)> = None;
    for entry in parsed.members() {
        if entry["draft"].as_bool() == Some(true) || entry["prerelease"].as_bool() == Some(true) {
            continue;
        }
        let tag = entry["tag_name"].as_str().unwrap_or("").trim();
        let Some(ver) = parse_version(tag) else {
            continue;
        };
        if !is_newer(current_version, tag) {
            continue;
        }
        let html_url = entry["html_url"].as_str().unwrap_or("").trim();
        if !is_allowed_repo_url(html_url) {
            continue;
        }
        let is_android_only = tag.to_ascii_lowercase().contains("-android.");
        let picked = pick_asset(&entry["assets"], os, arch);
        let (asset_name, download_url, sha256, size) = match os {
            "windows" => match picked {
                Some(p) => p,
                None => continue,
            },
            "linux" | "macos" => match picked {
                Some(p) => p,
                None if !is_android_only => (String::new(), String::new(), None, 0),
                None => continue,
            },
            _ => continue,
        };
        let name = entry["name"].as_str().unwrap_or(tag).trim();
        let notes = clean_changelog_lines(entry["body"].as_str().unwrap_or(""), 6);
        let info = ReleaseInfo {
            tag: tag.to_owned(),
            name: if name.is_empty() {
                tag.to_owned()
            } else {
                name.to_owned()
            },
            html_url: html_url.to_owned(),
            asset_name,
            download_url,
            sha256,
            size,
            notes,
        };
        if best.as_ref().is_none_or(|(bv, _)| ver > *bv) {
            best = Some((ver, info));
        }
    }
    best.map(|(_, info)| info)
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push('%');
            out.push(hex_digit(b >> 4));
            out.push(hex_digit(b & 0xf));
        }
    }
    out
}

fn hex_digit(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        _ => (b'A' + (n - 10)) as char,
    }
}

pub fn build_issue_url(title: &str, body: &str) -> String {
    format!(
        "{REPO_URL}/issues/new?title={}&body={}",
        url_encode(title),
        url_encode(body)
    )
}

// Pure-Rust FIPS 180-4 SHA-256 (used to verify downloaded Windows installers and Linux AppImages).
#[cfg(any(test, windows, target_os = "linux"))]
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

#[cfg(any(test, windows, target_os = "linux"))]
pub(crate) struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

#[cfg(any(test, windows, target_os = "linux"))]
impl Sha256 {
    pub(crate) fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    }

    pub(crate) fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                Self::compress(&mut self.h, &self.buf);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.h, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub(crate) fn finish_bytes(mut self) -> [u8; 32] {
        let bits = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            Self::compress(&mut self.h, &self.buf);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bits.to_be_bytes());
        Self::compress(&mut self.h, &self.buf);
        let mut out = [0u8; 32];
        for (i, word) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    pub(crate) fn finish_hex(self) -> String {
        let bytes = self.finish_bytes();
        let mut out = String::with_capacity(64);
        for b in bytes {
            out.push_str(&format!("{b:02x}"));
        }
        out
    }
}

#[cfg(test)]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finish_hex()
}

pub fn is_appimage() -> bool {
    #[cfg(target_os = "linux")]
    {
        return std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .is_some_and(|p| p.is_file());
    }
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(any(windows, target_os = "linux"))]
fn file_sha256_hex(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish_hex())
}

fn curl_cmd() -> Result<Command, String> {
    #[cfg(windows)]
    let cmd = {
        let root = std::env::var_os("SystemRoot").ok_or("Sistem dizini bulunamadı.")?;
        let mut c = Command::new(PathBuf::from(root).join("System32/curl.exe"));
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(unix)]
    let cmd = {
        let path = {
            #[cfg(target_os = "linux")]
            if Path::new("/.flatpak-info").is_file() && Path::new("/app/bin/curl").is_file() {
                PathBuf::from("/app/bin/curl")
            } else {
                PathBuf::from("/usr/bin/curl")
            }
            #[cfg(not(target_os = "linux"))]
            PathBuf::from("/usr/bin/curl")
        };
        Command::new(path)
    };
    Ok(cmd)
}

#[cfg(windows)]
fn shell_open(target: &str, params: Option<&str>) -> bool {
    use std::ptr::null;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: usize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    let p_buf: Option<Vec<u16>> = params.map(|p| p.encode_utf16().chain(Some(0)).collect());
    let p_ptr = p_buf.as_ref().map_or(null(), |v| v.as_ptr());
    unsafe { ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), p_ptr, null(), 1) > 32 }
}

pub fn open_url(url: &str) -> bool {
    if !is_allowed_repo_url(url) {
        return false;
    }
    #[cfg(windows)]
    {
        return shell_open(url, None);
    }
    #[cfg(target_os = "macos")]
    {
        return Command::new("/usr/bin/open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let candidates: &[&str] = if Path::new("/.flatpak-info").is_file() {
            &["/app/bin/xdg-open", "/usr/bin/xdg-open", "xdg-open"]
        } else {
            &["/usr/bin/xdg-open", "xdg-open"]
        };
        for bin in candidates {
            if Command::new(bin)
                .arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
        return false;
    }
}

fn fetch_releases_json() -> Result<String, String> {
    let mut cmd = curl_cmd()?;
    let output = cmd
        .args([
            "-q",
            "--silent",
            "--proto",
            "=https",
            "--max-time",
            "12",
            "--max-filesize",
            "2097152",
            "-H",
            &format!("User-Agent: Crownsoid-Updater/{}", crate::VERSION),
            "-H",
            "Accept: application/vnd.github+json",
            "--write-out",
            "\n%{http_code}",
            RELEASES_API,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "Güncelleme kontrolü başlatılamadı.".to_owned())?;
    if !output.status.success() {
        return Err("GitHub bağlantısı kurulamadı.".to_owned());
    }
    if output.stdout.len() > MAX_JSON_BYTES {
        return Err("GitHub yanıtı çok büyük.".to_owned());
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| "GitHub yanıtı okunamadı.".to_owned())?;
    let (body, code) = text
        .rsplit_once('\n')
        .ok_or_else(|| "GitHub yanıtı geçersiz.".to_owned())?;
    let status: u16 = code
        .trim()
        .parse()
        .map_err(|_| "GitHub yanıtı geçersiz.".to_owned())?;
    if status != 200 {
        return Err(format!("GitHub HTTP {status}"));
    }
    Ok(body.to_owned())
}

#[cfg(windows)]
fn download_and_verify_installer(info: &ReleaseInfo) -> Result<PathBuf, String> {
    if !is_allowed_download_url(&info.download_url) {
        return Err("İndirme adresi doğrulanamadı.".to_owned());
    }
    let safe_tag: String = info
        .tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let dir = std::env::temp_dir();
    let part = dir.join(format!("Crownsoid-Setup-{safe_tag}.exe.part"));
    let final_path = dir.join(format!("Crownsoid-Setup-{safe_tag}.exe"));
    let _ = fs::remove_file(&part);
    let _ = fs::remove_file(&final_path);

    let mut cmd = curl_cmd()?;
    let status = cmd
        .args([
            "-q",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "300",
            "--max-filesize",
            MAX_DOWNLOAD_BYTES,
            "-H",
            &format!("User-Agent: Crownsoid-Updater/{}", crate::VERSION),
            "--output",
        ])
        .arg(&part)
        .arg(&info.download_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "İndirme başlatılamadı.".to_owned())?;
    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err("Güncelleme dosyası indirilemedi.".to_owned());
    }
    if let Some(expected) = &info.sha256 {
        let got = file_sha256_hex(&part).map_err(|_| {
            let _ = fs::remove_file(&part);
            "İndirilen dosya okunamadı.".to_owned()
        })?;
        if !got.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part);
            return Err("SHA-256 doğrulaması başarısız.".to_owned());
        }
    }
    fs::rename(&part, &final_path).map_err(|_| {
        let _ = fs::remove_file(&part);
        "İndirilen dosya hazırlanamadı.".to_owned()
    })?;
    Ok(final_path)
}

#[cfg(target_os = "linux")]
fn download_and_verify_appimage(info: &ReleaseInfo) -> Result<ReleaseInfo, String> {
    use std::os::unix::fs::PermissionsExt;
    if !is_allowed_download_url(&info.download_url) {
        return Err("İndirme adresi doğrulanamadı.".to_owned());
    }
    let current = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .ok_or_else(|| "AppImage yolu bulunamadı.".to_owned())?;
    let mut part_name = current.as_os_str().to_owned();
    part_name.push(".new");
    let part = PathBuf::from(part_name);
    let _ = fs::remove_file(&part);

    let mut cmd = curl_cmd()?;
    let status = cmd
        .args([
            "-q",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "300",
            "--max-filesize",
            MAX_DOWNLOAD_BYTES,
            "-H",
            &format!("User-Agent: Crownsoid-Updater/{}", crate::VERSION),
            "--output",
        ])
        .arg(&part)
        .arg(&info.download_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "İndirme başlatılamadı.".to_owned())?;
    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err("Güncelleme dosyası indirilemedi.".to_owned());
    }
    if let Some(expected) = &info.sha256 {
        let got = file_sha256_hex(&part).map_err(|_| {
            let _ = fs::remove_file(&part);
            "İndirilen dosya okunamadı.".to_owned()
        })?;
        if !got.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part);
            return Err("SHA-256 doğrulaması başarısız.".to_owned());
        }
    }
    fs::set_permissions(&part, fs::Permissions::from_mode(0o755)).map_err(|_| {
        let _ = fs::remove_file(&part);
        "Çalıştırma izni verilemedi.".to_owned()
    })?;
    fs::rename(&part, &current).map_err(|_| {
        let _ = fs::remove_file(&part);
        "AppImage dosyası güncellenemedi.".to_owned()
    })?;
    Ok(info.clone())
}

impl Updater {
    pub fn busy(&self) -> bool {
        matches!(
            self.state,
            UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Installing(_)
        )
    }

    pub fn available(&self) -> Option<&ReleaseInfo> {
        match &self.state {
            UpdateState::Available(info)
            | UpdateState::Downloading(info)
            | UpdateState::Installing(info)
            | UpdateState::RestartRequired(info) => Some(info),
            _ => None,
        }
    }

    pub fn check(&mut self) {
        if self.busy() {
            return;
        }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.state = UpdateState::Checking;
        thread::spawn(move || {
            let result = fetch_releases_json().map(|body| {
                let rel = select_release(
                    &body,
                    crate::VERSION,
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                );
                let log = extract_changelog(&body, 3);
                (rel, log)
            });
            let _ = tx.send(Msg::Checked(result));
        });
    }

    pub fn restart_appimage(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            if let Some(appimage) = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .filter(|p| p.is_file())
            {
                return Command::new(appimage)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok();
            }
        }
        false
    }

    pub fn install(&mut self) -> bool {
        let Some(info) = self.available().cloned() else {
            return false;
        };
        if self.busy() {
            return false;
        }
        #[cfg(windows)]
        {
            if !info.download_url.is_empty() && is_allowed_download_url(&info.download_url) {
                let (tx, rx) = channel();
                self.rx = Some(rx);
                self.state = UpdateState::Downloading(info.clone());
                thread::spawn(move || {
                    let res = download_and_verify_installer(&info).and_then(|exe_path| {
                        let exe_str = exe_path.to_string_lossy().into_owned();
                        if shell_open(&exe_str, Some("/CLOSEAPPLICATIONS")) {
                            Ok(info)
                        } else {
                            Err("Kurulum başlatılamadı.".to_owned())
                        }
                    });
                    let _ = tx.send(Msg::Downloaded(res));
                });
                return true;
            }
        }
        #[cfg(target_os = "linux")]
        {
            if is_appimage()
                && info.asset_name.to_ascii_lowercase().ends_with(".appimage")
                && is_allowed_download_url(&info.download_url)
            {
                let (tx, rx) = channel();
                self.rx = Some(rx);
                self.state = UpdateState::Downloading(info.clone());
                thread::spawn(move || {
                    let res = download_and_verify_appimage(&info);
                    let _ = tx.send(Msg::Downloaded(res));
                });
                return true;
            }
        }
        open_url(&info.html_url);
        false
    }

    pub fn poll(&mut self) -> bool {
        let Some(rx) = self.rx.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(Msg::Checked(Ok((Some(info), log)))) => {
                self.rx = None;
                if !log.is_empty() {
                    self.changelog = log;
                }
                self.state = UpdateState::Available(info);
            }
            Ok(Msg::Checked(Ok((None, log)))) => {
                self.rx = None;
                if !log.is_empty() {
                    self.changelog = log;
                }
                self.state = UpdateState::UpToDate;
            }
            Ok(Msg::Checked(Err(e))) => {
                self.rx = None;
                self.state = UpdateState::Error(e);
            }
            #[cfg(windows)]
            Ok(Msg::Downloaded(Ok(info))) => {
                self.rx = None;
                self.state = UpdateState::Installing(info);
                return true;
            }
            #[cfg(target_os = "linux")]
            Ok(Msg::Downloaded(Ok(info))) => {
                self.rx = None;
                self.state = UpdateState::RestartRequired(info);
            }
            #[cfg(any(windows, target_os = "linux"))]
            Ok(Msg::Downloaded(Err(e))) => {
                self.rx = None;
                self.state = UpdateState::Error(e);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                if self.busy() {
                    self.state = UpdateState::Error("Güncelleme işlemi yarıda kesildi.".to_owned());
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        false
    }

    pub fn status_text(&self) -> String {
        match &self.state {
            UpdateState::Idle => format!("Mevcut sürüm: v{}", crate::VERSION),
            UpdateState::Checking => "GitHub üzerinden güncelleme denetleniyor…".to_owned(),
            UpdateState::UpToDate => format!("Güncel sürümdesiniz (v{})", crate::VERSION),
            UpdateState::Available(info) => format!("Yeni sürüm hazır: {}", info.tag),
            UpdateState::Downloading(info) => format!("İndiriliyor: {}…", info.tag),
            UpdateState::Installing(info) => format!("Kurulum başlatılıyor: {}…", info.tag),
            UpdateState::RestartRequired(info) => {
                format!("Güncelleme indirildi ({}). Uygulamayı yeniden başlat.", info.tag)
            }
            UpdateState::Error(err) => format!("Güncelleme hatası: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        assert_eq!(parse_version("0.1.13"), Some((0, 1, 13, 0)));
        assert_eq!(parse_version("v0.1.14"), Some((0, 1, 14, 0)));
        assert_eq!(parse_version("v0.1.13-android.10"), Some((0, 1, 13, 10)));
        assert_eq!(parse_version("V1.2"), Some((1, 2, 0, 0)));
        assert_eq!(parse_version("v0.2.0-beta.1"), None);
        assert!(is_newer("0.1.13", "v0.1.14"));
        assert!(is_newer("0.1.13", "v0.1.13-android.10"));
        assert!(!is_newer("0.1.13", "v0.1.13"));
        assert!(!is_newer("0.1.14", "v0.1.13"));
    }

    #[test]
    fn validates_urls_strictly() {
        assert!(is_allowed_download_url(
            "https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-Setup-0.1.14.exe"
        ));
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(!is_allowed_download_url("http://github.com/a/b.exe"));
        assert!(!is_allowed_download_url("https://evil.example/setup.exe"));
        assert!(!is_allowed_download_url(
            "https://github.com@evil.example/setup.exe"
        ));
        assert!(is_allowed_repo_url(REPO_URL));
        assert!(is_allowed_repo_url(
            "https://github.com/boysplaydraw/crownsoid/releases"
        ));
        assert!(!is_allowed_repo_url(
            "https://github.com/boysplaydraw/crownsoid-evil"
        ));
    }

    #[test]
    fn selects_best_release_per_platform() {
        let sample = r#"[
          {"tag_name":"v0.1.15-draft","draft":true,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.15-draft","assets":[]},
          {"tag_name":"v0.1.13-android.10","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.13-android.10","assets":[
            {"name":"Android.apk","size":52570115,"browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.13-android.10/Android.apk"}
          ]},
          {"tag_name":"v0.1.14","name":"Crownsoid v0.1.14","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.14","assets":[
            {"name":"Crownsoid-Setup-0.1.14.exe","size":4200000,"digest":"sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-Setup-0.1.14.exe"},
            {"name":"Crownsoid-x64.AppImage","size":12000000,"browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-x64.AppImage"},
            {"name":"Crownsoid-arm64.AppImage","size":11000000,"browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-arm64.AppImage"}
          ]}
        ]"#;
        let win = select_release(sample, "0.1.13", "windows", "x86_64").unwrap();
        assert_eq!(win.tag, "v0.1.14");
        assert_eq!(win.asset_name, "Crownsoid-Setup-0.1.14.exe");
        assert_eq!(
            win.sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        let linux_x64 = select_release(sample, "0.1.13", "linux", "x86_64").unwrap();
        assert_eq!(linux_x64.asset_name, "Crownsoid-x64.AppImage");
        let linux_arm = select_release(sample, "0.1.13", "linux", "aarch64").unwrap();
        assert_eq!(linux_arm.asset_name, "Crownsoid-arm64.AppImage");
        let mac = select_release(sample, "0.1.13", "macos", "aarch64").unwrap();
        assert_eq!(mac.tag, "v0.1.14");
        assert!(mac.download_url.is_empty());
        assert!(select_release(sample, "0.1.14", "windows", "x86_64").is_none());
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn encodes_issue_url_safely() {
        let url = build_issue_url("Windows: Hata bildirimi", "Satır 1\nTest & 100%");
        assert!(url.starts_with("https://github.com/boysplaydraw/crownsoid/issues/new?title="));
        assert!(url.contains("title=Windows%3A%20Hata%20bildirimi"));
        assert!(url.contains("body=Sat%C4%B1r%201%0ATest%20%26%20100%25"));
        assert!(!url.contains(' '));
    }

    #[test]
    fn cleans_and_extracts_changelog() {
        let md = "## Yenilikler\n- **Canlı** changelog [detay](https://github.com/boysplaydraw/crownsoid)\n* `F3` HUD\n---\n```\nignored\n```\n<!-- comment -->\n";
        assert_eq!(
            clean_changelog_lines(md, 6),
            vec!["Yenilikler", "• Canlı changelog detay", "• F3 HUD"]
        );
        let sample = r#"[
          {"tag_name":"v0.1.16","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.16","body":"- Performans paneli","assets":[{"name":"Crownsoid-Setup-0.1.16.exe","size":100,"browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.16/Crownsoid-Setup-0.1.16.exe"}]},
          {"tag_name":"v0.1.19","draft":true,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.19","body":"- Taslak"},
          {"tag_name":"v0.1.18","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.18","body":"- **Yeni** canlı günlük","assets":[{"name":"Crownsoid-Setup-0.1.18.exe","size":200,"browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.18/Crownsoid-Setup-0.1.18.exe"}]}
        ]"#;
        let win = select_release(sample, "0.1.17", "windows", "x86_64").unwrap();
        assert_eq!(win.notes, vec!["• Yeni canlı günlük"]);
        let log = extract_changelog(sample, 2);
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].tag, "v0.1.18");
        assert_eq!(log[1].tag, "v0.1.16");
    }
}
