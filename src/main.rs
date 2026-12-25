#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod account;
mod art;
#[cfg(any(windows, target_os = "macos"))]
mod covers;
mod decode;
mod gfx;
#[cfg(any(windows, target_os = "macos"))]
mod hud;
#[cfg(any(windows, target_os = "macos"))]
mod native;
#[cfg(any(windows, target_os = "macos"))]
mod net;
#[cfg(any(windows, target_os = "macos"))]
mod playback;
#[cfg(any(windows, target_os = "macos"))]
mod stats;
mod speedtest;
mod ui;
mod update;
use gfx::*;
use std::{fs, path::PathBuf};
const VERSION: &str = "0.1.18";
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
    "Ayarlar",
    "Hesap",
];
const SETTINGS_TABS: [&str; 4] = ["Yayın", "Arayüz", "Hata Bildir", "Hakkında"];
const SCALING_MODES: [&str; 2] = ["Sığdır", "Doldur"];
const KB_LANGS: [&str; 3] = ["EN-US", "TR-Q", "DE"];
const HUD_POSITIONS: [&str; 4] = ["Sol üst", "Sağ üst", "Sol alt", "Sağ alt"];
const HUD_SIZES: [&str; 3] = ["Küçük", "Normal", "Büyük"];
const HUD_STYLES: [&str; 2] = ["Ayrıntılı", "Tek satır"];
const DEADZONES: [&str; 3] = ["Dar", "Normal", "Geniş"];
fn deadzone_threshold(idx: usize) -> f32 {
    match idx {
        0 => 0.06,
        2 => 0.16,
        _ => 0.10,
    }
}
const SORT_MODES: [&str; 3] = ["Varsayılan", "A → Z", "Z → A"];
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
struct App {
    account: account::Account,
    #[cfg(any(windows, target_os = "macos"))]
    probe: Option<native::Probe>,
    #[cfg(any(windows, target_os = "macos"))]
    player: Option<playback::Player>,
    #[cfg(any(windows, target_os = "macos"))]
    launch: Option<u64>,
    selected_card: usize,
    gamepad: bool,
    quit: bool,
    prefs: [usize; 4],
    bitrate: Bitrate,
    perf: Performance,
    settings_tab: usize,
    scale_mode: usize,
    hud_pos: usize,
    hud_size: usize,
    hud_single_line: bool,
    hud_opacity: u8,
    hdr: bool,
    kb_lang: usize,
    deadzone: usize,
    favorites: std::collections::HashSet<u64>,
    fav_only: bool,
    auto_update: bool,
    compact_cards: bool,
    reset_confirm: bool,
    sort_mode: usize,
    store_filters: Vec<String>,
    picker: Option<Picker>,
    picker_idx: usize,
    picker_scroll: usize,
    speedtest: speedtest::SpeedTester,
    updater: update::Updater,
    page: usize,
    offset: usize,
    focus: usize,
    msg: String,
}
impl Default for App {
    fn default() -> Self {
        Self {
            account: account::Account::default(),
            #[cfg(any(windows, target_os = "macos"))]
            probe: None,
            #[cfg(any(windows, target_os = "macos"))]
            player: None,
            #[cfg(any(windows, target_os = "macos"))]
            launch: None,
            selected_card: 0,
            gamepad: false,
            quit: false,
            prefs: [0; 4],
            bitrate: Bitrate::default(),
            perf: Performance::default(),
            settings_tab: 0,
            scale_mode: 0,
            hud_pos: 0,
            hud_size: 1,
            hud_single_line: false,
            hud_opacity: 90,
            hdr: false,
            kb_lang: 0,
            deadzone: 1,
            favorites: std::collections::HashSet::new(),
            fav_only: false,
            auto_update: true,
            compact_cards: false,
            reset_confirm: false,
            sort_mode: 0,
            store_filters: Vec::new(),
            picker: None,
            picker_idx: 0,
            picker_scroll: 0,
            speedtest: speedtest::SpeedTester::default(),
            updater: update::Updater::default(),
            page: 0,
            offset: 0,
            focus: 0,
            msg: String::new(),
        }
    }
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
            match parts.next() {
                Some("settings") => {
                    for (i, x) in parts.by_ref().take(4).enumerate() {
                        a.prefs[i] = x.parse::<usize>().unwrap_or(0) % OPTIONS[i].len();
                    }
                    if let Some(value) = parts.next().and_then(|x| x.parse::<i32>().ok()) {
                        a.bitrate = Bitrate(value.clamp(MIN_MBPS as i32, MAX_MBPS as i32) as u8);
                    }
                    a.perf.enabled = parts.next() == Some("1");
                }
                Some("ui") => {
                    if let Some(v) = parts.next().and_then(|x| x.parse::<usize>().ok()) {
                        a.scale_mode = v % SCALING_MODES.len();
                    }
                    if let Some(v) = parts.next().and_then(|x| x.parse::<usize>().ok()) {
                        a.hud_pos = v % HUD_POSITIONS.len();
                    }
                    if let Some(v) = parts.next().and_then(|x| x.parse::<usize>().ok()) {
                        a.hud_size = v % HUD_SIZES.len();
                    }
                    if let Some(v) = parts.next() {
                        a.auto_update = v != "0";
                    }
                    if let Some(v) = parts.next() {
                        a.compact_cards = v == "1";
                    }
                }
                Some("stream") => {
                    if let Some(v) = parts.next() {
                        a.hdr = v == "1";
                    }
                    if let Some(v) = parts.next().and_then(|x| x.parse::<usize>().ok()) {
                        a.kb_lang = v % KB_LANGS.len();
                    }
                    if let Some(v) = parts.next() {
                        a.hud_single_line = v == "1";
                    }
                    if let Some(v) = parts.next().and_then(|x| x.parse::<i32>().ok()) {
                        a.hud_opacity = v.clamp(35, 95) as u8;
                    }
                    if let Some(v) = parts.next().and_then(|x| x.parse::<usize>().ok()) {
                        a.deadzone = v % DEADZONES.len();
                    }
                }
                Some("favorites") => {
                    if let Some(list) = parts.next() {
                        for id in list.split(',').filter_map(|x| x.trim().parse::<u64>().ok()) {
                            a.favorites.insert(id);
                        }
                    }
                }
                _ => {}
            }
        }
        a
    }
    fn data(&self) -> String {
        let mut out = format!(
            "settings\t{}\t{}\t{}\t{}\t{}\t{}\nui\t{}\t{}\t{}\t{}\t{}\n",
            self.prefs[0],
            self.prefs[1],
            self.prefs[2],
            self.prefs[3],
            self.bitrate.0,
            self.perf.enabled as u8,
            self.scale_mode,
            self.hud_pos,
            self.hud_size,
            self.auto_update as u8,
            self.compact_cards as u8,
        );
        if self.hdr || self.kb_lang != 0 || self.hud_single_line || self.hud_opacity != 90 || self.deadzone != 1 {
            out.push_str(&format!(
                "stream\t{}\t{}\t{}\t{}\t{}\n",
                self.hdr as u8, self.kb_lang, self.hud_single_line as u8, self.hud_opacity, self.deadzone
            ));
        }
        if !self.favorites.is_empty() {
            let mut ids: Vec<u64> = self.favorites.iter().copied().collect();
            ids.sort_unstable();
            let joined = ids
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            out.push_str(&format!("favorites\t{joined}\n"));
        }
        out
    }
    fn diagnostic_report(&self) -> String {
        let mut s = format!(
            "### Crownsoid Masaüstü Tanı Bilgileri\n\
             - Sürüm: v{VERSION}\n\
             - Sistem: {} ({})\n\
             - Yayın: {} @ {}, {} Mbps, HDR={}, Klavye={}\n\
             - Video: Codec={}, Çözücü={}, Ölçekleme={}\n\
             - Arayüz: Gösterge={}, Konum={}, Boyut={}, Stil={}, Ölü bölge={}, Kompakt={}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            OPTIONS[0][self.prefs[0]],
            OPTIONS[1][self.prefs[1]],
            self.bitrate.0,
            if self.hdr { "Açık" } else { "Kapalı" },
            KB_LANGS[self.kb_lang],
            OPTIONS[2][self.prefs[2]],
            OPTIONS[3][self.prefs[3]],
            SCALING_MODES[self.scale_mode],
            if self.perf.enabled { "Açık" } else { "Kapalı" },
            HUD_POSITIONS[self.hud_pos],
            HUD_SIZES[self.hud_size],
            HUD_STYLES[self.hud_single_line as usize],
            DEADZONES[self.deadzone],
            if self.compact_cards { "Açık" } else { "Kapalı" },
        );
        #[cfg(any(windows, target_os = "macos"))]
        s.push_str(&format!("\n- Codec tanılama: {}", codec_diag_line()));
        if let Some(err) = self.account.error.or(self.account.storage_error) {
            s.push_str(&format!("\n- Son hata: {err}"));
        }
        if let Some(ping) = self.speedtest.diagnostic_summary() {
            s.push_str(&format!("\n- Sunucu MS: {ping}"));
        }
        if let update::UpdateState::Error(err) = &self.updater.state {
            s.push_str(&format!("\n- Güncelleme hatası: {err}"));
        }
        s.push('\n');
        s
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
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.probe = None;
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.launch = None;
        }
        self.account.details = None;
        self.reset_confirm = false;
        self.picker = None;
        self.store_filters.clear();
        self.fav_only = false;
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
                self.picker = None;
                self.selected_card = index.saturating_sub(self.offset);
                self.account.inspect(index);
                self.focus = CONTENT;
            }
            Action::Back => {
                self.picker = None;
                #[cfg(any(windows, target_os = "macos"))]
                {
                    self.probe = None;
                }
                #[cfg(any(windows, target_os = "macos"))]
                {
                    self.launch = None;
                }
                self.account.details = None;
                self.focus = CONTENT + self.selected_card;
            }
            #[cfg(any(windows, target_os = "macos"))]
            Action::Play => {
                if self.account.connected() && self.player.is_none() {
                    self.launch = self.account.details.as_ref().and_then(|d| d.game.id);
                    self.probe = None;
                }
            }
            #[cfg(any(windows, target_os = "macos"))]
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
            Action::SettingsTab(t) => {
                self.settings_tab = t % SETTINGS_TABS.len();
                self.reset_confirm = false;
                self.msg.clear();
            }
            Action::Fps(value) => {
                self.prefs[1] = value;
                self.save()
            }
            Action::Scale(value) => {
                self.scale_mode = value % SCALING_MODES.len();
                self.save()
            }
            Action::HudPos(value) => {
                self.hud_pos = value % HUD_POSITIONS.len();
                self.save()
            }
            Action::HudSize(value) => {
                self.hud_size = value % HUD_SIZES.len();
                self.save()
            }
            Action::HudStyle(value) => {
                self.hud_single_line = value != 0;
                self.save()
            }
            Action::Hdr => {
                self.hdr = !self.hdr;
                self.save()
            }
            Action::KbLang(value) => {
                self.kb_lang = value % KB_LANGS.len();
                self.save()
            }
            Action::Deadzone(value) => {
                self.deadzone = value % DEADZONES.len();
                self.save()
            }
            Action::FavFilter => {
                self.fav_only = !self.fav_only;
                self.offset = 0;
            }
            Action::ToggleFavorite(id) => {
                if !self.favorites.remove(&id) {
                    self.favorites.insert(id);
                    self.msg = "Oyun favorilere eklendi.".into();
                } else {
                    self.msg = "Oyun favorilerden çıkarıldı.".into();
                }
                self.save();
            }
            Action::AutoUpdate => {
                self.auto_update = !self.auto_update;
                self.save()
            }
            Action::CompactCards => {
                self.compact_cards = !self.compact_cards;
                self.offset = 0;
                self.save()
            }
            Action::ClearCovers => {
                #[cfg(any(windows, target_os = "macos"))]
                covers::clear();
                self.msg = "Kapak önbelleği temizlendi.".into();
            }
            Action::ResetSettings => {
                if !self.reset_confirm {
                    self.reset_confirm = true;
                    self.msg = "Sıfırlamak için tekrar seç (tüm tercihler varsayılana döner).".into();
                } else {
                    self.reset_confirm = false;
                    self.prefs = [0; 4];
                    self.bitrate = Bitrate::default();
                    self.perf = Performance {
                        enabled: true,
                        ..Default::default()
                    };
                    self.scale_mode = 0;
                    self.hud_pos = 0;
                    self.hud_size = 1;
                    self.hud_single_line = false;
                    self.hud_opacity = 90;
                    self.hdr = false;
                    self.kb_lang = 0;
                    self.deadzone = 1;
                    self.auto_update = true;
                    self.compact_cards = false;
                    self.save();
                    self.msg = "Ayarlar varsayılan değerlere sıfırlandı.".into();
                }
            }
            Action::ReportBug => {
                let report = self.diagnostic_report();
                let url = update::build_issue_url("Masaüstü: Hata bildirimi", &report);
                if update::open_url(&url) {
                    self.msg = "Tarayıcıda GitHub hata bildirimi açıldı.".into();
                } else {
                    self.msg = "Tarayıcı açılamadı. Tanı bilgilerini kopyalayabilirsin.".into();
                }
            }
            Action::CopyDiagnostics => {
                let report = self.diagnostic_report();
                gfx::copy_clipboard(&report);
                self.msg = "Tanı bilgileri panoya kopyalandı.".into();
            }
            Action::CheckUpdate => {
                self.updater.check();
                self.msg.clear();
            }
            Action::InstallUpdate => {
                if !self.updater.install() {
                    self.msg = "Sürüm sayfası tarayıcıda açıldı.".into();
                }
            }
            Action::OpenUrl(target) => {
                let owned;
                let url = match target {
                    UrlTarget::Repo => update::REPO_URL,
                    UrlTarget::Releases => {
                        owned = format!("{}/releases", update::REPO_URL);
                        &owned
                    }
                    UrlTarget::License => {
                        owned = format!("{}/blob/main/LICENSE", update::REPO_URL);
                        &owned
                    }
                    UrlTarget::UpdateRelease => match self.updater.available() {
                        Some(info) => {
                            owned = info.html_url.clone();
                            &owned
                        }
                        None => {
                            owned = format!("{}/releases", update::REPO_URL);
                            &owned
                        }
                    },
                };
                if !update::open_url(url) {
                    self.msg = "Bağlantı tarayıcıda açılamadı.".into();
                }
            }
            Action::OpenUpdateTab => {
                self.go(SETTINGS);
                self.settings_tab = 3;
                self.focus = CONTENT + 3;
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
            #[cfg(any(windows, target_os = "macos"))]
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
            Action::CycleSort => {
                self.open_picker(Picker::Sort);
            }
            Action::CycleFilter => {
                self.open_picker(Picker::Filter);
            }
            Action::SpeedTest => {
                self.speedtest.start(self.account.session_clone());
                self.msg.clear();
            }
            Action::Quit => self.quit = true,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Picker {
    Sort,
    Filter,
}
pub(crate) const PICKER_VISIBLE: usize = 7;
pub(crate) fn picker_rect(count: usize, is_filter: bool) -> (Rect, usize) {
    let visible = count.clamp(1, PICKER_VISIBLE);
    let w = 440.;
    let extra = if is_filter { 48. } else { 0. };
    let h = 64. + visible as f32 * 44. + visible.saturating_sub(1) as f32 * 6. + 46. + extra;
    (Rect((1120. - w) / 2., (700. - h) / 2., w, h), visible)
}
pub(crate) fn picker_apply_rect(r: Rect) -> Rect {
    Rect(r.0 + r.2 - 126., r.1 + r.3 - 48., 108., 34.)
}
fn store_filter_label(filters: &[String]) -> String {
    match filters.len() {
        0 => "Tümü".to_owned(),
        1 => filters[0].clone(),
        n => format!("{n} mağaza"),
    }
}
impl App {
    pub(crate) fn picker_items(&self, kind: Picker) -> Vec<(String, String, bool)> {
        match kind {
            Picker::Sort => SORT_MODES
                .iter()
                .enumerate()
                .map(|(i, s)| ((*s).to_owned(), String::new(), i == self.sort_mode))
                .collect(),
            Picker::Filter => {
                let games = self.account.view(self.page).games;
                let mut out = vec![(
                    "Tümü".to_owned(),
                    games.len().to_string(),
                    self.store_filters.is_empty(),
                )];
                for store in available_stores(games) {
                    let n = games
                        .iter()
                        .filter(|g| g.stores().iter().any(|s| s.eq_ignore_ascii_case(&store)))
                        .count();
                    let active = self
                        .store_filters
                        .iter()
                        .any(|f| f.eq_ignore_ascii_case(&store));
                    out.push((store, n.to_string(), active));
                }
                out
            }
        }
    }
    fn open_picker(&mut self, kind: Picker) {
        let items = self.picker_items(kind);
        let active = items.iter().position(|(_, _, on)| *on).unwrap_or(0);
        self.picker = Some(kind);
        self.picker_idx = active;
        self.picker_scroll = if active >= PICKER_VISIBLE {
            active + 1 - PICKER_VISIBLE
        } else {
            0
        };
    }
    fn clamp_picker_scroll(&mut self, total: usize) {
        let visible = total.clamp(1, PICKER_VISIBLE);
        if self.picker_idx < self.picker_scroll {
            self.picker_scroll = self.picker_idx;
        } else if self.picker_idx >= self.picker_scroll + visible {
            self.picker_scroll = self.picker_idx + 1 - visible;
        }
        let max_scroll = total.saturating_sub(visible);
        if self.picker_scroll > max_scroll {
            self.picker_scroll = max_scroll;
        }
    }
    fn apply_picker(&mut self) {
        let Some(kind) = self.picker else { return };
        match kind {
            Picker::Sort => {
                self.sort_mode = self.picker_idx.min(SORT_MODES.len() - 1);
                self.picker = None;
            }
            Picker::Filter => {
                let items = self.picker_items(Picker::Filter);
                if self.picker_idx == 0 {
                    self.store_filters.clear();
                    self.picker = None;
                } else if let Some((name, _, _)) = items.get(self.picker_idx) {
                    if let Some(pos) = self
                        .store_filters
                        .iter()
                        .position(|f| f.eq_ignore_ascii_case(name))
                    {
                        self.store_filters.remove(pos);
                    } else {
                        self.store_filters.push(name.clone());
                    }
                }
            }
        }
        self.offset = 0;
    }
}
fn available_stores(games: &[account::Game]) -> Vec<String> {
    let mut stores: Vec<String> = vec![];
    for g in games {
        for s in g.stores() {
            if !stores.iter().any(|old| old.eq_ignore_ascii_case(&s)) {
                stores.push(s);
            }
        }
    }
    stores.sort_by_key(|s| s.to_ascii_lowercase());
    stores
}
fn filtered_indices(
    games: &[account::Game],
    sort_mode: usize,
    store_filters: &[String],
    fav_only: bool,
    favorites: &std::collections::HashSet<u64>,
) -> Vec<usize> {
    let mut idx: Vec<usize> = games
        .iter()
        .enumerate()
        .filter(|(_, g)| {
            let store_ok = store_filters.is_empty() || {
                let gs = g.stores();
                store_filters
                    .iter()
                    .any(|f| gs.iter().any(|s| s.eq_ignore_ascii_case(f)))
            };
            store_ok && (!fav_only || g.id.is_some_and(|id| favorites.contains(&id)))
        })
        .map(|(i, _)| i)
        .collect();
    match sort_mode {
        1 => idx.sort_by_key(|&i| games[i].name.to_ascii_lowercase()),
        2 => idx.sort_by(|&a, &b| {
            games[b]
                .name
                .to_ascii_lowercase()
                .cmp(&games[a].name.to_ascii_lowercase())
        }),
        _ => {}
    }
    idx
}
#[cfg(any(windows, target_os = "macos"))]
fn codec_diag_line() -> &'static str {
    static LINE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LINE.get_or_init(|| {
        let state = |id| match native::avcodec::check(id) {
            Ok(_) => "Hazır",
            Err(_) => "Yok",
        };
        format!(
            "H.264: {} • H.265: {} • AV1: {}",
            state(1),
            state(2),
            state(3)
        )
    })
}
#[derive(Clone, Copy)]
enum UrlTarget {
    Repo,
    Releases,
    License,
    UpdateRelease,
}
#[derive(Clone, Copy)]
enum Action {
    Info(usize),
    Back,
    #[cfg(any(windows, target_os = "macos"))]
    Play,
    #[cfg(any(windows, target_os = "macos"))]
    CheckStream,
    Login,
    #[cfg(any(windows, target_os = "macos"))]
    BrowserLogin,
    Refresh,
    SignIn,
    Quit,
    Page(usize),
    SettingsTab(usize),
    Opt(usize),
    Fps(usize),
    Scale(usize),
    HudPos(usize),
    HudSize(usize),
    HudStyle(usize),
    Hdr,
    KbLang(usize),
    Deadzone(usize),
    FavFilter,
    ToggleFavorite(u64),
    AutoUpdate,
    CompactCards,
    ClearCovers,
    ResetSettings,
    ReportBug,
    CopyDiagnostics,
    CheckUpdate,
    InstallUpdate,
    OpenUrl(UrlTarget),
    OpenUpdateTab,
    CycleSort,
    CycleFilter,
    SpeedTest,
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
                    #[cfg(any(windows, target_os = "macos"))]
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
                    if let Some(id) = _details.game.id {
                        let fav = a.favorites.contains(&id);
                        push(
                            950.,
                            545.,
                            128.,
                            50.,
                            if fav { "★ Favoride" } else { "☆ Favori" }.into(),
                            Action::ToggleFavorite(id),
                            fav,
                        );
                    }
                    push(133., 633., 87., 42., "Çıkış".into(), Action::Quit, false);
                    return b;
                }
                let view = a.account.view(a.page);
                let stores = available_stores(view.games);
                if !a.store_filters.is_empty() && !stores.is_empty() {
                    a.store_filters
                        .retain(|f| stores.iter().any(|s| s.eq_ignore_ascii_case(f)));
                }
                let indices = filtered_indices(
                    view.games,
                    a.sort_mode,
                    &a.store_filters,
                    a.fav_only,
                    &a.favorites,
                );
                let len = indices.len();
                a.offset =
                    (a.offset / CLOUD_ROWS).min(len.saturating_sub(1) / CLOUD_ROWS) * CLOUD_ROWS;
                for i in 0..len.saturating_sub(a.offset).min(CLOUD_ROWS) {
                    let Rect(x, y, w, h) = card_rect(i, a.compact_cards);
                    push(
                        x,
                        y,
                        w,
                        h,
                        String::new(),
                        Action::Info(indices[a.offset + i]),
                        false,
                    );
                }
                push(
                    292.,
                    96.,
                    182.,
                    34.,
                    format!("Sırala: {} ▾", SORT_MODES[a.sort_mode]),
                    Action::CycleSort,
                    a.sort_mode != 0,
                );
                push(
                    484.,
                    96.,
                    194.,
                    34.,
                    format!("Mağaza: {} ▾", store_filter_label(&a.store_filters)),
                    Action::CycleFilter,
                    !a.store_filters.is_empty(),
                );
                push(
                    688.,
                    96.,
                    122.,
                    34.,
                    "★ Favoriler".into(),
                    Action::FavFilter,
                    a.fav_only,
                );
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
            for (i, s) in SETTINGS_TABS.iter().enumerate() {
                push(
                    292. + i as f32 * 197.,
                    128.,
                    185.,
                    36.,
                    (*s).into(),
                    Action::SettingsTab(i),
                    a.settings_tab == i,
                );
            }
            match a.settings_tab {
                0 => {
                    push(292., 172., 776., 46., "Çözünürlük".into(), Action::Opt(0), false);
                    for (j, &value) in FPS_ORDER.iter().enumerate() {
                        push(
                            589. + j as f32 * 118.,
                            228.,
                            110.,
                            36.,
                            OPTIONS[1][value].into(),
                            Action::Fps(value),
                            a.prefs[1] == value,
                        );
                    }
                    push(292., 274., 382., 44., "Codec".into(), Action::Opt(2), false);
                    push(686., 274., 382., 44., "Çözücü".into(), Action::Opt(3), false);
                    for (j, name) in SCALING_MODES.iter().enumerate() {
                        push(
                            768. + j as f32 * 150.,
                            328.,
                            140.,
                            36.,
                            (*name).into(),
                            Action::Scale(j),
                            a.scale_mode == j,
                        );
                    }
                    push(
                        292.,
                        374.,
                        280.,
                        44.,
                        "HDR 10-bit".into(),
                        Action::Hdr,
                        false,
                    );
                    for (j, name) in KB_LANGS.iter().enumerate() {
                        push(
                            762. + j as f32 * 100.,
                            378.,
                            94.,
                            36.,
                            (*name).into(),
                            Action::KbLang(j),
                            a.kb_lang == j,
                        );
                    }
                    push(
                        292.,
                        424.,
                        776.,
                        72.,
                        "Bağlantı hızı (bitrate)".into(),
                        Action::Bitrate,
                        false,
                    );
                    push(
                        862.,
                        512.,
                        186.,
                        44.,
                        if a.speedtest.running() {
                            "Test ediliyor..."
                        } else {
                            "Testi başlat"
                        }
                        .into(),
                        Action::SpeedTest,
                        false,
                    );
                }
                1 => {
                    push(
                        292.,
                        176.,
                        776.,
                        40.,
                        "Performans göstergesi".into(),
                        Action::Overlay,
                        false,
                    );
                    for (j, name) in HUD_POSITIONS.iter().enumerate() {
                        push(
                            589. + j as f32 * 118.,
                            225.,
                            110.,
                            34.,
                            (*name).into(),
                            Action::HudPos(j),
                            a.hud_pos == j,
                        );
                    }
                    for (j, name) in HUD_SIZES.iter().enumerate() {
                        push(
                            672. + j as f32 * 130.,
                            271.,
                            122.,
                            34.,
                            (*name).into(),
                            Action::HudSize(j),
                            a.hud_size == j,
                        );
                    }
                    for (j, name) in HUD_STYLES.iter().enumerate() {
                        push(
                            768. + j as f32 * 150.,
                            317.,
                            140.,
                            34.,
                            (*name).into(),
                            Action::HudStyle(j),
                            a.hud_single_line == (j != 0),
                        );
                    }
                    for (j, name) in DEADZONES.iter().enumerate() {
                        push(
                            672. + j as f32 * 130.,
                            363.,
                            122.,
                            34.,
                            (*name).into(),
                            Action::Deadzone(j),
                            a.deadzone == j,
                        );
                    }
                    push(
                        292.,
                        406.,
                        776.,
                        40.,
                        "Otomatik güncelleme denetimi".into(),
                        Action::AutoUpdate,
                        false,
                    );
                    push(
                        292.,
                        452.,
                        776.,
                        40.,
                        "Kompakt kütüphane kartları".into(),
                        Action::CompactCards,
                        false,
                    );
                    push(
                        292.,
                        498.,
                        382.,
                        42.,
                        "Kapak önbelleğini temizle".into(),
                        Action::ClearCovers,
                        false,
                    );
                    push(
                        686.,
                        498.,
                        382.,
                        42.,
                        if a.reset_confirm {
                            "Sıfırlamayı onayla"
                        } else {
                            "Ayarları sıfırla"
                        }
                        .into(),
                        Action::ResetSettings,
                        false,
                    );
                }
                2 => {
                    push(
                        292.,
                        514.,
                        382.,
                        50.,
                        "GitHub'da hata bildir".into(),
                        Action::ReportBug,
                        true,
                    );
                    push(
                        686.,
                        514.,
                        382.,
                        50.,
                        "Tanı bilgilerini kopyala".into(),
                        Action::CopyDiagnostics,
                        false,
                    );
                }
                _ => {
                    if a.updater.available().is_some() {
                        push(
                            312.,
                            414.,
                            236.,
                            46.,
                            if cfg!(windows) || update::is_appimage() {
                                "İndir ve kur"
                            } else {
                                "Sürümü indir"
                            }
                            .into(),
                            Action::InstallUpdate,
                            true,
                        );
                        push(
                            562.,
                            414.,
                            236.,
                            46.,
                            "Güncellemeleri denetle".into(),
                            Action::CheckUpdate,
                            false,
                        );
                        push(
                            812.,
                            414.,
                            236.,
                            46.,
                            "Sürüm sayfası".into(),
                            Action::OpenUrl(UrlTarget::UpdateRelease),
                            false,
                        );
                    } else {
                        push(
                            312.,
                            414.,
                            280.,
                            46.,
                            if matches!(a.updater.state, update::UpdateState::Checking) {
                                "Denetleniyor..."
                            } else {
                                "Güncellemeleri denetle"
                            }
                            .into(),
                            Action::CheckUpdate,
                            false,
                        );
                        push(
                            606.,
                            414.,
                            220.,
                            46.,
                            "Sürüm sayfası".into(),
                            Action::OpenUrl(UrlTarget::Releases),
                            false,
                        );
                    }
                    push(
                        292.,
                        498.,
                        250.,
                        48.,
                        "GitHub Deposu".into(),
                        Action::OpenUrl(UrlTarget::Repo),
                        false,
                    );
                    push(
                        555.,
                        498.,
                        250.,
                        48.,
                        "Sürümler (Releases)".into(),
                        Action::OpenUrl(UrlTarget::Releases),
                        false,
                    );
                    push(
                        818.,
                        498.,
                        250.,
                        48.,
                        "Lisans (MIT)".into(),
                        Action::OpenUrl(UrlTarget::License),
                        false,
                    );
                }
            }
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
    #[cfg(any(windows, target_os = "macos"))]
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
    if let Some(info) = a.updater.available() {
        push(
            16.,
            412.,
            204.,
            46.,
            format!("Güncelleme: {}", info.tag),
            Action::OpenUpdateTab,
            true,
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
fn card_rect(i: usize, compact: bool) -> Rect {
    let (pitch, h) = if compact { (74., 64.) } else { (88., 76.) };
    Rect(
        292. + (i % 2) as f32 * 400.,
        152. + (i / 2) as f32 * pitch,
        386.,
        h,
    )
}
fn paint_library(a: &App, t: &ui::Theme) {
    let font = t.regular;
    let account = a.account.view(a.page);
    let raw_list = account.games;
    let indices = filtered_indices(
        raw_list,
        a.sort_mode,
        &a.store_filters,
        a.fav_only,
        &a.favorites,
    );
    let status = if account.loading {
        "Eşitleniyor...".to_owned()
    } else if account.error.is_some() {
        "Eşitleme durdu".to_owned()
    } else {
        let age = account.age;
        if !a.store_filters.is_empty() || a.fav_only {
            format!("{} / {} oyun  •  {} sn önce", indices.len(), raw_list.len(), age)
        } else {
            format!(
                "{}{} oyun  •  {} sn önce",
                indices.len(),
                if account.more { "+" } else { "" },
                age
            )
        }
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
    if indices.is_empty() {
        ui::bordered(Rect(292., 159., 786., 302.), 14., CARD, 0x223044, 1.);
        let (title, line) = if account.loading {
            ("Liste yükleniyor", "Boosteroid oyunları alınıyor...")
        } else if account.error.is_some() {
            ("Kütüphane yüklenemedi", "Ayrıntıları aşağıda görebilirsin.")
        } else if a.fav_only {
            (
                "Henüz favori oyun yok",
                "Bir oyunun ayrıntı ekranından favorilere ekleyebilirsin.",
            )
        } else if !a.store_filters.is_empty() {
            (
                "Filtreyle eşleşen oyun yok",
                "Mağaza filtresini değiştirmek için Filtre butonuna bas.",
            )
        } else {
            (
                "Henüz oyun yok",
                "Boosteroid bu liste için oyun döndürmedi.",
            )
        };
        label(t.bold, title, 325., 246., 32., WHITE);
        label(font, line, 325., 305., 20., DIM);
    }
    for (i, &orig_idx) in indices.iter().skip(a.offset).take(CLOUD_ROWS).enumerate() {
        let game = &raw_list[orig_idx];
        let title = &game.name;
        let compact = a.compact_cards;
        let r @ Rect(x, y, w, h) = card_rect(i, compact);
        let selected = a.focus == CONTENT + i;
        ui::bordered(
            r,
            12.,
            if selected { 0x172436 } else { CARD },
            if selected { MINT } else { 0x223044 },
            if selected { 2. } else { 1. },
        );
        if selected {
            unsafe { DrawRectangleRounded(Rect(x, y + 14., 3., h - 28.), 1., 6, rgb(MINT)) }
        }
        let title_y = if compact { 8. } else { 13. };
        let title_sz = if compact { 17. } else { 18.5 };
        let pill_y = if compact { 35. } else { 42. };
        let chev_y = if compact { 18. } else { 24. };
        #[cfg(any(windows, target_os = "macos"))]
        {
            let tile_h = if compact { 48. } else { 60. };
            let tile_w = if compact { 68. } else { 84. };
            let tile = Rect(x + 11., y + 8., tile_w, tile_h);
            ui::bordered(tile, 8., 0x0c131c, 0x223044, 1.);
            if !covers::draw(&game.cover, tile) {
                ui::bordered(tile, 8., 0x12332e, 0x1f5950, 1.);
                let initials = title
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                let isz = if compact { 17. } else { 20. };
                label(
                    t.bold,
                    &initials,
                    x + 11. + tile_w / 2. - width(t.bold, &initials, isz) / 2.,
                    y + 8. + (tile_h - isz) / 2. - 1.,
                    isz,
                    MINT,
                );
            }
            let tx = x + 11. + tile_w + 14.;
            label(
                t.bold,
                &ui::fit(t.bold, title, title_sz, w - (tx - x) - 34.),
                tx,
                y + title_y,
                title_sz,
                WHITE,
            );
            let store = if game.store.is_empty() {
                "Boosteroid"
            } else {
                &game.store
            };
            let store_fit = ui::fit(font, store, 13.5, w - (tx - x) - 56.);
            let pw = width(font, &store_fit, 13.5) + 16.;
            ui::bordered(
                Rect(tx, y + pill_y, pw, 22.),
                6.,
                if selected { 0x12332e } else { 0x192536 },
                if selected { 0x1f5950 } else { 0x223044 },
                1.,
            );
            label(
                font,
                &store_fit,
                tx + 8.,
                y + pill_y + 4.,
                13.5,
                if selected { MINT } else { DIM },
            );
            if game.id.is_some_and(|id| a.favorites.contains(&id)) {
                label(t.bold, "★", x + w - 48., y + chev_y + 4., 17., MINT);
            }
            label(
                t.bold,
                "›",
                x + w - 24.,
                y + chev_y,
                24.,
                if selected { MINT } else { 0x647892 },
            );
        }
        #[cfg(not(windows))]
        {
            let tile_s = if compact { 40. } else { 46. };
            let tile_y = y + (h - tile_s) / 2.;
            let tile = Rect(x + 14., tile_y, tile_s, tile_s);
            ui::bordered(tile, 8., 0x12332e, 0x1f5950, 1.);
            let n = title
                .split_whitespace()
                .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
                .take(2)
                .collect::<String>()
                .to_uppercase();
            let isz = if compact { 14.5 } else { 16. };
            label(
                t.bold,
                &n,
                x + 14. + tile_s / 2. - width(t.bold, &n, isz) / 2.,
                tile_y + (tile_s - isz) / 2. - 1.,
                isz,
                MINT,
            );
            let tx = x + 14. + tile_s + 14.;
            label(
                t.bold,
                &ui::fit(t.bold, title, title_sz, w - (tx - x) - 34.),
                tx,
                y + title_y,
                title_sz,
                WHITE,
            );
            let subtitle = if game.store.is_empty() {
                "Oyun bilgileri"
            } else {
                &game.store
            };
            let store_fit = ui::fit(font, subtitle, 13.5, w - (tx - x) - 56.);
            let pw = width(font, &store_fit, 13.5) + 16.;
            ui::bordered(
                Rect(tx, y + pill_y, pw, 22.),
                6.,
                if selected { 0x12332e } else { 0x192536 },
                if selected { 0x1f5950 } else { 0x223044 },
                1.,
            );
            label(
                font,
                &store_fit,
                tx + 8.,
                y + pill_y + 4.,
                13.5,
                if selected { MINT } else { DIM },
            );
            if game.id.is_some_and(|id| a.favorites.contains(&id)) {
                label(t.bold, "★", x + w - 48., y + chev_y + 4., 17., MINT);
            }
            label(
                t.bold,
                "›",
                x + w - 24.,
                y + chev_y,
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
    } else if !indices.is_empty() {
        label(font, "Ayrıntılar için bir oyun seç.", 292., 514., 17., DIM);
    }
    if indices.len() > CLOUD_ROWS {
        let page = format!(
            "{} / {}{}",
            1 + a.offset / CLOUD_ROWS,
            indices.len().div_ceil(CLOUD_ROWS),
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
        if a.auto_update {
            a.updater.check();
        }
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
            .chain("çğıöşüÇĞİÖŞÜ×’•›—…©→▾✓★☆".chars().map(|c| c as i32))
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
            #[cfg(any(windows, target_os = "macos"))]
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
                            a.scale_mode == 1,
                            a.hud_pos,
                            a.hud_size,
                            a.hud_single_line,
                            a.hud_opacity,
                            a.hdr,
                            a.kb_lang,
                            deadzone_threshold(a.deadzone),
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
            a.speedtest.poll();
            if a.updater.poll() {
                a.quit = true;
                break;
            }
            #[cfg(any(windows, target_os = "macos"))]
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
                let track_y = buttons[i].0 .1 + 44.;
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
                        + if a.picker.is_none()
                            && matches!(buttons[a.focus].2, Action::Bitrate)
                            && dir.0 != 0.
                        {
                            0.06
                        } else {
                            0.19
                        };
                }
            }
            let mut picker_event = false;
            if let Some(kind) = a.picker {
                picker_event = true;
                let items = a.picker_items(kind);
                let total = items.len();
                let is_filter = kind == Picker::Filter;
                let (mrect, visible) = picker_rect(total, is_filter);
                let apply_btn = picker_apply_rect(mrect);
                let mx = (mouse.0 - offset.0) / z;
                let my = (mouse.1 - offset.1) / z;
                let hit_apply = is_filter
                    && mx >= apply_btn.0
                    && mx < apply_btn.0 + apply_btn.2
                    && my >= apply_btn.1
                    && my < apply_btn.1 + apply_btn.3;
                let row_hit = (0..visible).find(|&r| {
                    let ry = mrect.1 + 64. + r as f32 * 50.;
                    mx >= mrect.0 + 18.
                        && mx < mrect.0 + mrect.2 - 18.
                        && my >= ry
                        && my < ry + 44.
                });
                if total > 0 {
                    if wheel != 0. {
                        let step = -wheel.signum() as isize;
                        a.picker_idx = (a.picker_idx as isize + step)
                            .clamp(0, total as isize - 1) as usize;
                        a.clamp_picker_scroll(total);
                    }
                    if mouse.0 != prev.0 || mouse.1 != prev.1 {
                        if let Some(r) = row_hit {
                            let idx = (a.picker_scroll + r).min(total - 1);
                            a.picker_idx = idx;
                        }
                    }
                    if dir.1 < 0. {
                        a.picker_idx = if a.picker_idx == 0 {
                            total - 1
                        } else {
                            a.picker_idx - 1
                        };
                        a.clamp_picker_scroll(total);
                    } else if dir.1 > 0. {
                        a.picker_idx = (a.picker_idx + 1) % total;
                        a.clamp_picker_scroll(total);
                    }
                }
                if pressed(256, 6) || IsMouseButtonPressed(1) {
                    a.picker = None;
                } else if click {
                    if hit_apply {
                        a.picker = None;
                    } else if let Some(r) = row_hit {
                        a.picker_idx = (a.picker_scroll + r).min(total.saturating_sub(1));
                        a.apply_picker();
                    } else if mx < mrect.0
                        || mx >= mrect.0 + mrect.2
                        || my < mrect.1
                        || my >= mrect.1 + mrect.3
                    {
                        a.picker = None;
                    }
                } else if pressed(257, 7) {
                    a.apply_picker();
                }
            }
            if !picker_event && !dragging {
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
            #[cfg(any(windows, target_os = "macos"))]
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
            if !picker_event && a.page <= INSTALL && a.account.details.is_none() && wheel != 0. {
                a.act(Action::Scroll(
                    (-wheel.signum() as isize) * CLOUD_ROWS as isize,
                ))
            }
            if !picker_event && a.page == SETTINGS {
                if pad.is_some_and(|g| IsGamepadButtonPressed(g, 9)) && a.settings_tab > 0 {
                    a.act(Action::SettingsTab(a.settings_tab - 1));
                } else if pad.is_some_and(|g| IsGamepadButtonPressed(g, 11))
                    && a.settings_tab + 1 < SETTINGS_TABS.len()
                {
                    a.act(Action::SettingsTab(a.settings_tab + 1));
                }
            }
            if !picker_event {
                if pressed(256, 6) || IsMouseButtonPressed(1) {
                    if a.account.details.is_some() {
                        a.act(Action::Back)
                    } else {
                        a.focus = a.page;
                    }
                } else if pressed(257, 7) || (click && hit.is_some()) {
                    if a.account.details.is_none() && matches!(action,Action::Page(n) if n==a.page)
                    {
                        a.focus = CONTENT
                    } else {
                        a.act(action)
                    }
                }
            }
        }
        if changed.is_some() {
            a.save();
        }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(mut player) = a.player.take() {
            player.shutdown(&mut a.account);
            drop(player)
        }
        UnloadFont(regular);
        UnloadFont(bold);
        #[cfg(any(windows, target_os = "macos"))]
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
    a.scale_mode = 1;
    a.hud_pos = 3;
    a.hud_size = 2;
    a.auto_update = false;
    a.compact_cards = true;
    let parsed = App::parse(&a.data());
    assert_eq!(parsed.prefs, a.prefs);
    assert_eq!(parsed.scale_mode, 1);
    assert_eq!(parsed.hud_pos, 3);
    assert_eq!(parsed.hud_size, 2);
    assert!(!parsed.auto_update);
    assert!(parsed.compact_cards);
    let old = App::parse("settings\t1\t2\t3\t1\nGame\t730\t1\n");
    assert_eq!(old.prefs, [1, 2, 3, 1]);
    assert_eq!(old.data(), "settings\t1\t2\t3\t1\t25\t0\nui\t0\t0\t1\t1\t0\n");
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
            "Ayarlar",
            "Hesap"
        ]
    );
}
#[test]
#[cfg(any(windows, target_os = "macos"))]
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
    let sample_release = update::ReleaseInfo {
        tag: "v0.1.14".into(),
        name: "Crownsoid v0.1.14".into(),
        html_url: "https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.14".into(),
        asset_name: "Crownsoid-Setup-0.1.14.exe".into(),
        download_url: "https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-Setup-0.1.14.exe".into(),
        sha256: None,
        size: 1000,
        notes: Vec::new(),
    };
    for has_update in [false, true] {
        for page in 0..TABS.len() {
            let tabs = if page == SETTINGS { SETTINGS_TABS.len() } else { 1 };
            for st in 0..tabs {
                let mut a = App::default();
                a.go(page);
                a.settings_tab = st;
                if has_update {
                    a.updater.state = update::UpdateState::Available(sample_release.clone());
                }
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
                    assert!(seen[i], "page {page} tab {st} update {has_update} unreachable {}", item.1)
                }
            }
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
    let sample_release = update::ReleaseInfo {
        tag: "v0.1.14".into(),
        name: "Crownsoid v0.1.14".into(),
        html_url: "https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.14".into(),
        asset_name: "Crownsoid-Setup-0.1.14.exe".into(),
        download_url: "https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-Setup-0.1.14.exe".into(),
        sha256: None,
        size: 1000,
        notes: Vec::new(),
    };
    for has_update in [false, true] {
        for page in 0..TABS.len() {
            let tabs = if page == SETTINGS { SETTINGS_TABS.len() } else { 1 };
            for st in 0..tabs {
                let mut a = App::default();
                a.go(page);
                a.settings_tab = st;
                if has_update {
                    a.updater.state = update::UpdateState::Available(sample_release.clone());
                }
                let b = layout(&mut a);
                for (i, Button(Rect(x, y, w, h), _, _, _)) in b.iter().enumerate() {
                    assert!(*x >= 0. && *y >= 0. && x + w <= 1120. && y + h <= 700.);
                    for Button(Rect(xx, yy, ww, hh), _, _, _) in &b[..i] {
                        assert!(
                            x + w <= *xx || xx + ww <= *x || y + h <= *yy || yy + hh <= *y,
                            "page {page} tab {st} update {has_update}, button {i}"
                        );
                    }
                }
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
fn diagnostic_report_contains_safe_fields() {
    let mut a = App::default();
    a.scale_mode = 1;
    a.hud_pos = 2;
    a.hud_size = 0;
    a.compact_cards = true;
    a.updater.state = update::UpdateState::Error("timeout".into());
    let report = a.diagnostic_report();
    assert!(report.contains(&format!("v{VERSION}")));
    assert!(report.contains("Ölçekleme=Doldur"));
    assert!(report.contains("Konum=Sol alt"));
    assert!(report.contains("Boyut=Küçük"));
    assert!(report.contains("Kompakt=Açık"));
    assert!(report.contains("Güncelleme hatası: timeout"));
    assert!(!report.to_ascii_lowercase().contains("bearer"));
    assert!(!report.to_ascii_lowercase().contains("authorization"));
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
#[test]
fn sort_and_filter_games() {
    let g = |id, name: &str, store: &str| account::Game {
        id: Some(id),
        name: name.into(),
        store: store.into(),
        ..Default::default()
    };
    let list = vec![
        g(1, "Zelda", "Epic"),
        g(2, "Apex", "Steam"),
        g(3, "cyberpunk", "steam, rockstar"),
    ];
    let stores = available_stores(&list);
    assert_eq!(stores, vec!["Epic Games", "Rockstar Games Launcher", "Steam"]);
    assert!(!stores.iter().any(|s| s.eq_ignore_ascii_case("GOG")));
    let empty = std::collections::HashSet::new();
    let no_filter: Vec<String> = Vec::new();
    assert_eq!(filtered_indices(&list, 0, &no_filter, false, &empty), vec![0, 1, 2]);
    assert_eq!(filtered_indices(&list, 1, &no_filter, false, &empty), vec![1, 2, 0]);
    assert_eq!(filtered_indices(&list, 2, &no_filter, false, &empty), vec![0, 2, 1]);
    assert_eq!(
        filtered_indices(&list, 1, &[String::from("Steam")], false, &empty),
        vec![1, 2]
    );
    assert_eq!(
        filtered_indices(&list, 0, &[String::from("EPIC GAMES")], false, &empty),
        vec![0]
    );
    assert_eq!(
        filtered_indices(
            &list,
            0,
            &[String::from("Epic Games"), String::from("Rockstar Games Launcher")],
            false,
            &empty
        ),
        vec![0, 2]
    );
    let mut favs = std::collections::HashSet::new();
    favs.insert(3);
    assert_eq!(filtered_indices(&list, 0, &no_filter, true, &favs), vec![2]);
}
#[test]
fn favorites_and_boosteroid_stream_prefs_round_trip() {
    let mut a = App::default();
    a.hdr = true;
    a.kb_lang = 1;
    a.deadzone = 2;
    a.hud_single_line = true;
    a.hud_opacity = 70;
    a.favorites.insert(42);
    a.favorites.insert(7);
    let parsed = App::parse(&a.data());
    assert!(parsed.hdr);
    assert_eq!(parsed.kb_lang, 1);
    assert_eq!(parsed.deadzone, 2);
    assert!((deadzone_threshold(parsed.deadzone) - 0.16).abs() < 0.001);
    assert!(parsed.hud_single_line);
    assert_eq!(parsed.hud_opacity, 70);
    assert!(parsed.favorites.contains(&42));
    assert!(parsed.favorites.contains(&7));
    assert_eq!(parsed.favorites.len(), 2);
}
#[test]
fn connected_library_buttons_reachable_without_overlap() {
    let sample: Vec<_> = (1..=10)
        .map(|i| account::Game {
            id: Some(i),
            name: format!("Game {i}"),
            store: if i % 2 == 0 { "Steam" } else { "Epic" }.into(),
            ..Default::default()
        })
        .collect();
    let mut a = App::default();
    a.account = account::Account::test_connected(sample);
    a.go(MY);
    let b = layout(&mut a);
    for (i, Button(Rect(x, y, w, h), _, _, _)) in b.iter().enumerate() {
        assert!(*x >= 0. && *y >= 0. && x + w <= 1120. && y + h <= 700.);
        for Button(Rect(xx, yy, ww, hh), _, _, _) in &b[..i] {
            assert!(
                x + w <= *xx || xx + ww <= *x || y + h <= *yy || yy + hh <= *y,
                "connected MY button {i} overlaps"
            );
        }
    }
    let mut seen = vec![false; b.len()];
    let mut todo = vec![MY];
    while let Some(i) = todo.pop() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            todo.push(navigate(&b, i, x, y));
        }
    }
    for (i, item) in b.iter().enumerate() {
        assert!(seen[i], "connected MY unreachable: {}", item.1);
    }
    assert!(b.iter().any(|x| matches!(x.2, Action::CycleSort)));
    assert!(b.iter().any(|x| matches!(x.2, Action::CycleFilter)));
}
#[test]
fn picker_modal_selects_sort_and_store_and_cancels() {
    let sample = vec![
        account::Game { id: Some(1), name: "Zelda".into(), store: "Epic".into(), ..Default::default() },
        account::Game { id: Some(2), name: "Apex".into(), store: "Steam".into(), ..Default::default() },
        account::Game { id: Some(3), name: "GTA V".into(), store: "Rockstar".into(), ..Default::default() },
    ];
    let mut a = App::default();
    a.account = account::Account::test_connected(sample);
    a.go(MY);
    a.act(Action::CycleSort);
    assert_eq!(a.picker, Some(Picker::Sort));
    assert_eq!(a.picker_idx, 0);
    a.picker_idx = 2;
    a.apply_picker();
    assert_eq!(a.picker, None);
    assert_eq!(a.sort_mode, 2);

    a.act(Action::CycleFilter);
    assert_eq!(a.picker, Some(Picker::Filter));
    let items = a.picker_items(Picker::Filter);
    assert_eq!(items.len(), 4);
    assert_eq!((items[0].0.as_str(), items[0].1.as_str(), items[0].2), ("Tümü", "3", true));
    assert_eq!((items[2].0.as_str(), items[2].1.as_str()), ("Rockstar Games Launcher", "1"));
    assert_eq!((items[3].0.as_str(), items[3].1.as_str()), ("Steam", "1"));
    // Multi-select: toggle Steam and Rockstar while keeping modal open.
    a.picker_idx = 3;
    a.apply_picker();
    assert_eq!(a.picker, Some(Picker::Filter));
    assert_eq!(a.store_filters, vec!["Steam"]);
    a.picker_idx = 2;
    a.apply_picker();
    assert_eq!(a.store_filters, vec!["Steam", "Rockstar Games Launcher"]);
    assert_eq!(store_filter_label(&a.store_filters), "2 mağaza");
    // Toggle Steam back off.
    a.picker_idx = 3;
    a.apply_picker();
    assert_eq!(a.store_filters, vec!["Rockstar Games Launcher"]);
    assert_eq!(store_filter_label(&a.store_filters), "Rockstar Games Launcher");
    // Selecting Tümü clears all and closes modal.
    a.picker_idx = 0;
    a.apply_picker();
    assert!(a.store_filters.is_empty());
    assert_eq!(a.picker, None);
}
