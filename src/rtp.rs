//! Reassemble one in-order, decrypted RTP video stream. Loss discards the
//! affected access unit rather than feeding partial frames to the decoder.
const LIMIT: usize = 16 * 1024 * 1024;
const START: &[u8] = &[0, 0, 0, 1];
const BAD: &str = "Video paketi geçersiz veya eksik.";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
pub struct Video {
    current: Option<(u32, u32, u8)>,
    next: Option<u16>,
    damaged: bool,
    unit: Vec<u8>,
    fragment: Vec<u8>,
}

impl Video {
    pub fn push(&mut self, rtp: &[u8]) -> Result<Option<Vec<u8>>> {
        if rtp.len() < 12 || rtp.len() > 65535 || rtp[0] >> 6 != 2 {
            return Err(BAD);
        }
        let seq = u16::from_be_bytes([rtp[2], rtp[3]]);
        let time = u32::from_be_bytes(rtp[4..8].try_into().unwrap());
        let ssrc = u32::from_be_bytes(rtp[8..12].try_into().unwrap());
        let payload_type = rtp[1] & 127;
        let key = (ssrc, time, payload_type);
        if self.current.is_some_and(|(old, _, _)| old != ssrc) {
            self.next = None
        }
        if self.next.is_some_and(|n| seq.wrapping_sub(n) > 32767) {
            return Ok(None);
        }
        let gap = self.next.is_some_and(|n| n != seq);
        self.next = Some(seq.wrapping_add(1));
        if self.current != Some(key) {
            self.unit.clear();
            self.fragment.clear();
            self.current = Some(key);
            self.damaged = false;
        }
        self.damaged |= gap;
        if !self.damaged {
            let result = payload(rtp).and_then(|data| match payload_type {
                96 => self.nal(data, false),
                98 => self.nal(data, true),
                100 => self.av1(data),
                _ => Err(BAD),
            });
            self.damaged = result.is_err() || self.unit.len() + self.fragment.len() > LIMIT;
        }
        if self.damaged {
            return Err(BAD);
        }
        if rtp[1] & 128 == 0 {
            return Ok(None);
        }
        self.current = None;
        if !self.fragment.is_empty() || self.unit.is_empty() {
            return Err(BAD);
        }
        Ok(Some(std::mem::take(&mut self.unit)))
    }

    // H.264 single NAL/STAP-A/FU-A and H.265 single NAL/AP/FU without DONL.
    fn nal(&mut self, data: &[u8], hevc: bool) -> Result<()> {
        let h = if hevc { 2 } else { 1 };
        if data.len() <= h || data[0] & 128 != 0 {
            return Err(BAD);
        }
        let (kind, aggregate, fragmented) = if hevc {
            ((data[0] >> 1) & 63, 48, 49)
        } else {
            (data[0] & 31, 24, 28)
        };
        if kind == fragmented {
            let flags = data[h];
            let start = flags & 128 != 0;
            let end = flags & 64 != 0;
            if data.len() <= h + 1 || start && end || start != self.fragment.is_empty() {
                return Err(BAD);
            }
            let typ = flags & if hevc { 63 } else { 31 };
            if typ >= aggregate || (!hevc && typ == 0) {
                return Err(BAD);
            }
            if start {
                if hevc {
                    self.fragment
                        .extend([(data[0] & 129) | (typ << 1), data[1]])
                } else {
                    self.fragment.push((data[0] & 224) | typ)
                }
            }
            self.fragment.extend_from_slice(&data[h + 1..]);
            if end {
                self.unit.extend_from_slice(START);
                self.unit.append(&mut self.fragment);
            }
        } else if !self.fragment.is_empty() {
            return Err(BAD);
        } else if kind == aggregate {
            let mut rest = &data[h..];
            while !rest.is_empty() {
                let len =
                    u16::from_be_bytes(rest.get(..2).ok_or(BAD)?.try_into().unwrap()) as usize;
                if len <= h || rest.len() < len + 2 {
                    return Err(BAD);
                }
                self.unit.extend_from_slice(START);
                self.unit.extend_from_slice(&rest[2..len + 2]);
                rest = &rest[len + 2..];
            }
        } else if kind < aggregate && (hevc || kind != 0) {
            self.unit.extend_from_slice(START);
            self.unit.extend_from_slice(data);
        } else {
            return Err(BAD);
        }
        Ok(())
    }

    fn av1(&mut self, data: &[u8]) -> Result<()> {
        let (&flags, mut rest) = data.split_first().ok_or(BAD)?;
        let z = flags & 128 != 0;
        let y = flags & 64 != 0;
        let count = (flags >> 4) & 3;
        if rest.is_empty() || z == self.fragment.is_empty() || z && flags & 8 != 0 {
            return Err(BAD);
        }
        let mut i = 0usize;
        while !rest.is_empty() {
            i += 1;
            let n = if i == count as usize {
                rest.len()
            } else {
                leb(&mut rest)?
            };
            if n == 0 || n > rest.len() {
                return Err(BAD);
            }
            self.fragment.extend_from_slice(&rest[..n]);
            rest = &rest[n..];
            if !rest.is_empty() || !y {
                let obu = &self.fragment;
                let h = 1 + usize::from(obu[0] & 4 != 0);
                if obu.len() < h || obu[0] & 128 != 0 {
                    return Err(BAD);
                }
                if obu[0] & 2 != 0 {
                    self.unit.extend_from_slice(obu);
                } else {
                    self.unit.push(obu[0] | 2);
                    if h == 2 {
                        self.unit.push(obu[1])
                    }
                    let mut len = obu.len() - h;
                    while len >= 128 {
                        self.unit.push((len as u8 & 127) | 128);
                        len >>= 7
                    }
                    self.unit.push(len as u8);
                    self.unit.extend_from_slice(&obu[h..]);
                }
                self.fragment.clear();
            }
        }
        if count != 0 && i != count as usize {
            return Err(BAD);
        }
        Ok(())
    }
}
fn leb(data: &mut &[u8]) -> Result<usize> {
    let mut val = 0usize;
    for i in 0..4 {
        let (&byte, tail) = data.split_first().ok_or(BAD)?;
        *data = tail;
        val |= ((byte & 127) as usize) << (i * 7);
        if byte & 128 == 0 {
            return Ok(val);
        }
    }
    Err(BAD)
}
pub(super) fn payload(packet: &[u8]) -> Result<&[u8]> {
    if packet.len() < 12 || packet[0] >> 6 != 2 {
        return Err(BAD);
    }
    let mut pos = 12 + 4 * (packet[0] & 15) as usize;
    if packet[0] & 16 != 0 {
        let words =
            u16::from_be_bytes(packet.get(pos + 2..pos + 4).ok_or(BAD)?.try_into().unwrap());
        pos += 4 + words as usize * 4;
    }
    let mut end = packet.len();
    if packet[0] & 32 != 0 {
        let pad = packet[end - 1] as usize;
        if pad == 0 || pad > end {
            return Err(BAD);
        }
        end -= pad;
    }
    packet.get(pos..end).filter(|p| !p.is_empty()).ok_or(BAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(pt: u8, seq: u16, last: bool, bytes: &[u8]) -> Vec<u8> {
        let [hi, lo] = seq.to_be_bytes();
        let mut p = vec![
            128,
            pt | if last { 128 } else { 0 },
            hi,
            lo,
            0,
            0,
            0,
            7,
            0,
            0,
            0,
            3,
        ];
        p.extend_from_slice(bytes);
        p
    }
    #[test]
    fn fragmentation_wrap_and_loss() {
        for (pt, a, b, out) in [
            (
                96,
                &[0x7c, 0x85, 4][..],
                &[0x7c, 0x45, 5][..],
                &[0x65, 4, 5][..],
            ),
            (
                98,
                &[98, 1, 0x94, 4][..],
                &[98, 1, 0x54, 5][..],
                &[40, 1, 4, 5][..],
            ),
        ] {
            let mut v = Video::default();
            assert_eq!(v.push(&packet(pt, 65535, false, a)), Ok(None));
            assert_eq!(
                v.push(&packet(pt, 0, true, b)),
                Ok(Some([START, out].concat()))
            );
            assert_eq!(v.push(&packet(pt, 1, false, a)), Ok(None));
            assert!(v.push(&packet(pt, 3, true, b)).is_err());
        }
    }
    #[test]
    fn av1_continuation_and_sizes() {
        let mut v = Video::default();
        assert_eq!(
            v.push(&packet(100, 2, false, &[0x68, 2, 8, 9, 48, 2])),
            Ok(None)
        );
        assert_eq!(
            v.push(&packet(100, 3, true, &[0x90, 3])),
            Ok(Some(vec![10, 1, 9, 50, 2, 2, 3]))
        );
    }
    #[test]
    fn malformed_extension_padding_and_aggregation() {
        for (pt, body) in [
            (96, &[24, 0, 8, 1][..]),
            (98, &[96, 0, 0][..]),
            (100, &[0, 255][..]),
        ] {
            let p = packet(pt, 1, true, body);
            for size in 0..=p.len() {
                assert!(Video::default().push(&p[..size]).is_err());
            }
        }
        for flag in [16, 32] {
            let mut p = packet(96, 3, true, &[0x65, 128]);
            p[0] |= flag;
            assert!(Video::default().push(&p).is_err());
        }
    }
}
