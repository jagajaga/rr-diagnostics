// The address, identity, faults and label here belong to a synthetic peer only.
use super::*;
use crate::gateway::{Reference, hex as encode};
use std::sync::Arc;
const ENGINE: &str = "3.6 TDV8";
const REQUESTS: [&str; 3] = ["43040047", "4305040143", "4305040240"];
fn reply(i: usize) -> Vec<u8> {
    let mut r = if i == 0 {
        hex("4307A0112233")
    } else {
        let mut b = hex("4320A000");
        b.resize(31, 0);
        if i == 1 {
            b[5] = 0x80
        } else {
            b[29] = 0x40
        }
        b
    };
    r.push(r.iter().fold(0, |x, b| x ^ b));
    r
}
// An identity of the same length as a block must still be distinguishable.
fn long_identity() -> Vec<u8> {
    let mut id = reply(2);
    id[7] ^= 1;
    id[31] ^= 1;
    id
}

fn trace() -> String {
    let mut s = String::from(
        r#"{"event":"session","version":1,"pin":8,"protocol":"DS2","module":"PAM","vin":"SALLMAM738A123456","origin":"reference"}"#,
    );
    for (i, q) in REQUESTS.iter().enumerate() {
        for (dir, data) in [("tx", q.to_string()), ("rx", encode(&reply(i)))] {
            write!(s, "\n{}", serde_json::json!({"t":i,"dir":dir,"data":data})).unwrap();
        }
    }
    s
}
#[derive(Default)]
struct Peer(Fake);
impl Pipe for Peer {
    fn needs_echo(&self) -> bool {
        false
    }
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        assert!(matches!(word(b, 4), DEVICE | pin8::LINE));
        if word(b, 8) != 8 {
            return self.0.send(b);
        }
        assert_eq!(word(b, 4), pin8::LINE);
        let i = self.0.reads.len();
        let q = &b[28..];
        assert_eq!(q, hex(REQUESTS[i]));
        assert_eq!(long(b, 24) as usize, q.len());
        assert_eq!(&b[16..24], &[0; 8]);
        self.0.reads.push(q.to_vec());
        let fault = self.0.fault;
        let mut ack = hex("1800fe510000010308800b000100000000010000f0085c0000000000");
        ack[10..12].copy_from_slice(&b[10..12]);
        let mut done = hex("1400f251000001030a000b0001000000060100001c0a5c00");
        done[10..12].copy_from_slice(&b[10..12]);
        if fault == "stale" {
            done[10] = 0
        }
        if fault == "failure" {
            done[16] = 1
        }
        if fault == "duplicate" {
            ack.extend(done.clone())
        }
        if fault != "missing" && !(fault == "last" && i == 2) {
            ack.extend(done)
        }
        let mut r = reply(i);
        match fault {
            "repeated id 1" if i == 0 || i == 1 => r = long_identity(),
            "repeated id 2" if i == 0 || i == 2 => r = long_identity(),
            "different" => {
                r[3] ^= 1;
                r[4] ^= 1;
            }
            "checksum" => r[4] ^= 1,
            "short" => r.truncate(4),
            "double" => r.extend(reply(i)),
            "block" if i == 1 => r.truncate(30),
            "silent" => r.clear(),
            _ => {}
        }
        if fault != "no echo" {
            r.splice(..0, q.iter().copied());
        }
        for chunk in r.chunks(4) {
            let mut data = vec![0; 28];
            let n = 24 + chunk.len() as u16;
            data[..2].copy_from_slice(&n.to_le_bytes());
            data[2..4].copy_from_slice(&(n ^ 0x51e6).to_le_bytes());
            data[6..8].copy_from_slice(&pin8::LINE.to_le_bytes());
            data[8] = 9;
            data[24] = chunk.len() as u8;
            if fault == "size" {
                data[24] += 1
            }
            if fault == "status" {
                data[16] = 1
            }
            ack.extend(data);
            ack.extend(chunk);
        }
        self.0.queue.extend(ack.chunks(17).map(|p| p.to_vec()));
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.0.receive(t)
    }
}
fn run(fault: &'static str) -> (String, String, Fake) {
    let mut peer = Peer(Fake {
        fault,
        ..Default::default()
    });
    let reference = Reference::load(&trace(), 2008, ENGINE).unwrap();
    let (note, log) = exchange(&mut peer, Mode::Parking(reference, Default::default()));
    (note, log, peer.0)
}
#[test]
fn detached_setup_only() {
    let mut p = Peer::default();
    let (note, log) = exchange(&mut p, Mode::CheckPin8);
    assert!(note.contains("No diagnostic payload") && log.is_empty());
    assert_eq!(p.0.ops, [0x109, 6, 0x12, 0x10, 7]);
    // Compare the open and parity frames to the public adapter transcript.
    assert_eq!(
        p.0.requests[1],
        hex("1400f2510103000006000200000000000000000080250000")
    );
    assert_eq!(
        p.0.requests[2],
        hex("1800fe51010300001200030000000000010000000800000000000000")
    );
    assert_eq!(
        p.0.requests[3],
        hex("1800fe51010300001000040000000000010000001600000002000000")
    );
    for (fw_bad, fail_at) in [(true, 0), (false, 0x12), (false, 0x10)] {
        let mut p = Peer(Fake {
            fw_bad,
            fail_at,
            ..Default::default()
        });
        let (note, _) = exchange(&mut p, Mode::CheckPin8);
        assert!(note.contains("Incomplete") && p.0.reads.is_empty());
        assert_eq!(p.0.ops.last(), Some(if fw_bad { &0x109 } else { &7 }));
    }
}
#[test]
fn refuse_untrusted_or_changed_trace() {
    let s = trace();
    assert!(
        crate::gateway_review(s.clone(), 2008, ENGINE.into())
            .unwrap()
            .contains(REQUESTS[2])
    );
    assert!(Reference::load(&s, 2007, ENGINE).is_err());
    assert!(Reference::load(&s, 2008, "4.4 V8 AJ").is_err());
    for (from, to) in [
        ("reference", "recording"),
        ("PAM", "IPC"),
        ("pin\":8", "pin\":7"),
        ("DS2", "KWP"),
        ("43040047", "43040542"),
        ("4305040143", "4305040240"),
        ("4305040240", "4305040241"),
        ("4307A0", "4307A1"),
        ("SALLMAM738", "SALLMAM73A"),
        ("\"t\":1", "\"t\":9"),
        ("\"dir\":\"rx\"", "\"dir\":\"tx\""),
    ] {
        let bad = s.replacen(from, to, 1);
        assert_ne!(s, bad);
        assert!(Reference::load(&bad, 2008, ENGINE).is_err(), "{from}");
    }
    assert!(
        crate::gateway_capture(
            s.clone(),
            2008,
            ENGINE.into(),
            true,
            false,
            Default::default()
        )
        .note
        .contains("confirmation")
    );
    let control = Arc::new(SurveyControl::default());
    control.stop();
    let result = crate::gateway_capture(s, 2008, ENGINE.into(), true, true, control);
    assert_eq!(result.note, "Stopped by operator");
    assert!(result.log.is_empty());
    assert!(
        crate::jlr_capture("cdc-parking".into(), true)
            .note
            .contains("Unsupported")
    );
}
#[test]
fn read_and_import() {
    for mode in ["", "no echo"] {
        let (n, s, p) = run(mode);
        assert!(!n.contains("Incomplete"), "{n}");
        assert_eq!(p.reads.len(), 3);
        assert!(p.ops.ends_with(&[7, 5]));
        assert!(Reference::load(&s, 2008, ENGINE).is_err());
        assert!(crate::ds2_result_matches(
            trace(),
            s.clone(),
            "parking".into(),
            2008,
            ENGINE.into()
        ));
        let a = crate::inspect_log(s, false);
        assert!(a.vins.is_empty() && a.faults.is_empty() && a.uds_sources.is_empty());
        assert!(
            a.packets[1]
                .description
                .as_ref()
                .unwrap()
                .ends_with("slot 1 · 80")
        );
        assert!(
            a.packets[2]
                .description
                .as_ref()
                .unwrap()
                .contains("slot 18 · 40 · present bit")
        );
    }
}
#[test]
fn stop_on_uncertainty() {
    let (n, s, p) = run("last");
    assert!(n.contains("Incomplete") && s.contains("incomplete") && p.reads.len() == 3);
    assert!(
        !crate::analyze(s)
            .events
            .iter()
            .any(|e| e.starts_with("PAM candidate"))
    );
    for fault in [
        "duplicate",
        "stale",
        "missing",
        "failure",
        "size",
        "status",
        "different",
        "checksum",
        "short",
        "double",
        "silent",
        "block",
    ] {
        let (n, log, p) = run(fault);
        assert!(n.contains("Incomplete"), "{fault} {n}");
        assert!(log.contains("incomplete"), "{fault} {n}");
        if fault == "different" {
            assert!(n.contains("Identity differs"));
            assert_eq!(p.reads, [hex(REQUESTS[0])]);
        }
        assert!(p.ops.ends_with(&[7, 5]));
        assert_eq!(
            p.reads.len(),
            if fault == "block" { 2 } else { 1 },
            "{fault}"
        );
    }
}

// Inject cancellation at every command boundary, including the final power
// check and the two closes. The adapter may finish the request in flight.
#[derive(Default)]
struct StoppingPeer {
    peer: Peer,
    control: Arc<SurveyControl>,
    stop_after: usize,
    sent: Vec<u16>,
}

impl Pipe for StoppingPeer {
    fn needs_echo(&self) -> bool {
        false
    }

    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.sent.push(word(data, 8));
        if self.sent.len() == self.stop_after {
            self.control.stop();
        }
        self.peer.send(data)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.peer.receive(timeout)
    }
}

#[test]
fn parking_stop_at_every_boundary_only_allows_cleanup() {
    let commands = [
        0x109, 3, 0x109, 12, 6, 0x12, 0x10, 12, 8, 12, 8, 12, 8, 12, 7, 5,
    ];
    for stop_after in 0..=commands.len() {
        let mut p = StoppingPeer {
            stop_after,
            ..Default::default()
        };
        if stop_after == 0 {
            p.control.stop();
        }
        let reference = Reference::load(&trace(), 2008, ENGINE).unwrap();
        let mode = Mode::Parking(reference, p.control.clone());
        let (note, log) = exchange(&mut p, mode);
        assert!(note.contains("Stopped by operator"), "{stop_after} {note}");
        let mut allowed = commands[..stop_after].to_vec();
        if allowed.contains(&6) && !allowed.contains(&7) {
            allowed.push(7);
        }
        if allowed.contains(&3) && !allowed.contains(&5) {
            allowed.push(5);
        }
        assert_eq!(p.sent, allowed, "{stop_after} {note}");
        let count = allowed.iter().filter(|&&op| op == 8).count();
        assert_eq!(p.peer.0.reads.len(), count);
        if count == 0 {
            assert!(log.is_empty(), "{stop_after} {log}");
        } else {
            assert!(log.contains("incomplete"), "{stop_after} {log}");
            assert!(
                !crate::analyze(log)
                    .events
                    .iter()
                    .any(|e| e.starts_with("PAM candidate"))
            );
        }
    }
}

#[test]
fn parking_cleanup_failure_invalidates_the_complete_reply_set() {
    for fail_at in [7, 5] {
        let mut p = Peer(Fake {
            fail_at,
            ..Default::default()
        });
        let reference = Reference::load(&trace(), 2008, ENGINE).unwrap();
        let (note, log) = exchange(&mut p, Mode::Parking(reference, Default::default()));
        assert!(note.contains("Cleanup incomplete"));
        assert!(p.0.ops.ends_with(&[7, 5]));
        assert_eq!(p.0.reads.len(), 3);
        assert!(log.contains("incomplete"));
        assert!(
            !crate::analyze(log)
                .events
                .iter()
                .any(|e| e.starts_with("PAM candidate"))
        );
    }
}

#[test]
fn parking_blocks_must_not_repeat_the_identity() {
    let log = trace().replace(&encode(&reply(0)), &encode(&long_identity()));
    for (fault, count) in [("repeated id 1", 2), ("repeated id 2", 3)] {
        let mut p = Peer(Fake {
            fault,
            ..Default::default()
        });
        let reference = Reference::load(&log, 2008, ENGINE).unwrap();
        let (note, result) = exchange(&mut p, Mode::Parking(reference, Default::default()));
        assert!(note.contains("block repeats identification"), "{note}");
        assert_eq!(p.0.reads.len(), count);
        assert!(p.0.ops.ends_with(&[7, 5]));
        assert!(result.contains("incomplete"));
        assert!(!crate::ds2_result_matches(
            log.clone(),
            result,
            "parking".into(),
            2008,
            ENGINE.into()
        ));
    }
}
