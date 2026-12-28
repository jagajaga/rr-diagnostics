// Synthetic peer only. Address, identity and fault data are test values.
use super::*;
use crate::capture::heater_ds2::Reference;
use std::sync::Arc;

const NODE: u8 = 0xed;
fn frame(mut b: Vec<u8>) -> Vec<u8> {
    b.push(b.iter().fold(0, |v, x| v ^ x));
    b
}
fn identity() -> Vec<u8> {
    frame(vec![NODE, 7, 0xa0, 0x11, 0x22, 0x33])
}
fn indication(chunk: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 28];
    let n = 24 + chunk.len() as u16;
    data[..2].copy_from_slice(&n.to_le_bytes());
    data[2..4].copy_from_slice(&(n ^ 0x51e6).to_le_bytes());
    data[6..8].copy_from_slice(&pin8::LINE.to_le_bytes());
    data[8] = 9;
    data[24] = chunk.len() as u8;
    data.extend(chunk);
    data
}
struct Peer {
    fake: Fake,
    count: u8,
    control: Arc<SurveyControl>,
}
impl Pipe for Peer {
    fn needs_echo(&self) -> bool {
        false
    }
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        assert!(matches!(word(b, 4), DEVICE | pin8::LINE));
        let i = self.fake.reads.len();
        let fault = self.fake.fault;
        if word(b, 8) != 8 {
            if word(b, 8) == 12 && i == 2 {
                match fault {
                    "late" => self.fake.queue.push_back(indication(&identity())),
                    "stop at power" => self.control.stop(),
                    _ => {}
                }
            }
            return self.fake.send(b);
        }

        let q = &b[28..];
        let expected = if i == 0 {
            frame(vec![NODE, 4, 0])
        } else {
            frame(vec![NODE, 5, 4, i as u8 - 1])
        };
        assert_eq!(word(b, 4), pin8::LINE);
        assert_eq!(&b[16..24], &[0; 8]);
        assert_eq!(long(b, 24) as usize, q.len());
        assert_eq!(q, expected);
        self.fake.reads.push(q.to_vec());

        let mut ack = hex("1800fe510000010308800b000100000000010000f0085c0000000000");
        ack[10..12].copy_from_slice(&b[10..12]);
        let mut done = hex("1400f251000001030a000b0001000000060100001c0a5c00");
        done[10..12].copy_from_slice(&b[10..12]);
        match (i, fault) {
            (0, "stop after id") | (2, "stop after record") | (3, "stop on last record") => {
                self.control.stop()
            }
            (2, "stale") => done[10] = 0,
            (2, "failure") => done[16] = 1,
            (2, "missing") => done.clear(),
            (2, "duplicate ack") => ack.extend(&done),
            _ => {}
        }
        let count = self.count;
        let mut r = match (i, fault) {
            (0, "changed id") => frame(vec![NODE, 7, 0xa0, 0x33, 0x22, 0x11]),
            (0, _) => identity(),
            (1, "long count") => frame(vec![NODE, 6, 0xa0, count, 0]),
            (1, "echo only") => vec![],
            (1, _) => frame(vec![NODE, 5, 0xa0, count]),
            (2, "changed count") => frame(vec![NODE, 8, 0xa0, count - 1, 2, 8, 1]),
            (2, "wrong node") => frame(vec![NODE ^ 2, 8, 0xa0, count, 2, 8, 1]),
            (2, "negative") => frame(vec![NODE, 8, 0x7f, count, 2, 8, 1]),
            (2, "short") => frame(vec![NODE, 7, 0xa0, count, 2, 8]),
            (3, "repeated record") => frame(vec![NODE, 8, 0xa0, count, 2, 8, 1]),
            _ => frame(vec![NODE, 8, 0xa0, count, i as u8, 8, 1]),
        };
        match (i, fault) {
            (1, "checksum") => r[4] ^= 1,
            (2, "duplicate reply") => r.extend_from_within(..),
            (2, "double echo" | "early double echo") => {
                r.splice(..0, q.iter().copied());
            }
            _ => {}
        }
        // Move the confirmation across the same intact byte stream. A stale
        // reply may start with the node and length of this request.
        let early = match (i, fault) {
            (0, "early identity") => r.len(),
            (1, "early count") => r.len(),
            (1, "split count") => 2,
            (2, "split record") => 1,
            _ => 0,
        };
        if early != 0 {
            ack.extend(indication(&r[..early]));
            r.drain(..early);
        } else if fault != "no echo" {
            r.splice(..0, q.iter().copied());
            let prefix = match (i, fault) {
                (_, "early echo" | "early double echo") => q.len(),
                (_, "split echo") => q.len() - 1,
                (1, "echo and early count") => q.len() + 1,
                _ => 0,
            };
            for chunk in r[..prefix].chunks(2) {
                ack.extend(indication(chunk));
            }
            r.drain(..prefix);
        }
        ack.extend(done);
        for chunk in r.chunks(4) {
            ack.extend(indication(chunk));
        }
        self.fake.queue.extend(ack.chunks(17).map(|p| p.to_vec()));
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(t)
    }
}

fn run(fault: &'static str, max_records: u8, count: u8) -> (String, String, Fake) {
    let control = Arc::new(SurveyControl::default());
    if fault == "already stopped" {
        control.stop();
    }
    let mut peer = Peer {
        fake: Fake {
            fault,
            ..Default::default()
        },
        count,
        control: control.clone(),
    };
    let reference = Reference {
        node: NODE,
        identity: identity(),
        vin: "SALLMAM738A123456".into(),
        max_records,
    };
    let (note, log) = exchange(&mut peer, Mode::Heater(reference, control));
    (note, log, peer.fake)
}

// This independent synthetic reference has the approved identity and upper
// bound, but its numbered entries deliberately differ from the peer's.
fn trace(limit: u8) -> String {
    let mut s = include_str!("../../../tests/fixtures/ahcm.jsonl")
        .lines()
        .next()
        .unwrap()
        .replace("synthetic", "reference");
    let mut add = |step: u8, tx: Vec<u8>, rx: Vec<u8>| {
        for (dir, data, t) in [("tx", tx, step as f64), ("rx", rx, step as f64 + 0.05)] {
            s.push('\n');
            s.push_str(
                &serde_json::json!({"t":t, "dir":dir, "data":crate::gateway::hex(&data)})
                    .to_string(),
            );
        }
    };
    add(0, frame(vec![NODE, 4, 0]), identity());
    add(
        1,
        frame(vec![NODE, 5, 4, 0]),
        frame(vec![NODE, 5, 0xa0, limit]),
    );
    for i in 1..=limit {
        add(
            i + 1,
            frame(vec![NODE, 5, 4, i]),
            frame(vec![NODE, 8, 0xa0, limit, i, 4, 0]),
        );
    }
    s
}

#[test]
fn reads_only_the_current_count_up_to_the_demonstrated_limit() {
    for (limit, count) in [(0, 0), (2, 0), (2, 1), (2, 2), (8, 8)] {
        for fault in ["", "no echo", "early echo", "split echo"] {
            let (note, log, peer) = run(fault, limit, count);
            assert!(!note.contains("Incomplete"), "{note}");
            assert!(peer.ops.ends_with(&[7, 5]));
            assert_eq!(peer.reads.len(), usize::from(count) + 2);
            assert!(log.contains("recording") && log.contains("AHCM"));
            assert!(Reference::load(&log, 2008, "3.6 TDV8").is_err());
            assert!(crate::ds2_result_matches(
                trace(limit),
                log.clone(),
                "heater".into(),
                2008,
                "3.6 TDV8".into()
            ));
            let a = crate::inspect_log(log, false);
            assert!(a.vins.is_empty() && a.faults.is_empty() && a.uds_sources.is_empty());
            assert_eq!(a.heater_faults.len(), usize::from(count));
            if count > 0 {
                assert_eq!(a.heater_faults[0].code, "0x0208");
                assert_eq!(a.heater_faults[0].occurrences, 1);
            }
        }
    }
}

#[test]
fn ds2_rejects_replies_started_before_transmit_confirmation() {
    for (fault, expected) in [
        ("early identity", 1),
        ("early count", 2),
        ("split count", 2),
        ("split record", 3),
        ("echo and early count", 2),
    ] {
        let (note, log, peer) = run(fault, 2, 2);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.reads.len(), expected, "{fault} {note}");
        assert!(peer.ops.ends_with(&[7, 5]), "{fault} {note}");
        assert!(log.contains("incomplete"));
        assert!(crate::analyze(log).heater_faults.is_empty(), "{fault}");
    }
}

#[test]
fn no_retries_or_partial_diagnoses() {
    for (fault, reads) in [
        ("changed id", 1),
        ("stop after id", 1),
        ("long count", 2),
        ("checksum", 2),
        ("echo only", 2),
        ("late", 2),
        ("power loss", 2),
        ("stop at power", 2),
        ("changed count", 3),
        ("wrong node", 3),
        ("negative", 3),
        ("short", 3),
        ("duplicate reply", 3),
        ("double echo", 3),
        ("early double echo", 3),
        ("stale", 3),
        ("failure", 3),
        ("missing", 3),
        ("duplicate ack", 3),
        ("stop after record", 3),
        ("stop on last record", 4),
        ("repeated record", 4),
    ] {
        let (note, log, peer) = run(fault, 2, 2);
        assert!(note.contains("Incomplete"), "{fault} {note}");
        assert_eq!(peer.reads.len(), reads, "{fault} {note}");
        assert!(peer.ops.ends_with(&[7, 5]), "{fault}");
        assert!(log.contains("incomplete"));
        assert!(crate::analyze(log).heater_faults.is_empty(), "{fault}");
    }
}

#[test]
fn stop_and_limits_are_enforced_before_sending() {
    for (fault, limit) in [("already stopped", 2), ("", 9)] {
        let (note, log, peer) = run(fault, limit, 2);
        assert!(note.contains("Incomplete") && log.is_empty());
        assert!(peer.reads.is_empty() && !peer.ops.contains(&6));
    }
    for (limit, count) in [(0, 1), (2, 3), (8, 255)] {
        let (note, log, peer) = run("", limit, count);
        assert!(note.contains("Incomplete") && log.contains("incomplete"));
        assert_eq!(peer.reads.len(), 2);
        assert!(peer.ops.ends_with(&[7, 5]));
    }
}
