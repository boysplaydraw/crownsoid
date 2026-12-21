//! Compact view of the native stream. Samples are updated independently of
//! the F3 switch so reopening the panel never resets the session counters.
use crate::{gfx::*, stats::Report, ui::Theme, DIM, MINT, WHITE};
use std::{collections::VecDeque, time::Instant};

const W: f32 = 324.;
const H: f32 = 297.;
const SAMPLES: usize = 30;
const BLUE: u32 = 0x62b0ff;
const AMBER: u32 = 0xffce6c;

#[derive(Default)]
pub struct Hud {
    started: Option<Instant>,
    drawn: u32,
    window: Option<Instant>,
    display_fps: Option<u32>,
    latest: Option<Report>,
    history: VecDeque<(f32, f32)>,
    format: String,
    source: (i32, i32, usize, bool),
    last: Option<Instant>,
    updated: Option<Instant>,
}

fn ms(value: Option<f64>) -> String {
    value.map_or_else(|| "--".into(), |v| format!("{v:.1}"))
}
fn duration(s: u64) -> String {
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}
fn line(x: f32, y: f32, end: f32) {
    unsafe { DrawLineEx(V(x, y), V(end, y), 1., rgb(0x34414d)) }
}
fn right(font: Font, text: &str, end: f32, y: f32, size: f32, color: u32) {
    label(font, text, end - width(font, text, size), y, size, color);
}
impl Hud {
    pub fn frame(&mut self, w: i32, h: i32, codec: usize, gpu: bool, now: Instant) {
        self.started.get_or_insert(now);
        self.window.get_or_insert(now);
        self.drawn += 1;
        self.last = Some(now);
        if self.source != (w, h, codec, gpu) {
            self.source = (w, h, codec, gpu);
            let codec = match codec {
                1 => "H.264",
                2 => "H.265",
                3 => "AV1",
                _ => "--",
            };
            let backend = if gpu { "GPU" } else { "CPU" };
            self.format = format!("{w}×{h}   •   {codec}   •   {backend}");
        }
    }
    pub fn sample(&mut self, report: Report, now: Instant) {
        let Some(since) = self.window else { return };
        let secs = now.duration_since(since).as_secs_f64();
        if secs >= 0.5 {
            self.display_fps = Some((self.drawn as f64 / secs).round() as u32);
            self.drawn = 0;
            self.window = Some(now);
        }
        if self.history.len() == SAMPLES {
            self.history.pop_front();
        }
        self.history
            .push_back((report.fps as f32, report.bps as f32 / 1e6));
        self.latest = Some(report);
        self.updated = Some(now);
    }
    fn plot(&self, x: f32, color: u32, select: fn(&(f32, f32)) -> f32) {
        let y = 110.;
        let span = 136.;
        line(x, y, x + span);
        let max = self.history.iter().map(select).fold(1., f32::max);
        let mut prev = None;
        for (i, val) in self.history.iter().rev().enumerate() {
            let p = V(
                x + span - span * i as f32 / (SAMPLES - 1) as f32,
                y - 18. * select(val) / max,
            );
            if let Some(old) = prev {
                unsafe { DrawLineEx(old, p, 1.8, rgb(color)) }
            } else {
                unsafe { DrawCircle(p.0 as i32, p.1 as i32, 2.4, rgb(color)) }
            }
            prev = Some(p);
        }
    }
    pub fn draw(
        &self,
        t: &Theme,
        screen_width: f32,
        screen_height: f32,
        pos: usize,
        size_idx: usize,
        single_line: bool,
        opacity: u8,
    ) {
        let now = Instant::now();
        let stalled = self
            .last
            .is_some_and(|v| now.duration_since(v).as_secs_f32() > 2.);
        let report = self.latest.filter(|_| {
            self.updated
                .is_some_and(|v| now.duration_since(v).as_secs_f32() < 2.5)
        });
        let mult = match size_idx {
            0 => 0.85,
            2 => 1.18,
            _ => 1.0,
        };
        let scale = ((screen_width / 1120.)
            .min(screen_height / 700.)
            .sqrt()
            .clamp(0.87, 1.6)
            * mult)
            .clamp(0.75, 1.85);
        let a_bg = ((opacity.clamp(35, 95) as f32 / 100.) * 255.).round() as u8;
        let a_border = a_bg.saturating_sub(16).max(80);
        let pad = 14. * scale;
        let f = t.regular;
        let time = duration(
            self.started
                .map_or(0, |start| now.duration_since(start).as_secs()),
        );
        if single_line {
            let fps_txt = report.map_or("--".into(), |r| r.fps.to_string());
            let mbps_txt = report.map_or("--".into(), |r| format!("{:.1}", r.bps as f64 / 1e6));
            let rtt_txt = ms(report.and_then(|r| r.input_ms));
            let text = if stalled {
                format!("{}   •   Görüntü bekleniyor   •   {}", self.format, time)
            } else {
                format!(
                    "{}   •   {} FPS   •   {} Mbps   •   RTT {} ms   •   {}",
                    self.format, fps_txt, mbps_txt, rtt_txt, time
                )
            };
            let bw = width(f, &text, 15.5) + 46.;
            let bh = 34.;
            let ox = match pos {
                1 | 3 => (screen_width - bw * scale - pad).max(8.),
                _ => pad.max(8.),
            };
            let oy = match pos {
                2 | 3 => (screen_height - bh * scale - pad).max(8.),
                _ => pad.max(8.),
            };
            unsafe {
                BeginMode2D(Camera(V(ox, oy), V(0., 0.), 0., scale));
                DrawRectangleRounded(
                    Rect(-1., -1., bw + 2., bh + 2.),
                    0.48,
                    12,
                    u32::from_ne_bytes([34, 48, 68, a_border]),
                );
                DrawRectangleRounded(
                    Rect(0., 0., bw, bh),
                    0.48,
                    12,
                    u32::from_ne_bytes([11, 16, 24, a_bg]),
                );
                DrawCircle(17, 17, 4., rgb(if stalled { AMBER } else { MINT }));
            }
            label(f, &text, 30., 9., 15.5, WHITE);
            unsafe { EndMode2D() }
            return;
        }
        let ox = match pos {
            1 | 3 => (screen_width - W * scale - pad).max(8.),
            _ => pad.max(8.),
        };
        let oy = match pos {
            2 | 3 => (screen_height - H * scale - pad).max(8.),
            _ => pad.max(8.),
        };
        unsafe {
            BeginMode2D(Camera(V(ox, oy), V(0., 0.), 0., scale));
            DrawRectangleRounded(
                Rect(-1., -1., W + 2., H + 2.),
                0.09,
                12,
                u32::from_ne_bytes([34, 48, 68, a_border]),
            );
            DrawRectangleRounded(
                Rect(0., 0., W, H),
                0.09,
                12,
                u32::from_ne_bytes([11, 16, 24, a_bg]),
            );
            DrawCircle(19, 21, 4., rgb(if stalled { AMBER } else { MINT }));
        }
        label(f, &self.format, 31., 12., 16., WHITE);
        right(f, &time, W - 15., 12., 16., DIM);
        line(15., 41., W - 15.);
        for (x, number, unit, color) in [
            (
                16.,
                report.map_or("--".into(), |r| r.fps.to_string()),
                "FPS",
                MINT,
            ),
            (
                171.,
                report.map_or("--".into(), |r| format!("{:.1}", r.bps as f64 / 1e6)),
                "Mbps",
                BLUE,
            ),
        ] {
            let size = if number.len() > 5 { 23. } else { 30. };
            label(t.bold, &number, x, 51., size, color);
            label(
                f,
                unit,
                x + width(t.bold, &number, size) + 7.,
                61.,
                16.,
                WHITE,
            );
        }
        self.plot(17., MINT, |v| v.0);
        self.plot(171., BLUE, |v| v.1);
        let p = report.and_then(|r| r.processing);
        let loss = report.and_then(|r| r.lost_pct);
        let rows = [
            (
                "Gelen / çizilen",
                report.map_or("--".into(), |r| {
                    format!(
                        "{} / {} FPS",
                        r.incoming,
                        self.display_fps.map_or("--".into(), |v| v.to_string())
                    )
                }),
                WHITE,
            ),
            (
                "İşleme ort. / P95",
                p.map_or("--".into(), |v| format!("{:.1} / {:.1} ms", v.mean, v.p95)),
                WHITE,
            ),
            (
                "Çözme / renk",
                p.map_or("--".into(), |v| {
                    format!("{:.1} / {:.1} ms", v.decode, (v.mean - v.decode).max(0.))
                }),
                WHITE,
            ),
            (
                "Giriş RTT / jitter",
                format!(
                    "{} / {} ms",
                    ms(report.and_then(|r| r.input_ms)),
                    ms(report.and_then(|r| r.jitter_ms))
                ),
                WHITE,
            ),
            (
                "Paket kaybı",
                loss.map_or("--".into(), |v| format!("%{v:.2}")),
                if loss.is_some_and(|v| v >= 1.) {
                    AMBER
                } else {
                    WHITE
                },
            ),
            (
                "Atlanan kare",
                self.latest.map_or("--".into(), |r| r.skipped.to_string()),
                WHITE,
            ),
        ];
        for (i, (name, value, color)) in rows.iter().enumerate() {
            let y = 122. + 22. * i as f32;
            label(f, name, 16., y, 16., 0xbecbd9);
            right(f, value, W - 16., y, 16., *color);
        }
        line(15., 261., W - 15.);
        label(
            f,
            if stalled {
                "Görüntü bekleniyor"
            } else {
                "F3   Gizle"
            },
            16.,
            271.,
            15.,
            if stalled { AMBER } else { DIM },
        );
        right(f, "F10   Oturum", W - 16., 271., 15., DIM);
        unsafe { EndMode2D() }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn count_only_new_frames_and_cap_history() {
        let mut hud = Hud::default();
        let start = Instant::now();
        hud.sample(Report::default(), start);
        assert!(hud.latest.is_none());
        for i in 0..60 {
            hud.frame(1920, 1080, 1, false, start + Duration::from_millis(i * 16))
        }
        hud.sample(Report::default(), start + Duration::from_secs(1));
        assert_eq!(hud.display_fps, Some(60));
        for i in 2..50 {
            hud.sample(Report::default(), start + Duration::from_secs(i))
        }
        assert_eq!(hud.history.len(), SAMPLES);
        assert_eq!(hud.display_fps, Some(0));
        assert!(hud.format.contains("H.264"));
        hud.frame(1920, 1080, 2, true, start + Duration::from_secs(51));
        assert!(hud.format.contains("H.265") && hud.format.contains("GPU"));
        hud.frame(1920, 1080, 2, false, start + Duration::from_secs(52));
        assert!(hud.format.contains("CPU"));
        assert_eq!(duration(3601), "1:00:01");
    }
}
