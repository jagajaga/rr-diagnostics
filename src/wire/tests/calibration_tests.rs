//! Synthetic ISO 15765-4 Mode 09 replies over a software Mongoose.
//! No fixture identifies any vehicle, installed ECU or original calibration.
use super::*;
use std::sync::Arc;

#[derive(Default)]
struct Peer {
    fake: Fake,
    case: &'static str,
    cancel: Option<Arc<SurveyControl>>,
    clock: u32,
}

fn frames(id: u32, payload: &[u8]) -> Vec<Vec<u8>> {
    if payload.len() <= 7 {
        let mut frame = vec![payload.len() as u8];
        frame.extend(payload);
        return vec![Fake::incoming(ISO, id, &frame)];
    }
    let mut first = (0x1000 | payload.len() as u16).to_be_bytes().to_vec();
    first.extend(&payload[..6]);
    // Use the adapter-generated flow-control indication from E2, with
    // this reply's physical destination. The host must not send a CTS.
    let mut flow = hex(VIN)[40..84].to_vec();
    assert_eq!(long(&flow, 16), 0x10e);
    flow[28..32].copy_from_slice(&(id - 8).to_be_bytes());
    let mut out = vec![Fake::incoming(ISO, id, &first), flow];
    for (i, chunk) in payload[6..].chunks(7).enumerate() {
        let mut frame = vec![0x20 | ((i + 1) % 16) as u8];
        frame.extend(chunk);
        out.push(Fake::incoming(ISO, id, &frame));
    }
    out
}

impl Peer {
    fn push(&mut self, mut packet: Vec<u8>) {
        self.clock += 1200;
        packet[20..24].copy_from_slice(&self.clock.to_le_bytes());
        self.fake.queue.extend(packet.chunks(7).map(<[u8]>::to_vec));
    }

    fn replies(&self, id: u32, pid: u8, pass: usize) -> Vec<Vec<u8>> {
        let primary = id == 0x7e8;
        let support = match self.case {
            "unsupported" => 0x40,
            "ids" => 0x10,
            "cvns" => 0x04,
            "split" if primary => 0x10,
            "split" => 0x04,
            "unadvertised" if !primary => 0x10,
            _ => 0x14,
        };
        if pid == 0 {
            return frames(id, &[0x49, 0, support, 0, 0, 0]);
        }
        if (pid == 4 && support & 0x10 == 0)
            || (pid == 6 && support & 4 == 0 && self.case != "unadvertised")
        {
            return vec![];
        }
        let count = match (self.case, primary) {
            ("maximum", true) => 16,
            ("excess", true) => 17,
            (_, true) => 2,
            _ => 1,
        };
        let mut data = vec![0x49, pid, count];
        for index in 1..=count {
            match pid {
                4 => {
                    let mut label = format!("TEST-{id:X}-{index:02}").into_bytes();
                    label.resize(16, 0);
                    data.extend(label);
                }
                6 => data.extend([0, (id >> 8) as u8, id as u8, index]),
                _ => panic!("unexpected InfoType {pid}"),
            }
        }
        if !primary {
            match (self.case, pid) {
                ("missing id", 4) | ("missing cvn", 6) => return vec![],
                ("changed", 4) if pass == 4 => data[3] = b'Z',
                ("empty", 4) => data[3..].fill(0),
                ("bad padding", 4) => data[7] = 0,
                ("non ASCII", 4) => data[4] = 0x80,
                ("bad count", 4) => data[2] = 2,
                ("wrong type", 4) => data[1] = 2,
                ("short cvn", 6) => {
                    data.pop();
                }
                ("unequal counts", 6) => {
                    data[2] = 2;
                    data.extend([1, 2, 3, 4]);
                }
                _ => {}
            }
        }
        let mut packets = frames(id, &data);
        if primary && pid == 4 {
            match self.case {
                "wrong flags" => packets[0][16] = 1,
                "wrong size" => packets[2][26] = 1,
                "wrong destination" => packets[1][31] = 0xe2,
                "wrong flow" => packets[1][32] = 0x31,
                "duplicate flow" => packets.insert(2, packets[1].clone()),
                "broken sequence" => packets[2][32] = 0x22,
                "partial" => {
                    packets.pop();
                }
                "duplicate" => packets.extend(frames(id, &data)),
                _ => {}
            }
        }
        packets
    }
}

impl Pipe for Peer {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.fake.send(data)?;
        if word(data, 8) != 8 {
            // A delayed support reply between windows must never become
            // evidence for a new read, even if the earlier response was valid.
            if self.case == "stale" && word(data, 8) == 12 && self.fake.reads.len() == 1 {
                let mut stale = Fake::incoming(ISO, 0x7e8, &[6, 0x49, 0, 0x14, 0, 0, 0]);
                stale[20..24].copy_from_slice(&(self.clock + 1000).to_le_bytes());
                self.fake.queue.push_front(stale);
            }
            return Ok(());
        }
        let [9, pid @ (0 | 4 | 6)] = data[32..] else {
            panic!("unexpected request")
        };
        let pass = self.fake.reads.len();
        let mut ack: Vec<_> = self.fake.queue.drain(..).flatten().collect();
        assert_eq!(ack.len(), 52);
        self.clock = 6_000_000 + pass as u32 * 1_500_000;
        ack[20..24].copy_from_slice(&(self.clock - 300).to_le_bytes());
        ack[48..52].copy_from_slice(&self.clock.to_le_bytes());
        if self.case == "early" && pass == 1 {
            self.push(Fake::incoming(ISO, 0x7e8, &[6, 0x49, 0, 0x14, 0, 0, 0]));
        }
        self.fake.queue.push_back(ack);
        if pass == 2
            && let Some(control) = &self.cancel
        {
            control.stop();
        }
        if pid == 6 {
            let repeats = match self.case {
                "pending limit" => 4,
                "pending overflow" => 5,
                _ => 1,
            };
            for _ in 0..repeats {
                self.push(Fake::incoming(ISO, 0x7e9, &[3, 0x7f, 9, 0x78]));
            }
            if self.case == "negative" {
                self.push(Fake::incoming(ISO, 0x7e9, &[3, 0x7f, 9, 0x31]));
                return Ok(());
            }
        }
        let first = self.replies(0x7e8, pid, pass);
        let second = self.replies(0x7e9, pid, pass);
        // Alternate responders so the shorter multi-frame reply completes first.
        for i in 0..first.len().max(second.len()) {
            for list in [&first, &second] {
                if let Some(packet) = list.get(i) {
                    self.push(packet.clone());
                }
            }
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

fn run(case: &'static str, expected: &[u8], success: bool) -> crate::Analysis {
    let control = Arc::new(SurveyControl::new());
    let mut peer = Peer {
        case,
        cancel: (case == "cancel").then(|| control.clone()),
        ..Default::default()
    };
    peer.fake.fault = case;
    peer.fake.missing_done = case == "missing done";
    let (note, log) = exchange(&mut peer, Mode::Calibration(control));
    assert_eq!(
        peer.fake.reads.iter().map(|b| b[1]).collect::<Vec<_>>(),
        expected,
        "{case} {note}"
    );
    assert!(peer.fake.ops.ends_with(&[14, 14, 7, 5]), "{case} {note}");
    assert_eq!(
        !note.contains("Incomplete session"),
        success,
        "{case} {note}"
    );
    let tagged = crate::annotate_scan(log, note.clone(), "calibration".into(), 2008);
    assert_eq!(
        crate::calibration_log(tagged.clone()),
        success,
        "{case} {note}\n{tagged}"
    );
    let a = crate::analyze(tagged);
    assert_eq!(!a.calibrations.is_empty(), success, "{case} {note}");
    a
}

#[test]
fn interleaved_ids_pending_cvns_and_rollover() {
    for case in ["complete", "pending limit", "maximum"] {
        let a = run(case, &[0, 4, 6, 4], true);
        assert!(a.faults.is_empty() && a.samples.is_empty() && a.vins.is_empty());
        assert_eq!(a.calibrations.len(), 2);
        for (src, count) in [("7E8", if case == "maximum" { 16 } else { 2 }), ("7E9", 1)] {
            let row = a
                .calibrations
                .iter()
                .find(|r| r.source == format!("hs0 {src}"))
                .unwrap();
            assert!(row.paired);
            assert_eq!(row.mask, "14000000");
            assert_eq!(row.identifiers.len(), count);
            assert_eq!(row.cvns.len(), count);
            for i in 1..=count {
                assert_eq!(row.identifiers[i - 1], format!("TEST-{src}-{i:02}"));
                assert_eq!(row.cvns[i - 1], format!("000{src}{i:02X}"));
            }
        }
    }
}

#[test]
fn support_masks_drive_requests_without_cross_pairing() {
    for (case, expected) in [
        ("split", &[0, 4, 6, 4][..]),
        ("ids", &[0, 4, 4]),
        ("cvns", &[0, 6]),
    ] {
        let a = run(case, expected, true);
        assert_eq!(a.calibrations.len(), 2);
        for row in a.calibrations {
            let ids = case == "ids" || (case == "split" && row.source == "hs0 7E8");
            assert!(!row.paired);
            assert_eq!(row.mask, if ids { "10000000" } else { "04000000" });
            assert_eq!(row.identifiers.is_empty(), !ids);
            assert_eq!(row.cvns.is_empty(), ids);
        }
    }
}

#[test]
fn multiple_cvns_keep_their_order_without_inventing_pairs() {
    let a = run("unequal counts", &[0, 4, 6, 4], true);
    let primary = a
        .calibrations
        .iter()
        .find(|r| r.source == "hs0 7E8")
        .unwrap();
    let secondary = a
        .calibrations
        .iter()
        .find(|r| r.source == "hs0 7E9")
        .unwrap();
    assert!(primary.paired);
    assert!(!secondary.paired);
    assert_eq!(secondary.identifiers, ["TEST-7E9-01"]);
    assert_eq!(secondary.cvns, ["0007E901", "01020304"]);
}

#[test]
fn stop_on_malformed_stale_or_incomplete_responses() {
    for case in ["unsupported", "early", "missing done", "stale"] {
        run(case, &[0], false);
    }
    for case in [
        "missing id",
        "cancel",
        "power loss",
        "empty",
        "bad padding",
        "non ASCII",
        "bad count",
        "excess",
        "wrong type",
        "wrong flags",
        "wrong size",
        "wrong destination",
        "wrong flow",
        "duplicate flow",
        "broken sequence",
        "partial",
        "duplicate",
    ] {
        run(case, &[0, 4], false);
    }
    for case in [
        "missing cvn",
        "short cvn",
        "pending overflow",
        "negative",
        "unadvertised",
    ] {
        run(case, &[0, 4, 6], false);
    }
    run("changed", &[0, 4, 6, 4], false);
}

#[test]
#[ignore = "Uses real-time windows on a virtual Mac serial pair"]
fn serial_stream() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(16)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer::default();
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
            if word(&bytes, 8) == 8 && bytes[32..] == [9, 6] {
                // Both modules report pending, so their final answers may follow
                // the ordinary 1.3 s window. Keep host and device clocks aligned.
                let reply: Vec<u8> = peer.fake.queue.drain(..).flatten().collect();
                let mut pending = Fake::incoming(ISO, 0x7e8, &[3, 0x7f, 9, 0x78]);
                pending[20..24].copy_from_slice(&long(&reply, 72).to_le_bytes());
                assert_eq!(&reply[84..88], &[3, 0x7f, 9, 0x78]);
                tty.write_all(&reply[..92]).unwrap();
                tty.write_all(&pending).unwrap();
                std::thread::sleep(Duration::from_millis(1600));
                let mut tail = reply[92..].to_vec();
                let mut pos = 0;
                while pos < tail.len() {
                    let time = long(&tail, pos + 20) + 1_600_000;
                    tail[pos + 20..pos + 24].copy_from_slice(&time.to_le_bytes());
                    pos += usize::from(word(&tail, pos)) + 4;
                }
                tty.write_all(&tail).unwrap();
            } else {
                let mut reply: Vec<u8> = peer.fake.queue.drain(..).flatten().collect();
                if word(&bytes, 8) == 8 && peer.fake.reads.len() == 4 {
                    let mut pos = 0;
                    while pos < reply.len() {
                        let time = long(&reply, pos + 20) + 1_600_000;
                        reply[pos + 20..pos + 24].copy_from_slice(&time.to_le_bytes());
                        pos += usize::from(word(&reply, pos)) + 4;
                    }
                }
                for chunk in reply.chunks(7) {
                    tty.write_all(chunk).unwrap();
                }
            }
            if word(&bytes, 8) == 5 {
                break;
            }
        }
        assert_eq!(peer.fake.ops[0], 0x109);
        assert!(peer.fake.ops.ends_with(&[14, 14, 7, 5]));
        assert_eq!(
            peer.fake.reads,
            [vec![9, 0], vec![9, 4], vec![9, 6], vec![9, 4]]
        );
        tty
    });
    let (note, log) =
        crate::mongoose::serial_survey_test(host, Mode::Calibration(Default::default()));
    drop(other.join().unwrap());
    assert!(!note.contains("Incomplete"), "{note}");
    let saved = crate::annotate_scan(log, note, "calibration".into(), 2008);
    assert!(crate::calibration_log(saved));
}
