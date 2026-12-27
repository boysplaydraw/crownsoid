#[path = "play.rs"]
mod play;
use super::*;
use alloc::{ffi::CString, vec};
use core::{ptr, slice};

extern "C" {
    fn entropy(out: *mut u8) -> i32;
    fn ticks() -> u32;
    fn pause_ms(ms: i32);
    fn begin_request(path: *const i8, auth: *const i8, extra: *const i8, body: *const i8) -> i32;
    fn begin_update_check() -> i32;
    fn begin_ping_test(hosts_csv: *const i8) -> i32;
    fn poll_request(out: *mut *const u8, len: *mut i32) -> i32;
    fn forget_reply();
    fn storage_status() -> i32;
    fn storage(buf: *mut u8, len: i32, mode: i32) -> i32;
    fn init_fonts(regular: *const u8, bold: *const u8) -> i32;
    fn rect(x: i32, y: i32, w: i32, h: i32, color: u32);
    fn rrect(x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32, alpha: i32);
    fn rrect_border(x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32, alpha: i32);
    fn circle_fill(cx: i32, cy: i32, r: i32, color: u32, alpha: i32);
    fn crown_logo(x: i32, y: i32, size: i32, color: u32);
    fn text_run(x: i32, y: i32, size: i32, bold: i32, max: i32, color: u32, text: *const u32, n: i32);
    fn text_width(size: i32, bold: i32, text: *const u32, n: i32) -> i32;
    fn event() -> i32;
    fn present();
    fn pad_menu_combo() -> i32;
    fn cover_version() -> i32;
    fn cover_set_paused(paused: i32);
    fn cover_draw(url: *const i8, x: i32, y: i32, w: i32, h: i32, radius: i32) -> i32;
    fn ui_set_stick_nav(enabled: i32);
}

fn now() -> u32 { unsafe { ticks() } }
fn elapsed(since: u32) -> u32 { now().wrapping_sub(since) }

fn save(s: Option<&Session>) -> bool {
    let mut buf = s.map(Session::encoded).unwrap_or_default();
    let n = buf.len() as i32;
    let mut check = vec![0u8; 65536];
    let ok = n < 65536
        && unsafe { storage(buf.as_mut_ptr(), n, 1) } == n
        && unsafe { storage(check.as_mut_ptr(), 65536, 0) } == n
        && check[..n as usize] == buf[..];
    check.fill(0);
    buf.fill(0);
    ok
}

fn restore() -> Result<Option<Session>, i32> {
    let mut buf = vec![0; 65536];
    for attempt in 0..3 {
        let n = unsafe { storage(buf.as_mut_ptr(), 65536, 0) };
        if n >= 0 {
            let result = if n == 0 {
                Ok(None)
            } else {
                serde_json::from_slice(&buf[..n as usize])
                    .ok()
                    .and_then(|v| Session::local(&v))
                    .map(Some)
                    .ok_or(-7)
            };
            buf.fill(0);
            return result;
        }
        if attempt < 2 { unsafe { pause_ms(250) } }
    }
    buf.fill(0);
    Err(unsafe { storage_status() })
}

// Turkish virtual keyboard matching keyboard.png: 3x14 char grid + action keys.
const KBD_CHAR_ROWS: [[char; 14]; 3] = [
    ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N'],
    ['O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '0', '1'],
    ['2', '3', '4', '5', '6', '7', '8', '9', 'Ç', 'Ğ', 'İ', 'Ö', 'Ş', 'Ü'],
];
const KBD_SYM_ROWS: [[char; 14]; 3] = [
    ['!', '@', '#', '$', '%', '^', '&', '*', '(', ')', '-', '_', '=', '+'],
    ['[', ']', '{', '}', ';', ':', '\'', '"', ',', '.', '<', '>', '/', '?'],
    ['\\', '|', '`', '~', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9'],
];
const MENU_ITEMS: usize = 7;

fn tr_lower(ch: char) -> char {
    match ch {
        'İ' => 'i',
        'I' => 'ı',
        'Ç' => 'ç',
        'Ğ' => 'ğ',
        'Ö' => 'ö',
        'Ş' => 'ş',
        'Ü' => 'ü',
        'A'..='Z' => ch.to_ascii_lowercase(),
        x => x,
    }
}

struct State {
    restore_error: Option<i32>,
    session: Session,
    saved: bool,
    tab: usize,
    index: usize,
    games: Vec<Game>,
    details: Option<Game>,
    ids: [u64; 3],
    page: usize,
    more: bool,
    active: Option<Active>,
    pending_live: Option<Active>,
    last_active_sync: u32,
    sync_active: bool,
    qr: Option<QrCode>,
    code: String,
    start: u32,
    last_poll: u32,
    last_sync: u32,
    epoch: u32,
    worker: Option<(u32, Request)>,
    queued: Option<Request>,
    retry: Option<Request>,
    renewed: bool,
    status: String,
    redraw: bool,
    confirm: bool,
    blocked: bool,
    search: String,
    search_open: bool,
    end_confirm_lib: bool,
    kbd_x: usize,
    kbd_y: usize,
    setting_idx: usize,
    settings_tab: usize,
    settings_bar: bool,
    reset_confirm: bool,
    sort_mode: u8,
    store_filters: Vec<String>,
    lib_bar: Option<usize>,
    fav_only: bool,
    picker: Option<u8>,
    picker_idx: usize,
    diag_lines: Vec<String>,
    ice_error: Option<String>,
    ping_hosts: Vec<(String, String)>,
    ping_results: Vec<PingResult>,
    ping_status: String,
    bug_qr: Option<QrCode>,
    update_qr: Option<QrCode>,
    playing: bool,
    launch_tick: u32,
    has_frame: bool,
    stream_ending: bool,
    stream_mode: i32,
    stream_menu: bool,
    stream_menu_idx: usize,
    stream_confirm_end: bool,
    stream_kbd: bool,
    stream_shift: bool,
    stream_kbd_sym: bool,
    stream_kbd_text: String,
    stream_game_title: String,
    cover_gen: i32,
    combo_held: i32,
    update_status: String,
    update_info: Option<UpdateInfo>,
    changelog: Vec<ChangelogEntry>,
    update_checked: bool,
    profile: Profile,
    profile_started: bool,
    profile_fetching: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            restore_error: None,
            session: Session::default(),
            saved: false,
            tab: 0,
            index: 0,
            games: Vec::new(),
            details: None,
            ids: [0; 3],
            page: 1,
            more: false,
            active: None,
            pending_live: None,
            last_active_sync: 0,
            sync_active: false,
            qr: None,
            code: String::new(),
            start: 0,
            last_poll: 0,
            last_sync: 0,
            epoch: 0,
            worker: None,
            queued: None,
            retry: None,
            renewed: false,
            status: String::new(),
            redraw: true,
            confirm: false,
            blocked: false,
            search: String::new(),
            search_open: false,
            end_confirm_lib: false,
            kbd_x: 0,
            kbd_y: 0,
            setting_idx: 0,
            settings_tab: 0,
            settings_bar: false,
            reset_confirm: false,
            sort_mode: 0,
            store_filters: Vec::new(),
            lib_bar: None,
            fav_only: false,
            picker: None,
            picker_idx: 0,
            diag_lines: Vec::new(),
            ice_error: None,
            ping_hosts: Vec::new(),
            ping_results: Vec::new(),
            ping_status: String::from("Henüz ölçülmedi"),
            bug_qr: qr_url(ISSUES_QR_URL),
            update_qr: None,
            playing: false,
            launch_tick: 0,
            has_frame: false,
            stream_ending: false,
            stream_mode: 1,
            stream_menu: false,
            stream_menu_idx: 0,
            stream_confirm_end: false,
            stream_kbd: false,
            stream_shift: false,
            stream_kbd_sym: false,
            stream_kbd_text: String::new(),
            stream_game_title: String::new(),
            cover_gen: 0,
            combo_held: 0,
            update_status: String::from("Henüz denetlenmedi"),
            update_info: None,
            changelog: vec![ChangelogEntry {
                tag: String::from("v0.1.21"),
                lines: vec![
                    String::from("• PS4 v01.28 geç gelen ICE adresleri ve bağlantı hatası ekranı"),
                    String::from("• PS4 v01.27 hesap yenileme, çoklu cihaz ve bağlantı hata kodu düzeltmeleri"),
                    String::from("• Gerçek Boosteroid abonelik planı ve geçerlilik tarihi düzeltmesi (/payments/subscriptions/active)"),
                    String::from("• macOS DMG içinde gömülü libdatachannel v0.25.0 ve FFmpeg 7.1.1 (Homebrew gerekmez)"),
                    String::from("• PS4 ağ geçidi/WebSocket başlıkları, oturum sonlandırma ve çıkış sonrası kayıt düzeltildi (v01.26)"),
                    String::from("• PS4 CE-34878-0 çökme düzeltmeleri (Videodec2/Gnm, ses, tampon, SRTP)"),
                    String::from("• Tüm platformlar v0.1.21 sürümünde hizalandı (PS4 PKG v01.26)"),
                    String::from("• Hesap profili ve abonelik durumu kartı (Kare: Profili yenile)"),
                ],
            }],
            update_checked: false,
            profile: Profile::default(),
            profile_started: false,
            profile_fetching: false,
        }
    }
}

impl State {
    fn connected(&self) -> bool { !self.session.auth.is_empty() }
    fn use_saved(&mut self, session: Session) {
        self.restore_error = None;
        self.session = session;
        self.saved = true;
        unsafe { ui_set_stick_nav(self.session.ui_stick as i32); }
        play::set_input_opts(self.session.deadzone, self.session.rumble);
        if self.connected() { self.change(0); } else { self.pair(); }
    }
    fn push_diag(&mut self, s: &str) {
        if self.session.diag_log == 0 || s.is_empty() { return; }
        let safe = sanitize_diag_line(s);
        if self.diag_lines.last().map(String::as_str) == Some(safe.as_str()) { return; }
        if self.diag_lines.len() >= 12 { self.diag_lines.remove(0); }
        self.diag_lines.push(safe);
    }
    fn note(&mut self, s: &str) { self.push_diag(s); self.status = s.into(); self.redraw = true; }
    fn invalidate(&mut self) {
        if self.profile_fetching {
            self.profile_started = false;
            self.profile_fetching = false;
        }
        self.epoch = self.epoch.wrapping_add(1);
        self.queued = None;
        self.retry = None;
        self.renewed = false;
        self.redraw = true;
        self.confirm = false;
        self.blocked = false;
        self.end_confirm_lib = false;
    }
    fn pair(&mut self) {
        self.invalidate();
        self.tab = 4;
        self.qr = None;
        self.code.clear();
        self.active = None;
        self.profile = Profile::default();
        self.profile_started = false;
        self.profile_fetching = false;
        if cloud::API_LIMIT.active(now()) { self.note(cloud::LIMITED); return; }
        let mut bytes = [0u8; 16];
        if unsafe { entropy(bytes.as_mut_ptr()) } < 0 || bytes == [0; 16] {
            self.note("Güvenli giriş kodu üretilemedi.");
            return;
        }
        self.code = uuid(bytes);
        self.qr = qr(&self.code);
        self.start = now();
        self.last_poll = self.start;
        if self.qr.is_some() {
            self.note("Telefonundan Boosteroid girişini onayla.");
        } else {
            self.note("QR kodu oluşturulamadı.");
        }
    }
    fn change(&mut self, tab: usize) {
        self.invalidate();
        self.search_open = false;
        self.more = false;
        self.setting_idx = 0;
        self.settings_bar = false;
        self.reset_confirm = false;
        self.lib_bar = None;
        self.picker = None;
        self.picker_idx = 0;
        self.store_filters.clear();
        self.fav_only = false;
        self.tab = tab;
        self.details = None;
        self.games.clear();
        self.index = 0;
        self.status.clear();
        if tab < 3 { self.load(1); }
    }
    fn load(&mut self, page: usize) {
        if self.tab >= 3 { return; }
        self.page = page;
        self.last_sync = now();
        self.renewed = false;
        if page == 1 { self.sync_active = true; }
        self.queued = Some(if self.tab == 1 || self.ids[self.tab] > 0 {
            Request::Page(self.ids[self.tab])
        } else {
            Request::Collections
        });
        self.note("Kütüphane eşitleniyor…");
    }
    fn send(&mut self, r: Request) {
        if r == Request::UpdateCheck {
            let rc = unsafe { begin_update_check() };
            if rc < 0 {
                self.update_status = String::from("Güncelleme denetlenemedi");
                self.redraw = true;
                return;
            }
            self.update_status = String::from("Denetleniyor…");
            self.redraw = true;
            self.worker = Some((self.epoch, r));
            return;
        }
        if r == Request::PingTest {
            let csv = self.ping_hosts.iter().map(|(_, h)| h.as_str()).collect::<Vec<_>>().join(",");
            let Ok(csv_c) = CString::new(csv) else {
                self.ping_status = String::from("Sunucu adresi geçersiz");
                self.redraw = true;
                return;
            };
            let rc = unsafe { begin_ping_test(csv_c.as_ptr().cast()) };
            if rc < 0 {
                self.ping_status = String::from("MS testi başlatılamadı");
                self.redraw = true;
                return;
            }
            self.ping_status = String::from("Ölçülüyor…");
            self.redraw = true;
            self.worker = Some((self.epoch, r));
            return;
        }
        if cloud::API_LIMIT.active(now()) { self.note(cloud::LIMITED); return; }
        let code_arg = if r == Request::VerifyLive {
            self.pending_live.as_ref().map(|a| a.sid.as_str()).unwrap_or("")
        } else {
            &self.code
        };
        let (path, body, private) = route(r, self.page, code_arg, &self.session);
        let s = &self.session;
        let args = [path.as_str(), if private { &s.auth } else { "" }, if private { &s.extra } else { "" }, &body];
        let Ok(c) = args.iter().map(|v| CString::new(*v)).collect::<Result<Vec<_>, _>>() else {
            self.note("Sunucu verisi geçersiz.");
            return;
        };
        let rc = unsafe {
            begin_request(c[0].as_ptr().cast(), c[1].as_ptr().cast(), c[2].as_ptr().cast(), c[3].as_ptr().cast())
        };
        if rc < 0 {
            self.note(&format!("PS4 ağ bağlantısı başlatılamadı (kod {rc})."));
            return;
        }
        self.worker = Some((self.epoch, r));
    }
    fn store_filter_label(&self) -> String {
        match self.store_filters.len() {
            0 => String::from("Tümü"),
            1 => self.store_filters[0].clone(),
            n => format!("{n} mağaza"),
        }
    }
    fn available_stores(&self) -> Vec<String> {
        let mut stores: Vec<String> = Vec::new();
        for g in &self.games {
            for s in split_stores(&g.store) {
                if !stores.iter().any(|old| old.eq_ignore_ascii_case(&s)) {
                    stores.push(s);
                }
            }
        }
        stores.sort_by_key(|s| s.to_ascii_lowercase());
        stores
    }
    fn cycle_sort(&mut self) {
        self.sort_mode = (self.sort_mode + 1) % 3;
        self.index = 0;
        self.redraw = true;
    }
    fn cycle_filter(&mut self) {
        let stores = self.available_stores();
        if stores.is_empty() {
            self.store_filters.clear();
        } else if self.store_filters.is_empty() {
            self.store_filters.push(stores[0].clone());
        } else {
            let pos = stores.iter().position(|s| s.eq_ignore_ascii_case(&self.store_filters[0]));
            self.store_filters.clear();
            if let Some(i) = pos {
                if i + 1 < stores.len() {
                    self.store_filters.push(stores[i + 1].clone());
                }
            }
        }
        self.index = 0;
        self.redraw = true;
    }
    fn picker_items(&self, kind: u8) -> Vec<(String, usize, bool)> {
        if kind == 0 {
            SORT_NAMES
                .iter()
                .enumerate()
                .map(|(i, s)| ((*s).into(), 0, i == self.sort_mode as usize))
                .collect()
        } else {
            let mut out = vec![(String::from("Tümü"), self.games.len(), self.store_filters.is_empty())];
            for store in self.available_stores() {
                let n = self.games.iter().filter(|g| {
                    split_stores(&g.store).iter().any(|s| s.eq_ignore_ascii_case(&store))
                }).count();
                let active = self.store_filters.iter().any(|f| f.eq_ignore_ascii_case(&store));
                out.push((store, n, active));
            }
            out
        }
    }
    fn open_picker(&mut self, kind: u8) {
        let items = self.picker_items(kind);
        self.picker_idx = items.iter().position(|(_, _, on)| *on).unwrap_or(0);
        self.picker = Some(kind);
        self.redraw = true;
    }
    fn picker_key(&mut self, k: i32) -> bool {
        let Some(kind) = self.picker else { return true };
        let items = self.picker_items(kind);
        let total = items.len().max(1);
        match k {
            13 => {
                self.picker_idx = if self.picker_idx == 0 { total - 1 } else { self.picker_idx - 1 };
                self.redraw = true;
            }
            14 => {
                self.picker_idx = (self.picker_idx + 1) % total;
                self.redraw = true;
            }
            0 => {
                if kind == 0 {
                    self.sort_mode = (self.picker_idx % 3) as u8;
                    self.picker = None;
                } else if self.picker_idx == 0 {
                    self.store_filters.clear();
                    self.picker = None;
                } else if let Some((name, _, _)) = items.get(self.picker_idx) {
                    if let Some(pos) = self.store_filters.iter().position(|f| f.eq_ignore_ascii_case(name)) {
                        self.store_filters.remove(pos);
                    } else {
                        self.store_filters.push(name.clone());
                    }
                }
                self.index = 0;
                self.redraw = true;
            }
            3 if kind == 1 => {
                self.store_filters.clear();
                self.index = 0;
                self.redraw = true;
            }
            1 => {
                self.picker = None;
                self.redraw = true;
            }
            _ => {}
        }
        true
    }
    fn visible_games(&self) -> Vec<&Game> {
        let q = normalized(&self.search);
        let mut out: Vec<&Game> = self.games.iter().filter(|g| {
            let store_ok = self.store_filters.is_empty() || {
                let gs = split_stores(&g.store);
                self.store_filters.iter().any(|f| gs.iter().any(|s| s.eq_ignore_ascii_case(f)))
            };
            (q.is_empty() || matches_search(&g.title, &q))
                && store_ok
                && (!self.fav_only || self.session.favorites.contains(&g.id))
        }).collect();
        match self.sort_mode {
            1 => out.sort_by_key(|g| normalized(&g.title)),
            2 => out.sort_by(|a, b| normalized(&b.title).cmp(&normalized(&a.title))),
            _ => {}
        }
        out
    }
    fn maybe_load_more(&mut self) {
        if self.search.is_empty() && self.more && self.index + 9 >= self.games.len()
            && self.worker.is_none() && self.queued.is_none()
        {
            self.load(self.page + 1);
        }
    }
    fn launch_game(&mut self, g: Game, resume_only: Option<Active>) {
        if cloud::API_LIMIT.active(now()) { self.note(cloud::LIMITED); return; }
        self.invalidate();
        self.session.last = self.active.clone();
        self.has_frame = false;
        self.launch_tick = now();
        self.stream_ending = false;
        self.stream_menu = false;
        self.stream_menu_idx = 0;
        self.stream_confirm_end = false;
        self.stream_kbd = false;
        self.stream_kbd_sym = false;
        self.stream_kbd_text.clear();
        self.stream_game_title = g.title.clone();
        self.combo_held = 0;
        unsafe { cover_set_paused(1); }
        match play::start(&self.session, g, resume_only) {
            Ok(()) => {
                self.playing = true;
                self.note("[1/5] Boosteroid oturumu hazırlanıyor…");
            }
            Err(rc) => {
                unsafe { cover_set_paused(0); }
                self.note(&format!("Yayın başlatılamadı (kod {rc})."));
            }
        }
    }
    fn launch_end_active(&mut self) {
        if cloud::API_LIMIT.active(now()) { self.note(cloud::LIMITED); return; }
        let Some(a) = self.active.clone() else { return };
        self.invalidate();
        self.has_frame = false;
        self.stream_ending = true;
        self.stream_menu = false;
        self.stream_kbd = false;
        self.stream_kbd_sym = false;
        self.stream_kbd_text.clear();
        unsafe { cover_set_paused(1); }
        match play::start_end(&self.session, a) {
            Ok(()) => {
                self.playing = true;
                self.note("Oturum sonlandırılıyor…");
            }
            Err(rc) => {
                unsafe { cover_set_paused(0); }
                self.note(&format!("Oturum sonlandırma başlatılamadı (kod {rc})."));
            }
        }
    }
    fn update_stream(&mut self) {
        if let Some((_, request)) = self.worker {
            let mut data = ptr::null();
            let mut len = 0;
            let status = unsafe { poll_request(&mut data, &mut len) };
            if status >= 0 {
                if status == 429 && !matches!(request, Request::UpdateCheck | Request::PingTest) {
                    cloud::API_LIMIT.start(now());
                }
                self.worker = None;
                unsafe { forget_reply(); }
            }
        }
        if let Some(job) = play::poll() {
            // Worker has joined. Its final session supersedes any pending refresh.
            drop(play::poll_renewal());
            unsafe { cover_set_paused(0); }
            self.playing = false;
            self.has_frame = false;
            self.stream_ending = false;
            self.stream_menu = false;
            self.stream_kbd = false;
            self.stream_kbd_sym = false;
            self.stream_kbd_text.clear();
            self.stream_confirm_end = false;
            let hud = self.session.hud;
            self.session = job.s;
            self.session.hud = hud;
            self.active = self.session.last.clone();
            self.saved = save(Some(&self.session));
            if let Some((title, details)) = job.result.split_once('\n') {
                self.note(title);
                for line in details.lines() { self.push_diag(line); }
                self.ice_error = Some(job.result);
            } else {
                self.note(&job.result);
            }
            // One refresh is enough. Do not immediately repeat an authentication failure.
            self.sync_active = false;
            self.last_active_sync = now();
            self.blocked = self.status == DENIED || self.status.contains("HTTP 403");
            if self.connected() && !self.blocked && !cloud::API_LIMIT.active(now()) {
                self.queued = Some(Request::Active);
            }
            return;
        }
        if let Some(renewed) = play::poll_renewal() {
            self.session.auth = renewed.auth;
            self.session.extra = renewed.extra;
            self.session.refresh = renewed.refresh;
            self.saved = save(Some(&self.session));
            if !self.saved { self.note("Yenilenen hesap kaydedilemedi."); }
        }
        if let Some(msg) = play::message() {
            self.push_diag(&msg);
            self.status = msg;
            if self.stream_ending || !self.has_frame || self.stream_menu { self.redraw = true; }
        }
        if self.stream_ending {
            unsafe { play::media_input(0, 0, 0); }
            return;
        }
        let combo = unsafe { pad_menu_combo() };
        if combo != 0 && combo != self.combo_held {
            play::stop_rumble();
            match combo {
                1 => {
                    self.stream_menu = !self.stream_menu;
                    self.stream_kbd = false;
                    self.stream_confirm_end = false;
                    self.stream_menu_idx = 0;
                    if !self.stream_menu && self.has_frame {
                        play::redraw_stream(self.session.hud as i32);
                    } else {
                        self.redraw = true;
                    }
                }
                2 if self.has_frame => {
                    self.stream_mode = if self.stream_mode == 1 { 2 } else { 1 };
                    play::toast_ms(if self.stream_mode == 2 {
                        "Fare modu • X/R2: Sol • O/L2: Sağ • D-pad/Sağ: Scroll"
                    } else {
                        "Gamepad modu (L3+R3: Fare)"
                    }, 3200);
                    if self.stream_menu { self.redraw = true; }
                }
                3 if self.has_frame => {
                    self.stream_menu = false;
                    self.stream_kbd = !self.stream_kbd;
                    if self.stream_kbd {
                        self.stream_kbd_sym = false;
                        self.kbd_x = 0;
                        self.kbd_y = 0;
                        self.redraw = true;
                    } else {
                        play::redraw_stream(self.session.hud as i32);
                    }
                }
                4 if self.has_frame => {
                    unsafe { play::media_input(0, 27, 0); }
                    play::toast("Oyuna Esc gönderildi");
                }
                5 if self.has_frame => {
                    self.session.hud = (self.session.hud + 1) % 3;
                    self.saved = save(Some(&self.session));
                    play::toast(&format!("Performans paneli: {}", hud_name(self.session.hud)));
                    if !self.stream_menu && !self.stream_kbd {
                        play::redraw_stream(self.session.hud as i32);
                    } else {
                        self.redraw = true;
                    }
                }
                _ => {}
            }
        }
        self.combo_held = combo;
        if self.has_frame && !self.stream_menu && !self.stream_kbd {
            unsafe { play::media_input(self.stream_mode, 0, 0); }
            let _ = unsafe { play::media_show(self.session.hud as i32) };
        } else {
            unsafe { play::media_input(0, 0, 0); }
            if !self.has_frame && unsafe { play::media_show(self.session.hud as i32) } != 0 {
                self.has_frame = true;
                self.redraw = true;
                play::toast_ms("OPTIONS basılı: Menü • OPTIONS+L1: Panel • L3+R3: Fare • OPTIONS+Üçgen: Klavye", 5000);
            }
        }
    }
    fn update(&mut self) {
        if self.playing {
            self.update_stream();
            return;
        }
        let cg = unsafe { cover_version() };
        if cg != self.cover_gen {
            self.cover_gen = cg;
            self.redraw = true;
        }
        if self.qr.is_some() && elapsed(self.start) >= LIFE {
            self.invalidate();
            self.qr = None;
            self.code.clear();
            self.note("Giriş kodunun süresi doldu. Yeni kod için üçgene bas.");
        }
        if let Some((epoch, r)) = self.worker {
            let mut data = ptr::null();
            let mut len = 0;
            let status = unsafe { poll_request(&mut data, &mut len) };
            if status < 0 { return; }
            self.worker = None;
            if status == 429 && !matches!(r, Request::UpdateCheck | Request::PingTest) {
                cloud::API_LIMIT.start(now());
                self.queued = None;
                self.retry = None;
                self.qr = None;
                self.code.clear();
                self.profile_fetching = false;
                self.profile_started = false;
                self.note(cloud::LIMITED);
            } else if epoch == self.epoch || matches!(r, Request::UpdateCheck | Request::PingTest) {
                let body = unsafe { slice::from_raw_parts(data, len as usize) };
                let value = serde_json::from_slice(body).unwrap_or(Value::Null);
                self.reply(r, status, value);
            }
            unsafe { forget_reply(); }
        }
        if cloud::API_LIMIT.active(now()) && self.queued != Some(Request::UpdateCheck) {
            if self.queued.take().is_some() { self.note(cloud::LIMITED); }
            return;
        }
        if self.qr.is_some() && elapsed(self.last_poll) >= 3000 && self.queued.is_none() {
            self.queued = Some(Request::Login);
            self.last_poll = now();
        }
        if self.connected() && self.tab < 3 && self.details.is_none() && !self.blocked
            && self.queued.is_none() && self.worker.is_none() && self.sync_active
        {
            self.sync_active = false;
            self.last_active_sync = now();
            self.queued = Some(Request::Active);
        }
        if self.connected() && self.active.is_some() && self.tab < 3 && self.details.is_none()
            && !self.blocked && !self.search_open && !self.end_confirm_lib
            && self.queued.is_none() && self.worker.is_none() && elapsed(self.last_active_sync) >= 10_000
        {
            self.last_active_sync = now();
            self.queued = Some(Request::Active);
        }
        if self.connected() && self.tab < 3 && self.details.is_none() && !self.blocked
            && !self.search_open && !self.end_confirm_lib
            && self.queued.is_none() && elapsed(self.last_sync) >= 60000 && self.index < LIMIT
        {
            self.load(1);
        }
        if !self.update_checked && self.worker.is_none() && self.queued.is_none() && self.qr.is_none() {
            self.update_checked = true;
            if self.session.auto_update != 0 {
                self.queued = Some(Request::UpdateCheck);
            }
        }
        if self.connected() && !self.profile_started && self.worker.is_none() && self.queued.is_none() && self.qr.is_none() && !self.blocked {
            self.start_profile_fetch();
        }
        if let Some(next) = self.queued.take() { self.send(next); }
    }
    fn start_profile_fetch(&mut self) {
        if !self.connected() { return; }
        self.profile = Profile::from_jwt(&self.session.auth);
        self.profile_started = true;
        self.profile_fetching = true;
        self.renewed = false;
        self.redraw = true;
        self.queued = Some(Request::Profile(0));
    }
    fn reply(&mut self, r: Request, status: i32, v: Value) {
        self.redraw = true;
        let status = if !matches!(r, Request::Login | Request::Renew | Request::UpdateCheck | Request::PingTest)
            && expired(status, &v) { 401 } else { status };
        if let Request::Profile(i) = r {
            if status == 401 && !self.renewed && !self.session.refresh.is_empty() {
                self.renewed = true;
                self.retry = Some(r);
                self.queued = Some(Request::Renew);
                return;
            }
            if matches!(status, 401 | 403 | 429) {
                self.profile.loaded = true;
                self.profile_fetching = false;
                return;
            }
            if status == 200 {
                self.profile.merge_json(&v);
                if self.profile.subscription_active.is_none() || self.profile.subscription_plan.is_empty() || self.profile.subscription_until.is_empty() {
                    self.queued = Some(Request::Subscription(0));
                } else {
                    self.profile.loaded = true;
                    self.profile_fetching = false;
                }
            } else if i + 1 < PROFILE_PATHS.len() {
                self.queued = Some(Request::Profile(i + 1));
            } else if self.profile.subscription_active.is_none() || self.profile.subscription_plan.is_empty() || self.profile.subscription_until.is_empty() {
                self.queued = Some(Request::Subscription(0));
            } else {
                self.profile.loaded = true;
                self.profile_fetching = false;
            }
            return;
        }
        if let Request::Subscription(i) = r {
            if status == 401 && !self.renewed && !self.session.refresh.is_empty() {
                self.renewed = true;
                self.retry = Some(r);
                self.queued = Some(Request::Renew);
                return;
            }
            if matches!(status, 401 | 403 | 429) {
                self.profile.loaded = true;
                self.profile_fetching = false;
                return;
            }
            if status == 200 {
                self.profile.merge_json(&v);
                if (self.profile.subscription_active.is_some() && !self.profile.subscription_plan.is_empty() && !self.profile.subscription_until.is_empty()) || i + 1 >= SUB_PATHS.len() {
                    self.profile.loaded = true;
                    self.profile_fetching = false;
                } else {
                    self.queued = Some(Request::Subscription(i + 1));
                }
            } else if i + 1 < SUB_PATHS.len() {
                self.queued = Some(Request::Subscription(i + 1));
            } else {
                self.profile.loaded = true;
                self.profile_fetching = false;
            }
            return;
        }
        if r == Request::UpdateCheck {
            if status == 200 {
                let parsed = parse_ps4_changelog(&v, 3);
                if !parsed.is_empty() {
                    self.changelog = parsed;
                }
                if let Some(info) = parse_ps4_update(&v, PS4_RELEASE_VER) {
                    self.update_status = format!("Yeni sürüm: {} — github.com/boysplaydraw/crownsoid/releases", info.tag);
                    self.update_qr = qr_url(&info.url);
                    self.update_info = Some(info);
                } else {
                    self.update_info = None;
                    self.update_qr = None;
                    self.update_status = format!("Güncel (v{PS4_RELEASE_VER} • PS4 v01.28)");
                }
            } else {
                self.update_status = String::from("Güncelleme denetlenemedi");
            }
            return;
        }
        if r == Request::Gateways {
            self.ping_hosts = if status == 200 {
                parse_gateways_ps4(&v)
            } else {
                vec![(String::from("Boosteroid Bulut"), String::from("cloud.boosteroid.com"))]
            };
            self.queued = Some(Request::PingTest);
            return;
        }
        if r == Request::PingTest {
            let mut results = Vec::new();
            if status == 200 {
                if let Some(arr) = v.as_array() {
                    for item in arr {
                        let host = field(item, &["host"]);
                        if host.is_empty() { continue; }
                        let avg_ms = item.get("avg").and_then(Value::as_u64).unwrap_or(0) as u32;
                        let jitter_ms = item.get("jitter").and_then(Value::as_u64).unwrap_or(0) as u32;
                        let label = self.ping_hosts.iter().find(|(_, h)| h == host)
                            .map(|(l, _)| l.clone()).unwrap_or_else(|| host.into());
                        if avg_ms > 0 {
                            results.push(PingResult { label, host: host.into(), avg_ms, jitter_ms });
                        }
                    }
                }
            }
            results.sort_by_key(|p| p.avg_ms);
            if let Some(best) = results.first() {
                self.ping_status = format!("En yakın: {} • {} ms (±{} ms) • {}",
                    best.label, best.avg_ms, best.jitter_ms, quality_for_ms(best.avg_ms));
            } else {
                self.ping_status = String::from("Boosteroid sunucularına ulaşılamadı");
            }
            self.ping_results = results;
            return;
        }
        if status == 0 { self.note("Bağlantı kurulamadı. Konsolun ağını ve saatini kontrol et."); return; }
        if r == Request::Login && pending(status, &v) { self.note("Telefonundan Boosteroid girişini onayla."); return; }
        if status == 401 && !matches!(r, Request::Login | Request::Renew) && !self.renewed && !self.session.refresh.is_empty() {
            self.renewed = true;
            self.retry = Some(r);
            self.queued = Some(Request::Renew);
            return;
        }
        if matches!(r, Request::Active | Request::Live | Request::VerifyLive) {
            if r == Request::VerifyLive {
                let candidate = self.pending_live.take();
                if cloud::is_details_closed(status, &v) {
                    self.active = None;
                    if self.session.last.take().is_some() { self.saved = save(Some(&self.session)); }
                    return;
                }
                if status == 200 {
                    if let Some(mut a) = candidate {
                        let id = cloud::app_id(data(&v));
                        if id != 0 { a.app = id; }
                        if a.app != 0 {
                            self.active = Some(a.clone());
                            if self.session.last.as_ref() != Some(&a) {
                                self.session.last = Some(a);
                                self.saved = save(Some(&self.session));
                            }
                        }
                    }
                }
                return;
            }
            if status == 200 {
                match active(&v) {
                    Ok(Some(a)) => {
                        if r == Request::Live {
                            self.pending_live = Some(a);
                            self.queued = Some(Request::VerifyLive);
                            return;
                        }
                        self.active = Some(a.clone());
                        if self.session.last.as_ref() != Some(&a) {
                            self.session.last = Some(a);
                            self.saved = save(Some(&self.session));
                        }
                        return;
                    }
                    Ok(None) => {
                        if r == Request::Active { self.queued = Some(Request::Live); return; }
                        self.active = None;
                        if self.session.last.take().is_some() { self.saved = save(Some(&self.session)); }
                        return;
                    }
                    Err(_) => { return; }
                }
            } else if matches!(status, 204 | 400 | 403 | 404) {
                if r == Request::Active { self.queued = Some(Request::Live); return; }
                self.active = None;
                if self.session.last.take().is_some() { self.saved = save(Some(&self.session)); }
            }
            return;
        }
        if !(200..300).contains(&status) {
            if r == Request::Login { self.qr = None; self.code.clear(); }
            self.blocked = matches!(status, 401 | 403 | 429);
            if r != Request::Login && matches!(status, 401 | 403) {
                self.note(DENIED);
            } else {
                self.note(&format!("Boosteroid isteği tamamlanamadı  •  HTTP {status}"));
            }
            return;
        }
        match r {
            Request::Login | Request::Renew => {
                let Some(s) = session(&v, &self.session) else { self.note("Oturum yanıtı geçersiz."); return; };
                self.session = s;
                self.saved = save(Some(&self.session));
                self.qr = None;
                self.code.clear();
                if r == Request::Login {
                    self.details = None;
                    self.pending_live = None;
                    self.active = None;
                    self.profile = Profile::default();
                    self.profile_started = false;
                    self.profile_fetching = false;
                    self.change(0);
                } else { self.queued = self.retry.take(); }
            }
            Request::Collections => {
                if self.tab < 3 {
                    if let Some(id) = collection(&v, self.tab) {
                        self.ids[self.tab] = id;
                        self.queued = Some(Request::Page(id));
                    } else {
                        self.note("Bu koleksiyon hesapta bulunamadı.");
                    }
                }
            }
            Request::Page(_) => {
                let Some(list) = rows(&v, 6) else { self.note("Oyun listesi okunamadı."); return; };
                let part: Vec<_> = list.iter().filter_map(game).collect();
                if !list.is_empty() && part.is_empty() { self.note("Oyun bilgileri okunamadı."); return; }
                let selected = self.visible_games().get(self.index).map(|g| g.id);
                if self.page == 1 { self.games.clear(); }
                let old = self.games.len();
                for item in part {
                    if !self.games.iter().any(|g| g.id == item.id) { self.games.push(item); }
                }
                self.more = list.len() >= LIMIT && self.games.len() > old;
                let visible = self.visible_games();
                self.index = visible.iter().position(|g| Some(g.id) == selected).unwrap_or(0);
                self.last_sync = now();
                if self.games.is_empty() { self.note("Bu listede oyun yok."); } else { self.note(""); }
            }
            Request::Info(id) => {
                if let Some(g) = game(&v).filter(|g| g.id == id) {
                    self.details = Some(g);
                    self.note("");
                } else {
                    self.note("Ayrıntılar alınamadı.");
                }
            }
            Request::Active | Request::Live | Request::VerifyLive | Request::UpdateCheck | Request::Gateways | Request::PingTest | Request::Profile(_) | Request::Subscription(_) => {}
        }
    }
    fn kbd_row_len(&self) -> usize {
        if self.kbd_y < 3 { 14 } else if self.stream_kbd { 5 } else { 4 }
    }
    fn kbd_key(&mut self, k: i32) -> bool {
        let act_count = if self.stream_kbd { 5 } else { 4 };
        match k {
            13 => {
                if self.kbd_y > 0 {
                    let prev_y = self.kbd_y;
                    self.kbd_y -= 1;
                    if prev_y == 3 {
                        self.kbd_x = ((self.kbd_x * 14) / act_count).min(13);
                    }
                }
                true
            }
            14 => {
                if self.kbd_y < 3 {
                    self.kbd_y += 1;
                    if self.kbd_y == 3 {
                        self.kbd_x = ((self.kbd_x * act_count) / 14).min(act_count - 1);
                    }
                }
                true
            }
            15 => { self.kbd_x = self.kbd_x.saturating_sub(1); true }
            16 => {
                let lim = self.kbd_row_len();
                if self.kbd_x + 1 < lim { self.kbd_x += 1; }
                true
            }
            0 => {
                if self.kbd_y < 3 {
                    if self.stream_kbd {
                        let ch = if self.stream_kbd_sym {
                            KBD_SYM_ROWS[self.kbd_y][self.kbd_x.min(13)]
                        } else {
                            KBD_CHAR_ROWS[self.kbd_y][self.kbd_x.min(13)]
                        };
                        let shown = if !self.stream_kbd_sym && !self.stream_shift {
                            tr_lower(ch)
                        } else {
                            ch
                        };
                        if self.stream_kbd_text.chars().count() < 64 {
                            self.stream_kbd_text.push(shown);
                        }
                        if let Some((vk, sh)) = char_to_vk_shift(ch, self.stream_shift) {
                            unsafe { play::media_input(0, vk as i32, sh as i32); }
                        }
                        if !self.stream_kbd_sym && self.stream_shift {
                            self.stream_shift = false;
                        }
                    } else if self.search.chars().count() < 40 {
                        let ch = KBD_CHAR_ROWS[self.kbd_y][self.kbd_x.min(13)];
                        let out = if self.stream_shift { ch } else { tr_lower(ch) };
                        self.search.push(out);
                        self.index = 0;
                    }
                } else if self.stream_kbd {
                    match self.kbd_x {
                        0 => { self.stream_shift = !self.stream_shift; }
                        1 => { self.stream_kbd_sym = !self.stream_kbd_sym; }
                        2 => {
                            if self.stream_kbd_text.chars().count() < 64 {
                                self.stream_kbd_text.push(' ');
                            }
                            unsafe { play::media_input(0, 32, 0); }
                        }
                        3 => {
                            self.stream_kbd_text.pop();
                            unsafe { play::media_input(0, 8, 0); }
                        }
                        4 => {
                            unsafe { play::media_input(0, 13, 0); }
                            self.stream_kbd_text.clear();
                            self.stream_kbd = false;
                            play::redraw_stream(self.session.hud as i32);
                        }
                        _ => {}
                    }
                } else {
                    match self.kbd_x {
                        0 => { self.search.clear(); self.index = 0; }
                        1 if self.search.chars().count() < 40 => { self.search.push(' '); self.index = 0; }
                        2 => { self.search.pop(); self.index = 0; }
                        3 => { self.search_open = false; self.index = 0; }
                        _ => {}
                    }
                }
                true
            }
            2 if self.stream_kbd => {
                self.stream_kbd_text.pop();
                unsafe { play::media_input(0, 8, 0); }
                true
            }
            3 if self.stream_kbd => {
                if !self.stream_kbd_text.is_empty() {
                    play::paste_text(&self.stream_kbd_text);
                    play::toast("Metin panodan yapıştırıldı");
                }
                true
            }
            4 if self.stream_kbd => { self.stream_shift = !self.stream_shift; true }
            5 if self.stream_kbd => { self.stream_kbd_sym = !self.stream_kbd_sym; true }
            2 if self.search_open => { self.search.pop(); self.index = 0; true }
            1 => {
                if self.stream_kbd {
                    self.stream_kbd = false;
                    play::redraw_stream(self.session.hud as i32);
                } else {
                    self.search_open = false;
                }
                true
            }
            _ => true,
        }
    }
    fn stream_key(&mut self, k: i32) -> bool {
        if k == 100 { unsafe { play::play_stop(0); } return false; }
        if self.stream_ending { return true; }
        if k == 200 {
            self.stream_menu = !self.stream_menu;
            self.stream_kbd = false;
            self.stream_confirm_end = false;
            self.stream_menu_idx = 0;
            if !self.stream_menu && self.has_frame {
                play::redraw_stream(self.session.hud as i32);
            } else {
                self.redraw = true;
            }
            return true;
        }
        if self.stream_kbd {
            let r = self.kbd_key(k);
            if self.stream_kbd { self.redraw = true; }
            return r;
        }
        if self.stream_menu {
            self.redraw = true;
            if self.stream_confirm_end {
                if k == 0 {
                    self.stream_confirm_end = false;
                    self.stream_menu = false;
                    self.has_frame = false;
                    self.stream_ending = true;
                    self.note("Oturum sonlandırılıyor…");
                    unsafe { play::play_stop(1); }
                } else if k == 1 {
                    self.stream_confirm_end = false;
                }
                return true;
            }
            match k {
                13 => { self.stream_menu_idx = self.stream_menu_idx.saturating_sub(1); }
                14 => { if self.stream_menu_idx + 1 < MENU_ITEMS { self.stream_menu_idx += 1; } }
                1 => {
                    self.stream_menu = false;
                    self.redraw = false;
                    play::redraw_stream(self.session.hud as i32);
                }
                0 => match self.stream_menu_idx {
                    0 => {
                        self.stream_menu = false;
                        self.redraw = false;
                        play::redraw_stream(self.session.hud as i32);
                    }
                    1 => { self.stream_mode = if self.stream_mode == 1 { 2 } else { 1 }; }
                    2 => {
                        self.stream_menu = false;
                        self.stream_kbd = true;
                        self.stream_kbd_sym = false;
                        self.kbd_x = 0;
                        self.kbd_y = 0;
                    }
                    3 => {
                        self.session.hud = (self.session.hud + 1) % 3;
                        self.saved = save(Some(&self.session));
                    }
                    4 => {
                        unsafe { play::media_input(0, 27, 0); }
                        self.stream_menu = false;
                        self.redraw = false;
                        play::redraw_stream(self.session.hud as i32);
                        play::toast("Oyuna Esc gönderildi");
                    }
                    5 => {
                        self.stream_menu = false;
                        self.has_frame = false;
                        self.stream_ending = true;
                        self.note("Yayından ayrılınıyor…");
                        unsafe { play::play_stop(0); }
                    }
                    6 => { self.stream_confirm_end = true; }
                    _ => {}
                },
                _ => {}
            }
            return true;
        }
        if !self.has_frame && !self.stream_ending && k == 1 && elapsed(self.launch_tick) >= 800 {
            self.stream_ending = true;
            unsafe { play::play_stop(0); }
            self.note("Bağlantı iptal ediliyor…");
            self.redraw = true;
        }
        true
    }
    fn key(&mut self, k: i32) -> bool {
        if self.playing { return self.stream_key(k); }
        if k == 100 { return false; }
        self.redraw = true;
        if self.ice_error.is_some() {
            if matches!(k, 0 | 1) { self.ice_error = None; }
            return true;
        }
        if !self.connected() {
            if self.restore_error.is_some() {
                match k {
                    0 => match restore() {
                        Ok(Some(s)) => self.use_saved(s),
                        Ok(None) => { self.restore_error = None; self.pair(); }
                        Err(code) => { self.restore_error = Some(code); self.redraw = true; }
                    },
                    3 => { self.restore_error = None; self.pair(); }
                    1 => return false,
                    _ => {}
                }
                return true;
            }
            match k { 0 | 3 => self.pair(), 1 => return false, _ => {} }
            return true;
        }
        // Navigation used to discard a rotating refresh token while its POST was in flight.
        if matches!(self.worker, Some((_, Request::Renew))) || self.queued == Some(Request::Renew) {
            self.note("Hesap yenileniyor…");
            return true;
        }
        if self.search_open { return self.kbd_key(k); }
        if self.picker.is_some() { return self.picker_key(k); }
        if self.end_confirm_lib {
            self.end_confirm_lib = false;
            if k == 0 { self.launch_end_active(); }
            return true;
        }
        if let Some(g) = self.details.clone() {
            match k {
                0 => self.launch_game(g, None),
                3 => {
                    let added = toggle_favorite(&mut self.session.favorites, g.id);
                    self.saved = save(Some(&self.session));
                    self.note(if added { "Oyun favorilere eklendi." } else { "Oyun favorilerden çıkarıldı." });
                }
                1 => { self.invalidate(); self.details = None; self.note(""); }
                _ => {}
            }
            return true;
        }
        if self.confirm {
            self.confirm = false;
            if k == 0 {
                let mut cleared = self.session.clone();
                cleared.clear_auth();
                if !save(Some(&cleared)) { self.note("Kayıt temizlenemedi. Oturum açık kaldı."); return true; }
                self.session = cleared;
                self.saved = true;
                self.ids = [0; 3];
                self.games.clear();
                self.details = None;
                self.pending_live = None;
                self.sync_active = false;
                self.active = None;
                self.pair();
            }
            return true;
        }
        match k {
            4 => self.change((self.tab + 4) % 5),
            5 => self.change((self.tab + 1) % 5),
            9 => self.change(3),
            1 if self.tab >= 3 => self.change(0),
            1 if self.tab < 3 && self.lib_bar.is_some() => { self.lib_bar = None; }
            1 => return false,

            // Ayarlar (tab == 3, 4 alt sekme: Yayın, Arayüz, Hata Bildir, Hakkında)
            18 if self.tab == 3 => {
                self.settings_tab = (self.settings_tab + 3) % 4;
                self.setting_idx = 0;
                self.settings_bar = false;
                self.reset_confirm = false;
                self.status.clear();
            }
            19 if self.tab == 3 => {
                self.settings_tab = (self.settings_tab + 1) % 4;
                self.setting_idx = 0;
                self.settings_bar = false;
                self.reset_confirm = false;
                self.status.clear();
            }
            13 if self.tab == 3 => {
                if !self.settings_bar {
                    if self.setting_idx == 0 {
                        self.settings_bar = true;
                    } else {
                        self.setting_idx -= 1;
                    }
                }
            }
            14 if self.tab == 3 => {
                let count = match self.settings_tab { 0 => 6, 1 => 7, 2 => 0, _ => 1 };
                if self.settings_bar {
                    if count > 0 {
                        self.settings_bar = false;
                        self.setting_idx = 0;
                    }
                } else if self.setting_idx + 1 < count {
                    self.setting_idx += 1;
                }
            }
            15 if self.tab == 3 && self.settings_bar => {
                self.settings_tab = (self.settings_tab + 3) % 4;
                self.setting_idx = 0;
                self.reset_confirm = false;
                self.status.clear();
            }
            16 if self.tab == 3 && self.settings_bar => {
                self.settings_tab = (self.settings_tab + 1) % 4;
                self.setting_idx = 0;
                self.reset_confirm = false;
                self.status.clear();
            }
            0 if self.tab == 3 && self.settings_bar => {
                self.settings_bar = false;
                self.setting_idx = 0;
            }
            0 | 15 | 16 if self.tab == 3 && !self.settings_bar => match self.settings_tab {
                0 => match self.setting_idx {
                    0 => {
                        self.session.res = if self.session.res == 0 { 1 } else { 0 };
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Çözünürlük: {}", res_name(self.session.res)));
                    }
                    1 => {
                        self.session.fps = if self.session.fps == 0 { 1 } else { 0 };
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Kare hızı: {}", fps_name(self.session.fps)));
                    }
                    2 => {
                        self.session.hwdec = if self.session.hwdec == 0 { 1 } else { 0 };
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Video çözücü: {}", dec_name(self.session.hwdec)));
                    }
                    3 => {
                        self.session.mbps = if k == 15 { prev_mbps(self.session.mbps) } else { next_mbps(self.session.mbps) };
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Bit hızı: {} Mbps", valid_mbps(self.session.mbps)));
                    }
                    4 => {
                        self.session.kb_lang = if k == 15 {
                            (self.session.kb_lang + 2) % 3
                        } else {
                            (self.session.kb_lang + 1) % 3
                        };
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Uzak klavye dili: {}", kb_lang_name(self.session.kb_lang)));
                    }
                    5 => {
                        if k == 0 && self.worker.is_none() && self.queued.is_none() {
                            self.ping_status = String::from("Ağ geçitleri alınıyor…");
                            self.queued = Some(Request::Gateways);
                        }
                    }
                    _ => {}
                },
                1 => match self.setting_idx {
                    0 => {
                        self.session.hud = if k == 15 {
                            (self.session.hud + 2) % 3
                        } else {
                            (self.session.hud + 1) % 3
                        };
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Performans göstergesi: {}", hud_name(self.session.hud)));
                    }
                    1 => {
                        self.session.deadzone = if k == 15 {
                            (self.session.deadzone + 3) % 4
                        } else {
                            (self.session.deadzone + 1) % 4
                        };
                        play::set_input_opts(self.session.deadzone, self.session.rumble);
                        self.saved = save(Some(&self.session));
                        self.note(&format!("Analog ölü bölge: {}", deadzone_name(self.session.deadzone)));
                    }
                    2 => {
                        self.session.ui_stick = if self.session.ui_stick == 0 { 1 } else { 0 };
                        unsafe { ui_set_stick_nav(self.session.ui_stick as i32); }
                        self.saved = save(Some(&self.session));
                        self.note(if self.session.ui_stick != 0 {
                            "Menüde sol analog: Açık"
                        } else {
                            "Menüde sol analog: Kapalı (Yalnızca D-pad)"
                        });
                    }
                    3 => {
                        self.session.rumble = if self.session.rumble == 0 { 1 } else { 0 };
                        play::set_input_opts(self.session.deadzone, self.session.rumble);
                        self.saved = save(Some(&self.session));
                        self.note(if self.session.rumble != 0 { "DualShock 4 titreşim: Açık" } else { "DualShock 4 titreşim: Kapalı" });
                    }
                    4 => {
                        self.session.auto_update = if self.session.auto_update == 0 { 1 } else { 0 };
                        self.saved = save(Some(&self.session));
                        self.note(if self.session.auto_update != 0 { "Otomatik güncelleme: Açık" } else { "Otomatik güncelleme: Kapalı" });
                    }
                    5 => {
                        self.session.diag_log = if self.session.diag_log == 0 { 1 } else { 0 };
                        if self.session.diag_log == 0 { self.diag_lines.clear(); }
                        self.saved = save(Some(&self.session));
                        self.note(if self.session.diag_log != 0 { "Tanılama günlüğü: Açık" } else { "Tanılama günlüğü: Kapalı" });
                    }
                    6 if k == 0 => {
                        if !self.reset_confirm {
                            self.reset_confirm = true;
                            self.note("Tüm tercihleri sıfırlamak için tekrar Çarpı tuşuna bas.");
                        } else {
                            self.reset_confirm = false;
                            self.session.res = 0;
                            self.session.fps = 0;
                            self.session.mbps = 15;
                            self.session.hwdec = 1;
                            self.session.hud = 0;
                            self.session.kb_lang = 0;
                            self.session.deadzone = 1;
                            self.session.ui_stick = 1;
                            self.session.rumble = 1;
                            self.session.diag_log = 1;
                            self.session.auto_update = 1;
                            unsafe { ui_set_stick_nav(1); }
                            play::set_input_opts(self.session.deadzone, self.session.rumble);
                            self.saved = save(Some(&self.session));
                            self.note("Ayarlar varsayılan değerlere sıfırlandı.");
                        }
                    }
                    _ => {}
                },
                3 => {
                    if k == 0 && self.worker.is_none() && self.queued.is_none() {
                        self.queued = Some(Request::UpdateCheck);
                    }
                }
                _ => {}
            },
            3 if self.tab == 3 => { self.saved = save(Some(&self.session)); self.redraw = true; }

            // Hesap (tab == 4)
            0 if self.tab == 4 => { self.confirm = true; }
            2 if self.tab == 4 => { self.start_profile_fetch(); }
            3 if self.tab == 4 => { self.saved = save(Some(&self.session)); self.redraw = true; }

            // Library / My Library / Install 3-column grid (tab < 3)
            2 if self.tab < 3 => { self.lib_bar = None; self.search_open = true; self.kbd_x = 0; self.kbd_y = 0; }
            10 if self.tab < 3 => { self.open_picker(0); }
            11 if self.tab < 3 => { self.open_picker(1); }
            18 if self.tab < 3 => {
                if let Some(a) = self.active.clone() {
                    self.launch_game(Game { id: a.app, title: a.name.clone(), store: String::new(), description: String::new(), cover: String::new() }, Some(a));
                }
            }
            19 if self.tab < 3 => {
                if self.active.is_some() { self.end_confirm_lib = true; }
            }
            3 if self.tab < 3 => self.change(self.tab),
            15 if self.tab < 3 => {
                if let Some(bi) = self.lib_bar {
                    self.lib_bar = Some((bi + 3) % 4);
                } else {
                    self.index = self.index.saturating_sub(1);
                }
            }
            16 if self.tab < 3 => {
                if let Some(bi) = self.lib_bar {
                    self.lib_bar = Some((bi + 1) % 4);
                } else {
                    let len = self.visible_games().len();
                    if self.index + 1 < len { self.index += 1; }
                    self.maybe_load_more();
                }
            }
            13 if self.tab < 3 => {
                if self.lib_bar.is_none() {
                    if self.index < 3 {
                        self.lib_bar = Some(0);
                    } else {
                        self.index = self.index.saturating_sub(3);
                    }
                }
            }
            14 if self.tab < 3 => {
                if self.lib_bar.is_some() {
                    self.lib_bar = None;
                } else {
                    let len = self.visible_games().len();
                    if len > 0 {
                        self.index = (self.index + 3).min(len - 1);
                    }
                    self.maybe_load_more();
                }
            }
            0 if self.tab < 3 => {
                if let Some(bi) = self.lib_bar {
                    match bi {
                        0 => self.open_picker(0),
                        1 => self.open_picker(1),
                        2 => {
                            self.fav_only = !self.fav_only;
                            self.index = 0;
                        }
                        _ => { self.lib_bar = None; self.search_open = true; self.kbd_x = 0; self.kbd_y = 0; }
                    }
                } else if let Some(g) = self.visible_games().get(self.index).map(|x| (*x).clone()) {
                    self.invalidate();
                    self.queued = Some(Request::Info(g.id));
                    self.details = Some(g);
                    self.note("Oyun bilgileri yükleniyor…");
                }
            }
            _ => {}
        }
        true
    }
}

// =========================== DESIGN TOKENS ===========================
const BG: u32 = 0x080d14;
const SIDEBAR: u32 = 0x0c131c;
const CARD: u32 = 0x111924;
const CARD_HI: u32 = 0x172436;
const BORDER: u32 = 0x223044;
const DIVIDER: u32 = 0x1b2636;
const MINT: u32 = 0x65efd1;
const MINT_BG: u32 = 0x12332e;
const DARK_INK: u32 = 0x081420;
const FG: u32 = 0xf2f6ff;
const DIM: u32 = 0x9ab0c9;
const MUTED: u32 = 0x647892;
const WARN: u32 = 0xffce6c;
const BLUE: u32 = 0x62b0ff;
const DANGER_BG: u32 = 0x381a1e;
const DANGER_FG: u32 = 0xff9b93;

const SB_W: i32 = 340;
const MAIN_X: i32 = 396;
const MAIN_W: i32 = 1464;
const FOOTER_Y: i32 = 998;

fn box_at(x: i32, y: i32, w: i32, h: i32, color: u32) { unsafe { rect(x, y, w, h, color) } }
fn rbox(x: i32, y: i32, w: i32, h: i32, r: i32, color: u32, alpha: i32) {
    unsafe { rrect(x, y, w, h, r, color, alpha) }
}
fn rborder(x: i32, y: i32, w: i32, h: i32, r: i32, color: u32, alpha: i32) {
    unsafe { rrect_border(x, y, w, h, r, color, alpha) }
}
fn dot(cx: i32, cy: i32, r: i32, color: u32) { unsafe { circle_fill(cx, cy, r, color, 255) } }

fn to_cps(s: &str, max_chars: usize) -> Vec<u32> {
    s.chars().filter(|c| !c.is_control()).take(max_chars).map(|c| c as u32).collect()
}
fn text_px(size: i32, bold: bool, s: &str) -> i32 {
    let cps = to_cps(s, 180);
    unsafe { text_width(size, bold as i32, cps.as_ptr(), cps.len() as i32) }
}
fn text(x: i32, y: i32, size: i32, bold: bool, max: i32, color: u32, s: &str) {
    let cps = to_cps(s, 180);
    unsafe { text_run(x, y, size, bold as i32, max, color, cps.as_ptr(), cps.len() as i32) }
}
fn text_right(right_x: i32, y: i32, size: i32, bold: bool, color: u32, s: &str) {
    let w = text_px(size, bold, s);
    text(right_x - w, y, size, bold, w + 8, color, s);
}
fn text_center(cx: i32, y: i32, size: i32, bold: bool, color: u32, s: &str) {
    let w = text_px(size, bold, s);
    text(cx - w / 2, y, size, bold, w + 8, color, s);
}
fn wrap_lines(s: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let add = if cur.is_empty() { word.chars().count() } else { cur.chars().count() + 1 + word.chars().count() };
        if add > max_chars && !cur.is_empty() {
            lines.push(cur);
            cur = String::new();
            if lines.len() >= max_lines { break; }
        }
        if !cur.is_empty() { cur.push(' '); }
        cur.push_str(word);
    }
    if !cur.is_empty() && lines.len() < max_lines { lines.push(cur); }
    lines
}
fn key_hint(x: i32, y: i32, cap: &str, label: &str) -> i32 {
    let cw = text_px(19, true, cap) + 24;
    rbox(x, y, cw, 34, 8, CARD_HI, 255);
    rborder(x, y, cw, 34, 8, BORDER, 255);
    text(x + 12, y + 7, 19, true, cw - 20, FG, cap);
    let lx = x + cw + 12;
    let lw = text_px(19, false, label);
    text(lx, y + 7, 19, false, lw + 8, DIM, label);
    lx + lw + 26
}
fn draw_nav_icon(tab: usize, x: i32, y: i32, color: u32) {
    match tab {
        0 => {
            // 2x2 grid icon (Library)
            rborder(x, y, 10, 10, 2, color, 255);
            rborder(x + 13, y, 10, 10, 2, color, 255);
            rborder(x, y + 13, 10, 10, 2, color, 255);
            rborder(x + 13, y + 13, 10, 10, 2, color, 255);
        }
        1 => {
            // Books/bars icon (My Library)
            box_at(x + 1, y + 2, 3, 20, color);
            box_at(x + 8, y + 2, 3, 20, color);
            box_at(x + 15, y + 5, 3, 17, color);
            box_at(x + 21, y + 8, 3, 14, color);
        }
        2 => {
            // Download tray icon (Install)
            box_at(x + 10, y + 1, 3, 13, color);
            box_at(x + 6, y + 10, 11, 3, color);
            box_at(x + 2, y + 18, 19, 3, color);
            box_at(x + 2, y + 14, 3, 7, color);
            box_at(x + 18, y + 14, 3, 7, color);
        }
        3 => {
            // Sliders icon (Yayın ayarları)
            box_at(x, y + 4, 23, 3, color);
            dot(x + 7, y + 5, 4, color);
            box_at(x, y + 12, 23, 3, color);
            dot(x + 16, y + 13, 4, color);
            box_at(x, y + 20, 23, 3, color);
            dot(x + 9, y + 21, 4, color);
        }
        _ => {
            // User icon (Hesap)
            dot(x + 11, y + 7, 6, color);
            rbox(x + 2, y + 16, 19, 8, 4, color, 255);
        }
    }
}

fn parse_step(status: &str) -> usize {
    if status.starts_with("[1/5]") { 1 }
    else if status.starts_with("[2/5]") { 2 }
    else if status.starts_with("[3/5]") { 3 }
    else if status.starts_with("[4/5]") { 4 }
    else if status.starts_with("[5/5]") { 5 }
    else { 1 }
}

impl State {
    fn draw_sidebar(&self) {
        rbox(0, 0, SB_W, 1080, 0, SIDEBAR, 255);
        box_at(SB_W - 1, 0, 1, 1080, DIVIDER);

        unsafe { crown_logo(36, 40, 42, MINT); }
        text(90, 46, 32, true, 220, FG, "Crownsoid");
        dot(252, 69, 4, MINT);

        text(36, 126, 16, true, 260, MUTED, "BOOSTEROID");
        for i in 0..3 {
            let y = 160 + i as i32 * 64;
            let sel = self.connected() && self.tab == i;
            if sel {
                rbox(22, y, SB_W - 44, 52, 12, MINT_BG, 255);
                rbox(22, y + 12, 4, 28, 2, MINT, 255);
            }
            let col = if sel { MINT } else if self.connected() { DIM } else { MUTED };
            draw_nav_icon(i, 42, y + 15, col);
            text(80, y + 14, 24, sel, 220, col, TABS[i]);
        }

        box_at(32, 384, SB_W - 64, 1, DIVIDER);
        for i in 3..5 {
            let y = 412 + (i - 3) as i32 * 64;
            let sel = self.tab == i;
            if sel {
                rbox(22, y, SB_W - 44, 52, 12, MINT_BG, 255);
                rbox(22, y + 12, 4, 28, 2, MINT, 255);
            }
            let col = if sel { MINT } else { DIM };
            draw_nav_icon(i, 42, y + 15, col);
            text(80, y + 14, 24, sel, 220, col, TABS[i]);
        }

        box_at(32, 922, SB_W - 64, 1, DIVIDER);
        text(38, 948, 19, false, 260, MUTED, "L1 / R1   Sekme değiştir");
        text(38, 984, 19, false, 260, MUTED, "OPTIONS   Yayın ayarları");
        text(38, 1020, 19, false, 260, MUTED, "Daire   Geri / Çıkış");
    }

    fn draw_kbd(&self, title: &str, preview: &str) {
        rbox(228, 344, 1464, 622, 20, 0x0d1520, 248);
        rborder(228, 344, 1464, 622, 20, BORDER, 255);

        text(270, 376, 36, true, 500, FG, title);
        if self.stream_kbd {
            let mode_badge = if self.stream_kbd_sym {
                "Semboller (#@!)"
            } else if self.stream_shift {
                "Büyük harf (Shift)"
            } else {
                "Küçük harf"
            };
            text_right(1650, 384, 21, true, MINT, mode_badge);
        }
        // Input preview pill
        rbox(270, 434, 1380, 62, 12, CARD, 255);
        rborder(270, 434, 1380, 62, 12, MINT, 180);
        text(294, 450, 28, false, 1320, if preview.is_empty() { MUTED } else { MINT }, if preview.is_empty() { "Yazmak için harf seç…" } else { preview });

        let kw = 89;
        let gap = 10;
        let start_x = 270;
        let start_y = 522;
        let rows = if self.stream_kbd && self.stream_kbd_sym { &KBD_SYM_ROWS } else { &KBD_CHAR_ROWS };
        for (ry, row) in rows.iter().enumerate() {
            for (rx, ch) in row.iter().enumerate() {
                let x = start_x + rx as i32 * (kw + gap);
                let y = start_y + ry as i32 * 82;
                let sel = self.kbd_y == ry && self.kbd_x == rx;
                let fill = if sel { MINT } else { CARD_HI };
                rbox(x, y, kw, 68, 12, fill, 255);
                if !sel { rborder(x, y, kw, 68, 12, BORDER, 220); }
                let disp = if self.stream_kbd && !self.stream_kbd_sym && !self.stream_shift {
                    tr_lower(*ch)
                } else {
                    *ch
                };
                let mut tmp = [0u8; 4];
                let s = disp.encode_utf8(&mut tmp);
                text_center(x + kw / 2, y + 19, 28, sel, if sel { DARK_INK } else { FG }, s);
            }
        }

        // Row 3: action keys (5 in stream_kbd, 4 in search)
        let ay = start_y + 3 * 82 + 8;
        let mut ax = start_x;
        if self.stream_kbd {
            let labels = [
                if self.stream_shift { "Shift: AÇIK" } else { "Shift" },
                if self.stream_kbd_sym { "ABC" } else { "#@!" },
                "Boşluk",
                "Geri Sil",
                "Enter",
            ];
            let widths = [230, 180, 380, 230, 308];
            for i in 0..5 {
                let sel = self.kbd_y == 3 && self.kbd_x == i;
                let is_ok = i == 4;
                let is_on = (i == 0 && self.stream_shift) || (i == 1 && self.stream_kbd_sym);
                let fill = if sel {
                    MINT
                } else if is_ok {
                    0x1b6658
                } else if is_on {
                    MINT_BG
                } else {
                    CARD_HI
                };
                rbox(ax, ay, widths[i], 70, 12, fill, 255);
                if !sel { rborder(ax, ay, widths[i], 70, 12, if is_ok || is_on { MINT } else { BORDER }, 200); }
                let col = if sel { DARK_INK } else if is_ok || is_on { MINT } else { FG };
                text_center(ax + widths[i] / 2, ay + 20, 25, sel || is_ok, col, labels[i]);
                ax += widths[i] + 13;
            }
            text_center(960, ay + 90, 19, false, MUTED, "Çarpı: Yaz  •  Kare: Sil  •  Üçgen: Yapıştır  •  L1: Shift  •  R1: #@!  •  Daire: Kapat");
        } else {
            let labels = ["Temizle", "Boşluk", "Geri sil", "Tamam"];
            let widths = [260, 340, 260, 480];
            for i in 0..4 {
                let sel = self.kbd_y == 3 && self.kbd_x == i;
                let is_ok = i == 3;
                let fill = if sel { MINT } else if is_ok { 0x1b6658 } else { CARD_HI };
                rbox(ax, ay, widths[i], 70, 12, fill, 255);
                if !sel { rborder(ax, ay, widths[i], 70, 12, if is_ok { MINT } else { BORDER }, 200); }
                let col = if sel { DARK_INK } else if is_ok { MINT } else { FG };
                text_center(ax + widths[i] / 2, ay + 20, 26, sel || is_ok, col, labels[i]);
                ax += widths[i] + 13;
            }
        }
    }

    fn draw_qr_box(&self, q: &QrCode, qx: i32, qy: i32, card_sz: i32, caption: &str) {
        rbox(qx, qy, card_sz, card_sz, 18, 0xffffff, 255);
        let step = (card_sz - 40) / (q.size() + 4);
        let draw_sz = step * q.size();
        let ox = qx + (card_sz - draw_sz) / 2;
        let oy = qy + (card_sz - draw_sz) / 2;
        for i in 0..q.size() {
            for j in 0..q.size() {
                if q.get_module(i, j) {
                    box_at(ox + i * step, oy + j * step, step, step, 0x080d14);
                }
            }
        }
        text_center(qx + card_sz / 2, qy + card_sz + 14, 18, false, DIM, caption);
    }

    fn draw_settings(&self) {
        text(MAIN_X, 54, 48, true, 500, FG, "Ayarlar");
        let pill_w = 430;
        let px = MAIN_X + MAIN_W - pill_w;
        rbox(px, 60, pill_w, 46, 12, CARD, 255);
        rborder(px, 60, pill_w, 46, 12, BORDER, 255);
        let summary = format!(
            "{}  •  {}  •  {} Mbps",
            if self.session.res == 1 { "1080p" } else { "720p" },
            fps_name(self.session.fps),
            valid_mbps(self.session.mbps)
        );
        text_center(px + pill_w / 2, 71, 21, true, MINT, &summary);

        // 4-tab bar: Yayın, Arayüz, Hata Bildir, Hakkında
        let tw = (MAIN_W - 3 * 16) / 4;
        for (i, label) in SETTINGS_TABS.iter().enumerate() {
            let tx = MAIN_X + i as i32 * (tw + 16);
            let active = self.settings_tab == i;
            let focused = self.settings_bar && active;
            rbox(tx, 124, tw, 52, 12, if active { MINT_BG } else { CARD }, 255);
            rborder(tx, 124, tw, 52, 12, if focused { MINT } else if active { 0x1f5950 } else { BORDER }, 255);
            text_center(tx + tw / 2, 138, 22, active, if active { MINT } else { DIM }, label);
        }

        let row_x = MAIN_X;
        let row_w = MAIN_W;
        let row_h = 88;
        let gap = 12;

        match self.settings_tab {
            0 => {
                // Row 0: Çözünürlük
                let y0 = 204;
                let s0 = !self.settings_bar && self.setting_idx == 0;
                rbox(row_x, y0, row_w, row_h, 14, if s0 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y0, row_w, row_h, 14, if s0 { MINT } else { BORDER }, 255);
                text(row_x + 30, y0 + 17, 25, true, 500, FG, "Çözünürlük");
                text(row_x + 30, y0 + 50, 18, false, 700, MUTED, "Akış video çözünürlüğü (720p en akıcı performansı verir)");
                text_right(row_x + row_w - 58, y0 + 30, 24, true, if s0 { MINT } else { FG }, res_name(self.session.res));
                text_right(row_x + row_w - 28, y0 + 30, 24, true, if s0 { MINT } else { MUTED }, "›");

                // Row 1: Kare hızı
                let y1 = y0 + row_h + gap;
                let s1 = !self.settings_bar && self.setting_idx == 1;
                rbox(row_x, y1, row_w, row_h, 14, if s1 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y1, row_w, row_h, 14, if s1 { MINT } else { BORDER }, 255);
                text(row_x + 30, y1 + 17, 25, true, 500, FG, "Kare hızı");
                text(row_x + 30, y1 + 50, 18, false, 700, MUTED, "Hedef FPS değeri");
                for (ci, lbl) in ["30 FPS", "60 FPS"].iter().enumerate() {
                    let active = (ci == 0 && self.session.fps == 1) || (ci == 1 && self.session.fps == 0);
                    let cx = row_x + row_w - 310 + ci as i32 * 142;
                    rbox(cx, y1 + 21, 130, 46, 11, if active { MINT_BG } else { SIDEBAR }, 255);
                    if active { rborder(cx, y1 + 21, 130, 46, 11, MINT, 220); }
                    text_center(cx + 65, y1 + 32, 21, active, if active { MINT } else { DIM }, lbl);
                }

                // Row 2: Video çözücü
                let y2 = y1 + row_h + gap;
                let s2 = !self.settings_bar && self.setting_idx == 2;
                rbox(row_x, y2, row_w, row_h, 14, if s2 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y2, row_w, row_h, 14, if s2 { MINT } else { BORDER }, 255);
                text(row_x + 30, y2 + 17, 25, true, 500, FG, "Video çözücü");
                text(row_x + 30, y2 + 50, 18, false, 700, MUTED, "Donanım (Videodec2) varsayılandır; sorun yaşarsan Yazılım seçebilirsin");
                text_right(row_x + row_w - 58, y2 + 30, 22, true, if s2 { MINT } else { FG }, dec_name(self.session.hwdec));
                text_right(row_x + row_w - 28, y2 + 30, 24, true, if s2 { MINT } else { MUTED }, "›");

                // Row 3: Bağlantı hızı (bitrate slider)
                let y3 = y2 + row_h + gap;
                let s3 = !self.settings_bar && self.setting_idx == 3;
                let mbps = valid_mbps(self.session.mbps);
                rbox(row_x, y3, row_w, 112, 14, if s3 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y3, row_w, 112, 14, if s3 { MINT } else { BORDER }, 255);
                text(row_x + 30, y3 + 15, 25, true, 600, FG, "Bağlantı hızı (bitrate)");
                text_right(row_x + row_w - 30, y3 + 15, 25, true, MINT, &format!("{mbps} Mbps"));
                let bar_x = row_x + 30;
                let bar_w = row_w - 60;
                let bar_y = y3 + 60;
                let frac_num = match mbps { 10 => 1, 15 => 2, 25 => 3, _ => 4 };
                let knob_x = bar_x + (bar_w * frac_num) / 4;
                rbox(bar_x, bar_y, bar_w, 7, 4, 0x1c2b3d, 255);
                rbox(bar_x, bar_y, knob_x - bar_x, 7, 4, MINT, 255);
                dot(knob_x, bar_y + 3, 12, MINT);
                text(bar_x, y3 + 80, 17, false, 120, MUTED, "10 Mbps");
                text_center(bar_x + bar_w / 2, y3 + 80, 17, false, MUTED, "15  •  25");
                text_right(bar_x + bar_w, y3 + 80, 17, false, MUTED, "35 Mbps");

                // Row 4: Uzak klavye dili
                let y4 = y3 + 112 + gap;
                let s4 = !self.settings_bar && self.setting_idx == 4;
                rbox(row_x, y4, row_w, row_h, 14, if s4 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y4, row_w, row_h, 14, if s4 { MINT } else { BORDER }, 255);
                text(row_x + 30, y4 + 17, 25, true, 500, FG, "Uzak klavye dili");
                text(row_x + 30, y4 + 50, 18, false, 700, MUTED, "Boosteroid sunucusuna bildirilen klavye düzeni");
                text_right(row_x + row_w - 58, y4 + 30, 24, true, if s4 { MINT } else { FG }, kb_lang_name(self.session.kb_lang));
                text_right(row_x + row_w - 28, y4 + 30, 24, true, if s4 { MINT } else { MUTED }, "›");

                // Row 5: Boosteroid Sunucu MS Testi
                let y5 = y4 + row_h + gap;
                let s5 = !self.settings_bar && self.setting_idx == 5;
                let has_ping = !self.ping_results.is_empty();
                rbox(row_x, y5, row_w, 110, 14, if s5 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y5, row_w, 110, 14, if s5 || has_ping { MINT } else { BORDER }, 255);
                text(row_x + 30, y5 + 16, 25, true, 600, FG, "Boosteroid Sunucu MS Testi");
                text(row_x + 30, y5 + 52, 20, false, 1100, if has_ping { MINT } else { MUTED }, &self.ping_status);
                if self.ping_results.len() > 1 {
                    let extras = self.ping_results.iter().skip(1).take(2)
                        .map(|p| format!("{}: {} ms", p.label, p.avg_ms))
                        .collect::<Vec<_>>().join("  •  ");
                    text(row_x + 30, y5 + 79, 17, false, 1100, DIM, &extras);
                }
                text_right(row_x + row_w - 58, y5 + 38, 22, true, if s5 { MINT } else { FG }, "Testi başlat");
                text_right(row_x + row_w - 28, y5 + 38, 24, true, if s5 { MINT } else { MUTED }, "›");
            }
            1 => {
                let sw_x = row_x + row_w - 98;
                let rh = 78;
                let rg = 12;
                // Row 0: Performans göstergesi
                let y0 = 204;
                let s0 = !self.settings_bar && self.setting_idx == 0;
                rbox(row_x, y0, row_w, rh, 14, if s0 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y0, row_w, rh, 14, if s0 { MINT } else { BORDER }, 255);
                text(row_x + 30, y0 + 13, 24, true, 600, FG, "Performans göstergesi");
                text(row_x + 30, y0 + 44, 17, false, 900, MUTED, "Kapalı, ayrıntılı kart veya tek satırlık üst çubuk");
                text_right(row_x + row_w - 58, y0 + 25, 23, true, if s0 || self.session.hud != 0 { MINT } else { FG }, hud_name(self.session.hud));
                text_right(row_x + row_w - 28, y0 + 25, 23, true, if s0 { MINT } else { MUTED }, "›");

                // Row 1: Analog ölü bölge
                let y1 = y0 + rh + rg;
                let s1 = !self.settings_bar && self.setting_idx == 1;
                rbox(row_x, y1, row_w, rh, 14, if s1 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y1, row_w, rh, 14, if s1 { MINT } else { BORDER }, 255);
                text(row_x + 30, y1 + 13, 24, true, 600, FG, "Analog ölü bölge (deadzone)");
                text(row_x + 30, y1 + 44, 17, false, 900, MUTED, "DualShock 4 sol/sağ çubuk drift önleme eşiği (Çok Geniş dahil)");
                text_right(row_x + row_w - 58, y1 + 25, 23, true, if s1 { MINT } else { FG }, deadzone_name(self.session.deadzone));
                text_right(row_x + row_w - 28, y1 + 25, 23, true, if s1 { MINT } else { MUTED }, "›");

                // Row 2: Menüde sol analog
                let y2 = y1 + rh + rg;
                let s2 = !self.settings_bar && self.setting_idx == 2;
                let stick_on = self.session.ui_stick != 0;
                rbox(row_x, y2, row_w, rh, 14, if s2 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y2, row_w, rh, 14, if s2 { MINT } else { BORDER }, 255);
                text(row_x + 30, y2 + 13, 24, true, 600, FG, "Menüde sol analog");
                text(row_x + 30, y2 + 44, 17, false, 900, MUTED, "Kapalıyken menüler yalnızca D-pad ile kontrol edilir (drift koruması)");
                text_right(row_x + row_w - 116, y2 + 25, 21, true, if stick_on { MINT } else { DIM }, if stick_on { "Açık" } else { "Kapalı" });
                rbox(sw_x, y2 + 21, 66, 36, 18, if stick_on { MINT } else { 0x243448 }, 255);
                dot(if stick_on { sw_x + 48 } else { sw_x + 18 }, y2 + 39, 13, if stick_on { DARK_INK } else { DIM });

                // Row 3: DualShock 4 titreşim
                let y3 = y2 + rh + rg;
                let s3 = !self.settings_bar && self.setting_idx == 3;
                let rumble_on = self.session.rumble != 0;
                rbox(row_x, y3, row_w, rh, 14, if s3 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y3, row_w, rh, 14, if s3 { MINT } else { BORDER }, 255);
                text(row_x + 30, y3 + 13, 24, true, 600, FG, "DualShock 4 titreşim");
                text(row_x + 30, y3 + 44, 17, false, 900, MUTED, "Oyun içi titreşim (rumble) komutlarını motora iletir");
                text_right(row_x + row_w - 116, y3 + 25, 21, true, if rumble_on { MINT } else { DIM }, if rumble_on { "Açık" } else { "Kapalı" });
                rbox(sw_x, y3 + 21, 66, 36, 18, if rumble_on { MINT } else { 0x243448 }, 255);
                dot(if rumble_on { sw_x + 48 } else { sw_x + 18 }, y3 + 39, 13, if rumble_on { DARK_INK } else { DIM });

                // Row 4: Otomatik güncelleme denetimi
                let y4 = y3 + rh + rg;
                let s4 = !self.settings_bar && self.setting_idx == 4;
                let upd_on = self.session.auto_update != 0;
                rbox(row_x, y4, row_w, rh, 14, if s4 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y4, row_w, rh, 14, if s4 { MINT } else { BORDER }, 255);
                text(row_x + 30, y4 + 13, 24, true, 600, FG, "Otomatik güncelleme denetimi");
                text(row_x + 30, y4 + 44, 17, false, 900, MUTED, "Açılışta GitHub üzerinden yeni PS4 sürümü kontrol edilir");
                text_right(row_x + row_w - 116, y4 + 25, 21, true, if upd_on { MINT } else { DIM }, if upd_on { "Açık" } else { "Kapalı" });
                rbox(sw_x, y4 + 21, 66, 36, 18, if upd_on { MINT } else { 0x243448 }, 255);
                dot(if upd_on { sw_x + 48 } else { sw_x + 18 }, y4 + 39, 13, if upd_on { DARK_INK } else { DIM });

                // Row 5: Tanılama günlüğü
                let y5 = y4 + rh + rg;
                let s5 = !self.settings_bar && self.setting_idx == 5;
                let diag_on = self.session.diag_log != 0;
                rbox(row_x, y5, row_w, rh, 14, if s5 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y5, row_w, rh, 14, if s5 { MINT } else { BORDER }, 255);
                text(row_x + 30, y5 + 13, 24, true, 600, FG, "Tanılama günlüğü (maskelenmiş)");
                text(row_x + 30, y5 + 44, 17, false, 900, MUTED, "Son olayları bellekte tutar; anahtar ve oturum kimliği kaydedilmez");
                text_right(row_x + row_w - 116, y5 + 25, 21, true, if diag_on { MINT } else { DIM }, if diag_on { "Açık" } else { "Kapalı" });
                rbox(sw_x, y5 + 21, 66, 36, 18, if diag_on { MINT } else { 0x243448 }, 255);
                dot(if diag_on { sw_x + 48 } else { sw_x + 18 }, y5 + 39, 13, if diag_on { DARK_INK } else { DIM });

                // Row 6: Ayarları sıfırla
                let y6 = y5 + rh + rg;
                let s6 = !self.settings_bar && self.setting_idx == 6;
                rbox(row_x, y6, row_w, rh, 14, if s6 { 0x4b2228 } else { DANGER_BG }, 255);
                rborder(row_x, y6, row_w, rh, 14, if s6 { DANGER_FG } else { 0x5c2a30 }, 255);
                text(row_x + 30, y6 + 13, 24, true, 600, DANGER_FG, if self.reset_confirm { "Sıfırlamayı onayla (Çarpı)" } else { "Ayarları sıfırla" });
                text(row_x + 30, y6 + 44, 17, false, 900, DIM, "Yayın ve kontrol tercihlerini varsayılana döndürür (oturum ve favoriler korunur)");
                text_right(row_x + row_w - 28, y6 + 25, 23, true, DANGER_FG, "›");
            }
            2 => {
                // Bug report: diagnostics card + GitHub Issues QR code
                rbox(row_x, 204, 1020, 620, 18, CARD, 255);
                rborder(row_x, 204, 1020, 620, 18, BORDER, 255);
                text(row_x + 40, 238, 32, true, 900, FG, "Hata Bildirimi & Tanı Bilgileri");
                text(row_x + 40, 288, 20, false, 940, DIM, "Sorun bildirirken aşağıdaki güvenli bilgileri paylaşabilirsin. Hesap anahtarların eklenmez.");
                box_at(row_x + 40, 336, 940, 1, DIVIDER);

                let mut lines = vec![
                    format!("• Sürüm: v{PS4_RELEASE_VER}  (PS4 PKG v01.28)"),
                    format!("• Yayın: {} • {} • {} Mbps • Klavye: {}", res_name(self.session.res), fps_name(self.session.fps), valid_mbps(self.session.mbps), kb_lang_name(self.session.kb_lang)),
                    format!("• Çözücü: {} • HUD: {}", dec_name(self.session.hwdec), hud_name(self.session.hud)),
                    format!("• Kontrol: Ölü bölge {} • Titreşim {}", deadzone_name(self.session.deadzone), if self.session.rumble != 0 { "Açık" } else { "Kapalı" }),
                    format!("• Kayıt: {} • Otomatik güncelleme: {}", if self.saved { "OK (SaveData)" } else { "Hata" }, if self.session.auto_update != 0 { "Açık" } else { "Kapalı" }),
                    format!("• Sunucu MS testi: {}", self.ping_status),
                ];
                if self.session.diag_log != 0 {
                    for entry in self.diag_lines.iter().rev().take(3).rev() {
                        lines.push(format!("  ↳ {entry}"));
                    }
                }
                let mut ly = 362;
                for line in &lines {
                    text(row_x + 44, ly, 20, false, 930, FG, line);
                    ly += 44;
                }

                rbox(row_x + 1052, 204, 412, 620, 18, CARD, 255);
                rborder(row_x + 1052, 204, 412, 620, 18, BORDER, 255);
                text_center(row_x + 1258, 244, 24, true, MINT, "GitHub Hata Bildirimi");
                if let Some(q) = &self.bug_qr {
                    self.draw_qr_box(q, row_x + 1098, 296, 320, "Telefonla tara ve issue aç");
                }
                text_center(row_x + 1258, 686, 17, false, MUTED, "github.com/boysplaydraw/");
                text_center(row_x + 1258, 712, 17, false, MUTED, "crownsoid/issues");
            }
            _ => {
                // Hakkında & GitHub Güncelleme
                rbox(row_x, 204, row_w, 198, 18, CARD, 255);
                rborder(row_x, 204, row_w, 198, 18, BORDER, 255);
                unsafe { crown_logo(row_x + 38, 240, 48, MINT); }
                text(row_x + 102, 244, 38, true, 500, FG, "Crownsoid");
                text(row_x + 306, 256, 22, true, 400, MINT, &format!("v{PS4_RELEASE_VER}  •  PS4 v01.28"));
                text(row_x + 38, 314, 22, false, 1380, DIM, "Boosteroid bulut oyun hizmeti için açık kaynaklı bağımsız PS4 istemcisi (MIT Lisansı).");
                text(row_x + 38, 356, 17, false, 1380, MUTED, "OPTIONS basılı: Menü • OPTIONS+L1: Panel • L3+R3: Fare • OPTIONS+Üçgen: Klavye • OPTIONS+Kare: Esc");

                let y1 = 428;
                let s0 = !self.settings_bar && self.setting_idx == 0;
                let has_upd = self.update_info.is_some();
                rbox(row_x, y1, row_w, 124, 16, if s0 { CARD_HI } else { CARD }, 255);
                rborder(row_x, y1, row_w, 124, 16, if s0 || has_upd { MINT } else { BORDER }, 255);
                text(row_x + 34, y1 + 24, 28, true, 600, FG, "Otomatik Güncelleme (GitHub)");
                text(row_x + 34, y1 + 68, 21, false, 1080, if has_upd { MINT } else { MUTED }, &self.update_status);
                text_right(row_x + row_w - 64, y1 + 42, 24, true, if s0 || has_upd { MINT } else { FG }, "Denetle");
                text_right(row_x + row_w - 30, y1 + 42, 26, true, if s0 { MINT } else { MUTED }, "›");

                let has_qr = self.update_qr.is_some() && self.update_info.is_some();
                rbox(row_x, 578, row_w, 318, 18, CARD, 255);
                rborder(row_x, 578, row_w, 318, 18, if has_qr { MINT } else { BORDER }, if has_qr { 200 } else { 255 });
                if let (Some(q), Some(info)) = (&self.update_qr, &self.update_info) {
                    let max_w = row_w - 356;
                    text(row_x + 38, 602, 26, true, max_w, MINT, &format!("Yeni sürümde değişenler ({})", info.tag));
                    let mut ly = 646;
                    if info.notes.is_empty() {
                        text(row_x + 38, ly, 21, false, max_w, FG, "Sağdaki QR kodunu telefonunla tarayarak GitHub sürüm sayfasından .pkg dosyasını indirebilirsin.");
                    } else {
                        for line in info.notes.iter().take(5) {
                            text(row_x + 38, ly, 19, false, max_w, FG, line);
                            ly += 36;
                        }
                    }
                    text(row_x + 38, 846, 17, false, max_w, MUTED, "Kurulum: PS4 Package Installer (mevcut ayarların ve oturumun korunur)");
                    self.draw_qr_box(q, row_x + row_w - 310, 600, 240, "Sürüm sayfasını aç");
                } else {
                    text(row_x + 38, 602, 26, true, 900, FG, "Değişiklik Günlüğü");
                    if let Some(entry) = self.changelog.first() {
                        text_right(row_x + row_w - 38, 606, 20, true, MINT, &entry.tag);
                        let mut ly = 648;
                        for line in entry.lines.iter().take(6) {
                            text(row_x + 38, ly, 19, false, row_w - 76, DIM, line);
                            ly += 36;
                        }
                        if entry.lines.len() <= 3 {
                            if let Some(prev) = self.changelog.get(1) {
                                ly += 10;
                                text(row_x + 38, ly, 19, true, 400, MINT, &prev.tag);
                                ly += 32;
                                for line in prev.lines.iter().take(2) {
                                    if ly > 856 { break; }
                                    text(row_x + 38, ly, 18, false, row_w - 76, MUTED, line);
                                    ly += 32;
                                }
                            }
                        }
                    } else {
                        text(row_x + 38, 650, 20, false, row_w - 76, MUTED, "Değişiklik günlüğü almak için yukarıdan Denetle seçeneğine bas.");
                    }
                }
            }
        }
    }

    fn draw_account(&self) {
        text(MAIN_X, 62, 52, true, 700, FG, "Hesap");
        text(MAIN_X, 134, 24, false, 1100, DIM, "Boosteroid profil bilgileri, abonelik durumu, kayıt güvenliği ve yayın motoru.");

        let left_w = 690;
        let right_x = MAIN_X + left_w + 24;
        let right_w = MAIN_W - left_w - 24;

        // Left column: Hero connected card + save warning + engine + logout
        rbox(MAIN_X, 198, left_w, 136, 18, CARD, 255);
        rborder(MAIN_X, 198, left_w, 136, 18, BORDER, 255);
        dot(MAIN_X + 42, 248, 8, MINT);
        text(MAIN_X + 66, 230, 32, true, left_w - 96, FG, "Boosteroid hesabın bağlı");
        text(
            MAIN_X + 66,
            280,
            20,
            false,
            left_w - 96,
            if self.saved { DIM } else { WARN },
            if self.saved {
                "Oturum bu PS4 konsoluna kaydedildi."
            } else {
                "Oturum kaydedilemedi. Kapanınca tekrar giriş gerekir."
            },
        );

        if !self.saved {
            rbox(MAIN_X, 354, left_w, 72, 14, DANGER_BG, 255);
            rborder(MAIN_X, 354, left_w, 72, 14, DANGER_FG, 180);
            text(
                MAIN_X + 26,
                377,
                19,
                true,
                left_w - 52,
                WARN,
                &format!("Kayıt doğrulanamadı (0x{:08X}). Üçgen ile dene.", unsafe { storage_status() }),
            );
        }

        let eng_y = if self.saved { 360 } else { 446 };
        rbox(MAIN_X, eng_y, left_w, 138, 16, CARD, 255);
        rborder(MAIN_X, eng_y, left_w, 138, 16, BORDER, 255);
        text(MAIN_X + 32, eng_y + 22, 23, true, left_w - 64, MINT, "Yayın Motoru");
        text(MAIN_X + 32, eng_y + 60, 20, false, left_w - 64, FG, "PS4 Yerel WebRTC • OpenH264 / Videodec2 • Opus");
        text(MAIN_X + 32, eng_y + 96, 17, false, left_w - 64, MUTED, "PC gerekmez — tüm TLS, DTLS-SRTP ve çözümleme PS4 üzerinde.");

        let out_y = eng_y + 162;
        rbox(MAIN_X, out_y, 420, 74, 14, if self.confirm { 0x5c2429 } else { DANGER_BG }, 255);
        rborder(MAIN_X, out_y, 420, 74, 14, DANGER_FG, 220);
        text_center(
            MAIN_X + 210,
            out_y + 22,
            26,
            true,
            DANGER_FG,
            if self.confirm { "Çıkışı onaylıyor musun?" } else { "Oturumu kapat" },
        );
        if self.confirm {
            text(MAIN_X + 8, out_y + 88, 20, false, left_w - 16, WARN, "Çarpı: Evet   •   Daire: Hayır");
        }

        // Right column: Profile & Subscription card
        rbox(right_x, 198, right_w, 500, 18, CARD, 255);
        rborder(right_x, 198, right_w, 500, 18, BORDER, 255);

        let p = &self.profile;
        let av_x = right_x + 32;
        let av_y = 220;
        let av_sz = 56;
        let mut drew_avatar = false;
        if !p.avatar_url.is_empty() {
            if let Ok(c_url) = CString::new(p.avatar_url.as_str()) {
                drew_avatar = unsafe { cover_draw(c_url.as_ptr().cast(), av_x, av_y, av_sz, av_sz, 28) } != 0;
            }
        }
        if !drew_avatar {
            rbox(av_x, av_y, av_sz, av_sz, 28, MINT_BG, 255);
            rborder(av_x, av_y, av_sz, av_sz, 28, MINT, 180);
            let who = if !p.display_name.is_empty() {
                p.display_name.as_str()
            } else if !p.email.is_empty() {
                p.email.as_str()
            } else {
                "BH"
            };
            let init: String = who
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(2)
                .flat_map(char::to_uppercase)
                .collect();
            let av_txt = if init.is_empty() { "BH" } else { init.as_str() };
            text_center(av_x + av_sz / 2, av_y + 15, 22, true, MINT, av_txt);
        }
        text(right_x + 104, 232, 28, true, right_w - 290, FG, "Hesap Profili");

        let (badge_txt, badge_bg, badge_fg) = if self.profile_fetching || !p.loaded {
            ("Yükleniyor…", CARD_HI, DIM)
        } else if p.subscription_active == Some(true) {
            (if p.subscription_status.is_empty() { "Aktif" } else { p.subscription_status.as_str() }, MINT_BG, MINT)
        } else if p.subscription_active == Some(false) {
            (if p.subscription_status.is_empty() { "Abonelik Yok" } else { p.subscription_status.as_str() }, DANGER_BG, WARN)
        } else {
            ("Bilinmiyor", CARD_HI, MUTED)
        };
        let bw = (text_px(18, true, badge_txt) + 34).max(118);
        rbox(right_x + right_w - 32 - bw, 228, bw, 38, 10, badge_bg, 255);
        rborder(right_x + right_w - 32 - bw, 228, bw, 38, 10, badge_fg, 190);
        text_center(right_x + right_w - 32 - bw / 2, 236, 18, true, badge_fg, badge_txt);

        box_at(right_x + 32, 294, right_w - 64, 1, DIVIDER);
        let draw_row = |y: i32, lbl: &str, val: &str, val_color: u32| {
            text(right_x + 32, y, 21, false, 180, MUTED, lbl);
            text(right_x + 216, y, 22, true, right_w - 248, val_color, val);
        };
        draw_row(322, "Kullanıcı", if p.display_name.is_empty() { "—" } else { &p.display_name }, FG);
        draw_row(372, "E-posta", if p.email.is_empty() { "—" } else { &p.email }, FG);

        box_at(right_x + 32, 428, right_w - 64, 1, DIVIDER);
        text(right_x + 32, 450, 18, true, 300, MINT, "ABONELİK");
        let sub_status = if p.subscription_status.is_empty() { badge_txt } else { &p.subscription_status };
        let sub_color = if p.subscription_active == Some(true) { MINT } else if p.subscription_active == Some(false) { WARN } else { DIM };
        let plan_val = if !p.subscription_plan.is_empty() {
            p.subscription_plan.as_str()
        } else if p.subscription_active == Some(true) {
            "Boosteroid"
        } else if p.subscription_active == Some(false) {
            "Ücretsiz / Pasif"
        } else if self.profile_fetching || !p.loaded {
            "Yükleniyor…"
        } else {
            "—"
        };
        draw_row(490, "Durum", sub_status, sub_color);
        draw_row(540, "Plan", plan_val, FG);
        draw_row(590, "Geçerlilik", if p.subscription_until.is_empty() { "—" } else { &p.subscription_until }, FG);
        text(right_x + 32, 646, 17, false, right_w - 64, MUTED, "Kare: Profil ve abonelik bilgilerini yenile");
    }

    fn draw_library_grid(&self) {
        let title = if self.tab == 2 { "Install & Play" } else { TABS[self.tab] };
        let visible = self.visible_games();
        text(MAIN_X, 62, 50, true, 520, FG, title);

        let count_lbl = if !self.store_filters.is_empty() {
            format!("{} / {} oyun", visible.len(), self.games.len())
        } else {
            format!("{}{} oyun", visible.len(), if self.more { "+" } else { "" })
        };
        text(MAIN_X + 4, 126, 22, false, 400, DIM, &count_lbl);

        // Sort, Filter, Favorites & Search pills on top-right
        let sp_w = 270;
        let sp_x = MAIN_X + MAIN_W - sp_w;
        let sp_foc = self.lib_bar == Some(3);
        rbox(sp_x, 68, sp_w, 54, 14, if sp_foc { CARD_HI } else { CARD }, 255);
        rborder(sp_x, 68, sp_w, 54, 14, if sp_foc || !self.search.is_empty() { MINT } else { BORDER }, 255);
        let search_txt = if self.search.is_empty() { "Kare • Ara…" } else { &self.search };
        text(sp_x + 18, 83, 20, false, sp_w - 36, if self.search.is_empty() { MUTED } else { MINT }, search_txt);

        let fav_w = 190;
        let fav_x = sp_x - fav_w - 12;
        let fav_foc = self.lib_bar == Some(2);
        let fav_on = self.fav_only;
        rbox(fav_x, 68, fav_w, 54, 14, if fav_foc || fav_on { MINT_BG } else { CARD }, 255);
        rborder(fav_x, 68, fav_w, 54, 14, if fav_foc || fav_on { MINT } else { BORDER }, 255);
        text_center(fav_x + fav_w / 2, 83, 20, fav_on, if fav_foc || fav_on { MINT } else { DIM }, "★ Favoriler");

        let filt_w = 240;
        let filt_x = fav_x - filt_w - 12;
        let filt_foc = self.lib_bar == Some(1);
        let filt_on = !self.store_filters.is_empty();
        rbox(filt_x, 68, filt_w, 54, 14, if filt_foc || filt_on { MINT_BG } else { CARD }, 255);
        rborder(filt_x, 68, filt_w, 54, 14, if filt_foc || filt_on { MINT } else { BORDER }, 255);
        let filt_lbl = format!("Mağaza: {} v", self.store_filter_label());
        text(filt_x + 16, 83, 19, filt_on, filt_w - 32, if filt_foc || filt_on { MINT } else { DIM }, &filt_lbl);

        let sort_w = 220;
        let sort_x = filt_x - sort_w - 12;
        let sort_foc = self.lib_bar == Some(0);
        let sort_on = self.sort_mode != 0;
        rbox(sort_x, 68, sort_w, 54, 14, if sort_foc || sort_on { MINT_BG } else { CARD }, 255);
        rborder(sort_x, 68, sort_w, 54, 14, if sort_foc || sort_on { MINT } else { BORDER }, 255);
        let sort_lbl = format!("Sırala: {} v", SORT_NAMES[self.sort_mode as usize % 3]);
        text(sort_x + 16, 83, 19, sort_on, sort_w - 32, if sort_foc || sort_on { MINT } else { DIM }, &sort_lbl);

        let mut base_y = 178;
        let mut rows_per_page = 3;
        if let Some(a) = &self.active {
            rbox(MAIN_X, 170, MAIN_W, 60, 14, MINT_BG, 255);
            rborder(MAIN_X, 170, MAIN_W, 60, 14, MINT, 200);
            dot(MAIN_X + 26, 200, 6, MINT);
            let name = if a.name.is_empty() { "oyun" } else { &a.name };
            let label = if self.end_confirm_lib {
                format!("Açık oturum sonlandırılsın mı? ({name})   •   Çarpı: Onayla   •   Daire: Vazgeç")
            } else {
                format!("Açık oturum: {name}   •   L2: Devam et   •   R2: Sonlandır")
            };
            text(MAIN_X + 46, 187, 23, true, MAIN_W - 68, MINT, &label);
            base_y = 252;
            rows_per_page = 2;
        }

        if visible.is_empty() {
            rbox(MAIN_X, base_y, MAIN_W, 240, 18, CARD, 255);
            rborder(MAIN_X, base_y, MAIN_W, 240, 18, BORDER, 255);
            text_center(
                MAIN_X + MAIN_W / 2,
                base_y + 92,
                30,
                true,
                FG,
                if self.search.is_empty() && self.store_filters.is_empty() && !self.fav_only { "Oyun listesi bekleniyor" } else { "Eşleşen oyun bulunamadı" },
            );
            text_center(
                MAIN_X + MAIN_W / 2,
                base_y + 144,
                22,
                false,
                DIM,
                if self.search.is_empty() && self.store_filters.is_empty() && !self.fav_only { "Üçgen ile yenileyebilirsin." } else if self.fav_only { "Bir oyunun ayrıntı ekranından Üçgen ile favorilere ekleyebilirsin." } else { "Kare ile aramayı, R3 ile mağaza filtresini düzenleyebilirsin." },
            );
            return;
        }

        let cols = 3usize;
        let per_page = cols * rows_per_page;
        let idx = self.index.min(visible.len().saturating_sub(1));
        let start = idx / per_page * per_page;
        let cw = 468;
        let ch = if rows_per_page == 3 { 218 } else { 268 };
        let gap_x = 30;
        let gap_y = 28;

        for (offset, g) in visible.iter().skip(start).take(per_page).enumerate() {
            let col = offset % cols;
            let row = offset / cols;
            let x = MAIN_X + col as i32 * (cw + gap_x);
            let y = base_y + row as i32 * (ch + gap_y);
            let active = start + offset == idx;

            rbox(x, y, cw, ch, 16, if active { CARD_HI } else { CARD }, 255);
            let img_h = if rows_per_page == 3 { 118 } else { 154 };
            let drew_cover = if !g.cover.is_empty() {
                if let Ok(url_c) = CString::new(g.cover.as_str()) {
                    unsafe { cover_draw(url_c.as_ptr(), x + 2, y + 2, cw - 4, img_h, 14) != 0 }
                } else {
                    false
                }
            } else {
                false
            };
            if !drew_cover {
                rbox(x + 2, y + 2, cw - 4, img_h, 14, 0x0d1724, 255);
                let initials: String = g.title.split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .take(2)
                    .flat_map(char::to_uppercase)
                    .collect();
                let badge = if initials.is_empty() { "CS" } else { &initials };
                text_center(x + cw / 2, y + img_h / 2 - 18, 36, true, if active { MINT } else { BORDER }, badge);
            }
            // Subtle dark scrim on top of cover for badge legibility
            rbox(x + 2, y + 2, cw - 4, 46, 14, 0x060b12, 128);
            rborder(x, y, cw, ch, 16, if active { MINT } else { BORDER }, 255);
            if active {
                rbox(x, y + 18, 5, ch - 36, 3, MINT, 255);
            }

            // Store badge pill + favorite star overlaid on cover
            let store = if g.store.is_empty() { "Boosteroid" } else { &g.store };
            let bw = (text_px(16, true, store) + 22).min(220);
            rbox(x + 14, y + 12, bw, 28, 8, if active { 0x102e2c } else { 0x0a111a }, 220);
            text(x + 25, y + 17, 16, true, bw - 18, if active { MINT } else { FG }, store);
            if self.session.favorites.contains(&g.id) {
                text_right(x + cw - 16, y + 12, 24, true, MINT, "★");
            }

            // Title (single or compact 2-line below cover)
            let ty = y + img_h + 16;
            let max_title_lines = if rows_per_page == 3 { 1 } else { 2 };
            let lines = wrap_lines(&g.title, 28, max_title_lines);
            for (li, line) in lines.iter().enumerate() {
                text(x + 20, ty + li as i32 * 30, 24, true, cw - 40, FG, line);
            }

            // Bottom action hint
            text(
                x + 20,
                y + ch - 32,
                17,
                active,
                cw - 40,
                if active { MINT } else { MUTED },
                if active { "Çarpı  •  Ayrıntılar ve Başlat →" } else { "Boosteroid" },
            );
        }
    }

    fn draw_details(&self, g: &Game) {
        rbox(MAIN_X, 74, MAIN_W, 820, 22, CARD, 255);
        rborder(MAIN_X, 74, MAIN_W, 820, 22, BORDER, 255);

        let left_w = MAIN_W - 640;
        let cover_w = 520;
        let cover_h = 292;
        let cover_x = MAIN_X + MAIN_W - cover_w - 56;
        let cover_y = 128;

        let drew_cover = if !g.cover.is_empty() {
            if let Ok(url_c) = CString::new(g.cover.as_str()) {
                unsafe { cover_draw(url_c.as_ptr(), cover_x, cover_y, cover_w, cover_h, 18) != 0 }
            } else {
                false
            }
        } else {
            false
        };
        if !drew_cover {
            rbox(cover_x, cover_y, cover_w, cover_h, 18, 0x0d1724, 255);
            unsafe { crown_logo(cover_x + cover_w / 2 - 28, cover_y + cover_h / 2 - 36, 56, BORDER); }
            text_center(cover_x + cover_w / 2, cover_y + cover_h / 2 + 34, 19, false, MUTED, "Kapak yükleniyor…");
        }
        rborder(cover_x, cover_y, cover_w, cover_h, 18, MINT, 160);

        let store = if g.store.is_empty() { "BOOSTEROID" } else { &g.store };
        let bw = (text_px(19, true, store) + 32).min(300);
        rbox(MAIN_X + 56, 128, bw, 38, 10, MINT_BG, 255);
        rborder(MAIN_X + 56, 128, bw, 38, 10, MINT, 180);
        text(MAIN_X + 72, 137, 19, true, bw - 24, MINT, store);

        let title_lines = wrap_lines(&g.title, 26, 2);
        let mut ty = 196;
        for line in &title_lines {
            text(MAIN_X + 56, ty, 48, true, left_w, FG, line);
            ty += 60;
        }

        let mut dy = ty + 24;
        let desc = if g.description.is_empty() {
            "Oyun bilgileri yükleniyor veya açıklama bulunmuyor."
        } else {
            &g.description
        };
        for line in wrap_lines(desc, 54, 7) {
            text(MAIN_X + 56, dy, 24, false, left_w, DIM, &line);
            dy += 38;
        }

        let (btn_label, hint) = match &self.active {
            Some(a) if a.app == g.id => ("Oyuna devam et", String::new()),
            Some(a) => (
                "Eski oturumu kapat ve başlat",
                format!("Açık oturum ({}) önce kapatılacak.", if a.name.is_empty() { "mevcut oyun" } else { &a.name }),
            ),
            None => ("Oyunu başlat", String::new()),
        };

        let btn_y = 720;
        let btn_w = (text_px(28, true, btn_label) + 96).max(380);
        rbox(MAIN_X + 56, btn_y, btn_w, 82, 14, MINT, 255);
        text_center(MAIN_X + 56 + btn_w / 2, btn_y + 26, 28, true, DARK_INK, btn_label);

        let back_x = MAIN_X + 56 + btn_w + 24;
        rbox(back_x, btn_y, 240, 82, 14, CARD_HI, 255);
        rborder(back_x, btn_y, 240, 82, 14, BORDER, 255);
        text_center(back_x + 120, btn_y + 27, 25, false, FG, "Listeye dön");

        let is_fav = self.session.favorites.contains(&g.id);
        let fav_x = back_x + 264;
        rbox(fav_x, btn_y, 240, 82, 14, if is_fav { MINT_BG } else { CARD_HI }, 255);
        rborder(fav_x, btn_y, 240, 82, 14, if is_fav { MINT } else { BORDER }, 255);
        text_center(fav_x + 120, btn_y + 27, 24, is_fav, if is_fav { MINT } else { FG }, if is_fav { "★ Favoride" } else { "☆ Favori" });

        if !hint.is_empty() {
            text(MAIN_X + 56, btn_y - 48, 22, false, MAIN_W - 112, WARN, &hint);
        }
    }

    fn draw_qr_login(&self) {
        rbox(MAIN_X, 92, MAIN_W, 790, 24, CARD, 255);
        rborder(MAIN_X, 92, MAIN_W, 790, 24, BORDER, 255);

        // Decorative subtle eyebrow matching preview.png & legacy/index.html
        box_at(MAIN_X + 76, 226, 44, 4, MINT);
        text(MAIN_X + 136, 214, 22, true, 500, MINT, "BULUT OYUNLARI  •  BOOSTEROID");
        text(MAIN_X + 72, 266, 68, true, 760, FG, "Hesabına giriş yap");
        text(MAIN_X + 76, 366, 28, false, 700, DIM, "Telefonunla QR kodunu tara ve yalnızca");
        text(MAIN_X + 76, 408, 28, false, 700, DIM, "kendi giriş isteğine onay ver.");

        if let Some(q) = &self.qr {
            let s = LIFE.saturating_sub(elapsed(self.start)) / 1000;
            let pill_txt = format!("Onay süresi   {:02}:{:02}", s / 60, s % 60);
            rbox(MAIN_X + 76, 488, 360, 62, 14, MINT_BG, 255);
            rborder(MAIN_X + 76, 488, 360, 62, 14, MINT, 220);
            dot(MAIN_X + 108, 519, 6, MINT);
            text(MAIN_X + 130, 505, 26, true, 290, MINT, &pill_txt);

            let card_sz = 520;
            let qx = MAIN_X + MAIN_W - card_sz - 86;
            let qy = 226;
            rbox(qx, qy, card_sz, card_sz, 22, 0xffffff, 255);
            let step = (card_sz - 64) / (q.size() + 4);
            let draw_sz = step * q.size();
            let ox = qx + (card_sz - draw_sz) / 2;
            let oy = qy + (card_sz - draw_sz) / 2;
            for i in 0..q.size() {
                for j in 0..q.size() {
                    if q.get_module(i, j) {
                        box_at(ox + i * step, oy + j * step, step, step, 0x080d14);
                    }
                }
            }
            text_center(qx + card_sz / 2, qy + card_sz + 24, 24, false, DIM, "cloud.boosteroid.com");
        }
        text(MAIN_X + 76, 780, 20, false, 720, MUTED, "Oturum Boosteroid'de kalır. Crownsoid şifrene erişmez.");
    }

    fn draw_footer(&self, hints: &[(&str, &str)]) {
        box_at(MAIN_X, FOOTER_Y - 18, MAIN_W, 1, DIVIDER);
        let mut hx = MAIN_X;
        for (cap, lbl) in hints {
            hx = key_hint(hx, FOOTER_Y + 6, cap, lbl);
        }
        text_right(MAIN_X + MAIN_W, FOOTER_Y + 13, 19, false, MUTED, "v01.28");
    }

    fn draw(&self) {
        if self.playing {
            if !self.has_frame {
                box_at(0, 0, 1920, 1080, BG);
                unsafe { crown_logo(90, 74, 48, MINT); }
                text(152, 82, 36, true, 500, FG, "Crownsoid");
                dot(336, 108, 5, MINT);

                let cw = 1040;
                let cx = (1920 - cw) / 2;
                let cy = 360;
                rbox(cx, cy, cw, 310, 22, CARD, 255);
                rborder(cx, cy, cw, 310, 22, BORDER, 255);

                let step = parse_step(&self.status);
                text_center(960, cy + 54, 22, true, MINT, if self.stream_ending { "OTURUM KAPATILIYOR" } else { "BOOSTEROID YEREL WEBRTC" });
                let msg = if self.status.is_empty() {
                    if self.stream_ending { "Oturum kapatılıyor…" } else { "Bağlanıyor…" }
                } else {
                    &self.status
                };
                text_center(960, cy + 112, 34, true, FG, msg);

                // Stepped 5-stage progress bar
                let bx = cx + 80;
                let bw = cw - 160;
                let seg_gap = 12;
                let seg_w = (bw - seg_gap * 4) / 5;
                for i in 0..5 {
                    let sx = bx + i * (seg_w + seg_gap);
                    rbox(sx, cy + 206, seg_w, 12, 6, if !self.stream_ending && (i as usize) < step { MINT } else { 0x1c2b3d }, 255);
                }
                text_center(960, cy + 244, 20, false, MUTED, if self.stream_ending { "Lütfen bekleyin, kapanış doğrulanıyor…" } else { "PS4 üzerinden doğrudan bağlanılıyor" });

                if !self.stream_ending {
                    key_hint(96, 988, "Daire", "İptal et");
                    key_hint(310, 988, "OPTIONS (basılı)", "Oturum Menüsü");
                }
                unsafe { present() }
                return;
            }
            if self.stream_kbd {
                play::blit_last_frame();
                rbox(0, 0, 1920, 1080, 0, 0x050a12, 145);
                self.draw_kbd("Sanal Klavye", &self.stream_kbd_text);
                unsafe { present() }
                return;
            }
            if self.stream_menu {
                play::blit_last_frame();
                rbox(0, 0, 1920, 1080, 0, 0x050a12, 145);
                rbox(560, 118, 800, 822, 22, 0x0e1622, 248);
                rborder(560, 118, 800, 822, 22, BORDER, 255);
                if self.stream_confirm_end {
                    text_center(960, 290, 40, true, FG, "Oturumu sonlandır?");
                    text_center(960, 360, 24, false, DIM, "Kaydedilmemiş ilerleme kaybolabilir.");
                    rbox(660, 450, 600, 72, 14, DANGER_BG, 255);
                    rborder(660, 450, 600, 72, 14, DANGER_FG, 220);
                    text_center(960, 473, 28, true, DANGER_FG, "Çarpı   Onayla (Kapat)");
                    rbox(660, 544, 600, 72, 14, CARD_HI, 255);
                    rborder(660, 544, 600, 72, 14, BORDER, 255);
                    text_center(960, 567, 28, false, FG, "Daire   Vazgeç");
                } else {
                    let mode_label = if self.stream_mode == 1 { "Kontrol: Gamepad" } else { "Kontrol: Fare Modu" };
                    let hud_label = format!("Performans göstergesi: {}", hud_name(self.session.hud));
                    let items = ["Oyuna dön", mode_label, "Sanal klavye", &hud_label, "Oyuna Esc gönder", "Yayından ayrıl", "Oturumu sonlandır"];
                    text(608, 152, 36, true, 420, FG, "Oturum Menüsü");
                    let badge = if self.stream_mode == 2 { "FARE MODU" } else { "GAMEPAD" };
                    rbox(1148, 156, 164, 34, 10, MINT_BG, 255);
                    rborder(1148, 156, 164, 34, 10, MINT, 200);
                    text_center(1230, 162, 17, true, MINT, badge);
                    if !self.stream_game_title.is_empty() {
                        text(608, 200, 21, false, 700, DIM, &self.stream_game_title);
                    }
                    box_at(608, 238, 704, 1, DIVIDER);
                    for (i, label) in items.iter().enumerate() {
                        let y = 262 + i as i32 * 76;
                        let sel = i == self.stream_menu_idx;
                        let is_end = i == 6;
                        let fill = if sel {
                            if is_end { DANGER_BG } else { MINT }
                        } else {
                            CARD_HI
                        };
                        rbox(608, y, 704, 62, 12, fill, 255);
                        if !sel { rborder(608, y, 704, 62, 12, if is_end { DANGER_FG } else { BORDER }, 160); }
                        let col = if sel {
                            if is_end { DANGER_FG } else { DARK_INK }
                        } else if is_end {
                            DANGER_FG
                        } else {
                            FG
                        };
                        text(638, y + 17, 25, sel, 644, col, label);
                    }
                    text_center(960, 818, 20, false, DIM, "Çarpı: Seç   •   Daire: Oyuna dön");
                    text_center(960, 862, 16, false, MUTED, "OPTIONS basılı: Menü  •  OPTIONS+L1: Panel  •  L3+R3: Fare  •  OPTIONS+Üçgen: Klavye");
                }
                unsafe { present() }
            }
            return;
        }

        box_at(0, 0, 1920, 1080, BG);
        self.draw_sidebar();

        if let Some(code) = self.restore_error {
            rbox(MAIN_X, 240, MAIN_W, 380, 22, CARD, 255);
            rborder(MAIN_X, 240, MAIN_W, 380, 22, WARN, 200);
            text(MAIN_X + 64, 326, 46, true, 1300, FG, "Kayıtlı oturum okunamadı");
            text(MAIN_X + 64, 416, 28, false, 1300, WARN, &format!("PS4 kayıt hatası 0x{code:08X}. Mevcut kayıt değiştirilmedi."));
            self.draw_footer(&[("Çarpı", "Tekrar dene"), ("Üçgen", "Yeni giriş"), ("Daire", "Çıkış")]);
        } else if !self.connected() {
            self.draw_qr_login();
            self.draw_footer(&[("Üçgen", "Yeni kod"), ("Daire", "Çıkış")]);
        } else if self.tab == 3 {
            self.draw_settings();
            self.draw_footer(&[("Yukarı/Aşağı", "Seç"), ("Çarpı", "Değiştir"), ("L2/R2", "Alt sekme"), ("L1/R1", "Sekme"), ("Daire", "Geri")]);
        } else if self.tab == 4 {
            self.draw_account();
            let hints: &[(&str, &str)] = if self.confirm {
                &[("Çarpı", "Onayla"), ("Daire", "Vazgeç")]
            } else {
                &[("Çarpı", "Oturumu kapat"), ("Kare", "Profili yenile"), ("Üçgen", "Kaydı dene"), ("L1/R1", "Sekme"), ("Daire", "Geri")]
            };
            self.draw_footer(hints);
        } else if let Some(g) = &self.details {
            self.draw_details(g);
            self.draw_footer(&[("Çarpı", "Başlat / Devam et"), ("Üçgen", "Favori"), ("Daire", "Listeye dön")]);
        } else {
            self.draw_library_grid();
            if self.search_open {
                self.draw_kbd("Oyun Ara", &self.search);
                self.draw_footer(&[("Yön tuşları", "Gez"), ("Çarpı", "Seç"), ("Daire", "Kapat")]);
            } else if self.picker.is_some() {
                self.draw_picker_modal();
                self.draw_footer(&[("Yukarı/Aşağı", "Gez"), ("Çarpı", "Seç"), ("Daire", "Kapat")]);
            } else {
                self.draw_footer(&[("Çarpı", "Aç"), ("Kare", "Ara"), ("L3", "Sırala"), ("R3", "Filtre"), ("Üçgen", "Yenile")]);
            }
        }

        if !self.status.is_empty() && !self.search_open && self.picker.is_none() {
            text(MAIN_X, 928, 24, false, MAIN_W, WARN, &self.status);
        }
        if let Some(error) = &self.ice_error {
            rbox(0, 0, 1920, 1080, 0, 0x050a12, 185);
            rbox(290, 322, 1340, 436, 26, CARD, 255);
            rborder(290, 322, 1340, 436, 26, BORDER, 255);
            text_center(960, 377, 38, true, FG, "Yayın bağlantısı kurulamadı");
            for (i, line) in error.lines().take(3).enumerate() {
                text_center(960, 465 + i as i32 * 55, if i == 0 { 30 } else { 26 },
                    i == 0, if i == 0 { WARN } else { FG }, line);
            }
            text_center(960, 671, 24, true, MINT, "Çarpı veya Daire ile geri dön");
        }
        unsafe { present() }
    }
    fn draw_picker_modal(&self) {
        let Some(kind) = self.picker else { return };
        let items = self.picker_items(kind);
        let total = items.len();
        let visible = total.clamp(1, 7);
        let mw = 680;
        let mh = 116 + visible as i32 * 72 + 54;
        let mx = (1920 - mw) / 2;
        let my = (1080 - mh) / 2;
        rbox(0, 0, 1920, 1080, 0, 0x04070d, 175);
        rbox(mx, my, mw, mh, 20, CARD, 255);
        rborder(mx, my, mw, mh, 20, MINT, 235);
        let title = if kind == 0 {
            String::from("Sıralama seç")
        } else if !self.store_filters.is_empty() {
            format!("Mağaza filtresi ({} seçili)", self.store_filters.len())
        } else {
            String::from("Mağaza filtresi")
        };
        text(mx + 34, my + 30, 34, true, 520, FG, &title);
        let scroll = if self.picker_idx >= visible { self.picker_idx + 1 - visible } else { 0 };
        if total > visible {
            let range = format!("{}-{} / {}", scroll + 1, (scroll + visible).min(total), total);
            text(mx + mw - 180, my + 38, 22, false, 150, MUTED, &range);
        }
        for (row, idx) in (scroll..(scroll + visible).min(total)).enumerate() {
            let (name, count, active) = &items[idx];
            let focused = idx == self.picker_idx;
            let ry = my + 102 + row as i32 * 72;
            let fill = if focused { CARD_HI } else if *active { MINT_BG } else { SIDEBAR };
            let stroke = if focused { MINT } else if *active { 0x1f5950 } else { BORDER };
            rbox(mx + 28, ry, mw - 56, 60, 14, fill, 255);
            rborder(mx + 28, ry, mw - 56, 60, 14, stroke, 255);
            let tx = if kind == 1 && idx > 0 {
                rbox(mx + 44, ry + 17, 26, 26, 6, if *active { MINT_BG } else { 0x0c131c }, 255);
                rborder(mx + 44, ry + 17, 26, 26, 6, if *active { MINT } else { 0x3b4f69 }, 255);
                if *active {
                    dot(mx + 57, ry + 30, 6, MINT);
                }
                mx + 84
            } else if *active {
                dot(mx + 54, ry + 30, 7, MINT);
                mx + 76
            } else {
                mx + 52
            };
            let color = if *active || focused { MINT } else { FG };
            text(tx, ry + 15, 26, *active || focused, mw - 210, color, name);
            if kind == 1 {
                let badge = format!("{count}");
                let bw = (text_px(21, true, &badge) + 28).max(58);
                let bx = mx + mw - 44 - bw;
                rbox(bx, ry + 13, bw, 34, 8, if focused || *active { MINT_BG } else { 0x182435 }, 255);
                rborder(bx, ry + 13, bw, 34, 8, if focused || *active { MINT } else { BORDER }, 180);
                text_center(bx + bw / 2, ry + 18, 21, true, if focused || *active { MINT } else { DIM }, &badge);
            }
        }
        let hint = if kind == 1 {
            "Yukarı/Aşağı Gez   •   Çarpı Seç/Kaldır   •   Üçgen Temizle   •   Daire Uygula"
        } else {
            "Yukarı/Aşağı Gez   •   Çarpı Seç   •   Daire Kapat"
        };
        text_center(mx + mw / 2, my + mh - 42, 19, false, MUTED, hint);
    }
}

#[no_mangle]
pub extern "C" fn crown_main() -> i32 {
    let regular = include_bytes!("../assets/font.ttf");
    let bold = include_bytes!("../assets/bold.ttf");
    if unsafe { init_fonts(regular.as_ptr(), bold.as_ptr()) } == 0 { return 4; }
    let mut app = State::default();
    match restore() {
        Ok(Some(s)) => app.use_saved(s),
        Ok(None) => {
            unsafe { ui_set_stick_nav(app.session.ui_stick as i32); }
            play::set_input_opts(app.session.deadzone, app.session.rumble);
            app.pair();
        }
        Err(code) => {
            unsafe { ui_set_stick_nav(app.session.ui_stick as i32); }
            play::set_input_opts(app.session.deadzone, app.session.rumble);
            app.restore_error = Some(code);
            app.redraw = true;
        }
    }
    let mut previous = 0;
    loop {
        let k = unsafe { event() };
        if k >= 0 && !app.key(k) { break; }
        app.update();
        let second = now() / 1000;
        if app.redraw || (!app.playing && app.qr.is_some() && previous != second) {
            app.draw();
            previous = second;
            app.redraw = false;
        }
        unsafe { pause_ms(if app.playing && app.has_frame { 4 } else { 12 }); }
    }
    0
}
