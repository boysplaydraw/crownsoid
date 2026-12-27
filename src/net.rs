//! Synchronous HTTP/WebSocket operations belong on worker threads. TLS certificate
//! checks stay enabled. No automatic redirects for tickets or account headers.
#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::ptr::null_mut as nil;
#[cfg(windows)]
use std::{
    sync::mpsc::{sync_channel, Receiver},
    thread,
};
#[cfg(windows)]
type Ptr = *mut c_void;
#[cfg(windows)]
type W = *const u16;
type Result<T> = std::result::Result<T, &'static str>;
const NET: &str = "Boosteroid bağlantısı kurulamadı.";
const LIMIT: usize = 2 * 1024 * 1024;
#[cfg(windows)]
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: W, access: u32, proxy: W, bypass: W, flags: u32) -> Ptr;
    fn WinHttpCloseHandle(h: Ptr) -> i32;
    fn WinHttpSetTimeouts(h: Ptr, a: i32, b: i32, c: i32, d: i32) -> i32;
    fn WinHttpSetOption(h: Ptr, opt: u32, data: Ptr, len: u32) -> i32;
    fn WinHttpConnect(h: Ptr, host: W, port: u16, reserved: u32) -> Ptr;
    fn WinHttpOpenRequest(
        h: Ptr,
        verb: W,
        path: W,
        version: W,
        referer: W,
        types: *const W,
        flags: u32,
    ) -> Ptr;
    fn WinHttpSendRequest(
        h: Ptr,
        headers: W,
        len: u32,
        body: *const u8,
        n: u32,
        total: u32,
        ctx: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(h: Ptr, reserved: Ptr) -> i32;
    fn WinHttpQueryHeaders(
        h: Ptr,
        what: u32,
        name: W,
        value: Ptr,
        n: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(h: Ptr, out: *mut u8, n: u32, read: *mut u32) -> i32;
    fn WinHttpWebSocketCompleteUpgrade(h: Ptr, ctx: usize) -> Ptr;
    fn WinHttpWebSocketSend(h: Ptr, kind: u32, buf: *const u8, n: u32) -> u32;
    fn WinHttpWebSocketReceive(h: Ptr, buf: *mut u8, n: u32, used: *mut u32, kind: *mut u32)
        -> u32;
    fn WinHttpWebSocketShutdown(h: Ptr, status: u16, why: Ptr, n: u32) -> u32;
}
#[cfg(windows)]
struct Handle(Ptr);
#[cfg(windows)]
impl Handle {
    fn new(p: Ptr) -> Result<Self> {
        if p.is_null() {
            Err(NET)
        } else {
            Ok(Self(p))
        }
    }
}
#[cfg(windows)]
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[cfg(windows)]
struct Request {
    handle: Handle,
    status: u32,
    _connection: Handle,
    _session: Handle,
}
fn is_valid_hostname(name: &str) -> bool {
    if name.is_empty() || name.len() > 253 || name.contains("..") {
        return false;
    }
    name.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

#[cfg(windows)]
fn open(host: &str, path: &str, headers: &str, body: Option<&str>, ws: bool) -> Result<Request> {
    if !path.starts_with('/') || path.len() > 32768 || path.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("Geçersiz bağlantı adresi.");
    }
    let (name, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| NET)?),
        None => (host, 443),
    };
    if !is_valid_hostname(name) || port == 0 {
        return Err(NET);
    }
    let verb = if body.is_some() { "POST" } else { "GET" };
    let body = body.unwrap_or("").as_bytes();
    let headers=if headers.starts_with("Accept: image/"){
        wide(headers)
    }else{wide(&format!("Origin: https://cloud.boosteroid.com\r\nAccept: application/json\r\nContent-Type: application/json\r\n{headers}"))};
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide(crate::account::CLIENT).as_ptr(),
            1,
            nil(),
            nil(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 6000, 6000, if ws { 30000 } else { 10000 }) == 0 {
            return Err(NET);
        }
        let conn = Handle::new(WinHttpConnect(session.0, wide(name).as_ptr(), port, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            wide(verb).as_ptr(),
            wide(path).as_ptr(),
            nil(),
            nil(),
            nil(),
            0x00800000,
        ))?;
        let mut disable = 3u32; // redirects and automatic cookies
        if WinHttpSetOption(req.0, 63, (&mut disable as *mut u32).cast(), 4) == 0 {
            return Err(NET);
        }
        if ws && WinHttpSetOption(req.0, 114, nil(), 0) == 0 {
            return Err("WebSocket desteklenmiyor.");
        }
        let n = body.len() as u32;
        if WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            if n > 0 { body.as_ptr() } else { nil() },
            n,
            n,
            0,
        ) == 0
            || WinHttpReceiveResponse(req.0, nil()) == 0
        {
            return Err(NET);
        }
        let mut status = 0u32;
        if WinHttpQueryHeaders(
            req.0,
            0x20000013,
            nil(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            nil(),
        ) == 0
        {
            return Err(NET);
        }
        Ok(Request {
            handle: req,
            status,
            _connection: conn,
            _session: session,
        })
    }
}
#[cfg(windows)]
pub fn http(host: &str, path: &str, headers: &str, body: Option<&str>) -> Result<(u16, String)> {
    let (status,out) = read_body(open(host,path,headers,body,false)?,LIMIT)?;
    Ok((status,String::from_utf8(out).map_err(|_|NET)?))
}
#[cfg(windows)]
pub fn cover_bytes(host:&str,path:&str)->Result<Vec<u8>>{
    let req=open(host,path,"Accept: image/jpeg,image/png,image/webp\r\n",None,false)?;
    if req.status!=200{return Err(NET)}
    Ok(read_body(req,4*1024*1024)?.1)
}
#[cfg(windows)]
fn read_body(req:Request,limit:usize)->Result<(u16,Vec<u8>)>{
    let mut out = vec![];
    let mut buf = [0; 16384];
    loop {
        let mut n = 0;
        if unsafe { WinHttpReadData(req.handle.0, buf.as_mut_ptr(), buf.len() as u32, &mut n) } == 0
        {
            return Err(NET);
        }
        if n == 0 {
            break;
        }
        if out.len() + n as usize > limit {
            return Err("API yanıtı çok büyük.");
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    Ok((req.status as u16,out))
}

// One reader and one writer share this WinHTTP WebSocket. Keep the request
// and all its parent handles alive until the blocking receive has returned.
#[cfg(windows)]
struct SocketHandles {
    handle: Handle,
    _request: Request,
}
#[cfg(windows)]
unsafe impl Send for SocketHandles {}
#[cfg(windows)]
unsafe impl Sync for SocketHandles {}
#[cfg(windows)]
pub struct Socket {
    shared: std::sync::Arc<SocketHandles>,
    pub messages: Receiver<(std::time::Instant, String)>,
}
#[cfg(windows)]
impl Socket {
    pub fn connect(host: &str, path: &str) -> Result<Self> {
        let req = open(host, path, "", None, true)?;
        if req.status != 101 {
            return Err("WebSocket bağlantısı reddedildi.");
        }
        let handle = Handle::new(unsafe { WinHttpWebSocketCompleteUpgrade(req.handle.0, 0) })?;
        let (tx, messages) = sync_channel(128);
        let shared = std::sync::Arc::new(SocketHandles {
            handle,
            _request: req,
        });
        let reader = shared.clone();
        thread::spawn(move || {
            let mut data = Vec::new();
            let mut buf = [0u8; 16384];
            loop {
                let (mut n, mut kind) = (0, 0);
                if unsafe {
                    WinHttpWebSocketReceive(
                        reader.handle.0,
                        buf.as_mut_ptr(),
                        buf.len() as u32,
                        &mut n,
                        &mut kind,
                    )
                } != 0
                    || kind == 4
                {
                    break;
                }
                if data.len() + n as usize > LIMIT {
                    break;
                }
                data.extend_from_slice(&buf[..n as usize]);
                if kind == 0 || kind == 2 {
                    if let Ok(s) = String::from_utf8(std::mem::take(&mut data)) {
                        if tx.send((std::time::Instant::now(), s)).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Self { shared, messages })
    }
    pub fn send(&self, msg: &str) -> Result<()> {
        if unsafe { WinHttpWebSocketSend(self.shared.handle.0, 2, msg.as_ptr(), msg.len() as u32) }
            != 0
        {
            Err("Kontrol kanalı kapandı.")
        } else {
            Ok(())
        }
    }
}

#[cfg(any(unix, test))]
mod ws_proto {
    use super::Result;
    const WS_GUID: &[u8] = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

    pub fn sha1(data: &[u8]) -> [u8; 20] {
        let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
        let mut msg = data.to_vec();
        let bit_len = (data.len() as u64).wrapping_mul(8);
        msg.push(0x80);
        while (msg.len() % 64) != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks_exact(64) {
            let mut w = [0u32; 80];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
            for (i, &wi) in w.iter().enumerate() {
                let (f, k) = match i {
                    0..=19 => ((b & c) | ((!b) & d), 0x5a827999),
                    20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                    _ => (b ^ c ^ d, 0xca62c1d6),
                };
                let temp = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(wi);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = temp;
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
            h[4] = h[4].wrapping_add(e);
        }
        let mut out = [0u8; 20];
        for (i, v) in h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }

    pub fn base64_encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = *chunk.get(1).unwrap_or(&0) as u32;
            let b2 = *chunk.get(2).unwrap_or(&0) as u32;
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 63) as usize] as char);
            out.push(TABLE[((triple >> 12) & 63) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((triple >> 6) & 63) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(triple & 63) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    pub fn accept_key(client_key: &str) -> String {
        let mut buf = Vec::with_capacity(client_key.len() + WS_GUID.len());
        buf.extend_from_slice(client_key.trim().as_bytes());
        buf.extend_from_slice(WS_GUID);
        base64_encode(&sha1(&buf))
    }

    pub fn encode_client_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
        let len = payload.len();
        let mut frame = Vec::with_capacity(len + 14);
        frame.push(0x80 | (opcode & 0x0f));
        if len < 126 {
            frame.push(0x80 | len as u8);
        } else if len <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, &b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i & 3]);
        }
        frame
    }

    pub struct Frame {
        pub fin: bool,
        pub opcode: u8,
        pub payload: Vec<u8>,
    }

    pub fn decode_frame(buf: &mut Vec<u8>, max_payload: usize) -> Result<Option<Frame>> {
        if buf.len() < 2 {
            return Ok(None);
        }
        let b0 = buf[0];
        let b1 = buf[1];
        let fin = (b0 & 0x80) != 0;
        let opcode = b0 & 0x0f;
        let masked = (b1 & 0x80) != 0;
        let mut len = (b1 & 0x7f) as usize;
        let mut pos = 2usize;
        if len == 126 {
            if buf.len() < 4 {
                return Ok(None);
            }
            len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
            pos = 4;
        } else if len == 127 {
            if buf.len() < 10 {
                return Ok(None);
            }
            let raw = u64::from_be_bytes([
                buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8], buf[9],
            ]);
            if raw > max_payload as u64 {
                return Err("API yanıtı çok büyük.");
            }
            len = raw as usize;
            pos = 10;
        }
        if len > max_payload {
            return Err("API yanıtı çok büyük.");
        }
        let mask_len = if masked { 4 } else { 0 };
        let end = pos
            .checked_add(mask_len)
            .and_then(|v| v.checked_add(len))
            .ok_or("API yanıtı çok büyük.")?;
        if buf.len() < end {
            return Ok(None);
        }
        let mask = if masked {
            let m = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
            pos += 4;
            Some(m)
        } else {
            None
        };
        let mut payload = buf[pos..pos + len].to_vec();
        if let Some(m) = mask {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= m[i & 3];
            }
        }
        buf.drain(..pos + len);
        Ok(Some(Frame {
            fin,
            opcode,
            payload,
        }))
    }

    #[cfg(unix)]
    pub fn validate_target(host: &str, path: &str) -> Result<(String, u16)> {
        if !path.starts_with('/') || path.len() > 32768 || path.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err("Geçersiz bağlantı adresi.");
        }
        let (name, port) = match host.split_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().map_err(|_| super::NET)?),
            None => (host, 443),
        };
        if !super::is_valid_hostname(name) || port == 0 {
            return Err(super::NET);
        }
        Ok((name.to_owned(), port))
    }

    #[test]
    fn rfc6455_accept_key_and_frame_roundtrip() {
        assert!(super::is_valid_hostname("cloud.boosteroid.com"));
        assert!(!super::is_valid_hostname("bad..boosteroid.com"));
        assert!(!super::is_valid_hostname("-bad.boosteroid.com"));
        assert!(!super::is_valid_hostname("bad-.boosteroid.com"));
        assert!(!super::is_valid_hostname(""));
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let mut wire = encode_client_frame(1, b"hello", [1, 2, 3, 4]);
        let decoded = decode_frame(&mut wire, 1024).unwrap().unwrap();
        assert!(decoded.fin);
        assert_eq!(decoded.opcode, 1);
        assert_eq!(decoded.payload, b"hello");
        assert!(wire.is_empty());

        let mut frag = vec![0x01, 0x03, b'a', b'b', b'c', 0x80, 0x02, b'd', b'e'];
        let f1 = decode_frame(&mut frag, 1024).unwrap().unwrap();
        let f2 = decode_frame(&mut frag, 1024).unwrap().unwrap();
        assert!(!f1.fin && f1.opcode == 1 && f1.payload == b"abc");
        assert!(f2.fin && f2.opcode == 0 && f2.payload == b"de");
        assert!(decode_frame(&mut frag, 1024).unwrap().is_none());
    }
}

#[cfg(unix)]
mod unix_impl {
    use super::{ws_proto, Result, LIMIT, NET};
    use std::{
        io::{Read, Write},
        process::Stdio,
        sync::{
            mpsc::{sync_channel, Receiver},
            Arc, Mutex,
        },
        thread,
        time::{Duration, Instant},
    };

    enum ReadErr {
        WouldBlock,
        Closed,
    }

    fn escape_curl_cfg(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                c if (c as u32) < 0x20 || c == '\x7f' => (),
                _ => out.push(c),
            }
        }
        out
    }

    fn curl_request(
        host: &str,
        path: &str,
        headers: &str,
        body: Option<&str>,
        max_bytes: usize,
        accept_override: Option<&str>,
        follow_https_redirects: bool,
    ) -> Result<(u16, Vec<u8>)> {
        let (name, port) = ws_proto::validate_target(host, path)?;
        let url = if port == 443 {
            format!("https://{name}{path}")
        } else {
            format!("https://{name}:{port}{path}")
        };
        let mut cfg = String::new();
        cfg.push_str(&format!("url = \"{}\"\n", escape_curl_cfg(&url)));
        if let Some(acc) = accept_override {
            cfg.push_str(&format!("header = \"Accept: {}\"\n", escape_curl_cfg(acc)));
        } else {
            cfg.push_str("header = \"Origin: https://cloud.boosteroid.com\"\n");
            cfg.push_str("header = \"Accept: application/json\"\n");
            cfg.push_str("header = \"Content-Type: application/json\"\n");
        }
        for line in headers.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with("Accept: image/") {
                cfg.push_str(&format!("header = \"{}\"\n", escape_curl_cfg(trimmed)));
            }
        }
        let mut args = vec![
            "-q".to_owned(),
            "--silent".to_owned(),
            "--proto".to_owned(),
            "=https".to_owned(),
            "--max-time".to_owned(),
            "12".to_owned(),
            "--max-filesize".to_owned(),
            max_bytes.to_string(),
            "--user-agent".to_owned(),
            crate::account::CLIENT.to_owned(),
            "--write-out".to_owned(),
            "\n%{http_code}".to_owned(),
            "-K".to_owned(),
            "-".to_owned(),
        ];
        if follow_https_redirects {
            args.extend([
                "--location".to_owned(),
                "--max-redirs".to_owned(),
                "3".to_owned(),
                "--proto-redir".to_owned(),
                "=https".to_owned(),
            ]);
        }
        if let Some(data) = body {
            args.push("--request".to_owned());
            args.push("POST".to_owned());
            if !data.is_empty() {
                cfg.push_str(&format!("data = \"{}\"\n", escape_curl_cfg(data)));
            } else {
                cfg.push_str("data = \"\"\n");
            }
        }
        let mut child = crate::account::helper("curl")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| NET)?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(cfg.as_bytes()).map_err(|_| NET)?;
        }
        let output = child.wait_with_output().map_err(|_| NET)?;
        if !output.status.success() {
            return Err(NET);
        }
        let pos = output
            .stdout
            .iter()
            .rposition(|&b| b == b'\n')
            .ok_or(NET)?;
        let code_str = std::str::from_utf8(&output.stdout[pos + 1..]).map_err(|_| NET)?;
        let status: u16 = code_str.trim().parse().map_err(|_| NET)?;
        let mut payload = output.stdout;
        payload.truncate(pos);
        if payload.len() > max_bytes {
            return Err("API yanıtı çok büyük.");
        }
        Ok((status, payload))
    }

    pub fn http(host: &str, path: &str, headers: &str, body: Option<&str>) -> Result<(u16, String)> {
        let (status, raw) = curl_request(host, path, headers, body, LIMIT, None, false)?;
        let text = String::from_utf8(raw).map_err(|_| NET)?;
        Ok((status, text))
    }

    pub fn cover_bytes(host: &str, path: &str) -> Result<Vec<u8>> {
        let (status, raw) = curl_request(
            host,
            path,
            "",
            None,
            4 * 1024 * 1024,
            Some("image/jpeg,image/png,image/webp,*/*;q=0.8"),
            false,
        )?;
        if status != 200 {
            return Err(NET);
        }
        Ok(raw)
    }

    #[cfg(target_os = "macos")]
    use macos_tls::TlsStream;
    #[cfg(target_os = "linux")]
    use linux_tls::TlsStream;

    #[cfg(target_os = "macos")]
    mod macos_tls {
        use super::{ReadErr, Result, NET};
        use std::{
            ffi::c_void,
            io::{Read, Write},
            net::{TcpStream, ToSocketAddrs},
            ptr, thread,
            time::{Duration, Instant},
        };

        // macOS SecureTransport (Security.framework) TLS stream with full Keychain CA validation.
        type SslCtx = *mut c_void;
        type SslReadFn =
            unsafe extern "C" fn(conn: *mut c_void, data: *mut c_void, len: *mut usize) -> i32;
        type SslWriteFn =
            unsafe extern "C" fn(conn: *mut c_void, data: *const c_void, len: *mut usize) -> i32;

        const ERR_SSL_WOULD_BLOCK: i32 = -9803;
        const ERR_SSL_CLOSED_GRACEFUL: i32 = -9805;
        const ERR_IO: i32 = -36;

        #[link(name = "Security", kind = "framework")]
        extern "C" {
            fn SSLCreateContext(alloc: *const c_void, side: i32, kind: i32) -> SslCtx;
            fn SSLSetIOFuncs(ctx: SslCtx, read_fn: SslReadFn, write_fn: SslWriteFn) -> i32;
            fn SSLSetConnection(ctx: SslCtx, conn: *mut c_void) -> i32;
            fn SSLSetPeerDomainName(ctx: SslCtx, name: *const u8, len: usize) -> i32;
            fn SSLHandshake(ctx: SslCtx) -> i32;
            fn SSLRead(ctx: SslCtx, data: *mut c_void, len: usize, processed: *mut usize) -> i32;
            fn SSLWrite(ctx: SslCtx, data: *const c_void, len: usize, processed: *mut usize) -> i32;
            fn SSLClose(ctx: SslCtx) -> i32;
        }
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            fn CFRelease(item: *const c_void);
        }

        unsafe extern "C" fn ssl_read_cb(
            conn: *mut c_void,
            data: *mut c_void,
            len: *mut usize,
        ) -> i32 {
            let stream = &mut *conn.cast::<TcpStream>();
            let want = *len;
            let slice = std::slice::from_raw_parts_mut(data.cast::<u8>(), want);
            match stream.read(slice) {
                Ok(0) => {
                    *len = 0;
                    ERR_SSL_CLOSED_GRACEFUL
                }
                Ok(n) => {
                    *len = n;
                    if n < want {
                        ERR_SSL_WOULD_BLOCK
                    } else {
                        0
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    *len = 0;
                    ERR_SSL_WOULD_BLOCK
                }
                Err(_) => {
                    *len = 0;
                    ERR_IO
                }
            }
        }

        unsafe extern "C" fn ssl_write_cb(
            conn: *mut c_void,
            data: *const c_void,
            len: *mut usize,
        ) -> i32 {
            let stream = &mut *conn.cast::<TcpStream>();
            let want = *len;
            let slice = std::slice::from_raw_parts(data.cast::<u8>(), want);
            match stream.write(slice) {
                Ok(0) => {
                    *len = 0;
                    ERR_SSL_CLOSED_GRACEFUL
                }
                Ok(n) => {
                    *len = n;
                    if n < want {
                        ERR_SSL_WOULD_BLOCK
                    } else {
                        0
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    *len = 0;
                    ERR_SSL_WOULD_BLOCK
                }
                Err(_) => {
                    *len = 0;
                    ERR_IO
                }
            }
        }

        pub(super) struct TlsStream {
            ctx: SslCtx,
            _tcp: Box<TcpStream>,
        }
        unsafe impl Send for TlsStream {}
        impl Drop for TlsStream {
            fn drop(&mut self) {
                unsafe {
                    if !self.ctx.is_null() {
                        SSLClose(self.ctx);
                        CFRelease(self.ctx);
                    }
                }
            }
        }
        impl TlsStream {
            pub(super) fn connect(host: &str, port: u16) -> Result<Self> {
                let addr = (host, port)
                    .to_socket_addrs()
                    .map_err(|_| NET)?
                    .next()
                    .ok_or(NET)?;
                let tcp =
                    TcpStream::connect_timeout(&addr, Duration::from_secs(6)).map_err(|_| NET)?;
                let _ = tcp.set_nodelay(true);
                let _ = tcp.set_read_timeout(Some(Duration::from_millis(25)));
                let _ = tcp.set_write_timeout(Some(Duration::from_secs(6)));
                let mut boxed = Box::new(tcp);
                unsafe {
                    let ctx =
                        SSLCreateContext(ptr::null(), 1 /* kSSLClientSide */, 0 /* kSSLStreamType */);
                    if ctx.is_null() {
                        return Err(NET);
                    }
                    let conn_ptr: *mut TcpStream = &mut *boxed;
                    if SSLSetIOFuncs(ctx, ssl_read_cb, ssl_write_cb) != 0
                        || SSLSetConnection(ctx, conn_ptr.cast()) != 0
                        || SSLSetPeerDomainName(ctx, host.as_ptr(), host.len()) != 0
                    {
                        CFRelease(ctx);
                        return Err(NET);
                    }
                    let deadline = Instant::now() + Duration::from_secs(8);
                    loop {
                        let st = SSLHandshake(ctx);
                        if st == 0 {
                            break;
                        }
                        if st == ERR_SSL_WOULD_BLOCK && Instant::now() < deadline {
                            thread::sleep(Duration::from_millis(5));
                            continue;
                        }
                        SSLClose(ctx);
                        CFRelease(ctx);
                        return Err(NET);
                    }
                    Ok(Self { ctx, _tcp: boxed })
                }
            }
            pub(super) fn write_all(&mut self, data: &[u8]) -> Result<()> {
                let mut sent = 0usize;
                let deadline = Instant::now() + Duration::from_secs(6);
                while sent < data.len() {
                    let mut processed = 0usize;
                    let st = unsafe {
                        SSLWrite(
                            self.ctx,
                            data[sent..].as_ptr().cast(),
                            data.len() - sent,
                            &mut processed,
                        )
                    };
                    sent += processed;
                    if st == 0 {
                        continue;
                    }
                    if st == ERR_SSL_WOULD_BLOCK && Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    return Err("Kontrol kanalı kapandı.");
                }
                Ok(())
            }
            pub(super) fn read_some(&mut self, buf: &mut [u8]) -> std::result::Result<usize, ReadErr> {
                let mut processed = 0usize;
                let st = unsafe {
                    SSLRead(
                        self.ctx,
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        &mut processed,
                    )
                };
                if processed > 0 {
                    Ok(processed)
                } else if st == ERR_SSL_WOULD_BLOCK {
                    Err(ReadErr::WouldBlock)
                } else {
                    Err(ReadErr::Closed)
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    mod linux_tls {
        use super::{ReadErr, Result, NET};
        use crate::native::{lib_sym, load_lib_name};
        use std::{
            ffi::{c_char, c_long, c_void, CString},
            net::{TcpStream, ToSocketAddrs},
            os::unix::io::AsRawFd,
            ptr,
            sync::OnceLock,
            thread,
            time::{Duration, Instant},
        };

        // Dynamically loaded OpenSSL (3.x / 1.1) with full system CA & hostname verification.
        // Avoids hard-linking libssl in DT_NEEDED to stay portable and keep glibc <= 2.35.
        const SSL_VERIFY_PEER: i32 = 1;
        const SSL_CTRL_MODE: i32 = 33;
        const SSL_MODE_ENABLE_PARTIAL_WRITE: c_long = 0x1;
        const SSL_MODE_ACCEPT_MOVING_WRITE_BUFFER: c_long = 0x2;
        const SSL_CTRL_SET_TLSEXT_HOSTNAME: i32 = 55;
        const TLSEXT_NAMETYPE_HOST_NAME: c_long = 0;
        const SSL_ERROR_WANT_READ: i32 = 2;
        const SSL_ERROR_WANT_WRITE: i32 = 3;

        struct OpenSslApi {
            tls_client_method: unsafe extern "C" fn() -> *const c_void,
            ctx_new: unsafe extern "C" fn(*const c_void) -> *mut c_void,
            ctx_free: unsafe extern "C" fn(*mut c_void),
            ctx_default_verify_paths: unsafe extern "C" fn(*mut c_void) -> i32,
            ctx_set_verify: unsafe extern "C" fn(*mut c_void, i32, *const c_void),
            ssl_new: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
            ssl_free: unsafe extern "C" fn(*mut c_void),
            ssl_set_fd: unsafe extern "C" fn(*mut c_void, i32) -> i32,
            ssl_set1_host: unsafe extern "C" fn(*mut c_void, *const c_char) -> i32,
            ssl_ctrl: unsafe extern "C" fn(*mut c_void, i32, c_long, *mut c_void) -> c_long,
            ssl_connect: unsafe extern "C" fn(*mut c_void) -> i32,
            ssl_read: unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> i32,
            ssl_write: unsafe extern "C" fn(*mut c_void, *const c_void, i32) -> i32,
            ssl_get_error: unsafe extern "C" fn(*mut c_void, i32) -> i32,
            ssl_shutdown: unsafe extern "C" fn(*mut c_void) -> i32,
        }

        impl OpenSslApi {
            fn load() -> Result<&'static Self> {
                static SSL: OnceLock<Result<OpenSslApi>> = OnceLock::new();
                SSL.get_or_init(|| {
                    for name in ["libssl.so.3", "libssl.so.1.1", "libssl.so"] {
                        let module = load_lib_name(name);
                        if module.is_null() {
                            continue;
                        }
                        macro_rules! sym {
                            ($sym:expr, $ty:ty) => {{
                                let ptr = lib_sym(module, $sym);
                                if ptr.is_null() {
                                    return Err("OpenSSL (libssl) sürümü uyumsuz.");
                                }
                                unsafe { std::mem::transmute::<*mut c_void, $ty>(ptr) }
                            }};
                        }
                        return Ok(Self {
                            tls_client_method: sym!(
                                c"TLS_client_method",
                                unsafe extern "C" fn() -> *const c_void
                            ),
                            ctx_new: sym!(
                                c"SSL_CTX_new",
                                unsafe extern "C" fn(*const c_void) -> *mut c_void
                            ),
                            ctx_free: sym!(c"SSL_CTX_free", unsafe extern "C" fn(*mut c_void)),
                            ctx_default_verify_paths: sym!(
                                c"SSL_CTX_set_default_verify_paths",
                                unsafe extern "C" fn(*mut c_void) -> i32
                            ),
                            ctx_set_verify: sym!(
                                c"SSL_CTX_set_verify",
                                unsafe extern "C" fn(*mut c_void, i32, *const c_void)
                            ),
                            ssl_new: sym!(
                                c"SSL_new",
                                unsafe extern "C" fn(*mut c_void) -> *mut c_void
                            ),
                            ssl_free: sym!(c"SSL_free", unsafe extern "C" fn(*mut c_void)),
                            ssl_set_fd: sym!(
                                c"SSL_set_fd",
                                unsafe extern "C" fn(*mut c_void, i32) -> i32
                            ),
                            ssl_set1_host: sym!(
                                c"SSL_set1_host",
                                unsafe extern "C" fn(*mut c_void, *const c_char) -> i32
                            ),
                            ssl_ctrl: sym!(
                                c"SSL_ctrl",
                                unsafe extern "C" fn(
                                    *mut c_void,
                                    i32,
                                    c_long,
                                    *mut c_void,
                                ) -> c_long
                            ),
                            ssl_connect: sym!(
                                c"SSL_connect",
                                unsafe extern "C" fn(*mut c_void) -> i32
                            ),
                            ssl_read: sym!(
                                c"SSL_read",
                                unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> i32
                            ),
                            ssl_write: sym!(
                                c"SSL_write",
                                unsafe extern "C" fn(*mut c_void, *const c_void, i32) -> i32
                            ),
                            ssl_get_error: sym!(
                                c"SSL_get_error",
                                unsafe extern "C" fn(*mut c_void, i32) -> i32
                            ),
                            ssl_shutdown: sym!(
                                c"SSL_shutdown",
                                unsafe extern "C" fn(*mut c_void) -> i32
                            ),
                        });
                    }
                    Err("OpenSSL (libssl) bulunamadı.")
                })
                .as_ref()
                .map_err(|e| *e)
            }
        }

        pub(super) struct TlsStream {
            api: &'static OpenSslApi,
            ctx: *mut c_void,
            ssl: *mut c_void,
            _tcp: TcpStream,
        }
        unsafe impl Send for TlsStream {}
        impl Drop for TlsStream {
            fn drop(&mut self) {
                unsafe {
                    if !self.ssl.is_null() {
                        (self.api.ssl_shutdown)(self.ssl);
                        (self.api.ssl_free)(self.ssl);
                    }
                    if !self.ctx.is_null() {
                        (self.api.ctx_free)(self.ctx);
                    }
                }
            }
        }
        impl TlsStream {
            pub(super) fn connect(host: &str, port: u16) -> Result<Self> {
                let api = OpenSslApi::load()?;
                let host_cstr = CString::new(host).map_err(|_| NET)?;
                let addr = (host, port)
                    .to_socket_addrs()
                    .map_err(|_| NET)?
                    .next()
                    .ok_or(NET)?;
                let tcp =
                    TcpStream::connect_timeout(&addr, Duration::from_secs(6)).map_err(|_| NET)?;
                let _ = tcp.set_nodelay(true);
                tcp.set_nonblocking(true).map_err(|_| NET)?;
                unsafe {
                    let ctx = (api.ctx_new)((api.tls_client_method)());
                    if ctx.is_null() {
                        return Err(NET);
                    }
                    if (api.ctx_default_verify_paths)(ctx) != 1 {
                        (api.ctx_free)(ctx);
                        return Err(NET);
                    }
                    (api.ctx_set_verify)(ctx, SSL_VERIFY_PEER, ptr::null());
                    let ssl = (api.ssl_new)(ctx);
                    if ssl.is_null() {
                        (api.ctx_free)(ctx);
                        return Err(NET);
                    }
                    (api.ssl_ctrl)(
                        ssl,
                        SSL_CTRL_MODE,
                        SSL_MODE_ENABLE_PARTIAL_WRITE | SSL_MODE_ACCEPT_MOVING_WRITE_BUFFER,
                        ptr::null_mut(),
                    );
                    if (api.ssl_set1_host)(ssl, host_cstr.as_ptr()) != 1
                        || (api.ssl_ctrl)(
                            ssl,
                            SSL_CTRL_SET_TLSEXT_HOSTNAME,
                            TLSEXT_NAMETYPE_HOST_NAME,
                            host_cstr.as_ptr().cast_mut().cast(),
                        ) != 1
                        || (api.ssl_set_fd)(ssl, tcp.as_raw_fd()) != 1
                    {
                        (api.ssl_free)(ssl);
                        (api.ctx_free)(ctx);
                        return Err(NET);
                    }
                    let deadline = Instant::now() + Duration::from_secs(8);
                    loop {
                        let ret = (api.ssl_connect)(ssl);
                        if ret == 1 {
                            break;
                        }
                        let err = (api.ssl_get_error)(ssl, ret);
                        if matches!(err, SSL_ERROR_WANT_READ | SSL_ERROR_WANT_WRITE)
                            && Instant::now() < deadline
                        {
                            thread::sleep(Duration::from_millis(5));
                            continue;
                        }
                        (api.ssl_free)(ssl);
                        (api.ctx_free)(ctx);
                        return Err(NET);
                    }
                    Ok(Self {
                        api,
                        ctx,
                        ssl,
                        _tcp: tcp,
                    })
                }
            }
            pub(super) fn write_all(&mut self, data: &[u8]) -> Result<()> {
                let mut sent = 0usize;
                let deadline = Instant::now() + Duration::from_secs(6);
                while sent < data.len() {
                    let chunk_len = (data.len() - sent).min(i32::MAX as usize) as i32;
                    let ret = unsafe {
                        (self.api.ssl_write)(self.ssl, data[sent..].as_ptr().cast(), chunk_len)
                    };
                    if ret > 0 {
                        sent += ret as usize;
                        continue;
                    }
                    let err = unsafe { (self.api.ssl_get_error)(self.ssl, ret) };
                    if matches!(err, SSL_ERROR_WANT_READ | SSL_ERROR_WANT_WRITE)
                        && Instant::now() < deadline
                    {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    return Err("Kontrol kanalı kapandı.");
                }
                Ok(())
            }
            pub(super) fn read_some(&mut self, buf: &mut [u8]) -> std::result::Result<usize, ReadErr> {
                let chunk_len = buf.len().min(i32::MAX as usize) as i32;
                let ret = unsafe {
                    (self.api.ssl_read)(self.ssl, buf.as_mut_ptr().cast(), chunk_len)
                };
                if ret > 0 {
                    Ok(ret as usize)
                } else {
                    let err = unsafe { (self.api.ssl_get_error)(self.ssl, ret) };
                    if matches!(err, SSL_ERROR_WANT_READ | SSL_ERROR_WANT_WRITE) {
                        Err(ReadErr::WouldBlock)
                    } else {
                        Err(ReadErr::Closed)
                    }
                }
            }
        }
    }

    fn random_bytes<const N: usize>() -> Result<[u8; N]> {
        let mut out = [0u8; N];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut out))
            .map_err(|_| NET)?;
        Ok(out)
    }

    pub struct Socket {
        tls: Arc<Mutex<TlsStream>>,
        pub messages: Receiver<(Instant, String)>,
    }

    impl Socket {
        pub fn connect(host: &str, path: &str) -> Result<Self> {
            let (name, port) = ws_proto::validate_target(host, path)?;
            let mut tls = TlsStream::connect(&name, port)?;
            let key = ws_proto::base64_encode(&random_bytes::<16>()?);
            let expected_accept = ws_proto::accept_key(&key);
            let host_hdr = if port == 443 {
                name.clone()
            } else {
                format!("{name}:{port}")
            };
            let req = format!(
                "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nOrigin: https://cloud.boosteroid.com\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nUser-Agent: {}\r\n\r\n",
                crate::account::CLIENT
            );
            tls.write_all(req.as_bytes())?;

            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            let deadline = Instant::now() + Duration::from_secs(10);
            let header_end = loop {
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos;
                }
                if raw.len() > 16384 || Instant::now() >= deadline {
                    return Err("WebSocket bağlantısı reddedildi.");
                }
                match tls.read_some(&mut chunk) {
                    Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    Err(ReadErr::WouldBlock) => thread::sleep(Duration::from_millis(5)),
                    Err(ReadErr::Closed) => return Err("WebSocket bağlantısı reddedildi."),
                }
            };
            let head = std::str::from_utf8(&raw[..header_end])
                .map_err(|_| "WebSocket bağlantısı reddedildi.")?;
            let status_line = head.lines().next().unwrap_or("");
            if !status_line.contains(" 101 ") && !status_line.ends_with(" 101") {
                return Err("WebSocket bağlantısı reddedildi.");
            }
            let accept_ok = head.lines().skip(1).any(|line| {
                line.split_once(':')
                    .is_some_and(|(k, v)| {
                        k.trim().eq_ignore_ascii_case("sec-websocket-accept")
                            && v.trim() == expected_accept
                    })
            });
            if !accept_ok {
                return Err("WebSocket bağlantısı reddedildi.");
            }
            let mut ws_buf = raw[header_end + 4..].to_vec();
            let (tx, messages) = sync_channel(128);
            let shared = Arc::new(Mutex::new(tls));
            let reader = shared.clone();
            thread::spawn(move || {
                let mut frag_buf = Vec::new();
                let mut in_frag = false;
                let mut buf = [0u8; 16384];
                loop {
                    let read_res = {
                        let Ok(mut guard) = reader.lock() else { break };
                        guard.read_some(&mut buf)
                    };
                    match read_res {
                        Ok(n) => ws_buf.extend_from_slice(&buf[..n]),
                        Err(ReadErr::WouldBlock) => {
                            thread::sleep(Duration::from_millis(3));
                            continue;
                        }
                        Err(ReadErr::Closed) => break,
                    }
                    if ws_buf.len() > LIMIT * 2 {
                        break;
                    }
                    loop {
                        let frame = match ws_proto::decode_frame(&mut ws_buf, LIMIT) {
                            Ok(Some(f)) => f,
                            Ok(None) => break,
                            Err(_) => return,
                        };
                        match frame.opcode {
                            0x8 => return,
                            0x9 => {
                                if let Ok(mask) = random_bytes::<4>() {
                                    let pong =
                                        ws_proto::encode_client_frame(0xA, &frame.payload, mask);
                                    if let Ok(mut guard) = reader.lock() {
                                        let _ = guard.write_all(&pong);
                                    }
                                }
                            }
                            0xA => (),
                            0x1 | 0x2 => {
                                if frame.fin {
                                    in_frag = false;
                                    frag_buf.clear();
                                    if let Ok(s) = String::from_utf8(frame.payload) {
                                        if tx.send((Instant::now(), s)).is_err() {
                                            return;
                                        }
                                    }
                                } else {
                                    in_frag = true;
                                    frag_buf = frame.payload;
                                }
                            }
                            0x0 if in_frag => {
                                if frag_buf.len() + frame.payload.len() > LIMIT {
                                    return;
                                }
                                frag_buf.extend_from_slice(&frame.payload);
                                if frame.fin {
                                    in_frag = false;
                                    let data = std::mem::take(&mut frag_buf);
                                    if let Ok(s) = String::from_utf8(data) {
                                        if tx.send((Instant::now(), s)).is_err() {
                                            return;
                                        }
                                    }
                                }
                            }
                            _ => (),
                        }
                    }
                }
            });
            Ok(Self {
                tls: shared,
                messages,
            })
        }

        pub fn send(&self, msg: &str) -> Result<()> {
            let mask = random_bytes::<4>()?;
            let frame = ws_proto::encode_client_frame(0x1, msg.as_bytes(), mask);
            let mut guard = self.tls.lock().map_err(|_| "Kontrol kanalı kapandı.")?;
            guard.write_all(&frame)
        }
    }
}

#[cfg(unix)]
pub use unix_impl::{cover_bytes, http, Socket};
#[cfg(windows)]
impl Drop for Socket {
    fn drop(&mut self) {
        unsafe {
            WinHttpWebSocketShutdown(self.shared.handle.0, 1000, nil(), 0);
        }
    }
}
