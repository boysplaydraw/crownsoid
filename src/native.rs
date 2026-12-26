#[path = "transport.rs"]
pub(crate) mod transport;
// Native media checks (Windows, macOS, Linux). No credentials or SDP cross the UI boundary.
#[path = "avcodec.rs"]
pub(crate) mod avcodec;
#[path = "rtp.rs"]
mod rtp;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::{
    ffi::{c_char, c_void, CString},
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver},
        OnceLock,
    },
};

pub(crate) fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            #[cfg(target_os = "macos")]
            dirs.push(dir.join("../Frameworks"));
            #[cfg(target_os = "linux")]
            dirs.push(dir.join("../lib/crownsoid"));
            dirs.push(dir.to_owned());
        }
    }
    #[cfg(windows)]
    dirs.push(PathBuf::from(r"C:\Program Files\obs-studio\bin\64bit"));
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/opt/homebrew/lib"));
        dirs.push(PathBuf::from("/usr/local/lib"));
        dirs.push(PathBuf::from("/Applications/OBS.app/Contents/Frameworks"));
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push(PathBuf::from("/app/lib"));
        dirs.push(PathBuf::from("/usr/local/lib"));
        dirs.push(PathBuf::from("/usr/lib/x86_64-linux-gnu"));
        dirs.push(PathBuf::from("/usr/lib/aarch64-linux-gnu"));
        dirs.push(PathBuf::from("/usr/lib64"));
        dirs.push(PathBuf::from("/usr/lib"));
    }
    dirs
}

type Result<T> = std::result::Result<T, &'static str>;
const RTC_ERR: &str = "WebRTC teklifi oluşturulamadı.";
const DLL_ERR: &str = "libdatachannel bulunamadı.";
pub struct Probe {
    pub message: String,
    result: Option<Receiver<String>>,
}
impl Probe {
    pub fn start(prefs: [usize; 4], mbps: u8, session: Option<crate::account::Session>) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let local = match offer(prefs, mbps) {
                Ok(_) => "WebRTC teklifi oluşturuldu".to_string(),
                Err(e) => e.into(),
            };
            let index = prefs[2].max(1);
            let decoded = if prefs[3] != 2 && avcodec::verify(index, true).is_ok() {
                format!("GPU • {}", crate::OPTIONS[2][index])
            } else {
                match avcodec::check(index) {
                    Ok(name) => format!("CPU • {name}"),
                    Err(e) => e.to_owned(),
                }
            };
            let remote = match crate::account::gateway_count(session.as_ref()) {
                Ok(n) => format!("API • {n} ağ geçidi"),
                Err(e) => e.to_string(),
            };
            let _ = tx.send(format!("{local}   /   {decoded}\n{remote}"));
        });
        Self {
            result: Some(rx),
            message: "WebRTC ve Boosteroid ağ geçitleri kontrol ediliyor...".into(),
        }
    }
    pub fn pending(&self) -> bool {
        self.result.is_some()
    }
    pub fn poll(&mut self) {
        let Some(rx) = &self.result else { return };
        self.message = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => "Bağlantı kontrolü tamamlanamadı.".into(),
        };
        self.result = None;
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}
#[cfg(unix)]
extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
#[cfg(target_os = "macos")]
const RTLD_FLAGS: i32 = 0x2 | 0x4; // RTLD_NOW | RTLD_LOCAL
#[cfg(target_os = "linux")]
const RTLD_FLAGS: i32 = 0x2; // RTLD_NOW (RTLD_LOCAL == 0; 0x4 is RTLD_NOLOAD on Linux!)
#[cfg(windows)]
pub(super) fn load_lib(path: &std::path::Path) -> *mut c_void {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x900) }
}
#[cfg(windows)]
pub(super) fn lib_sym(module: *mut c_void, name: &std::ffi::CStr) -> *mut c_void {
    unsafe { GetProcAddress(module, name.as_ptr()) }
}
#[cfg(unix)]
pub(super) fn load_lib(path: &std::path::Path) -> *mut c_void {
    use std::os::unix::ffi::OsStrExt;
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return std::ptr::null_mut();
    };
    unsafe { dlopen(cpath.as_ptr(), RTLD_FLAGS) }
}
#[cfg(unix)]
pub(crate) fn load_lib_name(name: &str) -> *mut c_void {
    let Ok(cpath) = CString::new(name) else {
        return std::ptr::null_mut();
    };
    unsafe { dlopen(cpath.as_ptr(), RTLD_FLAGS) }
}
#[cfg(unix)]
pub(crate) fn lib_sym(module: *mut c_void, name: &std::ffi::CStr) -> *mut c_void {
    unsafe { dlsym(module, name.as_ptr()) }
}

type Add = unsafe extern "C" fn(i32, *const c_char) -> i32;
type Remove = unsafe extern "C" fn(i32) -> i32;
type GetSdp = unsafe extern "C" fn(i32, *mut c_char, i32) -> i32;
type TwoStrings = unsafe extern "C" fn(i32, *const c_char, *const c_char) -> i32;
struct Api {
    set_local: Add,
    local: GetSdp,
    remote: TwoStrings,
    candidate: TwoStrings,
    is_open: unsafe extern "C" fn(i32) -> bool,
    read: unsafe extern "C" fn(i32, *mut c_char, *mut i32) -> i32,
    send: unsafe extern "C" fn(i32, *const c_char, i32) -> i32,
    request_key: Remove,
    rtcp: Remove,
    create: unsafe extern "C" fn(*const Config) -> i32,
    add_track: Add,
    add_channel: Add,
    offer: unsafe extern "C" fn(i32, *mut c_char, i32) -> i32,
    remove_pc: Remove,
    remove_track: Remove,
    remove_channel: Remove,
}
// All options are default. RTC's C configuration structure has grown over
// different minor releases. Keep trailing storage zeroed for optional fields.
#[repr(C)]
struct Config {
    servers: *const *const c_char,
    count: i32,
    defaults: [u64; 30],
}
impl Api {
    fn bind(module: *mut c_void) -> Result<Self> {
        macro_rules! export {
            ($name:expr,$ty:ty) => {{
                let symbol = lib_sym(module, $name);
                if symbol.is_null() {
                    return Err("libdatachannel sürümü uyumsuz.");
                }
                unsafe { std::mem::transmute::<*mut c_void, $ty>(symbol) }
            }};
        }
        Ok(Api {
            set_local: export!(c"rtcSetLocalDescription", Add),
            local: export!(c"rtcGetLocalDescription", GetSdp),
            remote: export!(c"rtcSetRemoteDescription", TwoStrings),
            candidate: export!(c"rtcAddRemoteCandidate", TwoStrings),
            is_open: export!(c"rtcIsOpen", unsafe extern "C" fn(i32) -> bool),
            read: export!(
                c"rtcReceiveMessage",
                unsafe extern "C" fn(i32, *mut c_char, *mut i32) -> i32
            ),
            send: export!(
                c"rtcSendMessage",
                unsafe extern "C" fn(i32, *const c_char, i32) -> i32
            ),
            request_key: export!(c"rtcRequestKeyframe", Remove),
            rtcp: export!(c"rtcChainRtcpReceivingSession", Remove),
            create: export!(
                c"rtcCreatePeerConnection",
                unsafe extern "C" fn(*const Config) -> i32
            ),
            add_track: export!(c"rtcAddTrack", Add),
            add_channel: export!(c"rtcCreateDataChannel", Add),
            offer: export!(
                c"rtcCreateOffer",
                unsafe extern "C" fn(i32, *mut c_char, i32) -> i32
            ),
            remove_pc: export!(c"rtcDeletePeerConnection", Remove),
            remove_track: export!(c"rtcDeleteTrack", Remove),
            remove_channel: export!(c"rtcDeleteDataChannel", Remove),
        })
    }
    fn load() -> Result<&'static Self> {
        static API: OnceLock<Result<Api>> = OnceLock::new();
        API.get_or_init(|| {
            #[cfg(windows)]
            let names: &[&str] = &["datachannel.dll"];
            #[cfg(target_os = "macos")]
            let names: &[&str] = &[
                "libdatachannel.dylib",
                "libdatachannel.0.22.dylib",
                "libdatachannel.0.21.dylib",
            ];
            #[cfg(target_os = "linux")]
            let names: &[&str] = &[
                "libdatachannel.so.0.25",
                "libdatachannel.so.0",
                "libdatachannel.so",
                "libdatachannel.so.0.22",
                "libdatachannel.so.0.21",
                "libdatachannel.so.0.20",
            ];
            for dir in search_dirs() {
                for lib_name in names {
                    let path = dir.join(lib_name);
                    if !path.is_file() {
                        continue;
                    }
                    let module = load_lib(&path);
                    if !module.is_null() {
                        return Self::bind(module);
                    }
                }
            }
            #[cfg(unix)]
            for lib_name in names {
                let module = load_lib_name(lib_name);
                if !module.is_null() {
                    return Self::bind(module);
                }
            }
            Err(DLL_ERR)
        })
        .as_ref()
        .map_err(|s| *s)
    }
}

struct Peer {
    api: &'static Api,
    id: i32,
    tracks: Vec<i32>,
    control: Option<i32>,
}
impl Drop for Peer {
    fn drop(&mut self) {
        unsafe {
            if let Some(id) = self.control {
                (self.api.remove_channel)(id);
            }
            for &track in &self.tracks {
                (self.api.remove_track)(track);
            }
            (self.api.remove_pc)(self.id);
        }
    }
}
impl Peer {
    fn new() -> Result<Self> {
        Self::with_ice(&[])
    }
    fn with_ice(ice: &[CString]) -> Result<Self> {
        let servers: Vec<_> = ice.iter().map(|s| s.as_ptr()).collect();
        let api = Api::load()?;
        let config = Config {
            servers: if servers.is_empty() {
                std::ptr::null()
            } else {
                servers.as_ptr()
            },
            count: servers.len() as i32,
            defaults: [0; 30],
        };
        let id = unsafe { (api.create)(&config) };
        if id < 0 {
            return Err(RTC_ERR);
        }
        Ok(Self {
            api,
            id,
            tracks: vec![],
            control: None,
        })
    }
    fn add_track(&mut self, sdp: &str) -> Result<()> {
        let sdp = CString::new(sdp).map_err(|_| RTC_ERR)?;
        let track = unsafe { (self.api.add_track)(self.id, sdp.as_ptr()) };
        if track < 0 {
            return Err(RTC_ERR);
        }
        unsafe {
            (self.api.rtcp)(track);
        }
        self.tracks.push(track);
        Ok(())
    }
    fn describe(&mut self) -> Result<String> {
        let dc = unsafe { (self.api.add_channel)(self.id, c"ClientDataChannel".as_ptr()) };
        if dc < 0 {
            return Err(RTC_ERR);
        }
        self.control = Some(dc);
        let mut data = vec![0u8; 65536];
        let size =
            unsafe { (self.api.offer)(self.id, data.as_mut_ptr().cast(), data.len() as i32) };
        if size <= 0 || size as usize > data.len() {
            return Err(RTC_ERR);
        }
        data.truncate(size as usize);
        if data.last() == Some(&0) {
            data.pop();
        }
        let text = String::from_utf8(data).map_err(|_| RTC_ERR)?;
        if ![
            "m=audio ",
            "m=video ",
            "m=application ",
            "a=fingerprint:",
            "a=ice-ufrag:",
        ]
        .iter()
        .all(|field| text.lines().any(|line| line.starts_with(field)))
        {
            return Err(RTC_ERR);
        }
        Ok(text)
    }
}

fn video(prefs: [usize; 4], mbps: u8) -> Result<String> {
    let fps = [60, 90, 120, 30].get(prefs[1]).ok_or(RTC_ERR)?;
    let codecs = [(96, "H264"), (98, "H265"), (100, "AV1")];
    let selected = match prefs[2] {
        0 => &codecs[..],
        1..=3 => &codecs[prefs[2] - 1..prefs[2]],
        4 => &[(100, "AV1"), (96, "H264")][..],
        5 => &[(98, "H265"), (96, "H264")][..],
        _ => return Err(RTC_ERR),
    };
    let mut m = "m=video 9 UDP/TLS/RTP/SAVPF".to_string();
    for (pt, _) in selected {
        m.push_str(&format!(" {pt}"))
    }
    m.push_str(&format!(
        "\r\nb=AS:{}\r\na=mid:1\r\na=recvonly\r\na=rtcp-mux\r\na=framerate:{fps}\r\n",
        u32::from(mbps) * 1000
    ));
    for (pt, name) in selected {
        m.push_str(&format!(
            "a=rtpmap:{pt} {name}/90000\r\na=rtcp-fb:{pt} nack\r\na=rtcp-fb:{pt} nack pli\r\n"
        ));
        if *name == "H264" {
            m.push_str("a=fmtp:96 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f\r\n")
        }
    }
    Ok(m)
}
fn offer(prefs: [usize; 4], mbps: u8) -> Result<String> {
    let mut peer = Peer::new()?;
    peer.add_track("m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:0\r\na=recvonly\r\na=rtcp-mux\r\na=rtpmap:111 opus/48000/2\r\na=fmtp:111 minptime=10;useinbandfec=1;stereo=1\r\n")?;
    peer.add_track(&video(prefs, mbps)?)?;
    peer.describe()
}

#[test]
fn preferences_map_to_receive_only_tracks() {
    for (index, name) in [(1, "H264"), (2, "H265"), (3, "AV1")] {
        let m = video([0, 3, index, 0], 45).unwrap();
        assert_eq!(m.matches("a=rtpmap").count(), 1);
        assert!(m.contains(&format!("{name}/90000")));
        assert!(m.contains("b=AS:45000\r\n"));
        assert!(m.contains("a=framerate:30\r\n"));
        assert!(m.contains("a=recvonly"));
    }
    assert_eq!(video([0; 4], 1).unwrap().matches("a=rtpmap").count(), 3);
    assert_eq!(
        video([0, 0, 4, 0], 1).unwrap().matches("a=rtpmap").count(),
        2
    );
    assert!(video([0, 0, 5, 0], 1)
        .unwrap()
        .starts_with("m=video 9 UDP/TLS/RTP/SAVPF 98 96"));
    assert!(video([0, 0, 6, 0], 1).is_err());
}
#[test]
#[ignore = "requires Windows x64 libdatachannel with media enabled"]
fn native_offers() {
    for (index, codec) in [(0, "H264"), (1, "H264"), (2, "H265"), (3, "AV1")] {
        let sdp = offer([0, 3, index, 0], 25).unwrap();
        assert!(sdp.contains(&format!("{codec}/90000")));
        assert!(sdp.contains("opus/48000/2"));
        assert!(sdp.contains("webrtc-datachannel"));
        assert_eq!(sdp.matches("a=recvonly").count(), 2);
    }
}
