//! Synthetic DS2 adapter and conversation checks. These node numbers and
//! identities do not identify a real L322 module. Never replay a test trace.
use super::*;
use crate::{capture::body_ds2::Reference, gateway::hex as encode};
use std::sync::Arc;

const ENGINE: &str = "3.6 TDV8";
const FIXTURE: &str = include_str!("../../../tests/fixtures/body.jsonl");
const NODE: u8 = 0xed;
const ID: &[u8] = &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66];

fn frame(data: &[u8]) -> Vec<u8> {
    let mut b = vec![NODE, (data.len() + 3) as u8];
    b.extend(data);
    b.push(b.iter().fold(0, |v, x| v ^ x));
    b
}

#[derive(Clone)]
struct Script {
    module: &'static str,
    pairs: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Script {
    fn new(module: &'static str) -> Self {
        let mut s = Self {
            module,
            pairs: vec![],
        };
        s.ask(&[0], ID);
        s
    }

    fn ask(&mut self, request: &[u8], data: &[u8]) {
        self.pairs
            .push((frame(request), frame(&[&[0xa0][..], data].concat())));
    }

    fn counted(module: &'static str, count: u8) -> Self {
        let mut s = Self::new(module);
        s.ask(&[4, 0], &[count]);
        s
    }

    fn pages(module: &'static str, count: u8) -> Self {
        let mut s = Self::counted(module, count);
        let width = if module == "BPM" { 16 } else { 10 };
        for (i, codes) in (0..count).collect::<Vec<_>>().chunks(width).enumerate() {
            let mut data = vec![codes.len() as u8];
            for &code in codes {
                data.extend([code, 0x22]);
            }
            s.ask(&[4, i as u8 + 1], &data);
        }
        s
    }

    fn hvac(n: u8) -> Self {
        let mut s = Self::counted("HVAC", n);
        for i in 1..=n {
            s.ask(&[4, i], &[n, i, if i == 1 { 0x44 } else { 0xc4 }, 2]);
        }
        s
    }

    fn lights() -> Self {
        let mut s = Self::counted("LCM", 2);
        // LCM uses the FLM block list. Blocks 6 and 10 are never requested.
        for block in [1, 2, 3, 4, 5, 7, 8, 9, 11, 12] {
            let data: &[u8] = match block {
                2 => &[1, 0x99, 0x20],
                12 => &[1, 0x0a, 0],
                _ => &[0],
            };
            s.ask(&[4, block], data);
        }
        s
    }

    fn rain(code: u8) -> Self {
        let mut s = Self::new("RAIN");
        s.ask(&[4], &[code]);
        s
    }

    fn trace(&self) -> String {
        let mut log = serde_json::json!({"event":"session","version":1,"pin":8,
            "protocol":"DS2","module":self.module,"vin":"SALLMAM738A123456",
            "origin":"reference"})
        .to_string();
        for (i, (q, r)) in self.pairs.iter().enumerate() {
            for (dir, data, t) in [("tx", q, i as f64), ("rx", r, i as f64 + 0.05)] {
                write!(
                    log,
                    "\n{}",
                    serde_json::json!({"t":t,"dir":dir,"data":encode(data)})
                )
                .unwrap();
            }
        }
        log
    }
}

struct Peer {
    script: Script,
    fake: Fake,
    control: Arc<SurveyControl>,
}
impl Peer {
    fn new(script: Script, fault: &'static str) -> Self {
        let fake = Fake {
            fault,
            fail_at: if fault == "close" { 7 } else { 0 },
            ..Default::default()
        };
        Self {
            script,
            fake,
            control: Arc::new(SurveyControl::default()),
        }
    }
    fn mode(&self, log: &str) -> Mode {
        let reference = Reference::load(log, 2008, ENGINE).unwrap();
        Mode::Body(reference, self.control.clone())
    }
    fn run(&mut self, log: &str) -> (String, String) {
        let mode = self.mode(log);
        exchange(self, mode)
    }

    fn check(&self, (note, log): (String, String)) -> crate::Analysis {
        assert!(
            !note.contains("Incomplete") && !note.contains("Cleanup incomplete"),
            "{note}"
        );
        assert_eq!(self.fake.reads.len(), self.script.pairs.len());
        assert_eq!(
            self.fake.ops.iter().filter(|&&op| op == 12).count(),
            self.script.pairs.len() + 2
        );
        assert!(self.fake.ops.ends_with(&[7, 5]));
        assert!(Reference::load(&log, 2008, ENGINE).is_err());
        let a = crate::inspect_log(log, false);
        assert!(a.vins.is_empty() && a.faults.is_empty() && a.uds_sources.is_empty());
        assert!(a.heater_faults.is_empty() && a.damaged == 0 && a.skipped == 0);
        let m = a.body_memory.as_ref().unwrap();
        assert_eq!(m.origin, "recording");
        assert_eq!(m.source, format!("DS2 {:02X}", self.script.pairs[0].0[0]));
        assert_eq!(m.module, self.script.module);
        assert_eq!((m.year, m.engine.as_str()), (2008, ENGINE));
        a
    }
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

impl Pipe for Peer {
    fn needs_echo(&self) -> bool {
        false
    }

    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let op = word(b, 8);
        let i = self.fake.reads.len();
        let fault = self.fake.fault;
        if op != 8 {
            match (word(b, 4), op) {
                (DEVICE, 0x100 | 0x109 | 3 | 5 | 12) | (pin8::LINE, 7) => {}
                (pin8::LINE, 6) => assert_eq!(&b[16..], hex("0000000080250000")),
                (pin8::LINE, 0x12) => assert_eq!(&b[16..], hex("010000000800000000000000")),
                (pin8::LINE, 0x10) => assert_eq!(&b[16..], hex("010000001600000002000000")),
                _ => panic!("unexpected adapter command {b:02X?}"),
            }
            if op == 12 && i == 2 && fault == "stop at power" {
                self.control.stop();
            }
            return self.fake.send(b);
        }

        // Check the whole wire payload at each step, including the checksum.
        let (q, reply) = &self.script.pairs[i];
        assert_eq!(word(b, 4), pin8::LINE);
        assert_eq!(&b[16..24], &[0; 8]);
        assert_eq!(long(b, 24) as usize, q.len());
        assert_eq!(&b[28..], q.as_slice());
        self.fake.reads.push(q.clone());

        let mut ack = hex("1800fe510000010308800b000100000000010000f0085c0000000000");
        ack[10..12].copy_from_slice(&b[10..12]);
        let mut done = hex("1400f251000001030a000b0001000000060100001c0a5c00");
        done[10..12].copy_from_slice(&b[10..12]);
        let mut r = reply.clone();
        let last = r.len() - 1;
        match (i, fault) {
            (0, "identity") => {
                r[last - 1] ^= 1;
                r[last] ^= 1;
            }
            (0, "stop after identity") | (2, "stop during read") | (3, "stop on last record") => {
                self.control.stop()
            }
            (1, "negative") => r = frame(&[0xb1]),
            (1, "silent") => r.clear(),
            (1, "wrong address") => {
                r[0] ^= 2;
                r[last] ^= 2;
            }
            (2, "checksum") => r[last] ^= 1,
            (2, "stale") => done[10] = 0,
            (2, "missing") => done.clear(),
            (2, "duplicate") => r.extend_from_within(..),
            (2, "two echoes") => {
                r.splice(..0, q.iter().copied());
            }
            (2, "repeat identity") => r = self.script.pairs[0].1.clone(),
            _ => {}
        }
        ack.extend(done);
        if fault != "no echo" {
            r.splice(..0, q.iter().copied());
        }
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

fn accepted(script: Script, reference: &str, fault: &'static str) -> crate::Analysis {
    let mut p = Peer::new(script, fault);
    let result = p.run(reference);
    assert!(crate::ds2_result_matches(
        reference.into(),
        result.1.clone(),
        "body".into(),
        2008,
        ENGINE.into()
    ));
    p.check(result)
}

#[test]
fn body_reads_five_methods_with_and_without_echo() {
    for echo in ["", "no echo"] {
        for (module, n) in [("BPM", 16), ("BPM", 32), ("SCLM", 10), ("SCLM", 11)] {
            let script = Script::pages(module, n);
            let log = script.trace();
            let m = accepted(script, &log, echo).body_memory.unwrap();
            assert_eq!(m.faults.len(), n as usize);
            let width = if module == "BPM" { 16 } else { 10 };
            for (i, f) in m.faults.iter().enumerate() {
                assert_eq!(f.code, format!("0x{i:04X}"));
                assert_eq!(f.block as usize, 1 + i / width);
                assert_eq!(f.present_bit, Some(true));
                assert_eq!(f.occurrences, Some(2));
            }
        }
        let m = accepted(Script::hvac(2), &Script::hvac(2).trace(), echo)
            .body_memory
            .unwrap();
        assert_eq!(m.faults.len(), 2);
        assert_eq!(m.faults[0].code, "0x0104");
        assert_eq!(m.faults[0].present_bit, Some(true));
        assert_eq!(m.faults[1].code, "0x0204");
        assert_eq!(m.faults[1].present_bit, Some(false));
        assert_eq!(m.faults[1].occurrences, None);

        let m = accepted(Script::lights(), &Script::lights().trace(), echo)
            .body_memory
            .unwrap();
        assert_eq!(m.faults.len(), 2);
        assert_eq!(
            (m.faults[0].block, m.faults[0].code.as_str()),
            (2, "0x0099")
        );
        assert_eq!(
            (m.faults[1].block, m.faults[1].code.as_str()),
            (12, "0x000A")
        );
        assert_eq!(m.faults[0].present_bit, Some(true));
        assert_eq!(m.faults[1].present_bit, Some(false));

        let m = accepted(Script::rain(3), &Script::rain(2).trace(), echo)
            .body_memory
            .unwrap();
        assert_eq!(m.faults.len(), 1);
        assert_eq!(m.faults[0].code, "0x0003");
        assert_eq!(m.faults[0].present_bit, None);
    }
}

#[test]
fn body_live_count_may_shrink_without_replaying_reference_blocks() {
    for script in [
        Script::pages("BPM", 17),
        Script::pages("SCLM", 11),
        Script::hvac(16),
        Script::lights(),
        Script::rain(3),
    ] {
        let empty = if script.module == "RAIN" {
            Script::rain(0)
        } else {
            Script::counted(script.module, 0)
        };
        let m = accepted(empty, &script.trace(), "").body_memory.unwrap();
        assert!(m.faults.is_empty());
    }
    let one = accepted(Script::hvac(1), &Script::hvac(16).trace(), "");
    assert_eq!(one.body_memory.unwrap().faults.len(), 1);
}

fn refused(script: Script, reference: &str, fault: &'static str, reads: usize) {
    let mut p = Peer::new(script, fault);
    let (note, log) = p.run(reference);
    assert_eq!(p.fake.reads.len(), reads, "{fault} {note}");
    assert!(p.fake.ops.ends_with(&[7, 5]), "{fault} {note}");
    assert!(
        note.contains("Incomplete") || note.contains("Cleanup incomplete"),
        "{fault} {note}"
    );
    assert!(log.contains("incomplete"), "{fault} {log}");
    assert!(crate::analyze(log).body_memory.is_none(), "{fault}");
}

#[test]
fn body_aborts_on_adapter_identity_or_power_failure_without_retries() {
    let reference = Script::hvac(2).trace();
    for (fault, reads) in [
        ("identity", 1),
        ("stop after identity", 1),
        ("negative", 2),
        ("silent", 2),
        ("wrong address", 2),
        ("power loss", 2),
        ("stop at power", 2),
        ("checksum", 3),
        ("stale", 3),
        ("missing", 3),
        ("duplicate", 3),
        ("two echoes", 3),
        ("stop during read", 3),
        ("stop on last record", 4),
        ("repeat identity", 3),
        ("close", 4),
    ] {
        refused(Script::hvac(2), &reference, fault, reads);
    }
}

#[test]
fn body_no_unseen_request_or_ambiguous_faults() {
    for (script, prior) in [
        (Script::hvac(3), Script::hvac(2)),
        (Script::pages("BPM", 17), Script::pages("BPM", 16)),
        (Script::pages("SCLM", 11), Script::pages("SCLM", 10)),
        (Script::lights(), Script::counted("LCM", 0)),
    ] {
        refused(script, &prior.trace(), "", 2);
    }
    for (module, count) in [("BPM", 33), ("SCLM", 21), ("LCM", 65), ("HVAC", 17)] {
        let s = Script::counted(module, count);
        let reference = Script::counted(module, 0).trace();
        refused(s, &reference, "", 2);
    }
    let mut bad = Script::hvac(2);
    bad.pairs[2].1 = frame(&[0xa0, 1, 1, 0x44, 2]);
    refused(bad, &Script::hvac(2).trace(), "", 3);

    let mut repeated = Script::hvac(2);
    repeated.pairs[3].1 = frame(&[0xa0, 2, 1, 0xc4, 7]); // same code, different flags
    refused(repeated, &Script::hvac(2).trace(), "", 4);

    let mut missing = Script::lights();
    missing.pairs.last_mut().unwrap().1 = frame(&[0xa0, 0]);
    refused(missing, &Script::lights().trace(), "", 12);

    let mut page = Script::pages("BPM", 2);
    page.pairs[2].1 = frame(&[0xa0, 1, 0x17, 0x63, 0x30, 1]);
    refused(page, &Script::pages("BPM", 2).trace(), "", 3);
}

#[test]
fn body_reference_must_have_a_usable_identity_and_bounded_conversation() {
    for data in [
        &[0; 6][..],
        &[0xff; 6],
        &[0, 0xff, 0, 0xff, 0, 0xff],
        &ID[..5],
    ] {
        let mut s = Script::rain(3);
        s.pairs[0].1 = frame(&[&[0xa0][..], data].concat());
        assert!(Reference::load(&s.trace(), 2008, ENGINE).is_err());
    }
    let mut no_id = Script::rain(3);
    no_id.pairs.remove(0);
    assert!(Reference::load(&no_id.trace(), 2008, ENGINE).is_err());

    for node in [0, 0xf1, 0xff, 0x7d] {
        let mut s = Script::rain(3);
        for (q, r) in &mut s.pairs {
            for b in [q, r] {
                b[0] = node;
                *b.last_mut().unwrap() ^= NODE ^ node;
            }
        }
        let log = s.trace();
        if node == 0x7d {
            accepted(s, &log, "");
        } else {
            assert!(Reference::load(&log, 2008, ENGINE).is_err());
        }
    }
    // A complete, well-framed reference still cannot extend a method's limits.
    let mut lights = Script::lights();
    lights.pairs[1].1 = frame(&[0xa0, 65]);
    let mut payload = vec![0xa0, 64];
    for code in 1..=64 {
        payload.extend([code, 0x20]);
    }
    lights.pairs[11].1 = frame(&payload);
    for s in [
        Script::pages("BPM", 33),
        Script::pages("SCLM", 21),
        Script::hvac(17),
        lights,
    ] {
        assert!(Reference::load(&s.trace(), 2008, ENGINE).is_err());
    }
}

#[test]
fn body_reference_gate_rejects_bad_profiles_and_arbitrary_requests() {
    let reference = FIXTURE.replace("synthetic", "reference");
    assert!(Reference::load(&reference, 2008, ENGINE).is_ok());
    assert!(Reference::load(&reference, 2007, ENGINE).is_err());
    assert!(Reference::load(&reference, 2008, "4.4 V8 AJ").is_err());
    for (from, to) in [
        ("reference", "synthetic"),
        ("reference", "recording"),
        ("reference", "incomplete"),
        ("BPM", "IPC"),
        ("DS2", "KWP"),
        ("pin\":8", "pin\":7"),
        ("ED0400E9", "ED0401E8"),
        ("ED050400EC", "ED050401ED"),
        ("ED050401ED", "ED050500ED"),
        ("ED09A0021763300103", "ED09A0021763300102"),
    ] {
        let bad = reference.replacen(from, to, 1);
        assert_ne!(bad, reference);
        assert!(Reference::load(&bad, 2008, ENGINE).is_err(), "{from}");
    }
    let control = Arc::new(SurveyControl::default());
    let refused = crate::body_capture(
        reference.clone(),
        2008,
        ENGINE.into(),
        true,
        false,
        control.clone(),
    );
    assert!(refused.log.is_empty() && refused.note.contains("confirmation"));
    control.stop();
    let stopped = crate::body_capture(reference, 2008, ENGINE.into(), true, true, control);
    assert!(stopped.log.is_empty() && stopped.note.contains("Stopped by operator"));
}

#[test]
fn body_2008_native_serial_reads_current_bpm_over_a_virtual_port() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};

    let mut script = Script::counted("BPM", 2);
    script.ask(&[4, 1], &[2, 0x17, 0xe3, 0x30, 1]);
    let mut peer = Peer::new(script, "");
    let mode = peer.mode(&FIXTURE.replace("synthetic", "reference"));
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(5)).unwrap();
    let worker = std::thread::spawn(move || {
        for _ in 0..32 {
            let mut h = [0; 4];
            tty.read_exact(&mut h).unwrap();
            let n = word(&h, 0);
            assert!((12..=48).contains(&n));
            assert_eq!(word(&h, 2), n ^ 0x51e6);
            let mut b = h.to_vec();
            b.resize(n as usize + 4, 0);
            tty.read_exact(&mut b[4..]).unwrap();
            peer.send(&b).unwrap();
            for chunk in peer.fake.queue.drain(..) {
                tty.write_all(&chunk).unwrap();
            }
            if word(&b, 8) == 5 {
                break;
            }
        }
        (peer, tty)
    });
    let result = crate::mongoose::serial_survey_test(host, mode);
    let (peer, _tty) = worker.join().unwrap();
    let m = peer.check(result).body_memory.unwrap();
    assert_eq!(m.faults.len(), 2);
    assert_eq!(m.faults[0].code, "0x0317");
    assert_eq!(m.faults[0].occurrences, Some(3));
    assert_eq!(m.faults[1].code, "0x0030");
}
