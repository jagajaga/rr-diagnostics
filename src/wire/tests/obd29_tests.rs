//! Synthetic raw 29-bit emissions ECU responses. No physical target implied.
use super::*;
use std::sync::Arc;

#[derive(Default)]
struct Peer {
    fake: Fake,
    case: &'static str,
    sent: Vec<u8>,
    stop: Option<(std::sync::Arc<SurveyControl>, u16, usize)>,
    stop_recording: Option<(Arc<MonitorControl>, u16, usize)>,
}

impl Peer {
    fn frames(&self, pid: u8) -> Vec<Vec<u8>> {
        let n = self.sent.len();
        let mut frames = vec![];
        let mut append = |source: u32, bytes: &[u8]| {
            let mut pci = [0xaa; 8];
            pci[..bytes.len()].copy_from_slice(bytes);
            let mut b = Fake::incoming(CAN, 0x18daf100 + source, &pci);
            let ticks = if self.case == "recording overdue" && n == 3 {
                61_400_000
            } else {
                1_400_000 * n as u32 + frames.len() as u32
            };
            b[20..24].copy_from_slice(&ticks.to_le_bytes());
            frames.push(b);
        };
        match self.case {
            case if case.starts_with("ready ") => {
                readiness_replies(case, pid, append);
                match (case, n) {
                    ("ready missing", 4) => {
                        frames.pop();
                    }
                    ("ready duplicate", 4) => frames[1][31] = frames[0][31],
                    ("ready short 01", 4) | ("ready short 41", 7) => frames[0][32] = 5,
                    ("ready long 30", 5) => frames[0][32] = 4,
                    ("ready short 31", 6) | ("ready short 4d", 8) | ("ready short 4e", 9) => {
                        frames[0][32] = 3
                    }
                    ("ready unadvertised", 5) => frames[0][31] = 0x18,
                    ("ready pending", 6) => frames[0][32..36].copy_from_slice(&[3, 0x7f, 1, 0x78]),
                    ("ready wrong pid", 7) => frames[0][34] = 1,
                    ("ready reversed", 8) => frames[0][20..24].fill(0),
                    ("ready changed 40", 10)
                    | ("ready changed 20", 11)
                    | ("ready changed 00", 12) => frames[0][35] ^= 1,
                    _ => {}
                }
                return frames;
            }
            case if case.starts_with("scale ") => {
                // Source 10 uses the J1979 B60/B61 examples. In mixed mode
                // 18 reports zero selectors, 19 has selectors without the
                // measurements and 1A measures both without selectors.
                let mixed = case == "scale mixed";
                let disjoint = case == "scale disjoint";
                match pid {
                    0 => {
                        append(0x10, &[6, 0x41, 0, 0, 0x21, 0, u8::from(!disjoint)]);
                        if mixed {
                            append(0x18, &[6, 0x41, 0, 0, 0x21, 0, 1]);
                            append(0x1a, &[6, 0x41, 0, 0, 0x21, 0, 0]);
                        }
                        if mixed || disjoint {
                            append(0x19, &[6, 0x41, 0, 0, 0, 0, 1]);
                        }
                    }
                    0x20 | 0x40 => {
                        let mask = match (pid, case) {
                            (0x20, _) => [0, 0, 0, 1],
                            (_, "scale map") => [0, 2, 0, 0],
                            (_, "scale maf") => [0, 1, 0, 0],
                            _ => [0, 3, 0, 0],
                        };
                        let bytes = [6, 0x41, pid, mask[0], mask[1], mask[2], mask[3]];
                        if !disjoint {
                            append(0x10, &bytes);
                        }
                        if mixed {
                            append(0x18, &bytes);
                        }
                        if mixed || disjoint {
                            append(0x19, &bytes);
                        }
                    }
                    0x4f | 0x50 => {
                        assert!(!disjoint);
                        if mixed {
                            append(0x19, &[6, 0x41, pid, 15, 0, 0, 0]);
                        }
                        if pid == 0x4f {
                            append(0x10, &[6, 0x41, pid, 0, 0, 0, 77]);
                        } else {
                            append(0x10, &[6, 0x41, pid, 100, 0, 0, 0]);
                        }
                        if mixed {
                            append(0x18, &[6, 0x41, pid, 0, 0, 0, 0]);
                        }
                    }
                    11 | 16 => {
                        let data: &[u8] = if pid == 11 {
                            &[3, 0x41, 11, 0x7f]
                        } else {
                            &[4, 0x41, 16, 0xe2, 0x90]
                        };
                        // Deliberately different order from the selector replies.
                        if mixed {
                            append(0x18, data);
                            append(0x1a, data);
                        }
                        append(0x10, data);
                    }
                    _ => panic!("unexpected scale plan PID {pid:02X}"),
                }
                match (case, n) {
                    ("scale short map", 4) | ("scale short maf", 5) => frames[0][32] = 5,
                    ("scale wrong source", 4) => frames[0][31] = 0x18,
                    ("scale missing", 5) => frames.clear(),
                    ("scale reserved", 5) => frames[0][36] = 1,
                    ("scale changed maf", 8 | 38) if pid == 0x50 => frames[0][35] ^= 1,
                    ("scale changed map", 9 | 39) if pid == 0x4f => frames[0][38] ^= 1,
                    ("scale changed other", 9 | 39) if pid == 0x4f => frames[0][35] ^= 1,
                    _ => {}
                }
                return frames;
            }
            "recording" | "recording overdue" => {
                match pid {
                    0 => append(0x10, &[6, 0x41, 0, 0, 0x30, 0, 0]),
                    11 => append(0x10, &[3, 0x41, 11, 150 + (n as u8 - 2) / 2]),
                    12 => {
                        let rpm = 1800 + 10 * ((n as u16 - 3) / 2);
                        let [a, b] = (rpm * 4).to_be_bytes();
                        append(0x10, &[4, 0x41, 12, a, b]);
                    }
                    _ => panic!("PID not advertised"),
                }
                return frames;
            }
            "recording limit" => {
                // All eight sources advertise just RPM from our numeric list.
                // Each continuation range still contains a supported PID.
                for src in 0x10..=0x17 {
                    match pid {
                        0 => append(src, &[6, 0x41, 0, 0, 0x10, 0, 1]),
                        0x20 => append(src, &[6, 0x41, pid, 0x80, 0, 0, 1]),
                        0x40 => append(src, &[6, 0x41, pid, 0, 0, 0, 1]),
                        12 => append(src, &[4, 0x41, 12, 0x1c, 0x20]),
                        _ => panic!("unexpected recording PID {pid:02X}"),
                    }
                }
                return frames;
            }
            "baro" => {
                match pid {
                    0 => append(0x10, &[6, 0x41, 0, 0, 0x20, 0, 1]),
                    0x20 => append(0x10, &[6, 0x41, 0x20, 0, 0, 0x20, 0]),
                    11 => append(0x10, &[3, 0x41, 11, 101]),
                    0x33 => append(0x10, &[3, 0x41, 0x33, 99]),
                    _ => panic!("unadvertised PID"),
                }
                return frames;
            }
            "higher range" if pid == 0x20 => {
                // Advertise a PID outside the read list and no range 40.
                append(0x10, &[6, 0x41, 0x20, 0x40, 0, 0, 0]);
                return frames;
            }
            "ranges empty" => {
                assert!(matches!(pid, 0 | 0x20 | 0x40));
                // Even if 60 is advertised, the plan ends with range 40.
                append(0x10, &[6, 0x41, pid, 0, 0, 0, 1]);
                return frames;
            }
            case if case.starts_with("ranges ") => {
                // Independent byte fixtures. The 10 and 18 sources have different
                // pressure references, 19 stops at 20, and 1A stops at 00.
                let all = matches!(case, "ranges maximum" | "ranges scaled maximum");
                let data: &[u8] = match pid {
                    0 => &[6, 0x41, 0, 0x18, 0x3b, 0, 0x11],
                    0x20 if case == "ranges scaled maximum" => &[6, 0x41, pid, 0xa0, 0, 0x20, 1],
                    0x33 if case == "ranges scaled maximum" => &[3, 0x41, pid, 98],
                    0x20 => &[6, 0x41, pid, 0xa0, 0, 0, 1],
                    0x40 if case == "ranges scaled maximum" => &[6, 0x41, pid, 0x40, 3, 0, 0x80],
                    0x40 => &[6, 0x41, pid, 0x40, 0, 0, 0x80],
                    0x4f if case == "ranges scaled maximum" => &[6, 0x41, pid, 0, 0, 0, 77],
                    0x50 if case == "ranges scaled maximum" => &[6, 0x41, pid, 100, 0, 0, 0],
                    4 => &[3, 0x41, pid, 204],
                    5 => &[3, 0x41, pid, 120],
                    11 => &[3, 0x41, pid, 166],
                    12 => &[4, 0x41, pid, 0x1c, 0x20],
                    13 => &[3, 0x41, pid, 72],
                    15 => &[3, 0x41, pid, 0x5e],
                    16 => &[4, 0x41, pid, 0x13, 0x88],
                    0x1c => &[3, 0x41, pid, 6],
                    0x21 => &[4, 0x41, pid, 0, 0],
                    0x23 | 0x59 => &[4, 0x41, pid, 0x08, 0x95],
                    0x42 => &[4, 0x41, pid, 0x33, 0xa5],
                    _ => panic!("out of plan PID {pid:02X}"),
                };
                if all {
                    for source in 0x10..=0x17 {
                        append(source, data);
                    }
                    return frames;
                }
                match pid {
                    0 => {
                        append(0x10, &[6, 0x41, 0, 0x18, 0x33, 0, 0x11]);
                        append(0x18, &[6, 0x41, 0, 0, 0x18, 0, 1]);
                        append(0x19, &[6, 0x41, 0, 0, 0, 0, 1]);
                        append(0x1a, &[6, 0x41, 0, 0, 8, 0, 0]);
                    }
                    0x20 => {
                        append(0x10, data);
                        append(0x18, &[6, 0x41, pid, 0, 0, 0, 1]);
                        append(0x19, &[6, 0x41, pid, 0x80, 0, 0, 0]);
                    }
                    0x40 => {
                        append(0x10, &[6, 0x41, pid, 0x40, 0, 0, 0]);
                        append(0x18, &[6, 0x41, pid, 0, 0, 0, 0x80]);
                    }
                    12 | 13 => {
                        append(if pid == 12 { 0x10 } else { 0x1a }, data);
                        append(0x18, data);
                    }
                    0x21 => {
                        append(0x10, data);
                        append(0x19, &[4, 0x41, pid, 1, 2]);
                    }
                    0x59 => append(0x18, data),
                    _ => append(0x10, data),
                }
                let first = &mut frames[0];
                match (case, n) {
                    ("ranges zero 20", 2) | ("ranges zero 40", 3) => first[35..39].fill(0),
                    ("ranges recording missing RPM", 27) => {
                        assert_eq!(pid, 12);
                        frames.pop();
                    }
                    ("ranges recording wrong absolute", 33) => first[31] = 0x10,
                    ("ranges recording changed 40", 34)
                    | ("ranges recording changed 20", 35)
                    | ("ranges recording changed 00", 36) => first[35] ^= 1,
                    ("ranges missing 20", 2) => {
                        frames.pop();
                    }
                    ("ranges new 20", 2) => first[31] = 0x1a,
                    ("ranges short 20", 2) | ("ranges short 40", 3) => first[32] = 5,
                    ("ranges new 40", 3) => first[31] = 0x19,
                    ("ranges wrong 40", 3) => first[34] = 0x20,
                    ("ranges long 1c", 11) => first[32] = 4,
                    ("ranges missing 21", 12) => {
                        frames.pop();
                    }
                    ("ranges short 21", 12)
                    | ("ranges short 23", 13)
                    | ("ranges short 42", 14)
                    | ("ranges short 59", 15) => first[32] = 3,
                    ("ranges wrong gauge", 13) | ("ranges wrong volts", 14) => first[31] = 0x18,
                    ("ranges wrong absolute", 15) => first[31] = 0x10,
                    ("ranges changed 40", 16)
                    | ("ranges changed 20", 17)
                    | ("ranges changed 00", 18) => first[35] ^= 1,
                    ("ranges moved 40", 16) | ("ranges moved 20", 17) | ("ranges moved 00", 18) => {
                        first[31] = 0x1b
                    }
                    _ => {}
                }
                return frames;
            }
            "none" => return frames,
            "all seven" | "intake missing" | "intake wide" => {
                for src in 0x10..=0x17 {
                    match pid {
                        0 => append(src, &[6, 0x41, 0, 0x18, 0x3b, 0, 0]),
                        12 | 16 => append(src, &[4, 0x41, pid, 1, 0]),
                        15 if src == 0x17 && self.case == "intake missing" => {}
                        15 if src == 0x17 && self.case == "intake wide" => {
                            append(src, &[4, 0x41, 15, 0x5e, 0]);
                        }
                        4 | 5 | 11 | 13 | 15 => append(src, &[3, 0x41, pid, 0x5e]),
                        _ => panic!("PID not advertised"),
                    }
                }
                return frames;
            }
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
            (1, "busy first") => first[32..36].copy_from_slice(&[3, 0x7f, 1, 0x21]),
            (1, "wrong size") => first[24] = 11,
            (1, "wrong index") => first[26] = 11,
            (1, "unknown op") => first[8] = 0x16,
            (1, "wrong bus") => first[7] = 0x15,
            (1, "11-bit") => first[17] = 0,
            (1, "other destination") => first[30] = 0xf0,
            (1, "tester") => first[31] = 0xf1,
            (1, "global") => first[31] = 0xff,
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
        if let Some((control, operation, sent)) = &self.stop_recording
            && op == *operation
            && self.sent.len() == *sent
        {
            control.stop();
        }
        match (node, op) {
            (DEVICE, 0x103) if self.case == "ranges cold" => {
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
    if case == "ranges cold" {
        peer.fake.fault = "bootloader state";
    }
    let (note, log) = exchange(&mut peer, Mode::Obd29(Default::default()));
    if case == "ranges cold" {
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
    assert_eq!(sent, [0, 0x20, 4, 5, 11, 12, 13, 16, 0x20, 0], "{note}");
    assert!(note.contains("default scales"));
    assert!(emissions_log(annotated(note, log)));
    let (note, log, sent) = run("eight");
    assert_eq!(sent, [0, 12, 0], "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    assert_eq!(crate::inspect_log(log, false).samples.len(), 8);
    let (note, _, sent) = run("support only");
    assert_eq!(sent, [0, 0]);
    assert!(note.contains("0 data requests"), "{note}");
}

#[test]
fn full_intake_plan_replays_all_seventy_two_rows() {
    let (note, log, sent) = run("all seven");
    assert_eq!(sent, [0, 4, 5, 11, 12, 13, 15, 16, 0], "{note}");
    assert!(
        note.contains("8 response addresses · 7 data requests"),
        "{note}"
    );
    let tagged = annotated(note, log);
    assert_eq!(tagged.lines().count(), 73);
    assert!(emissions_log(tagged.clone()));
    let a = crate::analyze(tagged.clone());
    assert_eq!(a.samples.len(), 56);
    let intake = &a.samples[40..48];
    for (i, sample) in intake.iter().enumerate() {
        assert_eq!(sample.source, format!("hs0 18DAF11{i}"));
        assert_eq!(sample.signal, "Intake air °C");
        assert_eq!(sample.value, 54.);
    }
    let missing = tagged
        .lines()
        .filter(|s| !s.contains("#03410F"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert!(!emissions_log(missing));
    assert!(!emissions_log(tagged.replacen("#03410F", "#04410F", 1)));
    assert!(!emissions_log(tagged.replacen("#03410F", "#044159", 1)));
    assert!(!emissions_log(tagged.replace("183B0000", "18390000")));
}

const RANGE_PLAN: [u8; 18] = [
    0, 0x20, 0x40, 4, 5, 11, 12, 13, 15, 16, 0x1c, 0x21, 0x23, 0x42, 0x59, 0x40, 0x20, 0,
];

#[test]
fn cold_ranges_bind_diesel_readings_to_the_advertising_sources() {
    let (note, log, sent) = run("ranges cold");
    assert_eq!(sent, RANGE_PLAN, "{note}");
    assert!(
        note.contains("4 response addresses · 12 data requests"),
        "{note}"
    );
    let tagged = annotated(note, log);
    assert!(emissions_log(tagged.clone()));
    let a = crate::analyze(tagged);
    assert_eq!((a.packets.len(), a.samples.len()), (33, 14));
    let compliance = a
        .packets
        .iter()
        .find(|p| p.bytes == [0x41, 0x1c, 6])
        .unwrap();
    assert_eq!(compliance.source, "hs0 18DAF110");
    assert!(
        compliance
            .description
            .as_deref()
            .is_some_and(|s| s.contains("EOBD"))
    );
    for (source, signal, value) in [
        ("hs0 18DAF110", "Intake air °C", 54.),
        ("hs0 18DAF110", "Distance with MIL km", 0.),
        ("hs0 18DAF119", "Distance with MIL km", 258.),
        ("hs0 18DAF110", "Fuel rail gauge kPa", 21970.),
        ("hs0 18DAF118", "Fuel rail absolute kPa", 21970.),
        ("hs0 18DAF110", "Voltage V", 13.221),
    ] {
        let values = a
            .samples
            .iter()
            .filter(|s| s.source == source && s.signal == signal)
            .map(|s| s.value)
            .collect::<Vec<_>>();
        assert_eq!(values, [value], "{source} {signal}");
    }
}

#[test]
fn complete_ranges_replay_at_the_bound_and_without_data_pids() {
    let (note, log, sent) = run("ranges maximum");
    assert_eq!(sent, RANGE_PLAN, "{note}");
    assert!(
        note.contains("8 response addresses · 12 data requests"),
        "{note}"
    );
    let tagged = annotated(note, log);
    assert_eq!(tagged.lines().count(), 145);
    assert!(emissions_log(tagged.clone()));
    assert_eq!(crate::analyze(tagged.clone()).samples.len(), 88);
    let extra = tagged.lines().last().unwrap().to_string();
    assert!(!emissions_log(format!("{tagged}{extra}\n")));
    let (note, log, sent) = run("ranges empty");
    assert_eq!(sent, [0, 0x20, 0x40, 0x40, 0x20, 0], "{note}");
    assert!(note.contains("0 data requests"), "{note}");
    let tagged = annotated(note, log);
    assert!(emissions_log(tagged.clone()));
    // Clearing both copies of the final extension bitmap keeps them
    // consistent but would leave an advertised range with no supported PID.
    assert!(!emissions_log(
        tagged.replace("#06414000000001", "#06414000000000")
    ));
    assert!(crate::analyze(tagged).samples.is_empty());
}

#[test]
fn bad_ranges_abort_without_another_request() {
    for (n, case) in [
        (2, "ranges missing 20"),
        (2, "ranges zero 20"),
        (2, "ranges new 20"),
        (2, "ranges short 20"),
        (3, "ranges zero 40"),
        (3, "ranges short 40"),
        (3, "ranges new 40"),
        (3, "ranges wrong 40"),
        (11, "ranges long 1c"),
        (12, "ranges missing 21"),
        (12, "ranges short 21"),
        (13, "ranges short 23"),
        (13, "ranges wrong gauge"),
        (14, "ranges short 42"),
        (14, "ranges wrong volts"),
        (15, "ranges short 59"),
        (15, "ranges wrong absolute"),
        (16, "ranges changed 40"),
        (16, "ranges moved 40"),
        (17, "ranges changed 20"),
        (17, "ranges moved 20"),
        (18, "ranges changed 00"),
        (18, "ranges moved 00"),
    ] {
        let (note, log, sent) = run(case);
        assert!(note.contains("Incomplete session"), "{case} {note}");
        assert_eq!(sent, &RANGE_PLAN[..n], "{case} {note}");
        assert!(!emissions_log(annotated(note, log)), "{case}");
    }
}

#[test]
fn range_replay_requires_every_window_source_and_read_in_order() {
    let (note, log, _) = run("ranges mixed");
    let tagged = annotated(note, log);
    assert!(emissions_log(tagged.clone()));
    for source in ["18DAF1F1", "18DAF1FF"] {
        assert!(
            !emissions_log(tagged.replace("18DAF110", source)),
            "{source}"
        );
    }
    for (old, new) in [
        ("064120A0000001", "064120A0000000"),
        ("06414040000000", "06414000000000"),
        ("06414000000080", "064140000000C0"),
        ("18DAF119#064120", "18DAF11A#064120"),
        ("18DAF118#064140", "18DAF119#064140"),
        ("18DAF110#03411C", "18DAF119#03411C"),
        ("18DAF110#044123", "18DAF118#044123"),
        ("18DAF118#044159", "18DAF110#044159"),
        ("03411C06", "04411C06"),
        ("04412100", "03412100"),
        ("04412308", "03412308"),
        ("04414233", "03414233"),
        ("04415908", "03415908"),
    ] {
        assert!(tagged.contains(old), "{old}");
        assert!(!emissions_log(tagged.replacen(old, new, 1)), "{old}");
    }
    let rows = tagged.split_inclusive('\n').collect::<Vec<_>>();
    for i in 1..rows.len() {
        let mut bad = rows.clone();
        bad.remove(i);
        assert!(!emissions_log(bad.concat()), "missing {i}");
        let mut bad = rows.clone();
        bad.insert(i, rows[i]);
        assert!(!emissions_log(bad.concat()), "duplicate {i}");
    }
    // Preserve valid source, length and ascending time, but swap the order
    // of two readings from the same responder.
    let bad = tagged
        .replace("#044123", "#0441FF")
        .replace("#044142", "#044123")
        .replace("#0441FF", "#044142");
    assert!(!emissions_log(bad));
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
                "global",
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
        (7, &["intake missing", "intake wide"]),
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
fn busy_first_keeps_the_other_reply_without_followup() {
    let (note, log, sent) = run("busy first");
    assert_eq!(sent, [0]);
    assert!(
        note.contains("Incomplete session") && note.contains("negative response 21"),
        "{note}"
    );
    assert!(
        log.contains("18DAF110#037F0121") && log.contains("18DAF118#064100"),
        "{log}"
    );
    assert!(!emissions_log(log));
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
    let (note, log, sent) = serial_exchange("", Mode::Obd29(Default::default()));
    check(&note, log, &sent);
}

fn serial_exchange(case: &'static str, mode: Mode) -> (String, String, Vec<u8>) {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(4)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer {
            case,
            ..Default::default()
        };
        for _ in 0..100 {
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
    let (note, log) = crate::mongoose::serial_survey_test(host, mode);
    let (_tty, sent) = other.join().unwrap();
    (note, log, sent)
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

const RECORDING: &str = include_str!("../../../tests/fixtures/telemetry29.log");

fn recorded(note: String, log: String) -> String {
    crate::annotate_scan(log, note, "telemetry29".into(), 2008)
}

fn record(case: &'static str) -> (String, String, Vec<u8>, Vec<crate::Reading>) {
    let c = Arc::new(MonitorControl::new());
    let mut peer = Peer {
        case,
        ..Default::default()
    };
    let (note, log) = exchange(&mut peer, Mode::Telemetry29(c.clone()));
    assert!(peer.fake.ops.ends_with(&[14, 7, 5]), "{case} {note}");
    let samples = c.drain();
    assert!(c.drain().is_empty());
    (note, log, peer.sent, samples)
}

fn check_recording(note: String, log: String, sent: &[u8], samples: &[crate::Reading]) {
    assert!(!note.contains("ncomplete"), "{note}");
    assert_eq!(sent, [vec![0], [11, 12].repeat(18), vec![0]].concat());
    assert_eq!(recorded(note, log), RECORDING);
    assert!(crate::telemetry29_log(RECORDING.into()));
    assert_eq!(samples.len(), 36);
    for (i, pair) in samples.chunks_exact(2).enumerate() {
        assert!(pair.iter().all(|s| s.source == "hs0 18DAF110"));
        assert_eq!(pair[0].signal, "MAP kPa (default scale)");
        assert_eq!(pair[0].value, 150. + i as f64);
        assert_eq!(pair[1].signal, "RPM");
        assert_eq!(pair[1].value, 1800. + 10. * i as f64);
    }
}

#[test]
fn telemetry29_round_trip() {
    let (note, log, sent, samples) = record("recording");
    check_recording(note, log, &sent, &samples);
}

#[test]
#[ignore = "Runs 38 real-time response windows on a virtual serial port"]
fn telemetry29_serial_stream() {
    let c = Arc::new(MonitorControl::new());
    let (note, log, sent) = serial_exchange("recording", Mode::Telemetry29(c.clone()));
    check_recording(note, log, &sent, &c.drain());
}

#[test]
fn telemetry29_full_rounds_and_source_identity() {
    let (note, log, sent, samples) = record("ranges mixed");
    let round = [4, 5, 11, 12, 13, 15, 16, 0x23, 0x42, 0x59];
    assert_eq!(
        sent,
        [vec![0, 0x20, 0x40], round.repeat(3), vec![0x40, 0x20, 0]].concat(),
        "{note}"
    );
    let tagged = recorded(note, log);
    assert!(crate::telemetry29_log(tagged.clone()));
    let a = crate::analyze(tagged.clone());
    assert_eq!(
        (a.packets.len(), a.samples.len(), samples.len()),
        (54, 36, 36)
    );
    for (r, s) in a.samples.iter().zip(&samples) {
        assert_eq!(
            (&r.source, &r.signal, r.time, r.value),
            (&s.source, &s.signal, s.time, s.value)
        );
    }
    for group in samples.chunks_exact(12) {
        assert_eq!(group[8].signal, "MAF g/s (default scale)");
        assert_eq!(group[9].signal, "Fuel rail gauge kPa");
        assert_eq!(group[9].source, "hs0 18DAF110");
        assert_eq!(group[10].signal, "Voltage V");
        assert_eq!(group[11].signal, "Fuel rail absolute kPa");
        assert_eq!(group[11].source, "hs0 18DAF118");
    }
    // Move one pressure reply to another source advertising that range
    // but not that PID. Keep the order, number of rows and times intact.
    assert!(!crate::telemetry29_log(tagged.replacen(
        "18DAF118#044159",
        "18DAF110#044159",
        1
    )));
    for (pid, replacement) in [
        ("0641404000", "064140C000"),
        ("064120A0", "064120B0"),
        ("06410018", "06410019"),
    ] {
        assert!(tagged.contains(pid));
        assert!(!crate::telemetry29_log(tagged.replacen(
            pid,
            replacement,
            1
        )));
    }

    let (note, log, sent, samples) = record("recording limit");
    assert_eq!(
        sent,
        [vec![0, 0x20, 0x40], vec![12; 36], vec![0x40, 0x20, 0]].concat(),
        "{note}"
    );
    let tagged = recorded(note, log);
    assert_eq!(tagged.lines().count(), 337);
    assert!(crate::telemetry29_log(tagged.clone()));
    assert_eq!(samples.len(), 288);
    for chunk in samples.chunks_exact(8) {
        for (i, r) in chunk.iter().enumerate() {
            assert_eq!(r.source, format!("hs0 18DAF11{i}"));
            assert_eq!(r.signal, "RPM");
        }
    }
    assert!(!crate::telemetry29_log(format!(
        "{tagged}{}\n",
        tagged.lines().last().unwrap()
    )));
}

#[test]
fn telemetry29_invalid_window_never_publishes_partial_samples() {
    for (case, windows, published) in [
        ("recording overdue", 3, 1),
        ("support only", 1, 0),
        ("ranges empty", 3, 0),
        ("nine", 1, 0),
        ("stale", 1, 0),
        ("power", 1, 0),
        ("wrong source", 2, 0),
        ("negative", 2, 0),
        ("backwards", 2, 0),
        ("intake missing", 7, 40),
        ("intake wide", 7, 40),
        ("ranges recording missing RPM", 27, 27),
        ("ranges recording wrong absolute", 33, 35),
        ("ranges recording changed 40", 34, 36),
        ("ranges recording changed 20", 35, 36),
        ("ranges recording changed 00", 36, 36),
    ] {
        let (note, log, sent, samples) = record(case);
        assert!(note.contains("Incomplete session"), "{case} {note}");
        assert_eq!(sent.len(), windows, "{case} {note}");
        assert_eq!(samples.len(), published, "{case} {note}");
        assert!(!crate::telemetry29_log(recorded(note, log)), "{case}");
    }
}

#[test]
fn telemetry29_replay_requires_its_own_complete_read() {
    assert!(crate::telemetry29_log(RECORDING.into()));
    assert!(!crate::telemetry29_log(
        FIXTURE.replace("obd29", "telemetry29")
    ));
    assert!(!emissions_log(RECORDING.replace("telemetry29", "obd29")));
    assert!(!crate::telemetry_log(
        RECORDING.replace("telemetry29", "monitor")
    ));
    for (from, to) in [
        ("telemetry29", "obd29"),
        ("telemetry29", "monitor"),
        ("\"incomplete\":false", "\"incomplete\":true"),
        ("\"operator_stop\":false", "\"operator_stop\":true"),
        ("\"cleanup_uncertain\":false", "\"cleanup_uncertain\":true"),
        ("\"missing_secondary\":0", "\"missing_secondary\":1"),
        ("53.200000", "61.400000"),
        ("2.800000", "1.400000"),
        ("4.200000", "2.799999"),
        ("hs0", "ms0"),
        ("18DAF110#04410C", "18DAF118#04410C"),
        ("06410000300000", "06410000100000"),
        ("03410B96", "04410B96"),
        ("04410C1C20", "0441211C20"),
        ("03410B96", "03411C96"),
        ("04410C1C20", "037F0178AA"),
        ("\n", "\r\n"),
    ] {
        assert!(RECORDING.contains(from), "{from}");
        assert!(
            !crate::telemetry29_log(RECORDING.replacen(from, to, 1)),
            "{from} -> {to}"
        );
    }
    let rows = RECORDING.split_inclusive('\n').collect::<Vec<_>>();
    for i in 0..rows.len() {
        let mut bad = rows.clone();
        bad.remove(i);
        assert!(!crate::telemetry29_log(bad.concat()), "missing {i}");
        let mut bad = rows.clone();
        bad.insert(i, rows[i]);
        assert!(!crate::telemetry29_log(bad.concat()), "duplicate {i}");
    }
    let mut short = rows;
    short.drain(2..4);
    assert!(
        !crate::telemetry29_log(short.concat()),
        "one fewer complete round"
    );
    assert!(!crate::telemetry29_log(RECORDING.trim_end().into()));
}

#[test]
fn telemetry29_consent_stop_and_cleanup() {
    for serial in [false, true] {
        let c = Arc::new(MonitorControl::new());
        let denied = crate::mongoose::telemetry29_capture(serial, false, c.clone());
        assert!(denied.log.is_empty() && denied.note.contains("confirmation"));
        assert!(c.begin());
        let reused = crate::mongoose::telemetry29_capture(serial, true, c);
        assert!(reused.log.is_empty() && !reused.note.is_empty());
    }
    let c = Arc::new(MonitorControl::new());
    c.stop();
    let mut peer = Peer::default();
    let (note, log) = exchange(&mut peer, Mode::Telemetry29(c));
    assert!(note.contains("Stopped by operator") && log.is_empty() && peer.fake.ops.is_empty());
    for (op, prior, expected) in [
        (13, 0, 0),
        (8, 0, 1),
        (12, 15, 15),
        (8, 36, 37),
        (8, 37, 38),
        (14, 38, 38),
        (7, 38, 38),
        (5, 38, 38),
    ] {
        let c = Arc::new(MonitorControl::new());
        let mut peer = Peer {
            case: "recording",
            stop_recording: Some((c.clone(), op, prior)),
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Telemetry29(c));
        assert!(
            note.contains("Stopped by operator") && note.contains("Incomplete session"),
            "{op} {prior} {note}"
        );
        assert_eq!(peer.sent.len(), expected, "{op} {prior} {note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]), "{note}");
        assert!(!crate::telemetry29_log(recorded(note, log)));
    }
    for op in [14, 7, 5] {
        let mut peer = Peer {
            case: "recording",
            ..Default::default()
        };
        peer.fake.fail_at = op;
        let (note, log) = exchange(&mut peer, Mode::Telemetry29(Default::default()));
        assert!(note.contains("Cleanup incomplete"), "{note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        assert!(!crate::telemetry29_log(recorded(note, log)));
    }
}

#[test]
fn telemetry29_elapsed_budget_prevents_another_request() {
    let c = MonitorControl::new();
    let mut peer = Peer::default();
    let err = link(&mut peer)
        .read_obd29(obd29::Job::Stream(&c, Instant::now()))
        .unwrap_err();
    assert!(err.contains("time limit"));
    assert!(peer.fake.ops.is_empty() && c.drain().is_empty());
}

const SCALE_FIXTURE: &str = include_str!("../../../tests/fixtures/scale29.log");
const SCALE_PLAN: [u8; 12] = [0, 0x20, 0x40, 0x4f, 0x50, 11, 16, 0x50, 0x4f, 0x40, 0x20, 0];

fn check_scaled_pair(map: &crate::Reading, maf: &crate::Reading, pressure: bool, flow: bool) {
    // Use the unrounded specification examples. 0xE290 is 58000.
    let (label, value) = if pressure {
        ("MAP kPa (PID 4F)", 127. * 770. / 255.)
    } else {
        ("MAP kPa (default scale)", 127.)
    };
    assert_eq!(map.signal, label);
    assert!((map.value - value).abs() < 1e-9, "{} {label}", map.source);
    let (label, value) = if flow {
        ("MAF g/s (PID 50)", 58000. * 1000. / 65535.)
    } else {
        ("MAF g/s (default scale)", 580.)
    };
    assert_eq!(maf.signal, label);
    assert!((maf.value - value).abs() < 1e-9, "{} {label}", maf.source);
}

fn check_scaled_snapshot((note, log, sent): (String, String, Vec<u8>)) {
    assert_eq!(sent, SCALE_PLAN, "{note}");
    let tagged = annotated(note, log);
    assert_eq!(tagged, SCALE_FIXTURE);
    assert!(emissions_log(tagged.clone()));
    let a = crate::analyze(tagged);
    assert_eq!(
        (a.packets.len(), a.samples.len(), a.damaged, a.skipped),
        (12, 2, 0, 0)
    );
    check_scaled_pair(&a.samples[0], &a.samples[1], true, true);
}

#[test]
#[ignore = "Runs 12 real-time response windows on a virtual serial port"]
fn scale29_serial_stream() {
    check_scaled_snapshot(serial_exchange(
        "scale both",
        Mode::Obd29(Default::default()),
    ));
}

#[test]
fn scale29_snapshot_and_single_selector_rounds() {
    check_scaled_snapshot(run("scale both"));
    for (case, selectors) in [
        ("scale map", vec![0x4f]),
        ("scale maf", vec![0x50]),
        ("scale disjoint", vec![]),
    ] {
        let (note, log, sent, samples) = record(case);
        let mut plan = vec![0, 0x20, 0x40];
        plan.extend_from_slice(&selectors);
        plan.extend([11, 16].repeat(if selectors.is_empty() { 18 } else { 17 }));
        plan.extend_from_slice(&selectors);
        plan.extend([0x40, 0x20, 0]);
        assert_eq!(sent, plan, "{case} {note}");
        let tagged = recorded(note, log);
        assert!(crate::telemetry29_log(tagged.clone()), "{case}");
        let replay = crate::analyze(tagged);
        assert_eq!(samples.len(), if selectors.is_empty() { 36 } else { 34 });
        assert_eq!(samples.len(), replay.samples.len());
        for rows in [&samples, &replay.samples] {
            for pair in rows.chunks_exact(2) {
                check_scaled_pair(&pair[0], &pair[1], case == "scale map", case == "scale maf");
            }
        }
    }
}

#[test]
fn scale29_mixed_source_stream_and_replay_stay_separate() {
    let (note, log, sent, samples) = record("scale mixed");
    assert_eq!(
        sent,
        [&SCALE_PLAN[..5], &[11, 16].repeat(16)[..], &SCALE_PLAN[7..]].concat(),
        "{note}"
    );
    let tagged = recorded(note, log);
    assert!(crate::telemetry29_log(tagged.clone()));
    let replay = crate::analyze(tagged.clone());
    assert_eq!((samples.len(), replay.samples.len()), (96, 96));
    for (s, r) in samples.iter().zip(&replay.samples) {
        assert_eq!(
            (&s.source, &s.signal, s.value, s.time),
            (&r.source, &r.signal, r.value, r.time)
        );
    }
    for group in samples.chunks_exact(6) {
        for (i, source) in ["hs0 18DAF118", "hs0 18DAF11A", "hs0 18DAF110"]
            .iter()
            .enumerate()
        {
            assert_eq!(group[i].source, *source);
            assert_eq!(group[i + 3].source, *source);
            check_scaled_pair(&group[i], &group[i + 3], i == 2, i == 2);
        }
    }
    // A selector-only source must still answer a functional selector request.
    for prefix in ["18DAF119#06414F", "18DAF119#064150", "18DAF118#064150"] {
        let missing: String = tagged
            .split_inclusive('\n')
            .filter(|l| !l.contains(prefix))
            .collect();
        assert_ne!(missing, tagged);
        assert!(!crate::telemetry29_log(missing));
        assert!(!crate::telemetry29_log(tagged.replacen(
            prefix,
            "18DAF11A#064150",
            1
        )));
    }
}

#[test]
fn scale29_invalid_window_stops_before_more_requests() {
    for (case, window) in [
        ("scale short map", 4),
        ("scale wrong source", 4),
        ("scale short maf", 5),
        ("scale missing", 5),
        ("scale reserved", 5),
        ("scale changed maf", 8),
        ("scale changed map", 9),
        ("scale changed other", 9),
    ] {
        let (note, log, sent) = run(case);
        assert!(note.contains("Incomplete session"), "{case} {note}");
        assert_eq!(sent, &SCALE_PLAN[..window], "{case} {note}");
        assert!(!emissions_log(annotated(note, log)));
        let (note, log, sent, samples) = record(case);
        assert!(note.contains("Incomplete session"), "{case} {note}");
        assert_eq!(
            sent.len(),
            if window <= 5 { window } else { window + 30 },
            "{case}"
        );
        assert_eq!(samples.len(), if window <= 5 { 0 } else { 32 }, "{case}");
        assert!(!crate::telemetry29_log(recorded(note, log)));
    }
}

#[test]
fn scale29_replay_requires_consistent_advertised_configuration() {
    for (from, to) in [
        ("06414000030000", "06414000020000"),
        ("06414000030000", "06414000010000"),
        ("06414F", "05414F"),
        ("064150", "074150"),
        ("06415064000000", "06415064010000"),
        ("06415064000000", "06415064000100"),
        ("06415064000000", "06415064000001"),
    ] {
        assert_eq!(SCALE_FIXTURE.matches(from).count(), 2);
        assert!(
            !emissions_log(SCALE_FIXTURE.replace(from, to)),
            "{from} -> {to}"
        );
    }
    for (from, to) in [
        ("06414F0000004D", "06414F0000004E"),
        ("06414F0000004D", "06414F0100004D"),
        ("06415064000000", "06415065000000"),
    ] {
        assert!(!emissions_log(SCALE_FIXTURE.replacen(from, to, 1)));
    }
    for pid in ["06414F", "064150"] {
        let missing: String = SCALE_FIXTURE
            .split_inclusive('\n')
            .filter(|l| !l.contains(pid))
            .collect();
        assert!(!emissions_log(missing));
    }
}

#[test]
fn scale29_maximum_snapshot_response_count() {
    let (note, log, sent) = run("ranges scaled maximum");
    assert_eq!(
        sent,
        [
            &SCALE_PLAN[..5],
            &RANGE_PLAN[3..13],
            &[0x33],
            &RANGE_PLAN[13..15],
            &SCALE_PLAN[7..]
        ]
        .concat(),
        "{note}"
    );
    let tagged = annotated(note, log);
    assert_eq!(tagged.lines().count(), 185);
    assert!(emissions_log(tagged.clone()));
    let a = crate::analyze(tagged.clone());
    assert_eq!((a.packets.len(), a.samples.len()), (184, 96));
    assert!(!emissions_log(format!(
        "{tagged}{}\n",
        tagged.lines().last().unwrap()
    )));
}

const READINESS_PLAN: [u8; 12] = [
    0, 0x20, 0x40, 1, 0x30, 0x31, 0x41, 0x4d, 0x4e, 0x40, 0x20, 0,
];

fn readiness_replies(case: &str, pid: u8, mut append: impl FnMut(u32, &[u8])) {
    let data: &[u8] = match (pid, case) {
        (0, "ready since clear") => &[6, 0x41, 0, 0x80, 0, 0, 0],
        (0, "ready counters only") => &[6, 0x41, 0, 0, 0, 0, 1],
        (0x40, "ready counters only") => &[6, 0x41, pid, 0, 0x0c, 0, 0],
        (0x20, "ready distance") => &[6, 0x41, pid, 0, 0, 0x80, 0],
        (0 | 0x20, "ready cycle") => &[6, 0x41, pid, 0, 0, 0, 1],
        (0x40, "ready cycle") => &[6, 0x41, pid, 0x80, 0, 0, 0],
        // Also advertise MAP, MAF, both scale selectors and range 60.
        // None of those should be requested during a readiness check.
        (0, _) => &[6, 0x41, 0, 0x80, 0x21, 0, 1],
        (0x20, _) => &[6, 0x41, pid, 0, 1, 0x80, 1],
        (0x40, _) => &[6, 0x41, pid, 0x80, 0x0f, 0, 1],
        (1, _) => &[6, 0x41, 1, 0x82, 0x0f, 0xc9, 0x40],
        (0x30, _) => &[3, 0x41, pid, 9],
        (0x31, _) => &[4, 0x41, pid, 1, 2],
        (0x41, _) => &[6, 0x41, pid, 0, 0x0f, 0x81, 0x80],
        (0x4d, _) => &[4, 0x41, pid, 0, 11],
        (0x4e, _) => &[4, 0x41, pid, 2, 1],
        _ => panic!("unexpected readiness PID {pid:02X}"),
    };
    if case == "ready maximum" {
        for src in 0x10..=0x17 {
            append(src, data);
        }
        return;
    }
    // A second source supports only PID 01 and arrives in reverse order.
    let mixed = !matches!(
        case,
        "ready since clear" | "ready cycle" | "ready distance" | "ready counters only"
    );
    if mixed && pid == 1 {
        append(0x18, &[6, 0x41, 1, 0, 7, 1, 0]);
    }
    append(0x10, data);
    if mixed && pid == 0 {
        append(0x18, &[6, 0x41, 0, 0x80, 0, 0, 0]);
    }
}

fn readiness_run(case: &'static str) -> (String, String, Vec<u8>) {
    let mut peer = Peer {
        case,
        ..Default::default()
    };
    let control = Arc::new(SurveyControl::default());
    let (note, log) = exchange(&mut peer, Mode::Readiness29(control.clone()));
    assert_eq!(
        control.progress() as usize,
        peer.sent.len(),
        "{case} {note}"
    );
    assert!(peer.fake.ops.ends_with(&[14, 7, 5]), "{case} {note}");
    (note, log, peer.sent)
}

fn readiness_tag(note: String, log: String) -> String {
    crate::annotate_scan(log, note, "readiness29".into(), 2008)
}

fn readiness_pair((note, log, sent): (String, String, Vec<u8>)) -> String {
    assert_eq!(sent, READINESS_PLAN, "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    let tagged = readiness_tag(note, log);
    assert!(crate::readiness29_log(tagged.clone()));
    let a = crate::analyze(tagged.clone());
    assert_eq!(a.readiness.len(), 2);
    let primary = a
        .readiness
        .iter()
        .find(|r| r.source.ends_with("18DAF110"))
        .unwrap();
    let other = a
        .readiness
        .iter()
        .find(|r| r.source.ends_with("18DAF118"))
        .unwrap();
    assert_eq!((primary.mil, primary.dtc_count), (Some(true), Some(2)));
    assert_eq!((other.mil, other.dtc_count), (Some(false), Some(0)));
    assert_eq!(
        (primary.warm_ups, primary.distance_km),
        (Some(9), Some(258))
    );
    assert_eq!(
        (primary.mil_minutes, primary.clear_minutes),
        (Some(11), Some(513))
    );
    assert_eq!((other.warm_ups, other.distance_km), (None, None));
    assert_eq!((other.mil_minutes, other.clear_minutes), (None, None));
    assert!(other.this_cycle.is_empty());
    tagged
}

#[test]
#[ignore = "Runs 12 real-time response windows on a virtual serial port"]
fn readiness29_serial_stream() {
    readiness_pair(serial_exchange(
        "ready mixed",
        Mode::Readiness29(Default::default()),
    ));
}

#[test]
fn readiness29_obeys_the_supported_subset_and_source_limit() {
    for (case, expected, rows) in [
        ("ready since clear", &[0, 1, 0][..], 1),
        ("ready cycle", &[0, 0x20, 0x40, 0x41, 0x40, 0x20, 0], 1),
        ("ready distance", &[0, 0x20, 1, 0x31, 0x20, 0], 1),
        ("ready maximum", &READINESS_PLAN, 8),
    ] {
        let (note, log, sent) = readiness_run(case);
        assert_eq!(sent, expected, "{case} {note}");
        let tagged = readiness_tag(note, log);
        assert_eq!(tagged.lines().count(), 1 + expected.len() * rows);
        assert!(crate::readiness29_log(tagged.clone()), "{case}");
        let a = crate::analyze(tagged);
        assert_eq!(a.readiness.len(), rows);
        if case == "ready cycle" {
            let r = &a.readiness[0];
            assert_eq!((r.mil, r.dtc_count), (None, None));
            assert!(r.since_clear.is_empty());
        }
    }
}

#[test]
fn readiness29_stops_at_the_first_invalid_window() {
    for (case, count) in [
        ("none", 1),
        ("nine", 1),
        ("ready counters only", 3), // No 01 or 41 support, despite the advertised counters.
        ("ready missing", 4),
        ("ready duplicate", 4),
        ("ready short 01", 4),
        ("ready unadvertised", 5),
        ("ready long 30", 5),
        ("ready pending", 6),
        ("ready short 31", 6),
        ("ready wrong pid", 7),
        ("ready short 41", 7),
        ("ready reversed", 8),
        ("ready short 4d", 8),
        ("ready short 4e", 9),
        ("ready changed 40", 10),
        ("ready changed 20", 11),
        ("ready changed 00", 12),
    ] {
        let (note, log, sent) = readiness_run(case);
        assert_eq!(sent, &READINESS_PLAN[..count], "{case} {note}");
        assert!(note.contains("Incomplete session"), "{case} {note}");
        assert!(!crate::readiness29_log(readiness_tag(note, log)), "{case}");
    }
}

#[test]
fn readiness29_replay_requires_its_own_complete_read() {
    let tagged = readiness_pair(readiness_run("ready mixed"));
    assert!(!emissions_log(tagged.replace("readiness29", "obd29")));
    assert!(!crate::readiness29_log(
        FIXTURE.replace("obd29", "readiness29")
    ));
    for (from, to) in [
        ("readiness29", "obd29"),
        ("hs0", "ms0"),
        ("18DAF110#034130", "18DAF118#034130"),
        ("06410182", "05410182"),
        ("06414100", "06410100"),
        ("04414D00", "04414E00"),
        ("064140800F", "064140800E"),
    ] {
        assert!(tagged.contains(from), "{from}");
        assert!(
            !crate::readiness29_log(tagged.replacen(from, to, 1)),
            "{from}"
        );
    }
    let rows = tagged.split_inclusive('\n').collect::<Vec<_>>();
    for i in 0..rows.len() {
        let mut bad = rows.clone();
        bad.remove(i);
        assert!(!crate::readiness29_log(bad.concat()), "missing {i}");
        let mut bad = rows.clone();
        bad.insert(i, rows[i]);
        assert!(!crate::readiness29_log(bad.concat()), "duplicate {i}");
    }
}

#[test]
fn readiness29_confirmation_stop_and_cleanup() {
    let stopped = Arc::new(SurveyControl::default());
    stopped.stop();
    for serial in [false, true] {
        let denied = crate::mongoose::readiness29_capture(serial, false, Default::default());
        assert!(denied.log.is_empty() && denied.note.contains("confirmation"));
        let cancelled = crate::mongoose::readiness29_capture(serial, true, stopped.clone());
        assert!(cancelled.log.is_empty() && cancelled.note.contains("Stopped by operator"));
    }
    for (op, prior, expected) in [(13, 0, 0), (12, 4, 4), (8, 8, 9), (8, 11, 12), (5, 12, 12)] {
        let control = Arc::new(SurveyControl::default());
        let mut peer = Peer {
            case: "ready mixed",
            stop: Some((control.clone(), op, prior)),
            ..Default::default()
        };
        let (note, log) = exchange(&mut peer, Mode::Readiness29(control));
        assert!(note.contains("Stopped by operator"), "{op} {prior} {note}");
        assert_eq!(peer.sent, &READINESS_PLAN[..expected]);
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        assert!(!crate::readiness29_log(readiness_tag(note, log)));
    }
    for op in [14, 7, 5] {
        let mut peer = Peer {
            case: "ready mixed",
            ..Default::default()
        };
        peer.fake.fail_at = op;
        let (note, log) = exchange(&mut peer, Mode::Readiness29(Default::default()));
        assert!(note.contains("Cleanup incomplete"), "{note}");
        assert!(peer.fake.ops.ends_with(&[14, 7, 5]));
        assert!(!crate::readiness29_log(readiness_tag(note, log)));
    }
}

#[test]
fn baro_advertised() {
    let (note, log, sent) = run("baro");
    assert_eq!(sent, [0, 0x20, 11, 0x33, 0x20, 0], "{note}");
    assert!(!note.contains("ncomplete"), "{note}");
    let a = crate::analyze(log);
    assert!(
        a.samples
            .iter()
            .any(|r| r.signal == "Barometric pressure kPa" && r.value == 99.)
    );
}
