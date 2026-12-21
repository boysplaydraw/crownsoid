use crate::{
    account::Session,
    native::{avcodec::Picture, transport},
    *,
};
use json::{object, JsonValue};
use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
        Arc, Mutex,
    },
    thread,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct AudioStream(*mut c_void, *mut c_void, u32, u32, u32);
extern "C" {
    fn UpdateTexture(texture: Texture, pixels: *const u8);
    fn InitAudioDevice();
    fn IsAudioDeviceReady() -> bool;
    fn CloseAudioDevice();
    fn SetAudioStreamBufferSizeDefault(size: i32);
    fn LoadAudioStream(rate: u32, bits: u32, channels: u32) -> AudioStream;
    fn PlayAudioStream(audio: AudioStream);
    fn UnloadAudioStream(audio: AudioStream);
    fn IsAudioStreamProcessed(audio: AudioStream) -> bool;
    fn UpdateAudioStream(audio: AudioStream, samples: *const f32, count: i32);
    fn IsKeyDown(key: i32) -> bool;
    fn GetMouseDelta() -> V;
    fn DisableCursor();
    fn EnableCursor();
    fn IsWindowFocused() -> bool;
}
pub(crate) enum Event {
    Status(&'static str),
    Session(Session),
    Diagnostic(u16, Option<u32>),
    Stats(stats::Report),
    Cursor(bool),
    Pad(u32),
    Game(u64, bool),
    Terminated,
    End(&'static str),
}
type Frames = Arc<Mutex<Option<Picture>>>;
pub(crate) struct Link {
    end: Arc<AtomicBool>,
    pub prefs: [usize; 4],
    pub mbps: u8,
    pub hdr: bool,
    pub kb_lang: usize,
    stop: Arc<AtomicBool>,
    pub events: Sender<Event>,
    pub input: Receiver<JsonValue>,
    pub picture: Frames,
    pub audio: SyncSender<Vec<f32>>,
}
impl Link {
    pub fn ending(&self) -> bool {
        self.end.load(Ordering::Acquire)
    }
    pub fn note(&self, msg: &'static str) {
        let _ = self.events.send(Event::Status(msg));
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    fn run(&self, id: u64, mut session: Session) -> Result<(), &'static str> {
        self.note("Yerel çözücü hazırlanıyor...");
        transport::check()?;
        if self.stopped() {
            return Ok(());
        }
        let ticket = account::launch::launch(
            &mut session,
            id,
            &self.stop,
            &|s| self.note(s),
            |session| {
                let _ = self.events.send(Event::Session(session));
            },
            |status, code| {
                let _ = self.events.send(Event::Diagnostic(status, code));
            },
        );
        let _ = self.events.send(Event::Session(session.clone()));
        let (t, persisted) = ticket?;
        let _ = self.events.send(Event::Game(id, persisted));
        if self.stopped() {
            return Ok(());
        }
        let sid = t.id.clone();
        let stream = transport::run(self, t);
        if !self.ending() {
            return stream;
        }
        let result = account::launch::end_session(&mut session, id, &sid);
        let _ = self.events.send(Event::Session(session));
        result?;
        let _ = self.events.send(Event::Terminated);
        Ok(())
    }
}
pub struct Player {
    end: Arc<AtomicBool>,
    menu: bool,
    confirm: bool,
    choice: usize,
    chord: bool,
    ended: bool,
    status: &'static str,
    stop: Arc<AtomicBool>,
    finished: bool,
    detail: String,
    events: Receiver<Event>,
    input: SyncSender<JsonValue>,
    picture: Frames,
    tex: Option<Texture>,
    w: i32,
    h: i32,
    hud: hud::Hud,
    overlay: bool,
    scale_fill: bool,
    hud_pos: usize,
    hud_size: usize,
    hud_single_line: bool,
    hud_opacity: u8,
    sound: Option<AudioStream>,
    audio: Receiver<Vec<f32>>,
    samples: VecDeque<f32>,
    keys: [bool; 349],
    buttons: [bool; 5],
    visible: bool,
    locked: bool,
    pad: Option<i32>,
    pad_id: Option<u32>,
    pad_keys: [bool; 19],
    axes: [i32; 6],
    deadzone: f32,
    pad_mouse: bool,
    pad_mouse_chord: bool,
    pad_hud_chord: bool,
    pad_mouse_btns: [bool; 2],
    mx: f32,
    my: f32,
    last_wheel: Option<std::time::Instant>,
    toast: Option<(String, std::time::Instant)>,
}
impl Player {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        id: u64,
        session: Session,
        prefs: [usize; 4],
        mbps: u8,
        overlay: bool,
        scale_fill: bool,
        hud_pos: usize,
        hud_size: usize,
        hud_single_line: bool,
        hud_opacity: u8,
        hdr: bool,
        kb_lang: usize,
        deadzone: f32,
    ) -> Self {
        let (tx, events) = mpsc::channel();
        let (input, rx) = mpsc::sync_channel(512);
        let (audio_tx, audio) = mpsc::sync_channel(8);
        let picture = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let end = Arc::new(AtomicBool::new(false));
        let link = Link {
            end: end.clone(),
            prefs,
            mbps,
            hdr,
            kb_lang,
            stop: stop.clone(),
            events: tx,
            input: rx,
            picture: picture.clone(),
            audio: audio_tx,
        };
        thread::spawn(move || {
            let result = link.run(id, session);
            let _ = link
                .events
                .send(Event::End(result.err().unwrap_or("Yayın kapatıldı.")));
        });
        Self {
            end,
            menu: false,
            confirm: false,
            choice: 0,
            chord: false,
            ended: false,
            status: "Bağlanılıyor...",
            stop,
            finished: false,
            detail: String::new(),
            events,
            input,
            picture,
            tex: None,
            w: 0,
            h: 0,
            hud: hud::Hud::default(),
            overlay,
            scale_fill,
            hud_pos,
            hud_size,
            hud_single_line,
            hud_opacity,
            sound: None,
            audio,
            samples: VecDeque::new(),
            keys: [false; 349],
            buttons: [false; 5],
            visible: true,
            locked: false,
            pad: None,
            pad_id: None,
            pad_keys: [false; 19],
            axes: [0; 6],
            deadzone: deadzone.clamp(0.03, 0.30),
            pad_mouse: false,
            pad_mouse_chord: false,
            pad_hud_chord: false,
            pad_mouse_btns: [false; 2],
            mx: 0.5,
            my: 0.5,
            last_wheel: None,
            toast: None,
        }
    }
    fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_owned(), std::time::Instant::now()));
    }
    fn cycle_hud(&mut self) {
        if !self.overlay {
            self.overlay = true;
            self.hud_single_line = false;
            self.show_toast("Performans paneli: Ayrıntılı");
        } else if !self.hud_single_line {
            self.hud_single_line = true;
            self.show_toast("Performans paneli: Tek satır");
        } else {
            self.overlay = false;
            self.show_toast("Performans paneli: Kapalı");
        }
    }
    unsafe fn take_stream_screenshot(&mut self) {
        let base = std::env::var_os("USERPROFILE")
            .map(|p| std::path::PathBuf::from(p).join("Pictures").join("Crownsoid"))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let _ = std::fs::create_dir_all(&base);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let target = base.join(format!("crownsoid-{ts}.png"));
        if let Ok(c) = std::ffi::CString::new(target.to_string_lossy().as_bytes()) {
            TakeScreenshot(c.as_ptr());
            self.show_toast("Ekran görüntüsü kaydedildi (Pictures/Crownsoid)");
        }
    }
    fn send(&self, data: JsonValue) {
        if let Err(mpsc::TrySendError::Full(_)) = self.input.try_send(data) {
            self.stop.store(true, Ordering::Release);
        }
    }
    fn poll(&mut self, account: &mut account::Account) {
        loop {
            match self.events.try_recv() {
                Ok(Event::Terminated) => {
                    self.ended = true;
                    account.last_game = None;
                }
                Ok(Event::Game(id, persisted)) => {
                    account.last_game = Some(id);
                    if !persisted {
                        account.storage_error.get_or_insert("Oyun kimliği kaydedilemedi. Yeniden açılışta sunucudaki oturum aranacak.");
                    }
                }
                Ok(Event::Status(s)) => {
                    self.status = s;
                    self.detail.clear();
                }
                Ok(Event::Diagnostic(status, code)) => {
                    self.detail = match code {
                        Some(n) => format!("HTTP {status}   •   Kod {n}"),
                        None => format!("HTTP {status}"),
                    }
                }
                Ok(Event::Stats(report)) => self.hud.sample(report, std::time::Instant::now()),
                Ok(Event::Session(s)) => account.accept(s),
                Ok(Event::Cursor(v)) => self.visible = v,
                Ok(Event::Pad(id)) => {
                    self.pad_id = Some(id);
                    self.axes = [i32::MIN; 6];
                    self.pad_keys.fill(false);
                }
                Ok(Event::End(e)) => {
                    self.finished = true;
                    self.status = e;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    if !self.finished {
                        self.finished = true;
                        self.status = "Yayın işlemi durdu."
                    }
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
    }
    pub fn shutdown(&mut self, account: &mut account::Account) {
        self.stop.store(true, Ordering::Release);
        while !self.finished {
            self.poll(account);
            thread::sleep(std::time::Duration::from_millis(10))
        }
    }
    unsafe fn receive(&mut self) {
        let next = self.picture.lock().ok().and_then(|mut f| f.take());
        if let Some(mut frame) = next {
            self.hud.frame(
                frame.w,
                frame.h,
                frame.codec,
                frame.gpu,
                std::time::Instant::now(),
            );
            if self.w != frame.w || self.h != frame.h {
                if let Some(old) = self.tex.take() {
                    UnloadTexture(old)
                }
                self.w = frame.w;
                self.h = frame.h;
                let tex = LoadTextureFromImage(Image(
                    frame.pixels.as_mut_ptr().cast(),
                    frame.w,
                    frame.h,
                    1,
                    7,
                ));
                SetTextureFilter(tex, 1);
                self.tex = Some(tex);
                SetTargetFPS(144);
            } else if let Some(tex) = self.tex {
                UpdateTexture(tex, frame.pixels.as_ptr());
            }
        }
        for data in self.audio.try_iter().take(8) {
            self.samples.extend(data)
        }
        if self.samples.len() > 11520 {
            self.samples.drain(..self.samples.len() - 3840);
        }
        if self.sound.is_none() && self.samples.len() >= 1920 {
            if !IsAudioDeviceReady() {
                InitAudioDevice()
            }
            if IsAudioDeviceReady() {
                SetAudioStreamBufferSizeDefault(960);
                let s = LoadAudioStream(48000, 32, 2);
                if !s.0.is_null() {
                    PlayAudioStream(s);
                    self.sound = Some(s);
                }
            }
        }
        if let Some(s) = self.sound {
            while self.samples.len() >= 1920 && IsAudioStreamProcessed(s) {
                UpdateAudioStream(s, self.samples.make_contiguous().as_ptr(), 960);
                self.samples.drain(..1920);
            }
        }
    }
    unsafe fn controls(&mut self, rect: Rect) {
        let focused = IsWindowFocused() && !self.menu;
        let lock = focused && !self.visible;
        if self.locked != lock {
            if lock {
                DisableCursor()
            } else {
                EnableCursor()
            }
            self.locked = lock;
        }
        for key in 32..349 {
            let Some(code) = key_code(key) else { continue };
            let down = focused && IsKeyDown(key);
            if down != self.keys[key as usize] {
                self.keys[key as usize] = down;
                self.send(
                    object! {"type":"keyboard","action":"button","isPressed":down,"code":code},
                );
            }
        }
        let cursor = GetMousePosition();
        let d = GetMouseDelta();
        if focused && (d.0 != 0. || d.1 != 0.) {
            let x = ((cursor.0 - rect.0) / rect.2).clamp(0., 1.);
            let y = ((cursor.1 - rect.1) / rect.3).clamp(0., 1.);
            self.send(object!{"type":"mouse","action":"move","X":x,"Y":y,"offsetX":d.0.round() as i32,"offsetY":d.1.round() as i32,"isVisible":self.visible});
        }
        for (i, btn) in [0, 2, 1, 3, 4].iter().enumerate() {
            let down = focused && IsMouseButtonDown(i as i32);
            if self.buttons[i] != down {
                self.buttons[i] = down;
                self.send(object! {"type":"mouse","action":"button","isPressed":down,"btn":*btn});
            }
        }
        let wheel = GetMouseWheelMove();
        if focused && wheel != 0. {
            self.send(object! {"type":"mouse","action":"wheel","deltaY":-wheel.signum() as i32})
        }
        let pad = (0..4).find(|&i| focused && IsGamepadAvailable(i));
        if self.pad != pad {
            if let Some(id) = self.pad_id.take() {
                self.send(object! {"type":"controller","action":"disconnected","id":id})
            }
            self.pad = pad;
            if pad.is_some() {
                self.send(object! {"type":"controller","action":"connected","name":"Crownsoid0"})
            }
        }
        if let (Some(p), Some(id)) = (pad, self.pad_id) {
            if self.pad_mouse {
                let norm = |axis| {
                    let v = GetGamepadAxisMovement(p, axis);
                    if v.abs() < self.deadzone { 0. } else { v }
                };
                let (lx, ly, rx, ry) = (norm(0), norm(1), norm(2), norm(3));
                let dx = if rx.abs() >= lx.abs() { rx } else { lx };
                let dy = if ry.abs() >= ly.abs() { ry } else { ly };
                if dx != 0. || dy != 0. {
                    self.mx = (self.mx + dx * 0.012).clamp(0., 1.);
                    self.my = (self.my + dy * 0.012).clamp(0., 1.);
                    self.send(object!{"type":"mouse","action":"move","X":self.mx,"Y":self.my,"offsetX":(dx*14.).round() as i32,"offsetY":(dy*14.).round() as i32,"isVisible":true});
                }
                let lbtn = IsGamepadButtonDown(p, 7) || IsGamepadButtonDown(p, 11);
                let rbtn = IsGamepadButtonDown(p, 6) || IsGamepadButtonDown(p, 9);
                for (idx, (down, wire)) in [(lbtn, 0), (rbtn, 2)].into_iter().enumerate() {
                    if self.pad_mouse_btns[idx] != down {
                        self.pad_mouse_btns[idx] = down;
                        self.send(object! {"type":"mouse","action":"button","isPressed":down,"btn":wire});
                    }
                }
                let wy = IsGamepadButtonDown(p, 3) as i32 - IsGamepadButtonDown(p, 1) as i32;
                if wy != 0
                    && self
                        .last_wheel
                        .is_none_or(|t| t.elapsed().as_millis() >= 120)
                {
                    self.last_wheel = Some(std::time::Instant::now());
                    self.send(object! {"type":"mouse","action":"wheel","deltaY":wy});
                }
            } else {
                for (index, axis) in [0, 1, 4, 2, 3, 5].iter().enumerate() {
                    let raw = GetGamepadAxisMovement(p, *axis);
                    let shaped = if index != 2 && index != 5 && raw.abs() < self.deadzone {
                        0.
                    } else {
                        raw
                    };
                    let v = (shaped * 32767.) as i32;
                    if self.axes[index].abs_diff(v) > 250 || v == 0 && self.axes[index] != 0 {
                        self.axes[index] = v;
                        self.send(object!{"type":"controller","action":"axes","id":id,"axes":index,"value":v});
                    }
                }
                for (index, b) in [7, 6, 8, 5, 9, 11, 13, 15, 16, 17].iter().enumerate() {
                    let on = IsGamepadButtonDown(p, *b);
                    if self.pad_keys[*b as usize] != on {
                        self.pad_keys[*b as usize] = on;
                        self.send(object!{"type":"controller","action":"button","id":id,"button":index,"value":on as u8});
                    }
                }
                let mut hat = 0;
                let mut changed = false;
                for b in 1..=4 {
                    let on = IsGamepadButtonDown(p, b);
                    if on {
                        hat |= 1 << (b - 1)
                    }
                    changed |= on != self.pad_keys[b as usize];
                    self.pad_keys[b as usize] = on;
                }
                if changed {
                    self.send(object! {"type":"controller","action":"pad","id":id,"hat":hat})
                }
            }
        }
    }
    unsafe fn session_menu(&mut self, theme: &ui::Theme, w: f32, h: f32) {
        let font = theme.regular;
        let pad = |key| (0..4).any(|i| IsGamepadAvailable(i) && IsGamepadButtonPressed(i, key));
        let mode_item = if self.pad_mouse {
            "Gamepad fare modu: Açık"
        } else {
            "Gamepad fare modu: Kapalı"
        };
        let hud_item = if !self.overlay {
            "Performans paneli: Kapalı"
        } else if self.hud_single_line {
            "Performans paneli: Tek satır"
        } else {
            "Performans paneli: Ayrıntılı"
        };
        let (title, description, items): (&str, &str, Vec<&str>) = if self.confirm {
            (
                "Oturumu sonlandır?",
                "Kaydedilmemiş oyun ilerlemesi kaybolabilir.",
                vec!["Vazgeç", "Oturumu sonlandır"],
            )
        } else {
            (
                "Oyun oturumu",
                "Yayından ayrılırsan açık oyuna tekrar bağlanabilirsin.",
                vec![
                    "Oyuna dön",
                    mode_item,
                    hud_item,
                    "Ekran görüntüsü al (F12)",
                    "Yayından ayrıl",
                    "Oturumu sonlandır",
                ],
            )
        };
        let box_h = if self.confirm { 310. } else { 504. };
        let (x, y) = (w / 2. - 265., h / 2. - box_h / 2.);
        DrawRectangle(0, 0, w as i32, h as i32, 0xaa04070d);
        ui::bordered(Rect(x, y, 530., box_h), 14., CARD, 0x223044, 1.5);
        label(theme.bold, title, x + 28., y + 24., 25., WHITE);
        label(font, description, x + 28., y + 64., 16., DIM);
        if IsKeyPressed(256) || pad(6) {
            self.menu = false;
            return;
        }
        if IsKeyPressed(265) || pad(1) {
            self.choice = (self.choice + items.len() - 1) % items.len();
        }
        if IsKeyPressed(264) || pad(3) {
            self.choice = (self.choice + 1) % items.len();
        }
        let mut select = IsKeyPressed(257) || pad(7);
        let mouse = GetMousePosition();
        for (i, name) in items.iter().enumerate() {
            let r = Rect(x + 28., y + 102. + i as f32 * 58., 474., 46.);
            let hover =
                mouse.0 >= r.0 && mouse.0 < r.0 + r.2 && mouse.1 >= r.1 && mouse.1 < r.1 + r.3;
            if hover && IsMouseButtonPressed(0) {
                self.choice = i;
                select = true;
            }
            let danger = i + 1 == items.len();
            let chosen = self.choice == i;
            ui::bordered(
                r,
                10.,
                if chosen {
                    if danger { 0x381a1e } else { 0x12332e }
                } else if hover {
                    0x172436
                } else {
                    0x0c131c
                },
                if chosen {
                    if danger { 0xff9b93 } else { MINT }
                } else if danger {
                    0x5c2a30
                } else {
                    0x223044
                },
                if chosen { 1.8 } else { 1. },
            );
            label(
                if chosen { theme.bold } else { font },
                name,
                r.0 + 18.,
                r.1 + 13.,
                18.,
                if danger {
                    0xff9b93
                } else if chosen {
                    MINT
                } else {
                    WHITE
                },
            );
        }
        label(
            font,
            "Esc/B Geri  •  Enter/A Seç  •  F3/Start+L1 Panel  •  L3+R3 Fare",
            x + 28.,
            y + box_h - 36.,
            13.5,
            DIM,
        );
        if select {
            if self.choice == 0 {
                self.menu = false;
            } else if self.confirm {
                self.end.store(true, Ordering::Release);
                self.stop.store(true, Ordering::Release);
            } else {
                match self.choice {
                    1 => {
                        self.pad_mouse = !self.pad_mouse;
                        self.pad_mouse_btns = [false; 2];
                        self.show_toast(if self.pad_mouse {
                            "Gamepad fare modu: Açık (Analog + A/B)"
                        } else {
                            "Gamepad fare modu: Kapalı"
                        });
                        self.menu = false;
                    }
                    2 => {
                        self.cycle_hud();
                    }
                    3 => {
                        self.menu = false;
                        self.take_stream_screenshot();
                    }
                    4 => {
                        self.stop.store(true, Ordering::Release);
                    }
                    _ => {
                        self.confirm = true;
                        self.choice = 0;
                    }
                }
            }
        }
    }
    pub unsafe fn frame(&mut self, theme: &ui::Theme, account: &mut account::Account) -> bool {
        let font = theme.regular;
        self.poll(account);
        if !self.finished {
            self.receive()
        }
        let (w, h) = (GetScreenWidth() as f32, GetScreenHeight() as f32);
        let mouse = GetMousePosition();
        let button = Rect((w - 240.) / 2., h / 2. + 56., 240., 48.);
        let clicked = IsMouseButtonPressed(0)
            && mouse.0 >= button.0
            && mouse.0 < button.0 + button.2
            && mouse.1 >= button.1
            && mouse.1 < button.1 + button.3;
        let chord = (0..4).any(|i| {
            IsGamepadAvailable(i) && IsGamepadButtonDown(i, 13) && IsGamepadButtonDown(i, 15)
        });
        let back = IsKeyPressed(299) || (chord && !self.chord);
        self.chord = chord;
        let display = self.tex.is_some() && !self.finished && !self.stop.load(Ordering::Acquire);
        if display && back {
            self.menu = !self.menu;
            self.choice = 0;
            self.confirm = false;
        }
        if !display
            && (back
                || clicked
                || IsKeyPressed(256)
                || IsKeyPressed(257) && self.finished
                || (0..4).any(|g| IsGamepadAvailable(g) && IsGamepadButtonPressed(g, 6)))
        {
            if self.finished {
                return true;
            }
            self.stop.store(true, Ordering::Release);
        }
        if IsKeyPressed(292) {
            self.cycle_hud();
        }
        let hud_chord = (0..4).any(|i| {
            IsGamepadAvailable(i)
                && IsGamepadButtonDown(i, 15)
                && IsGamepadButtonDown(i, 9)
                && !IsGamepadButtonDown(i, 11)
        });
        if display && hud_chord && !self.pad_hud_chord {
            self.cycle_hud();
        }
        self.pad_hud_chord = hud_chord;
        let pm_chord = (0..4).any(|i| {
            IsGamepadAvailable(i)
                && ((IsGamepadButtonDown(i, 15) && IsGamepadButtonDown(i, 17))
                    || (IsGamepadButtonDown(i, 16) && IsGamepadButtonDown(i, 17)))
        });
        if display && pm_chord && !self.pad_mouse_chord {
            self.pad_mouse = !self.pad_mouse;
            self.pad_mouse_btns = [false; 2];
            self.show_toast(if self.pad_mouse {
                "Gamepad fare modu: Açık (Analog + A/B)"
            } else {
                "Gamepad fare modu: Kapalı"
            });
        }
        self.pad_mouse_chord = pm_chord;
        if display && IsKeyPressed(301) {
            self.take_stream_screenshot();
        }
        if IsKeyPressed(300) {
            ToggleBorderlessWindowed()
        }
        BeginDrawing();
        ClearBackground(rgb(BG));
        if display {
            let scale = if self.scale_fill {
                (w / self.w as f32).max(h / self.h as f32)
            } else {
                (w / self.w as f32).min(h / self.h as f32)
            };
            let (x, y) = (self.w as f32 * scale, self.h as f32 * scale);
            let rect = Rect((w - x) / 2., (h - y) / 2., x, y);
            DrawTexturePro(
                self.tex.unwrap(),
                Rect(0., 0., self.w as f32, self.h as f32),
                rect,
                V(0., 0.),
                0.,
                0xffffffff,
            );
            if scale > 0. {
                self.controls(rect)
            }
            if self.overlay {
                self.hud.draw(
                    theme,
                    w,
                    h,
                    self.hud_pos,
                    self.hud_size,
                    self.hud_single_line,
                    self.hud_opacity,
                );
            }
            if self.menu {
                self.session_menu(theme, w, h);
            }
            if let Some((msg, at)) = self.toast.clone() {
                if at.elapsed().as_millis() < 2200 {
                    let tw = width(theme.bold, &msg, 16.) + 46.;
                    let tx = (w - tw) / 2.;
                    let ty = h - 68.;
                    ui::bordered(Rect(tx, ty, tw, 40.), 12., 0x0c141f, MINT, 1.5);
                    DrawCircle((tx + 18.) as i32, (ty + 20.) as i32, 4., rgb(MINT));
                    label(theme.bold, &msg, tx + 30., ty + 11., 16., WHITE);
                } else {
                    self.toast = None;
                }
            }
        } else {
            if self.locked {
                EnableCursor();
                self.locked = false
            }
            let closing = self.stop.load(Ordering::Acquire) && !self.finished;
            let text = if closing && self.end.load(Ordering::Acquire) {
                "Boosteroid oturumu sonlandırılıyor..."
            } else if closing {
                "Bağlantı kapatılıyor..."
            } else {
                self.status
            };
            let box_w = 520.;
            let box_h = 230.;
            ui::bordered(
                Rect((w - box_w) / 2., (h - box_h) / 2., box_w, box_h),
                14.,
                CARD,
                0x223044,
                1.5,
            );
            let ew = width(theme.bold, "BOOSTEROID", 15.);
            label(theme.bold, "BOOSTEROID", (w - ew) / 2., h / 2. - 84., 15., MINT);
            let text = ui::fit(theme.bold, text, 22., box_w - 48.);
            label(
                theme.bold,
                &text,
                (w - width(theme.bold, &text, 22.)) / 2.,
                h / 2. - 36.,
                22.,
                WHITE,
            );
            let desc = if self.finished {
                if self.detail.is_empty() {
                    "Oyun bilgilerine dönmek için Esc"
                } else {
                    &self.detail
                }
            } else {
                "Yayından ayrılmak için F10"
            };
            label(
                font,
                desc,
                (w - width(font, desc, 16.)) / 2.,
                h / 2. + 6.,
                16.,
                DIM,
            );
            if !closing {
                let caption = if self.finished {
                    "Oyun bilgilerine dön"
                } else {
                    "İptal et"
                };
                ui::bordered(button, 10., 0x12332e, MINT, 1.5);
                label(
                    theme.bold,
                    caption,
                    (w - width(theme.bold, caption, 17.)) / 2.,
                    button.1 + 15.,
                    17.,
                    MINT,
                );
            }
        }
        EndDrawing();
        self.finished
            && self.stop.load(Ordering::Acquire)
            && (!self.end.load(Ordering::Acquire) || self.ended)
            && !self.status.starts_with("Sıradan çıkış")
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        unsafe {
            if self.locked {
                EnableCursor()
            }
            if let Some(t) = self.tex {
                UnloadTexture(t)
            }
            if let Some(s) = self.sound {
                UnloadAudioStream(s)
            }
            if IsAudioDeviceReady() {
                CloseAudioDevice()
            }
            SetTargetFPS(60);
        }
    }
}
fn key_code(key: i32) -> Option<i32> {
    Some(match key {
        32 | 48..=57 | 65..=90 => key,
        39 => 222,
        44 => 188,
        45 => 189,
        46 => 190,
        47 => 191,
        59 => 186,
        61 => 187,
        91 => 219,
        92 => 220,
        93 => 221,
        96 => 192,
        256 => 27,
        257 | 335 => 13,
        258 => 9,
        259 => 8,
        260 => 45,
        261 => 46,
        262 => 39,
        263 => 37,
        264 => 40,
        265 => 38,
        266 => 33,
        267 => 34,
        268 => 36,
        269 => 35,
        280 => 20,
        281 => 145,
        282 => 144,
        283 => 44,
        284 => 19,
        290..=301 if !matches!(key, 292 | 299 | 300) => key - 290 + 112,
        320..=329 => key - 320 + 96,
        330 => 110,
        331 => 111,
        332 => 106,
        333 => 109,
        334 => 107,
        340 => 160,
        341 => 162,
        342 => 164,
        343 => 91,
        344 => 161,
        345 => 163,
        346 => 165,
        347 => 92,
        _ => return None,
    })
}
#[test]
fn keys_and_shortcuts() {
    assert_eq!(key_code(341), Some(162));
    assert_eq!(key_code(299), None);
    assert_eq!(key_code(256), Some(27));
}
