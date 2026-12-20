#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod account;
mod art;
#[cfg(windows)]
mod covers;
mod decode;
mod gfx;
#[cfg(windows)]
mod hud;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod playback;
#[cfg(windows)]
mod stats;
mod ui;
use gfx::*;
use std::{fs, path::PathBuf};
#[cfg(windows)]
const VERSION: &str = "0.1.13";
#[cfg(not(windows))]
const VERSION: &str = "0.1.10";
const MINT: u32 = 0x65efd1;
const WHITE: u32 = 0xf2f6ff;
const DIM: u32 = 0x9ab0c9;
const BG: u32 = 0x080d14;
const CARD: u32 = 0x111924;
const LIBRARY: usize = 0;
const MY: usize = 1;
const INSTALL: usize = 2;
const SETTINGS: usize = 3;
const ACCOUNT: usize = 4;
const CLOUD_ROWS: usize = 8;
const TABS: [&str; 5] = [
    "Library",
    "My Library",
    "Install",
    "Yayın ayarları",
    "Hesap",
];
const CONTENT: usize = TABS.len() + 1;
const OPTIONS: [&[&str]; 4] = [
    &["1920 × 1080", "2560 × 1440", "3840 × 2160", "1280 × 720"],
    &["60 FPS", "90 FPS", "120 FPS", "30 FPS"],
    &["Otomatik", "H.264", "H.265", "AV1"],
    &["Otomatik", "GPU", "CPU"],
];
// Keep the original on-disk FPS indices. Present them in ascending order.
const FPS_ORDER: [usize; 4] = [3, 0, 1, 2];
const MIN_MBPS: u8 = 1;
const MAX_MBPS: u8 = 100;
const TRACK_LEFT: f32 = 319.;
const TRACK_RIGHT: f32 = 1041.;
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bitrate(u8);
impl Default for Bitrate {
    fn default() -> Self {
        Self(25)
    }
}
impl Bitrate {
    fn from_x(x: f32) -> Self {
        let t = ((x - TRACK_LEFT) / (TRACK_RIGHT - TRACK_LEFT)).clamp(0., 1.);
        Self(MIN_MBPS + ((MAX_MBPS - MIN_MBPS) as f32 * t).round() as u8)
    }
    fn x(self) -> f32 {
        TRACK_LEFT
            + (TRACK_RIGHT - TRACK_LEFT) * f32::from(self.0 - MIN_MBPS)
                / f32::from(MAX_MBPS - MIN_MBPS)
    }
    fn adjust(&mut self, delta: i8) {
        self.0 = self
            .0
            .saturating_add_signed(delta)
            .clamp(MIN_MBPS, MAX_MBPS);
    }
}

#[derive(Default)]
struct Performance {
    enabled: bool,
    since: Option<f64>,
    frames: u32,
    frame_ms: Option<f64>,
}
impl Performance {
    fn sample(&mut self, now: f64) {
        if !self.enabled {
            return;
        }
        let Some(start) = self.since else {
            self.since = Some(now);
            return;
        };
        self.frames += 1;
        let elapsed = now - start;
        if elapsed >= 0.5 {
            self.frame_ms = Some(elapsed * 1000. / self.frames as f64);
            self.frames = 0;
            self.since = Some(now);
        }
    }
}
#[derive(Default)]
struct App {
    account: account::Account,
    #[cfg(windows)]
    probe: Option<native::Probe>,
    #[cfg(windows)]
    player: Option<playback::Player>,
    #[cfg(windows)]
    launch: Option<u64>,
    selected_card: usize,
    gamepad: bool,
    quit: bool,
    prefs: [usize; 4],
    bitrate: Bitrate,
    perf: Performance,
    page: usize,
    offset: usize,
    focus: usize,
    msg: String,
}
fn path() -> PathBuf {
    let base = ["APPDATA", "XDG_CONFIG_HOME", "HOME"]
        .iter()
        .find_map(std::env::var_os)
        .unwrap_or_else(|| ".".into());
    PathBuf::from(base).join("Crownsoid").join("settings.txt")
}
impl App {
    fn parse(text: &str) -> Self {
        let mut a = Self::default();
        for line in text.lines() {
            let mut parts = line.split('\t');
            if parts.next() == Some("settings") {
                for (i, x) in parts.by_ref().take(4).enumerate() {
                    a.prefs[i] = x.parse::<usize>().unwrap_or(0) % OPTIONS[i].len();
                }
                if let Some(value) = parts.next().and_then(|x| x.parse::<i32>().ok()) {
                    a.bitrate = Bitrate(value.clamp(MIN_MBPS as i32, MAX_MBPS as i32) as u8);
                }
                a.perf.enabled = parts.next() == Some("1");
            }
        }
        a
    }
    fn data(&self) -> String {
        format!(
            "settings\t{}\t{}\t{}\t{}\t{}\t{}\n",
            self.prefs[0],
            self.prefs[1],
            self.prefs[2],
            self.prefs[3],
            self.bitrate.0,
            self.perf.enabled as u8
        )
    }
    fn save(&mut self) {
        let p = path();
        if fs::create_dir_all(p.parent().unwrap())
            .and_then(|_| fs::write(p, self.data()))
            .is_err()
        {
            self.msg = "Kayıt yapılamadı".into()
        }
    }
    fn go(&mut self, n: usize) {
        #[cfg(windows)]
        {
            self.probe = None;
        }
        #[cfg(windows)]
        {
            self.launch = None;
        }
        self.account.details = None;
        self.page = n;
        if n <= INSTALL {
            self.account.select(n);
        }
        self.offset = 0;
        self.focus = n;
        self.msg.clear()
    }
    fn poll_account(&mut self) {
        let connected = self.account.connected();
        self.account.poll();
        if !connected && self.account.connected() && self.page == ACCOUNT {
            self.go(self.account.selected);
        }
    }
    fn act(&mut self, action: Action) {
        match action {
            Action::Info(index) => {
                self.selected_card = index.saturating_sub(self.offset);
                self.account.inspect(index);
                self.focus = CONTENT;
            }
            Action::Back => {
                #[cfg(windows)]
                {
                    self.probe = None;
                }
                #[cfg(windows)]
                {
                    self.launch = None;
                }
                self.account.details = None;
                self.focus = CONTENT + self.selected_card;
            }
            #[cfg(windows)]
            Action::Play => {
                if self.account.connected() && self.player.is_none() {
                    self.launch = self.account.details.as_ref().and_then(|d| d.game.id);
                    self.probe = None;
                }
            }
            #[cfg(windows)]
            Action::CheckStream => {
                if self.account.connected()
                    && self
                        .account
                        .details
                        .as_ref()
                        .is_some_and(|d| d.game.id.is_some())
                    && !self.probe.as_ref().is_some_and(|p| p.pending())
                {
                    self.probe = Some(native::Probe::start(
                        self.prefs,
                        self.bitrate.0,
                        self.account.stream_session(),
                    ));
                }
            }
            Action::Page(n) => self.go(n),
            Action::Fps(value) => {
                self.prefs[1] = value;
                self.save()
            }
            Action::Bitrate => {}
            Action::Overlay => {
                self.perf = Performance {
                    enabled: !self.perf.enabled,
                    ..Default::default()
                };
                self.save()
            }
            Action::Opt(i) => {
                self.prefs[i] = (self.prefs[i] + 1) % OPTIONS[i].len();
                self.save()
            }
            Action::Full => unsafe { ToggleBorderlessWindowed() },
            Action::Scroll(n) => self.offset = self.offset.saturating_add_signed(n),
            Action::Login => self.account.toggle(),
            #[cfg(windows)]
            Action::BrowserLogin => {
                if !self.account.connected() {
                    self.go(ACCOUNT);
                    self.account.browser_login();
                    self.focus = CONTENT + 1;
                }
            }
            Action::Refresh => self.account.manual_sync(),
            Action::SignIn => {
                self.go(ACCOUNT);
                if self.account.qr.is_none() && !self.account.connected() {
                    self.account.toggle()
                }
            }
            Action::Quit => self.quit = true,
        }
    }
}
#[derive(Clone, Copy)]
enum Action {
    Info(usize),
    Back,
    #[cfg(windows)]
    Play,
    #[cfg(windows)]
    CheckStream,
    Login,
    #[cfg(windows)]
    BrowserLogin,
    Refresh,
    SignIn,
    Quit,
    Page(usize),
    Opt(usize),
    Fps(usize),
    Bitrate,
    Overlay,
    Full,
    Scroll(isize),
}
struct Button(Rect, String, Action, bool);
fn layout(a: &mut App) -> Vec<Button> {
    let mut b = vec![];
    let mut push = |x, y, w, h, s: String, act, on| b.push(Button(Rect(x, y, w, h), s, act, on));
    for (i, name) in TABS.iter().enumerate() {
        push(
            16.,
            [111., 159., 207., 497., 545.][i],
            204.,
            42.,
            name.to_string(),
            Action::Page(i),
            i == a.page,
        )
    }
    push(
        16.,
        633.,
        114.,
        42.,
        "Tam ekran".into(),
        Action::Full,
        false,
    );
    match a.page {
        LIBRARY | MY | INSTALL => {
            if a.account.connected() {
                if let Some(_details) = &a.account.details {
                    push(
                        292.,
                        545.,
                        170.,
                        50.,
                        "Listeye dön".into(),
                        Action::Back,
                        false,
                    );
                    #[cfg(windows)]
                    if _details.game.id.is_some() {
                        push(
                            478.,
                            545.,
                            216.,
                            50.,
                            if a.launch.is_some() {
                                "Hazırlanıyor..."
                            } else if a.account.last_game == _details.game.id {
                                "Devam et / Başlat"
                            } else {
                                "Yayını başlat"
                            }
                            .into(),
                            Action::Play,
                            false,
                        );
                        push(
                            710.,
                            545.,
                            228.,
                            50.,
                            if a.probe.as_ref().is_some_and(|p| p.pending()) {
                                "Kontrol ediliyor..."
                            } else {
                                "Bağlantıyı denetle"
                            }
                            .into(),
                            Action::CheckStream,
                            false,
                        );
                    }
                    push(133., 633., 87., 42., "Çıkış".into(), Action::Quit, false);
                    return b;
                }
                let view = a.account.view(a.page);
                let len = view.games.len();
                a.offset =
                    (a.offset / CLOUD_ROWS).min(len.saturating_sub(1) / CLOUD_ROWS) * CLOUD_ROWS;
                for i in 0..len.saturating_sub(a.offset).min(CLOUD_ROWS) {
                    let Rect(x, y, w, h) = card_rect(i);
                    push(x, y, w, h, String::new(), Action::Info(a.offset + i), false);
                }
                push(
                    292.,
                    570.,
                    200.,
                    46.,
                    if view.loading {
                        "Eşitleniyor..."
                    } else {
                        "Şimdi yenile"
                    }
                    .into(),
                    Action::Refresh,
                    false,
                );
                if len > CLOUD_ROWS {
                    push(
                        814.,
                        570.,
                        125.,
                        46.,
                        "Önceki".into(),
                        Action::Scroll(-(CLOUD_ROWS as isize)),
                        false,
                    );
                    push(
                        953.,
                        570.,
                        125.,
                        46.,
                        "Sonraki".into(),
                        Action::Scroll(CLOUD_ROWS as isize),
                        false,
                    );
                }
                if view.error.is_some() {
                    push(
                        519.,
                        570.,
                        176.,
                        46.,
                        "Hesap".into(),
                        Action::Page(ACCOUNT),
                        false,
                    );
                }
            } else {
                push(
                    310.,
                    384.,
                    262.,
                    52.,
                    if a.account.qr.is_some() {
                        "QR koduna dön"
                    } else {
                        "Boosteroid’e giriş yap"
                    }
                    .into(),
                    Action::SignIn,
                    true,
                );
            }
        }
        SETTINGS => {
            for (i, s) in ["Çözünürlük", "Kare hızı", "Codec", "Çözücü"]
                .iter()
                .enumerate()
            {
                let y = 142. + i as f32 * 68.;
                if i == 1 {
                    for (j, &value) in FPS_ORDER.iter().enumerate() {
                        push(
                            589. + j as f32 * 118.,
                            y + 7.,
                            110.,
                            42.,
                            OPTIONS[i][value].into(),
                            Action::Fps(value),
                            a.prefs[i] == value,
                        );
                    }
                } else {
                    push(292., y, 776., 56., (*s).into(), Action::Opt(i), false);
                }
            }
            push(
                292.,
                414.,
                776.,
                92.,
                "Bağlantı hızı (bitrate)".into(),
                Action::Bitrate,
                false,
            );
            push(
                292.,
                518.,
                776.,
                56.,
                "Performans göstergesi".into(),
                Action::Overlay,
                false,
            );
        }
        _ => {
            let account = &a.account;
            let name = if account.qr.is_some() {
                "İptal et"
            } else if account.connected() {
                "Oturumu kapat"
            } else {
                "QR koduyla giriş yap"
            };
            push(
                310.,
                if account.connected() { 452. } else { 384. },
                if account.connected() { 201. } else { 260. },
                52.,
                name.into(),
                Action::Login,
                !account.connected() && account.qr.is_none(),
            );
            if account.connected() {
                push(
                    310.,
                    384.,
                    201.,
                    52.,
                    "My Library".into(),
                    Action::Page(MY),
                    true,
                );
            }
        }
    }
    #[cfg(windows)]
    if (a.page == ACCOUNT || a.page <= INSTALL) && !a.account.connected() {
        let label = match a.account.browser_status() {
            Some(true) => "Bağlantıyı tekrar aç",
            Some(false) => "Tarayıcıyı tekrar aç",
            None => "Tarayıcıda giriş yap",
        };
        push(
            310.,
            448.,
            260.,
            52.,
            label.into(),
            Action::BrowserLogin,
            false,
        );
    }
    push(133., 633., 87., 42., "Çıkış".into(), Action::Quit, false);
    b
}
fn center(r: Rect) -> V {
    V(r.0 + r.2 / 2., r.1 + r.3 / 2.)
}
fn navigate(b: &[Button], i: usize, dx: f32, dy: f32) -> usize {
    let p = center(b[i].0);
    let mut best = (f32::MAX, i);
    for (j, item) in b.iter().enumerate() {
        let q = center(item.0);
        let x = q.0 - p.0;
        let y = q.1 - p.1;
        let dist = x * dx + y * dy;
        let side = (x * dy - y * dx).abs();
        if dist > 1. && dist + side * 3. < best.0 {
            best = (dist + side * 3., j)
        }
    }
    best.1
}
fn card_rect(i: usize) -> Rect {
    Rect(
        292. + (i % 2) as f32 * 400.,
        152. + (i / 2) as f32 * 88.,
        386.,
        76.,
    )
}
fn paint_library(a: &App, t: &ui::Theme) {
    let font = t.regular;
    let account = a.account.view(a.page);
    let list = account.games;
    let status = if account.loading {
        "Eşitleniyor...".to_owned()
    } else if account.error.is_some() {
        "Eşitleme durdu".to_owned()
    } else {
        let age = account.age;
        format!(
            "{}{} oyun  •  {} sn önce",
            list.len(),
            if account.more { "+" } else { "" },
            age
        )
    };
    let status_color = if account.error.is_some() {
        0xffce6c
    } else {
        MINT
    };
    let sw = width(font, &status, 15.5) + 36.;
    let sx = 1078. - sw;
    ui::bordered(Rect(sx, 96., sw, 32.), 16., CARD, 0x223044, 1.);
    unsafe { DrawCircle((sx + 15.) as i32, 112, 4., rgb(status_color)) }
    label(font, &status, sx + 26., 104., 15.5, status_color);
    if list.is_empty() {
        ui::bordered(Rect(292., 159., 786., 302.), 14., CARD, 0x223044, 1.);
        let (title, line) = if account.loading {
            ("Liste yükleniyor", "Boosteroid oyunları alınıyor...")
        } else if account.error.is_some() {
            ("Kütüphane yüklenemedi", "Ayrıntıları aşağıda görebilirsin.")
        } else {
            (
                "Henüz oyun yok",
                "Boosteroid bu liste için oyun döndürmedi.",
            )
        };
        label(t.bold, title, 325., 246., 32., WHITE);
        label(font, line, 325., 305., 20., DIM);
    }
    for (i, game) in list.iter().skip(a.offset).take(CLOUD_ROWS).enumerate() {
        let title = &game.name;
        let r @ Rect(x, y, w, h) = card_rect(i);
        let selected = a.focus == CONTENT + i;
        ui::bordered(
            r,
            12.,
            if selected { 0x172436 } else { CARD },
            if selected { MINT } else { 0x223044 },
            if selected { 2. } else { 1. },
        );
        if selected {
            unsafe { DrawRectangleRounded(Rect(x, y + 16., 3., h - 32.), 1., 6, rgb(MINT)) }
        }
        #[cfg(windows)]
        {
            let tile = Rect(x + 11., y + 8., 84., 60.);
            ui::bordered(tile, 8., 0x0c131c, 0x223044, 1.);
            if !covers::draw(&game.cover, tile) {
                ui::bordered(tile, 8., 0x12332e, 0x1f5950, 1.);
                let initials = title
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                label(
                    t.bold,
                    &initials,
                    x + 53. - width(t.bold, &initials, 20.) / 2.,
                    y + 27.,
                    20.,
                    MINT,
                );
            }
            label(
                t.bold,
                &ui::fit(t.bold, title, 18.5, 240.),
                x + 109.,
                y + 13.,
                18.5,
                WHITE,
            );
            let store = if game.store.is_empty() {
                "Boosteroid"
            } else {
                &game.store
            };
            let store_fit = ui::fit(font, store, 13.5, 218.);
            let pw = width(font, &store_fit, 13.5) + 16.;
            ui::bordered(
                Rect(x + 109., y + 42., pw, 22.),
                6.,
                if selected { 0x12332e } else { 0x192536 },
                if selected { 0x1f5950 } else { 0x223044 },
                1.,
            );
            label(
                font,
                &store_fit,
                x + 117.,
                y + 46.,
                13.5,
                if selected { MINT } else { DIM },
            );
            label(
                t.bold,
                "›",
                x + w - 24.,
                y + 24.,
                24.,
                if selected { MINT } else { 0x647892 },
            );
        }
        #[cfg(not(windows))]
        {
            let tile = Rect(x + 14., y + 15., 46., 46.);
            ui::bordered(tile, 8., 0x12332e, 0x1f5950, 1.);
            let n = title
                .split_whitespace()
                .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
                .take(2)
                .collect::<String>()
                .to_uppercase();
            label(
                t.bold,
                &n,
                x + 37. - width(t.bold, &n, 16.) / 2.,
                y + 29.,
                16.,
                MINT,
            );
            label(
                t.bold,
                &ui::fit(t.bold, title, 18.5, 276.),
                x + 74.,
                y + 13.,
                18.5,
                WHITE,
            );
            let subtitle = if game.store.is_empty() {
                "Oyun bilgileri"
            } else {
                &game.store
            };
            let store_fit = ui::fit(font, subtitle, 13.5, 260.);
            let pw = width(font, &store_fit, 13.5) + 16.;
            ui::bordered(
                Rect(x + 74., y + 42., pw, 22.),
                6.,
                if selected { 0x12332e } else { 0x192536 },
                if selected { 0x1f5950 } else { 0x223044 },
                1.,
            );
            label(
                font,
                &store_fit,
                x + 82.,
                y + 46.,
                13.5,
                if selected { MINT } else { DIM },
            );
            label(
                t.bold,
                "›",
                x + w - 24.,
                y + 24.,
                24.,
                if selected { MINT } else { 0x647892 },
            );
        }
    }
    if let Some(err) = account.error {
        label(font, err, 292., 504., 17., 0xffce6c);
        if let Some(detail) = &account.detail {
            label(font, detail, 292., 529., 16., DIM);
        }
    } else if !list.is_empty() {
        label(font, "Ayrıntılar için bir oyun seç.", 292., 514., 17., DIM);
    }
    if list.len() > CLOUD_ROWS {
        let page = format!(
            "{} / {}{}",
            1 + a.offset / CLOUD_ROWS,
            list.len().div_ceil(CLOUD_ROWS),
            if account.more { "+" } else { "" }
        );
        let pw = width(t.bold, &page, 16.) + 24.;
        let px = 800. - pw;
        ui::bordered(Rect(px, 575., pw, 36.), 8., CARD, 0x223044, 1.);
        label(t.bold, &page, px + 12., 584., 16., WHITE);
    }
}
fn control_hint(connected: bool) -> [&'static str; 3] {
    if connected {
        ["D-pad", "A", "B"]
    } else {
        ["Yön tuşları", "Enter", "Esc"]
    }
}
fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("decode") {
        return decode::benchmark(&args);
    }
    let shot = args.first().map(String::as_str) == Some("--snapshot");
    // Read old preferences once without changing the saved local game list.
    let settings = path();
    let saved = fs::read_to_string(&settings)
        .or_else(|_| fs::read_to_string(settings.with_file_name("library.txt")))
        .unwrap_or_default();
    let mut a = App::parse(&saved);
    if saved.is_empty() {
        a.perf.enabled = true;
    }
    if !shot {
        a.account.restore();
        a.go(if a.account.connected() {
            LIBRARY
        } else {
            ACCOUNT
        });
    }
    if shot {
        a = App::default();
        a.page = args
            .get(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
            .min(ACCOUNT);
        a.focus = a.page;
        a.perf.enabled = args.iter().any(|x| x == "--overlay");
    }
    unsafe {
        SetTraceLogLevel(4);
        SetConfigFlags(4 | 32);
        let title = std::ffi::CString::new(format!("Crownsoid {VERSION}")).unwrap();
        InitWindow(1120, 700, title.as_ptr());
        SetWindowMinSize(800, 500);
        SetTargetFPS(60);
        SetExitKey(0);
        let bytes = include_bytes!("../assets/font.ttf");
        let mut points: Vec<i32> = (32..127)
            .chain("çğıöşüÇĞİÖŞÜ×’•".chars().map(|c| c as i32))
            .collect();
        let regular = LoadFontFromMemory(
            c".ttf".as_ptr(),
            bytes.as_ptr(),
            bytes.len() as i32,
            30,
            points.as_mut_ptr(),
            points.len() as i32,
        );
        let bold_bytes = include_bytes!("../assets/bold.ttf");
        let bold = LoadFontFromMemory(
            c".ttf".as_ptr(),
            bold_bytes.as_ptr(),
            bold_bytes.len() as i32,
            54,
            points.as_mut_ptr(),
            points.len() as i32,
        );
        SetTextureFilter(regular.3, 1);
        SetTextureFilter(bold.3, 1);
        let theme = ui::Theme {
            regular,
            bold,
            art: art::make(),
        };
        let mut prev = GetMousePosition();
        let mut next = 0.;
        let mut dragging = false;
        let mut changed = None;
        let mut repeat_pad = 0.;
        let mut frames = 0;
        while !a.quit && !WindowShouldClose() {
            #[cfg(windows)]
            {
                if let Some(id) = a.launch {
                    a.account.finish_pending();
                    if let Some(session) = a.account.stream_session() {
                        a.launch = None;
                        a.player = Some(playback::Player::start(
                            id,
                            session,
                            a.prefs,
                            a.bitrate.0,
                            a.perf.enabled,
                        ));
                    } else if !a.account.connected() {
                        a.launch = None;
                    }
                }
                if let Some(player) = a.player.as_mut() {
                    if player.frame(&theme, &mut a.account) {
                        a.player = None;
                        a.focus = CONTENT;
                    }
                    continue;
                }
            }
            a.poll_account();
            #[cfg(windows)]
            if let Some(probe) = &mut a.probe {
                probe.poll()
            }
            if a.page <= INSTALL && a.account.details.is_none() {
                a.account.prefetch(a.offset)
            }
            let w = GetScreenWidth() as f32;
            let h = GetScreenHeight() as f32;
            let z = (w / 1120.).min(h / 700.).max(0.01);
            let offset = V((w - 1120. * z) / 2., (h - 700. * z) / 2.);
            let buttons = layout(&mut a);
            a.focus = a.focus.min(buttons.len() - 1);
            let mouse = GetMousePosition();
            let click = IsMouseButtonPressed(0);
            let hit = buttons.iter().position(|b| {
                let Rect(x, y, w, h) = b.0;
                let mx = (mouse.0 - offset.0) / z;
                let my = (mouse.1 - offset.1) / z;
                mx >= x && mx < x + w && my >= y && my < y + h
            });
            if let Some(i) = hit.filter(|&i| click && matches!(buttons[i].2, Action::Bitrate)) {
                a.focus = i;
                let track_y = buttons[i].0 .1 + 54.;
                dragging = ((mouse.1 - offset.1) / z - track_y).abs() <= 18.;
            }
            if dragging {
                let value = Bitrate::from_x((mouse.0 - offset.0) / z);
                if value != a.bitrate {
                    a.bitrate = value;
                    changed = Some(GetTime());
                }
                if !IsMouseButtonDown(0) {
                    dragging = false;
                }
            } else if click || mouse.0 != prev.0 || mouse.1 != prev.1 {
                if let Some(i) = hit {
                    a.focus = i
                }
            }
            prev = mouse;
            let wheel = GetMouseWheelMove();
            let pad = (0..4).find(|&g| IsGamepadAvailable(g));
            a.gamepad = pad.is_some();
            let pressed =
                |k, b| IsKeyPressed(k) || pad.is_some_and(|g| IsGamepadButtonPressed(g, b));
            let mut dir = (0., 0.);
            for (k, b, x, y) in [
                (262, 2, 1., 0.),
                (263, 4, -1., 0.),
                (264, 3, 0., 1.),
                (265, 1, 0., -1.),
            ] {
                if pressed(k, b) {
                    dir = (x, y)
                }
            }
            if let Some(g) = pad {
                let x = GetGamepadAxisMovement(g, 0);
                let y = GetGamepadAxisMovement(g, 1);
                if x.abs().max(y.abs()) < 0.45 {
                    next = 0.
                } else if GetTime() > next {
                    dir = if x.abs() > y.abs() {
                        (x.signum(), 0.)
                    } else {
                        (0., y.signum())
                    };
                    next = GetTime()
                        + if matches!(buttons[a.focus].2, Action::Bitrate) && dir.0 != 0. {
                            0.06
                        } else {
                            0.19
                        };
                }
            }
            if !dragging {
                if matches!(buttons[a.focus].2, Action::Bitrate) && dir.1 == 0. {
                    let repeat = IsKeyPressedRepeat(262) as i8 - IsKeyPressedRepeat(263) as i8;
                    let held = pad.map_or(0, |g| {
                        IsGamepadButtonDown(g, 2) as i8 - IsGamepadButtonDown(g, 4) as i8
                    });
                    let step = if dir.0 != 0. {
                        repeat_pad = GetTime() + 0.35;
                        dir.0 as i8
                    } else if held != 0 && GetTime() >= repeat_pad {
                        repeat_pad = GetTime() + 0.06;
                        held
                    } else if hit == Some(a.focus) && wheel != 0. {
                        wheel.signum() as i8
                    } else {
                        repeat
                    };
                    if step != 0 {
                        a.bitrate.adjust(step);
                        changed = Some(GetTime());
                    }
                } else if dir != (0., 0.) {
                    a.focus = navigate(&buttons, a.focus, dir.0, dir.1)
                }
            }
            if !dragging && changed.is_some_and(|t| GetTime() - t >= 0.25) {
                a.save();
                changed = None;
            }
            if IsKeyPressed(292) {
                a.act(Action::Overlay)
            }
            a.perf.sample(GetTime());
            let action = buttons[a.focus].2;
            #[cfg(windows)]
            covers::pump();
            BeginDrawing();
            ClearBackground(rgb(BG));
            BeginMode2D(Camera(offset, V(0., 0.), 0., z));
            ui::paint(&a, &buttons, &theme);
            EndMode2D();
            EndDrawing();
            if shot && frames >= 3 && (!a.perf.enabled || a.perf.frame_ms.is_some()) {
                TakeScreenshot(c"preview.png".as_ptr());
                break;
            }
            frames += 1;
            if IsKeyPressed(300) {
                a.act(Action::Full)
            }
            if a.page <= INSTALL && a.account.details.is_none() && wheel != 0. {
                a.act(Action::Scroll(
                    (-wheel.signum() as isize) * CLOUD_ROWS as isize,
                ))
            }
            if pressed(256, 6) || IsMouseButtonPressed(1) {
                if a.account.details.is_some() {
                    a.act(Action::Back)
                } else {
                    a.focus = a.page;
                }
            } else if pressed(257, 7) || (click && hit.is_some()) {
                if a.account.details.is_none() && matches!(action,Action::Page(n) if n==a.page) {
                    a.focus = CONTENT
                } else {
                    a.act(action)
                }
            }
        }
        if changed.is_some() {
            a.save();
        }
        #[cfg(windows)]
        if let Some(mut player) = a.player.take() {
            player.shutdown(&mut a.account);
            drop(player)
        }
        UnloadFont(regular);
        UnloadFont(bold);
        #[cfg(windows)]
        covers::clear();
        UnloadTexture(theme.art);
        CloseWindow();
    }
    Ok(())
}
#[test]
fn persistence() {
    let mut a = App::default();
    a.prefs = [3, 1, 2, 0];
    assert_eq!(App::parse(&a.data()).prefs, a.prefs);
    let old = App::parse("settings\t1\t2\t3\t1\nGame\t730\t1\n");
    assert_eq!(old.prefs, [1, 2, 3, 1]);
    assert_eq!(old.data(), "settings\t1\t2\t3\t1\t25\t0\n");
}
#[test]
fn controls() {
    let mut a = App::default();
    let b = layout(&mut a);
    assert_eq!(navigate(&b, 0, 0., 1.), 1);
    assert_eq!(navigate(&b, 0, 1., 0.), CONTENT);
    assert_eq!(navigate(&b, INSTALL, 0., 1.), SETTINGS);
    assert_eq!(navigate(&b, SETTINGS, 0., 1.), ACCOUNT);
    assert_eq!(
        TABS,
        [
            "Library",
            "My Library",
            "Install",
            "Yayın ayarları",
            "Hesap"
        ]
    );
}
#[test]
#[cfg(windows)]
fn windows_login_buttons_follow_account_state() {
    let mut app = App::default();
    app.go(ACCOUNT);
    for pending in [false, true] {
        let b = layout(&mut app);
        assert!(matches!(b[CONTENT].2, Action::Login));
        assert_eq!(app.account.qr.is_some(), pending);
        let link = navigate(&b, CONTENT, 0., 1.);
        assert!(matches!(b[link].2, Action::BrowserLogin));
        assert_eq!(navigate(&b, link, 0., -1.), CONTENT);
        app.act(Action::Login);
    }
    assert!(app.account.qr.is_none());
    app.go(SETTINGS);
    assert!(!layout(&mut app)
        .iter()
        .any(|b| matches!(b.2, Action::BrowserLogin)));
}
#[test]
fn reachable() {
    for page in 0..TABS.len() {
        let mut a = App::default();
        a.go(page);
        let b = layout(&mut a);
        let mut seen = vec![false; b.len()];
        let mut todo = vec![page];
        while let Some(i) = todo.pop() {
            if seen[i] {
                continue;
            }
            seen[i] = true;
            for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                todo.push(navigate(&b, i, x, y))
            }
        }
        for (i, item) in b.iter().enumerate() {
            assert!(seen[i], "page {page} unreachable {}", item.1)
        }
    }
}

#[test]
fn input_hints_follow_device_state() {
    assert!(!control_hint(false).contains(&"D-pad"));
    assert!(!control_hint(false).contains(&"A"));
    assert!(control_hint(true).contains(&"D-pad"));
    assert_eq!(&TABS[..3], ["Library", "My Library", "Install"]);
    assert!(!TABS
        .iter()
        .any(|s| s.contains("Steam") || s.contains("Epic")));
}

#[test]
fn action_regions_fit_without_overlap() {
    for page in 0..TABS.len() {
        let mut a = App::default();
        a.go(page);
        let b = layout(&mut a);
        for (i, Button(Rect(x, y, w, h), _, _, _)) in b.iter().enumerate() {
            assert!(*x >= 0. && *y >= 0. && x + w <= 1120. && y + h <= 700.);
            for Button(Rect(xx, yy, ww, hh), _, _, _) in &b[..i] {
                assert!(
                    x + w <= *xx || xx + ww <= *x || y + h <= *yy || yy + hh <= *y,
                    "page {page}, button {i}"
                );
            }
        }
    }
}

#[test]
fn streaming_settings_preserve_existing_fps_and_round_trip() {
    for (i, name) in ["60 FPS", "90 FPS", "120 FPS"].iter().enumerate() {
        let old = App::parse(&format!("settings\t0\t{i}\t0\t0\n"));
        assert_eq!(OPTIONS[1][old.prefs[1]], *name);
        assert_eq!(old.bitrate, Bitrate(25));
        assert!(!old.perf.enabled);
    }
    let mut a = App::default();
    a.go(SETTINGS);
    let controls = layout(&mut a);
    let options: Vec<_> = controls
        .iter()
        .filter(|b| matches!(b.2, Action::Fps(_)))
        .map(|b| b.1.as_str())
        .collect();
    assert_eq!(options, ["30 FPS", "60 FPS", "90 FPS", "120 FPS"]);
    assert_eq!(
        controls
            .iter()
            .filter(|b| matches!(b.2, Action::Bitrate))
            .count(),
        1
    );
    a.prefs[1] = FPS_ORDER[0];
    a.bitrate = Bitrate(55);
    a.perf.enabled = true;
    let reopened = App::parse(&a.data());
    assert_eq!(OPTIONS[1][reopened.prefs[1]], "30 FPS");
    assert_eq!(reopened.bitrate, Bitrate(55));
    assert!(reopened.perf.enabled);
}

#[test]
fn single_slider_keeps_values_in_bounds() {
    for n in MIN_MBPS..=MAX_MBPS {
        assert_eq!(Bitrate::from_x(Bitrate(n).x()), Bitrate(n));
    }
    let mut low = Bitrate::from_x(TRACK_LEFT - 100.);
    let mut high = Bitrate::from_x(TRACK_RIGHT + 100.);
    low.adjust(-1);
    high.adjust(1);
    assert_eq!(low.0, MIN_MBPS);
    assert_eq!(high.0, MAX_MBPS);
    low.adjust(1);
    high.adjust(-1);
    assert_eq!(low.0, MIN_MBPS + 1);
    assert_eq!(high.0, MAX_MBPS - 1);
}
#[test]
fn overlay_uses_measured_frame_interval() {
    let mut p = Performance::default();
    p.sample(0.);
    assert!(p.since.is_none());
    p.enabled = true;
    for i in 0..=15 {
        p.sample(i as f64 / 30.);
    }
    assert!((p.frame_ms.unwrap() - 1000. / 30.).abs() < 0.001);
    for i in 1..=30 {
        p.sample(0.5 + i as f64 / 60.);
    }
    assert!((p.frame_ms.unwrap() - 1000. / 60.).abs() < 0.001);
}
