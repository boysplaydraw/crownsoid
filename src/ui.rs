use super::*;
pub struct Theme {
    pub regular: Font,
    pub bold: Font,
    pub art: Texture,
}
const EDGE: u32 = 0x1b2636;
const SIDE: u32 = 0x0c131c;
const BORDER: u32 = 0x223044;
const CARD_HI: u32 = 0x172436;
const SUB: u32 = 0xb8c7dc;
const ACCENT_BG: u32 = 0x12332e;
const MUTED: u32 = 0x647892;
const DANGER_BG: u32 = 0x381a1e;
const DANGER_FG: u32 = 0xff9b93;
const FULL: usize = 8;
const EXIT: usize = 9;
const QR: usize = 10;
const LOCK: usize = 11;
const NEXT: usize = 12;
const REFRESH: usize = 13;
const PAD: usize = 14;
const BACK: usize = 15;
const EXTERNAL: usize = 16;

fn line(x: f32, y: f32, x2: f32, y2: f32, w: f32, c: u32) {
    unsafe { DrawLineEx(V(x, y), V(x2, y2), w, rgb(c)) }
}
fn surface(r: Rect, radius: f32, color: u32) {
    let min_side = r.2.min(r.3).max(1.);
    let round = (2. * radius / min_side).clamp(0., 1.);
    unsafe { DrawRectangleRounded(r, round, 10, rgb(color)) }
}
pub fn bordered(r: Rect, radius: f32, fill: u32, border: u32, stroke: f32) {
    surface(
        Rect(r.0 - stroke, r.1 - stroke, r.2 + 2. * stroke, r.3 + 2. * stroke),
        radius + stroke,
        border,
    );
    surface(r, radius, fill);
}
fn icon(kind: usize, x: f32, y: f32, c: u32) {
    let l = |a: f32, b: f32, d: f32, e: f32| line(x + a, y + b, x + d, y + e, 1.7, c);
    let path = |ps: &[(f32, f32)]| {
        for p in ps.windows(2) {
            l(p[0].0, p[0].1, p[1].0, p[1].1)
        }
    };
    let ring = |i: f32, j: f32, r: f32, s: f32, e: f32| unsafe {
        DrawRing(V(x + i, y + j), r - 1.7, r, s, e, 32, rgb(c))
    };
    let dot =
        |i: f32, j: f32, r: f32| unsafe { DrawCircle((x + i) as i32, (y + j) as i32, r, rgb(c)) };
    match kind {
        LIBRARY => {
            for (i, j) in [(2., 2.), (12., 2.), (2., 12.), (12., 12.)] {
                path(&[
                    (i, j - 0.7),
                    (i, j + 6.),
                    (i + 6., j + 6.),
                    (i + 6., j),
                    (i - 0.7, j),
                ])
            }
        }
        MY => {
            l(2., 3., 2., 18.);
            l(6., 3., 6., 18.);
            l(10., 5., 10., 18.);
            l(14., 3., 18., 18.)
        }
        INSTALL => {
            l(10., 1., 10., 13.);
            path(&[(5., 8.), (10., 13.), (15., 8.)]);
            path(&[(2., 13.), (2., 18.), (18., 18.), (18., 13.)])
        }
        SETTINGS => {
            for (i, j) in [(6., 5.), (14., 15.)] {
                l(1., j, i - 2., j);
                l(i + 2., j, 19., j);
                ring(i, j, 3.6, 0., 360.)
            }
        }
        ACCOUNT => {
            ring(10., 5., 4.5, 0., 360.);
            ring(10., 19., 8., 185., 355.)
        }
        FULL => {
            for (i, j, dx, dy) in [
                (2., 2., 1., 1.),
                (18., 2., -1., 1.),
                (18., 18., -1., -1.),
                (2., 18., 1., -1.),
            ] {
                path(&[(i, j + dy * 5.), (i, j), (i + dx * 5., j)])
            }
        }
        EXIT => {
            ring(10., 11., 8.5, -62., 242.);
            l(10., 0., 10., 10.)
        }
        QR => {
            for (i, j) in [(1., 1.), (12., 1.), (1., 12.)] {
                path(&[
                    (i, j - 0.8),
                    (i, j + 6.),
                    (i + 6., j + 6.),
                    (i + 6., j),
                    (i - 0.8, j),
                ]);
                dot(i + 3., j + 3., 1.)
            }
            l(12., 11., 12., 16.);
            l(16., 11., 16., 14.);
            l(15., 18., 19., 18.);
            l(19., 14., 19., 18.);
        }
        LOCK => {
            ring(10., 8., 5.2, 180., 360.);
            path(&[(3.8, 8.), (3.8, 18.), (16.2, 18.), (16.2, 8.), (3., 8.)]);
            dot(10., 13., 1.3)
        }
        EXTERNAL => {
            path(&[(9., 4.), (2., 4.), (2., 18.), (16., 18.), (16., 11.)]);
            path(&[(11., 2.), (18., 2.), (18., 9.)]);
            l(18., 2., 8., 12.);
        }
        NEXT => path(&[(7., 5.), (12., 10.), (7., 15.)]),
        BACK => path(&[(13., 5.), (8., 10.), (13., 15.)]),
        REFRESH => {
            ring(10., 10., 8., -30., 288.);
            path(&[(13., 6.), (18., 6.), (18., 1.)])
        }
        PAD => {
            path(&[
                (1., 16.),
                (3., 4.),
                (17., 4.),
                (19., 16.),
                (15., 16.),
                (12., 13.),
                (8., 13.),
                (5., 16.),
                (1., 16.),
            ]);
            l(4., 9., 9., 9.);
            l(6.5, 6.5, 6.5, 11.5);
            dot(14., 8., 1.);
            dot(16., 10., 1.)
        }
        _ => (),
    }
}
fn brand(t: &Theme) {
    unsafe {
        for (a, b, c) in [
            (V(29., 34.), V(33., 53.), V(47., 47.)),
            (V(47., 30.), V(33., 53.), V(61., 53.)),
            (V(65., 34.), V(47., 47.), V(61., 53.)),
        ] {
            DrawTriangle(a, b, c, rgb(MINT))
        }
    }
    surface(Rect(34., 56., 26., 3.), 1.5, MINT);
    label(t.bold, "Crownsoid", 76., 28., 27., WHITE);
    let dot_x = 76. + width(t.bold, "Crownsoid", 27.) + 6.;
    unsafe { DrawCircle(dot_x as i32, 48, 3.2, rgb(MINT)) }
}
fn small(f: Font, s: &str, x: f32, y: f32) {
    label(f, s, x, y, 14., MUTED)
}
fn footer(a: &App, t: &Theme) {
    line(274., 620., 1082., 620., 1., EDGE);
    let mut x = 285.;
    if a.gamepad {
        icon(PAD, x, 649., MINT);
        x += 34.;
    }
    let keys = control_hint(a.gamepad);
    for (key, hint) in keys.into_iter().zip(["Gez", "Seç", "Geri"]) {
        let w = width(t.bold, key, 15.) + 18.;
        bordered(Rect(x, 646., w, 26.), 6., 0x141d2a, BORDER, 1.);
        label(t.bold, key, x + 9., 650., 15., SUB);
        label(t.regular, hint, x + w + 9., 649., 16., DIM);
        x += w + width(t.regular, hint, 16.) + 37.;
    }
    if a.page == SETTINGS {
        let hint = if a.gamepad {
            "Sol / sağ   Mbps ayarla"
        } else {
            "F3   Performans göstergesi"
        };
        label(
            t.regular,
            hint,
            994. - width(t.regular, hint, 16.),
            649.,
            16.,
            DIM,
        );
    }
    small(t.regular, &format!("v{VERSION}"), 1024., 650.);
}
fn nav(a: &App, t: &Theme, b: &[Button]) {
    unsafe { DrawRectangle(0, 0, 236, 700, rgb(SIDE)) }
    line(235., 0., 235., 700., 1., EDGE);
    brand(t);
    small(t.bold, "BOOSTEROID", 33., 83.);
    line(31., 471., 205., 471., 1., EDGE);
    line(31., 612., 205., 612., 1., EDGE);
    for (i, Button(r, s, action, on)) in b.iter().enumerate() {
        let utility = matches!(action, Action::Full | Action::Quit);
        let update_pill = matches!(action, Action::OpenUpdateTab);
        if i >= TABS.len() && !utility && !update_pill {
            continue;
        }
        let focus = a.focus == i;
        if update_pill {
            bordered(
                *r,
                10.,
                if focus { 0x1b4b44 } else { ACCENT_BG },
                MINT,
                if focus { 2. } else { 1.2 },
            );
            label(
                t.bold,
                &fit(t.bold, s, 14.5, r.2 - 20.),
                r.0 + 12.,
                r.1 + (r.3 - 15.) / 2.,
                14.5,
                MINT,
            );
            continue;
        }
        if *on {
            bordered(
                *r,
                10.,
                ACCENT_BG,
                if focus { MINT } else { 0x1f5950 },
                if focus { 1.5 } else { 1. },
            );
            surface(Rect(r.0, r.1 + 11., 3., 20.), 1.5, MINT);
        } else if focus {
            bordered(*r, 10., CARD_HI, MINT, 1.5);
        }
        let c = if *on {
            MINT
        } else if focus {
            WHITE
        } else if utility {
            DIM
        } else {
            SUB
        };
        let code = match action {
            Action::Full => FULL,
            Action::Quit => EXIT,
            _ => i,
        };
        let x = r.0 + if utility { 7. } else { 16. };
        icon(code, x, r.1 + r.3 / 2. - 10., c);
        let size = if utility { 15. } else { 19. };
        label(
            if *on { t.bold } else { t.regular },
            s,
            x + if utility { 28. } else { 35. },
            r.1 + (r.3 - size) / 2. - 1.,
            size,
            c,
        );
    }
}
fn heading(a: &App, t: &Theme) {
    let desc = match a.page {
        LIBRARY => "Boosteroid oyun kataloğu",
        MY => "Hesabına eklediğin oyunlar",
        INSTALL => "Install & Play",
        SETTINGS => "Yayın, arayüz, hata bildirimi ve otomatik güncelleme tercihleri.",
        _ => "",
    };
    label(t.bold, TABS[a.page], 292., 43., 38., WHITE);
    if !(a.page <= INSTALL && a.account.connected()) {
        label(t.regular, desc, 293., 96., 17., DIM);
    }
}
fn hero(a: &App, t: &Theme) {
    let auth = a.page == ACCOUNT;
    let connected = auth && a.account.connected();
    let scanning = auth && a.account.qr.is_some();
    let (top, first, second, body) = match a.page {
        ACCOUNT if scanning && a.account.browser_status() == Some(true) => (
            "BOOSTEROID",
            "Girişi onayla",
            "",
            "Tarayıcıda girişini tamamlayıp buraya dön.",
        ),
        ACCOUNT if scanning => (
            "BOOSTEROID",
            "QR kodunu tara",
            "",
            "Telefonunda giriş isteğini onayla.",
        ),
        ACCOUNT if connected => (
            "BOOSTEROID",
            "Hesabın bağlı",
            "",
            "Oyunlarını My Library’de görebilirsin.",
        ),
        ACCOUNT => (
            "HESAP",
            "Boosteroid’e",
            "giriş yap",
            "Oyunlarını bu cihazla eşitle.",
        ),
        MY => (
            "MY LIBRARY",
            "Oyunlarını",
            "eşitle",
            "Kütüphaneni görmek için giriş yap.",
        ),
        INSTALL => (
            "INSTALL",
            "Install & Play",
            "",
            "Oyun listesini görmek için giriş yap.",
        ),
        LIBRARY => (
            "LIBRARY",
            "Oyunları keşfet",
            "",
            "Kataloğu görmek için giriş yap.",
        ),
        _ => unreachable!(),
    };
    if let Some(q) = a.account.qr.as_ref().filter(|_| scanning) {
        let n = q.size();
        let k = 316 / (n + 8);
        let sz = k * (n + 8);
        let x = 889 - sz / 2;
        let y = 315 - sz / 2;
        bordered(
            Rect(
                (x - 6) as f32,
                (y - 6) as f32,
                (sz + 12) as f32,
                (sz + 12) as f32,
            ),
            16.,
            0xffffff,
            BORDER,
            2.,
        );
        for i in 0..n {
            for j in 0..n {
                if q.get_module(i, j) {
                    unsafe { DrawRectangle(x + (i + 4) * k, y + (j + 4) * k, k, k, rgb(0)) }
                }
            }
        }
        label(
            t.regular,
            "cloud.boosteroid.com",
            889. - width(t.regular, "cloud.boosteroid.com", 17.) / 2.,
            503.,
            17.,
            DIM,
        );
    } else if connected {
        draw_profile_card(a, t);
    } else {
        art::draw(t.art)
    }
    let y = if second.is_empty() { 239. } else { 188. };
    line(311., y - 24., 334., y - 24., 2., MINT);
    label(t.bold, top, 346., y - 33., 15., MINT);
    let title_max = if connected { 262. } else { 370. };
    let title_size = (title_max / width(t.bold, first, 54.)).min(1.) * 54.;
    label(t.bold, first, 308., y, title_size, WHITE);
    if !second.is_empty() {
        label(t.bold, second, 308., y + 55., 54., WHITE)
    }
    if connected {
        let mut words = body.split_whitespace().peekable();
        for i in 0..2 {
            let mut line_txt = String::new();
            while let Some(&word) = words.peek() {
                let prev = line_txt.len();
                if prev > 0 {
                    line_txt.push(' ');
                }
                line_txt.push_str(word);
                if width(t.regular, &line_txt, 18.) > 262. && prev > 0 {
                    line_txt.truncate(prev);
                    break;
                }
                words.next();
            }
            if !line_txt.is_empty() {
                label(t.regular, &line_txt, 311., 314. + i as f32 * 24., 18., SUB);
            }
        }
    } else {
        label(t.regular, body, 311., 322., 20., SUB);
    }
    let hint_y = if connected { 529. } else { 523. };
    if scanning {
        let s = a.account.remaining().unwrap_or(0);
        label(
            t.bold,
            &format!("Onay bekleniyor    {:02}:{:02}", s / 60, s % 60),
            311.,
            hint_y,
            18.,
            MINT,
        );
        let note = match a.account.browser_status() {
            Some(false) => ("Tarayıcı açılamadı. QR kodunu kullanabilirsin.", 0xffbd88),
            Some(true) => ("Şifreni yalnızca cloud.boosteroid.com üzerinde gir.", DIM),
            None => ("QR kodunu kimseyle paylaşma.", DIM),
        };
        label(t.regular, note.0, 311., hint_y + 33., 17., note.1);
    } else if auth {
        let hint = if connected {
            "Oturum bu cihazda kayıtlı."
        } else {
            "Bu cihazda oturumun açık kalır."
        };
        if a.account.storage_error.is_none() {
            icon(LOCK, 310., hint_y, DIM);
            label(t.regular, hint, 338., hint_y, 16., DIM);
        }
        if let Some(e) = a.account.error {
            label(t.regular, e, 310., 558., 16., 0xffbd88);
            if let Some(d) = &a.account.diagnostic {
                label(t.regular, d, 310., 581., 15., DIM)
            }
        }
    }
}
fn draw_profile_card(a: &App, t: &Theme) {
    let p = &a.account.profile;
    let card = Rect(594., 158., 484., 356.);
    bordered(card, 16., CARD, BORDER, 1.2);

    // Avatar badge with initials
    let display = if !p.display_name.is_empty() {
        p.display_name.as_str()
    } else if !p.email.is_empty() {
        p.email.split('@').next().unwrap_or("Boosteroid")
    } else {
        "Boosteroid Hesabı"
    };
    let initials: String = display
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    let av = if initials.is_empty() { "BH" } else { &initials };
    let cx = card.0 + 54.;
    let cy = card.1 + 56.;
    let av_rect = Rect(cx - 28., cy - 28., 56., 56.);
    let has_avatar = !p.avatar_url.is_empty() && {
        surface(Rect(cx - 30., cy - 30., 60., 60.), 8., 0x1f5950);
        crate::covers::draw(&p.avatar_url, av_rect)
    };
    if !has_avatar {
        unsafe {
            DrawCircle(cx as i32, cy as i32, 30., rgb(ACCENT_BG));
            DrawRing(V(cx, cy), 28., 30., 0., 360., 32, rgb(0x1f5950));
        }
        label(
            t.bold,
            av,
            cx - width(t.bold, av, 22.) / 2.,
            cy - 11.,
            22.,
            MINT,
        );
    }

    label(
        t.bold,
        &fit(t.bold, display, 22., 358.),
        card.0 + 98.,
        card.1 + 31.,
        22.,
        WHITE,
    );
    let sub_line = if !p.email.is_empty() {
        p.email.as_str()
    } else if a.account.profile_loading {
        "Profil bilgileri alınıyor..."
    } else {
        "Boosteroid oturumu aktif"
    };
    label(
        t.regular,
        &fit(t.regular, sub_line, 15.5, 358.),
        card.0 + 98.,
        card.1 + 61.,
        15.5,
        DIM,
    );

    line(card.0 + 26., card.1 + 116., card.0 + card.2 - 26., card.1 + 116., 1., EDGE);

    label(t.bold, "ABONELİK DURUMU", card.0 + 28., card.1 + 154., 13., MINT);

    let (badge_text, badge_fg, badge_bg, badge_border) = if a.account.profile_loading {
        ("Kontrol ediliyor...", DIM, 0x182435, BORDER)
    } else {
        match p.subscription_active {
            Some(true) => {
                let s = if p.subscription_status.is_empty() {
                    "Aktif"
                } else {
                    p.subscription_status.as_str()
                };
                (s, MINT, ACCENT_BG, 0x1f5950)
            }
            Some(false) => {
                let s = if p.subscription_status.is_empty() {
                    "Abonelik Yok"
                } else {
                    p.subscription_status.as_str()
                };
                (s, DANGER_FG, DANGER_BG, 0x5c2429)
            }
            None => ("Bilgi alınamadı", 0xffce6c, 0x2a2417, 0x544524),
        }
    };
    let bw = width(t.bold, badge_text, 15.5) + 34.;
    let by = card.1 + 184.;
    bordered(Rect(card.0 + 28., by, bw, 34.), 8., badge_bg, badge_border, 1.2);
    unsafe { DrawCircle((card.0 + 44.) as i32, (by + 17.) as i32, 4., rgb(badge_fg)) }
    label(t.bold, badge_text, card.0 + 55., by + 8., 15.5, badge_fg);

    let plan_val = if !p.subscription_plan.is_empty() {
        p.subscription_plan.as_str()
    } else if p.subscription_active == Some(true) {
        "Boosteroid"
    } else if p.subscription_active == Some(false) {
        "Ücretsiz / Pasif"
    } else if a.account.profile_loading {
        "Yükleniyor..."
    } else {
        "—"
    };
    label(t.regular, "Plan", card.0 + 28., card.1 + 240., 14.5, MUTED);
    label(
        t.bold,
        &fit(t.bold, plan_val, 16.5, 290.),
        card.0 + 168.,
        card.1 + 239.,
        16.5,
        WHITE,
    );

    let until_val = if !p.subscription_until.is_empty() {
        p.subscription_until.as_str()
    } else {
        "—"
    };
    label(t.regular, "Bitiş / Yenileme", card.0 + 28., card.1 + 276., 14.5, MUTED);
    label(
        t.bold,
        &fit(t.bold, until_val, 16.5, 290.),
        card.0 + 168.,
        card.1 + 275.,
        16.5,
        if p.subscription_until.is_empty() { DIM } else { SUB },
    );

    label(
        t.regular,
        "Veriler cloud.boosteroid.com hesabından alınır.",
        card.0 + 28.,
        card.1 + 318.,
        13.,
        MUTED,
    );
}
fn draw_switch(t: &Theme, r: Rect, label_text: &str, enabled: bool) {
    let Rect(x, y, w, h) = r;
    label(t.bold, label_text, x + 23., y + (h - 20.) / 2., 19., WHITE);
    let status = if enabled { "Açık" } else { "Kapalı" };
    label(
        t.regular,
        status,
        x + w - 90. - width(t.regular, status, 17.),
        y + (h - 17.) / 2.,
        17.,
        SUB,
    );
    let sx = x + w - 70.;
    let sy = y + (h - 24.) / 2.;
    surface(
        Rect(sx, sy, 46., 24.),
        12.,
        if enabled { MINT } else { 0x445064 },
    );
    unsafe {
        DrawCircle(
            (sx + if enabled { 34. } else { 12. }) as i32,
            (sy + 12.) as i32,
            9.,
            rgb(if enabled { BG } else { WHITE }),
        )
    }
}
fn action_button(a: &App, t: &Theme, index: usize, button: &Button) {
    let Button(r, s, act, on) = button;
    let Rect(x, y, w, h) = *r;
    let focus = index == a.focus;
    let primary = matches!(
        act,
        Action::SignIn | Action::Page(MY) | Action::ReportBug | Action::InstallUpdate | Action::Play
    ) || matches!(act, Action::Login) && *on;
    let destructive = matches!(act, Action::ResetSettings)
        || matches!(act, Action::Login) && a.account.connected();
    let color = if primary {
        0x081420
    } else if destructive {
        DANGER_FG
    } else if *on {
        MINT
    } else {
        WHITE
    };
    let fill = if primary {
        if focus {
            0x89f6da
        } else {
            MINT
        }
    } else if destructive {
        if focus {
            0x4b2228
        } else {
            DANGER_BG
        }
    } else if *on {
        ACCENT_BG
    } else if focus {
        CARD_HI
    } else {
        CARD
    };
    let border = if primary {
        if focus {
            0x2d8a7b
        } else {
            MINT
        }
    } else if destructive {
        if focus {
            DANGER_FG
        } else {
            0x5c2a30
        }
    } else if *on || focus {
        MINT
    } else {
        BORDER
    };
    let stroke = if focus {
        if primary { 2. } else { 1.8 }
    } else {
        1.
    };
    bordered(*r, 10., fill, border, stroke);
    if matches!(act, Action::Bitrate) {
        label(t.bold, s, x + 23., y + 13., 20., WHITE);
        let value = format!("{} Mbps", a.bitrate.0);
        label(
            t.bold,
            &value,
            x + w - 23. - width(t.bold, &value, 20.),
            y + 13.,
            20.,
            MINT,
        );
        let pos = a.bitrate.x();
        let cy = y + 44.;
        surface(
            Rect(TRACK_LEFT, cy - 2., TRACK_RIGHT - TRACK_LEFT, 4.),
            2.,
            BORDER,
        );
        if pos > TRACK_LEFT {
            surface(Rect(TRACK_LEFT, cy - 2., pos - TRACK_LEFT, 4.), 2., MINT);
        }
        unsafe {
            DrawCircle(pos.round() as i32, cy as i32, 12., rgb(0x1b4b44));
            DrawCircle(pos.round() as i32, cy as i32, 8., rgb(MINT));
        }
        small(t.regular, &MIN_MBPS.to_string(), TRACK_LEFT - 3., y + 53.);
        small(t.regular, &MAX_MBPS.to_string(), TRACK_RIGHT - 20., y + 53.);
        return;
    }
    if matches!(act, Action::Overlay) {
        draw_switch(t, *r, s, a.perf.enabled);
        return;
    }
    if matches!(act, Action::Hdr) {
        draw_switch(t, *r, s, a.hdr);
        return;
    }
    if matches!(act, Action::AutoUpdate) {
        draw_switch(t, *r, s, a.auto_update);
        return;
    }
    if matches!(act, Action::CompactCards) {
        draw_switch(t, *r, s, a.compact_cards);
        return;
    }
    if let Action::Opt(i) = *act {
        label(t.bold, s, x + 23., y + (h - 19.) / 2., 19., WHITE);
        let value = OPTIONS[i][a.prefs[i]];
        label(
            t.regular,
            value,
            x + w - 58. - width(t.regular, value, 17.5),
            y + (h - 17.5) / 2.,
            17.5,
            SUB,
        );
        icon(NEXT, x + w - 36., y + (h - 20.) / 2., DIM);
        return;
    }
    let sym = match act {
        Action::Login if *on => Some(QR),
        Action::BrowserLogin => Some(EXTERNAL),
        Action::SignIn => Some(QR),
        Action::Page(MY) => Some(MY),
        Action::Refresh | Action::CheckUpdate | Action::SpeedTest => Some(REFRESH),
        Action::Scroll(i) => Some(if *i < 0 { BACK } else { NEXT }),
        _ => None,
    };
    let font = if primary || *on { t.bold } else { t.regular };
    let extra = if sym.is_some() { 31. } else { 0. };
    let original = if h > 48. { 18. } else if h >= 38. { 16. } else { 15.5 };
    let size = original * ((w - 22. - extra) / width(font, s, original).max(1.)).min(1.);
    let mut tx = x + (w - width(font, s, size) - extra) / 2.;
    if let Some(code) = sym {
        icon(code, tx, y + h / 2. - 10., color);
        tx += 31.;
    }
    label(font, s, tx, y + (h - size) / 2. - 1., size, color);
}
fn draw_settings_panels(a: &App, t: &Theme) {
    match a.settings_tab {
        0 => {
            bordered(Rect(292., 224., 776., 44.), 10., CARD, BORDER, 1.);
            label(t.bold, "Kare hızı", 315., 236., 18.5, WHITE);
            bordered(Rect(292., 324., 776., 44.), 10., CARD, BORDER, 1.);
            label(t.bold, "Görüntü ölçekleme", 315., 336., 18.5, WHITE);
            bordered(Rect(584., 374., 484., 44.), 10., CARD, BORDER, 1.);
            label(t.bold, "Klavye dili", 604., 386., 18.5, WHITE);
            bordered(Rect(292., 502., 776., 64.), 12., CARD, BORDER, 1.);
            label(t.bold, "Boosteroid Sunucu MS Testi", 314., 510., 16., WHITE);
            let sum_color = match a.speedtest.state {
                speedtest::SpeedState::Done(_) => MINT,
                speedtest::SpeedState::Error(_) => 0xffbd88,
                _ => SUB,
            };
            label(
                t.regular,
                &fit(t.regular, &a.speedtest.summary_line(), 14.5, 530.),
                314.,
                530.,
                14.5,
                sum_color,
            );
            label(
                t.regular,
                &fit(t.regular, &a.speedtest.detail_line(), 12.5, 530.),
                314.,
                547.,
                12.5,
                MUTED,
            );
        }
        1 => {
            bordered(Rect(292., 222., 776., 40.), 10., CARD, BORDER, 1.);
            label(t.bold, "Gösterge konumu", 315., 232., 18., WHITE);
            bordered(Rect(292., 268., 776., 40.), 10., CARD, BORDER, 1.);
            label(t.bold, "Gösterge boyutu", 315., 278., 18., WHITE);
            bordered(Rect(292., 314., 776., 40.), 10., CARD, BORDER, 1.);
            label(t.bold, "Gösterge stili", 315., 324., 18., WHITE);
            bordered(Rect(292., 360., 776., 40.), 10., CARD, BORDER, 1.);
            label(t.bold, "Analog ölü bölge", 315., 370., 18., WHITE);
        }
        2 => {
            bordered(Rect(292., 176., 776., 84.), 12., CARD, BORDER, 1.);
            label(t.bold, "Hata bildirimi", 314., 190., 19., WHITE);
            label(
                t.regular,
                "Aşağıdaki cihaz ve yayın bilgilerini GitHub üzerinden paylaşabilirsin.",
                314.,
                216.,
                16.,
                SUB,
            );
            label(
                t.regular,
                "Hesap bilgilerin, şifren ve oturum anahtarların dahil edilmez.",
                314.,
                236.,
                15.,
                MUTED,
            );
            bordered(Rect(292., 274., 776., 224.), 12., CARD, BORDER, 1.);
            label(t.bold, "Tanı bilgileri önizlemesi", 314., 288., 17., MINT);
            let report = a.diagnostic_report();
            let mut ry = 316.;
            for line_text in report.lines().take(9) {
                label(
                    t.regular,
                    &fit(t.regular, line_text, 15., 730.),
                    314.,
                    ry,
                    15.,
                    SUB,
                );
                ry += 20.;
            }
        }
        _ => {
            // Brand card
            bordered(Rect(292., 172., 776., 106.), 12., CARD, BORDER, 1.);
            unsafe {
                for (p1, p2, p3) in [
                    (V(316., 196.), V(320., 215.), V(334., 209.)),
                    (V(334., 192.), V(320., 215.), V(348., 215.)),
                    (V(352., 196.), V(334., 209.), V(348., 215.)),
                ] {
                    DrawTriangle(p1, p2, p3, rgb(MINT))
                }
            }
            surface(Rect(321., 218., 26., 3.), 1.5, MINT);
            label(t.bold, "Crownsoid", 364., 188., 26., WHITE);
            let vtext = format!("v{VERSION}");
            let vw = width(t.bold, &vtext, 14.) + 18.;
            bordered(Rect(500., 192., vw, 24.), 6., ACCENT_BG, 0x1f5950, 1.);
            label(t.bold, &vtext, 509., 197., 14., MINT);
            label(
                t.regular,
                "Boosteroid bulut oyun hizmeti için açık kaynaklı yerel masaüstü istemcisi.",
                314.,
                230.,
                16.,
                SUB,
            );
            label(
                t.regular,
                &format!(
                    "Sistem: {} ({})   •   Raylib 5.5   •   MIT Lisansı",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
                314.,
                253.,
                14.5,
                MUTED,
            );

            // Auto-update card
            bordered(Rect(292., 288., 776., 162.), 12., CARD, BORDER, 1.);
            label(t.bold, "Otomatik Güncelleme (GitHub)", 314., 304., 19., WHITE);
            let st_text = a.updater.status_text();
            let st_color = match a.updater.state {
                update::UpdateState::Available(_)
                | update::UpdateState::Downloading(_)
                | update::UpdateState::Installing(_)
                | update::UpdateState::RestartRequired(_) => MINT,
                update::UpdateState::Error(_) => 0xffbd88,
                _ => SUB,
            };
            unsafe { DrawCircle(320, 347, 4., rgb(st_color)) }
            label(
                t.regular,
                &fit(t.regular, &st_text, 16.5, 710.),
                332.,
                338.,
                16.5,
                st_color,
            );
            if let Some(info) = a.updater.available() {
                let detail = if info.asset_name.is_empty() {
                    format!("Sürüm sayfası: {}", info.html_url)
                } else {
                    format!(
                        "Dosya: {}  ({:.1} MB)",
                        info.asset_name,
                        info.size as f64 / (1024. * 1024.)
                    )
                };
                label(
                    t.regular,
                    &fit(t.regular, &detail, 14.5, 728.),
                    314.,
                    364.,
                    14.5,
                    MUTED,
                );
            } else {
                label(
                    t.regular,
                    "github.com/boysplaydraw/crownsoid/releases üzerinden yeni sürümler kontrol edilir.",
                    314.,
                    364.,
                    14.5,
                    MUTED,
                );
            }
            bordered(Rect(292., 512., 776., 96.), 10., CARD, BORDER, 1.);
            let fallback = [
                "• Linux ve macOS paketlerinde gömülü libdatachannel v0.25.0 ve minimal LGPL FFmpeg 7.1.1".to_owned(),
                "• Linux şifreli yerel oturum kasası yedeği ve tek tık AppImage yeniden başlatma".to_owned(),
                "• Gerçek Boosteroid abonelik planı ve bitiş/yenileme tarihi desteği".to_owned(),
            ];
            let (title, is_new, lines): (String, bool, &[String]) =
                if let Some(info) = a.updater.available().filter(|i| !i.notes.is_empty()) {
                    (
                        format!("Yeni sürümde değişenler ({})", info.tag),
                        true,
                        &info.notes,
                    )
                } else if let Some(entry) = a.updater.changelog.first() {
                    (
                        format!("Değişiklik Günlüğü ({})", entry.tag),
                        false,
                        &entry.lines,
                    )
                } else {
                    (format!("Değişiklik Günlüğü (v{VERSION})"), false, &fallback)
                };
            label(
                t.bold,
                &fit(t.bold, &title, 14.5, 740.),
                310.,
                520.,
                14.5,
                if is_new { MINT } else { WHITE },
            );
            for (i, line_txt) in lines.iter().take(3).enumerate() {
                label(
                    t.regular,
                    &fit(t.regular, line_txt, 13.5, 740.),
                    310.,
                    542. + i as f32 * 19.,
                    13.5,
                    SUB,
                );
            }
        }
    }
}
pub fn paint(a: &App, b: &[Button], t: &Theme) {
    nav(a, t, b);
    if a.page == ACCOUNT || (a.page <= INSTALL && !a.account.connected()) {
        hero(a, t)
    } else if a.account.details.is_some() {
        details(a, t)
    } else {
        heading(a, t);
        if a.page <= INSTALL {
            paint_library(a, t)
        }
    }
    if a.page == SETTINGS {
        draw_settings_panels(a, t);
    }
    for (i, button) in b.iter().enumerate().skip(CONTENT) {
        if !matches!(button.2, Action::Quit | Action::Info(_) | Action::OpenUpdateTab) {
            action_button(a, t, i, button)
        }
    }
    if a.page == ACCOUNT || (a.page <= INSTALL && !a.account.connected()) {
        if let Some(error) = a.account.storage_error {
            label(t.regular, &fit(t.regular, error, 15.5, 760.), 310., 528., 15.5, 0xffc986);
        }
        if !a.msg.is_empty() {
            label(t.regular, &fit(t.regular, &a.msg, 15.5, 760.), 310., 592., 15.5, MINT);
        }
    } else if a.account.details.is_some() {
        match (!a.msg.is_empty(), a.account.storage_error) {
            (true, Some(error)) => {
                label(t.regular, &fit(t.regular, &a.msg, 15., 786.), 292., 582., 15., MINT);
                label(t.regular, &fit(t.regular, error, 14.5, 786.), 292., 600., 14.5, 0xffc986);
            }
            (true, None) => {
                label(t.regular, &fit(t.regular, &a.msg, 15.5, 786.), 292., 588., 15.5, MINT);
            }
            (false, Some(error)) => {
                label(t.regular, &fit(t.regular, error, 15.5, 786.), 292., 588., 15.5, 0xffc986);
            }
            (false, None) => {}
        }
    } else if a.page == SETTINGS {
        if a.settings_tab == 3 {
            if !a.msg.is_empty() {
                let m = fit(t.regular, &a.msg, 15., 420.);
                label(t.regular, &m, 1068. - width(t.regular, &m, 15.), 96., 15., MINT);
            } else if let Some(error) = a.account.storage_error {
                let e = fit(t.regular, error, 14.5, 420.);
                label(t.regular, &e, 1068. - width(t.regular, &e, 14.5), 96., 14.5, 0xffc986);
            }
        } else {
            if !a.msg.is_empty() {
                label(t.regular, &fit(t.regular, &a.msg, 16., 776.), 292., 580., 16., MINT);
            }
            if let Some(error) = a.account.storage_error {
                label(t.regular, &fit(t.regular, error, 15., 776.), 292., 598., 15., 0xffc986);
            }
        }
    }
    footer(a, t);
    if a.perf.enabled {
        let frames = match a.perf.frame_ms {
            Some(ms) => format!("{:.0} FPS   •   {:.1} ms", 1000. / ms, ms),
            None => "Ölçülüyor...".into(),
        };
        let target = format!("Hedef {} Mbps", a.bitrate.0);
        let w = width(t.regular, &frames, 15.5) + width(t.bold, &target, 15.5) + 132.;
        let h = 32.;
        let x = match a.hud_pos {
            0 | 2 => 252.,
            _ => 1078. - w,
        };
        let y = match a.hud_pos {
            2 | 3 => 578.,
            _ => 10.,
        };
        bordered(Rect(x, y, w, h), 8., 0x0f1824, BORDER, 1.);
        unsafe { DrawCircle((x + 15.) as i32, (y + h / 2.) as i32, 3.4, rgb(MINT)) }
        label(t.bold, "Arayüz", x + 25., y + 7., 15.5, MINT);
        label(t.regular, &frames, x + 88., y + 7., 15.5, WHITE);
        let right = x + w - 14. - width(t.bold, &target, 15.5);
        line(right - 14., y + 8., right - 14., y + h - 8., 1., BORDER);
        label(t.bold, &target, right, y + 7., 15.5, SUB);
    }
    if a.picker.is_some() {
        draw_picker_modal(a, t);
    }
}
fn draw_picker_modal(a: &App, t: &Theme) {
    let Some(kind) = a.picker else { return };
    let items = a.picker_items(kind);
    let total = items.len();
    let is_filter = kind == crate::Picker::Filter;
    let (r, visible) = crate::picker_rect(total, is_filter);
    unsafe { DrawRectangle(0, 0, 1120, 700, 0xaa04070d) }
    bordered(r, 14., CARD, MINT, 1.8);
    let title = match kind {
        crate::Picker::Sort => "Sıralama seç".to_owned(),
        crate::Picker::Filter if !a.store_filters.is_empty() => {
            format!("Mağaza filtresi ({} seçili)", a.store_filters.len())
        }
        crate::Picker::Filter => "Mağaza filtresi".to_owned(),
    };
    label(t.bold, &title, r.0 + 22., r.1 + 19., 21., WHITE);
    if total > visible {
        let range = format!(
            "{}–{} / {}",
            a.picker_scroll + 1,
            (a.picker_scroll + visible).min(total),
            total
        );
        label(
            t.regular,
            &range,
            r.0 + r.2 - 22. - width(t.regular, &range, 14.),
            r.1 + 24.,
            14.,
            MUTED,
        );
    }
    for (row, idx) in (a.picker_scroll..(a.picker_scroll + visible).min(total)).enumerate() {
        let (name, count, active) = &items[idx];
        let focused = idx == a.picker_idx;
        let rr = Rect(r.0 + 18., r.1 + 64. + row as f32 * 50., r.2 - 36., 44.);
        bordered(
            rr,
            10.,
            if focused {
                CARD_HI
            } else if *active {
                ACCENT_BG
            } else {
                0x0c131c
            },
            if focused {
                MINT
            } else if *active {
                0x1f5950
            } else {
                BORDER
            },
            if focused { 1.8 } else { 1. },
        );
        let mark_inset = if is_filter && idx > 0 {
            let cb = Rect(rr.0 + 12., rr.1 + 12., 20., 20.);
            bordered(
                cb,
                5.,
                if *active { ACCENT_BG } else { 0x0c131c },
                if *active { MINT } else { 0x3b4f69 },
                1.4,
            );
            if *active {
                label(t.bold, "✓", cb.0 + 3., cb.1 + 1., 15., MINT);
            }
            42.
        } else if *active {
            label(t.bold, "✓", rr.0 + 14., rr.1 + 12., 18., MINT);
            36.
        } else {
            16.
        };
        let badge_w = if count.is_empty() {
            0.
        } else {
            width(t.bold, count, 13.) + 18.
        };
        label(
            if *active || focused { t.bold } else { t.regular },
            &fit(t.regular, name, 17., rr.2 - mark_inset - badge_w - 22.),
            rr.0 + mark_inset,
            rr.1 + 12.,
            17.,
            if *active || focused { MINT } else { WHITE },
        );
        if !count.is_empty() {
            let bx = rr.0 + rr.2 - badge_w - 12.;
            bordered(
                Rect(bx, rr.1 + 10., badge_w, 24.),
                6.,
                if focused || *active { ACCENT_BG } else { 0x182435 },
                if focused || *active { 0x1f5950 } else { BORDER },
                1.,
            );
            label(
                t.bold,
                count,
                bx + 9.,
                rr.1 + 15.,
                13.,
                if focused || *active { MINT } else { DIM },
            );
        }
    }
    if is_filter {
        let hint = if a.gamepad {
            "A: Seç/Kaldır  •  B: Uygula"
        } else {
            "Enter/Tık: Seç/Kaldır  •  Esc: Uygula"
        };
        label(t.regular, hint, r.0 + 20., r.1 + r.3 - 38., 13., MUTED);
        let apply = crate::picker_apply_rect(r);
        bordered(apply, 8., ACCENT_BG, MINT, 1.5);
        let al = "Uygula";
        label(
            t.bold,
            al,
            apply.0 + (apply.2 - width(t.bold, al, 14.5)) / 2.,
            apply.1 + 9.,
            14.5,
            MINT,
        );
    } else {
        let hint = if a.gamepad {
            "D-pad Gez  •  A Seç  •  B Kapat"
        } else {
            "Yukarı/Aşağı Gez  •  Enter Seç  •  Esc Kapat"
        };
        let hw = width(t.regular, hint, 13.5);
        label(
            t.regular,
            hint,
            r.0 + (r.2 - hw) / 2.,
            r.1 + r.3 - 30.,
            13.5,
            MUTED,
        );
    }
}

pub fn fit(font: Font, text: &str, size: f32, max: f32) -> String {
    if width(font, text, size) <= max {
        return text.into();
    }
    let mut result = String::new();
    let available = max - width(font, "...", size);
    for c in text.chars() {
        result.push(c);
        if width(font, &result, size) > available {
            result.pop();
            break;
        }
    }
    result + "..."
}
fn details(a: &App, t: &Theme) {
    let Some(d) = &a.account.details else { return };
    let game = &d.game;
    let f = t.regular;
    bordered(Rect(292., 50., 786., 150.), 14., CARD, BORDER, 1.);
    let inset = {
        let cover_rect = Rect(926., 69., 136., 112.);
        bordered(cover_rect, 10., SIDE, BORDER, 1.);
        if covers::draw(&game.cover, cover_rect) {
            154.
        } else {
            bordered(cover_rect, 10., ACCENT_BG, 0x1f5950, 1.);
            let initials = game
                .name
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            label(
                t.bold,
                &initials,
                994. - width(t.bold, &initials, 30.) / 2.,
                108.,
                30.,
                MINT,
            );
            154.
        }
    };
    label(
        t.bold,
        &format!("{}   /   Oyun bilgileri", TABS[a.page]),
        318.,
        68.,
        15.,
        MINT,
    );
    label(
        t.bold,
        &fit(t.bold, &game.name, 34., 734. - inset),
        318.,
        98.,
        34.,
        WHITE,
    );
    let mut fields = vec![];
    if !game.store.is_empty() {
        fields.push(game.store.clone())
    }
    if !game.genre.is_empty() {
        fields.push(game.genre.clone())
    }
    if !game.publisher.is_empty() {
        fields.push(game.publisher.clone())
    }
    if fields.is_empty() {
        if let Some(id) = game.id {
            fields.push(format!("Boosteroid  #{id}"))
        }
    }
    let mut px = 318.;
    let max_px = 318. + (734. - inset);
    for (i, item) in fields.iter().enumerate() {
        let txt = fit(f, item, 14., (max_px - px - 18.).max(60.));
        let pw = width(f, &txt, 14.) + 18.;
        if px + pw > max_px && i > 0 {
            break;
        }
        bordered(
            Rect(px, 152., pw, 26.),
            6.,
            if i == 0 { ACCENT_BG } else { 0x182435 },
            if i == 0 { 0x1f5950 } else { BORDER },
            1.,
        );
        label(f, &txt, px + 9., 157., 14., if i == 0 { MINT } else { SUB });
        px += pw + 8.;
    }
    bordered(Rect(292., 210., 786., 232.), 14., CARD, BORDER, 1.);
    label(t.bold, "Oyun hakkında", 318., 231., 21., WHITE);
    let desc = if game.description.is_empty() {
        if d.waiting {
            "Bilgiler alınıyor..."
        } else {
            "Bu oyun için açıklama bulunamadı."
        }
    } else {
        &game.description
    };
    let mut words = desc.split_whitespace().peekable();
    for i in 0..6 {
        let mut line = String::new();
        while let Some(&word) = words.peek() {
            let count = line.len();
            if count > 0 {
                line.push(' ')
            }
            line.push_str(word);
            if width(f, &line, 18.) > 730. && count > 0 {
                line.truncate(count);
                break;
            }
            words.next();
        }
        if line.is_empty() {
            break;
        }
        if i == 5 && words.peek().is_some() {
            line.push_str("...");
        }
        label(
            f,
            &fit(f, &line, 18., 730.),
            318.,
            268. + i as f32 * 25.,
            18.,
            SUB,
        );
    }
    if let Some(msg) = d.message {
        label(f, msg, 292., 456., 16.5, 0xffc986)
    } else if d.waiting {
        label(
            f,
            "Boosteroid bilgileri güncelleniyor...",
            292.,
            456.,
            16.5,
            DIM,
        )
    }
    if game.id.is_some() {
        if let Some(probe) = &a.probe {
            for (i, line) in probe.message.lines().take(2).enumerate() {
                label(
                    f,
                    &fit(f, line, 16., 780.),
                    292.,
                    478. + i as f32 * 20.,
                    16.,
                    DIM,
                );
            }
        }
        if a.probe.is_none() {
            label(
                f,
                &format!(
                    "WebRTC   •   Codec: {}   •   Çözücü: {}   •   F10 oturum menüsü",
                    crate::OPTIONS[2][a.prefs[2]],
                    crate::OPTIONS[3][a.prefs[3]]
                ),
                292.,
                490.,
                16.,
                DIM,
            );
        }
    }
}
