//! Synthetic raw 29-bit emissions ECU responses. No physical target implied.
use super::*;

#[derive(Default)]
struct Peer {
    fake: Fake,
    case: &'static str,
    sent: Vec<u8>,
    stop: Option<(std::sync::Arc<SurveyControl>, u16, usize)>,
}

impl Peer {
    fn frames(&self, pid: u8) -> Vec<Vec<u8>> {
        let n = self.sent.len();
        let mut frames = vec![];
        let mut append = |source: u32, bytes: &[u8]| {
            let mut pci = [0xaa; 8];
            pci[..bytes.len()].copy_from_slice(bytes);
            let mut b = Fake::incoming(CAN, 0x18daf100 + source, &pci);
            let ticks = 1_400_000 * n as u32 + frames.len() as u32;
            b[20..24].copy_from_slice(&ticks.to_le_bytes());
            frames.push(b);
        };

        let data: &[u8] = match pid {
            0 => &[7, 0x42, 0, 0, 0x58, 0x39, 0, 0],
            2 if self.case == "empty" => &[5, 0x42, 2, 0, 0, 0],
            2 => &[5, 0x42, 2, 0, 2, 0x34],
            4 => &[4, 0x42, 4, 0, 204],
            5 => &[4, 0x42, 5, 0, 120],
            11 => &[4, 0x42, 11, 0, 165],
            12 => &[5, 0x42, 12, 0, 0x1c, 0x20],
            13 => &[4, 0x42, 13, 0, 72],
            16 => &[5, 0x42, 16, 0, 0x13, 0x88],
            _ => panic!("unexpected PID"),
        };
        append(0x10, data);
        if matches!(self.case, "maximum" | "excess") {
            for source in 0x11..=if self.case == "maximum" { 0x17 } else { 0x18 } {
                append(source, data);
            }
            return frames;
        }
        if self.case != "empty" {
            match pid {
                0 => append(0x18, &[7, 0x42, 0, 0, 0x40, 0x10, 0, 0]),
                2 => append(0x18, &[5, 0x42, 2, 0, 1, 0x30]),
                12 => append(0x18, &[5, 0x42, 12, 0, 0x1c, 0x24]),
                _ => {}
            }
        }
        let first = &mut frames[0];
        match (n, self.case) {
            (1, "tester") => first[31] = 0xf1,
            (1, "other destination") => first[30] = 0xf0,
            (1, "11-bit") => first[17] = 0,
            (1, "short mask") => first[32] = 6,
            (1, "duplicate") => frames.push(frames[1].clone()),
            (2, "wrong source") => first[31] = 0x19,
            (3, "unadvertised") => first[31] = 0x18,
            (3, "wrong service") => first[33] = 0x41,
            (3, "wrong pid") => first[34] = 5,
            (3, "wrong frame") => first[35] = 1,
            (3, "time reversal") => first[20..24].fill(0),
            (3, "negative") => first[32..36].copy_from_slice(&[3, 0x7f, 2, 0x31]),
            (3, "multi") => first[32] = 0x10,
            (3, "wide load") => first[32] = 5,
            (6, "short rpm") => first[32] = 4,
            (6, "missing") => {
                frames.pop();
            }
            (9, "changed") => first[37] ^= 1,
            _ => {}
        }
        frames
    }
}
impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let node = word(b, 4);
        let op = word(b, 8);
        if let Some((control, operation, sent)) = &self.stop
            && op == *operation
            && self.sent.len() == *sent
        {
            control.stop();
        }
        match (node, op) {
            (DEVICE, 0x103) if self.case == "cold" => {
                assert_eq!(self.fake.ops, [0x100, 0x109]);
                self.fake.fault = "";
            }
            (DEVICE, 0x100 | 0x109 | 3 | 5 | 12) | (CAN, 7 | 14) => {}
            (CAN, 6) => assert_eq!(&b[16..], &[0, 1, 0, 0, 0x20, 0xa1, 7, 0]),
            (CAN, 0x12) => assert_eq!(&b[16..], &[1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0]),
            (CAN, 13) => assert_eq!(
                &b[16..],
                &[
                    0, 0, 0, 0, 0, 1, 1, 4, 0x1f, 0xff, 0xff, 0, 0x18, 0xda, 0xf1, 0
                ]
            ),
            (CAN, 8) => {
                assert_eq!(
                    &b[16..32],
                    &[
                        0, 1, 0, 0, 232, 3, 0, 0, 12, 0, 0, 0, 0x18, 0xdb, 0x33, 0xf1
                    ]
                );
                let pid = b[34];
                assert_eq!(&b[32..], &[3, 2, pid, 0, 0, 0, 0, 0]);
                self.sent.push(pid);
                self.fake.ops.push(op);
                let mut rx = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
                let mut tx = hex("1400f251000001050a000b0001000000060100001c0a5c00");
                rx[10..12].copy_from_slice(&b[10..12]);
                tx[10..12].copy_from_slice(&b[10..12]);
                match self.case {
                    "stale" => tx[10] ^= 1,
                    "bad status" => tx[16] = 5,
                    "early" | "unconfirmed" => tx.clear(),
                    "double" => tx.extend(tx.clone()),
                    _ => {}
                }
                rx.extend(tx);
                if self.case != "unconfirmed" {
                    rx.extend(self.frames(pid).into_iter().flatten());
                }
                if self.case == "partial" {
                    rx.push(0x14)
                }
                if self.case == "power" {
                    self.fake.power_lost = true;
                }
                self.fake.queue.extend(rx.chunks(7).map(<[u8]>::to_vec));
                return Ok(());
            }
            _ => panic!("unexpected adapter command {op:x} on {node:x}"),
        }
        self.fake.send(b)
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(t)
    }
}

fn run(case: &'static str) -> (String, String, Vec<u8>) {
    let mut peer = Peer {
        case,
        ..Default::default()
    };
    if case == "cold" {
        peer.fake.fault = "bootloader state";
    }
    let (note, log) = exchange(&mut peer, Mode::Freeze29(Default::default()));
    if case == "cold" {
        assert!(
            peer.fake
                .ops
                .starts_with(&[0x100, 0x109, 0x103, 0x109, 3, 0x109, 12, 6])
        );
    }
    assert!(
        peer.fake.ops.ends_with(&[14, 7, 5]),
        "{case}: {:?}",
        peer.fake.ops
    );
    (note, log, peer.sent)
}

#[test]
fn read_only_frame_zero_per_responder() {
    for case in ["cold", "maximum", "empty"] {
        let (note, log, sent) = run(case);
        assert!(!note.contains("ncomplete"), "{case} {note}");
        let saved = crate::annotate_scan(log, note, "freeze29".into(), 2008);
        assert!(crate::freeze29_log(saved.clone()), "{saved}");
        if case == "empty" {
            assert_eq!(sent, [0, 2]);
            continue;
        }
        assert_eq!(sent, [0, 2, 4, 5, 11, 12, 13, 16, 2]);
        let a = crate::analyze(saved);
        assert!(a.samples.is_empty() && a.faults.is_empty());
        assert_eq!(a.obd_frames.len(), if case == "maximum" { 8 } else { 2 });
        assert!(a.obd_frames.iter().all(|f| f.verified));
        let f = &a.obd_frames[0];
        assert_eq!(f.code.as_deref(), Some("P0234"));
        assert_eq!(f.readings.len(), 6);
        assert!(
            f.readings
                .iter()
                .any(|r| r.signal == "RPM" && r.value == 1800.)
        );
        if case == "cold" {
            let other = &a.obd_frames[1];
            assert_eq!(other.source, "hs0 18DAF118");
            assert_eq!(other.readings.len(), 1);
            assert_eq!(other.readings[0].value, 1801.);
        }
    }
}

#[test]
fn stop_at_first_invalid_window() {
    for (count, cases) in [
        (
            1,
            &[
                "tester",
                "other destination",
                "11-bit",
                "short mask",
                "duplicate",
                "excess",
                "early",
                "bad status",
                "stale",
                "double",
                "partial",
                "unconfirmed",
                "power",
            ][..],
        ),
        (2, &["wrong source"][..]),
        (
            3,
            &[
                "unadvertised",
                "wrong service",
                "wrong pid",
                "wrong frame",
                "time reversal",
                "negative",
                "multi",
                "wide load",
            ][..],
        ),
        (6, &["short rpm", "missing"][..]),
        (9, &["changed"][..]),
    ] {
        for &case in cases {
            let (note, log, sent) = run(case);
            assert_eq!(sent.len(), count, "{case} {note}");
            assert!(note.contains("ncomplete"), "{case} {note}");
            assert!(!crate::freeze29_log(crate::annotate_scan(
                log,
                note,
                "freeze29".into(),
                2008
            )));
        }
    }
}

#[test]
fn strict_replay_rejects_modified_frames() {
    let (note, log, _) = run("");
    let saved = crate::annotate_scan(log, note, "freeze29".into(), 2008);
    assert!(crate::freeze29_log(saved.clone()));
    for (from, to) in [
        ("freeze29", "freeze"),
        ("18DAF110", "18DAF1F1"),
        ("054202000234", "054202000235"),
        ("05420C001C20", "05420C011C20"),
        ("04420400CC", "04410400CC"),
        ("04420400CC", "05420400CC"),
        ("hs0 ", "ms0 "),
    ] {
        let bad = saved.replacen(from, to, 1);
        assert_ne!(bad, saved);
        assert!(!crate::freeze29_log(bad), "{from} -> {to}");
    }
    assert!(!crate::freeze29_log(saved.trim_end().to_owned()));
    assert!(!crate::freeze29_log(format!(
        "{saved}{}",
        saved.lines().last().unwrap().to_owned() + "\n"
    )));
}

#[test]
fn confirmation_and_stop() {
    assert!(
        crate::freeze29_capture(false, false, Default::default())
            .log
            .is_empty()
    );
    let control = std::sync::Arc::new(SurveyControl::new());
    let mut peer = Peer {
        stop: Some((control.clone(), 12, 2)),
        ..Default::default()
    };
    let (note, _) = exchange(&mut peer, Mode::Freeze29(control));
    assert!(note.contains("Stopped by operator"), "{note}");
    assert_eq!(peer.sent, [0, 2]);
}
