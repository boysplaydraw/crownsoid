//! Standalone WebRTC (ICE/STUN, SDP, DTLS-SRTP, SRTP/SRTCP, H.264 RTP depacketizer)
//! and RFC 6455 WebSocket client for PS4 (no_std + alloc).
use alloc::{format, string::{String, ToString}, vec, vec::Vec};
use core::ffi::c_void;
use serde_json::Value;

pub type R<T> = Result<T, &'static str>;

#[allow(dead_code)]
extern "C" {
    pub fn entropy_bytes(out: *mut u8, len: usize) -> i32;
    pub fn tls_open(fd: i32, host: *const i8, ca_pem: *const u8, ca_len: usize) -> *mut c_void;
    pub fn tls_send(ctx: *mut c_void, buf: *const u8, len: i32) -> i32;
    pub fn tls_recv_nb(ctx: *mut c_void, buf: *mut u8, cap: i32) -> i32;
    pub fn tls_close(ctx: *mut c_void);

    pub fn dtls_new(out_fp_buf: *mut i8, out_fp_cap: i32) -> *mut c_void;
    pub fn dtls_start(ctx: *mut c_void, is_client: i32, now_ms: u32) -> i32;
    pub fn dtls_step(
        ctx: *mut c_void,
        now_ms: u32,
        in_pkt: *const u8,
        in_len: i32,
        out_pkts: *mut u8,
        out_cap: i32,
        out_lens: *mut i32,
        max_pkts: i32,
        out_count: *mut i32,
        expected_fp: *const i8,
    ) -> i32;
    pub fn dtls_export_srtp(
        ctx: *mut c_void,
        out_mat: *mut u8,
        mat_cap: i32,
        out_profile: *mut i32,
    ) -> i32;
    pub fn dtls_free(ctx: *mut c_void);

    pub fn crypto_sha1(in_buf: *const u8, len: usize, out: *mut u8);
    pub fn crypto_hmac_sha1(key: *const u8, klen: usize, in_buf: *const u8, len: usize, out: *mut u8);
    pub fn crypto_aes128_ecb(key: *const u8, in_blk: *const u8, out_blk: *mut u8);
    pub fn crypto_aes128_gcm_dec(
        key: *const u8,
        iv: *const u8,
        aad: *const u8,
        aad_len: usize,
        ct: *const u8,
        ct_len: usize,
        tag: *const u8,
        pt: *mut u8,
    ) -> i32;
    pub fn crypto_aes128_gcm_enc(
        key: *const u8,
        iv: *const u8,
        aad: *const u8,
        aad_len: usize,
        pt: *const u8,
        pt_len: usize,
        ct: *mut u8,
        tag: *mut u8,
    ) -> i32;

    pub fn opus_dec_open() -> *mut c_void;
    pub fn opus_dec_frame(
        handle: *mut c_void,
        pkt: *const u8,
        len: i32,
        pcm: *mut i16,
        max_frames: i32,
        fec: i32,
    ) -> i32;
    pub fn opus_dec_close(handle: *mut c_void);
}

/* =========================== ENCODING HELPERS =========================== */

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

pub fn random_token(n_bytes: usize) -> String {
    let mut buf = vec![0u8; n_bytes];
    unsafe { let _ = entropy_bytes(buf.as_mut_ptr(), n_bytes); }
    const ALPH: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut s = String::with_capacity(n_bytes);
    for b in buf {
        s.push(ALPH[(b as usize) % ALPH.len()] as char);
    }
    s
}

pub fn random_u32() -> u32 {
    let mut b = [0u8; 4];
    unsafe { let _ = entropy_bytes(b.as_mut_ptr(), 4); }
    u32::from_be_bytes(b)
}

pub fn random_u64() -> u64 {
    let mut b = [0u8; 8];
    unsafe { let _ = entropy_bytes(b.as_mut_ptr(), 8); }
    u64::from_be_bytes(b)
}

pub fn format_ipv4_be(ip_be: u32) -> String {
    let b = ip_be.to_ne_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

pub fn parse_ipv4_be(s: &str) -> Option<u32> {
    let addr = s.parse::<core::net::Ipv4Addr>().ok()?;
    Some(u32::from_ne_bytes(addr.octets()))
}

/* =========================== RFC 6455 WEBSOCKET =========================== */

pub fn ws_accept(client_key: &str) -> String {
    let mut buf = Vec::with_capacity(client_key.len() + 36);
    buf.extend_from_slice(client_key.trim().as_bytes());
    buf.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let mut hash = [0u8; 20];
    unsafe { crypto_sha1(buf.as_ptr(), buf.len(), hash.as_mut_ptr()); }
    base64_encode(&hash)
}

pub fn ws_encode_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0f));
    let len = payload.len();
    if len <= 125 {
        out.push(0x80 | len as u8);
    } else if len <= 65535 {
        out.push(0x80 | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
        out.push(b ^ mask[i & 3]);
    }
    out
}

pub struct WsFrameParser {
    buf: Vec<u8>,
    frag: Vec<u8>,
    frag_opcode: u8,
    closed: Option<u16>,
}

pub enum WsEvent {
    Text(String),
    Ping(Vec<u8>),
    Close(u16),
}

impl Default for WsFrameParser {
    fn default() -> Self {
        Self { buf: Vec::new(), frag: Vec::new(), frag_opcode: 0, closed: None }
    }
}

impl WsFrameParser {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }
    pub fn next_event(&mut self) -> R<Option<WsEvent>> {
        if let Some(code) = self.closed {
            return Ok(Some(WsEvent::Close(code)));
        }
        loop {
            if self.buf.len() < 2 {
                return Ok(None);
            }
            let b0 = self.buf[0];
            let b1 = self.buf[1];
            let fin = b0 & 0x80 != 0;
            let opcode = b0 & 0x0f;
            let masked = b1 & 0x80 != 0;
            let mut pos = 2usize;
            let payload_len = match b1 & 0x7f {
                126 => {
                    if self.buf.len() < 4 { return Ok(None); }
                    let n = u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize;
                    pos = 4;
                    n
                }
                127 => {
                    if self.buf.len() < 10 { return Ok(None); }
                    let n = u64::from_be_bytes(self.buf[2..10].try_into().unwrap());
                    if n > 512 * 1024 { return Err("WebSocket çerçevesi çok büyük."); }
                    pos = 10;
                    n as usize
                }
                n => n as usize,
            };
            if payload_len > 512 * 1024 {
                return Err("WebSocket çerçevesi çok büyük.");
            }
            let mask_key = if masked {
                if self.buf.len() < pos + 4 { return Ok(None); }
                let k = [self.buf[pos], self.buf[pos + 1], self.buf[pos + 2], self.buf[pos + 3]];
                pos += 4;
                Some(k)
            } else {
                None
            };
            if self.buf.len() < pos + payload_len {
                return Ok(None);
            }
            let mut payload = self.buf[pos..pos + payload_len].to_vec();
            self.buf.drain(..pos + payload_len);
            if let Some(k) = mask_key {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= k[i & 3];
                }
            }
            match opcode {
                0x8 => {
                    // Never display a free-form close reason, which can include a signed URL.
                    let code = match payload.as_slice() {
                        [] => 1005,
                        [a, b, ..] => u16::from_be_bytes([*a, *b]),
                        _ => return Err("WebSocket kapanış yanıtı geçersiz."),
                    };
                    self.closed = Some(code);
                    return Ok(Some(WsEvent::Close(code)));
                }
                0x9 => return Ok(Some(WsEvent::Ping(payload))),
                0xA => continue,
                0x1 | 0x2 => {
                    if fin {
                        if opcode == 0x1 {
                            let s = String::from_utf8(payload).map_err(|_| "WebSocket UTF-8 hatası.")?;
                            return Ok(Some(WsEvent::Text(s)));
                        }
                        continue;
                    }
                    self.frag_opcode = opcode;
                    self.frag = payload;
                }
                0x0 => {
                    if self.frag.len() + payload.len() > 512 * 1024 {
                        return Err("WebSocket mesajı çok büyük.");
                    }
                    self.frag.extend_from_slice(&payload);
                    if fin {
                        let op = self.frag_opcode;
                        let data = core::mem::take(&mut self.frag);
                        self.frag_opcode = 0;
                        if op == 0x1 {
                            let s = String::from_utf8(data).map_err(|_| "WebSocket UTF-8 hatası.")?;
                            return Ok(Some(WsEvent::Text(s)));
                        }
                    }
                }
                _ => continue,
            }
        }
    }
}

pub struct WsClient {
    tls: *mut c_void,
    parser: WsFrameParser,
}

fn upgrade_status(first: &str) -> Result<u16, String> {
    let mut parts = first.split_ascii_whitespace();
    let version = parts.next();
    let code = parts.next().unwrap_or("");
    if matches!(version, Some("HTTP/1.1" | "HTTP/1.0")) && code.len() == 3 && code.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(n @ 100..=599) = code.parse::<u16>() { return Ok(n); }
    }
    Err("WebSocket HTTP yanıtı geçersiz.".into())
}

impl Drop for WsClient {
    fn drop(&mut self) {
        if !self.tls.is_null() {
            unsafe { tls_close(self.tls); }
            self.tls = core::ptr::null_mut();
        }
    }
}

impl WsClient {
    pub fn handshake(
        tls: *mut c_void,
        host_header: &str,
        path: &str,
        pause: impl Fn(i32),
        ticks_fn: impl Fn() -> u32,
    ) -> Result<Self, String> {
        if tls.is_null() {
            return Err(String::from("TLS bağlantısı açılamadı."));
        }
        let mut nonce = [0u8; 16];
        if unsafe { entropy_bytes(nonce.as_mut_ptr(), 16) } < 0 {
            unsafe { tls_close(tls); }
            return Err(String::from("Güvenli anahtar üretilemedi."));
        }
        let key = base64_encode(&nonce);
        let expected = ws_accept(&key);
        let req = format!(
            "GET {path} HTTP/1.1\r\n\
             Host: {host_header}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\n\
             Sec-WebSocket-Version: 13\r\n\
             Origin: https://cloud.boosteroid.com\r\n\
             User-Agent: Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)\r\n\r\n"
        );
        let mut ws = Self { tls, parser: WsFrameParser::default() };
        if unsafe { tls_send(ws.tls, req.as_ptr(), req.len() as i32) } <= 0 {
            return Err(String::from("Yayın kontrol soketine yazılamadı."));
        }

        let mut hdr = Vec::new();
        let mut tmp = vec![0u8; 2048];
        let start = ticks_fn();
        loop {
            let n = unsafe { tls_recv_nb(ws.tls, tmp.as_mut_ptr(), tmp.len() as i32) };
            if n > 0 {
                hdr.extend_from_slice(&tmp[..n as usize]);
                if hdr.len() > 16384 {
                    return Err(String::from("WebSocket yanıtı çok büyük."));
                }
                if let Some(pos) = hdr.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = core::str::from_utf8(&hdr[..pos]).map_err(|_| String::from("WebSocket yanıtı geçersiz."))?;
                    let first = head.lines().next().unwrap_or("");
                    let code = upgrade_status(first)?;
                    if code != 101 {
                        return Err(format!("Yayın sunucusu WebSocket bağlantısını reddetti (HTTP {code})."));
                    }
                    let mut ok = false;
                    for line in head.lines().skip(1) {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("sec-websocket-accept") && v.trim() == expected {
                                ok = true;
                            }
                        }
                    }
                    if !ok {
                        return Err(String::from("WebSocket güvenlik doğrulaması başarısız."));
                    }
                    let rest = &hdr[pos + 4..];
                    if !rest.is_empty() {
                        ws.parser.push(rest);
                    }
                    return Ok(ws);
                }
            } else if n == -1 {
                if ticks_fn().wrapping_sub(start) > 12_000 {
                    return Err(String::from("WebSocket el sıkışması zaman aşımına uğradı."));
                }
                pause(5);
            } else {
                return Err(String::from("WebSocket el sıkışması kesildi."));
            }
        }
    }

    pub fn send_text(&self, text: &str) -> R<()> {
        let mut mask = [0u8; 4];
        unsafe { let _ = entropy_bytes(mask.as_mut_ptr(), 4); }
        let frame = ws_encode_frame(0x1, text.as_bytes(), mask);
        if unsafe { tls_send(self.tls, frame.as_ptr(), frame.len() as i32) } <= 0 {
            Err("Kontrol kanalı yazma hatası.")
        } else {
            Ok(())
        }
    }

    pub fn send_close(&self) {
        let mut mask = [0u8; 4];
        unsafe { let _ = entropy_bytes(mask.as_mut_ptr(), 4); }
        let frame = ws_encode_frame(0x8, &1000u16.to_be_bytes(), mask);
        unsafe { let _ = tls_send(self.tls, frame.as_ptr(), frame.len() as i32); }
    }

    fn send_pong(&self, data: &[u8]) {
        let mut mask = [0u8; 4];
        unsafe { let _ = entropy_bytes(mask.as_mut_ptr(), 4); }
        let frame = ws_encode_frame(0xA, data, mask);
        unsafe { let _ = tls_send(self.tls, frame.as_ptr(), frame.len() as i32); }
    }

    pub fn poll_text(&mut self) -> Result<Option<String>, String> {
        // Drain buffered frames before another TLS read, including the last frame before EOF.
        let mut reads = 0;
        let mut tmp = [0u8; 8192];
        loop {
            match self.parser.next_event()? {
                Some(WsEvent::Text(s)) => return Ok(Some(s)),
                Some(WsEvent::Ping(p)) => self.send_pong(&p),
                Some(WsEvent::Close(code)) => return Err(format!("Kontrol kanalı kapandı (WS {code}).")),
                None if reads == 8 => return Ok(None),
                None => {
                    reads += 1;
                    let n = unsafe { tls_recv_nb(self.tls, tmp.as_mut_ptr(), tmp.len() as i32) };
                    match n {
                        1.. => self.parser.push(&tmp[..n as usize]),
                        -1 => return Ok(None),
                        0 => return Err("Kontrol bağlantısı kapandı (EOF).".into()),
                        _ => return Err("Kontrol kanalı TLS okuma hatası.".into()),
                    }
                }
            }
        }
    }
}

/* =========================== RFC 5389 / 8445 STUN & ICE =========================== */

pub const STUN_COOKIE: u32 = 0x2112_a442;
pub const STUN_BINDING_REQ: u16 = 0x0001;
pub const STUN_BINDING_OK: u16 = 0x0101;
const ATTR_MAPPED_ADDR: u16 = 0x0001;
const ATTR_USERNAME: u16 = 0x0006;
const ATTR_MSG_INTEGRITY: u16 = 0x0008;
const ATTR_XOR_MAPPED: u16 = 0x0020;
const ATTR_PRIORITY: u16 = 0x0024;
const ATTR_USE_CANDIDATE: u16 = 0x0025;
const ATTR_FINGERPRINT: u16 = 0x8028;
const ATTR_ICE_CONTROLLING: u16 = 0x802a;

fn push_attr(pkt: &mut Vec<u8>, kind: u16, val: &[u8]) {
    pkt.extend_from_slice(&kind.to_be_bytes());
    pkt.extend_from_slice(&(val.len() as u16).to_be_bytes());
    pkt.extend_from_slice(val);
    let pad = (4 - (val.len() & 3)) & 3;
    for _ in 0..pad {
        pkt.push(0);
    }
}

fn finish_stun_integrity_and_fp(pkt: &mut Vec<u8>, pwd: Option<&str>) {
    if let Some(key) = pwd {
        let len_with_mi = (pkt.len() - 20 + 24) as u16;
        pkt[2..4].copy_from_slice(&len_with_mi.to_be_bytes());
        let mut mac = [0u8; 20];
        unsafe { crypto_hmac_sha1(key.as_ptr(), key.len(), pkt.as_ptr(), pkt.len(), mac.as_mut_ptr()); }
        push_attr(pkt, ATTR_MSG_INTEGRITY, &mac);
    }
    let len_with_fp = (pkt.len() - 20 + 8) as u16;
    pkt[2..4].copy_from_slice(&len_with_fp.to_be_bytes());
    let fp = crc32(pkt) ^ 0x5354_554e;
    push_attr(pkt, ATTR_FINGERPRINT, &fp.to_be_bytes());
}

pub fn build_stun_request(
    tx_id: [u8; 12],
    username: Option<&str>,
    remote_pwd: Option<&str>,
    priority: Option<u32>,
    tie_breaker: Option<u64>,
    use_candidate: bool,
) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(128);
    pkt.extend_from_slice(&STUN_BINDING_REQ.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_id);
    if let Some(u) = username {
        push_attr(&mut pkt, ATTR_USERNAME, u.as_bytes());
    }
    if let Some(p) = priority {
        push_attr(&mut pkt, ATTR_PRIORITY, &p.to_be_bytes());
    }
    if let Some(tb) = tie_breaker {
        push_attr(&mut pkt, ATTR_ICE_CONTROLLING, &tb.to_be_bytes());
    }
    if use_candidate {
        push_attr(&mut pkt, ATTR_USE_CANDIDATE, &[]);
    }
    if remote_pwd.is_some() {
        finish_stun_integrity_and_fp(&mut pkt, remote_pwd);
    } else {
        let len = (pkt.len() - 20) as u16;
        pkt[2..4].copy_from_slice(&len.to_be_bytes());
    }
    pkt
}

pub fn build_stun_response(
    tx_id: [u8; 12],
    mapped_ip_be: u32,
    mapped_port: u16,
    local_pwd: &str,
) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(96);
    pkt.extend_from_slice(&STUN_BINDING_OK.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_id);
    let mut xma = [0u8; 8];
    xma[1] = 1; // IPv4
    let xport = mapped_port ^ ((STUN_COOKIE >> 16) as u16);
    xma[2..4].copy_from_slice(&xport.to_be_bytes());
    let ip_octets = mapped_ip_be.to_ne_bytes();
    let cookie = STUN_COOKIE.to_be_bytes();
    for i in 0..4 {
        xma[4 + i] = ip_octets[i] ^ cookie[i];
    }
    push_attr(&mut pkt, ATTR_XOR_MAPPED, &xma);
    finish_stun_integrity_and_fp(&mut pkt, Some(local_pwd));
    pkt
}

pub struct StunPacket {
    pub msg_type: u16,
    pub tx_id: [u8; 12],
    pub mapped_ip_be: Option<u32>,
    pub mapped_port: Option<u16>,
    pub username: Option<String>,
}

pub fn parse_stun(pkt: &[u8]) -> Option<StunPacket> {
    if pkt.len() < 20 || pkt[0] & 0xc0 != 0 {
        return None;
    }
    let msg_type = u16::from_be_bytes([pkt[0], pkt[1]]);
    let msg_len = u16::from_be_bytes([pkt[2], pkt[3]]) as usize;
    let cookie = u32::from_be_bytes(pkt[4..8].try_into().ok()?);
    if cookie != STUN_COOKIE || 20 + msg_len > pkt.len() {
        return None;
    }
    let mut tx_id = [0u8; 12];
    tx_id.copy_from_slice(&pkt[8..20]);
    let mut mapped_ip_be = None;
    let mut mapped_port = None;
    let mut username = None;

    let mut pos = 20usize;
    let end = 20 + msg_len;
    while pos + 4 <= end {
        let kind = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let len = u16::from_be_bytes([pkt[pos + 2], pkt[pos + 3]]) as usize;
        pos += 4;
        if pos + len > end {
            break;
        }
        let val = &pkt[pos..pos + len];
        match kind {
            ATTR_XOR_MAPPED if len >= 8 && val[1] == 1 => {
                let port = u16::from_be_bytes([val[2], val[3]]) ^ ((STUN_COOKIE >> 16) as u16);
                let c = STUN_COOKIE.to_be_bytes();
                let ip = [val[4] ^ c[0], val[5] ^ c[1], val[6] ^ c[2], val[7] ^ c[3]];
                mapped_ip_be = Some(u32::from_ne_bytes(ip));
                mapped_port = Some(port);
            }
            ATTR_MAPPED_ADDR if mapped_ip_be.is_none() && len >= 8 && val[1] == 1 => {
                let port = u16::from_be_bytes([val[2], val[3]]);
                let ip = [val[4], val[5], val[6], val[7]];
                mapped_ip_be = Some(u32::from_ne_bytes(ip));
                mapped_port = Some(port);
            }
            ATTR_USERNAME => {
                if let Ok(s) = core::str::from_utf8(val) {
                    username = Some(s.to_string());
                }
            }
            _ => {}
        }
        pos += (len + 3) & !3;
    }
    Some(StunPacket { msg_type, tx_id, mapped_ip_be, mapped_port, username })
}

#[derive(Clone, Debug, PartialEq)]
pub struct IceCandidate {
    pub ip_be: u32,
    pub port: u16,
    pub typ: String,
    pub line: String,
}

pub fn make_host_candidate(ip_be: u32, port: u16) -> IceCandidate {
    let ip = format_ipv4_be(ip_be);
    let line = format!("candidate:1 1 UDP 2130706431 {ip} {port} typ host");
    IceCandidate { ip_be, port, typ: "host".into(), line }
}

pub fn make_srflx_candidate(ip_be: u32, port: u16, raddr_be: u32, rport: u16) -> IceCandidate {
    let ip = format_ipv4_be(ip_be);
    let rip = format_ipv4_be(raddr_be);
    let line = format!("candidate:2 1 UDP 1694498815 {ip} {port} typ srflx raddr {rip} rport {rport}");
    IceCandidate { ip_be, port, typ: "srflx".into(), line }
}

pub fn parse_candidate_line(raw: &str) -> Option<IceCandidate> {
    let line = raw.trim().strip_prefix("a=").unwrap_or(raw.trim());
    let rest = line.strip_prefix("candidate:")?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 8 {
        return None;
    }
    let component: u32 = parts[1].parse().ok()?;
    if component != 1 || !parts[2].eq_ignore_ascii_case("udp") {
        return None;
    }
    let ip_be = parse_ipv4_be(parts[4])?;
    let port: u16 = parts[5].parse().ok()?;
    if port == 0 || ip_be == 0 {
        return None;
    }
    let typ = if parts[6] == "typ" { parts[7].to_ascii_lowercase() } else { "host".into() };
    Some(IceCandidate { ip_be, port, typ, line: format!("candidate:{rest}") })
}

pub fn add_remote_candidates(v:&Value, list:&mut Vec<IceCandidate>, depth:u8) {
    if depth==0 || list.len()>=32 {return;}
    if let Some(line)=v.as_str() {
        if let Some(c)=parse_candidate_line(line) {
            if !list.iter().any(|old| old.ip_be==c.ip_be && old.port==c.port) {list.push(c);}
        }
    } else if let Some(arr)=v.as_array() {
        for item in arr {add_remote_candidates(item,list,depth-1);}
    } else if let Some(obj)=v.as_object() {
        for key in ["candidate","candidates","iceCandidates","iceCandidate","ice_candidates","ice_candidate","data","result","items","answer"] {
            if let Some(child)=obj.get(key){add_remote_candidates(child,list,depth-1);}
        }
    }
}

// All gateway calls are synchronous on PS4. Space them out so UDP checks and
// WebSocket traffic get a turn between requests, even when the gateway is slow.
pub const ICE_TIMEOUT_MS: u32 = 25_000;
#[derive(Debug, PartialEq)]
pub enum IceAction { Poll, Publish(usize) }

#[derive(Default)]
pub struct IceExchange {
    next_poll: u32,
    next_http: u32,
    published: usize,
    failures: u8,
    pub errors: u32,
}
impl IceExchange {
    pub fn new(has_remote: bool) -> Self {
        // Give the first check a chance to complete before a blocking HTTPS call.
        Self { next_http: if has_remote { 180 } else { 0 }, ..Self::default() }
    }
    pub fn next(&self, elapsed: u32, local_count: usize) -> Option<IceAction> {
        if elapsed < self.next_http || elapsed >= ICE_TIMEOUT_MS { return None; }
        if elapsed >= self.next_poll { return Some(IceAction::Poll); }
        (self.published < local_count * 2).then_some(IceAction::Publish(self.published))
    }

    pub fn completed(&mut self, action: IceAction, elapsed: u32, success: bool, has_remote: bool) {
        self.next_http = elapsed + 180;
        if !success { self.errors += 1; }
        match action {
            IceAction::Publish(_) => self.published += 1,
            IceAction::Poll => {
                self.failures = if success { 0 } else { (self.failures + 1).min(3) };
                let delay = if !success { 500 << self.failures }
                    else if !has_remote { 750 }
                    else if elapsed < 5_000 { 1200 }
                    else { 2500 };
                self.next_poll = elapsed + delay;
            }
        }
    }
}

// Only authenticated ICE checks may select the DTLS peer. A discovery server
// can return a late binding response on the same UDP socket.
pub fn ice_packet(pkt:&[u8],local_pwd:&str,remote_pwd:&str,expected_user:&str)->Option<StunPacket>{
    let parsed=parse_stun(pkt)?;
    let key=match parsed.msg_type{
        STUN_BINDING_REQ if parsed.username.as_deref()==Some(expected_user)=>local_pwd,
        STUN_BINDING_OK=>remote_pwd,
        _=>return None,
    };
    if key.is_empty() || pkt.len()!=20+u16::from_be_bytes([pkt[2],pkt[3]]) as usize{return None;}
    let mut pos=20;
    let mut valid_user=false;
    while pos+4<=pkt.len(){
        let kind=u16::from_be_bytes([pkt[pos],pkt[pos+1]]);
        let len=u16::from_be_bytes([pkt[pos+2],pkt[pos+3]]) as usize;
        let value=pkt.get(pos+4..pos+4+len)?;
        if kind==ATTR_USERNAME {valid_user=value==expected_user.as_bytes();}
        if kind==ATTR_MSG_INTEGRITY {
            if len!=20 || (parsed.msg_type==STUN_BINDING_REQ && !valid_user){return None;}
            let mut signed=pkt[..pos].to_vec();
            signed[2..4].copy_from_slice(&((pos+4) as u16).to_be_bytes());
            let mut mac=[0u8;20];
            unsafe{crypto_hmac_sha1(key.as_ptr(),key.len(),signed.as_ptr(),signed.len(),mac.as_mut_ptr());}
            return ct_eq(&mac,value).then_some(parsed);
        }
        pos+=4+((len+3)&!3);
    }
    None
}

// Each attempt probes at most two service endpoints per protocol. Advance to
// unused endpoints on reconnect without adding DNS work to the first attempt.
fn select_servers<T>(out: &mut Vec<T>, attempt: u32) {
    if !out.is_empty() {
        let start = (attempt.saturating_sub(1) as usize * 2) % out.len();
        out.rotate_left(start);
        out.truncate(2);
    }
}

pub fn parse_ice_servers(v: &Value, attempt: u32) -> Vec<(String, u16)> {
    fn walk(val: &Value, out: &mut Vec<(String, u16)>, depth: u8) {
        if depth == 0 || out.len() >= 12 {
            return;
        }
        if let Some(arr) = val.as_array() {
            for item in arr {
                walk(item, out, depth - 1);
            }
            return;
        }
        if let Some(s) = val.as_str() {
            let trimmed = s.trim();
            let lower = trimmed.to_ascii_lowercase();
            let rest = if let Some(r) = lower.strip_prefix("stun:") {
                &trimmed[5..5 + r.len()]
            } else {
                return;
            };
            let rest = rest.trim_start_matches('/').split('?').next().unwrap_or("").trim_end_matches('/');
            if rest.is_empty() || rest.contains('/') || rest.contains('@') {
                return;
            }
            let (host, port) = match rest.rsplit_once(':') {
                Some((h, p)) => (h, p.parse::<u16>().unwrap_or(3478)),
                None => (rest, 3478),
            };
            if !host.is_empty() && port > 0 && !out.iter().any(|(h, p)| h.eq_ignore_ascii_case(host) && *p == port) {
                out.push((host.into(), port));
            }
            return;
        }
        if let Some(obj) = val.as_object() {
            for k in ["urls", "url", "uri", "iceServers", "ice_servers", "servers", "data", "iceConfig", "rtcConfiguration"] {
                if let Some(child) = obj.get(k) {
                    walk(child, out, depth - 1);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(v, &mut out, 8);
    // Bound DNS work and reserve two of the four probes for fallback servers.
    select_servers(&mut out, attempt);
    for (h, p) in [("stun.l.google.com", 19302u16), ("stun2.l.google.com", 19302u16)] {
        if !out.iter().any(|(eh, ep)| eh.eq_ignore_ascii_case(h) && *ep == p) {
            out.push((h.into(), p));
        }
    }
    out
}

/* =========================== RFC 1321 MD5 & RFC 5766 TURN =========================== */

pub const TURN_ALLOCATE_REQ: u16 = 0x0003;
pub const TURN_ALLOCATE_OK: u16 = 0x0103;
pub const TURN_ALLOCATE_ERR: u16 = 0x0113;
pub const TURN_REFRESH_REQ: u16 = 0x0004;
pub const TURN_CREATE_PERM_REQ: u16 = 0x0008;
pub const TURN_SEND_IND: u16 = 0x0016;
pub const TURN_DATA_IND: u16 = 0x0017;

const ATTR_ERROR_CODE: u16 = 0x0009;
const ATTR_LIFETIME: u16 = 0x000d;
const ATTR_XOR_PEER_ADDR: u16 = 0x0012;
const ATTR_DATA: u16 = 0x0013;
const ATTR_REALM: u16 = 0x0014;
const ATTR_NONCE: u16 = 0x0015;
const ATTR_XOR_RELAYED_ADDR: u16 = 0x0016;
const ATTR_REQUESTED_TRANSPORT: u16 = 0x0019;

#[derive(Clone, Debug, PartialEq)]
pub struct TurnServer {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub credential: String,
}

pub fn parse_turn_servers(v: &Value, attempt: u32) -> Vec<TurnServer> {
    fn walk(val: &Value, user: &str, pass: &str, out: &mut Vec<TurnServer>, depth: u8) {
        if depth == 0 || out.len() >= 4 {
            return;
        }
        if let Some(arr) = val.as_array() {
            for item in arr {
                walk(item, user, pass, out, depth - 1);
            }
            return;
        }
        if let Some(s) = val.as_str() {
            if user.is_empty() || pass.is_empty() {
                return;
            }
            let trimmed = s.trim();
            let lower = trimmed.to_ascii_lowercase();
            let Some(rest_len) = lower.strip_prefix("turn:").map(str::len) else {
                return;
            };
            let after_scheme = &trimmed[5..5 + rest_len];
            let (host_part, query) = match after_scheme.split_once('?') {
                Some((h, q)) => (h, q.to_ascii_lowercase()),
                None => (after_scheme, String::new()),
            };
            if query.contains("transport=tcp") {
                return;
            }
            let host_part = host_part.trim_start_matches('/').trim_end_matches('/');
            if host_part.is_empty() || host_part.contains('/') || host_part.contains('@') {
                return;
            }
            let (host, port) = match host_part.rsplit_once(':') {
                Some((h, p)) => (h, p.parse::<u16>().unwrap_or(3478)),
                None => (host_part, 3478),
            };
            if !host.is_empty()
                && port > 0
                && !out.iter().any(|t| t.host.eq_ignore_ascii_case(host) && t.port == port)
            {
                out.push(TurnServer {
                    host: host.into(),
                    port,
                    username: user.into(),
                    credential: pass.into(),
                });
            }
            return;
        }
        if let Some(obj) = val.as_object() {
            let u = obj.get("username").or_else(|| obj.get("user")).and_then(Value::as_str).unwrap_or(user);
            let p = obj.get("credential").or_else(|| obj.get("password")).and_then(Value::as_str).unwrap_or(pass);
            for k in ["urls", "url", "uri", "iceServers", "ice_servers", "servers", "data", "iceConfig", "rtcConfiguration"] {
                if let Some(child) = obj.get(k) {
                    walk(child, u, p, out, depth - 1);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(v, "", "", &mut out, 8);
    select_servers(&mut out, attempt);
    out
}

pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0): (u32, u32, u32, u32) = (0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let tmp = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(tmp.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

pub fn turn_long_term_key(user: &str, realm: &str, pass: &str) -> [u8; 16] {
    md5(format!("{user}:{realm}:{pass}").as_bytes())
}

fn finish_stun_key_integrity_and_fp(pkt: &mut Vec<u8>, key: &[u8]) {
    let len_with_mi = (pkt.len() - 20 + 24) as u16;
    pkt[2..4].copy_from_slice(&len_with_mi.to_be_bytes());
    let mut mac = [0u8; 20];
    unsafe { crypto_hmac_sha1(key.as_ptr(), key.len(), pkt.as_ptr(), pkt.len(), mac.as_mut_ptr()); }
    push_attr(pkt, ATTR_MSG_INTEGRITY, &mac);
    let len_with_fp = (pkt.len() - 20 + 8) as u16;
    pkt[2..4].copy_from_slice(&len_with_fp.to_be_bytes());
    let fp = crc32(pkt) ^ 0x5354_554e;
    push_attr(pkt, ATTR_FINGERPRINT, &fp.to_be_bytes());
}

fn encode_xor_addr(ip_be: u32, port: u16) -> [u8; 8] {
    let mut xma = [0u8; 8];
    xma[1] = 1; // IPv4
    let xport = port ^ ((STUN_COOKIE >> 16) as u16);
    xma[2..4].copy_from_slice(&xport.to_be_bytes());
    let ip_octets = ip_be.to_ne_bytes();
    let cookie = STUN_COOKIE.to_be_bytes();
    for i in 0..4 {
        xma[4 + i] = ip_octets[i] ^ cookie[i];
    }
    xma
}

fn decode_xor_addr(val: &[u8]) -> Option<(u32, u16)> {
    if val.len() < 8 || val[1] != 1 {
        return None;
    }
    let port = u16::from_be_bytes([val[2], val[3]]) ^ ((STUN_COOKIE >> 16) as u16);
    let c = STUN_COOKIE.to_be_bytes();
    let ip = [val[4] ^ c[0], val[5] ^ c[1], val[6] ^ c[2], val[7] ^ c[3]];
    Some((u32::from_ne_bytes(ip), port))
}

pub fn make_relay_candidate(ip_be: u32, port: u16, raddr_be: u32, rport: u16) -> IceCandidate {
    let ip = format_ipv4_be(ip_be);
    let rip = format_ipv4_be(raddr_be);
    let line = format!("candidate:3 1 UDP 16777215 {ip} {port} typ relay raddr {rip} rport {rport}");
    IceCandidate { ip_be, port, typ: "relay".into(), line }
}

pub fn build_turn_allocate(
    tx_id: [u8; 12],
    auth: Option<(&str, &str, &str, &[u8; 16])>,
) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(192);
    pkt.extend_from_slice(&TURN_ALLOCATE_REQ.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_id);
    push_attr(&mut pkt, ATTR_REQUESTED_TRANSPORT, &[17, 0, 0, 0]);
    if let Some((user, realm, nonce, key)) = auth {
        push_attr(&mut pkt, ATTR_USERNAME, user.as_bytes());
        push_attr(&mut pkt, ATTR_REALM, realm.as_bytes());
        push_attr(&mut pkt, ATTR_NONCE, nonce.as_bytes());
        finish_stun_key_integrity_and_fp(&mut pkt, key);
    } else {
        let len = (pkt.len() - 20) as u16;
        pkt[2..4].copy_from_slice(&len.to_be_bytes());
    }
    pkt
}

pub fn build_turn_create_permission(
    tx_id: [u8; 12],
    peer_ip_be: u32,
    peer_port: u16,
    user: &str,
    realm: &str,
    nonce: &str,
    key: &[u8; 16],
) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(192);
    pkt.extend_from_slice(&TURN_CREATE_PERM_REQ.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_id);
    let xpeer = encode_xor_addr(peer_ip_be, peer_port);
    push_attr(&mut pkt, ATTR_XOR_PEER_ADDR, &xpeer);
    push_attr(&mut pkt, ATTR_USERNAME, user.as_bytes());
    push_attr(&mut pkt, ATTR_REALM, realm.as_bytes());
    push_attr(&mut pkt, ATTR_NONCE, nonce.as_bytes());
    finish_stun_key_integrity_and_fp(&mut pkt, key);
    pkt
}

pub fn build_turn_refresh(
    tx_id: [u8; 12],
    lifetime_sec: u32,
    user: &str,
    realm: &str,
    nonce: &str,
    key: &[u8; 16],
) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(192);
    pkt.extend_from_slice(&TURN_REFRESH_REQ.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_id);
    push_attr(&mut pkt, ATTR_LIFETIME, &lifetime_sec.to_be_bytes());
    push_attr(&mut pkt, ATTR_USERNAME, user.as_bytes());
    push_attr(&mut pkt, ATTR_REALM, realm.as_bytes());
    push_attr(&mut pkt, ATTR_NONCE, nonce.as_bytes());
    finish_stun_key_integrity_and_fp(&mut pkt, key);
    pkt
}

pub fn build_turn_send_ind(peer_ip_be: u32, peer_port: u16, payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(40 + payload.len());
    pkt.extend_from_slice(&TURN_SEND_IND.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    pkt.extend_from_slice(&[0u8; 12]);
    let xpeer = encode_xor_addr(peer_ip_be, peer_port);
    push_attr(&mut pkt, ATTR_XOR_PEER_ADDR, &xpeer);
    push_attr(&mut pkt, ATTR_DATA, payload);
    let len = (pkt.len() - 20) as u16;
    pkt[2..4].copy_from_slice(&len.to_be_bytes());
    pkt
}

pub struct TurnReply {
    pub msg_type: u16,
    pub tx_id: [u8; 12],
    pub error_code: u16,
    pub realm: Option<String>,
    pub nonce: Option<String>,
    pub relayed_ip_be: Option<u32>,
    pub relayed_port: Option<u16>,
}

pub fn parse_turn_reply(pkt: &[u8]) -> Option<TurnReply> {
    if pkt.len() < 20 || pkt[0] & 0xc0 != 0 {
        return None;
    }
    let msg_type = u16::from_be_bytes([pkt[0], pkt[1]]);
    let msg_len = u16::from_be_bytes([pkt[2], pkt[3]]) as usize;
    let cookie = u32::from_be_bytes(pkt[4..8].try_into().ok()?);
    if cookie != STUN_COOKIE || 20 + msg_len > pkt.len() {
        return None;
    }
    let mut tx_id = [0u8; 12];
    tx_id.copy_from_slice(&pkt[8..20]);
    let mut error_code = 0u16;
    let mut realm = None;
    let mut nonce = None;
    let mut relayed_ip_be = None;
    let mut relayed_port = None;

    let mut pos = 20usize;
    let end = 20 + msg_len;
    while pos + 4 <= end {
        let kind = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let len = u16::from_be_bytes([pkt[pos + 2], pkt[pos + 3]]) as usize;
        pos += 4;
        if pos + len > end {
            break;
        }
        let val = &pkt[pos..pos + len];
        match kind {
            ATTR_ERROR_CODE if len >= 4 => {
                let class = (val[2] & 0x07) as u16;
                let number = val[3] as u16;
                error_code = class * 100 + number;
            }
            ATTR_REALM => {
                if let Ok(s) = core::str::from_utf8(val) {
                    realm = Some(s.into());
                }
            }
            ATTR_NONCE => {
                if let Ok(s) = core::str::from_utf8(val) {
                    nonce = Some(s.into());
                }
            }
            ATTR_XOR_RELAYED_ADDR => {
                if let Some((ip, port)) = decode_xor_addr(val) {
                    relayed_ip_be = Some(ip);
                    relayed_port = Some(port);
                }
            }
            _ => {}
        }
        pos += (len + 3) & !3;
    }
    Some(TurnReply { msg_type, tx_id, error_code, realm, nonce, relayed_ip_be, relayed_port })
}

pub fn parse_turn_data_ind(pkt: &[u8]) -> Option<(u32, u16, &[u8])> {
    if pkt.len() < 20 || pkt[0] & 0xc0 != 0 {
        return None;
    }
    let msg_type = u16::from_be_bytes([pkt[0], pkt[1]]);
    if msg_type != TURN_DATA_IND {
        return None;
    }
    let msg_len = u16::from_be_bytes([pkt[2], pkt[3]]) as usize;
    let cookie = u32::from_be_bytes(pkt[4..8].try_into().ok()?);
    if cookie != STUN_COOKIE || 20 + msg_len > pkt.len() {
        return None;
    }
    let mut peer: Option<(u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    let mut pos = 20usize;
    let end = 20 + msg_len;
    while pos + 4 <= end {
        let kind = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let len = u16::from_be_bytes([pkt[pos + 2], pkt[pos + 3]]) as usize;
        pos += 4;
        if pos + len > end {
            break;
        }
        let val = &pkt[pos..pos + len];
        match kind {
            ATTR_XOR_PEER_ADDR => peer = decode_xor_addr(val),
            ATTR_DATA => data = Some(val),
            _ => {}
        }
        pos += (len + 3) & !3;
    }
    match (peer, data) {
        (Some((ip, port)), Some(slice)) => Some((ip, port, slice)),
        _ => None,
    }
}

/* =========================== RFC 8829 SDP =========================== */

#[derive(Clone, Debug)]
pub struct RemoteSdp {
    pub ice_ufrag: String,
    pub ice_pwd: String,
    pub fingerprint: String,
    pub setup_active: bool,
    pub opus_pt: u8,
    pub h264_pt: u8,
    pub video_ssrc: Option<u32>,
    pub candidates: Vec<IceCandidate>,
}

pub fn build_offer(
    ufrag: &str,
    pwd: &str,
    fingerprint: &str,
    fps: u32,
    mbps: u32,
    local_candidates: &[IceCandidate],
) -> String {
    let mut cand_lines = String::new();
    for c in local_candidates {
        cand_lines.push_str("a=");
        cand_lines.push_str(&c.line);
        cand_lines.push_str("\r\n");
    }
    cand_lines.push_str("a=end-of-candidates\r\n");
    let bw = mbps * 1000;
    format!(
        "v=0\r\n\
         o=- 1 2 IN IP4 127.0.0.1\r\n\
         s=-\r\n\
         t=0 0\r\n\
         a=group:BUNDLE 0 1\r\n\
         a=ice-options:trickle\r\n\
         m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n\
         c=IN IP4 0.0.0.0\r\n\
         a=ice-ufrag:{ufrag}\r\n\
         a=ice-pwd:{pwd}\r\n\
         a=fingerprint:sha-256 {fingerprint}\r\n\
         a=setup:actpass\r\n\
         a=mid:0\r\n\
         a=recvonly\r\n\
         a=rtcp-mux\r\n\
         a=rtpmap:111 opus/48000/2\r\n\
         a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;maxaveragebitrate=128000\r\n\
         {cand_lines}\
         m=video 9 UDP/TLS/RTP/SAVPF 96\r\n\
         c=IN IP4 0.0.0.0\r\n\
         b=AS:{bw}\r\n\
         a=ice-ufrag:{ufrag}\r\n\
         a=ice-pwd:{pwd}\r\n\
         a=fingerprint:sha-256 {fingerprint}\r\n\
         a=setup:actpass\r\n\
         a=mid:1\r\n\
         a=recvonly\r\n\
         a=rtcp-mux\r\n\
         a=framerate:{fps}\r\n\
         a=rtpmap:96 H264/90000\r\n\
         a=rtcp-fb:96 nack\r\n\
         a=rtcp-fb:96 nack pli\r\n\
         a=rtcp-fb:96 ccm fir\r\n\
         a=fmtp:96 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f\r\n\
         {cand_lines}"
    )
}

pub fn parse_answer(sdp: &str) -> R<RemoteSdp> {
    if !sdp.starts_with("v=0") {
        return Err("WebRTC SDP yanıtı geçersiz.");
    }
    let mut ice_ufrag = String::new();
    let mut ice_pwd = String::new();
    let mut fingerprint = String::new();
    let mut setup_active = false;
    let mut opus_pt = 111u8;
    let mut h264_pt = 96u8;
    let mut video_ssrc = None;
    let mut candidates = Vec::new();
    let mut section = "";

    for raw in sdp.lines() {
        let line = raw.trim();
        if let Some(m) = line.strip_prefix("m=") {
            section = m.split_whitespace().next().unwrap_or("");
            continue;
        }
        if let Some(v) = line.strip_prefix("a=ice-ufrag:") {
            if ice_ufrag.is_empty() { ice_ufrag = v.trim().into(); }
        } else if let Some(v) = line.strip_prefix("a=ice-pwd:") {
            if ice_pwd.is_empty() { ice_pwd = v.trim().into(); }
        } else if let Some(v) = line.strip_prefix("a=fingerprint:") {
            let mut parts = v.split_whitespace();
            let alg = parts.next().unwrap_or("");
            let fp = parts.next().unwrap_or("");
            if alg.eq_ignore_ascii_case("sha-256") && fingerprint.is_empty() && !fp.is_empty() {
                fingerprint = fp.to_ascii_uppercase();
            }
        } else if let Some(v) = line.strip_prefix("a=setup:") {
            if v.trim().eq_ignore_ascii_case("active") {
                setup_active = true;
            }
        } else if let Some(v) = line.strip_prefix("a=rtpmap:") {
            if let Some((pt_s, rest)) = v.split_once(' ') {
                if let Ok(pt) = pt_s.trim().parse::<u8>() {
                    let codec = rest.split('/').next().unwrap_or("");
                    if section == "audio" && codec.eq_ignore_ascii_case("opus") {
                        opus_pt = pt;
                    } else if section == "video" && codec.eq_ignore_ascii_case("h264") {
                        h264_pt = pt;
                    }
                }
            }
        } else if let Some(v) = line.strip_prefix("a=ssrc:") {
            if section == "video" && video_ssrc.is_none() {
                if let Some(s) = v.split_whitespace().next() {
                    video_ssrc = s.parse::<u32>().ok();
                }
            }
        } else if line.starts_with("a=candidate:") {
            if let Some(c) = parse_candidate_line(line) {
                if !candidates.iter().any(|x: &IceCandidate| x.ip_be == c.ip_be && x.port == c.port) {
                    candidates.push(c);
                }
            }
        }
    }
    if ice_ufrag.is_empty() || ice_pwd.is_empty() || fingerprint.is_empty() {
        return Err("WebRTC SDP yanıtında güvenlik bilgisi eksik.");
    }
    Ok(RemoteSdp { ice_ufrag, ice_pwd, fingerprint, setup_active, opus_pt, h264_pt, video_ssrc, candidates })
}

/* =========================== RFC 3711 / 7714 SRTP & SRTCP =========================== */

#[derive(Clone)]
struct SrtpKeys {
    ke: [u8; 16],
    ka: [u8; 20],
    ks: [u8; 14], // profile 1 uses 14 bytes; profile 7 uses first 12 bytes
}

fn aes_cm_kdf(master_key: &[u8; 16], master_salt: &[u8; 14], label: u8, out: &mut [u8]) {
    let mut x = [0u8; 16];
    x[..14].copy_from_slice(master_salt);
    x[7] ^= label;
    let mut block_idx = 0u16;
    let mut pos = 0usize;
    while pos < out.len() {
        x[14..16].copy_from_slice(&block_idx.to_be_bytes());
        let mut blk = [0u8; 16];
        unsafe { crypto_aes128_ecb(master_key.as_ptr(), x.as_ptr(), blk.as_mut_ptr()); }
        let take = (out.len() - pos).min(16);
        out[pos..pos + take].copy_from_slice(&blk[..take]);
        pos += take;
        block_idx += 1;
    }
}

fn derive_cm_keys(master_key: [u8; 16], master_salt: [u8; 14], base_label: u8) -> SrtpKeys {
    let mut ke = [0u8; 16];
    let mut ka = [0u8; 20];
    let mut ks = [0u8; 14];
    aes_cm_kdf(&master_key, &master_salt, base_label, &mut ke);
    aes_cm_kdf(&master_key, &master_salt, base_label + 1, &mut ka);
    aes_cm_kdf(&master_key, &master_salt, base_label + 2, &mut ks);
    SrtpKeys { ke, ka, ks }
}

fn aes_cm_xor(ke: &[u8; 16], ks: &[u8; 14], ssrc: u32, idx48: u64, data: &mut [u8]) {
    let mut iv = [0u8; 16];
    iv[..14].copy_from_slice(ks);
    let ssrc_b = ssrc.to_be_bytes();
    for i in 0..4 {
        iv[4 + i] ^= ssrc_b[i];
    }
    let idx_b = idx48.to_be_bytes(); // bytes 2..8 are the 48-bit index
    for i in 0..6 {
        iv[8 + i] ^= idx_b[2 + i];
    }
    let mut ctr = 0u16;
    let mut pos = 0usize;
    while pos < data.len() {
        let mut blk_in = iv;
        blk_in[14..16].copy_from_slice(&ctr.to_be_bytes());
        let mut ks_blk = [0u8; 16];
        unsafe { crypto_aes128_ecb(ke.as_ptr(), blk_in.as_ptr(), ks_blk.as_mut_ptr()); }
        let take = (data.len() - pos).min(16);
        for i in 0..take {
            data[pos + i] ^= ks_blk[i];
        }
        pos += take;
        ctr = ctr.wrapping_add(1);
    }
}

fn gcm_rtp_iv(salt: &[u8; 14], ssrc: u32, roc: u32, seq: u16) -> [u8; 12] {
    let mut iv = [0u8; 12];
    iv.copy_from_slice(&salt[..12]);
    let s = ssrc.to_be_bytes();
    let r = roc.to_be_bytes();
    let q = seq.to_be_bytes();
    for i in 0..4 { iv[2 + i] ^= s[i]; }
    for i in 0..4 { iv[6 + i] ^= r[i]; }
    for i in 0..2 { iv[10 + i] ^= q[i]; }
    iv
}

fn gcm_rtcp_iv(salt: &[u8; 14], ssrc: u32, srtcp_idx: u32) -> [u8; 12] {
    let mut iv = [0u8; 12];
    iv.copy_from_slice(&salt[..12]);
    let s = ssrc.to_be_bytes();
    let idx = srtcp_idx.to_be_bytes();
    for i in 0..4 { iv[2 + i] ^= s[i]; }
    for i in 0..4 { iv[8 + i] ^= idx[i]; }
    iv
}

pub fn rtp_header_len(pkt: &[u8]) -> Option<usize> {
    if pkt.len() < 12 || pkt[0] >> 6 != 2 {
        return None;
    }
    let cc = (pkt[0] & 0x0f) as usize;
    let mut pos = 12 + cc * 4;
    if pkt.len() < pos {
        return None;
    }
    if pkt[0] & 0x10 != 0 {
        if pkt.len() < pos + 4 {
            return None;
        }
        let words = u16::from_be_bytes([pkt[pos + 2], pkt[pos + 3]]) as usize;
        pos += 4 + words * 4;
        if pkt.len() < pos {
            return None;
        }
    }
    Some(pos)
}

fn guess_index(roc: u32, s_l: u16, seq: u16) -> u32 {
    if s_l < 32768 {
        if seq.wrapping_sub(s_l) > 32768 {
            roc.wrapping_sub(1)
        } else {
            roc
        }
    } else if s_l.wrapping_sub(32768) > seq {
        roc.wrapping_add(1)
    } else {
        roc
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub struct SrtpContext {
    profile: i32, // 1 = AES128_CM_HMAC_SHA1_80, 7 = AEAD_AES_128_GCM
    rx_rtp: SrtpKeys,
    rx_rtcp: SrtpKeys,
    tx_rtp: SrtpKeys,
    tx_rtcp: SrtpKeys,
    rx_ssrcs: Vec<(u32, u32, u16)>, // (ssrc, roc, s_l)
    tx_ssrcs: Vec<(u32, u32, u16)>,
    tx_rtcp_idx: u32,
}

impl SrtpContext {
    pub fn from_material(profile: i32, mat: &[u8], is_client: bool) -> R<Self> {
        let (klen, slen) = match profile {
            1 => (16usize, 14usize),
            7 => (16usize, 12usize),
            _ => return Err("Desteklenmeyen SRTP profili."),
        };
        if mat.len() < klen * 2 + slen * 2 {
            return Err("SRTP anahtar materyali eksik.");
        }
        let mut ck = [0u8; 16];
        let mut sk = [0u8; 16];
        let mut cs = [0u8; 14];
        let mut ss = [0u8; 14];
        ck.copy_from_slice(&mat[0..16]);
        sk.copy_from_slice(&mat[16..32]);
        cs[..slen].copy_from_slice(&mat[32..32 + slen]);
        ss[..slen].copy_from_slice(&mat[32 + slen..32 + slen * 2]);

        let (tx_mk, tx_ms, rx_mk, rx_ms) = if is_client {
            (ck, cs, sk, ss)
        } else {
            (sk, ss, ck, cs)
        };
        let (rx_rtp, rx_rtcp, tx_rtp, tx_rtcp) = if profile == 1 {
            (
                derive_cm_keys(rx_mk, rx_ms, 0),
                derive_cm_keys(rx_mk, rx_ms, 3),
                derive_cm_keys(tx_mk, tx_ms, 0),
                derive_cm_keys(tx_mk, tx_ms, 3),
            )
        } else {
            let k = |ke, ks| SrtpKeys { ke, ka: [0; 20], ks };
            (k(rx_mk, rx_ms), k(rx_mk, rx_ms), k(tx_mk, tx_ms), k(tx_mk, tx_ms))
        };
        Ok(Self {
            profile,
            rx_rtp,
            rx_rtcp,
            tx_rtp,
            tx_rtcp,
            rx_ssrcs: Vec::new(),
            tx_ssrcs: Vec::new(),
            tx_rtcp_idx: 0,
        })
    }

    pub fn unprotect_rtp(&mut self, pkt: &mut [u8]) -> Option<usize> {
        let hlen = rtp_header_len(pkt)?;
        let seq = u16::from_be_bytes([pkt[2], pkt[3]]);
        let ssrc = u32::from_be_bytes(pkt[8..12].try_into().ok()?);

        let entry_idx = self.rx_ssrcs.iter().position(|(s, _, _)| *s == ssrc);
        let (roc, s_l) = match entry_idx {
            Some(i) => (self.rx_ssrcs[i].1, self.rx_ssrcs[i].2),
            None => (0, seq),
        };
        let est_roc = guess_index(roc, s_l, seq);

        let pt_len = if self.profile == 1 {
            if pkt.len() < hlen + 10 { return None; }
            let auth_end = pkt.len() - 10;
            let mut mac_in = Vec::with_capacity(auth_end + 4);
            mac_in.extend_from_slice(&pkt[..auth_end]);
            mac_in.extend_from_slice(&est_roc.to_be_bytes());
            let mut mac = [0u8; 20];
            unsafe {
                crypto_hmac_sha1(
                    self.rx_rtp.ka.as_ptr(),
                    20,
                    mac_in.as_ptr(),
                    mac_in.len(),
                    mac.as_mut_ptr(),
                );
            }
            if !ct_eq(&mac[..10], &pkt[auth_end..]) {
                return None;
            }
            let idx48 = ((est_roc as u64) << 16) | (seq as u64);
            aes_cm_xor(&self.rx_rtp.ke, &self.rx_rtp.ks, ssrc, idx48, &mut pkt[hlen..auth_end]);
            auth_end
        } else {
            if pkt.len() < hlen + 16 { return None; }
            let ct_end = pkt.len() - 16;
            let iv = gcm_rtp_iv(&self.rx_rtp.ks, ssrc, est_roc, seq);
            let mut pt = vec![0u8; ct_end - hlen];
            let rc = unsafe {
                crypto_aes128_gcm_dec(
                    self.rx_rtp.ke.as_ptr(),
                    iv.as_ptr(),
                    pkt.as_ptr(),
                    hlen,
                    pkt.as_ptr().add(hlen),
                    ct_end - hlen,
                    pkt.as_ptr().add(ct_end),
                    pt.as_mut_ptr(),
                )
            };
            if rc != 0 {
                return None;
            }
            pkt[hlen..ct_end].copy_from_slice(&pt);
            ct_end
        };

        // Update ROC/s_l strictly after successful authentication.
        let v = ((est_roc as u64) << 16) | (seq as u64);
        match entry_idx {
            Some(i) => {
                let cur = ((self.rx_ssrcs[i].1 as u64) << 16) | (self.rx_ssrcs[i].2 as u64);
                if v > cur {
                    self.rx_ssrcs[i].1 = est_roc;
                    self.rx_ssrcs[i].2 = seq;
                }
            }
            None => {
                if self.rx_ssrcs.len() < 16 {
                    self.rx_ssrcs.push((ssrc, est_roc, seq));
                }
            }
        }
        Some(pt_len)
    }

    #[cfg(test)]
    pub fn protect_rtp(&mut self, pkt: &mut Vec<u8>) -> Option<()> {
        let hlen = rtp_header_len(pkt)?;
        let seq = u16::from_be_bytes([pkt[2], pkt[3]]);
        let ssrc = u32::from_be_bytes(pkt[8..12].try_into().ok()?);
        let entry_idx = self.tx_ssrcs.iter().position(|(s, _, _)| *s == ssrc);
        let (roc, s_l) = match entry_idx {
            Some(i) => (self.tx_ssrcs[i].1, self.tx_ssrcs[i].2),
            None => (0, seq),
        };
        let est_roc = guess_index(roc, s_l, seq);
        let v = ((est_roc as u64) << 16) | (seq as u64);
        match entry_idx {
            Some(i) => {
                let cur = ((self.tx_ssrcs[i].1 as u64) << 16) | (self.tx_ssrcs[i].2 as u64);
                if v > cur {
                    self.tx_ssrcs[i].1 = est_roc;
                    self.tx_ssrcs[i].2 = seq;
                }
            }
            None => self.tx_ssrcs.push((ssrc, est_roc, seq)),
        }
        if self.profile == 1 {
            let idx48 = ((est_roc as u64) << 16) | (seq as u64);
            aes_cm_xor(&self.tx_rtp.ke, &self.tx_rtp.ks, ssrc, idx48, &mut pkt[hlen..]);
            let mut mac_in = pkt.clone();
            mac_in.extend_from_slice(&est_roc.to_be_bytes());
            let mut mac = [0u8; 20];
            unsafe {
                crypto_hmac_sha1(self.tx_rtp.ka.as_ptr(), 20, mac_in.as_ptr(), mac_in.len(), mac.as_mut_ptr());
            }
            pkt.extend_from_slice(&mac[..10]);
        } else {
            let iv = gcm_rtp_iv(&self.tx_rtp.ks, ssrc, est_roc, seq);
            let mut ct = vec![0u8; pkt.len() - hlen];
            let mut tag = [0u8; 16];
            let rc = unsafe {
                crypto_aes128_gcm_enc(
                    self.tx_rtp.ke.as_ptr(),
                    iv.as_ptr(),
                    pkt.as_ptr(),
                    hlen,
                    pkt.as_ptr().add(hlen),
                    pkt.len() - hlen,
                    ct.as_mut_ptr(),
                    tag.as_mut_ptr(),
                )
            };
            if rc != 0 { return None; }
            pkt[hlen..].copy_from_slice(&ct);
            pkt.extend_from_slice(&tag);
        }
        Some(())
    }

    pub fn protect_rtcp(&mut self, pkt: &mut Vec<u8>) -> Option<()> {
        if pkt.len() < 8 {
            return None;
        }
        let ssrc = u32::from_be_bytes(pkt[4..8].try_into().ok()?);
        self.tx_rtcp_idx = self.tx_rtcp_idx.wrapping_add(1) & 0x7fff_ffff;
        let idx = self.tx_rtcp_idx;
        let idx_e = 0x8000_0000u32 | idx;
        if self.profile == 1 {
            aes_cm_xor(&self.tx_rtcp.ke, &self.tx_rtcp.ks, ssrc, idx as u64, &mut pkt[8..]);
            pkt.extend_from_slice(&idx_e.to_be_bytes());
            let mut mac = [0u8; 20];
            unsafe {
                crypto_hmac_sha1(self.tx_rtcp.ka.as_ptr(), 20, pkt.as_ptr(), pkt.len(), mac.as_mut_ptr());
            }
            pkt.extend_from_slice(&mac[..10]);
        } else {
            let iv = gcm_rtcp_iv(&self.tx_rtcp.ks, ssrc, idx);
            let mut aad = [0u8; 12];
            aad[..8].copy_from_slice(&pkt[..8]);
            aad[8..12].copy_from_slice(&idx_e.to_be_bytes());
            let mut ct = vec![0u8; pkt.len() - 8];
            let mut tag = [0u8; 16];
            let rc = unsafe {
                crypto_aes128_gcm_enc(
                    self.tx_rtcp.ke.as_ptr(),
                    iv.as_ptr(),
                    aad.as_ptr(),
                    12,
                    pkt.as_ptr().add(8),
                    pkt.len() - 8,
                    ct.as_mut_ptr(),
                    tag.as_mut_ptr(),
                )
            };
            if rc != 0 { return None; }
            pkt[8..].copy_from_slice(&ct);
            pkt.extend_from_slice(&tag);
            pkt.extend_from_slice(&idx_e.to_be_bytes());
        }
        Some(())
    }

    #[cfg(test)]
    pub fn unprotect_rtcp(&self, pkt: &mut [u8]) -> Option<usize> {
        if self.profile == 1 {
            if pkt.len() < 8 + 4 + 10 { return None; }
            let auth_end = pkt.len() - 10;
            let mut mac = [0u8; 20];
            unsafe {
                crypto_hmac_sha1(self.rx_rtcp.ka.as_ptr(), 20, pkt.as_ptr(), auth_end, mac.as_mut_ptr());
            }
            if !ct_eq(&mac[..10], &pkt[auth_end..]) { return None; }
            let ssrc = u32::from_be_bytes(pkt[4..8].try_into().ok()?);
            let idx_e = u32::from_be_bytes(pkt[auth_end - 4..auth_end].try_into().ok()?);
            let enc_end = auth_end - 4;
            if idx_e & 0x8000_0000 != 0 {
                let idx = idx_e & 0x7fff_ffff;
                aes_cm_xor(&self.rx_rtcp.ke, &self.rx_rtcp.ks, ssrc, idx as u64, &mut pkt[8..enc_end]);
            }
            Some(enc_end)
        } else {
            if pkt.len() < 8 + 16 + 4 { return None; }
            let idx_e = u32::from_be_bytes(pkt[pkt.len() - 4..].try_into().ok()?);
            let idx = idx_e & 0x7fff_ffff;
            let ssrc = u32::from_be_bytes(pkt[4..8].try_into().ok()?);
            let tag_start = pkt.len() - 20;
            let mut aad = [0u8; 12];
            aad[..8].copy_from_slice(&pkt[..8]);
            aad[8..12].copy_from_slice(&idx_e.to_be_bytes());
            let iv = gcm_rtcp_iv(&self.rx_rtcp.ks, ssrc, idx);
            let mut pt = vec![0u8; tag_start - 8];
            let rc = unsafe {
                crypto_aes128_gcm_dec(
                    self.rx_rtcp.ke.as_ptr(),
                    iv.as_ptr(),
                    aad.as_ptr(),
                    12,
                    pkt.as_ptr().add(8),
                    tag_start - 8,
                    pkt.as_ptr().add(tag_start),
                    pt.as_mut_ptr(),
                )
            };
            if rc != 0 { return None; }
            pkt[8..tag_start].copy_from_slice(&pt);
            Some(tag_start)
        }
    }
}

pub fn build_rtcp_pli(sender_ssrc: u32, media_ssrc: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(12);
    p.extend_from_slice(&[0x81, 206, 0, 2]);
    p.extend_from_slice(&sender_ssrc.to_be_bytes());
    p.extend_from_slice(&media_ssrc.to_be_bytes());
    p
}

pub fn build_rtcp_rr(sender_ssrc: u32, media_ssrc: u32, ext_high_seq: u32, lost: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(32);
    p.extend_from_slice(&[0x81, 201, 0, 7]);
    p.extend_from_slice(&sender_ssrc.to_be_bytes());
    p.extend_from_slice(&media_ssrc.to_be_bytes());
    p.push(0); // fraction lost
    let l = lost.min(0x00ff_ffff);
    p.extend_from_slice(&[(l >> 16) as u8, (l >> 8) as u8, l as u8]);
    p.extend_from_slice(&ext_high_seq.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes()); // jitter
    p.extend_from_slice(&0u32.to_be_bytes()); // LSR
    p.extend_from_slice(&0u32.to_be_bytes()); // DLSR
    p
}

pub fn rtp_payload(pkt: &[u8]) -> Option<&[u8]> {
    let hlen = rtp_header_len(pkt)?;
    let mut end = pkt.len();
    if pkt[0] & 0x20 != 0 {
        let pad = *pkt.last()? as usize;
        if pad == 0 || pad > end.saturating_sub(hlen) {
            return None;
        }
        end -= pad;
    }
    if hlen >= end {
        return None;
    }
    Some(&pkt[hlen..end])
}

/* =========================== RFC 6184 H.264 DEPACKETIZER =========================== */

const START_CODE: &[u8] = &[0, 0, 0, 1];
const MAX_AU: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub struct H264Depacketizer {
    current: Option<(u32, u32)>,
    next_seq: Option<u16>,
    damaged: bool,
    unit: Vec<u8>,
    fragment: Vec<u8>,
    reorder: Vec<(u16, u32, Vec<u8>)>, // (seq, arrived_ms, raw_rtp)
}

impl H264Depacketizer {
    /// Push one decrypted RTP H.264 packet. Returns `(completed_aus, gap_detected)`.
    pub fn push(&mut self, rtp: &[u8], now_ms: u32) -> (Vec<Vec<u8>>, bool) {
        let mut out = Vec::new();
        let mut gap = false;
        if rtp.len() < 12 || rtp[0] >> 6 != 2 {
            return (out, true);
        }
        let seq = u16::from_be_bytes([rtp[2], rtp[3]]);
        if let Some(expect) = self.next_seq {
            let delta = seq.wrapping_sub(expect);
            if delta > 32767 {
                // Late/duplicate packet already passed.
                return (out, false);
            }
            if delta == 0 {
                if let Some(au) = self.process_ordered(rtp) {
                    out.push(au);
                } else if self.damaged {
                    gap = true;
                }
                self.drain_ready(&mut out, &mut gap, now_ms);
                return (out, gap);
            }
            // Out of order: store in small reorder window.
            if !self.reorder.iter().any(|(s, _, _)| *s == seq) {
                self.reorder.push((seq, now_ms, rtp.to_vec()));
            }
            self.drain_ready(&mut out, &mut gap, now_ms);
            return (out, gap);
        }
        if let Some(au) = self.process_ordered(rtp) {
            out.push(au);
        } else if self.damaged {
            gap = true;
        }
        (out, gap)
    }

    pub fn flush_stale(&mut self, now_ms: u32) -> (Vec<Vec<u8>>, bool) {
        let mut out = Vec::new();
        let mut gap = false;
        self.drain_ready(&mut out, &mut gap, now_ms);
        (out, gap)
    }

    fn drain_ready(&mut self, out: &mut Vec<Vec<u8>>, gap: &mut bool, now_ms: u32) {
        loop {
            let Some(expect) = self.next_seq else { break };
            if let Some(idx) = self.reorder.iter().position(|(s, _, _)| *s == expect) {
                let (_, _, pkt) = self.reorder.swap_remove(idx);
                if let Some(au) = self.process_ordered(&pkt) {
                    out.push(au);
                } else if self.damaged {
                    *gap = true;
                }
                continue;
            }
            if self.reorder.is_empty() {
                break;
            }
            let oldest = self.reorder.iter().map(|(_, t, _)| now_ms.wrapping_sub(*t)).max().unwrap_or(0);
            if self.reorder.len() >= 16 || oldest >= 18 {
                let min_idx = (0..self.reorder.len())
                    .min_by_key(|&i| self.reorder[i].0.wrapping_sub(expect))
                    .unwrap();
                let (seq, _, pkt) = self.reorder.swap_remove(min_idx);
                if seq != expect {
                    *gap = true;
                    self.damaged = true;
                }
                if let Some(au) = self.process_ordered(&pkt) {
                    out.push(au);
                }
                continue;
            }
            break;
        }
    }

    fn process_ordered(&mut self, rtp: &[u8]) -> Option<Vec<u8>> {
        let seq = u16::from_be_bytes([rtp[2], rtp[3]]);
        let ts = u32::from_be_bytes(rtp[4..8].try_into().unwrap());
        let ssrc = u32::from_be_bytes(rtp[8..12].try_into().unwrap());
        let key = (ssrc, ts);

        if self.current.is_some_and(|(old_ssrc, _)| old_ssrc != ssrc) {
            self.next_seq = None;
            self.reorder.clear();
        }
        let is_gap = self.next_seq.is_some_and(|n| n != seq);
        self.next_seq = Some(seq.wrapping_add(1));

        if self.current != Some(key) {
            self.unit.clear();
            self.fragment.clear();
            self.current = Some(key);
            self.damaged = false;
        }
        self.damaged |= is_gap;
        if !self.damaged {
            let ok = rtp_payload(rtp).is_some_and(|d| self.nal(d));
            if !ok || self.unit.len() + self.fragment.len() > MAX_AU {
                self.damaged = true;
            }
        }
        if self.damaged {
            return None;
        }
        if rtp[1] & 0x80 == 0 {
            return None;
        }
        self.current = None;
        if !self.fragment.is_empty() || self.unit.is_empty() {
            self.damaged = true;
            return None;
        }
        Some(core::mem::take(&mut self.unit))
    }

    fn nal(&mut self, data: &[u8]) -> bool {
        if data.len() <= 1 || data[0] & 0x80 != 0 {
            return false;
        }
        let kind = data[0] & 0x1f;
        match kind {
            28 => {
                // FU-A
                let flags = data[1];
                let start = flags & 0x80 != 0;
                let end = flags & 0x40 != 0;
                let typ = flags & 0x1f;
                if data.len() <= 2 || (start && end) || start != self.fragment.is_empty() || typ == 0 || typ >= 24 {
                    return false;
                }
                if start {
                    self.fragment.push((data[0] & 0xe0) | typ);
                }
                self.fragment.extend_from_slice(&data[2..]);
                if end {
                    self.unit.extend_from_slice(START_CODE);
                    self.unit.append(&mut self.fragment);
                }
                true
            }
            24 => {
                // STAP-A
                if !self.fragment.is_empty() { return false; }
                let mut rest = &data[1..];
                while !rest.is_empty() {
                    if rest.len() < 2 { return false; }
                    let len = u16::from_be_bytes([rest[0], rest[1]]) as usize;
                    if len <= 1 || rest.len() < len + 2 { return false; }
                    self.unit.extend_from_slice(START_CODE);
                    self.unit.extend_from_slice(&rest[2..2 + len]);
                    rest = &rest[2 + len..];
                }
                true
            }
            1..=23 => {
                if !self.fragment.is_empty() { return false; }
                self.unit.extend_from_slice(START_CODE);
                self.unit.extend_from_slice(data);
                true
            }
            _ => false,
        }
    }
}

/* =========================== HOST TESTS =========================== */

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    extern "C" {
        fn h264_open(threads: i32) -> *mut c_void;
        fn h264_decode(
            handle: *mut c_void,
            annexb: *const u8,
            len: i32,
            out_px: *mut *mut u8,
            out_w: *mut i32,
            out_h: *mut i32,
            rshift: i32,
            gshift: i32,
            bshift: i32,
        ) -> i32;
        fn h264_close(handle: *mut c_void);
        fn tls_test_ca_parse(ca_pem: *const u8, ca_len: usize) -> i32;
    }

    #[test]
    fn bundled_ca_bundle_parses_cleanly() {
        let pem = include_bytes!("../target/ps4/cacert.pem");
        let rc = unsafe { tls_test_ca_parse(pem.as_ptr(), pem.len()) };
        assert!(rc >= 0, "mbedTLS failed to parse cacert.pem: {rc}");
    }

    #[test]
    fn ws_delivers_buffered_frames_before_reading_again() {
        let mut ws = WsClient { tls: core::ptr::null_mut(), parser: WsFrameParser::default() };
        ws.parser.push(&[0x81, 2, b'o', b'k', 0x88, 5, 3, 240, b'a', b'b', b'c']);
        assert_eq!(ws.poll_text().unwrap().as_deref(), Some("ok"));
        assert_eq!(ws.poll_text().unwrap_err(), "Kontrol kanalı kapandı (WS 1008).");
        assert_eq!(upgrade_status("HTTP/1.1 403 101").unwrap(), 403);
        assert!(upgrade_status("HTTP/1.1 1010").is_err());
        assert_eq!(upgrade_status("HTTP/1.1 101 Switching Protocols").unwrap(), 101);
    }

    #[test]
    fn websocket_framing_and_accept() {
        assert_eq!(ws_accept("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        let mask = [1, 2, 3, 4];
        let encoded = ws_encode_frame(0x1, b"hello", mask);
        let mut p = WsFrameParser::default();
        p.push(&encoded[..3]);
        assert!(p.next_event().unwrap().is_none());
        p.push(&encoded[3..]);
        match p.next_event().unwrap() {
            Some(WsEvent::Text(s)) => assert_eq!(s, "hello"),
            _ => panic!("expected text frame"),
        }
        // Fragmented unmasked text message
        p.push(&[0x01, 0x02, b'h', b'i', 0x80, 0x01, b'!']);
        match p.next_event().unwrap() {
            Some(WsEvent::Text(s)) => assert_eq!(s, "hi!"),
            _ => panic!("expected fragmented text frame"),
        }
    }

    #[test]
    fn stun_roundtrip_and_integrity() {
        let tx = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let req = build_stun_request(tx, Some("remote:local"), Some("remotepwd"), Some(12345), Some(99), true);
        let parsed = parse_stun(&req).unwrap();
        assert_eq!(parsed.msg_type, STUN_BINDING_REQ);
        assert_eq!(parsed.tx_id, tx);
        assert_eq!(parsed.username.as_deref(), Some("remote:local"));

        let ip_be = parse_ipv4_be("203.0.113.42").unwrap();
        let resp = build_stun_response(tx, ip_be, 54321, "localpwd");
        let parsed_resp = parse_stun(&resp).unwrap();
        assert_eq!(parsed_resp.msg_type, STUN_BINDING_OK);
        assert_eq!(parsed_resp.mapped_ip_be, Some(ip_be));
        assert_eq!(parsed_resp.mapped_port, Some(54321));
    }

    #[test]
    fn ice_keeps_polling_after_first_unreachable_candidate() {
        let mut exchange = IceExchange::default();
        let mut published = Vec::new();
        let mut candidates = Vec::new();
        let mut polls = 0;
        for ms in (0..ICE_TIMEOUT_MS).step_by(10) {
            let Some(action) = exchange.next(ms, 3) else { continue };
            match action {
                IceAction::Poll => {
                    polls += 1;
                    let reply = if ms < 16_000 {
                        serde_json::json!({"answer":{"candidates":["candidate:1 1 UDP 123 192.0.2.2 8001 typ host"]}})
                    } else {
                        serde_json::json!({"data":{"ice_candidates":[{"candidate":"candidate:2 1 UDP 123 198.51.100.1 8002 typ relay"}]}})
                    };
                    add_remote_candidates(&reply, &mut candidates, 6);
                }
                IceAction::Publish(i) => published.push(i),
            }
            exchange.completed(action, ms, true, !candidates.is_empty());
        }
        assert_eq!(published, vec![0,1,2,3,4,5]);
        assert!((5..=16).contains(&polls));
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[1].typ, "relay");
        assert_eq!(exchange.next(ICE_TIMEOUT_MS, 3), None);
    }

    #[test]
    fn ice_paces_slow_requests_and_recovers_from_poll_errors() {
        let mut exchange = IceExchange::default();
        assert_eq!(exchange.next(0, 3), Some(IceAction::Poll));
        exchange.completed(IceAction::Poll, 2500, false, false);
        assert_eq!(exchange.next(2501, 3), None);
        assert_eq!(exchange.next(2680, 3), Some(IceAction::Publish(0)));
        assert_eq!(exchange.next(3500, 3), Some(IceAction::Poll));
        exchange.completed(IceAction::Poll, 3600, false, false);
        assert_eq!(exchange.next(5599, 0), None);
        assert_eq!(exchange.next(5600, 0), Some(IceAction::Poll));
        exchange.completed(IceAction::Poll, 5650, true, false);
        assert_eq!(exchange.next(6400, 0), Some(IceAction::Poll));
        assert_eq!(exchange.errors, 2);
    }

    #[test]
    fn ice_retry_uses_remaining_service_servers() {
        let list=serde_json::json!({"iceServers":[
            {"urls":["stun:a","stun:b","stun:c","stun:d"]},
            {"username":"user","credential":"test-only","urls":[
                "turn:a","turn:b","turn:c","turn:d","turn:e?transport=tcp"]}
        ]});
        assert_eq!(parse_ice_servers(&list, 1)[0].0,"a");
        assert_eq!(parse_ice_servers(&list, 2)[0].0,"c");
        assert_eq!(parse_turn_servers(&list, 1)[1].host,"b");
        assert_eq!(parse_turn_servers(&list, 2)[1].host,"d");
        assert_eq!(parse_turn_servers(&list, 3)[0].host,"a");
        assert!(parse_turn_servers(&Value::Null, 2).is_empty());
        assert_eq!(IceExchange::new(true).next(0, 3), None);
        assert_eq!(IceExchange::new(false).next(0, 3), Some(IceAction::Poll));
    }

    #[test]
    fn ice_discovery_and_peer_checks_are_separate(){
        let hosts=parse_ice_servers(&serde_json::json!({"data":{"iceServers":[
            {"urls":["stuns:secure.example","stun:a","stun:b","stun:c","stun:d"]}]}}),1);
        assert_eq!(hosts.len(),4);
        assert_eq!(hosts[2].0,"stun.l.google.com");
        assert_eq!(hosts[3].0,"stun2.l.google.com");
        let mut cands=Vec::new();
        let line="candidate:2 1 UDP 123 198.51.100.2 4321 typ host";
        add_remote_candidates(&serde_json::json!({"data":{"candidates":[line,{"candidate":line}]}}),&mut cands,6);
        assert_eq!(cands.len(),1);
        let tx=[12;12];
        let request=build_stun_request(tx,Some("l:r"),Some("local"),Some(5),Some(9),true);
        assert!(ice_packet(&request,"local","remote","l:r").is_some());
        assert!(ice_packet(&request,"local","remote","r:l").is_none());
        let response=build_stun_response(tx,1,5050,"remote");
        assert!(ice_packet(&response,"local","remote","l:r").is_some());
        assert!(ice_packet(&response,"local","other","l:r").is_none());
        let mut discovery=response[..32].to_vec();
        discovery[2..4].copy_from_slice(&12u16.to_be_bytes());
        assert!(parse_stun(&discovery).is_some());
        assert!(ice_packet(&discovery,"local","remote","l:r").is_none());
    }
    #[test]
    fn sdp_offer_and_answer_parsing() {
        let cand = make_host_candidate(parse_ipv4_be("192.168.1.10").unwrap(), 50000);
        let offer = build_offer("ufrag1", "password1234567890123456", "AA:BB:CC", 60, 15, &[cand]);
        assert!(offer.contains("m=audio 9 UDP/TLS/RTP/SAVPF 111"));
        assert!(offer.contains("m=video 9 UDP/TLS/RTP/SAVPF 96"));
        assert!(offer.contains("a=setup:actpass"));
        assert!(offer.contains("b=AS:15000"));
        assert!(offer.contains("profile-level-id=42e01f"));

        let ans = "v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\n\
            a=group:BUNDLE 0 1\r\n\
            m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n\
            a=ice-ufrag:remu\r\na=ice-pwd:rempassword01234567890\r\n\
            a=fingerprint:sha-256 11:22:33:44\r\na=setup:passive\r\n\
            a=rtpmap:111 opus/48000/2\r\n\
            a=candidate:1 1 udp 2130706431 198.51.100.7 41000 typ host\r\n\
            m=video 9 UDP/TLS/RTP/SAVPF 102\r\n\
            a=rtpmap:102 H264/90000\r\n\
            a=ssrc:778899 cname:srv\r\n";
        let r = parse_answer(ans).unwrap();
        assert_eq!(r.ice_ufrag, "remu");
        assert_eq!(r.fingerprint, "11:22:33:44");
        assert!(!r.setup_active);
        assert_eq!(r.opus_pt, 111);
        assert_eq!(r.h264_pt, 102);
        assert_eq!(r.video_ssrc, Some(778899));
        assert_eq!(r.candidates.len(), 1);
        assert_eq!(r.candidates[0].port, 41000);

        let servers = parse_ice_servers(&serde_json::json!([
            {"urls": "STUN://stun.example.org:3478/"}
        ]), 1);
        assert!(servers.iter().any(|(h, p)| h == "stun.example.org" && *p == 3478));
        assert!(servers.iter().any(|(h, p)| h == "stun.l.google.com" && *p == 19302));
    }

    #[test]
    fn dtls_srtp_handshake_and_media_decode_e2e() {
        let mut cli_fp = [0i8; 128];
        let mut srv_fp = [0i8; 128];
        let cli = unsafe { dtls_new(cli_fp.as_mut_ptr(), cli_fp.len() as i32) };
        let srv = unsafe { dtls_new(srv_fp.as_mut_ptr(), srv_fp.len() as i32) };
        assert!(!cli.is_null() && !srv.is_null());

        let cli_fp_str = unsafe { core::ffi::CStr::from_ptr(cli_fp.as_ptr()) }.to_str().unwrap().to_owned();
        let srv_fp_str = unsafe { core::ffi::CStr::from_ptr(srv_fp.as_ptr()) }.to_str().unwrap().to_owned();
        let srv_fp_c = CString::new(srv_fp_str.as_str()).unwrap();
        let cli_fp_c = CString::new(cli_fp_str.as_str()).unwrap();

        assert_eq!(unsafe { dtls_start(cli, 1, 0) }, 0);
        assert_eq!(unsafe { dtls_start(srv, 0, 0) }, 0);

        let mut c2s: Vec<Vec<u8>> = Vec::new();
        let mut s2c: Vec<Vec<u8>> = Vec::new();
        let mut cli_done = false;
        let mut srv_done = false;
        let mut out_buf = vec![0u8; 32768];
        let mut out_lens = [0i32; 24];
        let mut out_count = 0i32;

        for step in 0..40 {
            let now = step * 100;
            let c_in = if !s2c.is_empty() { s2c.remove(0) } else { Vec::new() };
            let rc_c = unsafe {
                dtls_step(cli, now, c_in.as_ptr(), c_in.len() as i32,
                          out_buf.as_mut_ptr(), out_buf.len() as i32,
                          out_lens.as_mut_ptr(), 24, &mut out_count, srv_fp_c.as_ptr())
            };
            assert!(rc_c >= 0, "client dtls_step failed: {rc_c}");
            let mut off = 0usize;
            for i in 0..out_count as usize {
                let n = out_lens[i] as usize;
                c2s.push(out_buf[off..off + n].to_vec());
                off += n;
            }
            if rc_c == 1 { cli_done = true; }

            let s_in = if !c2s.is_empty() { c2s.remove(0) } else { Vec::new() };
            let rc_s = unsafe {
                dtls_step(srv, now, s_in.as_ptr(), s_in.len() as i32,
                          out_buf.as_mut_ptr(), out_buf.len() as i32,
                          out_lens.as_mut_ptr(), 24, &mut out_count, cli_fp_c.as_ptr())
            };
            assert!(rc_s >= 0, "server dtls_step failed: {rc_s}");
            let mut off = 0usize;
            for i in 0..out_count as usize {
                let n = out_lens[i] as usize;
                s2c.push(out_buf[off..off + n].to_vec());
                off += n;
            }
            if rc_s == 1 { srv_done = true; }
            if cli_done && srv_done { break; }
        }
        assert!(cli_done && srv_done, "DTLS handshake did not finish");

        let mut cli_mat = [0u8; 64];
        let mut srv_mat = [0u8; 64];
        let mut cli_prof = 0i32;
        let mut srv_prof = 0i32;
        let clen = unsafe { dtls_export_srtp(cli, cli_mat.as_mut_ptr(), 64, &mut cli_prof) };
        let slen = unsafe { dtls_export_srtp(srv, srv_mat.as_mut_ptr(), 64, &mut srv_prof) };
        assert!(clen >= 56 && clen == slen && cli_prof == srv_prof);
        assert_eq!(&cli_mat[..clen as usize], &srv_mat[..slen as usize]);

        let mut sender = SrtpContext::from_material(srv_prof, &srv_mat[..slen as usize], false).unwrap();
        let mut receiver = SrtpContext::from_material(cli_prof, &cli_mat[..clen as usize], true).unwrap();

        // Test SRTP protect/unprotect + ROC wrap across 65535 -> 0
        let sample = include_bytes!("../assets/codec/blue.h264.rtp");
        let mut p1 = sample.to_vec();
        p1[2..4].copy_from_slice(&65535u16.to_be_bytes());
        sender.protect_rtp(&mut p1).unwrap();
        let n1 = receiver.unprotect_rtp(&mut p1).unwrap();
        assert_eq!(&p1[..2], &sample[..2]);
        assert_eq!(&p1[4..n1], &sample[4..]);

        let mut p2 = sample.to_vec();
        p2[2..4].copy_from_slice(&0u16.to_be_bytes());
        sender.protect_rtp(&mut p2).unwrap();
        let n2 = receiver.unprotect_rtp(&mut p2).unwrap();
        assert_eq!(n2, sample.len());

        // Depacketize & decode with real OpenH264!
        let mut depack = H264Depacketizer::default();
        let (aus, _) = depack.push(&p2[..n2], 0);
        assert_eq!(aus.len(), 1);
        let dec = unsafe { h264_open(4) };
        assert!(!dec.is_null(), "OpenH264 failed to open");
        let mut px: *mut u8 = core::ptr::null_mut();
        let mut w = 0i32;
        let mut h = 0i32;
        let mut rc = unsafe { h264_decode(dec, aus[0].as_ptr(), aus[0].len() as i32, &mut px, &mut w, &mut h, 16, 8, 0) };
        if rc == 0 {
            rc = unsafe { h264_decode(dec, core::ptr::null(), 0, &mut px, &mut w, &mut h, 16, 8, 0) };
        }
        assert_eq!(rc, 1, "OpenH264 decode failed: {rc}");
        assert_eq!((w, h), (64, 64));
        let first_px = unsafe { core::slice::from_raw_parts(px, 4) };
        let b = first_px[0]; // bshift=0
        assert!(b > 230, "expected blue pixel, got BGRA={first_px:?}");
        unsafe { h264_close(dec); }

        // Test SRTCP PLI protect/unprotect
        let mut pli = build_rtcp_pli(1111, 2222);
        let orig_pli = pli.clone();
        receiver.protect_rtcp(&mut pli).unwrap();
        let pli_len = sender.unprotect_rtcp(&mut pli).unwrap();
        assert_eq!(&pli[..pli_len], &orig_pli[..]);

        // Verify wrong fingerprint is rejected
        let bad_c = CString::new("00:00:00:00").unwrap();
        let cli2 = unsafe { dtls_new(cli_fp.as_mut_ptr(), cli_fp.len() as i32) };
        let srv2 = unsafe { dtls_new(srv_fp.as_mut_ptr(), srv_fp.len() as i32) };
        assert_eq!(unsafe { dtls_start(cli2, 1, 0) }, 0);
        assert_eq!(unsafe { dtls_start(srv2, 0, 0) }, 0);
        let mut got_mismatch = false;
        c2s.clear(); s2c.clear();
        for step in 0..40 {
            let now = step * 100;
            let c_in = if !s2c.is_empty() { s2c.remove(0) } else { Vec::new() };
            let rc_c = unsafe {
                dtls_step(cli2, now, c_in.as_ptr(), c_in.len() as i32,
                          out_buf.as_mut_ptr(), out_buf.len() as i32,
                          out_lens.as_mut_ptr(), 24, &mut out_count, bad_c.as_ptr())
            };
            if rc_c == -3 { got_mismatch = true; break; }
            let mut off = 0usize;
            for i in 0..out_count as usize {
                let n = out_lens[i] as usize;
                c2s.push(out_buf[off..off + n].to_vec());
                off += n;
            }
            let s_in = if !c2s.is_empty() { c2s.remove(0) } else { Vec::new() };
            let rc_s = unsafe {
                dtls_step(srv2, now, s_in.as_ptr(), s_in.len() as i32,
                          out_buf.as_mut_ptr(), out_buf.len() as i32,
                          out_lens.as_mut_ptr(), 24, &mut out_count, cli_fp_c.as_ptr())
            };
            let mut off = 0usize;
            for i in 0..out_count as usize {
                let n = out_lens[i] as usize;
                s2c.push(out_buf[off..off + n].to_vec());
                off += n;
            }
            if rc_s < 0 && rc_s != -3 { break; }
        }
        assert!(got_mismatch, "expected DTLS fingerprint mismatch error");

        unsafe {
            dtls_free(cli);
            dtls_free(srv);
            dtls_free(cli2);
            dtls_free(srv2);
        }
    }

    #[test]
    fn opus_decode_real_frame() {
        let dec = unsafe { opus_dec_open() };
        assert!(!dec.is_null(), "libopus failed to open");
        let silence_toc = [0xf8u8, 0xff, 0xfe];
        let mut pcm = [0i16; 960 * 2 * 2];
        let n = unsafe { opus_dec_frame(dec, silence_toc.as_ptr(), 3, pcm.as_mut_ptr(), 1920, 0) };
        assert_eq!(n, 960 * 2, "expected 960 stereo frames, got {n}");
        let plc = unsafe { opus_dec_frame(dec, core::ptr::null(), 0, pcm.as_mut_ptr(), 960, 0) };
        assert_eq!(plc, 960 * 2);
        unsafe { opus_dec_close(dec); }
    }

    #[test]
    fn sse2_i420_and_nv12_fused_scaling() {
        extern "C" {
            fn i420_to_rgb32_scaled(
                y: *const u8, y_stride: i32, u: *const u8, v: *const u8, uv_stride: i32,
                src_w: i32, src_h: i32, dst: *mut u32, dst_w: i32, dst_h: i32,
                rshift: i32, gshift: i32, bshift: i32,
            ) -> i32;
            fn nv12_to_rgb32_scaled(
                y: *const u8, y_stride: i32, uv: *const u8, uv_stride: i32,
                src_w: i32, src_h: i32, dst: *mut u32, dst_w: i32, dst_h: i32,
                rshift: i32, gshift: i32, bshift: i32,
            ) -> i32;
        }
        // Pure BT.601 blue: Y=41, U=240, V=110 -> RGB ~= (0, 0, 255)
        let (sw, sh) = (1280usize, 720usize);
        let (dw, dh) = (1920usize, 1080usize);
        let y = vec![41u8; sw * sh];
        let u = vec![240u8; (sw / 2) * (sh / 2)];
        let v = vec![110u8; (sw / 2) * (sh / 2)];
        let mut uv = Vec::with_capacity(sw * (sh / 2));
        for _ in 0..(sw / 2) * (sh / 2) {
            uv.push(240u8);
            uv.push(110u8);
        }
        let mut dst_i420 = vec![0u32; dw * dh];
        let mut dst_nv12 = vec![0u32; dw * dh];
        let rc1 = unsafe {
            i420_to_rgb32_scaled(y.as_ptr(), sw as i32, u.as_ptr(), v.as_ptr(), (sw / 2) as i32,
                                 sw as i32, sh as i32, dst_i420.as_mut_ptr(), dw as i32, dh as i32,
                                 16, 8, 0)
        };
        let rc2 = unsafe {
            nv12_to_rgb32_scaled(y.as_ptr(), sw as i32, uv.as_ptr(), sw as i32,
                                 sw as i32, sh as i32, dst_nv12.as_mut_ptr(), dw as i32, dh as i32,
                                 16, 8, 0)
        };
        assert_eq!(rc1, 1);
        assert_eq!(rc2, 1);
        for &px in &[dst_i420[0], dst_i420[dw * dh / 2 + dw / 2], dst_i420[dw * dh - 1],
                     dst_nv12[0], dst_nv12[dw * dh / 2 + dw / 2], dst_nv12[dw * dh - 1]] {
            let r = (px >> 16) & 0xff;
            let g = (px >> 8) & 0xff;
            let b = px & 0xff;
            assert!(r < 12 && g < 12 && b > 240, "unexpected pixel r={r} g={g} b={b}");
        }
    }
}
