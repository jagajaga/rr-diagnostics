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
            [12, 5, 13, 4, 11, 16][(i - 1) % 6]
        };
        assert_eq!(&b[32..], &[1, pid]);
        let mut reply: Vec<u8> = self.0.queue.drain(..).flatten().collect();
        reply.truncate(52); // Keep the command acknowledgement and completion only.
        for offset in 0..=1 {
            let data: &[u8] = match (offset, pid) {
                (0, 0) => &[6, 0x41, 0, 0x18, 0x31, 0, 0],
                (1, 0) => &[6, 0x41, 0, 0, 0x18, 0, 0],
                (1, 12) if i % 12 == 1 => continue,
                (_, 12) => &[4, 0x41, 12, 0x1c, 0x20],
                (0, 5) => &[3, 0x41, 5, 120],
                (1, 13) => &[3, 0x41, 13, 72],
                (0, 4) => &[3, 0x41, 4, 204],
                (0, 11) => &[3, 0x41, 11, 165],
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
    assert_eq!(counts, [("hs0 7E8", 30, 30, 0), ("hs0 7E9", 12, 9, 3)]);
    // The global support bitmap and order are unchanged by this edit.
    assert!(!crate::telemetry_log(
        tagged.replace("06410000180000", "06410000080000")
    ));
    assert!(!crate::telemetry_log(
        tagged.replacen("3,1,1,2", "3,2,1,1", 1)
    ));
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
