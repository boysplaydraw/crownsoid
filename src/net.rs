//! Synchronous WinHTTP operations belong on worker threads. TLS certificate
//! checks stay enabled. No automatic redirects for tickets or account headers.
use std::{
    ffi::c_void,
    ptr::null_mut as nil,
    sync::mpsc::{sync_channel, Receiver},
    thread,
};
type Ptr = *mut c_void;
type W = *const u16;
type Result<T> = std::result::Result<T, &'static str>;
const NET: &str = "Boosteroid bağlantısı kurulamadı.";
const LIMIT: usize = 2 * 1024 * 1024;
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
struct Handle(Ptr);
impl Handle {
    fn new(p: Ptr) -> Result<Self> {
        if p.is_null() {
            Err(NET)
        } else {
            Ok(Self(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Request {
    handle: Handle,
    status: u32,
    _connection: Handle,
    _session: Handle,
}
fn open(host: &str, path: &str, headers: &str, body: Option<&str>, ws: bool) -> Result<Request> {
    if !path.starts_with('/') || path.len() > 32768 || path.chars().any(char::is_control) {
        return Err("Geçersiz bağlantı adresi.");
    }
    let (name, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| NET)?),
        None => (host, 443),
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || port == 0
    {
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
pub fn http(host: &str, path: &str, headers: &str, body: Option<&str>) -> Result<(u16, String)> {
    let (status,out) = read_body(open(host,path,headers,body,false)?,LIMIT)?;
    Ok((status,String::from_utf8(out).map_err(|_|NET)?))
}
pub fn cover_bytes(host:&str,path:&str)->Result<Vec<u8>>{
    let req=open(host,path,"Accept: image/jpeg,image/png,image/webp\r\n",None,false)?;
    if req.status!=200{return Err(NET)}
    Ok(read_body(req,4*1024*1024)?.1)
}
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
struct SocketHandles {
    handle: Handle,
    _request: Request,
}
unsafe impl Send for SocketHandles {}
unsafe impl Sync for SocketHandles {}
pub struct Socket {
    shared: std::sync::Arc<SocketHandles>,
    pub messages: Receiver<(std::time::Instant, String)>,
}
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
impl Drop for Socket {
    fn drop(&mut self) {
        unsafe {
            WinHttpWebSocketShutdown(self.shared.handle.0, 1000, nil(), 0);
        }
    }
}
