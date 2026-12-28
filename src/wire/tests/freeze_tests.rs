use super::*;

// Reply payloads are synthetic except for one explicitly identified PID mask.
// Requests pass through the same envelope parser as the actual USB transport.
#[derive(Default)]
struct Peer {
    fake: Fake,
    case: &'static str,
    cancel: Option<std::sync::Arc<SurveyControl>>,
}

impl Pipe for Peer {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.fake.send(data)?;
        if word(data, 8) != 8 {
            return Ok(());
        }
        let [2, pid, 0] = data[32..] else {
            panic!("unexpected service")
        };
        let pass = self.fake.reads.len();
        if pass == 3
            && let Some(control) = &self.cancel
        {
            control.stop();
        }
        let mut frame = match pid {
            0 => match self.case {
                // Movi serial trace in Bocanegra, figure 3.1.5c, 7E8 only.
                "published mask" => vec![7, 0x42, 0, 0, 0x7e, 0x1f, 0x88, 3],
                "unsupported" => vec![7, 0x42, 0, 0, 8, 0, 0, 0],
                "dual" => vec![7, 0x42, 0, 0, 0x40, 0x10, 0, 0],
                _ => vec![7, 0x42, 0, 0, 0x58, 0x39, 0, 0],
            },
            2 if self.case == "empty" => vec![5, 0x42, 2, 0, 0, 0],
            2 if self.case == "changed" && pass > 2 => vec![5, 0x42, 2, 0, 2, 0x35],
            2 => vec![5, 0x42, 2, 0, 2, 0x34],
            4 => vec![4, 0x42, 4, 0, 204],
            5 => vec![4, 0x42, 5, 0, 120],
            11 => vec![4, 0x42, 11, 0, 165],
            12 => vec![5, 0x42, 12, 0, 0x1c, 0x20],
            13 => vec![4, 0x42, 13, 0, 72],
            16 => vec![5, 0x42, 16, 0, 0x13, 0x88],
            _ => panic!("unexpected PID"),
        };
        let mut id = 0x7e8;
        if pass == 3 {
            match self.case {
                "duplicate" => self.push(id, &frame),
                "other" => id = 0x7e9,
                "wrong id" => id = 0x7ea,
                "negative" => frame = vec![3, 0x7f, 2, 0x31],
                "wrong frame" => frame[3] = 1,
                "another pid" => frame[2] = 5,
                "live" => frame = vec![3, 0x41, 4, 204],
                "missing" => return Ok(()),
                "short" => frame[0] = 3,
                "early" => {
                    self.fake.queue.push_front(Fake::incoming(ISO, id, &frame));
                    return Ok(());
                }
                "partial" => {
                    self.fake.queue.push_back(vec![0x24]);
                    return Ok(());
                }
                _ => {}
            }
        }
        if self.case != "dual" || pid != 5 {
            self.push(id, &frame)
        }
        match (self.case, pid) {
            ("dual" | "empty second" | "unadvertised" | "gone", 0) => {
                self.push(0x7e9, &[7, 0x42, 0, 0, 0x48, 0, 0, 0])
            }
            ("empty second", 2) => self.push(0x7e9, &[5, 0x42, 2, 0, 0, 0]),
            ("dual" | "unadvertised", 2) => self.push(0x7e9, &[5, 0x42, 2, 0, 1, 0x30]),
            ("dual", 5) | ("unadvertised", 4) => self.push(0x7e9, &frame),
            _ => {}
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}
impl Peer {
    fn push(&mut self, id: u32, payload: &[u8]) {
        let mut packet = Fake::incoming(ISO, id, payload);
        packet[20..24].copy_from_slice(&(self.fake.reads.len() as u32 * 1000000).to_le_bytes());
        self.fake.queue.extend(packet.chunks(7).map(<[u8]>::to_vec));
    }
}

fn run(case: &'static str) -> (String, crate::Analysis, Vec<u8>) {
    let mut peer = Peer {
        case,
        ..Default::default()
    };
    peer.fake.fault = case;
    peer.fake.missing_done = case == "missing done";
    let control = std::sync::Arc::new(SurveyControl::new());
    if case == "cancel" {
        peer.cancel = Some(control.clone())
    }
    let (note, log) = exchange(&mut peer, Mode::Freeze(control.clone()));
    assert_eq!(control.progress() as usize, peer.fake.reads.len());
    assert!(peer.fake.ops.ends_with(&[14, 14, 7, 5]), "{case} {note}");
    let saved = crate::annotate_scan(log, note.clone(), "freeze".into(), 2008);
    assert_eq!(
        crate::freeze_log(saved.clone()),
        !note.contains("Incomplete"),
        "{case} {note}"
    );
    (
        note,
        crate::analyze(saved),
        peer.fake.reads.iter().map(|s| s[1]).collect(),
    )
}

#[test]
fn separate_sources_and_advertised_pids_only() {
    for case in ["complete", "empty second", "published mask", "dual"] {
        let (note, a, pids) = run(case);
        assert!(
            note.contains("trigger recheck matched") && !note.contains("Incomplete"),
            "{note}"
        );
        assert_eq!(
            pids,
            match case {
                "dual" => vec![0, 2, 5, 12, 2],
                "published mask" => vec![0, 2, 4, 5, 12, 13, 16, 2],
                _ => vec![0, 2, 4, 5, 11, 12, 13, 16, 2],
            }
        );
        assert!(a.samples.is_empty() && a.faults.is_empty() && a.freeze_frames.is_empty());
        let first = &a.obd_frames[0];
        assert_eq!(first.code.as_deref(), Some("P0234"), "{note}");
        assert!(
            first
                .readings
                .iter()
                .any(|r| r.signal == "RPM" && r.value == 1800.)
        );
        if case == "dual" {
            assert_eq!(first.readings.len(), 1);
            let second = &a.obd_frames[1];
            assert_eq!(second.code.as_deref(), Some("P0130"));
            assert_eq!(second.readings.len(), 1);
            assert_eq!(second.readings[0].signal, "Coolant °C");
        }
        if case == "empty second" {
            assert!(a.obd_frames[1].code.is_none() && a.obd_frames[1].readings.is_empty());
        }
    }
}

#[test]
fn fail_closed_with_no_read_after_an_uncertain_reply() {
    for (case, count) in [
        ("changed", 9),
        ("gone", 2),
        ("power loss", 2),
        ("missing done", 1),
        ("unsupported", 1),
    ]
    .into_iter()
    .chain(
        [
            "cancel",
            "duplicate",
            "other",
            "wrong id",
            "negative",
            "wrong frame",
            "another pid",
            "live",
            "missing",
            "short",
            "early",
            "partial",
            "unadvertised",
        ]
        .map(|s| (s, 3)),
    ) {
        let (note, a, pids) = run(case);
        assert_eq!(pids.len(), count, "{case} {note}");
        assert!(note.contains("Incomplete session"), "{case} {note}");
        assert!(
            a.obd_frames.iter().all(|f| f.code.is_none() && !f.verified),
            "{case} {note}"
        );
    }
    let (note, a, pids) = run("empty");
    assert_eq!(pids, [0, 2]);
    assert!(note.contains("reported no saved frame") && a.obd_frames[0].code.is_none());
    for serial in [false, true] {
        let control = std::sync::Arc::new(SurveyControl::new());
        let stopped = crate::freeze_capture(serial, false, control.clone());
        control.stop();
        assert!(
            crate::freeze_capture(serial, true, control)
                .note
                .contains("Stopped by operator")
        );
        assert_eq!(
            crate::jlr_capture("freeze".into(), true).note,
            "Unsupported operation"
        );
        assert!(stopped.log.is_empty() && stopped.note.contains("confirmation"));
    }
}

#[test]
fn serial_stream() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(4)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer {
            case: "dual",
            ..Default::default()
        };
        for _ in 0..50 {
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
        assert_eq!(peer.fake.ops[0], 0x109);
        assert!(peer.fake.ops.ends_with(&[14, 14, 7, 5]));
        tty
    });
    let (note, log) = crate::mongoose::serial_survey_test(host, Mode::Freeze(Default::default()));
    drop(other.join().unwrap());
    assert!(!note.contains("Incomplete"), "{note}");
    assert_eq!(
        crate::analyze(log)
            .obd_frames
            .iter()
            .filter(|f| f.verified)
            .count(),
        2
    );
}
