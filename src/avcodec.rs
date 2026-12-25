//! Native FFmpeg decoder (Windows FFmpeg 8, macOS FFmpeg 7/8, Linux FFmpeg 4.4-8).
//! No process, file or browser sits between a compressed frame and the decoder.
#[cfg(unix)]
use super::load_lib_name;
use super::{lib_sym, load_lib, search_dirs, Result};
use std::{
    ffi::{c_char, c_void},
    ptr::null_mut,
    sync::OnceLock,
};
type Ptr = *mut c_void;
type Free = unsafe extern "C" fn(*mut Ptr);
type Alloc = unsafe extern "C" fn() -> Ptr;
#[cfg(windows)]
const LIB: &str = "FFmpeg 8 bulunamadı.";
#[cfg(not(windows))]
const LIB: &str = "FFmpeg bulunamadı.";
const CODEC: &str = "CPU çözücü açılamadı.";
const BAD: &str = "Kare çözülemedi.";
struct Api {
    option: unsafe extern "C" fn(*mut Ptr, *const c_char, *const c_char, i32) -> i32,
    free_options: Free,
    scaler: unsafe extern "C" fn(Ptr, i32, i32, i32, i32, i32, i32, i32, Ptr, Ptr, Ptr) -> Ptr,
    scale: unsafe extern "C" fn(
        Ptr,
        *const *const u8,
        *const i32,
        i32,
        i32,
        *const *mut u8,
        *const i32,
    ) -> i32,
    free_scaler: unsafe extern "C" fn(Ptr),
    find: unsafe extern "C" fn(*const c_char) -> Ptr,
    alloc: unsafe extern "C" fn(Ptr) -> Ptr,
    open: unsafe extern "C" fn(Ptr, Ptr, *mut Ptr) -> i32,
    free: Free,
    alloc_packet: Alloc,
    free_packet: Free,
    alloc_frame: Alloc,
    free_frame: Free,
    alloc_bytes: unsafe extern "C" fn(usize) -> Ptr,
    free_bytes: unsafe extern "C" fn(Ptr),
    from_data: unsafe extern "C" fn(Ptr, Ptr, i32) -> i32,
    send: unsafe extern "C" fn(Ptr, Ptr) -> i32,
    receive: unsafe extern "C" fn(Ptr, Ptr) -> i32,
}
impl Api {
    fn try_bind(util: Ptr, codec: Ptr, load_sw: impl FnOnce() -> Ptr) -> Result<Option<Api>> {
        macro_rules! sym {
            ($lib:expr,$name:expr,$type:ty) => {{
                let ptr = lib_sym($lib, $name);
                if ptr.is_null() {
                    return Err(LIB);
                }
                unsafe { std::mem::transmute::<Ptr, $type>(ptr) }
            }};
        }
        let cv = sym!(codec, c"avcodec_version", unsafe extern "C" fn() -> u32);
        let uv = sym!(util, c"avutil_version", unsafe extern "C" fn() -> u32);
        let majors = unsafe { (cv() >> 16, uv() >> 16) };
        #[cfg(windows)]
        let ok_majors = majors == (62, 60);
        #[cfg(target_os = "macos")]
        let ok_majors = (61..=62).contains(&majors.0) && (59..=60).contains(&majors.1);
        #[cfg(target_os = "linux")]
        let ok_majors = (58..=62).contains(&majors.0) && (56..=60).contains(&majors.1);
        if !ok_majors {
            return Ok(None);
        }
        let sw = load_sw();
        if sw.is_null() {
            return Err("libswscale bulunamadı.");
        }
        Ok(Some(Api {
            option: sym!(
                util,
                c"av_dict_set",
                unsafe extern "C" fn(*mut Ptr, *const c_char, *const c_char, i32) -> i32
            ),
            free_options: sym!(util, c"av_dict_free", Free),
            scaler: sym!(
                sw,
                c"sws_getCachedContext",
                unsafe extern "C" fn(Ptr, i32, i32, i32, i32, i32, i32, i32, Ptr, Ptr, Ptr) -> Ptr
            ),
            scale: sym!(
                sw,
                c"sws_scale",
                unsafe extern "C" fn(
                    Ptr,
                    *const *const u8,
                    *const i32,
                    i32,
                    i32,
                    *const *mut u8,
                    *const i32,
                ) -> i32
            ),
            free_scaler: sym!(sw, c"sws_freeContext", unsafe extern "C" fn(Ptr)),
            find: sym!(
                codec,
                c"avcodec_find_decoder_by_name",
                unsafe extern "C" fn(*const c_char) -> Ptr
            ),
            alloc: sym!(codec, c"avcodec_alloc_context3", unsafe extern "C" fn(Ptr) -> Ptr),
            open: sym!(
                codec,
                c"avcodec_open2",
                unsafe extern "C" fn(Ptr, Ptr, *mut Ptr) -> i32
            ),
            free: sym!(codec, c"avcodec_free_context", Free),
            alloc_packet: sym!(codec, c"av_packet_alloc", Alloc),
            free_packet: sym!(codec, c"av_packet_free", Free),
            alloc_frame: sym!(util, c"av_frame_alloc", Alloc),
            free_frame: sym!(util, c"av_frame_free", Free),
            alloc_bytes: sym!(util, c"av_mallocz", unsafe extern "C" fn(usize) -> Ptr),
            free_bytes: sym!(util, c"av_free", unsafe extern "C" fn(Ptr)),
            from_data: sym!(
                codec,
                c"av_packet_from_data",
                unsafe extern "C" fn(Ptr, Ptr, i32) -> i32
            ),
            send: sym!(
                codec,
                c"avcodec_send_packet",
                unsafe extern "C" fn(Ptr, Ptr) -> i32
            ),
            receive: sym!(
                codec,
                c"avcodec_receive_frame",
                unsafe extern "C" fn(Ptr, Ptr) -> i32
            ),
        }))
    }
    fn load() -> Result<&'static Api> {
        static API: OnceLock<Result<Api>> = OnceLock::new();
        API.get_or_init(|| {
            #[cfg(windows)]
            let sets: &[(&str, &str, &str)] = &[("avutil-60.dll", "avcodec-62.dll", "swscale-9.dll")];
            #[cfg(target_os = "macos")]
            let sets: &[(&str, &str, &str)] = &[
                ("libavutil.60.dylib", "libavcodec.62.dylib", "libswscale.9.dylib"),
                ("libavutil.59.dylib", "libavcodec.61.dylib", "libswscale.8.dylib"),
                ("libavutil.dylib", "libavcodec.dylib", "libswscale.dylib"),
            ];
            #[cfg(target_os = "linux")]
            let sets: &[(&str, &str, &str)] = &[
                ("libavutil.so.60", "libavcodec.so.62", "libswscale.so.9"),
                ("libavutil.so.59", "libavcodec.so.61", "libswscale.so.8"),
                ("libavutil.so.58", "libavcodec.so.60", "libswscale.so.7"),
                ("libavutil.so.57", "libavcodec.so.59", "libswscale.so.6"),
                ("libavutil.so.56", "libavcodec.so.58", "libswscale.so.5"),
                ("libavutil.so", "libavcodec.so", "libswscale.so"),
            ];
            for dir in search_dirs() {
                for &(util_name, codec_name, sw_name) in sets {
                    if !dir.join(codec_name).is_file() || !dir.join(util_name).is_file() {
                        continue;
                    }
                    let util = load_lib(&dir.join(util_name));
                    let codec = load_lib(&dir.join(codec_name));
                    if util.is_null() || codec.is_null() {
                        continue;
                    }
                    if let Some(api) = Self::try_bind(util, codec, || load_lib(&dir.join(sw_name)))? {
                        return Ok(api);
                    }
                }
            }
            #[cfg(unix)]
            for &(util_name, codec_name, sw_name) in sets {
                let util = load_lib_name(util_name);
                let codec = load_lib_name(codec_name);
                if util.is_null() || codec.is_null() {
                    continue;
                }
                if let Some(api) = Self::try_bind(util, codec, || load_lib_name(sw_name))? {
                    return Ok(api);
                }
            }
            Err(LIB)
        })
        .as_ref()
        .map_err(|e| *e)
    }
}
#[repr(C)]
struct Frame {
    planes: [*const u8; 8],
    strides: [i32; 8],
    extended: *const *const u8,
    width: i32,
    height: i32,
    samples: i32,
    format: i32,
}
pub(super) struct Decoder {
    pub gpu: bool,
    api: &'static Api,
    context: Ptr,
    scaler: Ptr,
    frame: Ptr,
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            if !self.scaler.is_null() {
                (self.api.free_scaler)(self.scaler);
            }
            (self.api.free_frame)(&mut self.frame);
            (self.api.free)(&mut self.context);
        }
    }
}
impl Decoder {
    pub(super) fn open(index: usize) -> Result<Self> {
        Self::backend(index, false)
    }
    pub(super) fn preferred(index: usize, preference: usize) -> Result<Self> {
        if preference != 2 {
            if let Ok(decoder) = Self::backend(index, true) {
                return Ok(decoder);
            }
        }
        Self::open(index)
    }
    fn backend(index: usize, gpu: bool) -> Result<Self> {
        #[cfg(target_os = "macos")]
        if gpu {
            return Err(CODEC);
        }
        let api = Api::load()?;
        let names: &[_] = match index {
            1 if gpu => &[c"h264_cuvid"],
            2 if gpu => &[c"hevc_cuvid"],
            3 if gpu => &[c"av1_cuvid"],
            0 => &[c"opus"],
            1 => &[c"h264"],
            2 => &[c"hevc"],
            3 => &[c"libdav1d", c"libaom-av1", c"av1"],
            _ => return Err(CODEC),
        };
        for name in names {
            unsafe {
                let codec = (api.find)(name.as_ptr());
                if codec.is_null() {
                    continue;
                }
                let d = Self {
                    gpu,
                    api,
                    context: (api.alloc)(codec),
                    scaler: null_mut(),
                    frame: (api.alloc_frame)(),
                };
                if d.context.is_null() || d.frame.is_null() {
                    return Err(CODEC);
                }
                let mut options = null_mut();
                if gpu {
                    (api.option)(&mut options, c"delay".as_ptr(), c"0".as_ptr(), 0);
                }
                if index != 0 {
                    (api.option)(&mut options, c"flags".as_ptr(), c"+low_delay".as_ptr(), 0);
                }
                let status = (api.open)(d.context, codec, &mut options);
                (api.free_options)(&mut options);
                if status >= 0 {
                    return Ok(d);
                }
            }
        }
        Err(CODEC)
    }
    fn submit(&mut self, unit: &[u8]) -> Result<()> {
        if unit.is_empty() || unit.len() > 16 * 1024 * 1024 {
            return Err(BAD);
        }
        unsafe {
            let mut packet = (self.api.alloc_packet)();
            if packet.is_null() {
                return Err(BAD);
            }
            // av_packet_from_data takes ownership on success. FFmpeg requires 64 padding bytes.
            let data = (self.api.alloc_bytes)(unit.len() + 64);
            if data.is_null() {
                (self.api.free_packet)(&mut packet);
                return Err(BAD);
            }
            std::ptr::copy_nonoverlapping(unit.as_ptr(), data.cast::<u8>(), unit.len());
            if (self.api.from_data)(packet, data, unit.len() as i32) < 0 {
                (self.api.free_bytes)(data);
                (self.api.free_packet)(&mut packet);
                return Err(BAD);
            }
            let ret = (self.api.send)(self.context, packet);
            (self.api.free_packet)(&mut packet);
            if ret < 0 {
                return Err(BAD);
            }
        }
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<&Frame>> {
        #[cfg(target_os = "macos")]
        const EAGAIN_NEG: i32 = -35;
        #[cfg(not(target_os = "macos"))]
        const EAGAIN_NEG: i32 = -11;
        unsafe {
            match (self.api.receive)(self.context, self.frame) {
                0 => Ok(Some(&*self.frame.cast::<Frame>())),
                EAGAIN_NEG => Ok(None),
                _ => Err(BAD),
            }
        }
    }
}

pub(crate) fn check(index: usize) -> Result<&'static str> {
    verify(index, false)
}
pub(super) fn verify(index: usize, gpu: bool) -> Result<&'static str> {
    let (name, sample): (&str, &[u8]) = match index {
        1 => ("H.264", include_bytes!("../assets/codec/blue.h264.rtp")),
        2 => ("H.265", include_bytes!("../assets/codec/blue.hevc.rtp")),
        3 => ("AV1", include_bytes!("../assets/codec/blue.obu.rtp")),
        _ => return Err(CODEC),
    };
    let mut decoder = Decoder::backend(index, gpu)?;
    let unit = super::rtp::Video::default().push(sample)?.ok_or(BAD)?;
    if gpu {
        let (unit, width, height): (&[u8], _, _) = match index {
            2 => (include_bytes!("../assets/codec/blue360.hevc"), 640, 360),
            3 => (include_bytes!("../assets/codec/blue360.obu"), 640, 360),
            _ => (&unit, 64, 64),
        };
        for _ in 0..6 {
            if let Some(p) = decoder.video(unit, index)? {
                return if p.gpu
                    && p.w == width
                    && p.h == height
                    && p.pixels[2] > 200
                    && p.pixels[0] < 60
                {
                    Ok(name)
                } else {
                    Err(BAD)
                };
            }
        }
        return Err(BAD);
    }
    decoder.submit(&unit)?;
    let frame = decoder.receive()?.ok_or(BAD)?;
    if (frame.width, frame.height, frame.format) != (64, 64, 0)
        || frame.planes[..3].iter().any(|p| p.is_null())
    {
        return Err(BAD);
    }
    // Blue, limited-range BT.601. Test actual luma and chroma, not just a codec registration.
    let [y, u, v] = unsafe { [*frame.planes[0], *frame.planes[1], *frame.planes[2]] };
    if y.abs_diff(41) > 6 || u.abs_diff(240) > 6 || v.abs_diff(110) > 6 {
        return Err(BAD);
    }
    Ok(name)
}
#[test]
#[ignore = "requires FFmpeg 8 x64 shared libraries"]
fn software_decoders() {
    for (index, codec) in [(1, "H.264"), (2, "H.265"), (3, "AV1")] {
        assert_eq!(check(index), Ok(codec));
    }
}
#[test]
#[ignore = "requires NVIDIA NVDEC and FFmpeg CUVID"]
fn nvidia_decoders() {
    for index in 1..=3 {
        assert!(verify(index, true).is_ok(), "GPU sample {index}");
    }
}

pub(crate) struct Picture {
    pub gpu: bool,
    pub pixels: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub ms: f32,
    pub decode_ms: f32,
    pub codec: usize,
}
impl Decoder {
    pub(super) fn video(&mut self, data: &[u8], codec: usize) -> Result<Option<Picture>> {
        let t = std::time::Instant::now();
        self.submit(data)?;
        let mut output = None;
        while self.receive()?.is_some() {
            unsafe {
                let decode_ms = t.elapsed().as_secs_f32() * 1000.;
                let f = &*self.frame.cast::<Frame>();
                let (w, h) = (f.width, f.height);
                if !(1..=7680).contains(&w) || !(1..=4320).contains(&h) || w * h > 16777216 {
                    return Err(BAD);
                }
                self.scaler = (self.api.scaler)(
                    self.scaler,
                    w,
                    h,
                    f.format,
                    w,
                    h,
                    26,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if self.scaler.is_null() {
                    return Err(BAD);
                }
                let mut pixels = vec![0u8; (w * h * 4) as usize + 64];
                let planes = [pixels.as_mut_ptr(), null_mut(), null_mut(), null_mut()];
                if (self.api.scale)(
                    self.scaler,
                    f.planes.as_ptr(),
                    f.strides.as_ptr(),
                    0,
                    h,
                    planes.as_ptr(),
                    [w * 4, 0, 0, 0].as_ptr(),
                ) != h
                {
                    return Err(BAD);
                }
                output = Some(Picture {
                    gpu: self.gpu,
                    pixels,
                    w,
                    h,
                    decode_ms,
                    codec,
                    ms: t.elapsed().as_secs_f32() * 1000.,
                });
            }
        }
        Ok(output)
    }
    pub(super) fn audio(&mut self, data: &[u8]) -> Result<Vec<f32>> {
        self.submit(data)?;
        let mut samples = vec![];
        while let Some(f) = self.receive()? {
            if f.samples <= 0
                || f.samples > 5760
                || f.format != 8
                || f.planes[0].is_null()
                || f.strides[0] < f.samples * 4
            {
                return Err(BAD);
            }
            let right = if f.planes[1].is_null() {
                f.planes[0]
            } else {
                f.planes[1]
            };
            for i in 0..f.samples as usize {
                unsafe {
                    samples.push(*f.planes[0].cast::<f32>().add(i));
                    samples.push(*right.cast::<f32>().add(i));
                }
            }
        }
        Ok(samples)
    }
}
#[cfg(target_os = "linux")]
pub(crate) fn decode_image(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if bytes.len() < 8 || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let codec_name = if bytes.starts_with(b"\xff\xd8") {
        c"mjpeg"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        c"webp"
    } else if bytes.starts_with(b"\x89PNG") {
        c"png"
    } else if bytes.starts_with(b"BM") {
        c"bmp"
    } else if bytes.starts_with(b"GIF8") {
        c"gif"
    } else {
        return None;
    };
    let api = Api::load().ok()?;
    let mut decoder = unsafe {
        let codec = (api.find)(codec_name.as_ptr());
        if codec.is_null() {
            return None;
        }
        let d = Decoder {
            gpu: false,
            api,
            context: (api.alloc)(codec),
            scaler: null_mut(),
            frame: (api.alloc_frame)(),
        };
        if d.context.is_null() || d.frame.is_null() {
            return None;
        }
        let mut options = null_mut();
        let status = (api.open)(d.context, codec, &mut options);
        (api.free_options)(&mut options);
        if status < 0 {
            return None;
        }
        d
    };
    decoder.submit(bytes).ok()?;
    let (src_w, src_h, src_fmt, planes, strides) = {
        let f = decoder.receive().ok()??;
        (f.width, f.height, f.format, f.planes, f.strides)
    };
    if !(1..=8192).contains(&src_w) || !(1..=8192).contains(&src_h) {
        return None;
    }
    let longest = src_w.max(src_h);
    let (dst_w, dst_h) = if longest > 480 {
        (
            (src_w as i64 * 480 / longest as i64).max(1) as i32,
            (src_h as i64 * 480 / longest as i64).max(1) as i32,
        )
    } else {
        (src_w, src_h)
    };
    unsafe {
        decoder.scaler = (decoder.api.scaler)(
            decoder.scaler,
            src_w,
            src_h,
            src_fmt,
            dst_w,
            dst_h,
            26, /* AV_PIX_FMT_RGBA */
            2,  /* SWS_BILINEAR */
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if decoder.scaler.is_null() {
            return None;
        }
        let out_len = (dst_w as usize) * (dst_h as usize) * 4;
        let mut pixels = vec![0u8; out_len + 64];
        let dst_planes = [pixels.as_mut_ptr(), null_mut(), null_mut(), null_mut()];
        let dst_strides = [dst_w * 4, 0, 0, 0];
        if (decoder.api.scale)(
            decoder.scaler,
            planes.as_ptr(),
            strides.as_ptr(),
            0,
            src_h,
            dst_planes.as_ptr(),
            dst_strides.as_ptr(),
        ) != dst_h
        {
            return None;
        }
        pixels.truncate(out_len);
        Some((pixels, dst_w as u32, dst_h as u32))
    }
}

#[test]
#[ignore = "FFmpeg shared libraries"]
fn display_ready_rgba_and_opus() {
    let mut d = Decoder::open(1).unwrap();
    let unit = super::rtp::Video::default()
        .push(include_bytes!("../assets/codec/blue.h264.rtp"))
        .unwrap()
        .unwrap();
    let p = d.video(&unit, 1).unwrap().unwrap();
    assert_eq!((p.w, p.h), (64, 64));
    assert!(p.pixels[2] > 240 && p.pixels[0] < 10 && p.pixels[3] == 255);
    let mut a = Decoder::open(0).unwrap();
    let audio = a.audio(&[0xf8, 0xff, 0xfe]).unwrap();
    assert_eq!(audio.len(), 1920);
}
