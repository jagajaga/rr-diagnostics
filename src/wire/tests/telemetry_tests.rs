use super::*;

// Different supported PIDs at each address. The second responder misses
// every other RPM request but always answers the speed requests.
#[derive(Default)]
struct Peer(Fake);
impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        self.0.send(b)?;
        if word(b, 8) != 8 {
            return Ok(());
        }
        assert_eq!(word(b, 4), ISO);
        let i = self.0.reads.len() - 1;
        let pid = if i == 0 {
            0
        } else {
            [12, 5, 13, 4, 11, 15, 16][(i - 1) % 7]
        };
        assert_eq!(&b[32..], &[1, pid]);
        let mut reply: Vec<u8> = self.0.queue.drain(..).flatten().collect();
        reply.truncate(52); // Keep the command acknowledgement and completion only.
        for offset in 0..=1 {
            let data: &[u8] = match (offset, pid) {
                (0, 0) => &[6, 0x41, 0, 0x18, 0x33, 0, 0],
                (1, 0) => &[6, 0x41, 0, 0, 0x18, 0, 0],
                (1, 12) if i % 14 == 1 => continue,
                (_, 12) => &[4, 0x41, 12, 0x1c, 0x20],
                (0, 5) => &[3, 0x41, 5, 120],
                (1, 13) => &[3, 0x41, 13, 72],
                (0, 4) => &[3, 0x41, 4, 204],
                (0, 11) => &[3, 0x41, 11, 165],
                (0, 15) if self.0.fault == "wrong size" => &[4, 0x41, 15, 0x5e, 0],
                (0, 15) => &[3, 0x41, 15, 0x5e],
                (1, 15) if self.0.fault == "wrong source" => &[3, 0x41, 15, 0x5e],
                (0, 16) => &[4, 0x41, 16, 0x13, 0x88],
                _ => continue,
            };
            let mut frame = Fake::incoming(ISO, 0x7e8 + offset, data);
            frame[20..24].copy_from_slice(&((i as u32 + 1) * 1_400_000 + offset).to_le_bytes());
            reply.extend(frame);
        }
        self.0.queue.extend(reply.chunks(9).map(<[u8]>::to_vec));
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.0.receive(t)
    }
}

fn check((note, log): (String, String), c: &MonitorControl) {
    assert!(!note.contains("Incomplete"), "{note}");
    let tagged = crate::annotate_scan(log, note.clone(), "monitor".into(), 2008);
    assert!(crate::telemetry_log(tagged.clone()), "{note}\n{tagged}");
    let a = crate::analyze(tagged.clone());
    let readings = c.drain();
    assert_eq!(readings.len(), 39);
    assert_eq!(a.samples.len(), readings.len());
    let intake: Vec<_> = readings
        .iter()
        .filter(|v| v.signal == "Intake air °C")
        .collect();
    assert_eq!(intake.len(), 5);
    assert!(
        intake
            .iter()
            .all(|v| v.source == "hs0 7E8" && v.value == 54.)
    );
    for (sample, live) in a.samples.iter().zip(readings) {
        assert_eq!(
            (&sample.source, sample.value, sample.time),
            (&live.source, live.value, live.time)
        );
    }
    let counts = a
        .telemetry_sources
        .iter()
        .map(|s| (s.source.as_str(), s.requested, s.answered, s.missing))
        .collect::<Vec<_>>();
    assert_eq!(counts, [("hs0 7E8", 31, 31, 0), ("hs0 7E9", 11, 8, 3)]);
    assert_eq!(
        a.telemetry_sources[0].advertised_pids,
        ["0C", "05", "04", "0B", "0F", "10"]
    );
    for (before, after) in [
        ("06410018330000", "06410018310000"),
        ("7E8#03410F5E", "7E9#03410F5E"),
        ("03410F5E", "04410F5E"),
        ("03410F5E", "04412308"),
    ] {
        assert!(tagged.contains(before));
        assert!(!crate::telemetry_log(tagged.replacen(before, after, 1)));
    }
    // The global support bitmap and order are unchanged by this edit.
    assert!(!crate::telemetry_log(
        tagged.replace("06410000180000", "06410000080000")
    ));
    assert!(!crate::telemetry_log(
        tagged.replacen("3,1,1,2", "3,2,1,1", 1)
    ));
}

#[test]
fn intake_requires_one_byte_from_an_advertising_source() {
    for fault in ["wrong size", "wrong source"] {
        let c = std::sync::Arc::new(MonitorControl::default());
        let mut peer = Peer(Fake {
            fault,
            ..Default::default()
        });
        let (note, log) = exchange(&mut peer, Mode::Monitor(c.clone()));
        assert!(note.contains("Incomplete"), "{note}");
        assert_eq!(peer.0.reads.len(), 7);
        assert_eq!(peer.0.reads.last().unwrap(), &[1, 15]);
        assert!(c.drain().iter().all(|r| r.signal != "Intake air °C"));
        let tagged = crate::annotate_scan(log, note, "monitor".into(), 2008);
        assert!(!crate::telemetry_log(tagged));
    }
}

#[test]
fn service_01_exact_width_and_pressure_reference() {
    // Synthetic response bytes. The two pressure PIDs have the same unit
    // and scale but different reference points.
    for (reply, name, value) in [
        ("03410F00", "Intake air °C", -40.),
        ("03410F5E", "Intake air °C", 54.),
        ("03410FFF", "Intake air °C", 215.),
        ("0441210123", "Distance with MIL km", 291.),
        ("044121FFFF", "Distance with MIL km", 65535.),
        ("0441230895", "Fuel rail gauge kPa", 21970.),
        ("0441590895", "Fuel rail absolute kPa", 21970.),
        ("044123FFFF", "Fuel rail gauge kPa", 655350.),
        ("044159FFFF", "Fuel rail absolute kPa", 655350.),
        ("04414233A5", "Voltage V", 13.221),
    ] {
        for source in ["7E8", "18DAF110"] {
            let log = format!("(1.000000) hs0 {source}#{reply}\n");
            let a = crate::analyze(log.clone());
            assert_eq!(a.samples.len(), 1, "{reply}");
            let r = &a.samples[0];
            assert_eq!(r.signal, name);
            assert_eq!(r.value, value);
            assert_eq!(r.source, format!("hs0 {source}"));
            assert!(a.freeze_frames.is_empty() && a.telemetry_sources.is_empty());
            assert!(crate::inspect_log(log, true).samples.is_empty());
        }
    }
    for pid in [0x0f, 0x21, 0x23, 0x42, 0x59] {
        let expected = if pid == 0x0f { 3 } else { 4 };
        for size in [expected - 1, expected + 1] {
            let a = crate::analyze(format!("(1) hs0 7E8#{size:02X}41{pid:02X}0000000000\n"));
            assert!(a.samples.is_empty() && a.packets[0].description.is_none());
        }
    }
}

#[test]
fn two_responders() {
    let c = std::sync::Arc::new(MonitorControl::default());
    let mut peer = Peer::default();
    check(exchange(&mut peer, Mode::Monitor(c.clone())), &c);
    assert_eq!(peer.0.reads.len(), 37);
    assert!(peer.0.ops.ends_with(&[14, 14, 7, 5]));
}

#[test]
#[ignore = "Runs 37 real-time response windows on a virtual serial port"]
fn serial_stream() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(4)).unwrap();
    let other = std::thread::spawn(move || {
        let mut peer = Peer::default();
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
            for chunk in peer.0.queue.drain(..) {
                tty.write_all(&chunk).unwrap()
            }
            if word(&bytes, 8) == 5 {
                break;
            }
        }
        assert_eq!(peer.0.reads.len(), 37);
        assert!(peer.0.ops.ends_with(&[14, 14, 7, 5]));
        tty
    });
    let c = std::sync::Arc::new(MonitorControl::default());
    let result = crate::mongoose::serial_survey_test(host, Mode::Monitor(c.clone()));
    drop(other.join().unwrap());
    check(result, &c);
}
