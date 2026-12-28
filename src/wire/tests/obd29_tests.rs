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
        match self.case {
            "none" => return frames,
            "eight" | "nine" => {
                for src in 0x10..=if self.case == "eight" { 0x17 } else { 0x18 } {
                    match pid {
                        0 => append(src, &[6, 0x41, 0, 0, 0x10, 0, 0]),
                        12 => append(src, &[4, 0x41, 12, 0x1c, 0x20]),
                        _ => panic!("PID not advertised"),
                    }
                }
                return frames;
            }
            "support only" => {
                assert_eq!(pid, 0);
                append(0x10, &[6, 0x41, 0, 0x80, 0, 0, 0]);
                return frames;
            }
            _ => {}
        }
        match pid {
            0 => {
                append(0x10, &[6, 0x41, 0, 0x18, 0x31, 0, 0]);
                append(0x18, &[6, 0x41, 0, 0, 0x18, 0, 0]);
            }
            4 => append(0x10, &[3, 0x41, 4, 204]),
            5 => append(0x10, &[3, 0x41, 5, 120]),
            11 => append(0x10, &[3, 0x41, 11, 166]),
            12 => {
                append(0x10, &[4, 0x41, 12, 0x1c, 0x20]);
                append(0x18, &[4, 0x41, 12, 0x1c, 0x24]);
            }
            13 => append(0x18, &[3, 0x41, 13, 72]),
            16 => append(0x10, &[4, 0x41, 16, 0x13, 0x88]),
            _ => panic!("unexpected PID"),
        }
        let first = &mut frames[0];
        match (n, self.case) {
            (_, "higher range") if pid == 0 => first[38] |= 1,
            (1, "wrong size") => first[24] = 11,
            (1, "wrong index") => first[26] = 11,
            (1, "unknown op") => first[8] = 0x16,
            (1, "wrong bus") => first[7] = 0x15,
            (1, "11-bit") => first[17] = 0,
            (1, "other destination") => first[30] = 0xf0,
            (1, "tester") => first[31] = 0xf1,
            (1, "bad mask length") => first[32] = 5,
            (1, "duplicate") => frames.push(frames[1].clone()),
            (1, "short DLC") => {
                first.pop();
                first[0] -= 1;
                first[2] = first[0] ^ 0xe6;
                first[24] = 11;
                first[26] = 11;
            }
            (2, "wrong source") => first[31] = 0x19,
            (2, "unadvertised") => first[31] = 0x18,
            (2, "extra unadvertised") => {
                let mut other = first.clone();
                other[31] = 0x18;
                frames.push(other);
            }
            (2, "multi") => first[32] = 0x10,
            (2, "bad length") => first[32] = 4,
            (2, "wrong service") => first[33] = 0x42,
            (2, "wrong PID") => first[34] = 5,
            (2, "backwards") => first[20..24].fill(0),
            (2, "negative") => first[32..36].copy_from_slice(&[3, 0x7f, 1, 0x31]),
            (2, "pending") => first[32..36].copy_from_slice(&[3, 0x7f, 1, 0x78]),
            (5, "missing") => {
                frames.pop();
            }
            (5, "short RPM") => first[32] = 3,
            (8, "changed mask") => first[38] ^= 1,
            (8, "changed address") => first[31] = 0x19,
            (8, "absent") => {
                frames.pop();
            }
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
                assert_eq!(&b[32..], &[2, 1, pid, 0, 0, 0, 0, 0]);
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
        if self.case == "late" && op == 12 && self.sent.len() == 1 {
            self.fake.queue.push_back(Fake::incoming(
                CAN,
                0x18daf110,
                &[6, 0x41, 0, 0, 0x10, 0, 0],
            ));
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
    let (note, log) = exchange(&mut peer, Mode::Obd29(Default::default()));
    assert!(
        peer.fake.ops.ends_with(&[14, 7, 5]),
        "{case}: {:?}",
        peer.fake.ops
    );
    (note, log, peer.sent)
}

fn check(note: &str, log: String, sent: &[u8]) {
    assert_eq!(sent, [0, 4, 5, 11, 12, 13, 16, 0], "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    assert!(
        note.contains("Matching PID masks · 2 response addresses · 6 data requests"),
        "{note}"
    );
    let a = crate::inspect_log(log, false);
    assert_eq!((a.damaged, a.skipped, a.truncated), (0, 0, false));
    assert_eq!(a.packets.len(), 11);
    assert_eq!(a.samples.len(), 7);
    assert_eq!(a.samples[3].source, "hs0 18DAF110");
    assert_eq!(a.samples[4].source, "hs0 18DAF118");
    assert_eq!(a.samples[3].value, 1800.);
    assert_eq!(a.samples[4].value, 1801.);
    assert_eq!(a.samples[6].value, 50.);
}

#[test]
fn raw_discovery_round_trip() {
    let (note, log, sent) = run("");
    check(&note, log, &sent);
    assert!(!note.contains("default scales"));
    let (note, log, sent) = run("higher range");
    check(&note, log, &sent);
    assert!(note.contains("default scales"));
    let (note, log, sent) = run("eight");
    assert_eq!(sent, [0, 12, 0], "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    assert_eq!(crate::inspect_log(log, false).samples.len(), 8);
    let (note, _, sent) = run("support only");
    assert_eq!(sent, [0, 0]);
    assert!(note.contains("0 data requests"), "{note}");
}

#[test]
fn invalid_window_stops_before_next_broadcast() {
    for (count, cases) in [
        (
            1,
            &[
                "none",
                "nine",
                "tester",
                "wrong size",
                "wrong index",
                "unknown op",
                "wrong bus",
                "11-bit",
                "other destination",
                "bad mask length",
                "duplicate",
                "short DLC",
                "stale",
                "bad status",
                "early",
                "unconfirmed",
                "double",
                "partial",
                "power",
                "late",
            ][..],
        ),
        (
            2,
            &[
                "wrong source",
                "unadvertised",
                "extra unadvertised",
                "multi",
                "bad length",
                "wrong service",
                "wrong PID",
                "backwards",
                "negative",
                "pending",
            ],
        ),
        (5, &["missing", "short RPM"]),
        (8, &["changed mask", "changed address", "absent"]),
    ] {
        for case in cases {
            let (note, _, sent) = run(case);
            assert!(note.contains("Incomplete session"), "{case}: {note}");
            assert_eq!(sent.len(), count, "{case}: {note}");
            assert!(!note.contains("Matching PID masks"), "{case}");
            if *case == "negative" {
                assert!(note.contains("negative response 31"));
            }
        }
    }
}

#[test]
fn consent_and_cleanup() {
    for name in ["obd29", "cdc-obd29"] {
        let r = crate::jlr_capture(name.into(), false);
        assert!(r.note.contains("confirmation") && r.log.is_empty());
    }
    for op in [14, 7, 5] {
        let mut peer = Peer::default();
        peer.fake.fail_at = op;
        let (note, _) = exchange(&mut peer, Mode::Obd29(Default::default()));
        assert!(note.contains("Cleanup incomplete"), "{note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
    }
}

#[test]
#[ignore = "Runs eight real-time response windows on a virtual serial port"]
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
    let (note, log) = crate::mongoose::serial_survey_test(host, Mode::Obd29(Default::default()));
    let (_tty, sent) = other.join().unwrap();
    check(&note, log, &sent);
}

const FIXTURE: &str = include_str!("../../../tests/fixtures/obd29.log");
fn annotated(note: String, log: String) -> String {
    crate::annotate_scan(log, note, "obd29".into(), 2008)
}

#[test]
fn emissions_approval_checks_complete_live_windows() {
    assert!(emissions_log(FIXTURE.replace("1.400001", "1.400000")));
    assert!(emissions_log(FIXTURE.replace("7.000001", "7.000000")));
    for case in ["", "higher range", "eight", "support only"] {
        let (note, log, _) = run(case);
        let recording = annotated(note, log);
        if case.is_empty() {
            assert_eq!(recording, FIXTURE);
        }
        assert!(emissions_log(recording), "{case}");
    }
    for case in [
        "missing",
        "changed mask",
        "wrong service",
        "partial",
        "absent",
    ] {
        let (note, log, _) = run(case);
        assert!(!emissions_log(annotated(note, log)), "{case}");
    }
    for problem in [
        "Incomplete session",
        "Cleanup incomplete",
        "USB close failed",
        "Cleanup uncertain",
    ] {
        let (note, log, _) = run("");
        assert!(!emissions_log(annotated(format!("{note} {problem}"), log)));
    }
}

#[test]
fn emissions_approval_rejects_noncanonical_or_conflicting_input() {
    for (before, after) in [
        ("obd29", "obd"),
        ("obd29", "scan"),
        ("\"incomplete\":false", "\"incomplete\":true"),
        ("\"operator_stop\":false", "\"operator_stop\":true"),
        ("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        ("\"missing_primary\":0", "\"missing_primary\":1"),
        ("\"unanswered_windows\":0", "\"unanswered_windows\":1"),
        ("1.400000", "-1.400000"),
        ("1.400000", "01.400000"),
        ("1.400000", "1.4000000"),
        ("1.400000", "1.40000"),
        ("1.400000", "1.0400000"),
        ("1.400000", "1.4e0"),
        ("1.400000", "4294.967296"),
        ("1.400001", "1.399999"),
        ("2.800000", "1.400001"),
        ("11.200000", "9.800000"),
        (" hs0 ", " hs0  "),
        ("hs0", "ms0"),
        ("18DAF110", "18DAF1F1"),
        ("18DAF110", "18DAF118"),
        ("18DAF110", "18DAF010"),
        ("18DAF110", "18daf110"),
        ("18DAF110", "7E8"),
        ("064100", "104100"),
        ("064100", "064101"),
        ("18310000", "18300000"),
        ("034104CC", "044104CC"),
        ("034104CC", "034105CC"),
        ("034104CC", "037F0178"),
        ("18DAF110#034104CC", "18DAF118#034104CC"),
        ("18DAF118#04410C", "18DAF110#04410C"),
        ("0441101388AAAAAA", "0441101388"),
        ("0441101388AAAAAA", "0441101388AAAAAAAÄ"),
        ("0441101388AAAAAA", "0441101388aaaaaa"),
        ("0441101388AAAAAA", "0441101388AAAAAA "),
        ("\n", "\r\n"),
        ("\n", "\n# hidden\n"),
    ] {
        assert!(FIXTURE.contains(before), "{before}");
        assert!(
            !emissions_log(FIXTURE.replacen(before, after, 1)),
            "{before} => {after}"
        );
    }
    let lines = FIXTURE.split_inclusive('\n').collect::<Vec<_>>();
    for i in 0..lines.len() {
        let mut bad = lines.clone();
        bad.remove(i);
        assert!(!emissions_log(bad.concat()), "missing {i}");
        let mut bad = lines.clone();
        bad.insert(i, lines[i]);
        assert!(!emissions_log(bad.concat()), "duplicate {i}");
    }
    assert!(!emissions_log(FIXTURE.trim_end().into()));
    assert!(!emissions_log(FIXTURE.repeat(30)));
    assert!(!emissions_log(format!("{FIXTURE}\n")));
}

#[test]
fn stop_before_during_and_after_emissions() {
    let stopped = std::sync::Arc::new(SurveyControl::default());
    stopped.stop();
    let mut peer = Peer::default();
    let (note, log) = exchange(&mut peer, Mode::Obd29(stopped.clone()));
    assert!(note.contains("Stopped by operator") && log.is_empty() && peer.fake.ops.is_empty());
    for serial in [true, false] {
        let r = crate::mongoose::emissions_capture(serial, true, stopped.clone());
        assert_eq!(r.note, "Stopped by operator");
        let r = crate::mongoose::emissions_capture(serial, false, Default::default());
        assert!(r.note.contains("confirmation"));
    }
    for (op, prior, expected) in [
        (13, 0, 0),
        (8, 0, 1),
        (12, 3, 3),
        (8, 6, 7),
        (12, 7, 7),
        (8, 7, 8),
        (14, 8, 8),
        (7, 8, 8),
        (5, 8, 8),
    ] {
        let c = std::sync::Arc::new(SurveyControl::default());
        let mut peer = Peer {
            stop: Some((c.clone(), op, prior)),
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Obd29(c.clone()));
        assert!(
            note.contains("Stopped by operator") && note.contains("Incomplete session"),
            "{op} {prior} {note}"
        );
        assert_eq!(peer.sent.len(), expected, "{note}");
        assert_eq!(c.progress() as usize, expected, "{note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]), "{note}");
        assert!(!emissions_log(annotated(note, log)));
    }
}
