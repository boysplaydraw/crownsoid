use super::*;
use crate::{
    cloud::*,
    rtc::{
        self, build_offer, build_rtcp_pli, build_rtcp_rr, build_stun_request, build_stun_response,
        build_turn_allocate, build_turn_create_permission, build_turn_refresh, build_turn_send_ind,
        dtls_export_srtp, dtls_free, dtls_new, dtls_start, dtls_step, make_host_candidate,
        make_relay_candidate, make_srflx_candidate, opus_dec_close, opus_dec_frame, opus_dec_open,
        parse_answer, parse_ice_servers, parse_stun, parse_turn_data_ind, parse_turn_reply,
        parse_turn_servers, random_token, random_u32, random_u64, rtp_payload, tls_open,
        turn_long_term_key, H264Depacketizer, IceCandidate, SrtpContext, TurnServer, WsClient,
        STUN_BINDING_OK, STUN_BINDING_REQ, TURN_ALLOCATE_ERR, TURN_ALLOCATE_OK,
    },
};
use alloc::boxed::Box;
use core::ffi::{c_void, CStr};
use core::sync::atomic::{AtomicPtr, Ordering};

// One stream worker publishes rotations. Only the main thread touches PS4 SaveData.
static RENEWED: AtomicPtr<Session> = AtomicPtr::new(core::ptr::null_mut());
fn swap_renewal(next: *mut Session) -> Option<Box<Session>> {
    let old = RENEWED.swap(next, Ordering::AcqRel);
    // swap transfers sole ownership of the previously published Box to this caller.
    if old.is_null() { None } else { Some(unsafe { Box::from_raw(old) }) }
}
pub fn poll_renewal() -> Option<Box<Session>> {
    if RENEWED.load(Ordering::Acquire).is_null() { None } else { swap_renewal(core::ptr::null_mut()) }
}

const CACERT_PEM: &[u8] = include_bytes!("../target/ps4/cacert.pem");

type PResult<T> = Result<T, String>;

extern "C" {
    fn play_start(p: *mut Job, dec_mode: i32) -> i32;
    pub fn play_stop(end: i32);
    fn play_clear_stop();
    pub fn play_stopping() -> i32;
    fn play_poll() -> *mut Job;
    fn play_note(s: *const u8, n: i32);
    fn play_message(s: *mut u8) -> i32;
    fn media_hid_pop(kind: *mut i32, a: *mut i32, b: *mut i32, c: *mut i32) -> i32;
    fn media_set_stats(fps: i32, kbps: i32, loss_pct: i32);
    fn media_set_input_opts(deadzone: i32, rumble_on: i32);
    fn media_set_cursor(nx_milli: i32, ny_milli: i32);
    fn media_rumble(large_motor: i32, small_motor: i32);
    pub fn media_toast(s: *const u8, len: i32, duration_ms: i32);
    fn tls_last_error() -> i32;
    fn api_http_request(
        path: *const i8,
        auth: *const i8,
        extra: *const i8,
        body: *const i8,
        out_buf: *mut u8,
        out_cap: i32,
        out_len: *mut i32,
    ) -> i32;

    fn net_resolve(host: *const i8, out_ip_be: *mut u32) -> i32;
    fn net_tcp_connect(ip_be: u32, port: u16) -> i32;
    fn net_udp_open(out_local_ip_be: *mut u32, out_local_port: *mut u16) -> i32;
    fn net_udp_sendto(fd: i32, ip_be: u32, port: u16, buf: *const u8, len: i32) -> i32;
    fn net_udp_recvfrom_nb(
        fd: i32,
        buf: *mut u8,
        cap: i32,
        out_ip_be: *mut u32,
        out_port: *mut u16,
    ) -> i32;
    fn net_close(fd: i32);
    fn gw_http_request_timeout(
        host: *const i8,
        path: *const i8,
        body: *const i8,
        out_buf: *mut u8,
        out_cap: i32,
        out_len: *mut i32,
        timeout_ms: i32,
    ) -> i32;

    fn media_video_h264(annexb: *const u8, len: i32) -> i32;
    fn media_decoded_count() -> i32;
    fn media_need_pli() -> i32;
    fn media_audio(p: *const u8, n: i32);
    pub fn media_show(show_hud: i32) -> i32;
    pub fn media_input(mode: i32, key: i32, shift: i32);
    fn media_controls(out: *mut u8, pop_key: i32);
    fn media_paste(s: *const u8, len: i32);
    fn media_pop_paste(out: *mut u8, cap: i32) -> i32;
    fn media_blit_last_frame() -> i32;
    fn media_redraw_stream(show_hud: i32);
}

const CANCEL: &str = "Yayından ayrıldın. Oyun sunucuda açıksa devam edebilirsin.";
const LOST: &str = "Yayın bağlantısı kesildi.";
const NET: &str = "Boosteroid bağlantısı kurulamadı.";
const END_ERR: &str = "Oturumun kapandığı doğrulanamadı. Yeni oyun başlatılmadı.";

fn fmt_api_err(label: &str, code: i32, v: &Value) -> String {
    let ec = num(v, &["error_code"]);
    let ec = if ec != 0 { ec } else { num(data(v), &["error_code"]) };
    if ec != 0 {
        format!("{label} (HTTP {code}, kod {ec})")
    } else {
        format!("{label} (HTTP {code})")
    }
}

fn check() -> PResult<()> {
    if unsafe { play_stopping() } != 0 { Err(CANCEL.into()) } else { Ok(()) }
}
fn wait(ms: u32) -> PResult<()> {
    for _ in 0..ms / 50 {
        check()?;
        unsafe { pause_ms(50) }
    }
    Ok(())
}
fn note(s: &str) {
    unsafe { play_note(s.as_ptr(), s.len() as i32) }
}
pub fn message() -> Option<String> {
    let mut b = [0u8; 512];
    let n = unsafe { play_message(b.as_mut_ptr()) };
    if n <= 0 { return None; }
    Some(String::from_utf8_lossy(&b[..n as usize]).into_owned())
}

fn escape_q(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn split_host_port(addr: &str) -> (&str, u16) {
    match addr.split_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().unwrap_or(443)),
        None => (addr, 443),
    }
}

fn resolve_host(host: &str) -> PResult<u32> {
    let c = CString::new(host).map_err(|_| String::from(NET))?;
    let mut ip = 0u32;
    if unsafe { net_resolve(c.as_ptr(), &mut ip) } < 0 || ip == 0 {
        Err("Yayın sunucusunun adresi çözülemedi.".into())
    } else {
        Ok(ip)
    }
}

struct TcpFd(i32);
impl Drop for TcpFd {
    fn drop(&mut self) {
        if self.0 >= 0 { unsafe { net_close(self.0); } }
    }
}

struct UdpFd(i32);
impl Drop for UdpFd {
    fn drop(&mut self) {
        if self.0 >= 0 { unsafe { net_close(self.0); } }
    }
}

struct DtlsGuard(*mut c_void);
impl Drop for DtlsGuard {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { dtls_free(self.0); } }
    }
}

struct OpusGuard(*mut c_void);
impl Drop for OpusGuard {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { opus_dec_close(self.0); } }
    }
}

struct WssConn {
    ws: WsClient,
    _tcp: TcpFd,
}

fn open_control_ws(host_addr: &str, path: &str) -> PResult<WssConn> {
    let (host, port) = split_host_port(host_addr);
    let ip = resolve_host(host)?;
    let fd = unsafe { net_tcp_connect(ip, port) };
    if fd < 0 {
        return Err("Yayın sunucusuna TCP bağlantısı kurulamadı.".into());
    }
    let tcp = TcpFd(fd);
    let host_c = CString::new(host).map_err(|_| String::from(LOST))?;
    let tls = unsafe { tls_open(tcp.0, host_c.as_ptr(), CACERT_PEM.as_ptr(), CACERT_PEM.len()) };
    if tls.is_null() {
        let err = unsafe { tls_last_error() };
        return Err(format!("Yayın sunucusu TLS doğrulaması başarısız (0x{:x}). Konsol saatini kontrol et.", (-err) as u32));
    }
    let host_header = if port == 443 { host.into() } else { format!("{host}:{port}") };
    let ws = WsClient::handshake(
        tls,
        &host_header,
        path,
        |ms| unsafe { pause_ms(ms) },
        now,
    ).map_err(|e| {
        if e.contains("HTTP 429") { API_LIMIT.start(now()); }
        e
    })?;
    Ok(WssConn { ws, _tcp: tcp })
}

fn gw_call_timeout(
    host_addr: &str,
    action: &str,
    peer: &str,
    sid: &str,
    body: Option<&str>,
    timeout_ms: i32,
) -> PResult<Value> {
    if API_LIMIT.active(now()) { return Err(LIMITED.into()); }
    let (host, _) = split_host_port(host_addr);
    let peer_q = if matches!(action, "getParams" | "getIceServers") {
        String::new()
    } else {
        format!("peerid={}&", escape_q(peer))
    };
    let path = format!("/webrtc/api/{action}?{peer_q}sessionId={}", escape_q(sid));
    let host_c = CString::new(host).map_err(|_| String::from(LOST))?;
    let path_c = CString::new(path).map_err(|_| String::from(LOST))?;
    let body_c = CString::new(body.unwrap_or("")).map_err(|_| String::from(LOST))?;
    let mut buf = vec![0u8; 65536];
    let mut got = 0i32;
    let code = unsafe {
        gw_http_request_timeout(
            host_c.as_ptr(),
            path_c.as_ptr(),
            body_c.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            &mut got,
            timeout_ms,
        )
    };
    if code <= 0 {
        return Err(format!("[5/5] Ağ geçidi bağlantı hatası ({action}, kod {code})."));
    }
    if code == 429 { API_LIMIT.start(now()); }
    if !(200..300).contains(&code) {
        return Err(format!("[5/5] Ağ geçidi isteği başarısız ({action}, HTTP {code})."));
    }
    if got <= 0 || action == "addIceCandidate" {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&buf[..got as usize]).map_err(|_| String::from("WebRTC yanıtı okunamadı."))
}

fn gw_call(host_addr: &str, action: &str, peer: &str, sid: &str, body: Option<&str>) -> PResult<Value> {
    gw_call_timeout(host_addr, action, peer, sid, body, 10_000)
}

fn optional_gateway(result: PResult<Value>) -> PResult<Value> {
    match result {
        Err(e) if !["HTTP 401", "HTTP 403", "HTTP 429"].iter().any(|code| e.contains(code)) => Ok(Value::Null),
        other => other,
    }
}

fn control_path(query: &str, w: u32, h: u32, fps: u32, kb_lang: u8) -> String {
    let lang = kb_lang_code(kb_lang);
    format!(
        "/?{query}&x={w}&y={h}&lang={lang}&refreshRate={fps}\
         &rtcEngine=webrtc&clientType=web&devType=desktop&os=win&rtcAudio=pcm"
    )
}

fn send_status(ws: &WsClient, fps: u32, mbps: u32, kb_lang: u8) -> PResult<()> {
    let code = kb_lang_win(kb_lang);
    ws.send_text(&json!({"type":"keyboard","action":"language","code":code}).to_string()).map_err(String::from)?;
    let params = json!({
        "type": "stream",
        "action": "status",
        "value": "ok",
        "params": {
            "type": "web",
            "ver": "crownsoid",
            "gpu": "unknown",
            "proto": 1,
            "framerate_max": fps,
            "bitrate_max": mbps * 1_000_000,
            "hdr": false,
            "cursor_zip": false,
            "filler": false,
            "beta": 0,
            "rtcEngine": "webrtc",
            "rtcAudio": "pcm",
            "network_type": "unknown"
        }
    });
    ws.send_text(&params.to_string()).map_err(String::from)?;
    ws.send_text(&json!({"type": "stream", "action": "refreshRate", "value": fps}).to_string()).map_err(String::from)?;
    Ok(())
}

fn pump_setup(ws: &mut WsClient, fps: u32, mbps: u32, kb_lang: u8) -> PResult<()> {
    for _ in 0..8 {
        let Some(text) = ws.poll_text()? else { break };
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if v["type"] == "stream" && v["action"] == "getstatus" {
                send_status(ws, fps, mbps, kb_lang)?;
            }
        }
    }
    Ok(())
}

fn send_cmd(ws: &WsClient, mut val: Value, cmd: &mut u32) -> PResult<()> {
    if let Some(obj) = val.as_object_mut() {
        obj.insert("id_cmd".into(), json!(*cmd));
        obj.insert("from_udp".into(), json!(false));
    }
    *cmd = cmd.wrapping_add(1);
    ws.send_text(&val.to_string()).map_err(String::from)
}

struct Controls {
    pad: Option<u32>,
    last: [u8; 13],
    reset: bool,
    x: f32,
    y: f32,
    visible: bool,
    w: f32,
    h: f32,
    last_move: u32,
    last_wheel: u32,
    pending_key: Option<(u8, bool, u32)>,
    last_key_up: u32,
}

impl Controls {
    fn new(w: u32, h: u32) -> Self {
        Self {
            pad: None, last: [0; 13], reset: false, x: 0.5, y: 0.5, visible: true,
            w: w as f32, h: h as f32, last_move: 0, last_wheel: 0,
            pending_key: None, last_key_up: 0,
        }
    }
    fn ready_for_key(&self) -> bool {
        self.pending_key.is_none() && elapsed(self.last_key_up) >= 20
    }
    fn update(&mut self, p: [u8; 13], ws: &WsClient, cmd: &mut u32) -> PResult<()> {
        if let Some((vk, sh, t0)) = self.pending_key {
            if elapsed(t0) >= 40 {
                send_cmd(ws, json!({"type":"keyboard","action":"button","code":vk,"isPressed":false}), cmd)?;
                if sh {
                    send_cmd(ws, json!({"type":"keyboard","action":"button","code":160,"isPressed":false}), cmd)?;
                }
                self.pending_key = None;
                self.last_key_up = now();
            }
        }
        if let Some(id) = self.pad {
            let now_b = u16::from_le_bytes([p[1], p[2]]);
            let prev_b = u16::from_le_bytes([self.last[1], self.last[2]]);
            for i in 0..10 {
                if self.reset || (now_b ^ prev_b) & (1 << i) != 0 {
                    send_cmd(
                        ws,
                        json!({"type":"controller","action":"button","id":id,"button":i,"value":(now_b >> i) & 1}),
                        cmd,
                    )?;
                }
            }
            if self.reset || self.last[3] != p[3] {
                send_cmd(
                    ws,
                    json!({"type":"controller","action":"pad","id":id,"hat":p[3]}),
                    cmd,
                )?;
            }
            for i in 0..6 {
                let a = if p[0] == 1 { p[4 + i] } else if i == 2 || i == 5 { 0 } else { 128 };
                let val = if a == 128 { 0 } else { (a as i32 * 257 - 32768).max(-32767) };
                if self.reset || self.last[4 + i] != a || self.last[0] != p[0] {
                    send_cmd(
                        ws,
                        json!({"type":"controller","action":"axes","id":id,"axes":i,"value":val}),
                        cmd,
                    )?;
                }
            }
            self.reset = false;
        }
        if p[0] == 2 && self.last[0] != 2 {
            unsafe { media_set_cursor((self.x * 1000.0) as i32, (self.y * 1000.0) as i32); }
            send_cmd(
                ws,
                json!({"type":"mouse","action":"move","X":self.x,"Y":self.y,"offsetX":0,"offsetY":0,"isVisible":true}),
                cmd,
            )?;
            self.last_move = now();
        } else if p[0] != 2 && self.last[0] == 2 {
            for i in 0..2 {
                if self.last[10] & (1 << i) != 0 {
                    send_cmd(
                        ws,
                        json!({"type":"mouse","action":"button","btn":i * 2,"isPressed":false}),
                        cmd,
                    )?;
                }
            }
            self.reset = true;
        }
        if p[0] == 2 {
            if elapsed(self.last_move) >= 16 {
                let dx = mouse_stick_delta(p[4]);
                let dy = mouse_stick_delta(p[5]);
                if dx != 0 || dy != 0 {
                    self.x = (self.x + dx as f32 / self.w.max(1.0)).clamp(0.0, 1.0);
                    self.y = (self.y + dy as f32 / self.h.max(1.0)).clamp(0.0, 1.0);
                    unsafe { media_set_cursor((self.x * 1000.0) as i32, (self.y * 1000.0) as i32); }
                    send_cmd(
                        ws,
                        json!({"type":"mouse","action":"move","X":self.x,"Y":self.y,"offsetX":dx,"offsetY":dy,"isVisible":true}),
                        cmd,
                    )?;
                    self.last_move = now();
                }
            }
            let dpad_up = (p[10] & 4) != 0;
            let dpad_dn = (p[10] & 8) != 0;
            let rs_up = p[8] < 84;
            let rs_dn = p[8] > 172;
            if (dpad_up || dpad_dn || rs_up || rs_dn) && elapsed(self.last_wheel) >= 100 {
                send_cmd(
                    ws,
                    json!({"type":"mouse","action":"move","X":self.x,"Y":self.y,"offsetX":0,"offsetY":0,"isVisible":true}),
                    cmd,
                )?;
                let delta_y = mouse_wheel_delta(dpad_up || rs_up);
                send_cmd(ws, json!({"type":"mouse","action":"wheel","deltaY":delta_y}), cmd)?;
                self.last_wheel = now();
            }
        }
        for i in 0..2 {
            if (self.last[10] ^ p[10]) & (1 << i) != 0 {
                if p[0] == 2 {
                    send_cmd(
                        ws,
                        json!({"type":"mouse","action":"move","X":self.x,"Y":self.y,"offsetX":0,"offsetY":0,"isVisible":true}),
                        cmd,
                    )?;
                }
                send_cmd(
                    ws,
                    json!({"type":"mouse","action":"button","btn":i * 2,"isPressed":p[10] & (1 << i) != 0}),
                    cmd,
                )?;
            }
        }
        if p[11] != 0 && self.pending_key.is_none() {
            if p[12] != 0 {
                send_cmd(ws, json!({"type":"keyboard","action":"button","code":160,"isPressed":true}), cmd)?;
            }
            send_cmd(ws, json!({"type":"keyboard","action":"button","code":p[11],"isPressed":true}), cmd)?;
            self.pending_key = Some((p[11], p[12] != 0, now()));
        }
        self.last = p;
        Ok(())
    }
}

fn gather_local_candidates(udp_fd: i32, local_ip_be: u32, local_port: u16, stun_servers: &[(String, u16)]) -> Vec<IceCandidate> {
    let mut cands = Vec::new();
    if local_ip_be != 0 && local_port > 0 {
        cands.push(make_host_candidate(local_ip_be, local_port));
    }
    let mut probes = Vec::new();
    for (host, port) in stun_servers.iter().take(4) {
        if let Ok(ip) = resolve_host(host) {
            let mut tx = [0u8; 12];
            unsafe { let _ = rtc::entropy_bytes(tx.as_mut_ptr(), 12); }
            let req = build_stun_request(tx, None, None, None, None, false);
            unsafe { net_udp_sendto(udp_fd, ip, *port, req.as_ptr(), req.len() as i32); }
            probes.push((tx,ip,*port));
        }
    }
    if probes.is_empty() {
        return cands;
    }
    let start = now();
    let mut buf = vec![0u8; 2048];
    let mut retried=false;
    while elapsed(start) < 1400 {
        if !retried && elapsed(start)>=500 {
            retried=true;
            for (tx,ip,port) in &probes {
                let req=build_stun_request(*tx,None,None,None,None,false);
                unsafe{net_udp_sendto(udp_fd,*ip,*port,req.as_ptr(),req.len() as i32);}
            }
        }
        if unsafe { play_stopping() } != 0 {
            break;
        }
        let mut sip = 0u32;
        let mut sport = 0u16;
        let n = unsafe { net_udp_recvfrom_nb(udp_fd, buf.as_mut_ptr(), buf.len() as i32, &mut sip, &mut sport) };
        if n > 0 {
            if let Some(pkt) = parse_stun(&buf[..n as usize]) {
                if pkt.msg_type == STUN_BINDING_OK && probes.contains(&(pkt.tx_id,sip,sport)) {
                    if let (Some(mip), Some(mport)) = (pkt.mapped_ip_be, pkt.mapped_port) {
                        if mip != 0 && mport > 0 && !cands.iter().any(|c| c.ip_be == mip && c.port == mport) {
                            cands.push(make_srflx_candidate(mip, mport, local_ip_be, local_port));
                            break;
                        }
                    }
                }
            }
        } else {
            unsafe { pause_ms(10); }
        }
    }
    cands
}

struct TurnAlloc {
    server_ip: u32,
    server_port: u16,
    relayed_ip: u32,
    relayed_port: u16,
    user: String,
    realm: String,
    nonce: String,
    key: [u8; 16],
    last_refresh: u32,
}

fn allocate_turn(udp_fd: i32, servers: &[TurnServer]) -> Option<TurnAlloc> {
    let mut buf = vec![0u8; 2048];
    for server in servers.iter().take(2) {
        if unsafe { play_stopping() } != 0 {
            return None;
        }
        let Ok(server_ip) = resolve_host(&server.host) else {
            continue;
        };
        let mut tx1 = [0u8; 12];
        unsafe { let _ = rtc::entropy_bytes(tx1.as_mut_ptr(), 12); }
        let req1 = build_turn_allocate(tx1, None);
        unsafe { net_udp_sendto(udp_fd, server_ip, server.port, req1.as_ptr(), req1.len() as i32); }

        let start = now();
        let mut challenge: Option<(String, String)> = None;
        let mut retried = false;
        while elapsed(start) < 600 {
            if unsafe { play_stopping() } != 0 { return None; }
            if !retried && elapsed(start) >= 280 {
                retried = true;
                unsafe { net_udp_sendto(udp_fd, server_ip, server.port, req1.as_ptr(), req1.len() as i32); }
            }
            let mut sip = 0u32;
            let mut sport = 0u16;
            let n = unsafe { net_udp_recvfrom_nb(udp_fd, buf.as_mut_ptr(), buf.len() as i32, &mut sip, &mut sport) };
            if n > 0 {
                if sip == server_ip && sport == server.port {
                    if let Some(rep) = parse_turn_reply(&buf[..n as usize]) {
                        if rep.tx_id == tx1 && rep.msg_type == TURN_ALLOCATE_ERR && rep.error_code == 401 {
                            if let (Some(realm), Some(nonce)) = (rep.realm, rep.nonce) {
                                challenge = Some((realm, nonce));
                                break;
                            }
                        } else if rep.tx_id == tx1 && rep.msg_type == TURN_ALLOCATE_OK {
                            if let (Some(rip), Some(rport)) = (rep.relayed_ip_be, rep.relayed_port) {
                                let key = turn_long_term_key(&server.username, "", &server.credential);
                                return Some(TurnAlloc {
                                    server_ip,
                                    server_port: server.port,
                                    relayed_ip: rip,
                                    relayed_port: rport,
                                    user: server.username.clone(),
                                    realm: String::new(),
                                    nonce: String::new(),
                                    key,
                                    last_refresh: now(),
                                });
                            }
                        }
                    }
                }
            } else {
                unsafe { pause_ms(10); }
            }
        }
        let Some((realm, nonce)) = challenge else {
            continue;
        };
        let key = turn_long_term_key(&server.username, &realm, &server.credential);
        let mut tx2 = [0u8; 12];
        unsafe { let _ = rtc::entropy_bytes(tx2.as_mut_ptr(), 12); }
        let req2 = build_turn_allocate(tx2, Some((&server.username, &realm, &nonce, &key)));
        unsafe { net_udp_sendto(udp_fd, server_ip, server.port, req2.as_ptr(), req2.len() as i32); }

        let start2 = now();
        let mut retried2 = false;
        while elapsed(start2) < 600 {
            if unsafe { play_stopping() } != 0 { return None; }
            if !retried2 && elapsed(start2) >= 280 {
                retried2 = true;
                unsafe { net_udp_sendto(udp_fd, server_ip, server.port, req2.as_ptr(), req2.len() as i32); }
            }
            let mut sip = 0u32;
            let mut sport = 0u16;
            let n = unsafe { net_udp_recvfrom_nb(udp_fd, buf.as_mut_ptr(), buf.len() as i32, &mut sip, &mut sport) };
            if n > 0 {
                if sip == server_ip && sport == server.port {
                    if let Some(rep) = parse_turn_reply(&buf[..n as usize]) {
                        if rep.tx_id == tx2 && rep.msg_type == TURN_ALLOCATE_OK {
                            if let (Some(rip), Some(rport)) = (rep.relayed_ip_be, rep.relayed_port) {
                                return Some(TurnAlloc {
                                    server_ip,
                                    server_port: server.port,
                                    relayed_ip: rip,
                                    relayed_port: rport,
                                    user: server.username.clone(),
                                    realm,
                                    nonce,
                                    key,
                                    last_refresh: now(),
                                });
                            }
                        }
                    }
                }
            } else {
                unsafe { pause_ms(10); }
            }
        }
    }
    None
}

fn send_peer_pkt(udp_fd: i32, peer_ip: u32, peer_port: u16, turn: Option<&TurnAlloc>, via_turn: bool, data: &[u8]) -> bool {
    if via_turn {
        if let Some(ta) = turn {
            let ind = build_turn_send_ind(peer_ip, peer_port, data);
            return unsafe { net_udp_sendto(udp_fd, ta.server_ip, ta.server_port, ind.as_ptr(), ind.len() as i32) == ind.len() as i32 };
        }
    }
    unsafe { net_udp_sendto(udp_fd, peer_ip, peer_port, data.as_ptr(), data.len() as i32) == data.len() as i32 }
}

fn unwrap_udp_pkt<'a>(pkt: &'a [u8], sip: u32, sport: u16, turn: Option<&TurnAlloc>) -> (u32, u16, &'a [u8], bool) {
    if let Some(ta) = turn {
        if sip == ta.server_ip && sport == ta.server_port {
            if let Some((ip, port, data)) = parse_turn_data_ind(pkt) {
                return (ip, port, data, true);
            }
        }
    }
    (sip, sport, pkt, false)
}

fn send_dtls_outputs(udp_fd: i32, ip: u32, port: u16, turn: Option<&TurnAlloc>, via_turn: bool, out_buf: &[u8], out_lens: &[i32], out_count: i32) {
    let mut off = 0usize;
    let count = (out_count.max(0) as usize).min(out_lens.len());
    for i in 0..count {
        let n = out_lens[i].max(0) as usize;
        if off + n <= out_buf.len() && n > 0 {
            send_peer_pkt(udp_fd, ip, port, turn, via_turn, &out_buf[off..off + n]);
            off += n;
        }
    }
}

fn terminate_native(t: &Ticket) -> PResult<()> {
    let path = control_path(&t.query, 1280, 720, 30, 0);
    let mut conn = open_control_ws(&t.host, &path)?;
    let start = now();
    let mut status_sent_at: Option<u32> = None;
    while elapsed(start) < 12_000 {
        if let Some(text) = conn.ws.poll_text()? {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                match (v["type"].as_str(), v["action"].as_str()) {
                    (Some("stream"), Some("getstatus")) => {
                        send_status(&conn.ws, 30, 15, 0)?;
                        status_sent_at = Some(now());
                    }
                    (Some("settings"), Some("webrtc")) => {
                        let _ = conn.ws.send_text(r#"{"type":"settings","action":"terminating"}"#);
                        conn.ws.send_close();
                        unsafe { pause_ms(400); }
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
        let fallback_ready = status_sent_at.is_some_and(|at| elapsed(at) > 2500)
            || (status_sent_at.is_none() && elapsed(start) > 5000);
        if fallback_ready {
            let _ = conn.ws.send_text(r#"{"type":"settings","action":"terminating"}"#);
            conn.ws.send_close();
            unsafe { pause_ms(400); }
            return Ok(());
        }
        unsafe { pause_ms(20); }
    }
    Err("Kapanış komutu iletilemedi.".into())
}

fn stream_native(t: &Ticket, s: &Session, term_sent: &mut bool, attempt: u32) -> PResult<()> {
    let (w, h) = if s.res == 1 { (1920u32, 1080u32) } else { (1280u32, 720u32) };
    let fps = if s.fps == 1 { 30u32 } else { 60u32 };
    let mbps = (s.mbps.clamp(10, 35)) as u32;

    note("[4/5] Yayın kontrol kanalına bağlanılıyor…");
    let path = control_path(&t.query, w, h, fps, s.kb_lang);
    let mut conn = open_control_ws(&t.host, &path).map_err(|e|format!("[4/5] {e}"))?;
    let start = now();
    loop {
        check()?;
        if elapsed(start) > 45_000 {
            return Err("Sunucudan WebRTC ayarları gelmedi.".into());
        }
        if let Some(text) = conn.ws.poll_text().map_err(|e|format!("[4/5] {e}"))? {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                match (v["type"].as_str(), v["action"].as_str()) {
                    (Some("stream"), Some("getstatus")) => send_status(&conn.ws, fps, mbps, s.kb_lang)?,
                    (Some("settings"), Some("webrtc")) => break,
                    _ => {}
                }
            }
        } else {
            unsafe { pause_ms(15); }
        }
    }

    note("[5/5] WebRTC görüntü ve ses kanalları kuruluyor…");
    let mut peer_bytes = [0u8; 16];
    if unsafe { rtc::entropy_bytes(peer_bytes.as_mut_ptr(), 16) } < 0 {
        return Err(LOST.into());
    }
    let peer_id = uuid(peer_bytes);

    let params = optional_gateway(gw_call(&t.host, "getParams", &peer_id, &t.id, None))?;
    pump_setup(&mut conn.ws, fps, mbps, s.kb_lang)?;
    let ice_json = optional_gateway(gw_call(&t.host, "getIceServers", &peer_id, &t.id, None))?;
    let combined_ice = Value::Array(vec![params, ice_json]);
    let stun_servers = parse_ice_servers(&combined_ice, attempt);
    let turn_servers = parse_turn_servers(&combined_ice, attempt);
    check()?;

    let mut local_ip_be = 0u32;
    let mut local_port = 0u16;
    let udp_raw = unsafe { net_udp_open(&mut local_ip_be, &mut local_port) };
    if udp_raw < 0 {
        return Err("PS4 UDP medya soketi açılamadı.".into());
    }
    let udp = UdpFd(udp_raw);
    let mut local_cands = gather_local_candidates(udp.0, local_ip_be, local_port, &stun_servers);
    pump_setup(&mut conn.ws, fps, mbps, s.kb_lang)?;
    let mut turn_alloc = allocate_turn(udp.0, &turn_servers);
    pump_setup(&mut conn.ws, fps, mbps, s.kb_lang)?;
    if let Some(ref ta) = turn_alloc {
        if !local_cands.iter().any(|c| c.ip_be == ta.relayed_ip && c.port == ta.relayed_port) {
            local_cands.push(make_relay_candidate(ta.relayed_ip, ta.relayed_port, local_ip_be, local_port));
        }
    }
    check()?;

    let mut fp_buf = [0i8; 128];
    let dtls_ptr = unsafe { dtls_new(fp_buf.as_mut_ptr(), fp_buf.len() as i32) };
    if dtls_ptr.is_null() {
        return Err("DTLS güvenlik oturumu oluşturulamadı.".into());
    }
    let dtls = DtlsGuard(dtls_ptr);
    let local_fp = unsafe { CStr::from_ptr(fp_buf.as_ptr()) }.to_str().map_err(|_| String::from(LOST))?;
    let local_ufrag = random_token(8);
    let local_pwd = random_token(24);
    let offer_sdp = build_offer(&local_ufrag, &local_pwd, local_fp, fps, mbps, &local_cands);

    let call_body = json!({"type": "offer", "sdp": offer_sdp}).to_string();
    let ans_val = gw_call(&t.host, "call", &peer_id, &t.id, Some(&call_body))?;

    // Guarantee WS close + gateway hangup on EVERY exit path after `call`.
    let result = (|| -> PResult<()> {
    let ans_sdp = [&ans_val, &ans_val["answer"], &ans_val["data"], &ans_val["data"]["answer"]]
        .into_iter()
        .find_map(|v| if v["type"] == "answer" { v["sdp"].as_str() } else { None })
        .ok_or_else(|| String::from("WebRTC yanıtı alınamadı."))?;
    let remote = parse_answer(ans_sdp).map_err(String::from)?;
    let remote_fp_c = CString::new(remote.fingerprint.as_str()).map_err(|_| String::from(LOST))?;

    // ICE connectivity checks (direct STUN/host + TURN relay active together).
    note(&format!("[5/5] ICE bağlantısı kuruluyor • Deneme {attempt}/3"));
    let mut remote_cands = remote.candidates.clone();
    rtc::add_remote_candidates(&ans_val, &mut remote_cands, 6);
    let stun_user = format!("{}:{local_ufrag}", remote.ice_ufrag);
    let inbound_user = format!("{local_ufrag}:{}", remote.ice_ufrag);
    let mut checks = alloc::collections::VecDeque::new();
    let tie = random_u64();
    let mut peer_addr: Option<(u32, u16, bool)> = None;
    let ice_start = now();
    let mut last_ws_poll = ice_start;
    let mut exchange = rtc::IceExchange::new(!remote_cands.is_empty());
    let mut udp_sent = 0u32;
    let mut udp_received = 0u32;
    let mut udp_errors = 0u32;
    let mut last_progress = ice_start;
    let mut last_turn_perm = ice_start.wrapping_sub(2000);
    let mut last_stun_tx = ice_start.wrapping_sub(200);
    let mut pkt = vec![0u8; 65536];

    while peer_addr.is_none() {
        check()?;
        if elapsed(last_ws_poll) >= 100 {
            pump_setup(&mut conn.ws, fps, mbps, s.kb_lang)?;
            last_ws_poll = now();
        }
        if let Some(ref ta) = turn_alloc {
            if !remote_cands.is_empty() && elapsed(last_turn_perm) >= 2000 {
                let mut seen_ips = Vec::new();
                for c in &remote_cands {
                    if !seen_ips.contains(&c.ip_be) {
                        seen_ips.push(c.ip_be);
                        let mut ptx = [0u8; 12];
                        unsafe { let _ = rtc::entropy_bytes(ptx.as_mut_ptr(), 12); }
                        let perm = build_turn_create_permission(ptx, c.ip_be, c.port, &ta.user, &ta.realm, &ta.nonce, &ta.key);
                        unsafe { net_udp_sendto(udp.0, ta.server_ip, ta.server_port, perm.as_ptr(), perm.len() as i32); }
                    }
                }
                last_turn_perm = now();
            }
        }
        if elapsed(last_stun_tx) >= 160 && !remote_cands.is_empty() {
            let mut tx = [0u8; 12];
            unsafe { let _ = rtc::entropy_bytes(tx.as_mut_ptr(), 12); }
            let req = build_stun_request(tx, Some(&stun_user), Some(&remote.ice_pwd), Some(1862270975), Some(tie), true);
            if checks.len()>=16 {checks.pop_front();}
            checks.push_back(tx);
            for c in &remote_cands {
                for via_turn in [false, true] {
                    if via_turn && turn_alloc.is_none() { continue; }
                    if send_peer_pkt(udp.0, c.ip_be, c.port, turn_alloc.as_ref(), via_turn, &req) {
                        udp_sent += 1;
                    } else {
                        udp_errors += 1;
                    }
                }
            }
            last_stun_tx = now();
        }
        for _ in 0..16 {
            let mut sip = 0u32;
            let mut sport = 0u16;
            let n = unsafe { net_udp_recvfrom_nb(udp.0, pkt.as_mut_ptr(), pkt.len() as i32, &mut sip, &mut sport) };
            if n < 0 { udp_errors += 1; break; }
            if n == 0 { break; }
            udp_received += 1;
            let (eff_ip, eff_port, inner, via_turn) = unwrap_udp_pkt(&pkt[..n as usize], sip, sport, turn_alloc.as_ref());
            if !inner.is_empty() && inner[0] <= 3 {
                if let Some(st) = rtc::ice_packet(inner,&local_pwd,&remote.ice_pwd,&inbound_user) {
                    if st.msg_type == STUN_BINDING_REQ {
                        let resp = build_stun_response(st.tx_id, eff_ip, eff_port, &local_pwd);
                        send_peer_pkt(udp.0, eff_ip, eff_port, turn_alloc.as_ref(), via_turn, &resp);
                        peer_addr.get_or_insert((eff_ip, eff_port, via_turn));
                    } else if st.msg_type == STUN_BINDING_OK && checks.contains(&st.tx_id) {
                        peer_addr = Some((eff_ip, eff_port, via_turn));
                        break;
                    }
                }
            }
        }
        if peer_addr.is_some() { break; }
        let ms = elapsed(ice_start);
        if ms >= rtc::ICE_TIMEOUT_MS {
            let stun = local_cands.iter().filter(|c|c.typ=="srflx").count();
            let turn = usize::from(turn_alloc.is_some());
            return Err(format!(
                "[5/5] ICE zaman aşımı • Deneme {attempt}/3\nYerel {} • STUN {stun} • TURN {turn}/{} • Uzak {}\nUDP giden {udp_sent} • Gelen {udp_received} • Hata {udp_errors} • Aday hatası {}",
                local_cands.len(), turn_servers.len().min(2), remote_cands.len(), exchange.errors));
        }
        if elapsed(last_progress) >= 3_000 {
            note(&format!("[5/5] ICE {attempt}/3 • {} sn • Uzak adres {}", ms / 1000, remote_cands.len()));
            last_progress = now();
        }
        // The SDP already carries all local candidates. Send additional trickle
        // requests one at a time, interleaved with UDP, never as a blocking batch.
        if let Some(action) = exchange.next(ms, local_cands.len()) {
            let result = match action {
                rtc::IceAction::Poll => gw_call_timeout(&t.host, "getIceCandidate", &peer_id, &t.id, None, 2000),
                rtc::IceAction::Publish(i) => {
                    let idx = i % 2;
                    let body = json!({"candidate":local_cands[i / 2].line, "sdpMid":idx.to_string(), "sdpMLineIndex":idx}).to_string();
                    gw_call_timeout(&t.host, "addIceCandidate", &peer_id, &t.id, Some(&body), 2000)
                }
            };
            let success = result.is_ok();
            let v = optional_gateway(result)?;
            if action == rtc::IceAction::Poll {
                rtc::add_remote_candidates(&v, &mut remote_cands, 6);
            }
            exchange.completed(action, elapsed(ice_start), success, !remote_cands.is_empty());
        } else {
            unsafe { pause_ms(5); }
        }
    }
    let Some((peer_ip, peer_port, peer_via_turn)) = peer_addr else {
        return Err(LOST.into());
    };

    note("[5/5] ICE bağlandı • DTLS kuruluyor…");
    // DTLS 1.2 + DTLS-SRTP handshake.
    let is_client = !remote.setup_active;
    let dtls_rc = unsafe { dtls_start(dtls.0, if is_client { 1 } else { 0 }, now()) };
    if dtls_rc < 0 {
        return Err(format!("DTLS el sıkışması başlatılamadı (kod {dtls_rc})."));
    }
    let mut out_buf = vec![0u8; 32768];
    let mut out_lens = [0i32; 24];
    let mut out_count = 0i32;
    let dtls_start_t = now();
    let mut last_dtls_ws = dtls_start_t;
    let mut dtls_done = false;

    // Kick off handshake (client emits ClientHello immediately).
    let rc0 = unsafe {
        dtls_step(dtls.0, now(), core::ptr::null(), 0,
                  out_buf.as_mut_ptr(), out_buf.len() as i32,
                  out_lens.as_mut_ptr(), 24, &mut out_count, remote_fp_c.as_ptr())
    };
    send_dtls_outputs(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &out_buf, &out_lens, out_count);
    if rc0 == 1 { dtls_done = true; }
    else if rc0 < 0 { return Err(format!("DTLS el sıkışması başarısız (kod {rc0}).")); }

    while !dtls_done {
        check()?;
        if elapsed(dtls_start_t) > 15_000 {
            return Err("DTLS bağlantısı zaman aşımına uğradı.".into());
        }
        if elapsed(last_dtls_ws) >= 100 {
            pump_setup(&mut conn.ws, fps, mbps, s.kb_lang)?;
            last_dtls_ws = now();
        }
        let mut fed = false;
        for _ in 0..16 {
            let mut sip = 0u32;
            let mut sport = 0u16;
            let n = unsafe { net_udp_recvfrom_nb(udp.0, pkt.as_mut_ptr(), pkt.len() as i32, &mut sip, &mut sport) };
            if n <= 0 { break; }
            let (eff_ip, eff_port, inner, via_turn) = unwrap_udp_pkt(&pkt[..n as usize], sip, sport, turn_alloc.as_ref());
            if inner.is_empty() { continue; }
            if inner[0] <= 3 {
                if let Some(st) = rtc::ice_packet(inner,&local_pwd,&remote.ice_pwd,&inbound_user) {
                    if st.msg_type == STUN_BINDING_REQ {
                        let resp = build_stun_response(st.tx_id, eff_ip, eff_port, &local_pwd);
                        send_peer_pkt(udp.0, eff_ip, eff_port, turn_alloc.as_ref(), via_turn, &resp);
                    }
                }
            } else if (20..=63).contains(&inner[0]) {
                fed = true;
                let rc = unsafe {
                    dtls_step(dtls.0, now(), inner.as_ptr(), inner.len() as i32,
                              out_buf.as_mut_ptr(), out_buf.len() as i32,
                              out_lens.as_mut_ptr(), 24, &mut out_count, remote_fp_c.as_ptr())
                };
                send_dtls_outputs(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &out_buf, &out_lens, out_count);
                if rc == 1 { dtls_done = true; break; }
                if rc == -3 { return Err("WebRTC sertifika parmak izi uyuşmadı.".into()); }
                if rc < 0 { return Err(format!("DTLS el sıkışması başarısız (kod {rc}).")); }
            }
        }
        if !fed && !dtls_done {
            let rc = unsafe {
                dtls_step(dtls.0, now(), core::ptr::null(), 0,
                          out_buf.as_mut_ptr(), out_buf.len() as i32,
                          out_lens.as_mut_ptr(), 24, &mut out_count, remote_fp_c.as_ptr())
            };
            send_dtls_outputs(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &out_buf, &out_lens, out_count);
            if rc == 1 { dtls_done = true; }
            else if rc < 0 { return Err(format!("DTLS el sıkışması başarısız (kod {rc}).")); }
            else { unsafe { pause_ms(5); } }
        }
    }

    let mut mat = [0u8; 64];
    let mut profile = 0i32;
    let mat_len = unsafe { dtls_export_srtp(dtls.0, mat.as_mut_ptr(), 64, &mut profile) };
    if mat_len <= 0 {
        return Err(format!("SRTP anahtarları oluşturulamadı (kod {mat_len})."));
    }
    let mut srtp = SrtpContext::from_material(profile, &mat[..mat_len as usize], is_client).map_err(String::from)?;
    let opus_ptr = unsafe { opus_dec_open() };
    let _opus = OpusGuard(opus_ptr);
    let mut opus_pcm = vec![0i16; 1920 * 2];

    let local_ssrc = random_u32();
    let mut video_ssrc = remote.video_ssrc.unwrap_or(0);
    let mut depack = H264Depacketizer::default();
    let mut controls = Controls::new(w, h);
    let mut cmd = 0u32;

    conn.ws.send_text(r#"{"type":"settings","action":"ready"}"#)?;
    conn.ws.send_text(r#"{"type":"stream","action":"page","is_visible":true}"#)?;
    send_cmd(&conn.ws, json!({"type":"keyboard","action":"connected"}), &mut cmd)?;
    send_cmd(&conn.ws, json!({"type":"mouse","action":"connected","LeftBtnState":false,"MiddleBtnState":false,"RightBtnState":false}), &mut cmd)?;
    conn.ws.send_text(r#"{"type":"cursor","action":"missed"}"#)?;
    send_cmd(&conn.ws, json!({"type":"controller","action":"connected","name":"DualShock4"}), &mut cmd)?;
    note("İlk görüntü bekleniyor…");

    let mut last_frame = now();
    let mut decoded = unsafe { media_decoded_count() };
    let mut seen_decoded = decoded;
    let mut last_decoded = last_frame;
    let mut got_first = false;
    let mut last_ready = now();
    let mut last_pli = now().wrapping_sub(1000);
    let mut last_stats = now();
    let mut last_rr = now();
    let mut last_ka = now();
    let mut rx_bytes = 0u64;
    let mut rx_frames = 0u32;
    let mut rx_pkts = 0u32;
    let mut lost_pkts = 0u32;
    let mut high_seq = 0u32;
    let mut last_video_seq: Option<u16> = None;
    let mut last_audio_seq: Option<u16> = None;

    loop {
            if unsafe { play_stopping() } != 0 {
                return Ok(());
            }
            let cur = now();
            // Drain WSS messages
            for _ in 0..16 {
                match conn.ws.poll_text()? {
                    Some(text) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&text) {
                            match (v["type"].as_str(), v["action"].as_str()) {
                                (Some("stream"), Some("getstatus")) => send_status(&conn.ws, fps, mbps, s.kb_lang)?,
                                (Some("controller"), Some("connected")) => {
                                    if let Some(id) = v["id"].as_u64() {
                                        controls.pad = Some(id as u32);
                                        controls.reset = true;
                                    }
                                }
                                (Some("cursor"), _) => {
                                    if let Some(vis) = v["isVisible"].as_bool() {
                                        controls.visible = vis;
                                    }
                                }
                                (Some("controller"), _) => {
                                    if let Some((lg, sm)) = parse_rumble_cmd(&v) {
                                        unsafe { media_rumble(lg as i32, sm as i32); }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    None => break,
                }
            }
            // Send PS4 DualShock 4 controls
            let mut btn = [0u8; 13];
            unsafe { media_controls(btn.as_mut_ptr(), controls.ready_for_key() as i32); }
            let _ = controls.update(btn, &conn.ws, &mut cmd);

            // Drain virtual keyboard clipboard paste text
            let mut pbuf = [0u8; 512];
            let plen = unsafe { media_pop_paste(pbuf.as_mut_ptr(), pbuf.len() as i32) };
            if plen > 0 {
                if let Ok(text) = core::str::from_utf8(&pbuf[..plen as usize]) {
                    let msg = json!({"type":"clipboard","action":"paste","value":text}).to_string();
                    let _ = conn.ws.send_text(&msg);
                }
            }

            // Drain physical USB Keyboard & Mouse events
            for _ in 0..32 {
                let (mut hk, mut ha, mut hb, mut hc) = (0i32, 0i32, 0i32, 0i32);
                if unsafe { media_hid_pop(&mut hk, &mut ha, &mut hb, &mut hc) } == 0 {
                    break;
                }
                match hk {
                    1 => {
                        let _ = send_cmd(
                            &conn.ws,
                            json!({"type":"keyboard","action":"button","code":ha,"isPressed":hb != 0}),
                            &mut cmd,
                        );
                    }
                    2 => {
                        controls.x = (controls.x + ha as f32 / controls.w.max(1.0)).clamp(0.0, 1.0);
                        controls.y = (controls.y + hb as f32 / controls.h.max(1.0)).clamp(0.0, 1.0);
                        unsafe { media_set_cursor((controls.x * 1000.0) as i32, (controls.y * 1000.0) as i32); }
                        let _ = send_cmd(
                            &conn.ws,
                            json!({"type":"mouse","action":"move","X":controls.x,"Y":controls.y,"offsetX":ha,"offsetY":hb,"isVisible":controls.visible}),
                            &mut cmd,
                        );
                    }
                    3 => {
                        let _ = send_cmd(
                            &conn.ws,
                            json!({"type":"mouse","action":"button","btn":ha,"isPressed":hb != 0}),
                            &mut cmd,
                        );
                    }
                    4 => {
                        let _ = send_cmd(
                            &conn.ws,
                            json!({"type":"mouse","action":"wheel","deltaY":-ha.signum()}),
                            &mut cmd,
                        );
                    }
                    _ => {}
                }
            }

            // Drain UDP packets (STUN, DTLS, SRTP, SRTCP, TURN Data Ind)
            let mut busy = false;
            let mut need_pli = unsafe { media_need_pli() != 0 };
            for _ in 0..64 {
                let mut sip = 0u32;
                let mut sport = 0u16;
                let n = unsafe { net_udp_recvfrom_nb(udp.0, pkt.as_mut_ptr(), pkt.len() as i32, &mut sip, &mut sport) };
                if n <= 0 { break; }
                busy = true;
                let raw_n = n as usize;
                let (eff_ip, eff_port, off, inner_len, via_turn) = {
                    let (ip, port, inner, via) = unwrap_udp_pkt(&pkt[..raw_n], sip, sport, turn_alloc.as_ref());
                    let offset = inner.as_ptr() as usize - pkt.as_ptr() as usize;
                    (ip, port, offset, inner.len(), via)
                };
                if inner_len == 0 { continue; }
                let b0 = pkt[off];
                if b0 <= 3 {
                    if let Some(st) = rtc::ice_packet(&pkt[off..off + inner_len],&local_pwd,&remote.ice_pwd,&inbound_user) {
                        if st.msg_type == STUN_BINDING_REQ {
                            let resp = build_stun_response(st.tx_id, eff_ip, eff_port, &local_pwd);
                            send_peer_pkt(udp.0, eff_ip, eff_port, turn_alloc.as_ref(), via_turn, &resp);
                        }
                    }
                } else if (20..=63).contains(&b0) {
                    let rc = unsafe {
                        dtls_step(dtls.0, cur, pkt[off..].as_ptr(), inner_len as i32,
                                  out_buf.as_mut_ptr(), out_buf.len() as i32,
                                  out_lens.as_mut_ptr(), 24, &mut out_count, remote_fp_c.as_ptr())
                    };
                    send_dtls_outputs(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &out_buf, &out_lens, out_count);
                    if rc == -10 { return Err(LOST.into()); }
                } else if (128..=191).contains(&b0) && inner_len >= 12 {
                    let pt = pkt[off + 1] & 0x7f;
                    if (64..=95).contains(&pt) {
                        continue; // RTCP
                    }
                    let Some(pt_len) = srtp.unprotect_rtp(&mut pkt[off..off + inner_len]) else {
                        continue;
                    };
                    if pt_len < 12 {
                        continue;
                    }
                    let rtp = &pkt[off..off + pt_len];
                    if pt == remote.opus_pt && !opus_ptr.is_null() {
                        if let Some(payload) = rtp_payload(rtp) {
                            let aseq = u16::from_be_bytes([rtp[2], rtp[3]]);
                            if let Some(prev) = last_audio_seq {
                                let gap = aseq.wrapping_sub(prev.wrapping_add(1));
                                if gap > 0 && gap <= 3 {
                                    /* Opus FEC for 1 missing packet, PLC for up to 2 more. */
                                    for step in 0..gap {
                                        let samples = if step == gap - 1 {
                                            unsafe { opus_dec_frame(opus_ptr, payload.as_ptr(), payload.len() as i32, opus_pcm.as_mut_ptr(), 1920, 1) }
                                        } else {
                                            unsafe { opus_dec_frame(opus_ptr, core::ptr::null(), 0, opus_pcm.as_mut_ptr(), 960, 0) }
                                        };
                                        if samples > 0 {
                                            unsafe { media_audio(opus_pcm.as_ptr() as *const u8, samples * 2); }
                                        }
                                    }
                                }
                            }
                            last_audio_seq = Some(aseq);
                            let samples = unsafe {
                                opus_dec_frame(opus_ptr, payload.as_ptr(), payload.len() as i32,
                                               opus_pcm.as_mut_ptr(), 1920, 0)
                            };
                            if samples > 0 {
                                unsafe {
                                    media_audio(opus_pcm.as_ptr() as *const u8, samples * 2);
                                }
                            }
                        }
                    } else if pt == remote.h264_pt {
                        rx_bytes += pt_len as u64;
                        rx_pkts += 1;
                        let Ok(ssrc_bytes) = rtp[8..12].try_into() else { continue; };
                        let ssrc = u32::from_be_bytes(ssrc_bytes);
                        if video_ssrc == 0 { video_ssrc = ssrc; }
                        let seq = u16::from_be_bytes([rtp[2], rtp[3]]);
                        if let Some(prev) = last_video_seq {
                            let gap = seq.wrapping_sub(prev.wrapping_add(1));
                            if gap > 0 && gap < 1000 {
                                lost_pkts = lost_pkts.saturating_add(gap as u32);
                            }
                        }
                        if last_video_seq.is_none_or(|p| seq.wrapping_sub(p) < 32768) {
                            last_video_seq = Some(seq);
                        }
                        let seq32 = seq as u32;
                        if seq32 > (high_seq & 0xffff) || high_seq.wrapping_sub(seq32) > 32768 {
                            high_seq = (high_seq & 0xffff_0000) | seq32;
                        }
                        let (aus, gap) = depack.push(rtp, cur);
                        if gap { need_pli = true; }
                        for au in aus {
                            if unsafe { media_video_h264(au.as_ptr(), au.len() as i32) } != 0 {
                                rx_frames += 1;
                                last_frame = cur;
                            }
                        }
                    }
                }
            }

            let (stale_aus, stale_gap) = depack.flush_stale(cur);
            if stale_gap { need_pli = true; }
            for au in stale_aus {
                if unsafe { media_video_h264(au.as_ptr(), au.len() as i32) } != 0 {
                    rx_frames += 1;
                    last_frame = cur;
                }
            }

            let decoded_now=unsafe { media_decoded_count() };
            if decoded_now!=seen_decoded {
                seen_decoded=decoded_now;
                got_first=true;
                last_decoded=cur;
            }
            // Re-send ready until first frame arrives
            if !got_first && elapsed(last_ready) >= 4000 {
                let _ = conn.ws.send_text(r#"{"type":"settings","action":"ready"}"#);
                let _ = conn.ws.send_text(r#"{"type":"stream","action":"page","is_visible":true}"#);
                last_ready = cur;
            }

            // Send encrypted SRTCP PLI when needed or if video stalls
            let stall = elapsed(last_decoded) > 1200;
            if (need_pli || stall) && video_ssrc != 0 && elapsed(last_pli) >= 450 {
                let mut pli = build_rtcp_pli(local_ssrc, video_ssrc);
                if srtp.protect_rtcp(&mut pli).is_some() {
                    send_peer_pkt(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &pli);
                }
                last_pli = cur;
            }

            if elapsed(last_stats) >= 1000 {
                let dt = elapsed(last_stats).max(1) as u64;
                let bps = (rx_bytes * 8 * 1000) / dt;
                let kbps = (bps / 1000) as i32;
                let fps_received = (rx_frames as u64 * 1000) / dt;
                let fps_dec = (decoded_now.wrapping_sub(decoded) as u32 as u64 * 1000) / dt;
                decoded=decoded_now;
                let total = rx_pkts.saturating_add(lost_pkts);
                let loss_pct = if total > 0 { ((lost_pkts as u64 * 100) / total as u64) as i32 } else { 0 };
                unsafe { media_set_stats(fps_dec as i32, kbps, loss_pct); }
                let stat = json!({
                    "type": "stream",
                    "action": "bitrate",
                    "realBitrate": bps,
                    "framerateDecoded": fps_dec,
                    "framerateReceived": fps_received,
                    "lossPacket": loss_pct,
                    "time": cur as u64
                });
                let _ = conn.ws.send_text(&stat.to_string());
                rx_bytes = 0;
                rx_frames = 0;
                rx_pkts = 0;
                lost_pkts = 0;
                last_stats = cur;
            }

            if video_ssrc != 0 && elapsed(last_rr) >= 5000 {
                let mut rr = build_rtcp_rr(local_ssrc, video_ssrc, high_seq, 0);
                if srtp.protect_rtcp(&mut rr).is_some() {
                    send_peer_pkt(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &rr);
                }
                last_rr = cur;
            }

            if peer_via_turn {
                if let Some(ref mut ta) = turn_alloc {
                    if elapsed(ta.last_refresh) >= 240_000 {
                        let mut rtx = [0u8; 12];
                        unsafe { let _ = rtc::entropy_bytes(rtx.as_mut_ptr(), 12); }
                        let ref_pkt = build_turn_refresh(rtx, 600, &ta.user, &ta.realm, &ta.nonce, &ta.key);
                        unsafe { net_udp_sendto(udp.0, ta.server_ip, ta.server_port, ref_pkt.as_ptr(), ref_pkt.len() as i32); }
                        ta.last_refresh = cur;
                    }
                }
            }

            if elapsed(last_ka) >= 10_000 {
                let mut tx = [0u8; 12];
                unsafe { let _ = rtc::entropy_bytes(tx.as_mut_ptr(), 12); }
                let req = build_stun_request(tx, Some(&stun_user), Some(&remote.ice_pwd), None, None, false);
                send_peer_pkt(udp.0, peer_ip, peer_port, turn_alloc.as_ref(), peer_via_turn, &req);
                last_ka = cur;
            }

            if elapsed(last_frame) > 20_000 {
                return Err("Sunucudan çözülebilir görüntü gelmedi.".into());
            }
            if elapsed(last_decoded)>20_000 {
                return Err("[5/5] H.264 verisi geliyor ancak görüntü çözülemedi.".into());
            }
            if !busy {
                unsafe { pause_ms(1); }
            }
        }
    })();

    if unsafe { play_stopping() } == 2 {
        *term_sent = conn.ws.send_text(r#"{"type":"settings","action":"terminating"}"#).is_ok();
        conn.ws.send_close();
        unsafe { pause_ms(400); }
        let _ = gw_call_timeout(&t.host, "hangup", &peer_id, &t.id, None, 3000);
    } else {
        let _ = conn.ws.send_text(r#"{"type":"stream","action":"page","is_visible":false}"#);
        conn.ws.send_close();
        let _ = gw_call_timeout(&t.host, "hangup", &peer_id, &t.id, None, 3000);
    }
    result
}

fn request(path: &str, body: &str, s: Option<&Session>) -> PResult<(i32, Value)> {
    if API_LIMIT.active(now()) { return Err(LIMITED.into()); }
    let args = [path, s.map_or("", |s| s.auth.as_str()), s.map_or("", |s| s.extra.as_str()), body];
    let c = args.map(CString::new);
    let [Ok(path), Ok(auth), Ok(extra), Ok(body)] = c else { return Err(NET.into()) };
    let mut buf = vec![0u8; 256 * 1024];
    let mut got = 0i32;
    let code = unsafe {
        api_http_request(
            path.as_ptr(),
            auth.as_ptr(),
            extra.as_ptr(),
            body.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            &mut got,
        )
    };
    if code <= 0 {
        return Err(format!("Boosteroid bağlantısı kurulamadı (kod {code})."));
    }
    if code == 429 {
        API_LIMIT.start(now());
        return Err(LIMITED.into());
    }
    let len = got.max(0) as usize;
    let v = if len > 0 {
        match serde_json::from_slice(&buf[..len]) {
            Ok(v) => v,
            Err(_) if code == 200 => return Err("Boosteroid yanıtı okunamadı (HTTP 200).".into()),
            Err(_) => Value::Null,
        }
    } else {
        Value::Null
    };
    Ok((code, v))
}

#[derive(Clone)]
pub enum JobKind {
    Play(Game, Option<Active>),
    End(Active),
}
pub struct Job {
    pub s: Session,
    kind: JobKind,
    pub result: String,
    pub ended_ok: bool,
}
pub fn start(s: &Session, game: Game, resume_only: Option<Active>) -> Result<(), i32> {
    unsafe { media_set_input_opts(deadzone_radius(s.deadzone), s.rumble as i32); }
    let hwdec = if s.hwdec == 1 { if s.res == 1 { 2 } else { 1 } } else { 0 };
    let p = Box::into_raw(Box::new(Job { s: s.clone(), kind: JobKind::Play(game, resume_only), result: String::new(), ended_ok: false }));
    let rc = unsafe { play_start(p, hwdec) };
    if rc <= 0 {
        unsafe { drop(Box::from_raw(p)) };
        Err(rc)
    } else {
        Ok(())
    }
}
pub fn set_input_opts(deadzone: u8, rumble: u8) {
    unsafe { media_set_input_opts(deadzone_radius(deadzone), rumble as i32); }
}
pub fn stop_rumble() {
    unsafe { media_rumble(0, 0); }
}
pub fn toast(msg: &str) {
    toast_ms(msg, 2200);
}
pub fn toast_ms(msg: &str, duration_ms: i32) {
    unsafe { media_toast(msg.as_ptr(), msg.len() as i32, duration_ms); }
}
pub fn paste_text(s: &str) {
    if !s.is_empty() {
        unsafe { media_paste(s.as_ptr(), s.len() as i32); }
    }
}
pub fn blit_last_frame() -> bool {
    unsafe { media_blit_last_frame() != 0 }
}
pub fn redraw_stream(hud: i32) {
    unsafe { media_redraw_stream(hud); }
}
pub fn start_end(s: &Session, active: Active) -> Result<(), i32> {
    let p = Box::into_raw(Box::new(Job { s: s.clone(), kind: JobKind::End(active), result: String::new(), ended_ok: false }));
    let rc = unsafe { play_start(p, -1) };
    if rc <= 0 {
        unsafe { drop(Box::from_raw(p)) };
        Err(rc)
    } else {
        Ok(())
    }
}
pub fn poll() -> Option<Box<Job>> {
    let p = unsafe { play_poll() };
    if p.is_null() { None } else { Some(unsafe { Box::from_raw(p) }) }
}
#[no_mangle]
pub unsafe extern "C" fn play_run(p: *mut Job) {
    let job = &mut *p;
    match job.run() {
        Ok(()) => {
            job.ended_ok = true;
            job.result = "Oyun oturumu sonlandırıldı.".into();
        }
        Err(e) => {
            job.ended_ok = false;
            job.result = e;
        }
    }
}

impl Job {
    fn app_id(&self) -> u64 {
        match &self.kind { JobKind::Play(g, _) => g.id, JobKind::End(a) => a.app }
    }
    fn game_title(&self) -> String {
        match &self.kind { JobKind::Play(g, _) => g.title.clone(), JobKind::End(a) => a.name.clone() }
    }
    fn call(&mut self, path: &str, body: &str) -> PResult<(i32, Value)> {
        let mut r = request(path, body, Some(&self.s))?;
        if expired(r.0, &r.1) {
            if self.s.refresh.is_empty() { return Err(DENIED.into()); }
            let (url, b, _) = route(Request::Renew, 1, "", &self.s);
            let (code, v) = request(&url, &b, None)?;
            if matches!(code, 401 | 403) { return Err(DENIED.into()); }
            if code != 200 { return Err(fmt_api_err("Hesap yenilenemedi",code,&v)); }
            self.s = session(&v, &self.s).ok_or_else(|| String::from(DENIED))?;
            // Persist a rotated token before entering a potentially long game.
            drop(swap_renewal(Box::into_raw(Box::new(self.s.clone()))));
            r = request(path, body, Some(&self.s))?;
        }
        if expired(r.0, &r.1) { return Err(DENIED.into()); }
        Ok(r)
    }
    fn open_queue_ws(&mut self) -> PResult<Option<WssConn>> {
        let (code, v) = match self.call("/api/v1/user", "") {
            Ok(reply) => reply,
            Err(e) if e == DENIED || e == LIMITED => return Err(e),
            Err(_) => return Ok(None),
        };
        if !(200..300).contains(&code) { return Ok(None); }
        let d = data(&v);
        let uid_str = field(d, &["id", "userId"]);
        let uid = if !uid_str.is_empty() {
            uid_str.to_string()
        } else {
            let n = num(d, &["id", "userId"]);
            if n == 0 { return Ok(None); }
            n.to_string()
        };
        let tok = self.s.auth.strip_prefix("Bearer ").unwrap_or(&self.s.auth).trim();
        if tok.is_empty() { return Ok(None); }
        let path = format!("/ws?uid={}&token={}", escape_q(&uid), escape_q(tok));
        Ok(open_control_ws("cloud.boosteroid.com:443", &path).ok())
    }
    fn current(&mut self) -> PResult<Option<Active>> {
        let active_reply = self.call(ACTIVE, "")?;
        let mut live_reply = self.call(LIVE, "")?;
        let a_code = active_reply.0;
        let l_code = live_reply.0;
        let from_active = a_code == 200 && matches!(active(&active_reply.1), Ok(Some(_)));
        if let Some(last) = conflicting_live(&active_reply, &live_reply) {
            let path = format!("/api/v1/streaming/session/details?sessionId={}", escape_q(&last.sid));
            let (code, v) = self.call(&path, "null")?;
            if !confirmed_ended(code, &v) { return Err(MULTIPLE.into()); }
            live_reply = (204, Value::Null);
        }
        let mut results = [active_reply, live_reply].into_iter();
        let found = current_raw(|_| {
            results.next().ok_or(CHECK)
        }).map_err(|e| {
            if e == CHECK {
                format!("{CHECK} (A:{a_code}, L:{l_code})")
            } else {
                String::from(e)
            }
        })?;
        match found {
            Some(mut a) => {
                // Cross-check stale /last-session/live when /active-sessions returned empty.
                if !from_active || a.app == 0 {
                    let path = format!("/api/v1/streaming/session/details?sessionId={}", escape_q(&a.sid));
                    let (code, v) = self.call(&path, "null")?;
                    if is_details_closed(code, &v) {
                        return Ok(None);
                    }
                    if code != 200 { return Err(fmt_api_err("Açık oyun doğrulanamadı",code,&v)); }
                    let id = app_id(data(&v));
                    if id != 0 {
                        a.app = id;
                    } else if let Ok(Some(det)) = active(&v) {
                        if det.sid != a.sid { return Err(CHANGED.into()); }
                        if det.app != 0 { a.app = det.app; }
                        if a.name.is_empty() { a.name = det.name; }
                    }
                    if a.app == 0 {
                        return Err(format!("{CHECK} (A:{a_code}, L:{l_code}, D:{code})"));
                    }
                }
                Ok(Some(a))
            }
            None => Ok(None),
        }
    }
    fn remember(&mut self, a: Option<Active>) {
        self.s.last = a;
    }
    fn check_details_closed(&mut self, old: &Active) -> PResult<bool> {
        let path = format!("/api/v1/streaming/session/details?sessionId={}", escape_q(&old.sid));
        let (code, v) = self.call(&path, "null")?;
        Ok(is_details_closed(code, &v))
    }
    fn terminate_and_confirm(&mut self, old: &Active, already_sent: bool) -> PResult<()> {
        unsafe { play_clear_stop(); }
        let mut sent = already_sent;
        let stop_body = json!({"sessionId": old.sid}).to_string();
        if !sent {
            note("Oturum sonlandırılıyor…");
            let _ = self.call("/api/v1/streaming/session/stop", &stop_body);
            match self.details_optional(old, false) {
                Ok(None) => { self.remember(None); return Ok(()); }
                Ok(Some(t)) => { sent = terminate_native(&t).is_ok(); }
                Err(_) => {}
            }
        }
        note("Oturumun kapanması bekleniyor…");
        for attempt in 0..36 {
            if attempt > 0 { unsafe { pause_ms(1200) } }
            match self.current() {
                Ok(None) => { self.remember(None); return Ok(()); }
                Ok(Some(a)) if a.sid == old.sid => {
                    if self.check_details_closed(old).unwrap_or(false) {
                        self.remember(None);
                        return Ok(());
                    }
                    if attempt == 5 || attempt == 14 {
                        note("Kapanış komutu tekrar gönderiliyor…");
                        let _ = self.call("/api/v1/streaming/session/stop", &stop_body);
                        match self.details_optional(old, false) {
                            Ok(None) => { self.remember(None); return Ok(()); }
                            Ok(Some(t)) => { let _ = terminate_native(&t); }
                            Err(_) => {}
                        }
                    }
                }
                Ok(Some(_)) => {
                    if self.check_details_closed(old).unwrap_or(false) {
                        self.remember(None);
                        return Ok(());
                    }
                    return Err(CHANGED.into());
                }
                Err(ref e) if e.starts_with(CHECK) => {
                    if self.check_details_closed(old).unwrap_or(false) {
                        self.remember(None);
                        return Ok(());
                    }
                }
                Err(e) => return Err(e),
            }
        }
        let _ = sent;
        Err(END_ERR.into())
    }
    fn details_optional(&mut self, a: &Active, opening: bool) -> PResult<Option<Ticket>> {
        note("[3/5] Yayın adresi alınıyor…");
        let mut t = Ticket { id: a.sid.clone(), ..Default::default() };
        let path = format!("/api/v1/streaming/session/details?sessionId={}", escape_q(&a.sid));
        let start = now();
        loop {
            check()?;
            let (code, v) = self.call(&path, "null")?;
            if opening && address_pending(code, &v, elapsed(start)) {
                wait(1800)?;
                continue;
            }
            if is_details_closed(code, &v) {
                return Ok(None);
            }
            if code == 200 { t.read(&v, a.app, true, true, 8); }
            if !t.query.is_empty() { break; }
            if code == 403 {
                return Err(fmt_api_err("Yayın adresi alınamadı", code, &v));
            }
            if elapsed(start) > 60_000 {
                return Err(fmt_api_err("Yayın adresi zamanında alınamadı", code, &v));
            }
            wait(1800)?;
        }
        if t.host.is_empty() {
            let (code, v) = self.call("/api/v1/streaming/gateways", "")?;
            if code == 200 { t.host = gateway(&v, 6).unwrap_or_default(); }
            else if t.host.is_empty() {
                return Err(fmt_api_err("Yayın sunucusu bulunamadı", code, &v));
            }
        }
        if t.host.is_empty() { return Err("Yayın sunucusu bulunamadı.".into()); }
        Ok(Some(t))
    }
    fn details(&mut self, a: &Active) -> PResult<Ticket> {
        self.details_optional(a, true)?
            .ok_or_else(|| String::from("Oturum artık açık değil."))
    }
    fn allocate(&mut self) -> PResult<(Active,Option<Ticket>)> {
        check()?;
        let mut qws = self.open_queue_ws()?;
        check()?;
        note("[2/5] Boosteroid sırası bekleniyor…");
        let app = self.app_id();
        let body = json!({"appId": app}).to_string();
        let (code, v) = self.call("/api/v2/streaming/session/enqueue", &body)?;
        let legacy = |v: &Value| num(v, &["error_code"]) == 340006 || num(data(v), &["error_code"]) == 340006;
        let mut old = legacy(&v);
        if !old && !(200..300).contains(&code) {
            return Err(fmt_api_err("Boosteroid sıra isteğini reddetti", code, &v));
        }
        let mut queued = !old;
        let result = (|| -> PResult<(Active,Option<Ticket>)> {
            let mut t = Ticket::default();
            if !old { t.read(&v, app, true, false, 8); }
            let start = now();
            let mut last_poll = start.wrapping_sub(4000);
            let mut last_ping = start.wrapping_sub(5000);
            while !old && t.token.is_empty() && t.id.is_empty() {
                if elapsed(start) > 900_000 { return Err("Sıra süresi doldu.".into()); }
                check()?;
                if let Some(ref mut conn) = qws {
                    if elapsed(last_ping) >= 5000 {
                        let _ = conn.ws.send_text(r#"{"type":"ping"}"#);
                        last_ping = now();
                    }
                    for _ in 0..32 {
                        match conn.ws.poll_text() {
                            Ok(Some(msg)) => {
                                if let Ok(jv) = serde_json::from_str::<Value>(&msg) {
                                    t.read(&jv, app, true, false, 8);
                                }
                            }
                            _ => break,
                        }
                    }
                }
                if t.token.is_empty() && t.id.is_empty() && elapsed(last_poll) >= 4000 {
                    for path in [ACTIVE, LIVE] {
                        check()?;
                        let (c, v) = self.call(path, "")?;
                        if c == 200 { t.read(&v, app, false, false, 8); }
                        if !t.token.is_empty() || !t.id.is_empty() { break; }
                    }
                    last_poll = now();
                }
                if t.token.is_empty() && t.id.is_empty() {
                    wait(150)?;
                }
            }
            drop(qws.take());
            check()?;
            note("Oyun başlatılıyor…");
            if !old && !t.token.is_empty() {
                let post = json!({"appId": app, "sessionToken": t.token}).to_string();
                let (c, v) = self.call("/api/v2/streaming/session/start", &post)?;
                old = legacy(&v);
                if !old {
                    if !(200..300).contains(&c) {
                        return Err(fmt_api_err("Oyun başlatılamadı", c, &v));
                    }
                    queued = false;
                    t = Ticket::default();
                    t.read(&v, app, true, true, 8);
                }
            }
            if old {
                check()?;
                let (c, v) = self.call("/api/v1/streaming/session/start", &body)?;
                if !(200..300).contains(&c) {
                    return Err(fmt_api_err("Oyun başlatılamadı", c, &v));
                }
                queued = false;
                t = Ticket::default();
                t.read(&v, app, true, true, 8);
            }
            if t.id.is_empty() { return Err("Oturum kimliği alınamadı.".into()); }
            queued = false;
            let active=Active { sid: t.id.clone(), app, name: self.game_title() };
            Ok((active,t.into_ready()))
        })();
        drop(qws);
        if queued {
            let _ = self.call("/api/v2/streaming/session/dequeue", "{}");
        }
        result
    }
    fn run(&mut self) -> PResult<()> {
        if let JobKind::End(old) = self.kind.clone() {
            note("Açık oturum kontrol ediliyor…");
            match self.current() {
                Ok(None) => { self.remember(None); return Ok(()); }
                Ok(Some(a)) if a.sid == old.sid => {}
                Ok(Some(_)) => {
                    if self.check_details_closed(&old).unwrap_or(false) {
                        self.remember(None);
                        return Ok(());
                    }
                    return Err(CHANGED.into());
                }
                Err(e) => return Err(e),
            }
            return self.terminate_and_confirm(&old, false);
        }
        let resume_only = match &self.kind {
            JobKind::Play(_, r) => r.clone(),
            JobKind::End(_) => None,
        };
        let target_app = self.app_id();
        note("[1/5] Açık oyun kontrol ediliyor…");
        let found = match self.current() {
            Err(e) if e.starts_with(CHECK) || e.starts_with("Boosteroid bağlantısı kurulamadı") => {
                note("[1/5] Oturum bilgisi tekrar kontrol ediliyor…");
                wait(900)?;
                self.current()?
            }
            other => other?,
        };
        let action = launch_action(found.as_ref(), target_app, resume_only.as_ref(), self.s.last.as_ref()).map_err(String::from);
        self.remember(found.clone());
        check()?;
        let (selected, mut initial) = match action? {
            Action::Resume => {
                note("Açık oyuna dönülüyor…");
                (found.ok_or_else(|| String::from(CHECK))?, None)
            }
            Action::Switch => {
                let old = found.ok_or_else(|| String::from(CHECK))?;
                note("Önceki oyun kapatılıyor…");
                self.terminate_and_confirm(&old, false)?;
                match self.current()? {
                    None => self.allocate()?,
                    Some(a) if a.app == target_app => (a, None),
                    Some(_) => return Err(CHANGED.into()),
                }
            }
            Action::New => self.allocate()?,
        };
        self.remember(Some(selected.clone()));
        let mut last_err: Option<String> = None;
        for i in 0..3 {
            check()?;
            if i > 0 {
                note(&format!("[5/5] Aynı oturuma bağlanılıyor • Deneme {}/3", i+1));
                wait(1500 * i)?;
                let mut snapshot = self.current();
                if matches!(snapshot, Ok(None)) {
                    // A gateway hangup can briefly leave the active list empty.
                    // Recheck once, but never enqueue or resume another session.
                    wait(1500)?;
                    snapshot = self.current();
                }
                let a = match snapshot {
                    Ok(a) => a,
                    Err(e) if e == DENIED || e == LIMITED => return Err(e),
                    Err(e) => return Err(last_err.unwrap_or(e)),
                };
                if let Err(e) = decide(a.as_ref(), target_app, Some(&selected)) {
                    return Err(last_err.unwrap_or_else(|| String::from(e)));
                }
            }
            // A start response can already contain the signed gateway address.
            // Only consume that ticket once; retries always refresh session details.
            let t = match initial.take() {
                Some(t) => t,
                None => match self.details(&selected) {
                    Ok(t) => t,
                    Err(e) if e == DENIED || !retry_stream(&e) => return Err(e),
                    Err(e) => return Err(last_err.unwrap_or(e)),
                },
            };
            let mut term_sent = false;
            let result = stream_native(&t, &self.s, &mut term_sent, i+1);
            match unsafe { play_stopping() } {
                2 => return self.terminate_and_confirm(&selected, term_sent),
                1 => return Err(CANCEL.into()),
                _ => match result {
                    Ok(()) => return Ok(()),
                    Err(e) => {
                        if i == 2 || !retry_stream(&e) {
                            return Err(e);
                        }
                        last_err = Some(e);
                    }
                },
            }
        }
        Err(last_err.unwrap_or_else(|| LOST.into()))
    }
}
