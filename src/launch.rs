//! Boosteroid session flow, using the account's existing QR authentication.
//! Reference: OpenStroid server/app.ts and server/lib/upstream.ts.
use super::*;
use crate::net::{http, Socket};
use std::sync::atomic::{AtomicBool, Ordering};
const CLOUD: &str = "cloud.boosteroid.com";
const ENQUEUE: &str = "/api/v2/streaming/session/enqueue";
const DEQUEUE: &str = "/api/v2/streaming/session/dequeue";
const START: &str = "/api/v2/streaming/session/start";
const LIVE: &str = "/api/v1/streaming/user/last-session/live";
const ACTIVE: &str = "/api/v1/streaming/user/active-sessions";
const END_SESSION: &str = "/api/v1/streaming/session/stop";
const UNCONFIRMED: &str = "Yayın kesildi. Boosteroid oturumunun kapandığı doğrulanamadı.";
const CANCEL: &str = "İşlem iptal edildi.";

pub(crate) struct Ticket {
    pub host: String,
    pub id: String,
    pub query: String,
}
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    out
}
fn scalar(v: &JsonValue) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}
fn field(v: &JsonValue, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| scalar(&v[*k]))
}
fn gateway(v: &JsonValue, depth: u8) -> Option<String> {
    if depth == 0 {
        return None;
    }
    if let Some(s) = v.as_str() {
        let s = s.trim();
        let s = ["https://", "wss://", "http://", "ws://"]
            .iter()
            .find_map(|p| s.strip_prefix(p))
            .unwrap_or(s)
            .split('/')
            .next()?
            .to_ascii_lowercase();
        let name = s.split(':').next()?;
        if name == CLOUD
            || !name.ends_with(".boosteroid.com")
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        {
            return None;
        }
        if let Some((_, port)) = s.split_once(':') {
            if port.parse::<u16>().ok()? == 0 {
                return None;
            }
        }
        return Some(s);
    }
    [
        "gateways", "gateway", "gw", "address", "url", "data", "items", "results",
    ]
    .iter()
    .map(|k| &v[*k])
    .chain(v.members())
    .filter(|v| !v.is_null())
    .find_map(|v| gateway(v, depth - 1))
}
fn query_id(q: &str) -> Option<&str> {
    q.split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.eq_ignore_ascii_case("sessionId") || *k == "session")
        .map(|(_, id)| id)
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
#[derive(Default)]
struct Signal {
    token: Option<String>,
    sid: Option<String>,
    query: Option<String>,
    host: Option<String>,
    waiting: bool,
    allocation: bool,
}
impl Signal {
    fn read(&mut self, v: &JsonValue, app: u64, trusted: bool, depth: u8) {
        if depth == 0 || !(v.is_object() || v.is_array()) {
            return;
        }
        let game = field(
            v,
            &[
                "appId",
                "applicationId",
                "gameId",
                "app_id",
                "application_id",
            ],
        )
        .or_else(|| {
            ["application", "app", "game"]
                .iter()
                .find_map(|k| field(&v[*k], &["appId", "applicationId", "id"]))
        });
        if game
            .as_ref()
            .is_some_and(|s| s.parse::<u64>().ok() != Some(app))
        {
            return;
        }
        let state = field(v, &["status", "sessionStatus", "state", "stage"])
            .unwrap_or_default()
            .to_ascii_uppercase();
        if matches!(
            state.as_str(),
            "END"
                | "ENDED"
                | "FINISHED"
                | "TERMINATED"
                | "TIMEOUT"
                | "EXPIRED"
                | "FAILED"
                | "ERROR"
                | "CANCELLED"
                | "CANCELED"
                | "CLOSED"
                | "STOPPED"
                | "INACTIVE"
                | "OFFLINE"
                | "DEALLOCATED"
        ) {
            return;
        }
        let authorized = trusted || game.is_some();
        let waiting = matches!(
            state.as_str(),
            "EN" | "QUEUE"
                | "QUEUED"
                | "WAIT"
                | "WAITING"
                | "PENDING"
                | "INIT"
                | "INITIALIZING"
                | "STARTING"
                | "CREATING"
                | "NEW"
        );
        if authorized {
            let q = field(
                v,
                &[
                    "queryString",
                    "query",
                    "sessionQuery",
                    "streamingUrl",
                    "redirectUrl",
                    "url",
                ],
            )
            .map(|q| q.split_once('?').map_or(q.as_str(), |(_, s)| s).to_owned());
            let sid = field(v, &["sessionId", "sessionID", "sid", "session_id"])
                .or_else(|| query_id(q.as_deref()?).map(str::to_owned))
                .filter(|s| valid_id(s));
            if let (Some(a), Some(b)) = (&self.sid, &sid) {
                if a != b {
                    return;
                }
            }
            if self.token.is_none() {
                self.token =
                    field(v, &["sessionToken", "token"]).filter(|s| s.len() >= 8 && s.len() < 16384)
            }
            self.waiting |= waiting;
            if !waiting || self.allocation {
                if sid.is_some() {
                    self.sid = sid;
                }
                if let Some(q) = q.filter(|q| {
                    !q.contains("://")
                        && q.len() <= 16384
                        && !q.contains(['#', '\r', '\n'])
                        && (q.contains('&') || q.matches('.').count() == 2 || q.contains("token="))
                }) {
                    if query_id(&q).is_none_or(|id| self.sid.as_deref() == Some(id)) {
                        self.query = Some(q)
                    }
                }
                if let Some(host) = ["gateways", "gateway", "gw"]
                    .iter()
                    .find_map(|key| gateway(&v[*key], 5))
                {
                    self.host = Some(host)
                }
            }
        }
        for (k, x) in v.entries() {
            if !matches!(
                k,
                "gateways" | "gateway" | "gw" | "user" | "application" | "game"
            ) {
                self.read(x, app, authorized, depth - 1)
            }
        }
        for x in v.members() {
            self.read(x, app, authorized, depth - 1)
        }
    }
}
fn cloud(session: &mut Session, path: &str, body: Option<&str>) -> Result<(u16, JsonValue)> {
    for attempt in 0..2 {
        let headers=format!("{}Device-Name: Crownsoid Desktop\r\nDevice-Uniq-Id: \r\nNonce: 0\r\nCookie: boosteroid_entrypoint_source=1;boosteroid_entrypoint_page=1\r\n",session.headers().replace('\n',"\r\n"));
        let (code, data) = http(CLOUD, path, &headers, body)?;
        if code == 401 && attempt == 0 {
            let token = session.refresh.as_deref().ok_or(EXPIRED)?;
            let (status, text) = request(
                RENEW,
                Some(&json::stringify(json::object! {"refresh_token":token})),
                None,
            )?;
            if status != 200 {
                return Err(EXPIRED);
            }
            *session = Session::parse(&text, Some(session))?;
            continue;
        }
        if code == 401 {
            return Err(EXPIRED);
        }
        if code == 429 {
            return Err("Boosteroid istek sınırına ulaşıldı. Bir süre sonra dene.");
        }
        return Ok((code, json::parse(&data).unwrap_or(JsonValue::Null)));
    }
    Err(EXPIRED)
}
fn require(status: u16, payload: JsonValue) -> Result<JsonValue> {
    match status {
        200..=299 => Ok(payload),
        403 => Err("Boosteroid erişimi reddetti. Abonelik ve oyun erişimini kontrol et."),
        409 => Err("Hesapta başka bir etkin oturum veya sıra var."),
        _ => Err("Boosteroid oyun oturumu isteğini reddetti."),
    }
}
fn get(s: &mut Session, path: &str) -> Result<JsonValue> {
    let (status, p) = cloud(s, path, None)?;
    require(status, p)
}
fn realtime(s: &mut Session) -> Option<Socket> {
    let user = get(s, "/api/v1/user").ok()?;
    let uid = field(unwrap(&user), &["id", "userId"])?;
    let token = s
        .authorization
        .strip_prefix("Bearer ")
        .unwrap_or(&s.authorization);
    Socket::connect(
        CLOUD,
        &format!("/ws?uid={}&token={}", escape(&uid), escape(token)),
    )
    .ok()
}
fn pause(stop: &AtomicBool, ms: u64) -> Result<()> {
    for _ in 0..ms / 50 {
        if stop.load(Ordering::Acquire) {
            return Err(CANCEL);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}
pub(crate) fn launch(
    s: &mut Session,
    app: u64,
    stop: &AtomicBool,
    notify: &impl Fn(&'static str),
    changed: impl Fn(Session),
    diagnose: impl Fn(u16, Option<u32>),
) -> Result<(Ticket, bool)> {
    let saved = vault::resume().filter(|(game, id)| *game == app && valid_id(id));
    let ticket = workflow(
        s,
        app,
        saved.as_ref().map(|(_, id)| id.as_str()),
        stop,
        notify,
        |session, path, body| {
            let old = session.clone();
            let response = cloud(session, path, body);
            if *session != old {
                changed(session.clone());
            }
            if let Ok((status, v)) = &response {
                if matches!(
                    path,
                    ENQUEUE | START | "/api/v1/streaming/session/start" | DEQUEUE
                ) || path.starts_with("/api/v1/streaming/session/details")
                {
                    let code = v["error_code"]
                        .as_u32()
                        .or_else(|| v["data"]["error_code"].as_u32());
                    if *status >= 400 || code.is_some() {
                        diagnose(*status, code)
                    }
                }
            }
            response
        },
        realtime,
    )?;
    let persisted = vault::remember(app, &ticket.id).is_ok();
    Ok((ticket, persisted))
}
// A WebRTC hangup alone does not prove that the remote game has stopped.
pub(crate) fn end_session(s: &mut Session, app: u64, id: &str) -> Result<()> {
    finish_with(
        app,
        id,
        |path, body| cloud(s, path, body),
        || std::thread::sleep(Duration::from_secs(1)),
    )?;
    if vault::resume().is_some_and(|(game, sid)| game == app && sid == id) {
        vault::clear_resume().map_err(|_| "Oturum kapandı. Yerel devam kaydı silinemedi.")?;
    }
    Ok(())
}
fn finish_with(
    app: u64,
    id: &str,
    mut call: impl FnMut(&str, Option<&str>) -> Result<(u16, JsonValue)>,
    mut wait: impl FnMut(),
) -> Result<()> {
    if !valid_id(id) {
        return Err(INVALID);
    }
    let start = Instant::now();
    let mut sent = false;
    for attempt in 0..30 {
        if start.elapsed() > Duration::from_secs(45) {
            break;
        }
        if attempt > 0 {
            wait();
        }
        let (status, body) = call(ACTIVE, None)?;
        let active = unwrap(&body);
        let mut signal = Signal::default();
        if status == 200 {
            signal.read(active, app, true, 8);
        }
        let is_empty = matches!(status, 204 | 404)
            || (status == 200
                && signal.sid.is_none()
                && (active.is_null()
                    || (active.is_object() && active.is_empty())
                    || [
                        active,
                        &active["sessions"],
                        &active["items"],
                        &active["activeSessions"],
                    ]
                    .iter()
                    .any(|v| v.is_array() && v.is_empty())));
        if is_empty {
            let (code, live) = call(LIVE, None)?;
            if matches!(code, 204 | 404) {
                return Ok(());
            }
            if code == 200 {
                let unwrapped = unwrap(&live);
                if (live.has_key("data") && unwrapped.is_null())
                    || unwrapped.is_null()
                    || (unwrapped.is_object() && unwrapped.is_empty())
                {
                    return Ok(());
                }
                signal.read(&live, app, true, 8);
                if signal.sid.is_none() {
                    return Ok(());
                }
            }
        }
        if signal.sid.as_deref() != Some(id) {
            let path = format!("/api/v1/streaming/session/details?sessionId={}", escape(id));
            let (code, payload) = call(&path, Some("null"))?;
            if matches!(code, 400 | 404 | 410 | 422) {
                return Ok(());
            }
            let v = unwrap(&payload);
            if code != 200
                || field(v, &["sessionId", "sessionID", "sid", "session_id"])
                    .is_some_and(|other| other != id)
            {
                return Err(UNCONFIRMED);
            }
            if v.is_null() || (v.is_object() && v.is_empty()) {
                return Ok(());
            }
            let state = field(v, &["status", "sessionStatus", "state", "stage"])
                .unwrap_or_default()
                .to_ascii_uppercase();
            if matches!(
                state.as_str(),
                "ENDED"
                    | "END"
                    | "TERMINATED"
                    | "CLOSED"
                    | "FINISHED"
                    | "EXPIRED"
                    | "STOPPED"
                    | "CANCELLED"
                    | "CANCELED"
                    | "INACTIVE"
                    | "OFFLINE"
                    | "DEALLOCATED"
            ) {
                return Ok(());
            }
            signal = Signal::default();
            signal.read(v, app, true, 8);
            if signal.sid.is_none() && is_empty {
                return Ok(());
            }
        }
        if !sent && signal.sid.as_deref() == Some(id) {
            let body = json::stringify(json::object! {"sessionId":id});
            // A gateway may already be shutting down. Always re-check the session afterwards.
            let _ = call(END_SESSION, Some(&body));
            sent = true;
        }
    }
    Err(UNCONFIRMED)
}
fn workflow(
    s: &mut Session,
    app: u64,
    saved: Option<&str>,
    stop: &AtomicBool,
    notify: &impl Fn(&'static str),
    mut call: impl FnMut(&mut Session, &str, Option<&str>) -> Result<(u16, JsonValue)>,
    listener: impl FnOnce(&mut Session) -> Option<Socket>,
) -> Result<Ticket> {
    if stop.load(Ordering::Acquire) {
        return Err(CANCEL);
    }
    notify("Etkin oturum kontrol ediliyor...");
    let mut sig = Signal::default();
    let mut checked = false;
    for path in [LIVE, ACTIVE] {
        if stop.load(Ordering::Acquire) {
            return Err(CANCEL);
        }
        let (status, body) = call(s, path, None)?;
        checked |= matches!(status, 200 | 204 | 404);
        if status == 200 {
            let mut current = Signal::default();
            current.read(&body, app, false, 8);
            if current.sid.is_some() {
                sig = current;
                break;
            }
        } else if status == 401 {
            return Err(EXPIRED);
        }
    }
    // Only request fresh connection data. Never persist signed URLs or replay a queue token.
    if sig.sid.is_none() {
        if let Some(id) = saved.filter(|id| valid_id(id)) {
            if stop.load(Ordering::Acquire) {
                return Err(CANCEL);
            }
            let path = format!("/api/v1/streaming/session/details?sessionId={}", escape(id));
            let (status, body) = call(s, &path, Some("null"))?;
            if status == 200 {
                let mut previous = Signal {
                    sid: Some(id.to_owned()),
                    ..Default::default()
                };
                previous.read(&body, app, true, 8);
                if previous.query.is_some() {
                    sig = previous;
                }
            } else if status >= 500 {
                return Err("Önceki oturum kontrol edilemedi. Tekrar dene.");
            }
        }
    }
    if sig.sid.is_none() && !checked {
        return Err("Açık oturumlar kontrol edilemedi. Tekrar dene.");
    }
    if sig.sid.is_some() {
        notify("Açık oyuna yeniden bağlanılıyor...");
    }
    let mut queued = false;
    let result = (|| {
        if sig.sid.is_none() {
            if stop.load(Ordering::Acquire) {
                return Err(CANCEL);
            }
            let ws = listener(s);
            if stop.load(Ordering::Acquire) {
                return Err(CANCEL);
            }
            notify("Boosteroid sırasına giriliyor...");
            let post = json::stringify(json::object! {"appId":app});
            let (status, resp) = call(s, ENQUEUE, Some(&post))?;
            let mut legacy = resp["error_code"]
                .as_u32()
                .or_else(|| resp["data"]["error_code"].as_u32())
                == Some(340006);
            if !legacy {
                sig = Signal::default();
                sig.read(&require(status, resp)?, app, true, 8);
                queued = true;
            }
            let since = Instant::now();
            let mut next = Instant::now();
            let mut last_ping = Instant::now();
            notify("Boosteroid makine hazırlıyor. Sırada bekleniyor...");
            while !legacy && sig.token.is_none() && sig.sid.is_none() {
                if since.elapsed() > Duration::from_secs(900) {
                    return Err("Boosteroid sıra süresi doldu.");
                }
                pause(stop, 150)?;
                if let Some(ws) = &ws {
                    if last_ping.elapsed() >= Duration::from_secs(5) {
                        let _ = ws.send(r#"{"type":"ping"}"#);
                        last_ping = Instant::now()
                    }
                    for (_, msg) in ws.messages.try_iter().take(64) {
                        if let Ok(v) = json::parse(&msg) {
                            sig.read(&v, app, true, 8)
                        }
                    }
                }
                if Instant::now() >= next && sig.token.is_none() && sig.sid.is_none() {
                    for path in [LIVE, ACTIVE] {
                        if stop.load(Ordering::Acquire) {
                            return Err(CANCEL);
                        }
                        let (code, v) = call(s, path, None)?;
                        if code == 200 {
                            sig.read(&v, app, false, 8)
                        }
                        if sig.sid.is_some() || sig.token.is_some() {
                            break;
                        }
                    }
                    next = Instant::now() + Duration::from_secs(4);
                }
            }
            if stop.load(Ordering::Acquire) {
                return Err(CANCEL);
            }
            notify("Oyun oturumu başlatılıyor...");
            if stop.load(Ordering::Acquire) {
                return Err(CANCEL);
            }
            if let Some(token) = sig.token.take().filter(|_| !legacy) {
                let body = json::stringify(json::object! {"appId":app,"sessionToken":token});
                let (code, reply) = call(s, START, Some(&body))?;
                legacy = reply["error_code"].as_u32() == Some(340006);
                if !legacy {
                    let payload = require(code, reply)?;
                    queued = false;
                    sig = Signal {
                        allocation: true,
                        ..Default::default()
                    };
                    sig.read(&payload, app, true, 8);
                }
            }
            if legacy {
                let (status, resp) = call(s, "/api/v1/streaming/session/start", Some(&post))?;
                let payload = require(status, resp)?;
                queued = false;
                sig = Signal {
                    allocation: true,
                    ..Default::default()
                };
                sig.read(&payload, app, true, 8);
            }
        }
        let id = sig
            .sid
            .clone()
            .ok_or("Boosteroid oturum kimliği alınamadı.")?;
        queued = false;
        notify("Yayın sunucusu bekleniyor...");
        let path = format!(
            "/api/v1/streaming/session/details?sessionId={}",
            escape(&id)
        );
        let start = Instant::now();
        while sig.query.is_none() || sig.host.is_none() {
            if stop.load(Ordering::Acquire) {
                return Err(CANCEL);
            }
            let (status, details) = call(s, &path, Some("null"))?;
            if matches!(status, 401 | 403 | 410) {
                require(status, details.clone())?;
            }
            if status == 200 {
                sig.read(&details, app, true, 8)
            }
            if sig.query.is_some() {
                break;
            }
            if start.elapsed() > Duration::from_secs(60) {
                return Err("Yayın bağlantı bilgisi zamanında gelmedi.");
            }
            pause(stop, 2000)?;
        }
        if stop.load(Ordering::Acquire) {
            return Err(CANCEL);
        }
        if sig.host.is_none() {
            let (code, data) = call(s, "/api/v1/streaming/gateways", None)?;
            sig.host = gateway(&require(code, data)?, 6)
        }
        Ok(Ticket {
            host: sig.host.ok_or("Geçerli Boosteroid ağ geçidi bulunamadı.")?,
            id,
            query: sig.query.ok_or(INVALID)?,
        })
    })();
    if queued && result.is_err() && !matches!(call(s, DEQUEUE, Some("{}")), Ok((200..=299, _))) {
        return Err("Sıradan çıkış doğrulanamadı. Boosteroid hesabını kontrol et.");
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_other_games_and_ended() {
        let mut signal = Signal::default();
        signal.read(&json::parse(r#"{"data":[{"appId":4,"sessionId":"wrong"},{"appId":8,"status":"ENDED","sid":"old"},{"appId":8,"sessionId":"waiting","status":"EN"}]}"#).unwrap(),8,false,8);
        assert!(signal.sid.is_none() && signal.waiting);
        signal.read(&json::parse(r#"{"data":{"appId":"8","sid":"new","gateways":[{"address":"wss://edge.boosteroid.com:443/"}],"queryString":"?sessionId=new&signature=x"}}"#).unwrap(),8,false,8);
        assert_eq!(signal.sid.as_deref(), Some("new"));
        assert_eq!(signal.host.as_deref(), Some("edge.boosteroid.com:443"));
        assert_eq!(signal.query.as_deref(), Some("sessionId=new&signature=x"));
    }
    #[test]
    fn untrusted_gateways_and_mismatched_details() {
        for s in [
            "evilboosteroid.com",
            "127.0.0.1",
            "a.boosteroid.com@other.net",
            "a.boosteroid.com:443@other.net",
        ] {
            assert!(gateway(&s.into(), 4).is_none())
        }
        let mut sig = Signal {
            sid: Some("one".into()),
            ..Default::default()
        };
        sig.read(
            &json::object! {"query":"?sessionId=two&token=secret"},
            3,
            true,
            8,
        );
        assert!(sig.query.is_none());
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;
    fn user() -> Session {
        Session::parse(r#"{"access_token":"unit"}"#, None).unwrap()
    }
    #[test]
    fn enqueue_start_and_details() {
        let mut requests = vec![];
        let ticket=workflow(&mut user(),23,None,&AtomicBool::new(false),&|_|{},|_,path,body|{
            requests.push(path.to_owned());
            match path{
                LIVE=>Ok((200,json::object!{"appId":1,"sessionId":"other"})),
                ACTIVE=>Ok((200,json::array![])),
                ENQUEUE=>{assert_eq!(json::parse(body.unwrap()).unwrap()["appId"],23);Ok((200,json::object!{"data":{"sessionToken":"one-time"}}))},
                START=>{let b=json::parse(body.unwrap()).unwrap();assert_eq!(b["appId"],23);assert_eq!(b["sessionToken"],"one-time");Ok((200,json::object!{"data":{"sessionId":"sid","status":"STARTING","url":"https://cloud.boosteroid.com/stream?sessionId=sid"}}))},
                "/api/v1/streaming/session/details?sessionId=sid"=>{assert_eq!(body,Some("null"));Ok((200,json::object!{"data":{"sessionQuery":"?sessionId=sid&signature=abc","gateways":[{"gw":"node.boosteroid.com"}]}}))},
                _=>panic!("unexpected request")
            }
        },|_|None).unwrap();
        assert_eq!(requests.len(), 5);
        assert_eq!(ticket.host, "node.boosteroid.com");
        assert_eq!(ticket.id, "sid");
    }
    #[test]
    fn cancel_queued_only_once() {
        let stop = AtomicBool::new(false);
        let mut dequeues = 0;
        let r = workflow(
            &mut user(),
            77,
            None,
            &stop,
            &|_| {},
            |_, path, body| match path {
                LIVE | ACTIVE => Ok((404, JsonValue::Null)),
                ENQUEUE => {
                    stop.store(true, Ordering::Release);
                    Ok((200, json::object! {"state":"EN"}))
                }
                DEQUEUE => {
                    dequeues += 1;
                    assert_eq!(body, Some("{}"));
                    Ok((204, JsonValue::Null))
                }
                _ => panic!("unexpected start"),
            },
            |_| None,
        );
        assert_eq!(r.err(), Some(CANCEL));
        assert_eq!(dequeues, 1);
    }
    #[test]
    fn finds_nested_active_before_queue() {
        let ticket=workflow(&mut user(),23,None,&AtomicBool::new(false),&|_|{},|_,path,_|match path{
            LIVE=>Ok((404,JsonValue::Null)),
            ACTIVE=>Ok((200,json::object!{"data":[{"application":{"id":23},"session_id":"active","status":"LIVE"}]})),
            "/api/v1/streaming/session/details?sessionId=active"=>Ok((200,json::object!{"queryString":"?sessionId=active&sig=current","gateway":"edge.boosteroid.com"})),
            _=>panic!("unexpected request {path}")
        },|_|panic!("unexpected queue")).unwrap();
        assert_eq!(ticket.id, "active");
    }
    #[test]
    fn reopen_rechecks_saved_id_and_uses_fresh_query() {
        let ticket=workflow(&mut user(),23,Some("saved"),&AtomicBool::new(false),&|_|{},|_,path,_|match path{
            LIVE|ACTIVE=>Ok((204,JsonValue::Null)),
            "/api/v1/streaming/session/details?sessionId=saved"=>Ok((200,json::object!{"data":{"appId":23,"queryString":"?sessionId=saved&sig=current","gateway":"edge.boosteroid.com"}})),
            _=>panic!("unexpected request {path}")
        },|_|panic!("unexpected queue")).unwrap();
        assert_eq!(ticket.id, "saved");
        assert_eq!(ticket.query, "sessionId=saved&sig=current");
    }
    #[test]
    fn expired_bookmark_does_not_reuse_ended_game() {
        let ticket=workflow(&mut user(),23,Some("expired"),&AtomicBool::new(false),&|_|{},|_,path,_|match path{
            LIVE=>Ok((403,JsonValue::Null)),
            ACTIVE=>Ok((200,json::array![])),
            "/api/v1/streaming/session/details?sessionId=expired"=>Ok((200,json::object!{"status":"ENDED","sessionId":"expired","queryString":"?sessionId=expired&sig=x"})),
            ENQUEUE=>Ok((200,json::object!{"sessionId":"fresh","queryString":"?sessionId=fresh&sig=y","gateway":"edge.boosteroid.com"})),
            _=>panic!("unexpected request {path}")
        },|_|None).unwrap();
        assert_eq!(ticket.id, "fresh");
    }
    #[test]
    fn end_checks_the_same_id_and_waits_for_confirmation() {
        let mut stops = 0;
        let mut reads = 0;
        finish_with(
            42,
            "playing",
            |path, body| match path {
                ACTIVE => {
                    reads += 1;
                    if reads == 1 {
                        Ok((200, json::array![]))
                    } else if reads == 2 {
                        Ok((200, json::object! {"appId":42,"sessionId":"playing"}))
                    } else {
                        Ok((204, JsonValue::Null))
                    }
                }
                LIVE if reads == 1 => Ok((200, json::object! {"appId":42,"sessionId":"playing"})),
                LIVE => Ok((404, JsonValue::Null)),
                END_SESSION => {
                    stops += 1;
                    assert_eq!(json::parse(body.unwrap()).unwrap()["sessionId"], "playing");
                    Ok((202, JsonValue::Null))
                }
                _ => panic!("unexpected {path}"),
            },
            || {},
        )
        .unwrap();
        assert_eq!((stops, reads), (1, 3));
    }
    #[test]
    fn end_never_targets_another_session() {
        finish_with(
            42,
            "old",
            |path, _| match path {
                ACTIVE => Ok((200, json::object! {"appId":42,"sessionId":"replacement"})),
                "/api/v1/streaming/session/details?sessionId=old" => Ok((410, JsonValue::Null)),
                _ => panic!("unexpected {path}"),
            },
            || {},
        )
        .unwrap();
    }
    #[test]
    fn end_does_not_report_success_for_a_running_game() {
        let result = finish_with(
            42,
            "live",
            |path, _| match path {
                ACTIVE => Ok((200, json::object! {"appId":42,"sid":"live"})),
                END_SESSION => Ok((200, JsonValue::Null)),
                _ => panic!("unexpected {path}"),
            },
            || {},
        );
        assert_eq!(result, Err(UNCONFIRMED));
    }
    #[test]
    fn resume_same_game_without_second_allocation() {
        let ticket=workflow(&mut user(),23,None,&AtomicBool::new(false),&|_|{},|_,path,_|match path{
            LIVE=>Ok((200,json::object!{"data":{"appId":23,"sid":"same","status":"LIVE"}})),
            "/api/v1/streaming/session/details?sessionId=same"=>Ok((200,json::object!{"data":{"queryString":"?sessionId=same&sig=x","gateway":"edge.boosteroid.com"}})),
            _=>panic!("duplicate allocation")
        },|_|panic!("unexpected queue")).unwrap();
        assert_eq!(ticket.id, "same");
    }
}
