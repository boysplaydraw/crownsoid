use super::*;
use crate::{
    account::{
        launch::{escape, Ticket},
        uuid,
    },
    net::{http, Socket},
    playback::{Event, Link},
};
use json::{object, JsonValue};
use std::{
    collections::HashSet,
    sync::mpsc::TryRecvError,
    thread,
    time::{Duration, Instant},
};
const SIGNAL: &str = "WebRTC bağlantı bilgisi alınamadı.";
const LOST: &str = "Yayın bağlantısı kesildi.";
const STOP: &str = "Yayın kapatıldı.";
fn parse(s: &str) -> Result<JsonValue> {
    json::parse(s).map_err(|_| SIGNAL)
}
struct Gateway {
    host: String,
    id: String,
    peer: String,
}
impl Gateway {
    fn call(&self, action: &str, body: Option<JsonValue>) -> Result<JsonValue> {
        let peer = if matches!(action, "getParams" | "getIceServers") {
            String::new()
        } else {
            format!("peerid={}&", self.peer)
        };
        let path = format!("/webrtc/api/{action}?{peer}sessionId={}", escape(&self.id));
        let body = body.map(json::stringify);
        let (status, text) = http(&self.host, &path, "", body.as_deref())?;
        if !(200..300).contains(&status) {
            return Err(if action == "call" {
                "Yayın sunucusu WebRTC teklifini reddetti."
            } else {
                SIGNAL
            });
        }
        if text.is_empty() {
            return Ok(JsonValue::Null);
        }
        parse(&text)
    }
}
fn ice_servers(data: &JsonValue) -> Vec<CString> {
    let mut out = vec![];
    let Some(items) = [
        data,
        &data["data"],
        &data["iceServers"],
        &data["data"]["iceServers"],
    ]
    .into_iter()
    .find(|v| v.is_array()) else {
        return out;
    };
    for item in items.members().take(12) {
        let urls = &item["urls"];
        for url in urls
            .as_str()
            .into_iter()
            .chain(urls.members().filter_map(JsonValue::as_str))
            .take(4)
        {
            let Some((kind, server)) = url.trim().split_once(':') else {
                continue;
            };
            let kind = kind.to_ascii_lowercase();
            if !matches!(kind.as_str(), "turn" | "turns" | "stun" | "stuns") {
                continue;
            }
            let server = server.trim_start_matches('/');
            let server = match server.split_once('?') {
                Some((head, q)) => format!("{}?{q}", head.trim_end_matches('/')),
                None => server.trim_end_matches('/').to_owned(),
            };
            let mut auth = String::new();
            if let (Some(u), Some(p)) = (item["username"].as_str(), item["credential"].as_str()) {
                auth = format!("{}:{}@", escape(u), escape(p))
            }
            if let Ok(s) = CString::new(format!("{kind}:{auth}{server}")) {
                out.push(s)
            }
        }
    }
    out
}
const GOOGLE_STUN: [&str; 2] = [
    "stun:stun.l.google.com:19302",
    "stun:stun2.l.google.com:19302",
];
fn append_google_stun(ice: &mut Vec<CString>) {
    for server in GOOGLE_STUN {
        let present = ice.iter().any(|existing| {
            existing
                .to_str()
                .is_ok_and(|s| s.eq_ignore_ascii_case(server))
        });
        if !present {
            ice.push(CString::new(server).unwrap());
        }
    }
}
fn merge_ice_servers(sources: &[&JsonValue]) -> Vec<CString> {
    let mut out = vec![];
    for source in sources {
        for server in ice_servers(source) {
            let Ok(text) = server.to_str() else { continue };
            let dup = out.iter().any(|existing: &CString| {
                existing.to_str().is_ok_and(|s| s.eq_ignore_ascii_case(text))
            });
            if !dup {
                out.push(server);
            }
        }
    }
    append_google_stun(&mut out);
    out
}
fn answer(s: &JsonValue) -> Result<CString> {
    let v = [s, &s["answer"], &s["data"], &s["data"]["answer"]]
        .into_iter()
        .find(|x| x["type"] == "answer")
        .ok_or(SIGNAL)?;
    let text = v["sdp"]
        .as_str()
        .filter(|s| s.starts_with("v=0") && s.contains("a=fingerprint:") && s.contains("m=video "))
        .ok_or(SIGNAL)?;
    CString::new(text).map_err(|_| SIGNAL)
}
fn candidates(sdp: &str) -> Vec<JsonValue> {
    let mut result = vec![];
    for (index, media) in sdp.split("\nm=").skip(1).enumerate() {
        let Some(mid) = media.lines().find_map(|l| l.strip_prefix("a=mid:")) else {
            continue;
        };
        for line in media.lines().filter(|l| l.starts_with("a=candidate:")) {
            result.push(object! {"candidate":&line[2..],"sdpMid":mid,"sdpMLineIndex":index});
        }
    }
    result
}
impl Peer {
    fn local(&self) -> Result<String> {
        let mut buf = vec![0; 65536];
        let n = unsafe { (self.api.local)(self.id, buf.as_mut_ptr().cast(), buf.len() as i32) };
        if n <= 0 || n as usize > buf.len() {
            return Err(SIGNAL);
        }
        buf.truncate(n as usize);
        if buf.last() == Some(&0) {
            buf.pop();
        }
        String::from_utf8(buf).map_err(|_| SIGNAL)
    }
    fn remote_ice(&self, payload: &JsonValue, seen: &mut HashSet<String>) {
        let list = if payload["data"].is_array() {
            &payload["data"]
        } else {
            payload
        };
        let single = if list["candidate"].is_object() {
            &list["candidate"]
        } else {
            list
        };
        for item in list.members().chain(std::iter::once(single)) {
            let Some(c) = item["candidate"].as_str() else {
                continue;
            };
            if !c.starts_with("candidate:")
                || c.len() > 4096
                || seen.len() >= 256
                || !seen.insert(c.into())
            {
                continue;
            }
            let mid = item["sdpMid"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| item["sdpMLineIndex"].as_u32().unwrap_or(0).to_string());
            if let (Ok(c), Ok(mid)) = (CString::new(c), CString::new(mid)) {
                unsafe {
                    (self.api.candidate)(self.id, c.as_ptr(), mid.as_ptr());
                }
            }
        }
    }
    fn read<'a>(&self, track: i32, buf: &'a mut [u8]) -> Option<&'a [u8]> {
        let mut n = buf.len() as i32;
        let got = unsafe { (self.api.read)(track, buf.as_mut_ptr().cast(), &mut n) };
        if got < 0 || n < 12 {
            return None;
        }
        buf.get(..n as usize)
    }
    fn input(&self, ws: &Socket, mut data: JsonValue, id: u32) -> Result<()> {
        data["id_cmd"] = id.into();
        if let Some(dc) = self.control {
            if unsafe { (self.api.is_open)(dc) } {
                data["from_udp"] = true.into();
                let s = CString::new(data.dump()).map_err(|_| LOST)?;
                unsafe {
                    (self.api.send)(dc, s.as_ptr(), -1);
                }
            }
        }
        data["from_udp"] = false.into();
        ws.send(&data.dump())
    }
}
const KB_LANG_CODES: [&str; 3] = ["en", "tr", "de"];
const KB_LANG_WIN: [u32; 3] = [1033, 1055, 1031];
fn control_path(query: &str, prefs: [usize; 4], codec: &str, kb_lang: usize) -> String {
    let (w, h) = [(1920, 1080), (2560, 1440), (3840, 2160), (1280, 720)][prefs[0]];
    let fps = [60, 90, 120, 30][prefs[1]];
    let lang = KB_LANG_CODES[kb_lang.min(KB_LANG_CODES.len() - 1)];
    let extra = match codec {
        "av1" => "&codec=av1",
        "h265" => "&codec=h265",
        _ => "",
    };
    format!("/?{query}&x={w}&y={h}&lang={lang}&refreshRate={fps}&rtcEngine=webrtc&clientType=web&devType=desktop&os=win&rtcAudio=pcm{extra}")
}
fn control(ws: &Socket, msg: &JsonValue, link: &Link, codec: &str) -> Result<bool> {
    let fps = [60, 90, 120, 30][link.prefs[1]];
    match (msg["type"].as_str(), msg["action"].as_str()) {
        (Some("stream"), Some("getstatus")) => {
            let mut params = object! {"type":"web","ver":"crownsoid","gpu":"unknown","proto":1,
            "framerate_max":fps,"bitrate_max":u32::from(link.mbps)*1000000,
            "hdr":link.hdr,"cursor_zip":false,"filler":false,"beta":0,"rtcEngine":"webrtc","rtcAudio":"pcm","network_type":"unknown"};
            if !codec.is_empty() {
                params["codec"] = codec.into()
            }
            let code = KB_LANG_WIN[link.kb_lang.min(KB_LANG_WIN.len() - 1)];
            ws.send(&object! {"type":"keyboard","action":"language","code":code}.dump())?;
            ws.send(
                &object! {"type":"stream","action":"status","value":"ok","params":params}.dump(),
            )?;
            ws.send(&object! {"type":"stream","action":"refreshRate","value":fps}.dump())?;
        }
        (Some("settings"), Some("webrtc")) => return Ok(true),
        (Some("controller"), Some("connected")) => {
            if let Some(id) = msg["id"].as_u32() {
                let _ = link.events.send(Event::Pad(id));
            }
        }
        (Some("cursor"), _) => {
            if let Some(visible) = msg["isVisible"].as_bool() {
                let _ = link.events.send(Event::Cursor(visible));
            }
        }
        _ => (),
    }
    Ok(false)
}
fn setup(gw: &Gateway, link: &Link, codec: &str) -> Result<Peer> {
    let params = gw.call("getParams", None).unwrap_or(JsonValue::Null);
    let ice_json = gw.call("getIceServers", None).unwrap_or(JsonValue::Null);
    let ice = merge_ice_servers(&[&params, &ice_json]);
    let mut prefs = link.prefs;
    let reported = params["codec"]
        .as_str()
        .or_else(|| params["data"]["codec"].as_str())
        .unwrap_or("");
    prefs[2] = match codec {
        _ if reported.eq_ignore_ascii_case("H264") => 1,
        "av1" => 4,
        "h265" => 5,
        _ => 1,
    };
    if link.stopped() {
        return Err(STOP);
    }
    let mut peer = Peer::with_ice(&ice)?;
    peer.add_track("m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:0\r\na=recvonly\r\na=rtcp-mux\r\na=rtpmap:111 opus/48000/2\r\na=fmtp:111 minptime=10;useinbandfec=1;stereo=1;maxaveragebitrate=128000\r\n")?;
    peer.add_track(&video(prefs, link.mbps)?)?;
    peer.describe()?;
    if unsafe { (peer.api.set_local)(peer.id, c"offer".as_ptr()) } < 0 {
        return Err(SIGNAL);
    }
    let started = Instant::now();
    let local = loop {
        if link.stopped() {
            return Err(STOP);
        }
        if let Ok(desc) = peer.local() {
            if desc.contains("a=end-of-candidates")
                || started.elapsed() > Duration::from_millis(1100)
            {
                break desc;
            }
        }
        if started.elapsed() > Duration::from_secs(6) {
            return Err(SIGNAL);
        }
        thread::sleep(Duration::from_millis(20));
    };
    let remote = answer(&gw.call("call", Some(object! {"type":"offer","sdp":local.as_str()}))?)?;
    if unsafe { (peer.api.remote)(peer.id, remote.as_ptr(), c"answer".as_ptr()) } < 0 {
        return Err("WebRTC yanıtı uygulanamadı.");
    }
    let mut sent = HashSet::new();
    let mut seen = HashSet::new();
    let started = Instant::now();
    while !unsafe {
        (peer.api.is_open)(peer.tracks[1]) || peer.control.is_some_and(|dc| (peer.api.is_open)(dc))
    } {
        if link.stopped() {
            return Err(STOP);
        }
        if started.elapsed() > Duration::from_secs(25) {
            return Err("WebRTC bağlantısı zaman aşımına uğradı.");
        }
        if let Ok(desc) = peer.local() {
            for c in candidates(&desc) {
                if sent.insert(c.dump()) {
                    let _ = gw.call("addIceCandidate", Some(c));
                }
                if link.stopped() {
                    return Err(STOP);
                }
            }
        }
        if let Ok(v) = gw.call("getIceCandidate", None) {
            peer.remote_ice(&v, &mut seen)
        }
        thread::sleep(Duration::from_millis(350));
    }
    Ok(peer)
}

pub(crate) fn check() -> Result<()> {
    offer([0, 0, 1, 0], 25)?;
    avcodec::check(1)?;
    avcodec::Decoder::open(0)?;
    Ok(())
}
pub(crate) fn run(link: &Link, ticket: Ticket) -> Result<()> {
    let mut requested = match link.prefs[2] {
        2 if avcodec::check(2).is_ok() => "h265",
        3 if avcodec::check(3).is_ok() => "av1",
        _ => "",
    };
    link.note("Yayın kontrol kanalına bağlanılıyor...");
    let mut gw = Gateway {
        host: ticket.host.split(':').next().ok_or(SIGNAL)?.into(),
        id: ticket.id,
        peer: uuid()?,
    };
    let ws = match Socket::connect(
        &ticket.host,
        &control_path(&ticket.query, link.prefs, requested, link.kb_lang),
    ) {
        Err(_) if !requested.is_empty() && !link.stopped() => {
            requested = "";
            link.note("Yayın bağlantısı H.264 ile tekrar deneniyor...");
            Socket::connect(
                &ticket.host,
                &control_path(&ticket.query, link.prefs, requested, link.kb_lang),
            )?
        }
        other => other?,
    };
    let since = Instant::now();
    loop {
        if link.stopped() {
            return Ok(());
        }
        if since.elapsed() > Duration::from_secs(50) {
            return Err("Sunucudan WebRTC ayarları gelmedi.");
        }
        match ws.messages.recv_timeout(Duration::from_millis(100)) {
            Ok((_, s)) => {
                if let Ok(m) = parse(&s) {
                    if control(&ws, &m, link, requested)? {
                        break;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(LOST),
            _ => (),
        }
    }
    link.note("WebRTC görüntü ve ses kanalları kuruluyor...");
    let peer = match setup(&gw, link, requested) {
        Err("Yayın sunucusu WebRTC teklifini reddetti.")
            if !requested.is_empty() && !link.stopped() =>
        {
            link.note("Sunucu tercih edilen codec'i kabul etmedi. H.264 deneniyor...");
            requested = "";
            gw.peer = uuid()?;
            setup(&gw, link, requested)?
        }
        result => result?,
    };
    ws.send(r#"{"type":"settings","action":"ready"}"#)?;
    ws.send(r#"{"type":"stream","action":"page","is_visible":true}"#)?;
    peer.input(&ws, object! {"type":"keyboard","action":"connected"}, 0)?;
    peer.input(&ws,object!{"type":"mouse","action":"connected","LeftBtnState":false,"MiddleBtnState":false,"RightBtnState":false},1)?;
    ws.send(r#"{"type":"cursor","action":"missed"}"#)?;
    link.note("İlk görüntü bekleniyor...");
    let mut cmd = 2u32;
    // Keep decoding and pixel conversion off the network/input loop.
    let (jobs, frames) = std::sync::mpsc::sync_channel::<(usize, Vec<u8>)>(2);
    let (reports, decoded) = std::sync::mpsc::channel();
    let picture = link.picture.clone();
    let preference = link.prefs[3];
    thread::spawn(move || {
        let mut codec: Option<(usize, avcodec::Decoder)> = None;
        let mut failures = 0;
        let mut backend = preference;
        for (index, data) in frames {
            if codec.as_ref().is_none_or(|(i, _)| *i != index) {
                let Ok(d) = avcodec::Decoder::preferred(index, backend) else {
                    break;
                };
                codec = Some((index, d));
                failures = 0;
            }
            let decoder = &mut codec.as_mut().unwrap().1;
            let report = match decoder.video(&data, index) {
                Ok(Some(frame)) => {
                    failures = 0;
                    let (total, decode) = (frame.ms, frame.decode_ms);
                    let Ok(mut slot) = picture.lock() else { break };
                    Some((total, decode, slot.replace(frame).is_some()))
                }
                Ok(None) => continue,
                Err(_) => {
                    failures += 1;
                    if decoder.gpu && failures >= 3 {
                        backend = 2;
                        codec = None;
                    }
                    None
                }
            };
            if reports.send(report).is_err() {
                break;
            }
        }
    });
    let mut opus = avcodec::Decoder::open(0)?;
    let mut video = rtp::Video::default();
    let mut packet = vec![0; 65536];
    let mut last_frame = Instant::now();
    let mut key = Instant::now() - Duration::from_secs(3);
    let mut meter = crate::stats::Meter::new(Instant::now());
    while !link.stopped() {
        for _ in 0..32 {
            match ws.messages.try_recv() {
                Ok((arrival, s)) => {
                    if let Ok(m) = parse(&s) {
                        meter.echo(&m, arrival);
                        control(&ws, &m, link, requested)?;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(LOST),
            }
        }
        for mut input in link.input.try_iter().take(128) {
            meter.input(&mut input);
            peer.input(&ws, input, cmd)?;
            cmd = cmd.wrapping_add(1);
        }
        for _ in 0..12 {
            let Some(p) = peer.read(peer.tracks[0], &mut packet) else {
                break;
            };
            if p[1] & 127 == 111 {
                if let Ok(data) = rtp::payload(p).and_then(|v| opus.audio(v)) {
                    if !data.is_empty() {
                        let _ = link.audio.try_send(data);
                    }
                }
            }
        }
        let mut need_key = false;
        for report in decoded.try_iter() {
            if let Some((total, decode, old)) = report {
                meter.decoded(total, decode, old);
                last_frame = Instant::now();
            } else {
                need_key = true;
            }
        }
        let mut busy = false;
        for _ in 0..96 {
            let Some(p) = peer.read(peer.tracks[1], &mut packet) else {
                break;
            };
            let index = match p[1] & 127 {
                96 => 1,
                98 => 2,
                100 => 3,
                _ => continue,
            };
            busy = true;
            meter.packet(p);
            match video.push(p) {
                Ok(Some(data)) => {
                    meter.received();
                    match jobs.try_send((index, data)) {
                        Ok(()) => {}
                        Err(std::sync::mpsc::TrySendError::Full(_)) => need_key = true,
                        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                            return Err("Görüntü çözücüsü durdu.")
                        }
                    }
                }
                Ok(None) => continue,
                Err(_) => need_key = true,
            }
        }
        if need_key && key.elapsed() > Duration::from_millis(450) {
            unsafe {
                (peer.api.request_key)(peer.tracks[1]);
            }
            key = Instant::now();
        }
        if last_frame.elapsed() > Duration::from_secs(20) {
            return Err("Sunucudan çözülebilir görüntü gelmedi.");
        }
        if last_frame.elapsed() > Duration::from_secs(1) && key.elapsed() > Duration::from_secs(1) {
            unsafe {
                (peer.api.request_key)(peer.tracks[1]);
            }
            key = Instant::now();
        }
        if let Some(report) = meter.report(Instant::now()) {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            ws.send(&object!{"type":"stream","action":"bitrate","realBitrate":report.bps,"framerateDecoded":report.fps,"framerateReceived":report.incoming,"lossPacket":report.lost_pct.unwrap_or(0.),"time":time}.dump())?;
            let _ = link.events.send(Event::Stats(report));
        }
        if !busy {
            thread::sleep(Duration::from_millis(1))
        }
    }
    if link.ending() {
        let _ = ws.send(r#"{"type":"settings","action":"terminating"}"#);
        let _ = gw.call("hangup", None);
    } else {
        let _ = ws.send(r#"{"type":"stream","action":"page","is_visible":false}"#);
    }
    Ok(())
}
#[test]
fn control_query_and_ice() {
    let s = control_path("sessionId=xyz&sig=aa", [2, 3, 3, 0], "av1", 1);
    assert!(control_path("sessionId=x", [0, 0, 2, 1], "h265", 0).ends_with("codec=h265"));
    assert!(s.starts_with("/?sessionId=xyz&sig=aa&x=3840&y=2160&lang=tr"));
    assert!(s.contains("refreshRate=30") && s.ends_with("codec=av1"));
    assert_eq!(
        candidates("v=0\r\nm=video 9\r\na=mid:0\r\na=candidate:1 x\r\n").len(),
        1
    );
    let parsed = ice_servers(&json::array![
        {"urls": "STUN://example.org:19302/"},
        {"urls": "TURN://example.org:3478/", "username": "u", "credential": "p"},
        {"urls": "TURNS://example.org:443/?transport=tcp", "username": "u", "credential": "p"}
    ]);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0].to_str().unwrap(), "stun:example.org:19302");
    assert_eq!(parsed[1].to_str().unwrap(), "turn:u:p@example.org:3478");
    assert_eq!(
        parsed[2].to_str().unwrap(),
        "turns:u:p@example.org:443?transport=tcp"
    );
    let params = json::object! {
        "iceServers": [{"urls": "TURN://relay.boosteroid.com:3478/", "username": "u", "credential": "p"}]
    };
    let extra = json::array![
        {"urls": "turn://relay.boosteroid.com:3478/", "username": "u", "credential": "p"},
        {"urls": "stun:stun.l.google.com:19302"}
    ];
    let merged: Vec<_> = merge_ice_servers(&[&params, &extra])
        .into_iter()
        .map(|s| s.into_string().unwrap())
        .collect();
    assert_eq!(
        merged,
        vec![
            "turn:u:p@relay.boosteroid.com:3478",
            "stun:stun.l.google.com:19302",
            "stun:stun2.l.google.com:19302"
        ]
    );
    assert!(answer(&object! {"type":"offer","sdp":"wrong"}).is_err());
}

#[test]
#[ignore = "requires native Windows RTC with local ICE"]
fn local_signaling() {
    let mut peer = Peer::new().unwrap();
    peer.add_track("m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:0\r\na=recvonly\r\na=rtcp-mux\r\na=rtpmap:111 opus/48000/2\r\n").unwrap();
    peer.add_track(&video([0, 0, 1, 0], 25).unwrap()).unwrap();
    peer.describe().unwrap();
    let rc = unsafe { (peer.api.set_local)(peer.id, c"offer".as_ptr()) };
    assert!(rc >= 0, "setLocalDescription code {rc}");
    let mut desc = String::new();
    for _ in 0..50 {
        if let Ok(text) = peer.local() {
            desc = text;
            if desc.contains("a=end-of-candidates") {
                break;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        desc.contains("m=video ")
            && desc.contains("m=audio ")
            && desc.contains("webrtc-datachannel")
    );
    assert!(!candidates(&desc).is_empty(), "no local ICE candidate");
}

#[test]
#[ignore = "requires local UDP for a pair of native RTC peers"]
fn local_video_transfer() {
    let mut receiver = Peer::new().unwrap();
    let mut sender = Peer::new().unwrap();
    let desc = video([0, 0, 1, 0], 25).unwrap();
    let audio="m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:0\r\na=recvonly\r\na=rtpmap:111 opus/48000/2\r\na=rtcp-mux\r\n";
    receiver.add_track(audio).unwrap();
    sender
        .add_track(&audio.replace("a=recvonly", "a=sendonly"))
        .unwrap();
    receiver.add_track(&desc).unwrap();
    sender
        .add_track(&(desc.replace("a=recvonly", "a=sendonly") + "a=ssrc:5678 cname:local\r\n"))
        .unwrap();
    receiver.describe().unwrap();
    fn gather(p: &Peer) -> CString {
        let mut local = String::new();
        for _ in 0..100 {
            if let Ok(sdp) = p.local() {
                local = sdp;
                if local.contains("a=end-of-candidates") {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(20))
        }
        assert!(!candidates(&local).is_empty());
        CString::new(local).unwrap()
    }
    unsafe {
        assert!((receiver.api.set_local)(receiver.id, c"offer".as_ptr()) >= 0);
        let offer = gather(&receiver);
        assert!((sender.api.remote)(sender.id, offer.as_ptr(), c"offer".as_ptr()) >= 0);
        let answer = gather(&sender);
        assert!((receiver.api.remote)(receiver.id, answer.as_ptr(), c"answer".as_ptr()) >= 0);
        let start = Instant::now();
        while !(sender.api.is_open)(sender.tracks[1]) || !(receiver.api.is_open)(receiver.tracks[1])
        {
            assert!(
                start.elapsed() < Duration::from_secs(6),
                "ICE/DTLS did not connect"
            );
            thread::sleep(Duration::from_millis(10))
        }
        let frame = include_bytes!("../assets/codec/blue.h264.rtp");
        let mut buf = vec![0; 65536];
        let mut decoder = avcodec::Decoder::open(1).unwrap();
        for i in 1..=50 {
            let mut packet = frame.to_vec();
            packet[3] = i;
            let rc = (sender.api.send)(
                sender.tracks[1],
                packet.as_ptr().cast(),
                packet.len() as i32,
            );
            assert!(rc >= 0);
            thread::sleep(Duration::from_millis(20));
            if let Some(bytes) = receiver.read(receiver.tracks[1], &mut buf) {
                let data = rtp::Video::default().push(bytes).unwrap().unwrap();
                let image = decoder.video(&data, 1).unwrap().unwrap();
                assert_eq!((image.w, image.h), (64, 64));
                assert!(image.pixels[2] > 240);
                return;
            }
        }
    }
    panic!("no decoded image")
}
