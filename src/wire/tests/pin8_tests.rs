// The address, identity, faults and label here belong to a synthetic peer only.
use super::*;
use crate::gateway::{Reference, hex as encode};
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
    let (note, log) = exchange(&mut peer, Mode::Parking(reference));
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
        crate::gateway_capture(s, 2008, ENGINE.into(), true, false)
            .note
            .contains("confirmation")
    );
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
        let (n, _, p) = run(fault);
        assert!(n.contains("Incomplete"), "{fault} {n}");
        assert!(p.ops.ends_with(&[7, 5]));
        assert_eq!(
            p.reads.len(),
            if fault == "block" { 2 } else { 1 },
            "{fault}"
        );
    }
}
