//! Session-only measurements. No input contents, user data or session IDs retained.
use json::JsonValue;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Default, Clone, Copy)]
pub struct Report {
    pub fps: u32,
    pub incoming: u32,
    pub bps: u64,
    pub lost_pct: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub input_ms: Option<f64>,
    pub processing: Option<Timing>,
    pub skipped: u64,
}
#[derive(Clone, Copy)]
pub struct Timing {
    pub mean: f32,
    pub p95: f32,
    pub decode: f32,
}

#[derive(Default)]
struct Packets {
    stream: Option<u32>,
    last: Option<u16>,
    // Track gaps in the preceding 64 positions. Late arrivals in the same
    // sample close their gap without double-counting duplicates.
    missing: u64,
    expected: u64,
    lost: u64,
    transit: Option<(Instant, u32)>,
    jitter: Option<f64>,
}
impl Packets {
    fn record(&mut self, arrival: Instant, source: u32, seq: u16, timestamp: u32) {
        if self.stream != Some(source) {
            self.stream = Some(source);
            self.last = None;
            self.missing = 0;
            self.transit = None;
            self.jitter = None;
        }
        if let Some(last) = self.last {
            let delta = seq.wrapping_sub(last) as i16;
            if delta <= 0 {
                let offset = delta.unsigned_abs();
                if (1..=64).contains(&offset) {
                    let mask = 1u64 << (offset - 1);
                    if self.missing & mask != 0 {
                        self.missing &= !mask;
                        self.lost -= 1;
                    }
                }
                return;
            }
            let delta = delta as u32;
            self.missing = self.missing.checked_shl(delta).unwrap_or(0)
                | (1u64.checked_shl(delta - 1).unwrap_or(0).wrapping_sub(1));
            self.lost += u64::from(delta - 1);
            self.expected += u64::from(delta);
        } else {
            self.expected += 1
        }
        self.last = Some(seq);
        // RFC 3550 §6.4.1, using the 90 kHz RTP video clock. Arrival is
        // measured where the worker dequeues the packet, not at the NIC.
        if let Some((then, stamp)) = self.transit {
            let wall = arrival.saturating_duration_since(then).as_secs_f64() * 1000.;
            let media = timestamp.wrapping_sub(stamp) as i32 as f64 / 90.;
            let jitter = self.jitter.get_or_insert(0.);
            *jitter += ((wall - media).abs() - *jitter) / 16.;
        }
        self.transit = Some((arrival, timestamp));
    }
    fn sample(&mut self) -> (Option<f64>, Option<f64>) {
        let result = if self.expected == 0 {
            (None, None)
        } else {
            (
                Some(100. * self.lost as f64 / self.expected as f64),
                self.jitter,
            )
        };
        self.expected = 0;
        self.lost = 0;
        self.missing = 0;
        result
    }
}

#[derive(Default)]
struct Echo {
    sent: Option<(u64, Instant)>,
    last: Option<(Instant, f64)>,
}
impl Echo {
    fn stamp(&mut self, data: &mut JsonValue, now: Instant) {
        if !matches!(data["type"].as_str(), Some("mouse" | "keyboard"))
            || self
                .sent
                .is_some_and(|(_, t)| now.duration_since(t) < Duration::from_secs(1))
        {
            return;
        }
        let tag = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        data["time"] = tag.into();
        self.sent = Some((tag, now));
    }
    fn reply(&mut self, msg: &JsonValue, now: Instant) {
        if !matches!(msg["type"].as_str(), Some("mouse" | "keyboard")) {
            return;
        }
        let Some((tag, start)) = self.sent else {
            return;
        };
        if msg["time"].as_u64() == Some(tag) && self.last.is_none_or(|(t, _)| t < start) {
            let elapsed = now.saturating_duration_since(start);
            if elapsed < Duration::from_secs(2) {
                self.last = Some((now, elapsed.as_secs_f64() * 1000.))
            }
        }
    }
    fn sample(&self, now: Instant) -> Option<f64> {
        self.last
            .filter(|(t, _)| now.duration_since(*t) < Duration::from_secs(5))
            .map(|(_, ms)| ms)
    }
}

pub struct Meter {
    since: Instant,
    packets: Packets,
    echo: Echo,
    bytes: u64,
    incoming: u32,
    skipped: u64,
    decode_ms: f32,
    times: Vec<f32>,
}
impl Meter {
    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            packets: Packets::default(),
            echo: Echo::default(),
            bytes: 0,
            incoming: 0,
            skipped: 0,
            decode_ms: 0.,
            times: Vec::with_capacity(160),
        }
    }
    pub fn input(&mut self, data: &mut JsonValue) {
        self.echo.stamp(data, Instant::now())
    }
    pub fn echo(&mut self, msg: &JsonValue, arrival: Instant) {
        self.echo.reply(msg, arrival)
    }
    pub fn packet(&mut self, p: &[u8]) {
        if p.len() < 12 {
            return;
        }
        self.bytes += p.len() as u64;
        self.packets.record(
            Instant::now(),
            u32::from_be_bytes(p[8..12].try_into().unwrap()),
            u16::from_be_bytes([p[2], p[3]]),
            u32::from_be_bytes(p[4..8].try_into().unwrap()),
        )
    }
    pub fn received(&mut self) {
        self.incoming += 1;
    }
    pub fn decoded(&mut self, total: f32, decode: f32, replaced: bool) {
        self.decode_ms += decode;
        self.times.push(total);
        self.skipped += u64::from(replaced);
    }
    pub fn report(&mut self, now: Instant) -> Option<Report> {
        let seconds = now.duration_since(self.since).as_secs_f64();
        if seconds < 1. {
            return None;
        }
        self.since = now;
        let n = self.times.len();
        let processing = if n == 0 {
            None
        } else {
            self.times.sort_unstable_by(f32::total_cmp);
            Some(Timing {
                mean: self.times.iter().sum::<f32>() / n as f32,
                p95: self.times[(95 * n).div_ceil(100) - 1],
                decode: self.decode_ms / n as f32,
            })
        };
        let (lost_pct, jitter_ms) = self.packets.sample();
        let sample = Report {
            fps: (n as f64 / seconds).round() as u32,
            incoming: (self.incoming as f64 / seconds).round() as u32,
            bps: (self.bytes as f64 * 8. / seconds) as u64,
            processing,
            skipped: self.skipped,
            lost_pct,
            jitter_ms,
            input_ms: self.echo.sample(now),
        };
        self.times.clear();
        self.incoming = 0;
        self.bytes = 0;
        self.decode_ms = 0.;
        Some(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timing_and_intervals() {
        let t = Instant::now();
        let mut m = Meter::new(t);
        for i in 1..=20 {
            m.received();
            m.decoded(i as f32, 1., i == 7);
        }
        m.packet(&[0; 100]);
        assert!(m.report(t + Duration::from_millis(999)).is_none());
        let r = m.report(t + Duration::from_secs(2)).unwrap();
        assert_eq!((r.incoming, r.fps, r.bps, r.skipped), (10, 10, 400, 1));
        let p = r.processing.unwrap();
        assert_eq!((p.mean, p.decode, p.p95), (10.5, 1., 19.));
        let r = m.report(t + Duration::from_secs(3)).unwrap();
        assert_eq!(r.fps, 0);
        assert_eq!(r.skipped, 1);
        assert!(r.processing.is_none() && r.lost_pct.is_none() && r.jitter_ms.is_none());
    }
    #[test]
    fn reordered_and_wrapping_packets() {
        let mut p = Packets::default();
        let t = Instant::now();
        p.record(t, 1, 65535, u32::MAX - 899);
        p.record(t + Duration::from_millis(13), 1, 1, 0);
        p.record(t + Duration::from_millis(14), 1, 0, 0);
        p.record(t + Duration::from_millis(15), 1, 1, 0);
        let (loss, jitter) = p.sample();
        assert_eq!(loss, Some(0.));
        assert!((jitter.unwrap() - 3. / 16.).abs() < 0.0001);
        p.record(t + Duration::from_millis(16), 1, 3, 900);
        assert_eq!(p.sample().0, Some(50.));
        p.record(t + Duration::from_millis(17), 2, 4500, 1);
        assert_eq!(p.sample(), (Some(0.), None));
    }
    #[test]
    fn only_match_fresh_input_echo_once() {
        let t = Instant::now();
        let mut e = Echo::default();
        let mut msg = json::object! {"type":"mouse"};
        e.stamp(&mut msg, t);
        e.reply(&json::object! {"type":"mouse","time":1}, t);
        assert!(e.sample(t).is_none());
        e.reply(&msg, t + Duration::from_millis(12));
        e.reply(&msg, t + Duration::from_millis(25));
        assert_eq!(e.sample(t + Duration::from_secs(1)), Some(12.));
        assert!(e.sample(t + Duration::from_secs(6)).is_none());
    }
}
