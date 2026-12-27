//! Public artwork only. Workers own WIC objects; textures stay on the render thread.
use crate::gfx::*;
use json::JsonValue;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::mpsc,
    time::{Duration, Instant},
};
#[cfg(windows)]
use std::{ffi::c_void, ptr::null_mut};

pub fn find(o: &JsonValue) -> Option<String> {
    [
        "cover",
        "coverUrl",
        "cover_url",
        "poster",
        "posterUrl",
        "poster_url",
        "image",
        "imageUrl",
        "image_url",
        "thumbnail",
        "banner",
        "backgroundImage",
        "background",
        "media",
        "images",
        "assets",
        "icon",
        "logo",
    ]
    .iter()
    .find_map(|k| value(&o[*k], 0))
}
pub fn valid_url(o: &JsonValue) -> Option<String> {
    value(o, 0)
}
fn value(o: &JsonValue, depth: u8) -> Option<String> {
    if depth > 3 {
        return None;
    }
    if let Some(raw) = o.as_str() {
        let s = raw.trim();
        if s.len() > 4096 {
            return None;
        }
        let url = if s.starts_with("//") {
            format!("https:{s}")
        } else if s.starts_with('/') {
            format!("https://cloud.boosteroid.com{s}")
        } else {
            s.to_string()
        };
        parts(&url)?;
        return Some(url);
    }
    if o.is_array() {
        return o.members().take(16).find_map(|v| value(v, depth + 1));
    }
    if !o.is_object() {
        return None;
    }
    [
        "url", "src", "imageUrl", "cover", "poster", "medium", "large", "original", "image", "path",
    ]
    .iter()
    .find_map(|k| value(&o[*k], depth + 1))
}
fn is_public_cover_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    if h.is_empty() || h.len() > 253 || !h.contains('.') || h.contains("..") {
        return false;
    }
    if h == "localhost"
        || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".internal")
    {
        return false;
    }
    // Reject bare IPv4 literals (including loopback, private, link-local metadata).
    if h.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    h.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn parts(url: &str) -> Option<(&str, &str)> {
    let s = url.strip_prefix("https://")?;
    let (host, path) = s.split_at(s.find('/')?);
    if !is_public_cover_host(host)
        || path.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return None;
    }
    Some((host, path))
}
struct Pixels(Vec<u8>, u32, u32);
#[cfg(windows)]
type Ptr = *mut c_void;
#[cfg(windows)]
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(p: Ptr, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const [u8; 16],
        outer: Ptr,
        ctx: u32,
        iid: *const [u8; 16],
        out: *mut Ptr,
    ) -> i32;
}
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: Ptr, flags: u32) -> Ptr;
    fn GetProcAddress(module: Ptr, name: *const std::ffi::c_char) -> Ptr;
}
#[cfg(windows)]
type Stream = unsafe extern "system" fn(*const u8, u32) -> Ptr;
#[cfg(windows)]
type Convert = unsafe extern "system" fn(*const [u8; 16], Ptr, *mut Ptr) -> i32;
#[cfg(windows)]
fn codecs() -> Option<(Stream, Convert)> {
    static API: std::sync::OnceLock<Option<(Stream, Convert)>> = std::sync::OnceLock::new();
    *API.get_or_init(|| unsafe {
        // Keep system libraries loaded as long as their function pointers are cached.
        let load = |name: &str, func: &std::ffi::CStr| {
            let name: Vec<_> = name.encode_utf16().chain([0]).collect();
            let module = LoadLibraryExW(name.as_ptr(), null_mut(), 0x800);
            if module.is_null() {
                return None;
            }
            let addr = GetProcAddress(module, func.as_ptr());
            (!addr.is_null()).then_some(addr)
        };
        Some((
            std::mem::transmute::<Ptr, Stream>(load("shlwapi.dll", c"SHCreateMemStream")?),
            std::mem::transmute::<Ptr, Convert>(load(
                "windowscodecs.dll",
                c"WICConvertBitmapSource",
            )?),
        ))
    })
}
#[cfg(windows)]
struct Com(Ptr);
#[cfg(windows)]
impl Com {
    fn make(f: impl FnOnce(*mut Ptr) -> i32) -> Option<Self> {
        let mut p = null_mut();
        if f(&mut p) < 0 || p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }
}
#[cfg(windows)]
macro_rules! call {
 ($obj:ident,$index:expr,$ty:ty,$($arg:expr),*)=>{{
    let f:$ty=std::mem::transmute(*(*($obj.0 as *const *const Ptr)).add($index));
    f($obj.0,$($arg),*)
 }}
}
#[cfg(windows)]
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let obj = self;
            call!(obj, 2, unsafe extern "system" fn(Ptr) -> u32,);
        }
    }
}
// WIC interface slots follow wincodec.h. GUIDs are in memory byte order on x64.
#[cfg(windows)]
fn decode(bytes: &[u8]) -> Option<Pixels> {
    const FACTORY: [u8; 16] = 0x0a4cda39559f3ba1_46159370cacaf262u128.to_le_bytes();
    const IID: [u8; 16] = 0x70ff35a9d754779c_4314c395ec5ec8a9u128.to_le_bytes();
    const RGBA: [u8; 16] = 0xe91a263599a2a8a7_43dd6a8df5c7ad2du128.to_le_bytes();
    unsafe {
        let factory = Com::make(|p| CoCreateInstance(&FACTORY, null_mut(), 1, &IID, p))?;
        let (stream_from_memory, convert) = codecs()?;
        let p = stream_from_memory(bytes.as_ptr(), bytes.len() as u32);
        if p.is_null() {
            return None;
        }
        let stream = Com(p);
        let decoder = Com::make(|p| {
            call!(
                factory,
                4,
                unsafe extern "system" fn(Ptr, Ptr, Ptr, u32, *mut Ptr) -> i32,
                stream.0,
                null_mut(),
                0,
                p
            )
        })?;
        let frame = Com::make(|p| {
            call!(
                decoder,
                13,
                unsafe extern "system" fn(Ptr, u32, *mut Ptr) -> i32,
                0,
                p
            )
        })?;
        let (mut w, mut h) = (0u32, 0u32);
        if call!(
            frame,
            3,
            unsafe extern "system" fn(Ptr, *mut u32, *mut u32) -> i32,
            &mut w,
            &mut h
        ) < 0
            || w == 0
            || h == 0
            || w.max(h) > 8192
            || w * h > 16000000
        {
            return None;
        }
        let longest = w.max(h);
        if longest > 480 {
            w = (w * 480 / longest).max(1);
            h = (h * 480 / longest).max(1);
        }
        let scaler = Com::make(|p| {
            call!(
                factory,
                11,
                unsafe extern "system" fn(Ptr, *mut Ptr) -> i32,
                p
            )
        })?;
        if call!(
            scaler,
            8,
            unsafe extern "system" fn(Ptr, Ptr, u32, u32, u32) -> i32,
            frame.0,
            w,
            h,
            2
        ) < 0
        {
            return None;
        }
        let rgba = Com::make(|p| convert(&RGBA, scaler.0, p))?;
        let mut data = vec![0; (w * h * 4) as usize];
        if call!(
            rgba,
            7,
            unsafe extern "system" fn(Ptr, Ptr, u32, u32, *mut u8) -> i32,
            null_mut(),
            4 * w,
            w * h * 4,
            data.as_mut_ptr()
        ) < 0
        {
            return None;
        }
        Some(Pixels(data, w, h))
    }
}
#[cfg(target_os = "macos")]
fn decode(bytes: &[u8]) -> Option<Pixels> {
    use std::{ffi::c_void, ptr::null};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFDataCreate(alloc: *const c_void, bytes: *const u8, length: isize) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }
    #[link(name = "ImageIO", kind = "framework")]
    extern "C" {
        fn CGImageSourceCreateWithData(
            data: *const c_void,
            options: *const c_void,
        ) -> *const c_void;
        fn CGImageSourceCreateImageAtIndex(
            isrc: *const c_void,
            index: usize,
            options: *const c_void,
        ) -> *const c_void;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGImageGetWidth(image: *const c_void) -> usize;
        fn CGImageGetHeight(image: *const c_void) -> usize;
        fn CGColorSpaceCreateDeviceRGB() -> *const c_void;
        fn CGColorSpaceRelease(space: *const c_void);
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: *const c_void,
            bitmap_info: u32,
        ) -> *mut c_void;
        fn CGContextSetInterpolationQuality(ctx: *mut c_void, quality: i32);
        fn CGContextDrawImage(ctx: *mut c_void, rect: CGRect, image: *const c_void);
        fn CGContextRelease(ctx: *mut c_void);
    }

    if bytes.len() < 8 || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    unsafe {
        let cf_data = CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize);
        if cf_data.is_null() {
            return None;
        }
        let src = CGImageSourceCreateWithData(cf_data, null());
        if src.is_null() {
            CFRelease(cf_data);
            return None;
        }
        let cg_img = CGImageSourceCreateImageAtIndex(src, 0, null());
        if cg_img.is_null() {
            CFRelease(src);
            CFRelease(cf_data);
            return None;
        }
        let (src_w, src_h) = (CGImageGetWidth(cg_img), CGImageGetHeight(cg_img));
        if !(1..=8192).contains(&src_w) || !(1..=8192).contains(&src_h) {
            CFRelease(cg_img);
            CFRelease(src);
            CFRelease(cf_data);
            return None;
        }
        let longest = src_w.max(src_h);
        let (w, h) = if longest > 480 {
            (
                (src_w * 480 / longest).max(1),
                (src_h * 480 / longest).max(1),
            )
        } else {
            (src_w, src_h)
        };
        let mut data = vec![0u8; w * h * 4];
        let space = CGColorSpaceCreateDeviceRGB();
        let ctx = if space.is_null() {
            std::ptr::null_mut()
        } else {
            // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12) => RGBA8888
            CGBitmapContextCreate(data.as_mut_ptr().cast(), w, h, 8, w * 4, space, 0x4001)
        };
        let ok = !ctx.is_null();
        if ok {
            CGContextSetInterpolationQuality(ctx, 3 /* kCGInterpolationHigh */);
            CGContextDrawImage(
                ctx,
                CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: w as f64,
                        height: h as f64,
                    },
                },
                cg_img,
            );
            CGContextRelease(ctx);
        }
        if !space.is_null() {
            CGColorSpaceRelease(space);
        }
        CFRelease(cg_img);
        CFRelease(src);
        CFRelease(cf_data);
        ok.then_some(Pixels(data, w as u32, h as u32))
    }
}
#[cfg(target_os = "linux")]
fn decode(bytes: &[u8]) -> Option<Pixels> {
    extern "C" {
        fn LoadImageFromMemory(
            file_type: *const std::ffi::c_char,
            data: *const u8,
            size: i32,
        ) -> Image;
        fn ImageFormat(image: *mut Image, new_format: i32);
        fn ImageResize(image: *mut Image, new_w: i32, new_h: i32);
        fn UnloadImage(image: Image);
    }
    if bytes.len() < 8 || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    if let Some((data, w, h)) = crate::native::avcodec::decode_image(bytes) {
        return Some(Pixels(data, w, h));
    }
    let ext = if bytes.starts_with(b"\x89PNG") {
        c".png"
    } else if bytes.starts_with(b"BM") {
        c".bmp"
    } else if bytes.starts_with(b"GIF8") {
        c".gif"
    } else {
        return None;
    };
    unsafe {
        let mut img = LoadImageFromMemory(ext.as_ptr(), bytes.as_ptr(), bytes.len() as i32);
        if img.0.is_null() || img.1 <= 0 || img.2 <= 0 || img.1 > 8192 || img.2 > 8192 {
            if !img.0.is_null() {
                UnloadImage(img);
            }
            return None;
        }
        ImageFormat(&mut img, 7 /* PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 */);
        let (mut w, mut h) = (img.1 as u32, img.2 as u32);
        let longest = w.max(h);
        if longest > 480 {
            w = (w * 480 / longest).max(1);
            h = (h * 480 / longest).max(1);
            ImageResize(&mut img, w as i32, h as i32);
        }
        let n = (w as usize) * (h as usize) * 4;
        let data = std::slice::from_raw_parts(img.0.cast::<u8>(), n).to_vec();
        UnloadImage(img);
        Some(Pixels(data, w, h))
    }
}
struct Entry {
    used: Instant,
    texture: Option<(Texture, f32, f32)>,
    pending: bool,
}
struct Cache {
    entries: HashMap<String, Entry>,
    tx: mpsc::SyncSender<String>,
    rx: mpsc::Receiver<(String, Option<Pixels>)>,
}
impl Cache {
    fn new() -> Self {
        let (tx, jobs) = mpsc::sync_channel::<String>(12);
        let (done, rx) = mpsc::sync_channel(4);
        let jobs = std::sync::Arc::new(std::sync::Mutex::new(jobs));
        for _ in 0..3 {
            let jobs = jobs.clone();
            let done = done.clone();
            let _ = std::thread::Builder::new()
                .name("cover".into())
                .spawn(move || {
                    #[cfg(windows)]
                    if unsafe { CoInitializeEx(null_mut(), 0) } < 0 {
                        return;
                    }
                    loop {
                        let job = jobs.lock().unwrap().recv();
                        let Ok(url) = job else { break };
                        let image = parts(&url)
                            .and_then(|(host, path)| crate::net::cover_bytes(host, path).ok())
                            .and_then(|bytes| decode(&bytes));
                        if done.send((url, image)).is_err() {
                            break;
                        }
                    }
                    #[cfg(windows)]
                    unsafe { CoUninitialize() }
                });
        }
        Self {
            entries: HashMap::new(),
            tx,
            rx,
        }
    }
}
thread_local! {static CACHE:RefCell<Option<Cache>>=const{RefCell::new(None)};}
pub fn draw(url: &str, r: Rect) -> bool {
    if url.is_empty() {
        return false;
    }
    CACHE.with_borrow_mut(|slot| {
        let c = slot.get_or_insert_with(Cache::new);
        if let Some(e) = c.entries.get_mut(url) {
            if let Some((texture, tw, th)) = e.texture {
                e.used = Instant::now();
                let Rect(_, _, w, h) = r;

                let scale = (tw / w).min(th / h);
                let src = Rect(
                    (tw - w * scale) / 2.,
                    (th - h * scale) / 2.,
                    w * scale,
                    h * scale,
                );
                unsafe {
                    DrawTexturePro(texture, src, r, V(0., 0.), 0., rgb(0xffffff));
                }
                return true;
            }
            if e.pending || e.used.elapsed() < Duration::from_secs(90) {
                return false;
            }
        }
        if c.tx.try_send(url.to_owned()).is_ok() {
            c.entries.insert(
                url.to_owned(),
                Entry {
                    used: Instant::now(),
                    texture: None,
                    pending: true,
                },
            );
        }
        false
    })
}
pub fn pump() {
    CACHE.with_borrow_mut(|slot| {
        let Some(c) = slot else { return };
        while let Ok((url, image)) = c.rx.try_recv() {
            if let Some(e) = c.entries.get_mut(&url) {
                e.pending = false;
                e.used = Instant::now();
                if let Some(Pixels(mut pixels, w, h)) = image {
                    unsafe {
                        let t = LoadTextureFromImage(Image(
                            pixels.as_mut_ptr().cast(),
                            w as i32,
                            h as i32,
                            1,
                            7,
                        ));
                        if t.valid() {
                            SetTextureFilter(t, 1);
                            e.texture = Some((t, w as f32, h as f32));
                        }
                    }
                }
            }
        }
        while c.entries.len() > 48 {
            let Some(key) = c
                .entries
                .iter()
                .filter(|(_, v)| !v.pending)
                .min_by_key(|(_, v)| v.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((t, _, _)) = c.entries.remove(&key).unwrap().texture {
                unsafe { UnloadTexture(t) }
            }
        }
    })
}
pub fn clear() {
    CACHE.with_borrow_mut(|slot| {
        if let Some(c) = slot.take() {
            for e in c.entries.into_values() {
                if let Some((t, _, _)) = e.texture {
                    unsafe { UnloadTexture(t) }
                }
            }
        }
    })
}
#[test]
fn covers_parse() {
    let o =
        json::parse(r#"{"cover":"data:bad","images":[{"url":"//cdn.boosteroid.com/test.jpg"}]}"#)
            .unwrap();
    assert_eq!(
        find(&o).as_deref(),
        Some("https://cdn.boosteroid.com/test.jpg")
    );
    assert!(parts("https://bad@host/test").is_none());
    assert!(parts("https://127.0.0.1/a.jpg").is_none());
    assert!(parts("https://169.254.169.254/latest").is_none());
    assert!(parts("https://10.0.0.1/a.jpg").is_none());
    assert!(parts("https://localhost/a.jpg").is_none());
    assert!(parts("https://bad..host/a.jpg").is_none());
    assert!(parts("https://internal.local/a.jpg").is_none());
    assert!(parts("https://cdn.example.com/a b.jpg").is_none());
    assert!(parts("https://cdn.boosteroid.com/test.jpg").is_some());
}
#[cfg(windows)]
#[test]
fn decode_cover() {
    unsafe { assert!(CoInitializeEx(null_mut(), 0) >= 0) }
    // 24-bit BMP with padded rows, built without any external fixture.
    let mut bmp = vec![0u8; 54 + 640 * 400 * 3];
    bmp[..2].copy_from_slice(b"BM");
    for (pos, val) in [
        (2, bmp.len() as u32),
        (10, 54),
        (14, 40),
        (18, 640),
        (22, 400),
        (26, 0x180001),
    ] {
        bmp[pos..pos + 4].copy_from_slice(&val.to_le_bytes());
    }
    let Pixels(buf, w, h) = decode(&bmp).unwrap();
    assert_eq!((w, h, buf.len()), (480, 300, 480 * 300 * 4));
    assert!(decode(b"not an image").is_none());
    unsafe { CoUninitialize() }
}
#[cfg(target_os = "macos")]
#[test]
fn decode_cover_macos() {
    // 24-bit bottom-up BMP: bottom half (rows 0..200) blue, top half (rows 200..400) red.
    let (w, h) = (640usize, 400usize);
    let mut bmp = vec![0u8; 54 + w * h * 3];
    bmp[..2].copy_from_slice(b"BM");
    for (pos, val) in [
        (2, bmp.len() as u32),
        (10, 54),
        (14, 40),
        (18, w as u32),
        (22, h as u32),
        (26, 0x180001),
    ] {
        bmp[pos..pos + 4].copy_from_slice(&val.to_le_bytes());
    }
    for y in 0..h {
        let bgr = if y < h / 2 { [255, 0, 0] } else { [0, 0, 255] };
        let row = 54 + y * w * 3;
        for x in 0..w {
            bmp[row + x * 3..row + x * 3 + 3].copy_from_slice(&bgr);
        }
    }
    let Pixels(buf, dw, dh) = decode(&bmp).unwrap();
    assert_eq!((dw, dh, buf.len()), (480, 300, 480 * 300 * 4));
    let top = &buf[0..4];
    let bot = &buf[(480 * 299) * 4..(480 * 299) * 4 + 4];
    assert!(top[0] > 240 && top[1] < 10 && top[2] < 10 && top[3] == 255, "top={top:?}");
    assert!(bot[0] < 10 && bot[1] < 10 && bot[2] > 240 && bot[3] == 255, "bot={bot:?}");
    assert!(decode(b"not an image").is_none());
}
