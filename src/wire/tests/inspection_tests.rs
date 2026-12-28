//! Simulated Mongoose transport. The script specifies the exact permitted
//! diagnostic messages for each target without using the driver's planner.
use super::*;
use std::sync::Arc;

const VIN_QUERY: [u8; 3] = [0x22, 0xf1, 0x90];
const FAULTS: [u8; 3] = [0x19, 2, 0xaf];
const INDEX: [u8; 2] = [0x19, 3];
const LIST: &[u8] = &[0x59, 2, 0xaf, 0x13, 0x2b, 0x22, 9];
const PARTS: [u8; 6] = [0x11, 0x91, 0x12, 0x13, 0x88, 0x24];

#[derive(Default)]
struct Module {
    steps: VecDeque<([u8; 8], Vec<Vec<u8>>)>,
}

impl Module {
    fn read(&mut self, request: &[u8], reply: &[u8]) {
        let mut frame = [0; 8];
        frame[0] = request.len() as u8;
        frame[1..=request.len()].copy_from_slice(request);
        if reply.is_empty() {
            self.steps.push_back((frame, vec![]));
        } else if reply.len() <= 7 {
            let mut short = vec![reply.len() as u8];
            short.extend(reply);
            self.steps.push_back((frame, vec![short]));
        } else {
            let mut first = vec![0x10, reply.len() as u8];
            first.extend(&reply[..6]);
            self.steps.push_back((frame, vec![first]));
            let mut rest = vec![];
            for (i, chunk) in reply[6..].chunks(7).enumerate() {
                let mut next = vec![0x20 | (i as u8 + 1) & 15];
                next.extend(chunk);
                rest.push(next);
            }
            self.steps.push_back(([0x30, 0, 0, 0, 0, 0, 0, 0], rest));
        }
    }

    fn vin(&mut self, year: u16) {
        let mut payload = vec![0x62, 0xf1, 0x90];
        payload.extend(if year == 2008 {
            b"SALLMAM738A123456"
        } else {
            b"SALMF1E40AA123456"
        });
        self.read(&VIN_QUERY, &payload);
    }

    fn parts(&mut self) {
        for id in PARTS {
            let response = if id == 0x91 {
                hex("7f2231") // unsupported part, continue with others
            } else {
                vec![0x62, 0xf1, id, b'S', b'I', b'M', b'1']
            };
            self.read(&[0x22, 0xf1, id], &response);
        }
    }

    fn complete(&mut self, year: u16, count: u8) {
        self.vin(year);
        self.read(&FAULTS, LIST);
        let index = entries(count);
        self.read(&INDEX, &index);
        for n in 1..=count {
            self.read(
                &[0x19, 4, 0x13, 0x2b, 0x22, n],
                &[0x59, 4, 0x13, 0x2b, 0x22, 9, n, 1, 5, 4, 0, n],
            );
        }
        self.read(&INDEX, &index);
        self.read(&FAULTS, LIST);
        self.parts();
    }
}

fn entries(count: u8) -> Vec<u8> {
    let mut list = vec![0x59, 3];
    for n in 1..=count {
        list.extend([0x13, 0x2b, 0x22, n]);
    }
    list
}

struct Peer {
    fake: Fake,
    commands: usize,
    control: Arc<SurveyControl>,
    routes: VecDeque<(u16, u32, u32)>,
    script: VecDeque<Module>,
    active: Option<(u16, u32, u32)>,
    stamp: u32,
    interrupt: &'static str,
}

impl Pipe for Peer {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        // Count every wire command, including flow control and teardown.
        // The script handles transmit directly, bypassing Fake::send.
        let expected = 1 + self.commands % 255;
        self.commands += 1;
        assert_eq!(
            usize::from(word(b, 10)),
            expected,
            "command {}",
            self.commands
        );
        let node = word(b, 4);
        match word(b, 8) {
            13 => {
                let route = self.routes.pop_front().unwrap();
                assert!(self.active.replace(route).is_none());
                assert_eq!(node, route.0);
                assert_eq!(b[28..32], route.2.to_be_bytes());
                assert!(!self.script.is_empty(), "unexpected further route");
            }
            14 => {
                assert_eq!(self.active.take().unwrap().0, node);
                assert!(
                    self.script.pop_front().unwrap().steps.is_empty(),
                    "omitted a request"
                );
            }
            8 => {
                let (bus, tx, rx) = self.active.unwrap();
                assert_eq!(node, bus);
                assert_eq!(b[28..32], tx.to_be_bytes());
                assert_eq!(long(b, 16), if tx > 0x7ff { 256 } else { 0 });
                assert_eq!(long(b, 24), 12);
                let m = self.script.front_mut().unwrap();
                let (frame, frames) = m.steps.pop_front().expect("unapproved request");
                assert_eq!(b[32..], frame, "unexpected request to {tx:X}");
                let mut ack = hex("1800fe510000010508800b000100000000010000f0085c0000000000");
                let mut done = hex("1400f251000001050a000b0001000000060100001c0a5c00");
                for part in [&mut ack, &mut done] {
                    part[6..8].copy_from_slice(&node.to_le_bytes());
                    part[10..12].copy_from_slice(&b[10..12]);
                }
                ack.extend(done);
                for frame in frames {
                    let mut msg = Fake::incoming(node, rx, &frame);
                    self.stamp += 10_000;
                    msg[20..24].copy_from_slice(&self.stamp.to_le_bytes());
                    ack.extend(msg);
                }
                if m.steps.is_empty() && self.script.len() == 1 {
                    match self.interrupt {
                        "stop" => self.control.stop(),
                        "power" => self.fake.power_lost = true,
                        "extra" => ack.extend(Fake::incoming(node, rx, &[3, 0x7f, 0x19, 0x31])),
                        _ => {}
                    }
                }
                self.fake.queue.extend(ack.chunks(13).map(|p| p.to_vec()));
                return Ok(());
            }
            _ => {}
        }
        self.fake.send(b)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

fn run(year: u16, modules: Vec<Module>, failure: Option<&'static str>) -> crate::Analysis {
    let (engine, hs, ms): (_, &[u32], &[u32]) = if year == 2008 {
        (
            "3.6 TDV8",
            &[
                0x2a, 0x10, 0x18, 0x19, 0x1a, 0x1c, 0x20, 0x2b, 0x32, 0x58, 0x5a, 0x60, 0x70,
            ],
            &[0x80, 0x6d, 0x99, 0x9c, 0xba, 0xc0, 0xda],
        )
    } else {
        (
            "5.0 V8 SC",
            &[
                0x756, 0x7e0, 0x720, 0x737, 0x760, 0x761, 0x765, 0x792, 0x795, 0x7d3, 0x7e1,
            ],
            &[0x727, 0x705, 0x766, 0x776, 0x785],
        )
    };
    let routes = [(CAN, hs), (MS, ms)]
        .into_iter()
        .flat_map(|(bus, ids)| {
            ids.iter().map(move |&id| {
                if year == 2008 {
                    (bus, 0x18da00f1 | id << 8, 0x18daf100 | id)
                } else {
                    (bus, id, id + 8)
                }
            })
        })
        .collect();
    let control = Arc::new(SurveyControl::default());
    let mut peer = Peer {
        fake: Fake::default(),
        commands: 0,
        routes,
        script: modules.into(),
        active: None,
        control: control.clone(),
        stamp: 0,
        interrupt: failure.unwrap_or_default(),
    };
    let (note, log) = exchange(
        &mut peer,
        Mode::Inspection(year, engine.into(), control.clone()),
    );
    assert_eq!(
        note.contains("Incomplete session"),
        failure.is_some(),
        "{failure:?} {note}"
    );
    assert!(
        peer.active.is_none() && peer.script.is_empty(),
        "{failure:?} {note}"
    );
    assert!(peer.fake.ops.ends_with(&[7, 5]));
    if failure.is_none() {
        assert!(peer.routes.is_empty());
        assert_eq!(control.progress() as usize, hs.len() + ms.len());
        let channels: Vec<_> = peer
            .fake
            .requests
            .iter()
            .filter(|r| matches!(word(r, 8), 6 | 7))
            .map(|r| (word(r, 4), word(r, 8)))
            .collect();
        assert_eq!(channels, [(CAN, 6), (CAN, 7), (MS, 6), (MS, 7)]);
    }
    crate::analyze(crate::annotate_scan(log, note, "inspection".into(), year))
}

#[test]
fn inspection_mixed_responses_on_each_network_and_width() {
    for year in [2008, 2010] {
        let count = if year == 2008 { 20 } else { 16 };
        let mut modules = vec![];
        for i in 0..count {
            let mut m = Module::default();
            match i {
                0 => m.read(&VIN_QUERY, &hex("7f2231")),
                2 => m.read(&VIN_QUERY, &[]),
                3 | 4 => {
                    m.vin(year);
                    m.read(&FAULTS, if i == 3 { &[] } else { &[0x7f, 0x19, 0x31] });
                }
                5..=8 => {
                    m.vin(year);
                    m.read(&FAULTS, LIST);
                    let response = match i {
                        5 => vec![],
                        6 => hex("7f1911"),
                        7 => hex("7f1912"),
                        _ => hex("7f1931"),
                    };
                    m.read(&INDEX, &response);
                    m.parts();
                }
                _ => {
                    m.complete(year, 2);
                    // Response pending before the initial index.
                    m.steps[3].1.insert(0, hex("037f1978"));
                }
            }
            modules.push(m);
        }
        let a = run(year, modules, None);
        assert_eq!((a.damaged, a.skipped, a.vins.len()), (0, 0, 1));
        assert_eq!(a.scan_outcome.unwrap().unanswered_windows, 3);
        assert_eq!(a.faults.len(), count - 4);
        assert_eq!(a.module_parts.len(), 5 * (count - 4));
        assert_eq!(a.freeze_frames.len(), 2 * (count - 8));
        assert_eq!(
            a.snapshot_coverage.iter().filter(|c| c.verified).count(),
            count - 8
        );
        for bus in ["hs0 ", "ms0 "] {
            assert!(a.freeze_frames.iter().any(|r| r.source.starts_with(bus)));
        }
    }
}

#[test]
fn inspection_limits_before_first_excess_record() {
    let mut modules = vec![];
    for count in [32, 31] {
        let mut m = Module::default();
        m.complete(2008, count);
        modules.push(m);
    }
    let mut excess = Module::default();
    excess.vin(2008);
    excess.read(&FAULTS, LIST);
    excess.read(&INDEX, &entries(2));
    modules.push(excess);
    assert_eq!(run(2008, modules, Some("total")).freeze_frames.len(), 63);

    let mut m = Module::default();
    m.vin(2008);
    m.read(&FAULTS, LIST);
    m.read(&INDEX, &entries(33));
    assert!(run(2008, vec![m], Some("per ECU")).freeze_frames.is_empty());

    let modules = (0..20)
        .map(|i| {
            let mut m = Module::default();
            m.complete(2008, if i < 2 { 32 } else { 0 });
            m
        })
        .collect();
    let a = run(2008, modules, None);
    assert_eq!(a.freeze_frames.len(), 64);
    assert_eq!(a.faults.len(), 20);
}

#[test]
fn inspection_requires_permission_and_matching_local_vin() {
    for serial in [false, true] {
        let stop = Arc::new(SurveyControl::default());
        let call = |confirmed| {
            crate::inspection_capture(2008, "3.6 TDV8".into(), serial, confirmed, stop.clone())
        };
        let denied = call(false);
        assert!(denied.log.is_empty() && denied.note.contains("confirmation"));
        stop.stop();
        let cancelled = call(true);
        assert!(cancelled.log.is_empty() && cancelled.note.contains("Stopped by operator"));
    }
    let mut silent = Module::default();
    silent.read(&VIN_QUERY, &[]);
    let mut refused = Module::default();
    refused.read(&VIN_QUERY, &hex("7f2231"));
    run(2008, vec![silent, refused], Some("no anchors"));

    let mut first = Module::default();
    first.complete(2008, 1);
    let mut other = Module::default();
    other.vin(2008);
    other.steps[1].1[1][7] = b'7';
    run(2008, vec![first, other], Some("different VIN"));
    let mut wrong = Module::default();
    wrong.vin(2010);
    run(2008, vec![wrong], Some("wrong year"));
}

#[test]
fn inspection_rejects_changes_and_stops_before_followup() {
    for (case, step, bytes) in [
        ("invalid fault", 2, "5902af132b2210"),
        ("denied index", 3, "7f1922"),
        ("pending without reply", 3, "7f1978"),
        ("wildcard", 3, "5903132b22ff"),
        ("duplicate", 3, "5903132b2201132b2201"),
        ("negative record", 4, "7f1931"),
        ("missing record", 4, ""),
        ("wrong record", 4, "5904132b2209020105040064"),
        ("index changed", 6, "5903132b2202"),
        ("refused index recheck", 6, "7f1931"),
        ("fault changed", 7, "5902af132b2208"),
        ("refused fault recheck", 7, "7f1931"),
        ("wrong part", 8, "62f19153494d31"),
        ("part denied", 8, "7f2233"),
        ("missing part after NRC 31", 10, ""),
    ] {
        let mut m = Module::default();
        m.complete(2008, 1);
        let frame = m.steps[step].0;
        m.steps.truncate(step);
        m.read(&frame[1..=frame[0] as usize], &hex(bytes));
        run(2008, vec![m], Some(case));
    }
    for (case, steps) in [
        ("stop", 2),
        ("stop", 4),
        ("stop", 6),
        ("stop", 9),
        ("power", 6),
        ("extra", 4),
    ] {
        let mut m = Module::default();
        m.complete(2008, 1);
        m.steps.truncate(steps);
        run(2008, vec![m], Some(case));
    }
}

#[test]
fn expired_inspection_does_not_send_a_followup() {
    let mut fake = Fake::default();
    let r = survey::plan(2008)[0];
    let mut io = link(&mut fake);
    io.start_raw(r.bus, false).unwrap();
    let error = io
        .checked_query(
            r,
            &SurveyControl::default(),
            jlr::Read::Vin,
            Some(Instant::now()),
        )
        .unwrap_err();
    assert!(error.contains("time limit"));
    assert!(!fake.ops.contains(&8));
}

#[test]
fn inspection_2008_native_serial_stream() {
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read as _, Write as _};
    // 13 setup, bus switch and teardown commands, 10 refused VIN reads
    // (5 each), 10 full modules (26 each), 61 snapshot records (3 each)
    // and 6 index flow controls. The second wrap lands on MS close.
    const COMMANDS: usize = 13 + 10 * 5 + 10 * 26 + 61 * 3 + 6;
    let (mut tty, host) = TTYPort::pair().unwrap();
    tty.set_timeout(Duration::from_secs(5)).unwrap();
    let control = Arc::new(SurveyControl::default());
    let selected = control.clone();
    let handler = std::thread::spawn(move || {
        let routes = survey::plan(2008);
        let mut peer = Peer {
            fake: Fake::default(),
            commands: 0,
            control: selected,
            routes: routes
                .iter()
                .map(|r| (r.bus.channel(), r.target.0, r.target.1))
                .collect(),
            script: routes
                .iter()
                .map(|r| {
                    let mut m = Module::default();
                    match r.module {
                        "PCM" => m.complete(2008, 32),
                        "RLM" => m.complete(2008, 2),
                        "ACM" => m.complete(2008, 27),
                        "TCM" | "TCCM" | "VDM" | "IPC" | "RBM" | "TPM" | "DCSM" => {
                            m.complete(2008, 0)
                        }
                        _ => m.read(&VIN_QUERY, &hex("7f2231")),
                    }
                    m
                })
                .collect(),
            active: None,
            stamp: 0,
            interrupt: "",
        };
        for _ in 0..COMMANDS {
            let mut header = [0; 4];
            tty.read_exact(&mut header).unwrap();
            let n = word(&header, 0);
            assert!((12..=48).contains(&n));
            assert_eq!(word(&header, 2), n ^ 0x51e6);
            let mut command = header.to_vec();
            command.resize(usize::from(n) + 4, 0);
            tty.read_exact(&mut command[4..]).unwrap();
            peer.send(&command).unwrap();
            for chunk in peer.fake.queue.drain(..) {
                tty.write_all(&chunk).unwrap();
            }
            if word(&command, 8) == 5 {
                break;
            }
        }
        assert_eq!(peer.commands, COMMANDS);
        assert!(peer.script.is_empty() && peer.routes.is_empty());
        assert_eq!(peer.fake.ops.first(), Some(&0x109));
        assert!(peer.fake.ops.ends_with(&[7, 5]));
        let tail = &peer.fake.requests[peer.fake.requests.len() - 3..];
        let close: Vec<_> = tail
            .iter()
            .map(|b| (word(b, 4), word(b, 8), word(b, 10)))
            .collect();
        assert_eq!(close, [(DEVICE, 12, 255), (MS, 7, 1), (DEVICE, 5, 2)]);
        tty
    });
    let (note, log) = crate::mongoose::serial_survey_test(
        host,
        Mode::Inspection(2008, "3.6 TDV8".into(), control),
    );
    drop(handler.join().unwrap());
    assert!(!note.contains("Incomplete session"), "{note}");
    let tagged = crate::annotate_scan(log, note, "inspection".into(), 2008);
    assert!(crate::capture::inspection_log(&tagged));
    let a = crate::analyze(tagged);
    let outcome = a.scan_outcome.unwrap();
    assert!(!outcome.incomplete && !outcome.cleanup_uncertain);
    assert_eq!(outcome.survey_fault_reads_skipped.len(), 10);
    assert_eq!((a.damaged, a.skipped, a.packets.len()), (0, 0, 181));
    assert_eq!(
        (
            a.uds_sources.len(),
            a.faults.len(),
            a.freeze_frames.len(),
            a.module_parts.len()
        ),
        (20, 10, 61, 50)
    );
    assert_eq!(a.snapshot_coverage.len(), 10);
    assert!(a.snapshot_coverage.iter().all(|c| c.verified));
}
