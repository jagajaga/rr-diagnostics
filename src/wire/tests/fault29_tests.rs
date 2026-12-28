//! Synthetic raw 29-bit emissions ECU responses. No physical target implied.
use super::*;

#[derive(Default)]
struct Peer {
    fake: Fake,
    case: &'static str,
    sent: Vec<u8>,
    stop: Option<(std::sync::Arc<SurveyControl>, u16, usize)>,
}
// Mark functional requests by service and physical CTS by ECU source.
const EXPECTED: &[u8] = &[1, 3, 0x10, 0x18, 7, 10, 1];
impl Peer {
    fn frames(&self, op: u8) -> Vec<u8> {
        let n = self.sent.len();
        let mut frames = vec![];
        let mut append = |src: u32, bytes: &[u8]| {
            let mut frame = [0xaa; 8];
            frame[..bytes.len()].copy_from_slice(bytes);
            let mut b = Fake::incoming(CAN, 0x18daf100 + src, &frame);
            let ticks = if n <= 1 {
                1_400_000
            } else if n <= 4 {
                2_800_000
            } else {
                1_400_000 * (n as u32 - 2)
            };
            let ticks = ticks + n as u32 * 100 + frames.len() as u32;
            b[20..24].copy_from_slice(&ticks.to_le_bytes());
            frames.push(b);
        };
        match op {
            1 => {
                append(0x10, &[6, 0x41, 0, 0x18, 0x31, 0, 0]);
                append(0x18, &[6, 0x41, 0, 0, 0x18, 0, 0]);
            }
            3 => {
                // Two concurrent 14-byte payloads, with a DTC split between CFs.
                for src in [0x10, 0x18] {
                    append(src, &[0x10, 14, 0x43, 6, src as u8, 1, src as u8, 2]);
                }
                if self.case == "premature" {
                    append(0x10, &[0x21, 0x10, 3, 0x10, 4, 0x10, 5, 0x10]);
                }
            }
            0x10 => {}
            0x18 => {
                for x in [0x10u8, 0x18] {
                    append(x.into(), &[0x21, x, 3, x, 4, x, 5, x]);
                }
                append(0x18, &[0x22, 6]);
                append(0x10, &[0x22, 6]);
            }
            7 | 10 if self.case == "silence" => {}
            7 | 10 if self.case == "negative" => append(0x10, &[3, 0x7f, op, 0x11]),
            7 => append(0x10, &[4, 0x47, 1, 2, 0x99]),
            10 => append(0x18, &[2, 0x4a, 0]),
            _ => unreachable!(),
        }
        match (n, self.case) {
            (1, "tester") => frames[0][31] = 0xf1,
            (1, "high bits") => frames[0][28] |= 0x80,
            (1, "missing mask") => frames.clear(),
            (2, "wrong source") => frames[0][31] = 0x20,
            (2, "wrong count") => frames[0][35] = 5,
            (2, "wrong service") => frames[0][34] = 0x47,
            (2, "duplicate") => frames[1][31] = 0x10,
            (2, "negative stored") => frames[0][32..36].copy_from_slice(&[3, 0x7f, 3, 0x11]),
            (4, "missing") => {
                frames.pop();
            }
            (4, "sequence") => frames[0][32] = 0x22,
            (4, "unknown CF") => frames[0][31] = 0x11,
            (4, "reverse") => frames[0][20..24].fill(0),
            (5, "pending") => frames[0][32..36].copy_from_slice(&[3, 0x7f, 7, 0x78]),
            (5, "bad length") => frames[0][34] = 2,
            (7, "changed") => frames[1][38] ^= 1,
            _ => {}
        }
        frames.into_iter().flatten().collect()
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
                assert_eq!(&b[16..28], &[0, 1, 0, 0, 232, 3, 0, 0, 12, 0, 0, 0]);
                let marker = match &b[28..] {
                    [0x18, 0xdb, 0x33, 0xf1, 2, 1, 0, 0, 0, 0, 0, 0] => 1,
                    [
                        0x18,
                        0xdb,
                        0x33,
                        0xf1,
                        1,
                        sid @ (3 | 7 | 10),
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                    ] => *sid,
                    [
                        0x18,
                        0xda,
                        src @ (0x10 | 0x18),
                        0xf1,
                        0x30,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                    ] => *src,
                    bad => panic!("Unexpected CAN write {bad:02X?}"),
                };
                assert_eq!(marker, EXPECTED[self.sent.len()]);
                self.sent.push(marker);
                self.fake.ops.push(op);
                let mut rx = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
                let mut tx = hex("1400f251000001050a000b0001000000060100001c0a5c00");
                rx[10..12].copy_from_slice(&b[10..12]);
                tx[10..12].copy_from_slice(&b[10..12]);
                if marker == 0x10 && self.case == "stale CTS" {
                    tx[10] ^= 1;
                }
                if marker == 0x18 && self.case == "unconfirmed CTS" {
                    tx.clear();
                }
                let mut frames = self.frames(marker);
                if marker == 0x18 && self.case == "concurrent" {
                    // ECU 10 is already released. Its first CF may precede the
                    // command acknowledgement for the second physical CTS.
                    let first = frames.drain(..40).collect::<Vec<_>>();
                    rx.splice(..0, first);
                }
                rx.extend(tx);
                rx.extend(frames);
                if self.case == "split" {
                    self.fake.queue.extend(rx.chunks(7).map(<[u8]>::to_vec));
                } else {
                    self.fake.queue.push_back(rx);
                }
                return Ok(());
            }
            _ => panic!("Unexpected operation"),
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
    let (note, log) = exchange(&mut peer, Mode::Fault29(Default::default()));
    assert!(
        peer.fake.ops.ends_with(&[14, 7, 5]),
        "{case}: {:?}",
        peer.fake.ops
    );
    (note, log, peer.sent)
}

fn annotated(note: String, log: String) -> String {
    crate::annotate_scan(log, note, "fault29".into(), 2008)
}

fn check(note: &str, log: String, sent: &[u8]) {
    assert_eq!(sent, EXPECTED, "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    let log = annotated(note.to_string(), log);
    let r = crate::fault29_report(&log).expect("canonical driver recording");
    assert_eq!(r["sources"]["hs0 18DAF110"]["pending"], 1);
    assert_eq!(r["sources"]["hs0 18DAF118"]["permanent"], 0);
    let a = crate::inspect_log(log, false);
    assert_eq!((a.damaged, a.skipped, a.truncated), (0, 0, false));
    assert_eq!(a.faults.len(), 13);
    for (id, hi) in [("hs0 18DAF110", "10"), ("hs0 18DAF118", "18")] {
        let codes: Vec<_> = a
            .faults
            .iter()
            .filter(|f| f.source == id && f.service == 0x43)
            .map(|f| f.code.as_str())
            .collect();
        assert_eq!(
            codes,
            (1..=6).map(|i| format!("P{hi}0{i}")).collect::<Vec<_>>()
        );
    }
}

#[test]
fn interleaved_and_fragmented() {
    for case in ["", "split", "concurrent"] {
        let (note, log, sent) = run(case);
        check(&note, log, &sent);
    }
}
#[test]
fn missing_is_not_zero() {
    for case in ["negative", "silence"] {
        let (note, log, sent) = run(case);
        assert_eq!(sent, EXPECTED, "{note}");
        let report = crate::fault29_report(&annotated(note, log)).unwrap();
        for src in ["hs0 18DAF110", "hs0 18DAF118"] {
            let item = &report["sources"][src];
            assert_eq!(item["stored"], 6);
            for k in ["pending", "permanent"] {
                assert_eq!(item.get(k), Some(&serde_json::Value::Null));
            }
        }
    }
}

#[test]
fn bad_frames_block_further_requests() {
    for (limit, cases) in [
        (1, &["tester", "high bits", "missing mask"][..]),
        (
            2,
            &[
                "wrong source",
                "wrong count",
                "wrong service",
                "duplicate",
                "negative stored",
                "premature",
            ],
        ),
        (3, &["stale CTS"]),
        (
            4,
            &[
                "missing",
                "sequence",
                "unknown CF",
                "reverse",
                "unconfirmed CTS",
            ],
        ),
        (5, &["pending", "bad length"]),
        (7, &["changed"]),
    ] {
        for case in cases {
            let (note, log, sent) = run(case);
            assert!(note.contains("Incomplete session"), "{case}: {note}");
            assert!(sent.len() <= limit, "{case}: {sent:?}");
            assert!(!crate::fault29_log(annotated(note, log)), "{case}");
        }
    }
}

#[test]
fn consent_stop_and_cleanup() {
    for serial in [false, true] {
        let r = crate::fault29_capture(serial, false, Default::default());
        assert!(r.note.contains("confirmation") && r.log.is_empty());
    }
    for (op, prior, expected) in [
        (13, 0, 0),
        (8, 0, 1),
        (8, 1, 2),
        (8, 2, 3),
        (8, 4, 5),
        (8, 6, 7),
        (14, 7, 7),
        (7, 7, 7),
        (5, 7, 7),
    ] {
        let c = std::sync::Arc::new(SurveyControl::default());
        let mut peer = Peer {
            stop: Some((c.clone(), op, prior)),
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Fault29(c));
        assert!(
            note.contains("Stopped by operator") && note.contains("Incomplete session"),
            "{op} {prior} {note}"
        );
        assert_eq!(peer.sent.len(), expected, "{note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        assert!(!crate::fault29_log(annotated(note, log)));
    }
    for op in [14, 7, 5] {
        let mut peer = Peer::default();
        peer.fake.fail_at = op;
        let (note, log) = exchange(&mut peer, Mode::Fault29(Default::default()));
        assert!(note.contains("Cleanup incomplete"));
        assert!(!crate::fault29_log(annotated(note, log)));
    }
}

#[test]
#[ignore = "Runs five real-time response windows on a virtual serial port"]
fn serial_stream() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(4)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer::default();
        for _ in 0..40 {
            let mut h = [0; 4];
            tty.read_exact(&mut h).unwrap();
            let n = word(&h, 0);
            assert!((12..=48).contains(&n));
            assert_eq!(word(&h, 2), n ^ 0x51e6);
            let mut bytes = h.to_vec();
            bytes.resize(n as usize + 4, 0);
            tty.read_exact(&mut bytes[4..]).unwrap();
            peer.send(&bytes).unwrap();
            for chunk in peer.fake.queue.drain(..) {
                tty.write_all(&chunk).unwrap()
            }
            if word(&bytes, 8) == 5 {
                break;
            }
        }
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        (tty, peer.sent)
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, Mode::Fault29(Default::default()));
    let (_tty, sent) = other.join().unwrap();
    check(&note, log, &sent);
}
