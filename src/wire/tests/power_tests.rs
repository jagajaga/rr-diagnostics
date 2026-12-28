use super::*;

// Original value-3 exchanges at sequences 8 and 9 from the public F1 USBPcap,
// SHA-256 14c68e001baa776ca3c24257bf588e013161f202e495f2be1567ce5794dc36c6.
// The adapter's scale and actual pin voltage remain unverified on our target.
struct Trace(u8);
impl Pipe for Trace {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.0 += 1;
        assert_eq!(
            data,
            hex(match self.0 {
                8 => "1000f651010000000c0008000000000003000000",
                9 => "1000f651010000000c0009000000000003000000",
                _ => panic!("Unexpected command"),
            })
        );
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(hex(match self.0 {
            8 => "1c00fa51000001000c800800000000000000000034991e0003000000f9360000",
            9 => "1c00fa51000001000c8009000000000000000000bce75b00030000008e360000",
            _ => panic!("Unexpected transfer"),
        })))
    }
}

#[test]
fn recorded_f1_connector_indications() {
    let mut trace = Trace(7);
    let mut link = link(&mut trace);
    link.seq = 7;
    link.power().unwrap();
    link.power().unwrap();
    let mut note = String::new();
    link.supply.report(&mut note);
    assert!(
        note.contains("samples 2 · min 13966 mV · max 14073 mV"),
        "{note}"
    );
}

#[derive(Default)]
struct SupplyPeer {
    fake: Fake,
    readings: VecDeque<u32>,
    bad_id: bool,
}
impl Pipe for SupplyPeer {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.fake.send(data)?;
        if word(data, 8) == 12 {
            assert_eq!(word(data, 4), DEVICE);
            assert_eq!(&data[16..], &[3, 0, 0, 0]);
            let mut r: Vec<u8> = self.fake.queue.drain(..).flatten().collect();
            if self.bad_id {
                r[24] = 2
            }
            if let Some(mv) = self.readings.pop_front() {
                r[28..32].copy_from_slice(&mv.to_le_bytes());
            }
            self.fake.queue.extend(r.chunks(5).map(<[u8]>::to_vec));
        }
        Ok(())
    }
    fn receive(&mut self, t: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(t)
    }
}

#[test]
fn reject_noise_and_saturation_before_channel_or_next_read() {
    for mv in [0, 1, 1100, 7900, 8999, 36264, 36265, u32::MAX] {
        for mode in [
            Mode::Obd,
            Mode::Listen(Bus::Hs11),
            Mode::Freeze(Default::default()),
            Mode::VinSearch(Default::default()),
        ] {
            let mut io = SupplyPeer {
                readings: [mv].into(),
                ..Default::default()
            };
            let (note, log) = exchange(&mut io, mode);
            assert!(
                log.is_empty()
                    && note.contains("Incomplete session")
                    && note.contains(&format!("raw {mv} mV")),
                "{note}"
            );
            assert_eq!(io.fake.ops, [256, 265, 3, 265, 12, 5]);
            assert!(!note.contains("min "));
        }
        let mut io = SupplyPeer {
            readings: [12000, mv].into(),
            ..Default::default()
        };
        let (note, log) = exchange(&mut io, Mode::Obd);
        assert!(
            note.contains("Incomplete session") && note.contains("min 12000 mV · max 12000 mV"),
            "{note}"
        );
        let a = crate::analyze(crate::annotate_scan(log, note, "obd".into(), 2008));
        assert!(a.scan_outcome.unwrap().incomplete);
        assert_eq!(io.fake.reads, [vec![1, 0]]);
        assert!(io.fake.ops.ends_with(&[14, 7, 5]));
    }
}

#[test]
fn limits_unsupported_value_and_disconnected_modes() {
    for mv in [9000, 11700, 14780, 36263] {
        let mut io = SupplyPeer {
            readings: [mv].into(),
            ..Default::default()
        };
        let (note, _) = exchange(&mut io, Mode::Obd);
        assert!(
            !note.contains("Incomplete") && note.contains(&format!("{mv} mV")),
            "{note}"
        );
    }
    let mut io = SupplyPeer {
        bad_id: true,
        ..Default::default()
    };
    let (note, _) = exchange(&mut io, Mode::Obd);
    assert!(note.contains("invalid connector reply") && !io.fake.ops.contains(&6));
    let mut f = Fake::default();
    let (note, _) = exchange(&mut f, Mode::Identify);
    assert_eq!(f.ops, [0x100, 0x109]);
    assert!(!note.contains("Connector indications"));
}
