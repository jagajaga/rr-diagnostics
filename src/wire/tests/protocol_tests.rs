use super::*;

#[derive(Default)]
struct Probe {
    fake: Fake,
    scenario: &'static str,
    ext: bool,
    sent: Vec<u32>,
}
impl Pipe for Probe {
    fn needs_echo(&self) -> bool {
        false
    }
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let op = word(b, 8);
        if op == 6 {
            assert_eq!(word(b, 4), CAN);
            assert_eq!(long(b, 20), 500000);
            self.ext = !self.sent.is_empty();
            assert_eq!(long(b, 16), if self.ext { 256 } else { 0 });
        }
        if op != 8 {
            self.fake.send(b)?;
            if op == 13 {
                assert_eq!(&b[24..32], &[0; 8]);
                let mut reply: Vec<_> = self.fake.queue.drain(..).flatten().collect();
                reply.truncate(28);
                self.fake.queue.push_back(reply);
            }
            return Ok(());
        }
        let id = if self.ext { 0x18db33f1u32 } else { 0x7df };
        assert_eq!(word(b, 4), CAN);
        assert_eq!(long(b, 16), if self.ext { 256 } else { 0 });
        assert_eq!(long(b, 24), 12);
        assert_eq!(b[28..32], id.to_be_bytes());
        assert_eq!(&b[32..], &[2, 1, 0, 0, 0, 0, 0, 0]);
        self.sent.push(id);
        let mut reply = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
        let mut done = hex("1400f251000001050a000b0001000000060100001c0a5c00");
        for part in [&mut reply, &mut done] {
            part[10..12].copy_from_slice(&b[10..12]);
        }
        let yes = |id| Fake::incoming(CAN, id, &[6, 0x41, 0, 1, 2, 3, 4, 0]);
        let no = |id, nrc| Fake::incoming(CAN, id, &[3, 0x7f, 1, nrc]);
        if self.scenario == "early" {
            reply.extend(yes(0x7e8));
        }
        if self.scenario != "missing" {
            reply.extend(done);
        }
        match self.scenario {
            "empty-target" | "two" => {
                let mut empty = yes(if self.scenario == "two" { 0x444 } else { 0x7e8 });
                empty.truncate(32);
                empty[..2].copy_from_slice(&28u16.to_le_bytes());
                empty[2..4].copy_from_slice(&(28u16 ^ 0x51e6).to_le_bytes());
                empty[24..28].copy_from_slice(&[4, 0, 4, 0]);
                reply.extend(empty);
                reply.extend(yes(0x7e8));
                reply.extend(yes(0x456));
                reply.extend(yes(0x7ef));
            }
            "mixed" if self.ext => {
                reply.extend(if self.sent.len() == 2 {
                    no(0x18daf12a, 0x21)
                } else {
                    yes(0x18daf12a)
                });
                reply.extend(yes(0x18daf110));
            }
            "busy" => reply.extend(no(0x7e8, 0x21)),
            "refused" => {
                reply.extend(no(0x7e8, 0x11));
                reply.extend(yes(0x7e9));
            }
            "wrong" => reply.extend(yes(0x18daf110)),
            "duplicate" => {
                reply.extend(yes(0x7e8));
                reply.extend(yes(0x7e8));
            }
            "malformed" => reply.extend(Fake::incoming(CAN, 0x7e8, &[5, 0x41, 0])),
            _ => {}
        }
        self.fake.queue.extend(reply.chunks(13).map(<[u8]>::to_vec));
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(t)
    }
}
fn check(scenario: &'static str, tx: &[u32]) -> crate::VehicleCapture {
    let mut peer = Probe {
        scenario,
        ..Default::default()
    };
    if scenario == "cleanup" {
        peer.fake.fail_at = 7;
    }
    let c = SurveyControl::default();
    if scenario == "stop" {
        c.stop();
    }
    let result = protocol::run(&mut peer, &c, || Ok(()));
    assert_eq!(peer.sent, tx, "{}", result.note);
    assert!(!peer.fake.ops.iter().any(|op| matches!(op, 3 | 5)));
    result
}
#[test]
fn discovery_keeps_all_and_stops_at_first_width() {
    let result = check("two", &[0x7df]);
    assert!(result.note.starts_with("OBD support"), "{}", result.note);
    assert!(result.note.contains("2 masks") && result.log.contains("456#"));
    assert!(result.log.contains("# empty 444 adapter_us="));
    assert_eq!(result.log.matches("# confirmed").count(), 1);
    let result = check("mixed", &[0x7df, 0x18db33f1, 0x18db33f1]);
    assert!(result.note.starts_with("OBD support"), "{}", result.note);
    assert_eq!(result.note.matches("18DAF110 · 41").count(), 2);
    assert!(result.note.contains("7F 01 21"));
}
#[test]
fn discovery_empty_windows_survive_replay() {
    let result = check("silent", &[0x7df, 0x18db33f1]);
    for tag in [
        "# sent",
        "# ack",
        "# confirmed",
        "# window",
        "# channel closed",
    ] {
        assert_eq!(result.log.matches(tag).count(), 2, "{}", result.log);
    }
    let a = crate::inspect_log(result.log.clone(), true);
    assert!(a.faults.is_empty() && a.events.iter().any(|e| e.contains("unknown")));
    assert!(crate::inspect_log(result.log, false).truncated);
}
#[test]
fn discovery_never_switches_after_ambiguity() {
    for case in [
        "refused",
        "wrong",
        "empty-target",
        "duplicate",
        "malformed",
        "early",
        "missing",
        "cleanup",
    ] {
        let r = check(case, &[0x7df]);
        assert!(r.note.starts_with("Incomplete"), "{}", r.note);
        if case == "refused" {
            assert!(r.note.contains("7E9 · 41"));
        }
    }
    check("busy", &[0x7df; 6]);
    check("stop", &[]);
    assert!(
        crate::protocol_capture(false, Default::default())
            .log
            .is_empty()
    );
    assert!(
        crate::strategy_capture(2010, "3.6 TDV8".into(), true, Default::default())
            .log
            .is_empty()
    );
}

#[test]
fn discovery_serial_keeps_late_responder_and_waits_to_retry() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut port, host) = TTYPort::pair().unwrap();
    port.set_timeout(Duration::from_secs(5)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Probe {
            scenario: "mixed",
            ..Default::default()
        };
        let mut sent = Instant::now();
        for op in [
            0x109, 12, 6, 18, 13, 12, 8, 14, 7, 12, 6, 18, 13, 12, 8, 12, 8, 14, 7,
        ] {
            let mut packet = vec![0; 16];
            port.read_exact(&mut packet).unwrap();
            assert_eq!(word(&packet, 8), op);
            packet.resize(usize::from(word(&packet, 0)) + 4, 0);
            port.read_exact(&mut packet[16..]).unwrap();
            peer.send(&packet).unwrap();
            if op == 8 {
                if peer.sent.len() == 3 {
                    assert!(sent.elapsed() >= Duration::from_millis(1500));
                }
                sent = Instant::now();
            }
            if op == 14 {
                assert!(sent.elapsed() >= Duration::from_millis(1300));
            }
            let bytes: Vec<_> = peer.fake.queue.drain(..).flatten().collect();
            if op == 8 && peer.sent.len() == 2 {
                // Deliver the second ECU's support mask separately after the busy response.
                port.write_all(&bytes[..bytes.len() - 40]).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                port.write_all(&bytes[bytes.len() - 40..]).unwrap();
            } else {
                port.write_all(&bytes).unwrap();
            }
        }
        port
    });
    let mut pipe = crate::mongoose::serial_test_pipe(host);
    let r = protocol::run(&mut pipe, &SurveyControl::default(), || Ok(()));
    let _port = other.join().unwrap();
    assert!(r.note.starts_with("OBD support"), "{}", r.note);
    assert_eq!(r.note.matches("18DAF110 · 41").count(), 2);
}
