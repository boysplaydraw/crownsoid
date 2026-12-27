#[path = "game.rs"]
mod game;
#[path = "launch.rs"]
pub(crate) mod launch;
use game::Details;
pub use game::Game;
#[path = "catalog.rs"]
mod catalog;
#[path = "vault.rs"]
mod vault;
use catalog::{Catalog, CatalogPage};
use json::JsonValue;
use qrcodegen::{QrCode, QrCodeEcc};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, &'static str>;
const HOST: &str = "https://cloud.boosteroid.com";
pub(crate) const CLIENT: &str = "Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)";
const QR_LIFETIME: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_secs(3);
const SYNC_INTERVAL: Duration = Duration::from_secs(60);
const REOPEN_INTERVAL: Duration = Duration::from_secs(15);
const INVALID: &str = "Sunucu yanıtı doğrulanamadı.";
const NET: &str = "Bağlantı kurulamadı. Ağı ve TLS desteğini kontrol et.";
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub loaded: bool,
    pub display_name: String,
    pub email: String,
    pub country: String,
    pub avatar_url: String,
    pub subscription_active: Option<bool>,
    pub subscription_plan: String,
    pub subscription_status: String,
    pub subscription_until: String,
}

#[derive(Default)]
pub struct Account {
    pub(crate) last_game: Option<u64>,
    pub profile: Profile,
    pub profile_loading: bool,
    profile_rx: Option<Receiver<Profile>>,
    pub details: Option<Details>,
    persistent: bool,
    pub storage_error: Option<&'static str>,
    catalogs: [Catalog; 2],
    pub selected: usize,
    fetching: Option<usize>,
    fetching_info: bool,
    cooldown: Option<Instant>,
    cancel: Option<std::sync::mpsc::Sender<()>>,
    pub qr: Option<QrCode>,
    approval: Option<Approval>,
    pub library: Option<Vec<Game>>,
    pub error: Option<&'static str>,
    pub diagnostic: Option<String>,
    pending: Option<Receiver<Result<Reply>>>,
    session: Option<Session>,
    started: Option<Instant>,
    last_sync: Option<Instant>,
    next_sync: Option<Instant>,
}
struct Approval {
    url: String,
    opened: Option<bool>,
}

#[cfg(windows)]
fn open_approval(url: &str) -> bool {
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
    // Only the locally generated Boosteroid validation URL is opened.
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
    unsafe { ShellExecuteW(0, verb.as_ptr(), target.as_ptr(), null(), null(), 1) > 32 }
}

#[cfg(target_os = "macos")]
fn open_approval(url: &str) -> bool {
    if !url.starts_with("https://cloud.boosteroid.com/")
        || url.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return false;
    }
    Command::new("/usr/bin/open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(target_os = "linux")]
fn open_approval(url: &str) -> bool {
    if !url.starts_with("https://cloud.boosteroid.com/")
        || url.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return false;
    }
    helper("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

enum Reply {
    Info(Session, u64, Result<Game>, bool),
    Authorized(Session),
    Catalog(
        Session,
        usize,
        usize,
        Result<CatalogPage>,
        Option<(u16, String)>,
    ),
    Library(Session, Result<Vec<Game>>, Option<(u16, String)>),
}
// Never print session fields, store them in the local game list or pass them
// through process arguments. curl receives private headers via stdin.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Session {
    authorization: String,
    auth_data: Option<String>,
    refresh: Option<String>,
}

fn header_value(s: &str) -> Result<&str> {
    if s.is_empty() || s.len() > 64 * 1024 || !s.bytes().all(|b| (32..=126).contains(&b)) {
        return Err(INVALID);
    }
    Ok(s)
}

fn authorization(raw: &str) -> Result<String> {
    // Some responses encode the scheme separator as %20 or +.
    let mut decoded = Vec::with_capacity(raw.len());
    let mut bytes = raw.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut hex = || {
                bytes
                    .next()
                    .and_then(|c| (c as char).to_digit(16))
                    .ok_or(INVALID)
            };
            decoded.push((hex()? * 16 + hex()?) as u8);
        } else {
            decoded.push(b);
        }
    }
    let value = header_value(std::str::from_utf8(&decoded).map_err(|_| INVALID)?)?.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("bearer") {
        return Err(INVALID);
    }
    if value.len() > 7
        && value[..6].eq_ignore_ascii_case("bearer")
        && matches!(value.as_bytes()[6], b' ' | b'+')
    {
        let token = header_value(value[7..].trim())?;
        return Ok(format!("Bearer {token}"));
    }
    let mut parts = value.split('.');
    let jwt = (0..3).all(|_| {
        parts.next().is_some_and(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
    }) && parts.next().is_none();
    Ok(if jwt {
        format!("Bearer {value}")
    } else {
        value.to_owned()
    })
}

impl Session {
    fn parse(raw: &str, previous: Option<&Self>) -> Result<Self> {
        let response = json::parse(raw).map_err(|_| INVALID)?;
        let data = unwrap(&response);
        let authorization = authorization(data["access_token"].as_str().ok_or(INVALID)?)?;
        let user = &data["user_data"];
        let extra = [
            user,
            &user["boosteroid_auth"],
            &user["boosteroidAuth"],
            &user["authorization_data"],
            &user["authorizationData"],
            &data["authorization_data"],
            &data["boosteroid_auth"],
        ]
        .into_iter()
        .filter_map(JsonValue::as_str)
        .find(|v| !v.is_empty());
        let auth_data = extra
            .map(header_value)
            .transpose()?
            .map(str::to_owned)
            .or_else(|| previous.and_then(|s| s.auth_data.clone()));
        let refresh = data["refresh_token"]
            .as_str()
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .or_else(|| previous.and_then(|s| s.refresh.clone()));
        Ok(Self {
            authorization,
            auth_data,
            refresh,
        })
    }
    fn headers(&self) -> String {
        let mut headers = format!("Authorization: {}\n", self.authorization);
        if let Some(extra) = &self.auth_data {
            headers.push_str("Authorization-Data: ");
            headers.push_str(extra);
            headers.push('\n');
        }
        headers
    }
}
pub(crate) fn uuid() -> Result<String> {
    let mut bytes = [0u8; 16];
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(h: usize, b: *mut u8, len: u32, flags: u32) -> i32;
        }
        if unsafe { BCryptGenRandom(0, bytes.as_mut_ptr(), 16, 2) } != 0 {
            return Err("Kod üretilemedi.");
        }
    }
    #[cfg(unix)]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut bytes))
            .map_err(|_| "Kod üretilemedi.")?;
    }
    bytes[6] = bytes[6] & 15 | 64;
    bytes[8] = bytes[8] & 63 | 128;
    let s = format!("{:032x}", u128::from_be_bytes(bytes));
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &s[..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..]
    ))
}
#[cfg(unix)]
pub(crate) fn helper(name: &str) -> Command {
    // Use only fixed locations, never the user's PATH for account data.
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/.flatpak-info").is_file() {
        let bundled = std::path::Path::new("/app/bin").join(name);
        if bundled.is_file() {
            return Command::new(bundled);
        }
    }
    Command::new(std::path::Path::new("/usr/bin").join(name))
}
fn request(path: &str, body: Option<&str>, session: Option<&Session>) -> Result<(u16, String)> {
    #[cfg(windows)]
    let mut cmd = Command::new(
        std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(NET)?)
            .join("System32/curl.exe"),
    );
    #[cfg(unix)]
    let mut cmd = helper("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args([
        "-q",
        "--silent",
        "--proto",
        "=https",
        "--max-time",
        "12",
        "--max-filesize",
        "8388608",
        "--write-out",
        "\n%{http_code}",
        "--header",
        "Accept: application/json",
        "--header",
        "Content-Type: application/json",
        "--user-agent",
        CLIENT,
        "--header",
        "Device-Name: Crownsoid Desktop",
        "--header",
        "Device-Uniq-Id;",
        "--header",
        "Cookie: boosteroid_entrypoint_source=1;boosteroid_entrypoint_page=1",
        "--header",
        "Nonce: 0",
    ]);
    let mut input = String::new();
    if let Some(session) = session {
        input = session.headers();
        cmd.args(["--header", "@-"]);
    } else if let Some(data) = body {
        input = data.into();
        cmd.args(["--data-binary", "@-"]);
    }
    let mut child = cmd
        .arg(format!("{HOST}{path}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NET)?;
    child
        .stdin
        .take()
        .ok_or(NET)?
        .write_all(input.as_bytes())
        .map_err(|_| NET)?;
    let output = child.wait_with_output().map_err(|_| NET)?;
    if !output.status.success() {
        return Err(match output.status.code() {
            Some(35 | 60) => "TLS bağlantısı kurulamadı. Sertifika ve ağ ayarlarını kontrol et.",
            Some(28) => "Sunucu yanıt vermedi. Bağlantı zaman aşımına uğradı.",
            Some(6) => "cloud.boosteroid.com adresi çözümlenemedi.",
            _ => NET,
        });
    }
    let text = String::from_utf8(output.stdout).map_err(|_| INVALID)?;
    let (data, status) = text.rsplit_once('\n').ok_or(INVALID)?;
    Ok((status.parse().map_err(|_| INVALID)?, data.to_owned()))
}
// Use the current login for the same gateway list used by the player.
pub(crate) fn fetch_gateways_raw(session: Option<&Session>) -> Result<String> {
    let (status, raw) = request("/api/v1/streaming/gateways", None, session)?;
    match status {
        200 => Ok(raw),
        401 | 403 => Err("Ağ geçidi API erişimi reddedildi."),
        429 => Err("API istek sınırına ulaşıldı."),
        _ => Err("Ağ geçidi API hatası."),
    }
}
pub fn gateway_count(session: Option<&Session>) -> Result<usize> {
    gateways(|path| request(path, None, session))
}
fn gateways(send: impl FnOnce(&str) -> Result<(u16, String)>) -> Result<usize> {
    let (status, raw) = send("/api/v1/streaming/gateways")?;
    match status {
        200 => (),
        401 | 403 => return Err("Ağ geçidi API erişimi reddedildi."),
        429 => return Err("API istek sınırına ulaşıldı."),
        _ => return Err("Ağ geçidi API hatası."),
    }
    let root = json::parse(&raw).map_err(|_| INVALID)?;
    let data = unwrap(&root);
    let list = [data, &data["gateways"], &data["items"], &data["results"]]
        .into_iter()
        .find(|v| v.is_array())
        .ok_or(INVALID)?;
    if list.is_empty() {
        return Err("Ağ geçidi listesi boş.");
    }
    let count = list
        .members()
        .filter(|v| {
            v.is_object()
                && [
                    "id", "name", "ip", "host", "hostname", "url", "address", "domain", "location",
                    "city",
                ]
                .iter()
                .any(|key| {
                    v[*key].as_u64().is_some()
                        || v[*key].as_str().is_some_and(|s| !s.trim().is_empty())
                })
        })
        .count();
    if count == 0 {
        return Err(INVALID);
    }
    Ok(count)
}
#[test]
fn gateway_list_never_follows_returned_addresses() {
    assert_eq!(
        gateways(|path| {
            assert_eq!(path, "/api/v1/streaming/gateways");
            Ok((
                200,
                r#"{"data":{"gateways":[{"id":1},{"name":"region"},{}]}}"#.to_owned(),
            ))
        }),
        Ok(2)
    );
    for (code, raw) in [
        (403, "[]"),
        (429, "[]"),
        (200, "<html>"),
        (200, "[]"),
        (200, "[null,{}]"),
        (200, r#"{"data":{"error":"denied"}}"#),
    ] {
        assert!(gateways(|_| Ok((code, raw.to_owned()))).is_err());
    }
}
fn unwrap(v: &JsonValue) -> &JsonValue {
    if v.has_key("data") {
        &v["data"]
    } else {
        v
    }
}
fn array(v: &JsonValue, depth: u8) -> Option<&JsonValue> {
    if v.is_array() {
        return Some(v);
    }
    if depth >= 5 || !v.is_object() {
        return None;
    }
    [
        "data",
        "applications",
        "items",
        "games",
        "results",
        "collections",
    ]
    .iter()
    .find_map(|k| array(&v[*k], depth + 1))
}
fn page_titles(raw: &str) -> Result<(Vec<Game>, bool)> {
    let root = json::parse(raw).map_err(|_| INVALID)?;
    let v = unwrap(&root);
    let list = array(&root, 0).ok_or(INVALID)?;
    let mut titles = Vec::new();
    for entry in list.members() {
        let game = Game::parse(entry);
        if !game.name.is_empty() {
            titles.push(game);
        }
    }
    if titles.is_empty() && list.len() > 0 {
        return Err(INVALID);
    }
    let more = [v, &v["meta"], &root, &root["meta"], &v["pagination"]]
        .into_iter()
        .find_map(|m| {
            let page = m["current_page"].as_u32().or_else(|| m["page"].as_u32())?;
            let last = m["last_page"]
                .as_u32()
                .or_else(|| m["total_pages"].as_u32())?;
            Some(page < last)
        })
        .unwrap_or(list.len() >= PAGE_SIZE);
    Ok((titles, more))
}
#[cfg(test)]
fn titles(raw: &str) -> Result<Vec<Game>> {
    page_titles(raw).map(|p| p.0)
}
const PAGE_SIZE: usize = 50;
#[cfg(test)]
const INSTALLED: &str = "/api/v1/boostore/applications/installed?page=1&paginate=50";
const RENEW: &str = "/api/v1/auth/refresh-token";
const EXPIRED: &str = "Oturum geçersiz (401). Oturumu kapatıp QR ile giriş yap.";
const DENIED: &str = "Boosteroid kütüphane erişimine izin vermedi (403).";
// Only surface the service's numeric status fields, never a response body.
fn diagnostic(path: &str, status: u16, body: &str) -> String {
    let stage = if path == RENEW {
        "Oturum yenileme"
    } else {
        "Kütüphane"
    };
    let mut line = format!("{stage}  •  HTTP {status}");
    if let Ok(json) = json::parse(body) {
        for field in ["error_code", "error_number"] {
            if let Some(number) = json[field].as_u32() {
                line.push_str(&format!("  /  {number}"));
            }
        }
    }
    line
}
fn load(
    session: &mut Session,
    mut send: impl FnMut(&str, Option<&str>, Option<&Session>) -> Result<(u16, String)>,
) -> Result<Vec<Game>> {
    let mut all = Vec::new();
    let mut renewed = false;
    let mut previous = None;
    for page in 1..=100 {
        let path =
            format!("/api/v1/boostore/applications/installed?page={page}&paginate={PAGE_SIZE}");
        let raw = get_json(session, &path, &mut renewed, &mut send)?;
        let (items, more) = page_titles(&raw)?;
        if items.is_empty() || previous.as_ref() == Some(&items) {
            return Ok(all);
        }
        all.extend_from_slice(&items);
        if !more {
            return Ok(all);
        }
        previous = Some(items);
    }
    Err("Kütüphane sayfaları tamamlanamadı.")
}
fn get_json(
    session: &mut Session,
    path: &str,
    renewed: &mut bool,
    send: &mut impl FnMut(&str, Option<&str>, Option<&Session>) -> Result<(u16, String)>,
) -> Result<String> {
    let (mut status, mut raw) = send(path, None, Some(session))?;
    if status == 401 && !*renewed {
        *renewed = true;
        let refresh = session.refresh.as_deref().ok_or(EXPIRED)?;
        let body = json::stringify(json::object! {"refresh_token":refresh});
        let (code, reply) = send(RENEW, Some(&body), None)?;
        match code {
            200 => *session = Session::parse(&reply, Some(session))?,
            400 | 401 | 403 | 422 => return Err("Oturum yenilenemedi. QR ile yeniden giriş yap."),
            429 => return Err("Çok fazla istek (429). Daha sonra tekrar dene."),
            _ => return Err("Oturum yenileme hizmetine ulaşılamadı."),
        }
        (status, raw) = send(path, None, Some(session))?;
    }

    if status != 200 {
        return Err(match status {
            401 => EXPIRED,
            403 => DENIED,
            429 => "Çok fazla istek (429). Daha sonra tekrar dene.",
            300..=399 => "Kütüphane isteği yönlendirildi (3xx).",
            _ => "Kütüphane alınamadı. Yenile ile tekrar dene.",
        });
    }
    Ok(raw)
}

// The QR sync endpoint returns this specific unauthenticated response before
// the user approves the code. Never apply this exception to authenticated APIs.
fn sync_response(status: u16, raw: &str) -> Result<Option<Session>> {
    match status {
        200 => Session::parse(raw, None).map(Some),
        202 | 204 => Ok(None),
        401 => {
            let body = json::parse(raw).map_err(|_| INVALID)?;
            if body["error_code"].as_u32() == Some(940199)
                && body["error_number"].as_u32() == Some(10000119)
            {
                Ok(None)
            } else {
                Err("QR doğrulaması reddedildi (401). Yeni kod iste.")
            }
        }
        300..=399 => Err("QR isteği yönlendirildi (3xx). Giriş tamamlanamadı."),
        400 | 422 => Err("QR isteği geçersiz. Yeni kod iste."),
        403 => Err("Boosteroid bu cihazın QR erişimini reddetti (403)."),
        404 => Err("QR hizmeti bulunamadı (404)."),
        429 => Err("Çok fazla istek (429). Daha sonra tekrar dene."),
        500..=599 => Err("Boosteroid sunucu hatası (5xx). Daha sonra tekrar dene."),
        _ => Err("Beklenmeyen QR yanıtı."),
    }
}
fn login(code: String, cancel: Receiver<()>, start: Instant) -> Result<Reply> {
    let body = json::stringify(json::object! {"auth-code":code,"clientId":6});
    while start.elapsed() < QR_LIFETIME {
        if !matches!(
            cancel.recv_timeout(POLL),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ) {
            break;
        }
        if start.elapsed() >= QR_LIFETIME {
            break;
        }
        let (status, raw) = request("/api/v1/auth/login/qr-code/sync", Some(&body), None)?;
        if let Some(session) = sync_response(status, &raw)? {
            return Ok(Reply::Authorized(session));
        }
    }
    Err("QR süresi doldu. Tekrar dene.")
}
fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => break,
            _ if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        buf = (buf << 6) | val as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

fn unix_to_ymd(epoch: i64) -> Option<String> {
    if epoch <= 0 {
        return None;
    }
    let secs = if epoch > 10_000_000_000 {
        epoch / 1000
    } else {
        epoch
    };
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    if !(2000..=2150).contains(&year) {
        return None;
    }
    Some(format!("{year:04}-{m:02}-{d:02}"))
}

fn format_date_value(v: &JsonValue) -> Option<String> {
    if let Some(s) = v.as_str() {
        let t = s.trim();
        if t.len() >= 10
            && t.as_bytes()[4] == b'-'
            && t.as_bytes()[7] == b'-'
            && t.bytes()
                .take(10)
                .enumerate()
                .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
        {
            return Some(t[..10].to_owned());
        }
        if let Ok(n) = t.parse::<i64>() {
            return unix_to_ymd(n);
        }
    }
    v.as_i64().and_then(unix_to_ymd)
}

fn clean_profile_text(v: &JsonValue, max: usize) -> Option<String> {
    let s = v.as_str()?.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return None;
    }
    Some(s.chars().take(max).collect())
}

fn parse_sub_status(v: &JsonValue) -> Option<(bool, &'static str)> {
    let s = v.as_str()?.trim().to_ascii_uppercase();
    match s.as_str() {
        "ACTIVE" | "STATUS_ACTIVE" | "PAID" | "VALID" | "ENABLED" | "SUBSCRIBED" | "SUCCEEDED" => {
            Some((true, "Aktif"))
        }
        "TRIAL" | "TRIALING" | "STATUS_TRIAL" => Some((true, "Deneme")),
        "CANCELLED" | "CANCELED" | "STATUS_CANCELLED" | "STATUS_CANCELED" => {
            Some((false, "İptal Edildi"))
        }
        "EXPIRED" | "ENDED" | "OVERDUE" | "STATUS_EXPIRED" => Some((false, "Süresi Doldu")),
        "INACTIVE" | "NONE" | "FREE" | "UNPAID" | "PAST_DUE" | "SUSPENDED" | "DISABLED" => {
            Some((false, "Abonelik Yok"))
        }
        _ => None,
    }
}

impl Profile {
    fn from_jwt(authorization: &str) -> Self {
        let mut p = Self::default();
        let token = authorization
            .strip_prefix("Bearer ")
            .or_else(|| authorization.strip_prefix("bearer "))
            .unwrap_or(authorization)
            .trim();
        let mut parts = token.split('.');
        let (_, Some(payload_b64), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
            return p;
        };
        let Some(bytes) = base64url_decode(payload_b64) else {
            return p;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return p;
        };
        if let Ok(json) = json::parse(text) {
            p.merge_json(&json);
        }
        p
    }

    fn merge_subscription_obj(&mut self, obj: &JsonValue) {
        if !obj.is_object() {
            return;
        }
        if self.subscription_plan.is_empty() {
            for k in [
                "planName",
                "plan_name",
                "planTitle",
                "plan_title",
                "tariffName",
                "tariff_name",
                "tariffTitle",
                "tariff_title",
                "subscriptionName",
                "subscription_name",
                "subscriptionType",
                "subscription_type",
                "packageName",
                "package_name",
                "productName",
                "product_name",
                "tier",
            ] {
                if let Some(s) = clean_profile_text(&obj[k], 64) {
                    self.subscription_plan = s;
                    break;
                }
            }
            if self.subscription_plan.is_empty() {
                for nested in [
                    "billingPlan",
                    "billing_plan",
                    "billingTariff",
                    "billing_tariff",
                    "plan",
                    "tariff",
                    "package",
                    "product",
                ] {
                    let sub = &obj[nested];
                    if sub.is_object() {
                        for k in ["title", "name", "displayName", "label", "description", "slug"] {
                            if let Some(s) = clean_profile_text(&sub[k], 64) {
                                self.subscription_plan = s;
                                break;
                            }
                        }
                    } else if let Some(s) = clean_profile_text(sub, 64) {
                        self.subscription_plan = s;
                    }
                    if !self.subscription_plan.is_empty() {
                        break;
                    }
                }
            }
        }
        if self.subscription_active.is_none() {
            for k in [
                "isActive",
                "is_active",
                "active",
                "hasSubscription",
                "has_subscription",
                "hasActiveSubscription",
                "has_active_subscription",
                "isSubscribed",
                "is_subscribed",
                "subscribed",
            ] {
                if let Some(flag) = obj[k].as_bool() {
                    self.subscription_active = Some(flag);
                    if self.subscription_status.is_empty() {
                        self.subscription_status = if flag {
                            "Aktif".to_owned()
                        } else {
                            "Abonelik Yok".to_owned()
                        };
                    }
                    break;
                }
            }
        }
        for k in [
            "status",
            "state",
            "statusCode",
            "status_code",
            "subscriptionStatus",
            "subscription_status",
        ] {
            if let Some((active, label)) = parse_sub_status(&obj[k]) {
                if self.subscription_active.is_none() {
                    self.subscription_active = Some(active);
                }
                if self.subscription_status.is_empty()
                    || matches!(
                        self.subscription_status.as_str(),
                        "Aktif" | "Abonelik Yok"
                    )
                {
                    self.subscription_status = label.to_owned();
                }
                break;
            }
        }
        if self.subscription_until.is_empty() {
            for k in [
                "nextPaymentDatetime",
                "next_payment_datetime",
                "canceledDatetime",
                "canceled_datetime",
                "expiresAt",
                "expires_at",
                "expirationDate",
                "expiration_date",
                "expireDate",
                "expire_date",
                "endDate",
                "end_date",
                "dateEnd",
                "date_end",
                "subscriptionEnd",
                "subscription_end",
                "validUntil",
                "valid_until",
                "activeUntil",
                "active_until",
                "paidUntil",
                "paid_until",
                "nextBillingDate",
                "next_billing_date",
                "renewalDate",
                "renewal_date",
                "periodEnd",
                "period_end",
                "expiredAt",
                "expired_at",
            ] {
                if let Some(d) = format_date_value(&obj[k]) {
                    self.subscription_until = d;
                    break;
                }
            }
        }
    }

    pub fn merge_json(&mut self, root: &JsonValue) {
        let mut nodes = vec![root];
        let unwrapped = unwrap(root);
        if !std::ptr::eq(unwrapped, root) {
            nodes.push(unwrapped);
        }
        for key in ["user", "profile", "account", "user_data", "userData"] {
            if root[key].is_object() {
                nodes.push(&root[key]);
            }
            if unwrapped[key].is_object() {
                nodes.push(&unwrapped[key]);
            }
        }

        for obj in &nodes {
            if self.display_name.is_empty() {
                for k in [
                    "displayName",
                    "display_name",
                    "fullName",
                    "full_name",
                    "name",
                    "nickname",
                    "username",
                    "preferred_username",
                ] {
                    if let Some(s) = clean_profile_text(&obj[k], 64) {
                        self.display_name = s;
                        break;
                    }
                }
                if self.display_name.is_empty() {
                    let first = clean_profile_text(&obj["firstName"], 32)
                        .or_else(|| clean_profile_text(&obj["first_name"], 32));
                    let last = clean_profile_text(&obj["lastName"], 32)
                        .or_else(|| clean_profile_text(&obj["last_name"], 32));
                    let full = [first, last]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !full.is_empty() {
                        self.display_name = full;
                    }
                }
            }
            if self.email.is_empty() {
                for k in ["email", "mail", "userEmail", "user_email"] {
                    if let Some(s) = clean_profile_text(&obj[k], 80) {
                        if s.contains('@') {
                            self.email = s;
                            break;
                        }
                    }
                }
            }
            if self.country.is_empty() {
                for k in [
                    "countryName",
                    "country_name",
                    "country",
                    "countryCode",
                    "country_code",
                    "region",
                    "locale",
                ] {
                    if let Some(s) = clean_profile_text(&obj[k], 40) {
                        self.country = s;
                        break;
                    }
                }
            }
            if self.avatar_url.is_empty() {
                for k in [
                    "avatar",
                    "avatarUrl",
                    "avatar_url",
                    "photo",
                    "photoUrl",
                    "photo_url",
                    "picture",
                    "pictureUrl",
                    "picture_url",
                    "profileImage",
                    "profile_image",
                    "profilePicture",
                    "profile_picture",
                    "image",
                    "imageUrl",
                    "image_url",
                ] {
                    if let Some(u) = crate::covers::valid_url(&obj[k]) {
                        self.avatar_url = u;
                        break;
                    }
                }
            }
            self.merge_subscription_obj(obj);
            for sub_key in [
                "activeSubscription",
                "active_subscription",
                "currentSubscription",
                "current_subscription",
                "subscription",
                "membership",
                "billing",
            ] {
                let sub = &obj[sub_key];
                if sub.is_object() {
                    self.merge_subscription_obj(sub);
                }
            }
            for arr_key in ["subscriptions", "items", "results"] {
                let arr = &obj[arr_key];
                if arr.is_array() {
                    pick_best_subscription(self, arr);
                }
            }
        }
        if unwrapped.is_array() {
            pick_best_subscription(self, unwrapped);
        } else if root.is_array() {
            pick_best_subscription(self, root);
        }
    }
}

fn pick_best_subscription(profile: &mut Profile, arr: &JsonValue) {
    let mut active_candidate: Option<&JsonValue> = None;
    let mut fallback_candidate: Option<&JsonValue> = None;
    for item in arr.members().take(16) {
        if !item.is_object() {
            continue;
        }
        if fallback_candidate.is_none() {
            fallback_candidate = Some(item);
        }
        let is_act = ["isActive", "is_active", "active"]
            .iter()
            .find_map(|k| item[*k].as_bool())
            .or_else(|| {
                ["status", "state", "statusCode", "status_code"]
                    .iter()
                    .find_map(|k| parse_sub_status(&item[*k]).map(|(a, _)| a))
            })
            .unwrap_or(false);
        if is_act {
            active_candidate = Some(item);
            break;
        }
    }
    if let Some(best) = active_candidate.or(fallback_candidate) {
        profile.merge_subscription_obj(best);
    }
}

fn fetch_profile(session: Session) -> Profile {
    let mut profile = Profile::from_jwt(&session.authorization);
    for path in [
        "/api/v1/user",
        "/api/v1/user/profile",
        "/api/v1/users/profile",
        "/api/v1/auth/user",
        "/api/v1/auth/me",
    ] {
        let Ok((status, raw)) = request(path, None, Some(&session)) else {
            continue;
        };
        if matches!(status, 401 | 403 | 429) {
            break;
        }
        if status == 200 {
            if let Ok(json) = json::parse(&raw) {
                profile.merge_json(&json);
                break;
            }
        }
    }
    if profile.subscription_active.is_none()
        || profile.subscription_plan.is_empty()
        || profile.subscription_until.is_empty()
    {
        for path in [
            "/api/v1/payments/subscriptions/active",
            "/api/v1/payments/subscriptions",
            "/api/v1/billing/subscriptions",
            "/api/v1/user/subscription",
            "/api/v1/subscriptions/current",
        ] {
            let Ok((status, raw)) = request(path, None, Some(&session)) else {
                continue;
            };
            if matches!(status, 401 | 403 | 429) {
                break;
            }
            if status == 200 {
                if let Ok(json) = json::parse(&raw) {
                    profile.merge_json(&json);
                    if profile.subscription_active.is_some()
                        && !profile.subscription_plan.is_empty()
                        && !profile.subscription_until.is_empty()
                    {
                        break;
                    }
                }
            }
        }
    }
    profile.loaded = true;
    profile
}

impl Account {
    pub fn restore(&mut self) {
        self.persistent = true;
        match vault::load() {
            Ok(Some(s)) => {
                self.last_game = vault::resume().map(|(id, _)| id);
                self.session = Some(s);
                self.start_profile_fetch();
                self.refresh();
            }
            Ok(None) => (),
            Err(err) => self.storage_error = Some(err),
        }
    }
    pub fn start_profile_fetch(&mut self) {
        if !self.persistent || self.profile_loading || self.profile.loaded {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let (tx, rx) = channel();
        self.profile_loading = true;
        self.profile_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(fetch_profile(session));
        });
    }
    fn poll_profile(&mut self) {
        let Some(rx) = &self.profile_rx else { return };
        match rx.try_recv() {
            Ok(p) => {
                self.profile = p;
                self.profile_loading = false;
                self.profile_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => (),
            Err(_) => {
                self.profile.loaded = true;
                self.profile_loading = false;
                self.profile_rx = None;
            }
        }
    }
    pub(crate) fn stream_session(&self) -> Option<Session> {
        self.session_clone()
    }
    pub(crate) fn session_clone(&self) -> Option<Session> {
        if self.pending.is_none() {
            self.session.clone()
        } else {
            None
        }
    }
    pub(crate) fn accept(&mut self, session: Session) {
        if self.persistent && self.session.as_ref() != Some(&session) {
            self.storage_error = vault::save(&session).err()
        }
        self.session = Some(session);
        self.start_profile_fetch();
    }
    fn reset(&mut self) {
        let persistent = self.persistent;
        if persistent && self.connected() {
            if let Err(err) = vault::clear() {
                self.storage_error = Some(err);
                return;
            }
        }
        *self = Self {
            persistent,
            ..Self::default()
        };
    }
    pub fn sync_age(&self) -> Option<u64> {
        self.last_sync.map(|at| at.elapsed().as_secs())
    }
    fn due(&self, reopened: bool) -> bool {
        self.connected()
            && self.pending.is_none()
            && self.next_sync.is_some_and(|at| {
                Instant::now() >= at
                    || (reopened
                        && self.error.is_none()
                        && self
                            .last_sync
                            .is_some_and(|last| last.elapsed() >= REOPEN_INTERVAL))
            })
    }
    pub fn on_library_open(&mut self) {
        if self.due(true) && !self.cooldown.is_some_and(|t| t > Instant::now()) {
            self.refresh()
        }
    }
    pub fn loading_library(&self) -> bool {
        self.connected() && self.pending.is_some() && self.fetching.is_none() && !self.fetching_info
    }
    pub fn connected(&self) -> bool {
        self.session.is_some()
    }
    #[cfg(test)]
    pub(crate) fn test_connected(games: Vec<Game>) -> Self {
        Self {
            session: Some(Session::parse(r#"{"access_token":"test"}"#, None).unwrap()),
            library: Some(games),
            ..Self::default()
        }
    }
    pub fn remaining(&self) -> Option<u64> {
        self.started
            .map(|s| QR_LIFETIME.as_secs().saturating_sub(s.elapsed().as_secs()))
    }
    pub fn browser_status(&self) -> Option<bool> {
        self.approval.as_ref().and_then(|a| a.opened)
    }
    pub fn browser_login(&mut self) {
        self.approve_with(open_approval);
    }
    fn approve_with(&mut self, open: impl FnOnce(&str) -> bool) {
        if self.connected() {
            return;
        }
        if self.remaining() == Some(0) {
            self.reset();
        }
        if self.pending.is_none() {
            self.toggle();
        }
        if let Some(approval) = self.approval.as_mut() {
            approval.opened = Some(open(&approval.url));
        }
    }
    pub fn toggle(&mut self) {
        if self.pending.is_some() || self.connected() {
            self.reset();
            return;
        }
        self.error = None;
        let code = match uuid() {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let url = format!("{HOST}/api/v1/auth/login/qr-code/validate?auth-code={code}");
        let Ok(qr) = QrCode::encode_text(&url, QrCodeEcc::Medium) else {
            self.error = Some(INVALID);
            return;
        };
        self.qr = Some(qr);
        self.approval = Some(Approval { url, opened: None });
        let start = Instant::now();
        self.started = Some(start);
        let (send, receive) = channel();
        let (stop, cancel) = channel();
        self.cancel = Some(stop);
        self.pending = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(login(code, cancel, start));
        });
    }
    pub fn poll(&mut self) {
        self.poll_profile();
        self.schedule();
        self.finish_pending();
    }
    pub(crate) fn finish_pending(&mut self) {
        if self.remaining() == Some(0) {
            self.reset();
            self.error = Some("QR süresi doldu. Tekrar dene.");
            return;
        }
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            _ => Err(NET),
        };
        self.pending = None;
        self.fetching_info = false;
        self.cancel = None;
        self.qr = None;
        self.approval = None;
        self.started = None;
        match result {
            Ok(Reply::Authorized(session)) => {
                self.accept(session);
                self.refresh();
            }
            Ok(Reply::Info(session, id, result, limited)) => {
                self.accept(session);
                if limited {
                    self.cooldown = Some(Instant::now() + Duration::from_secs(300))
                }
                if let Some(details) = self.details.as_mut().filter(|d| d.game.id == Some(id)) {
                    details.waiting = false;
                    match result {
                        Ok(game) => details.game.merge(game),
                        Err(_) => {
                            details.message = Some(if limited {
                                "Boosteroid istek sınırına ulaşıldı. Beş dakika sonra tekrar dene."
                            } else {
                                "Ek bilgi alınamadı. Listedeki bilgiler gösteriliyor."
                            })
                        }
                    }
                }
            }
            Ok(Reply::Catalog(session, kind, page, result, detail)) => {
                self.accept(session);
                self.fetching = None;
                if matches!(detail, Some((429, _))) {
                    self.cooldown = Some(Instant::now() + Duration::from_secs(300))
                }
                self.catalogs[if kind == crate::LIBRARY { 0 } else { 1 }]
                    .finish(page, result, detail);
            }
            Ok(Reply::Library(session, result, detail)) => {
                if matches!(detail, Some((429, _))) {
                    self.cooldown = Some(Instant::now() + Duration::from_secs(300))
                }
                // A successful rotation remains valid even when the subsequent
                // library request fails or times out.
                self.accept(session);
                match result {
                    Ok(titles) => {
                        self.library = Some(titles);
                        let now = Instant::now();
                        self.last_sync = Some(now);
                        self.next_sync = Some(now + SYNC_INTERVAL);
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.next_sync = match detail.as_ref().map(|d| d.0) {
                            Some(429) => Some(Instant::now() + Duration::from_secs(300)),
                            Some(400..=499) => None,
                            _ => Some(Instant::now() + SYNC_INTERVAL),
                        };
                        self.diagnostic = detail.map(|d| d.1);
                    }
                }
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn refresh(&mut self) {
        self.start_request(None, None)
    }
    fn start_request(
        &mut self,
        catalog: Option<(usize, usize, Option<String>)>,
        info: Option<u64>,
    ) {
        if self.pending.is_some() {
            return;
        }
        if let Some(mut session) = self.session.clone() {
            self.fetching_info = info.is_some();
            self.fetching = catalog.as_ref().map(|req| req.0);
            if catalog.is_none() && info.is_none() {
                self.next_sync = None;
                self.error = None;
                self.diagnostic = None;
            }
            let (stop, cancel) = channel();
            self.cancel = Some(stop);
            let (tx, rx) = channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let mut detail = None;
                let send = |path: &str, body: Option<&str>, auth: Option<&Session>| {
                    if !matches!(cancel.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
                        return Err("Oturum kapatıldı.");
                    }
                    detail = None;
                    let response = request(path, body, auth)?;
                    if response.0 != 200 {
                        detail = Some((response.0, diagnostic(path, response.0, &response.1)));
                    }
                    Ok(response)
                };
                let reply = if let Some(id) = info {
                    let result = game::fetch(id, &mut session, send);
                    Reply::Info(session, id, result, matches!(detail, Some((429, _))))
                } else if let Some((kind, page, id)) = catalog {
                    let result = catalog::fetch(&mut session, kind, page, id, send);
                    Reply::Catalog(session, kind, page, result, detail)
                } else {
                    let result = load(&mut session, send);
                    Reply::Library(session, result, detail)
                };
                let _ = tx.send(Ok(reply));
            });
        }
    }
}
#[test]
fn diagnostic_only_shows_numeric_codes() {
    assert_eq!(
        diagnostic(
            INSTALLED,
            403,
            r#"{"error_message":"hidden","error_code":123,"error_number":456,"access_token":"private"}"#
        ),
        "Kütüphane  •  HTTP 403  /  123  /  456"
    );
    assert_eq!(
        diagnostic(RENEW, 401, "not json"),
        "Oturum yenileme  •  HTTP 401"
    );
}
#[test]
fn response_validation() {
    assert_eq!(
        titles(r#"{"data":{"applications":[{"name":"Game"}]}}"#).unwrap(),
        ["Game"]
    );
    assert!(titles(r#"{"error":"Unauthorized"}"#).is_err());
    assert!(titles("<html>").is_err());
    assert_ne!(uuid().unwrap(), uuid().unwrap());
}
#[test]
fn qr_local_lifecycle() {
    let mut account = Account::default();
    account.toggle();
    assert!(account.qr.as_ref().is_some_and(|code| code.size() > 20));
    assert!(account.library.is_none());
    account.toggle();
    assert!(account.qr.is_none() && account.pending.is_none());
    assert!(!account.connected());
}

#[test]
fn browser_login_reuses_qr_until_cancel_or_timeout() {
    let mut account = Account::default();
    account.toggle();
    let start = account.started;
    let url = account.approval.as_ref().unwrap().url.clone();
    let id = url
        .strip_prefix("https://cloud.boosteroid.com/api/v1/auth/login/qr-code/validate?auth-code=")
        .unwrap();
    assert_eq!(id.len(), 36);
    assert!(id.bytes().all(|x| x.is_ascii_hexdigit() || x == b'-'));
    account.approve_with(|link| {
        assert_eq!(link, url);
        false
    });
    assert_eq!(account.browser_status(), Some(false));
    assert!(account.qr.is_some());
    account.approve_with(|link| link == url);
    assert_eq!(account.browser_status(), Some(true));
    assert_eq!(account.started, start);
    account.started = Some(Instant::now() - QR_LIFETIME);
    account.approve_with(|link| link != url);
    assert_eq!(account.browser_status(), Some(true));
    account.toggle();
    assert!(account.approval.is_none() && account.pending.is_none());
}

#[test]
fn browser_login_clears_rejected_link_and_cannot_log_out() {
    let mut account = Account::default();
    account.approve_with(|_| true);
    assert!(account.qr.is_some() && account.pending.is_some());
    let (tx, rx) = channel();
    account.pending = Some(rx);
    tx.send(Err(INVALID)).unwrap();
    account.finish_pending();
    assert!(account.approval.is_none() && account.qr.is_none());
    assert!(!account.connected());
    account.accept(Session::parse(r#"{"access_token":"unit"}"#, None).unwrap());
    account.approve_with(|_| panic!("Already signed in"));
    assert!(account.connected());
}

#[test]
fn waiting_for_phone_is_not_rejection() {
    let pending = r#"{"error":{"message":"Unauthenticated."},"error_code":940199,"error_message":"Unauthenticated.","error_number":10000119}"#;
    for (status, body) in [(401, pending), (202, ""), (204, ""), (401, pending)] {
        assert!(matches!(sync_response(status, body), Ok(None)));
    }
    assert_eq!(
        sync_response(200, r#"{"data":{"access_token":"test-token"}}"#)
            .unwrap()
            .unwrap()
            .authorization,
        "test-token"
    );
    assert_eq!(
        sync_response(200, r#"{"access_token":"test-token"}"#)
            .unwrap()
            .unwrap()
            .authorization,
        "test-token"
    );
}

#[test]
fn invalid_qr_responses_never_become_sessions() {
    for (status, body) in [
        (401, "{}"),
        (401, r#"{"error_code":940199,"error_number":2}"#),
        (403, ""),
        (404, ""),
        (429, ""),
        (302, ""),
        (307, ""),
        (200, "<html>"),
        (200, r#"{"access_token":""}"#),
    ] {
        assert!(sync_response(status, body).is_err());
    }
}

#[test]
fn qr_expiry_drops_pending_request() {
    let mut a = Account::default();
    a.toggle();
    a.started = Some(Instant::now() - QR_LIFETIME);
    a.poll();
    assert!(a.qr.is_none() && a.pending.is_none() && a.remaining().is_none());
    assert!(a.error.is_some() && !a.connected());
}
#[test]
fn library_failure_is_separate_from_login() {
    let mut a = Account::default();
    let (tx, rx) = channel();
    a.session = Some(Session::parse(r#"{"access_token":"test-token"}"#, None).unwrap());
    a.pending = Some(rx);
    tx.send(Err(NET)).ok();
    a.poll();
    assert!(a.connected() && a.library.is_none() && a.error.is_some());
    a.toggle();
    assert!(!a.connected() && a.error.is_none());
}

#[test]
fn qr_to_library_preserves_session_headers() {
    for extra in [
        r#""opaque+data==""#,
        r#"{"boosteroid_auth":"opaque+data=="}"#,
        r#"{"boosteroidAuth":"opaque+data=="}"#,
        r#"{"authorization_data":"opaque+data=="}"#,
        r#"{"authorizationData":"opaque+data=="}"#,
    ] {
        let payload = format!(
            r#"{{"data":{{"access_token":"alpha.beta.gamma","user_data":{extra},"refresh_token":"test-only"}}}}"#
        );
        let mut session = sync_response(200, &payload).unwrap().unwrap();
        let list = load(&mut session, |path, body, auth| {
            assert_eq!(path, INSTALLED);
            assert!(body.is_none());
            assert_eq!(
                auth.unwrap().headers(),
                "Authorization: Bearer alpha.beta.gamma\nAuthorization-Data: opaque+data==\n"
            );
            Ok((
                200,
                r#"{"data":{"applications":[{"name":"Example"}]}}"#.into(),
            ))
        });
        assert_eq!(list.unwrap(), ["Example"]);
    }
}

#[test]
fn handles_access_token_formats_and_rejects_injected_headers() {
    for value in ["Bearer abc", "bearer+abc", "BEARER%20abc"] {
        assert_eq!(authorization(value), Ok("Bearer abc".into()));
    }
    assert_eq!(authorization("opaque+value=="), Ok("opaque+value==".into()));
    assert!(authorization("bad%0D%0AHeader").is_err());
    assert!(Session::parse(
        r#"{"access_token":"alpha","user_data":"fake\nHeader: injected"}"#,
        None
    )
    .is_err());
}

#[test]
fn unauthorized_rotates_session_and_retries_once() {
    let mut s = Session::parse(
        r#"{"access_token":"old","user_data":"old-extra","refresh_token":"r1"}"#,
        None,
    )
    .unwrap();
    let mut paths = vec![];
    let list = load(&mut s, |path, body, auth| {
        paths.push(path.to_string());
        match paths.len() {
            1 => Ok((401, String::new())),
            2 => {
                assert!(auth.is_none());
                assert_eq!(json::parse(body.unwrap()).unwrap()["refresh_token"], "r1");
                Ok((200,r#"{"data":{"access_token":"new","user_data":"new-extra","refresh_token":"r2"}}"#.into()))
            }
            3 => {
                assert_eq!(
                    auth.unwrap().headers(),
                    "Authorization: new\nAuthorization-Data: new-extra\n"
                );
                Ok((200, r#"{"items":[{"title":"Game"}]}"#.into()))
            }
            _ => panic!("unexpected retry"),
        }
    });
    assert_eq!(list.unwrap(), ["Game"]);
    assert_eq!(paths, [INSTALLED, RENEW, INSTALLED]);
    assert_eq!(s.refresh.as_deref(), Some("r2"));
}
#[test]
fn retry_is_bounded_and_forbidden_does_not_retry() {
    let mut s = Session::parse(
        r#"{"access_token":"old","refresh_token":"r1","user_data":"carry"}"#,
        None,
    )
    .unwrap();
    let mut n = 0;
    assert_eq!(
        load(&mut s, |path, _, _| {
            n += 1;
            if path == RENEW {
                Ok((200, r#"{"access_token":"new"}"#.into()))
            } else {
                Ok((401, String::new()))
            }
        }),
        Err(EXPIRED)
    );
    assert_eq!(n, 3);
    assert_eq!(s.auth_data.as_deref(), Some("carry"));
    assert_eq!(s.refresh.as_deref(), Some("r1"));
    assert_eq!(
        load(&mut s, |_, _, _| {
            n += 1;
            Ok((403, String::new()))
        }),
        Err(DENIED)
    );
    assert_eq!(n, 4);
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    fn signed_in() -> Account {
        Account {
            session: Some(Session::parse(r#"{"access_token":"unit"}"#, None).unwrap()),
            ..Account::default()
        }
    }
    fn finish(account: &mut Account, outcome: Result<Vec<Game>>, status: Option<u16>) {
        let (tx, rx) = channel();
        account.pending = Some(rx);
        let session = account.session.clone().unwrap();
        tx.send(Ok(Reply::Library(
            session,
            outcome,
            status.map(|s| (s, String::new())),
        )))
        .ok();
        account.poll();
    }
    #[test]
    fn interval_reopen_and_logout() {
        let mut account = signed_in();
        finish(&mut account, Ok(vec!["A".into()]), None);
        assert!(!account.due(false) && !account.due(true));
        account.last_sync = Some(Instant::now() - REOPEN_INTERVAL);
        assert!(account.due(true) && !account.due(false));
        account.next_sync = Some(Instant::now());
        assert!(account.due(false));
        let (tx, rx) = channel();
        account.pending = Some(rx);
        assert!(!account.due(true) && !account.due(false));
        account.toggle();
        assert!(!account.connected() && account.library.is_none() && !account.due(false));
        assert!(tx.send(Err(NET)).is_err());
    }
    #[test]
    fn retained_on_network_failure_and_stopped_on_denial() {
        let mut account = signed_in();
        finish(&mut account, Ok(vec!["A".into()]), None);
        finish(&mut account, Err(NET), None);
        assert_eq!(account.library.as_ref().unwrap(), &["A"]);
        assert!(account.next_sync.is_some());
        finish(&mut account, Err(DENIED), Some(403));
        assert!(account.next_sync.is_none());
        assert!(!account.due(true));
    }
    #[test]
    fn all_pages_loaded_before_replacing_library() {
        let mut a = signed_in();
        let mut requests = 0;
        let games = load(a.session.as_mut().unwrap(), |path, _, _| {
            requests += 1;
            assert!(path.contains(&format!("page={requests}&")));
            let raw = match requests {
                1 => r#"{"data":[{"name":"A"}],"meta":{"current_page":1,"last_page":2}}"#,
                2 => r#"{"data":[{"name":"B"}],"meta":{"current_page":2,"last_page":2}}"#,
                _ => panic!("extra page"),
            };
            Ok((200, raw.into()))
        })
        .unwrap();
        assert_eq!(games, ["A", "B"]);
        finish(&mut a, Ok(games), None);
        finish(&mut a, Ok(vec!["B".into(), "C".into()]), None);
        assert_eq!(a.library.unwrap(), ["B", "C"]);
    }
    #[test]
    fn cloud_tab_is_separate_and_scrollable() {
        use crate::{layout, Action, App, CLOUD_ROWS, MY};
        let mut app = App::default();
        app.account = signed_in();

        finish(
            &mut app.account,
            Ok((0..10).map(|i| i.to_string().as_str().into()).collect()),
            None,
        );
        app.go(MY);
        let buttons = layout(&mut app);
        assert_eq!(app.page, MY);
        assert!(buttons.iter().any(|b| matches!(b.2, Action::Refresh)));

        app.act(Action::Scroll(CLOUD_ROWS as isize));
        layout(&mut app);
        assert_eq!(app.offset, CLOUD_ROWS);
        finish(&mut app.account, Ok(vec!["B".into()]), None);
        layout(&mut app);
        assert_eq!(app.offset, 0);
        assert_eq!(
            buttons
                .iter()
                .filter(|b| matches!(b.2, Action::Scroll(_)))
                .count(),
            2
        );
    }

    #[test]
    fn profile_and_subscription_parsing() {
        // Active Ultra subscription with ISO date + user info
        let mut p = Profile::default();
        p.merge_json(
            &json::parse(
                r#"{"data":{"firstName":"Ali","lastName":"Yılmaz","email":"ali@example.com","country":"TR","subscription":{"status":"ACTIVE","plan":{"name":"Boosteroid Ultra"},"expiresAt":"2027-01-25T12:00:00Z"}}}"#,
            )
            .unwrap(),
        );
        assert_eq!(p.display_name, "Ali Yılmaz");
        assert_eq!(p.email, "ali@example.com");
        assert_eq!(p.country, "TR");
        assert_eq!(p.subscription_active, Some(true));
        assert_eq!(p.subscription_status, "Aktif");
        assert_eq!(p.subscription_plan, "Boosteroid Ultra");
        assert_eq!(p.subscription_until, "2027-01-25");

        // Subscriptions array: expired first, active second -> must prefer active
        let mut arr_p = Profile::default();
        arr_p.merge_json(
            &json::parse(
                r#"{"subscriptions":[{"status":"EXPIRED","planName":"Old Plan","endDate":1704067200},{"status":"TRIALING","planName":"Standard","endDate":1798761600}]}"#,
            )
            .unwrap(),
        );
        assert_eq!(arr_p.subscription_active, Some(true));
        assert_eq!(arr_p.subscription_status, "Deneme");
        assert_eq!(arr_p.subscription_plan, "Standard");
        assert_eq!(arr_p.subscription_until, "2027-01-01");

        // Cancelled / expired subscription
        let mut exp_p = Profile::default();
        exp_p.merge_json(&json::parse(r#"{"isActive":false,"status":"EXPIRED"}"#).unwrap());
        assert_eq!(exp_p.subscription_active, Some(false));
        assert_eq!(exp_p.subscription_status, "Süresi Doldu");

        // JWT fallback claims ({"name":"Deniz","email":"deniz@example.com"})
        let jwt = "Bearer e30.eyJuYW1lIjoiRGVuaXoiLCJlbWFpbCI6ImRlbml6QGV4YW1wbGUuY29tIn0.sig";
        let jp = Profile::from_jwt(jwt);
        assert_eq!(jp.display_name, "Deniz");
        assert_eq!(jp.email, "deniz@example.com");

        // Real Boosteroid /api/v1/payments/subscriptions/active payload
        let mut real_p = Profile::default();
        real_p.merge_json(
            &json::parse(
                r#"[{"isActive":true,"statusCode":"STATUS_ACTIVE","nextPaymentDatetime":"2027-01-25 14:30:00","billingPlan":{"title":"Ultra"},"billingTariff":{"title":"Ultra Monthly"}}]"#,
            )
            .unwrap(),
        );
        assert_eq!(real_p.subscription_active, Some(true));
        assert_eq!(real_p.subscription_status, "Aktif");
        assert_eq!(real_p.subscription_plan, "Ultra");
        assert_eq!(real_p.subscription_until, "2027-01-25");
    }
}
