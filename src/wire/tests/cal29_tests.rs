//! Synthetic raw 29-bit emissions ECU responses. No physical target implied.
use super::*;

#[derive(Default)]
struct Peer {
    fake: Fake,
    case: &'static str,
    sent: Vec<u8>,
    stop: Option<(std::sync::Arc<SurveyControl>, u16, usize)>,
}
// Functional requests are marked with the info type and physical CTS
// transmissions by destination. The peer never derives replies from the driver.
const ALL: &[u8] = &[0, 4, 0x10, 0x18, 6, 0x10, 4, 0x10, 0x18, 0];
const VIN_PLAN: &[u8] = &[0, 2, 0x10, 2, 0x10, 0];
const VIN_ALT: &[u8] = &[0, 2, 0x18, 2, 0x18, 0];
impl Peer {
    fn plan(&self) -> &[u8] {
        match self.case {
            "vin alternate" => VIN_ALT,
            case if case.starts_with("vin ") => VIN_PLAN,
            "numbers" | "eight" | "nine" => &[0, 6, 0],
            "ids" => &[0, 4, 0x10, 0x18, 4, 0x10, 0x18, 0],
            _ => ALL,
        }
    }
    fn frames(&self, op: u8) -> Vec<u8> {
        let mut frames = vec![];
        let n = self.sent.len();
        let kind = *self.sent.iter().rev().find(|&&x| x < 16).unwrap();
        let step = self.sent.iter().filter(|&&x| x < 16).count();
        let mut append = |src: u32, b: &[u8]| {
            let mut f = [0xaa; 8];
            f[..b.len()].copy_from_slice(b);
            let mut r = Fake::incoming(CAN, 0x18daf100 + src, &f);
            let t = 1_400_000 * step as u32 + 200 * n as u32 + frames.len() as u32;
            let t = if n > 5 {
                t + match self.case {
                    "five" | "stale" => 5_000_000,
                    "twelve" | "exhausted" => 11_999_800,
                    _ => 0,
                }
            } else {
                t
            };
            r[20..24].copy_from_slice(&t.to_le_bytes());
            frames.push(r);
        };
        if self.case.starts_with("vin ") {
            let provider = if self.case == "vin alternate" {
                0x18
            } else {
                0x10
            };
            // Each support window includes non-VIN responders. Only the single
            // provider should receive either physical CTS.
            match (kind, op) {
                (0, 0) => {
                    let mut sources = match self.case {
                        "vin eight" => (0x10..=0x17).collect::<Vec<_>>(),
                        "vin nine" => (0x10..=0x18).collect(),
                        _ => vec![0x10, 0x18],
                    };
                    if n == 6 {
                        sources.reverse();
                    }
                    for source in sources {
                        let supports_vin = match self.case {
                            "vin none" => false,
                            "vin both" => true,
                            _ => source == provider,
                        };
                        let mask = if supports_vin { 0x54 } else { 0x14 };
                        append(source, &[6, 0x49, 0, mask, 0, 0, 0]);
                    }
                }
                (2, 2) => {
                    append(provider, b"\x10\x14\x49\x02\x01SAL");
                    if self.case == "vin premature" {
                        append(provider, b"\x21LMAM738");
                    }
                }
                (2, src) if u32::from(src) == provider => {
                    let middle = match self.case {
                        "vin early" => b"\x21LMAMC32",
                        "vin late" => b"\x21MF1E40C",
                        "vin unknown" => b"\x21LMAM732",
                        _ => b"\x21LMAM738",
                    };
                    append(provider, middle);
                    append(provider, b"\x22A123456");
                }
                _ => panic!("unexpected VIN request"),
            }
            match (n, self.case) {
                (1, "vin tester") => frames[0][31] = 0xf1,
                (1, "vin broadcast") => frames[0][31] = 0xff,
                (1, "vin bits") => frames[0][28] |= 0x80,
                (1, "vin duplicate") => frames[1][31] = 0x10,
                (1, "vin silent") => frames.clear(),
                (2, "vin wrong source") => frames[0][31] = 0x18,
                (2, "vin length") => frames[0][33] = 19,
                (2, "vin service") => frames[0][34] = 0x62,
                (2, "vin type") => frames[0][35] = 4,
                (2, "vin count") => frames[0][36] = 2,
                (2, "vin make") => frames[0][37] = b'X',
                (2, "vin pending") => frames[0][32..36].copy_from_slice(&[3, 0x7f, 9, 0x78]),
                (2, "vin negative") => frames[0][32..36].copy_from_slice(&[3, 0x7f, 9, 0x31]),
                (3, "vin seq") => frames[0][32] = 0x22,
                (3, "vin cross source") => frames[1][31] = 0x18,
                (3, "vin lost frame") => {
                    frames.pop();
                }
                (3, "vin filler") => frames[1][39] = 0xff,
                (3, "vin lowercase") => frames[0][33] = b'l',
                (3, "vin reversed") => frames[1][20..24].copy_from_slice(&1u32.to_le_bytes()),
                (3, "vin boundary" | "vin overdue") => {
                    // First frame was stamped 2,800,400 us. ISO-TP CF must
                    // arrive within one second, inclusive.
                    let first = 3_800_400u32 + u32::from(self.case == "vin overdue");
                    frames[0][20..24].copy_from_slice(&first.to_le_bytes());
                    frames[1][20..24].copy_from_slice(&(first + 1).to_le_bytes());
                }
                (4, "vin switched") => frames[0][31] = 0x18,
                (5, "vin changed") => frames[1][39] = b'7',
                (6, "vin mask changed") => frames[0][35] ^= 1,
                (6, "vin moved") => frames[0][31] = 0x19,
                (6, "vin missing") => {
                    frames.remove(0);
                }
                _ => {}
            }
            return frames.into_iter().flatten().collect();
        }
        match (kind, op) {
            (0, 0) if matches!(self.case, "eight" | "nine") => {
                let max = if self.case == "eight" { 8 } else { 9 };
                for x in 0..max {
                    append(0x10 + x, &[6, 0x49, 0, 4, 0, 0, 0]);
                }
            }
            (6, 6) if self.case == "eight" => {
                for x in 0..8 {
                    append(0x10 + x, &[7, 0x49, 6, 1, 1, 2, 3, x as u8]);
                }
            }
            (0, 0) => {
                let (a, b) = match self.case {
                    "unsupported" => (0, 0),
                    "numbers" => (4, 4),
                    "ids" => (16, 16),
                    "unadvertised" => (20, 4),
                    _ => (20, 16),
                };
                for (src, m) in [(0x10, a), (0x18, b)] {
                    append(src, &[6, 0x49, 0, m, 0, 0, 0]);
                }
            }
            (4, 4) => {
                for (src, prefix) in [(0x10, b'A'), (0x18, b'B')] {
                    append(src, &[0x10, 19, 0x49, 4, 1, prefix, b'0', b'1']);
                }
                if self.case == "premature" {
                    append(0x10, &[0x21, 0, 0, 0, 0, 0, 0, 0]);
                }
            }
            (4, 0x10) => {}
            (4, 0x18) => {
                for src in [0x10, 0x18] {
                    append(src, b"\x212345678");
                }
                for src in [0x18, 0x10] {
                    append(src, b"\x229ABCDE");
                }
            }
            (6, 6) if self.case == "numbers" => {
                for x in [0x10, 0x18] {
                    append(x, &[7, 0x49, 6, 1, 0, 0, 1, x as u8]);
                }
            }
            (6, 6) => {
                let waits = match self.case {
                    "fifth" => 5,
                    "exhausted" | "four" | "twelve" => 4,
                    _ => 1,
                };
                for _ in 0..waits {
                    append(0x10, &[3, 0x7f, 9, 0x78]);
                }
                if self.case != "silent" {
                    append(0x10, &[0x10, 11, 0x49, 6, 2, 0, 0, 1]);
                }
            }
            (6, 0x10) => append(0x10, &[0x21, 2, 3, 4, 5, 6]),
            _ => panic!("invalid CTS"),
        }
        match (n, self.case) {
            (1, "tester") => frames[0][31] = 0xf1,
            (1, "high bits") => frames[0][28] |= 0x80,
            (1, "no mask") => frames.clear(),
            (2, "wrong source") => frames[0][31] = 0x20,
            (2, "wrong count") => frames[0][36] = 5,
            (2, "wrong service") => frames[0][34] = 0x41,
            (2, "pending ID") => frames[0][32..36].copy_from_slice(&[3, 0x7f, 9, 0x78]),
            (2, "duplicate") => frames[1][31] = 0x10,
            (4, "incomplete") => {
                frames.pop();
            }
            (4, "wrong CF") => frames[0][32] = 0x22,
            (4, "malformed") => frames[0][34] = 0,
            (5, "negative") => frames[0][35] = 0x31,
            (5, "unknown pending") => frames[0][31] = 0x18,
            (5, "five" | "stale" | "twelve" | "exhausted") => {
                let gap = if frames.len() == 2 {
                    5_000_000
                } else {
                    3_000_000
                };
                let last = frames.len() - 1;
                for (i, row) in frames.iter_mut().enumerate() {
                    let extra = u32::from(i == last && matches!(self.case, "stale" | "exhausted"));
                    row[20..24]
                        .copy_from_slice(&(4_201_000u32 + i as u32 * gap + extra).to_le_bytes());
                }
            }
            (5, "CVN count") => frames[1][36] = 3,
            (7, "changed") => frames[0][37] = b'Z',
            (10, "mask changed") => frames[0][35] ^= 1,
            (10, "mask missing") => {
                frames.pop();
            }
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
                    [
                        0x18,
                        0xdb,
                        0x33,
                        0xf1,
                        2,
                        9,
                        info @ (0 | 2 | 4 | 6),
                        0,
                        0,
                        0,
                        0,
                        0,
                    ] => *info,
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
                assert_eq!(marker, self.plan()[self.sent.len()]);
                self.sent.push(marker);
                self.fake.ops.push(op);
                let mut rx = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
                let mut tx = hex("1400f251000001050a000b0001000000060100001c0a5c00");
                rx[10..12].copy_from_slice(&b[10..12]);
                tx[10..12].copy_from_slice(&b[10..12]);
                if marker == 0x10 && matches!(self.case, "stale CTS" | "vin stale CTS") {
                    tx[10] ^= 1;
                }
                if (marker == 0x18 && self.case == "unconfirmed CTS")
                    || (marker == 0x10 && self.case == "vin unconfirmed CTS")
                {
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
                if matches!(self.case, "split" | "vin split") {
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
    let (note, log) = exchange(&mut peer, Mode::Cal29(Default::default()));
    assert!(
        peer.fake.ops.ends_with(&[14, 7, 5]),
        "{case}: {:?}",
        peer.fake.ops
    );
    (note, log, peer.sent)
}

fn annotated(note: String, log: String) -> String {
    crate::annotate_scan(log, note, "cal29".into(), 2008)
}

fn check(note: &str, log: String, sent: &[u8]) {
    assert_eq!(sent, ALL, "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    let log = annotated(note.to_string(), log);
    assert!(crate::cal29_log(log.clone()), "{log}");
    let a = crate::inspect_log(log, false);
    assert_eq!((a.damaged, a.skipped, a.truncated), (0, 0, false));
    assert_eq!(a.calibrations.len(), 2);
    for (src, id) in [
        ("hs0 18DAF110", "A0123456789ABCDE"),
        ("hs0 18DAF118", "B0123456789ABCDE"),
    ] {
        let r = a.calibrations.iter().find(|r| r.source == src).unwrap();
        assert_eq!(r.identifiers, [id]);
        assert!(!r.paired);
        if src.ends_with("10") {
            assert_eq!(r.cvns, ["00000102", "03040506"]);
        } else {
            assert!(r.cvns.is_empty());
        }
    }
}
#[test]
fn interleaved_ids_pending_and_split_cvn() {
    for case in ["", "four", "five", "twelve", "split", "concurrent"] {
        let (note, log, sent) = run(case);
        check(&note, log, &sent);
    }
}
#[test]
fn only_advertised_types() {
    let (note, log, sent) = run("eight");
    assert_eq!(sent, [0, 6, 0], "{note}");
    let log = annotated(note, log);
    assert!(crate::cal29_log(log.clone()));
    assert_eq!(crate::inspect_log(log, false).calibrations.len(), 8);

    for case in ["ids", "numbers"] {
        let (note, log, _) = run(case);
        assert!(!note.contains("ncomplete"), "{note}");
        let log = annotated(note, log);
        assert!(crate::cal29_log(log.clone()));
        let rows = crate::inspect_log(log, false).calibrations;
        assert_eq!(rows.len(), 2);
        for r in rows {
            assert_eq!(r.identifiers.len(), usize::from(case == "ids"));
            assert_eq!(r.cvns.len(), usize::from(case == "numbers"));
            assert!(!r.paired);
        }
    }
}
#[test]
fn unexpected_answers_stop_requests() {
    for (limit, cases) in [
        (
            1,
            &["tester", "high bits", "unsupported", "nine", "no mask"][..],
        ),
        (
            2,
            &[
                "premature",
                "wrong source",
                "wrong count",
                "wrong service",
                "duplicate",
                "pending ID",
                "unadvertised",
            ],
        ),
        (3, &["stale CTS"]),
        (
            4,
            &["unconfirmed CTS", "wrong CF", "incomplete", "malformed"],
        ),
        (
            5,
            &[
                "fifth",
                "silent",
                "negative",
                "unknown pending",
                "stale",
                "exhausted",
                "CVN count",
            ],
        ),
        (9, &["changed"]),
        (10, &["mask changed", "mask missing"]),
    ] {
        for case in cases {
            let (note, log, sent) = run(case);
            assert!(note.contains("Incomplete session"), "{case}: {note}");
            assert!(sent.len() <= limit, "{case}: {sent:?}");
            assert!(!crate::cal29_log(annotated(note, log)), "{case}");
        }
    }
}

#[test]
fn consent_stop_and_cleanup() {
    for serial in [false, true] {
        let r = crate::cal29_capture(serial, false, Default::default());
        assert!(r.note.contains("confirmation") && r.log.is_empty());
    }
    for (op, prior, expected) in [
        (13, 0, 0),
        (8, 0, 1),
        (8, 1, 2),
        (8, 2, 3),
        (8, 4, 5),
        (8, 6, 7),
        (14, 10, 10),
        (7, 10, 10),
        (5, 10, 10),
    ] {
        let c = std::sync::Arc::new(SurveyControl::default());
        let mut peer = Peer {
            stop: Some((c.clone(), op, prior)),
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Cal29(c));
        assert!(
            note.contains("Stopped by operator") && note.contains("Incomplete session"),
            "{op} {prior} {note}"
        );
        assert_eq!(peer.sent.len(), expected, "{note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        assert!(!crate::cal29_log(annotated(note, log)));
    }
    for op in [14, 7, 5] {
        let mut peer = Peer::default();
        peer.fake.fail_at = op;
        let (note, log) = exchange(&mut peer, Mode::Cal29(Default::default()));
        assert!(note.contains("Cleanup incomplete"));
        assert!(!crate::cal29_log(annotated(note, log)));
    }
}

#[test]
#[ignore = "Runs five real-time response windows on a virtual serial port"]
fn serial_stream() {
    let (note, log, sent) = serial_exchange("", Mode::Cal29(Default::default()));
    check(&note, log, &sent);
}

fn serial_exchange(case: &'static str, mode: Mode) -> (String, String, Vec<u8>) {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(14)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer {
            case,
            ..Default::default()
        };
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
            let delayed = word(&bytes, 8) == 8 && peer.sent.last() == Some(&6);
            for chunk in peer.fake.queue.drain(..) {
                if delayed {
                    // Hold back the first CVN frame past the ordinary window.
                    // Only the 7F 09 78 indication should extend that window.
                    let (early, late) = chunk.split_at(chunk.len() - 40);
                    assert_eq!(
                        &early[early.len() - 8..early.len() - 4],
                        &[3, 0x7f, 9, 0x78]
                    );
                    tty.write_all(early).unwrap();
                    std::thread::sleep(Duration::from_millis(1600));
                    tty.write_all(late).unwrap();
                    continue;
                }
                tty.write_all(&chunk).unwrap()
            }
            if word(&bytes, 8) == 5 {
                break;
            }
        }
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        (tty, peer.sent)
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, mode);
    let (_tty, sent) = other.join().unwrap();
    (note, log, sent)
}

const VIN_LOG: &str = include_str!("../../../tests/fixtures/vin29.log");

fn vin_log(note: String, log: String) -> String {
    crate::annotate_scan(log, note, "vin29".into(), 2008)
}

fn check_vin((note, log, sent): (String, String, Vec<u8>), case: &str) {
    let alternate = case == "vin alternate";
    let source = if alternate {
        "hs0 18DAF118"
    } else {
        "hs0 18DAF110"
    };
    let (year, vin, engine) = match case {
        "vin early" => (2002, "SALLMAMC32A123456", "3.0 Td6"),
        "vin late" => (2012, "SALMF1E40CA123456", "5.0 V8 SC"),
        _ => (2008, "SALLMAM738A123456", "3.6 TDV8"),
    };
    assert_eq!(
        sent,
        if alternate { VIN_ALT } else { VIN_PLAN },
        "{case}: {note}"
    );
    assert!(!note.contains("ncomplete"), "{case}: {note}");
    let tagged = vin_log(note, log);
    assert!(crate::vin29_log(tagged.clone()), "{case}: {tagged}");
    assert!(!crate::cal29_log(tagged.clone()));
    assert!(crate::vehicle_match(tagged.clone()).is_none());
    let a = crate::analyze(tagged);
    assert_eq!((a.damaged, a.skipped, a.truncated), (0, 0, false));
    assert_eq!(a.packets.len(), if case == "vin eight" { 18 } else { 6 });
    assert_eq!(a.vins, [vin]);
    assert!(a.calibrations.is_empty() && a.faults.is_empty() && a.samples.is_empty());
    let search = a.vin_search.unwrap();
    assert!(search.step.is_none() && !search.reason.is_empty());
    assert_eq!(search.source.as_deref(), Some(source));
    let p = search.profile.unwrap();
    assert_eq!((p.year, p.engine.as_str()), (year, engine));
}

fn run_vin(case: &'static str) -> (String, String, Vec<u8>) {
    let mut peer = Peer {
        case,
        ..Default::default()
    };
    let c = std::sync::Arc::new(SurveyControl::default());
    let (note, log) = exchange(&mut peer, Mode::Vin29(c.clone()));
    assert!(
        peer.fake.ops.ends_with(&[14, 7, 5]),
        "{case}: {:?}",
        peer.fake.ops
    );
    // Flow control is a transport step and does not advance the read counter.
    assert_eq!(
        c.progress() as usize,
        peer.sent.iter().filter(|&&m| m < 16).count()
    );
    (note, log, peer.sent)
}

#[test]
#[ignore = "Runs four real-time VIN windows on a virtual serial port"]
fn vin29_serial_stream() {
    check_vin(
        serial_exchange("vin split", Mode::Vin29(Default::default())),
        "vin split",
    );
}

#[test]
fn vin29_rechecks_provider_and_masks_before_profile() {
    for case in [
        "vin split",
        "vin eight",
        "vin alternate",
        "vin early",
        "vin late",
        "vin boundary",
    ] {
        check_vin(run_vin(case), case);
    }
}

fn rejected_vin(log: String) {
    assert!(!crate::vin29_log(log.clone()), "{log}");
    let a = crate::analyze(log);
    assert!(a.vin_search.and_then(|s| s.profile).is_none());
}

#[test]
fn vin29_invalid_replies_stop_before_any_further_traffic() {
    for (limit, cases) in [
        (
            1,
            &[
                "vin none",
                "vin both",
                "vin silent",
                "vin tester",
                "vin broadcast",
                "vin bits",
                "vin duplicate",
                "vin nine",
            ][..],
        ),
        (
            2,
            &[
                "vin wrong source",
                "vin length",
                "vin service",
                "vin type",
                "vin count",
                "vin make",
                "vin pending",
                "vin negative",
                "vin premature",
            ],
        ),
        (
            3,
            &[
                "vin seq",
                "vin cross source",
                "vin lost frame",
                "vin filler",
                "vin lowercase",
                "vin unknown",
                "vin reversed",
                "vin overdue",
                "vin stale CTS",
                "vin unconfirmed CTS",
            ],
        ),
        (4, &["vin switched"]),
        (5, &["vin changed"]),
        (6, &["vin mask changed", "vin moved", "vin missing"]),
    ] {
        for case in cases {
            let (note, log, sent) = run_vin(case);
            assert!(note.contains("Incomplete session"), "{case}: {note}");
            assert_eq!(sent, &VIN_PLAN[..limit], "{case}: {note}");
            rejected_vin(vin_log(note, log));
        }
    }
}

#[test]
fn vin29_stop_and_cleanup_invalidate_even_rechecked_vins() {
    for serial in [false, true] {
        let c = std::sync::Arc::new(SurveyControl::default());
        let denied = crate::vin29_capture(serial, false, c.clone());
        assert!(denied.log.is_empty() && denied.note.contains("confirmation"));
        c.stop();
        let stopped = crate::vin29_capture(serial, true, c);
        assert!(stopped.log.is_empty() && stopped.note.contains("Stopped by operator"));
    }
    for (op, prior, expected) in [
        (13, 0, 0),
        (8, 0, 1),
        (8, 1, 2),
        (8, 2, 3),
        (8, 3, 4),
        (8, 4, 5),
        (8, 5, 6),
        (14, 6, 6),
        (7, 6, 6),
        (5, 6, 6),
    ] {
        let c = std::sync::Arc::new(SurveyControl::default());
        let mut peer = Peer {
            case: "vin stop",
            stop: Some((c.clone(), op, prior)),
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Vin29(c));
        assert!(
            note.contains("Stopped by operator") && note.contains("Incomplete session"),
            "{op} {prior}: {note}"
        );
        assert_eq!(peer.sent, &VIN_PLAN[..expected], "{op} {prior}: {note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        rejected_vin(vin_log(note, log));
    }
    for op in [14, 7, 5] {
        let mut peer = Peer {
            case: "vin cleanup",
            ..Default::default()
        };
        peer.fake.fail_at = op;
        let (note, log) = exchange(&mut peer, Mode::Vin29(Default::default()));
        assert!(note.contains("Cleanup incomplete"));
        assert_eq!(peer.sent, VIN_PLAN);
        rejected_vin(vin_log(note, log));
    }
}

#[test]
fn vin29_dedicated_grant_requires_complete_canonical_replay() {
    assert!(crate::vin29_log(VIN_LOG.into()));
    assert!(!crate::cal29_log(VIN_LOG.into()));
    assert!(crate::vehicle_match(VIN_LOG.into()).is_none());
    assert!(
        crate::inspect_log(VIN_LOG.into(), true)
            .vin_search
            .is_none()
    );
    rejected_vin(include_str!("../../../tests/fixtures/cal29.log").replace("cal29", "vin29"));
    for (from, to) in [
        ("vin29", "identify"),
        ("vin29", "cal29"),
        ("\"incomplete\":false", "\"incomplete\":true"),
        ("\"operator_stop\":false", "\"operator_stop\":true"),
        ("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        ("hs0", "ms0"),
        ("18DAF110", "18DAF1FF"),
        ("06490054", "06490014"),
        ("06490014", "06490054"),
        ("101449020153414C", "101349020153414C"),
        ("101449020153414C", "101449020253414C"),
        ("101449020153414C", "101449020158414C"),
        ("2241313233343536", "2241313233343537"),
        ("2241313233343536", "2341313233343536"),
        ("\n", "\r\n"),
    ] {
        assert!(VIN_LOG.contains(from), "{from}");
        rejected_vin(VIN_LOG.replacen(from, to, 1));
    }
    // A changed pair of masks must not hide a second advertiser or the lack of one.
    rejected_vin(VIN_LOG.replace("06490054", "06490014"));
    rejected_vin(VIN_LOG.replace("06490014", "06490054"));
    let lines = VIN_LOG.split_inclusive('\n').collect::<Vec<_>>();
    for i in 1..lines.len() {
        let mut short = lines.clone();
        short.remove(i);
        rejected_vin(short.concat());
        let mut duplicate = lines.clone();
        duplicate.insert(i, lines[i]);
        rejected_vin(duplicate.concat());
    }
    rejected_vin(VIN_LOG.trim_end().into());
}
