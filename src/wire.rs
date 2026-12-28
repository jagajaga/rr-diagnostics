//! MongoosePro JLR application framing. Evidence and limits in TECHNICAL.md.
//! Only private, fixed read sequences can reach the USB OUT endpoint.
use std::fmt::Write;
use std::time::{Duration, Instant};

const DEVICE: u16 = 1;
const CAN: u16 = 0x0501;
const ISO: u16 = 0x0601;
const NORMAL: Duration = Duration::from_secs(2);

pub(crate) trait Pipe {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Identify,
    Listen,
    Obd,
    Scan,
}

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn long(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn request(node: u16, op: u16, seq: u16, payload: &[u8]) -> Vec<u8> {
    let n = 12 + payload.len() as u16;
    let mut out = Vec::new();
    for v in [n, n ^ 0x51e6, node, 0, op, seq, u16::from(op == 8), 0] {
        out.extend(v.to_le_bytes())
    }
    out.extend(payload);
    out
}
struct Link<'a, T: Pipe> {
    pipe: &'a mut T,
    seq: u16,
    rx: Vec<u8>,
    log: String,
    count: usize,
    channel: Option<u16>,
    opened: bool,
    filters: Vec<u32>,
    tx_done: bool,
    journal: String,
}

impl<T: Pipe> Link<'_, T> {
    fn next(&mut self, end: Instant) -> Result<Option<Vec<u8>>, String> {
        while Instant::now() < end {
            if self.rx.len() >= 4 {
                let n = word(&self.rx, 0);
                if !(12..=6144).contains(&n) || n ^ 0x51e6 != word(&self.rx, 2) {
                    return Err("Bad USB envelope".into());
                }
                let size = n as usize + 4;
                if self.rx.len() >= size {
                    let b = self.rx[4..size].to_vec();
                    self.rx.drain(..size);
                    return Ok(Some(b));
                }
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match self.pipe.receive(left)? {
                Some(chunk) => self.rx.extend(chunk),
                None => break,
            }
        }
        Ok(None)
    }
    fn ingest(&mut self, b: &[u8]) -> Result<(), String> {
        if word(b, 0) != 0 || Some(word(b, 2)) != self.channel {
            return Ok(());
        }
        match word(b, 4) {
            10 if b.len() >= 20 && matches!(long(b, 12), 0x10b | 0x119) => {
                return Err("Adapter reported data loss".into());
            }
            10 if b.len() >= 20 && long(b, 12) == 0x106 && word(b, 6) == self.seq => {
                self.tx_done = true
            }
            9 => {
                if b.len() < 28 || b.len() != 24 + word(b, 22) as usize || b.len() > 36 {
                    return Err("Invalid CAN packet size".into());
                }
                let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
                if id > 0x7ff || b.len() == 28 || long(b, 12) & 0xc0000100 != 0 {
                    return Ok(());
                }
                if self.channel == Some(ISO)
                    && !(id == 0x7e8 || (id == 0x7e9 && self.filters.len() == 2))
                {
                    return Ok(());
                }
                if self.count >= 50000 {
                    return Err("Capture limit reached".into());
                }
                let us = long(b, 16);
                write!(
                    self.log,
                    "({}.{:06}) hs0 {id:03X}#",
                    us / 1000000,
                    us % 1000000
                )
                .unwrap();
                for x in &b[28..] {
                    write!(self.log, "{x:02X}").unwrap()
                }
                self.log.push('\n');
                self.count += 1;
            }
            _ => {}
        }
        Ok(())
    }
    fn command(&mut self, node: u16, op: u16, data: &[u8]) -> Result<Vec<u8>, String> {
        self.seq += 1;
        let seq = self.seq;
        self.pipe.send(&request(node, op, seq, data))?;
        let deadline = Instant::now() + NORMAL;
        while let Some(b) = self.next(deadline)? {
            if word(&b, 0) == 0
                && word(&b, 2) == node
                && word(&b, 4) == (op | 0x8000)
                && word(&b, 6) == seq
            {
                if op == 0x100 && b.len() == 12 {
                    return Ok(b);
                }
                if b.len() < 20 {
                    return Err("Short adapter response".into());
                }
                let status = long(&b, 12);
                if !matches!((op, status), (_, 0) | (8, 0x100))
                    && !(op == 0x103
                        && status == 7
                        && b[20..].starts_with(b"Board already in firmware\0"))
                {
                    return Err(format!(
                        "Adapter command {op:04X} failed, status {status:08X}"
                    ));
                }
                return Ok(b);
            }
            self.ingest(&b)?;
        }
        Err(format!("No matching reply to adapter command {op:04X}"))
    }
    fn collect(&mut self, ms: u64) -> Result<(), String> {
        let end = Instant::now() + Duration::from_millis(ms);
        while let Some(frame) = self.next(end)? {
            self.ingest(&frame)?
        }
        Ok(())
    }
    fn identify(&mut self) -> Result<(u8, u8, u32), String> {
        self.command(DEVICE, 0x100, &[])?;
        let b = self.command(DEVICE, 0x109, &[])?;
        if b.len() != 180 {
            return Err("Unrecognized board information length".into());
        }
        Ok((b[20], b[21], long(&b, 36)))
    }
    fn run(&mut self, mode: Mode) -> Result<String, String> {
        let (kind, state, fw) = self.identify()?;
        let info = format!(
            "Board {kind} · status {state} · firmware {}.{}.{}.{}",
            fw >> 24,
            (fw >> 16) & 255,
            (fw >> 8) & 255,
            fw & 255
        );
        if mode == Mode::Identify {
            return Ok(format!("{info}. No CAN channel opened."));
        }
        if kind != 5 || fw != 0x01011000 || !matches!(state, 1 | 2) {
            return Err(format!(
                "{info}. No matching capture reference. CAN blocked."
            ));
        }
        if state == 2 {
            self.command(DEVICE, 0x103, &[])?;
        }
        self.opened = true;
        self.command(DEVICE, 3, &[])?;
        let b = self.command(DEVICE, 0x109, &[])?;
        if b.len() != 180 || b[20] != kind || b[21] != 1 || long(&b, 36) != fw {
            return Err("Board identity or firmware state mismatch".into());
        }
        self.power()?;
        let node = if mode == Mode::Listen { CAN } else { ISO };
        self.channel = Some(node);
        self.command(node, 6, &[0, 0, 0, 0, 0x20, 0xa1, 7, 0])?;
        self.command(node, 0x12, &[1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0])?;
        if node == CAN {
            self.add_filter(CAN, &[0, 0, 0, 0, 0, 0, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0])?;
            self.collect(4000)?;
        } else {
            self.add_filter(
                ISO,
                &[
                    2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 7, 0xe8, 0, 0, 0, 7, 0xe0, 0,
                ],
            )?;
            if mode == Mode::Scan {
                self.add_filter(
                    ISO,
                    &[
                        2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 7, 0xe9, 0, 0, 0, 7, 0xe1, 0,
                    ],
                )?;
                for service in [&[9, 10][..], &[3], &[7], &[10], &[1, 5], &[1, 12], &[1, 13]] {
                    self.obd_read(service)?;
                }
            } else {
                self.obd_read(&[1, 0])?;
                self.obd_read(&[9, 2])?;
            }
        }
        self.power()?;
        Ok(info)
    }
    fn power(&mut self) -> Result<(), String> {
        let v = self.command(DEVICE, 12, &[3, 0, 0, 0])?;
        if v.len() != 28 || long(&v, 20) != 3 || long(&v, 24) == 0 {
            return Err("Missing vehicle power indication".into());
        }
        Ok(())
    }
    fn add_filter(&mut self, node: u16, payload: &[u8]) -> Result<(), String> {
        let reply = self.command(node, 13, payload)?;
        if reply.len() != 24 {
            return Err("Missing filter handle".into());
        }
        let handle = long(&reply, 20);
        if self.filters.contains(&handle) {
            return Err("Duplicate filter handle".into());
        }
        self.filters.push(handle);
        Ok(())
    }
    fn obd_read(&mut self, service: &[u8]) -> Result<(), String> {
        let mut data = vec![
            64,
            0,
            0,
            0,
            232,
            3,
            0,
            0,
            (4 + service.len()) as u8,
            0,
            0,
            0,
            0,
            0,
            7,
            0xdf,
        ];
        data.extend(service);
        self.tx_done = false;
        let begin = self.log.len();
        write!(self.journal, "\n7DF {service:02X?}").unwrap();
        self.command(ISO, 8, &data)?;
        self.collect(1300)?;
        if !self.tx_done {
            return Err("Transmit completion unconfirmed. Further requests stopped.".into());
        }
        let a = crate::analyze(self.log[begin..].to_string());
        for id in ["7E8", "7E9"].iter().take(self.filters.len()) {
            let count = a
                .packets
                .iter()
                .filter(|p| {
                    p.source.ends_with(id)
                        && p.bytes.first() == Some(&(service[0] + 64))
                        && p.bytes[1..].starts_with(&service[1..])
                        && p.description.is_some()
                })
                .count();
            write!(
                self.journal,
                " · {id} {}",
                if count == 0 {
                    "no decoded reply"
                } else {
                    "answered"
                }
            )
            .unwrap();
        }
        self.power()
    }
    fn close(&mut self) -> Vec<String> {
        let mut errors = vec![];
        if let Some(node) = self.channel {
            while let Some(handle) = self.filters.pop() {
                let mut remove = vec![if node == CAN { 0 } else { 2 }, 0, 0, 0];
                remove.extend(handle.to_le_bytes());
                if let Err(e) = self.command(node, 14, &remove) {
                    errors.push(e)
                }
            }
            if let Err(e) = self.command(node, 7, &[]) {
                errors.push(e)
            }
        }
        if self.opened {
            if let Err(e) = self.command(DEVICE, 5, &[]) {
                errors.push(e)
            }
        }
        errors
    }
}

pub(crate) fn exchange(io: &mut impl Pipe, mode: Mode) -> (String, String) {
    let mut link = Link {
        pipe: io,
        seq: 0,
        rx: vec![],
        log: String::new(),
        count: 0,
        channel: None,
        opened: false,
        filters: vec![],
        tx_done: false,
        journal: String::new(),
    };
    let mut note = link
        .run(mode)
        .unwrap_or_else(|e| format!("Incomplete session · {e}"));
    let failures = link.close();
    if mode != Mode::Identify {
        write!(note, " · {} received frames", link.count).unwrap();
    }
    if !failures.is_empty() {
        note.push_str(&format!(" Cleanup incomplete · {}", failures.join(", ")))
    }
    note.push_str(&link.journal);
    (note, link.log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    // E1 and E2 USBPcap records. Redacted upstream VIN. No physical target implied.
    const FIRST: &str =
        "2400c2510000010609000000000000000000000068405c000c000c00000007e8064100983ba01300";
    const VIN: &str = concat!(
        "2400c251000001060900000000000000000000006c1e5c000c000c00000007e81014490201524544",
        "2800ce51000001060a000000000000000e010000fc1f5c0040000000000007e030000000000000000c000000",
        "2400c251000001060900000000000000000000001c235c000c000c00000007e82141435445445649",
        "2400c25100000106090000000000000000000000b42b5c000c000c00000007e8224e303030303030"
    );
    #[derive(Default)]
    struct Fake {
        queue: VecDeque<Vec<u8>>,
        ops: Vec<u16>,
        fw_bad: bool,
        power_lost: bool,
        fail_at: u16,
        stale: bool,
        missing_done: bool,
        reads: Vec<Vec<u8>>,
    }
    impl Pipe for Fake {
        fn send(&mut self, b: &[u8]) -> Result<(), String> {
            let op = word(b, 8);
            self.ops.push(op);
            if self.fail_at == op {
                return Err("offline".into());
            }
            let mut r = match op {
                0x100 => hex("0c00ea51000001000081010000000000"),
                0x109 => {
                    let mut r = hex(
                        "b4005251000001000981030000000000000000002c01000005010101b4b00000d85500000008010100100101",
                    );
                    r.resize(184, 0);
                    if self.fw_bad {
                        r[40] = 1
                    }
                    r
                }
                0x0c => {
                    let mut r =
                        hex("1c00fa51000001000c8006000000000000000000e80300000300000000000000");
                    if !self.power_lost {
                        r[28..32].copy_from_slice(&12000u32.to_le_bytes())
                    }
                    r
                }
                13 => hex("1800fe51000001060d800a0000000000000000004c713d000c492000"),
                8 => hex("1800fe510000010608800b000100000000010000f0085c0000000000"),
                _ => hex("1500f351000001000380020000000000000000000000000000"),
            };
            r[6..8].copy_from_slice(&b[4..6]);
            r[8..10].copy_from_slice(&(op | 0x8000).to_le_bytes());
            r[10..12].copy_from_slice(&b[10..12]);
            if self.stale {
                r[10] = 0
            }
            if op == 13 && word(b, 4) == ISO {
                let second = self.ops.iter().filter(|op| **op == 13).count() == 2;
                if second {
                    r[24] += 1;
                }
                assert_eq!(
                    &b[16..],
                    hex(if second {
                        "020000004000000000000007e900000007e100"
                    } else {
                        "020000004000000000000007e800000007e000"
                    })
                );
            }
            if op == 8 {
                assert_eq!(word(b, 4), ISO);
                assert_eq!(&b[16..24], hex("40000000e8030000"));
                assert_eq!(long(b, 24) as usize, b.len() - 28);
                assert_eq!(&b[28..32], hex("000007df"));
                self.reads.push(b[32..].to_vec());
                let mut done = hex("1400f251000001060a000b0001000000060100001c0a5c00");
                done[10..12].copy_from_slice(&b[10..12]);
                if self.missing_done {
                    done[10] = 0;
                }
                r.extend(done);
                match &b[32..] {
                    [1, 0] => r.extend(hex(FIRST)),
                    [9, 2] => r.extend(hex(VIN)),
                    [3] => {
                        // Synthetic 7E9 reply, one stored DTC. No response from 7E8.
                        let mut frame = hex(FIRST);
                        frame[31] = 0xe9;
                        frame[32..].copy_from_slice(&[4, 0x43, 1, 4, 1, 0, 0, 0]);
                        r.extend(frame);
                    }
                    _ => {}
                }
            }
            for part in r.chunks(13) {
                self.queue.push_back(part.to_vec())
            }
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.queue.pop_front())
        }
    }
    #[test]
    fn reference_bytes() {
        assert_eq!(
            request(1, 0x100, 1, &[]),
            hex("0c00ea51010000000001010000000000")
        );
        assert_eq!(
            request(
                ISO,
                8,
                11,
                &[64, 0, 0, 0, 232, 3, 0, 0, 6, 0, 0, 0, 0, 0, 7, 223, 9, 2]
            ),
            hex("1e00f8510106000008000b000100000040000000e803000006000000000007df0902")
        );
    }
    #[test]
    fn replay() {
        let mut f = Fake::default();
        let (note, log) = exchange(&mut f, Mode::Obd);
        assert!(note.contains("4 received"), "{note}");
        let a = crate::analyze(log);
        // Upstream replaced the identifier with REDACTEDVIN000000 (contains I).
        assert!(a.vins.is_empty());
        assert_eq!(a.packets[1].bytes, b"\x49\x02\x01REDACTEDVIN000000");
        assert_eq!(a.damaged, 0);
        assert_eq!(a.skipped, 1);
        assert!(a.events[0].contains("983BA013"));
        assert_eq!(
            f.ops,
            [256, 265, 3, 265, 12, 6, 18, 13, 8, 12, 8, 12, 12, 14, 7, 5]
        );
        assert_eq!(f.reads, [vec![1, 0], vec![9, 2]]);
        let mut passive = Fake::default();
        exchange(&mut passive, Mode::Listen);
        assert!(!passive.ops.contains(&8));
    }
    #[test]
    fn services_and_timeout() {
        let mut f = Fake::default();
        let (note, log) = exchange(&mut f, Mode::Scan);
        assert!(
            note.contains("7DF [03] · 7E8 no decoded reply · 7E9 answered"),
            "{note}"
        );
        let a = crate::analyze(log);
        assert_eq!(a.faults[0].code, "P0401");
        assert_eq!(
            f.reads,
            [
                vec![9, 10],
                vec![3],
                vec![7],
                vec![10],
                vec![1, 5],
                vec![1, 12],
                vec![1, 13]
            ]
        );
        assert!(f.ops.ends_with(&[14, 14, 7, 5]));
        let mut silent = Fake {
            missing_done: true,
            ..Default::default()
        };
        let (note, _) = exchange(&mut silent, Mode::Scan);
        assert!(note.contains("unconfirmed"));
        assert_eq!(silent.reads.len(), 1);
        assert!(silent.ops.ends_with(&[14, 14, 7, 5]));
    }
    #[test]
    fn fail_closed() {
        for mut fake in [
            Fake {
                fw_bad: true,
                ..Default::default()
            },
            Fake {
                stale: true,
                ..Default::default()
            },
            Fake {
                power_lost: true,
                ..Default::default()
            },
            Fake {
                fail_at: 13,
                ..Default::default()
            },
        ] {
            let (note, log) = exchange(&mut fake, Mode::Obd);
            assert!(note.contains("Incomplete") && log.is_empty());
            assert!(!fake.ops.contains(&8));
            if fake.fail_at == 13 {
                assert!(fake.ops.ends_with(&[7, 5]))
            }
        }
        assert!(
            crate::jlr_capture("obd".into(), false)
                .note
                .contains("confirmation")
        );
        assert!(
            crate::jlr_capture("write".into(), true)
                .note
                .contains("Unsupported")
        );
    }
}
