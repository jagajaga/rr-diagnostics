//! Synthetic USB envelopes around the fictional body.jsonl traffic.
//! No USB access, vehicle addresses or recordings from a car are used here.
use crate::inspect_usb_trace;
use serde_json::Value;

const VIN: &str = "SALLMAM738A123456";
const ENGINE: &str = "3.6 TDV8";
const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/body-usb.pcap");
const LINE: u16 = 0x301;
const OUT: u8 = 1;
const IN: u8 = 0x82;
type Bulk = (u8, Vec<u8>);

fn words(fields: &[u32]) -> Vec<u8> {
    fields.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn envelope(to: u16, from: u16, op: u16, seq: u16, bytes: &[u8]) -> Vec<u8> {
    let n = 12 + bytes.len() as u16;
    let flags = u16::from(matches!(op, 8 | 0x8008 | 10));
    let mut b: Vec<_> = [n, n ^ 0x51e6, to, from, op, seq, flags, 0]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    b.extend(bytes);
    b
}

fn command(tape: &mut Vec<Bulk>, node: u16, op: u16, data: &[u8]) {
    let seq = (tape.iter().filter(|(ep, _)| *ep == OUT).count() + 1) as u16;
    tape.push((OUT, envelope(node, 0, op, seq, data)));
    let answer = match op {
        0x100 => vec![],
        0x109 => {
            let mut board = vec![0; 168];
            board[8..12].copy_from_slice(&[5, 1, 1, 1]);
            board[20..24].copy_from_slice(&0x01010800u32.to_le_bytes());
            board[24..28].copy_from_slice(&0x01011000u32.to_le_bytes());
            board
        }
        8 => words(&[0x100, 0, 0]),
        _ => vec![0; 9],
    };
    let mut reply = envelope(0, node, op | 0x8000, seq, &answer);
    if op == 8 {
        reply.extend(envelope(0, node, 10, seq, &words(&[0x106, 0])));
    }
    tape.push((IN, reply));
}

fn serial(tape: &mut Vec<Bulk>, dir: &str, data: &[u8]) {
    let mut body = words(&[0, 0, data.len() as u32]);
    body.extend(data);
    match dir {
        "tx" => command(tape, LINE, 8, &body),
        "rx" => tape
            .last_mut()
            .unwrap()
            .1
            .extend(envelope(0, LINE, 9, 0, &body)),
        _ => panic!("unknown serial direction"),
    }
}

fn open() -> Vec<Bulk> {
    let mut tape = vec![];
    for op in [0x100, 0x109, 3, 0x109] {
        command(&mut tape, 1, op, &[]);
    }
    command(&mut tape, LINE, 6, &words(&[0, 9600]));
    command(&mut tape, LINE, 0x12, &words(&[1, 8, 0]));
    command(&mut tape, LINE, 0x10, &words(&[1, 0x16, 2]));
    tape
}

fn close(tape: &mut Vec<Bulk>) {
    command(tape, LINE, 7, &[]);
    command(tape, 1, 5, &[]);
}

fn tape() -> Vec<Bulk> {
    let mut tape = open();
    for row in include_str!("../../tests/fixtures/body.jsonl")
        .lines()
        .skip(1)
    {
        let v: Value = serde_json::from_str(row).unwrap();
        let data = v["data"].as_str().unwrap();
        let decoded: Vec<_> = (0..data.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&data[i..i + 2], 16).unwrap())
            .collect();
        serial(&mut tape, v["dir"].as_str().unwrap(), &decoded);
    }
    close(&mut tape);
    tape
}

// Emit a complete submit and completion for every transfer. Values identify
// this fixture only. Packet order follows the USB host, not a bus clock.
fn capture(tape: &[Bulk]) -> Vec<u8> {
    let mut file = words(&[0xa1b2c3d4, 0x00040002, 0, 0, 65535, 249]);
    for (i, (endpoint, data)) in tape.iter().enumerate() {
        let irp = i as u32 + 1;
        for info in [0u8, 1] {
            let body: &[u8] = if (*endpoint == OUT) == (info == 0) {
                data
            } else {
                &[]
            };
            let size = body.len() as u32 + 27;
            file.extend(words(&[
                100,
                irp * 1000 + u32::from(info) * 100,
                size,
                size,
            ]));
            file.extend(27u16.to_le_bytes());
            file.extend(words(&[irp, 0, 0]));
            file.extend([9, 0, info, 2, 0, 1, 0, *endpoint, 3]);
            file.extend((body.len() as u32).to_le_bytes());
            file.extend(body);
        }
    }
    file
}

// Exercise the boundary between the USB importer and the Mac approval
// checks with synthetic input only. No file is written or sent to a device.
fn check_ds2_export(reference: &str, action: &str) {
    assert!(!crate::ds2_recording(reference, action));
    let log = reference.replace("reference", "recording");
    assert!(crate::ds2_result_matches(
        reference.into(),
        log.clone(),
        action.into(),
        2008,
        ENGINE.into()
    ));
    for other in ["parking", "heater", "body"] {
        assert_eq!(crate::ds2_recording(&log, other), other == action);
    }
}

fn check_body(file: Vec<u8>) {
    let r = inspect_usb_trace(file, "BPM".into(), VIN.into());
    assert!(r.ds2, "{}", r.summary);
    let log = r.reference.expect(&r.summary);
    let h: Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    assert_eq!(h["origin"], "reference");
    assert_eq!(h["vin"], VIN);
    assert_eq!(h["module"], "BPM");
    assert_eq!(h["pin"], 8);
    check_ds2_export(&log, "body");
    let expected = crate::body_review(log.clone(), 2008, ENGINE.into()).unwrap();
    assert_eq!(r.review.as_deref(), Some(expected.as_str()));
    let a = crate::analyze(log);
    assert_eq!(a.packets.len(), 3);
    let m = a.body_memory.unwrap();
    assert_eq!(m.source, "DS2 ED");
    assert_eq!(m.faults.len(), 2);
    assert_eq!(m.faults[0].code, "0x0117");
    assert_eq!(m.faults[1].raw, "3001");
}

#[test]
fn trace_fixture_and_fragmented_usb_both_preserve_body_evidence() {
    let tape = tape();
    assert_eq!(capture(&tape), FIXTURE);
    check_body(FIXTURE.to_vec());
    let r = inspect_usb_trace(FIXTURE.to_vec(), String::new(), String::new());
    assert!(r.ds2 && !r.summary.is_empty());
    assert!(r.reference.is_none() && r.review.is_none());
    for width in [3, 17, 64] {
        let bulk: Vec<_> = tape
            .iter()
            .flat_map(|(ep, data)| data.chunks(width).map(move |d| (*ep, d.to_vec())))
            .collect();
        check_body(capture(&bulk));
    }
}

#[test]
fn trace_bad_labels_cannot_qualify_the_body_exchange() {
    // SCLM shares the two-byte record shape. A shape alone cannot verify
    // the operator's module label. These cases are structurally incompatible.
    for (name, vin) in [
        ("", VIN),
        ("BPM", ""),
        ("BPM", "SALLMAM73AA123456"),
        ("BPM", "SALLMAM738A12345I"),
        ("PAM", VIN),
        ("AHCM", VIN),
        ("HVAC", VIN),
        ("LCM", VIN),
        ("RAIN", VIN),
        ("DSM", VIN),
    ] {
        let r = inspect_usb_trace(FIXTURE.to_vec(), name.into(), vin.into());
        assert!(r.reference.is_none() && r.review.is_none(), "{name} {vin}");
    }
}

fn reject(file: Vec<u8>, reason: &str) {
    let r = inspect_usb_trace(file, "BPM".into(), VIN.into());
    assert!(
        r.reference.is_none() && r.review.is_none() && !r.summary.is_empty(),
        "{reason} · {}",
        r.summary
    );
}

#[test]
fn trace_packet_structure_and_transport_failures_block_export() {
    for cut in [0, 4, 23, 24, 39, 66, 100, FIXTURE.len() - 1] {
        reject(FIXTURE[..cut].to_vec(), "cut record");
    }
    for (offset, reason) in [
        (0, "signature"),
        (4, "pcap version"),
        (20, "link type"),
        (32, "captured length"),
        (36, "original length"),
        (40, "USBPcap header size"),
        (50, "USB status"),
        (56, "wrong direction"),
        (61, "endpoint"),
        (62, "transfer kind"),
        (63, "payload length"),
    ] {
        let mut bytes = FIXTURE.to_vec();
        bytes[offset] ^= 1;
        reject(bytes, reason);
    }
    let mut bytes = FIXTURE.to_vec();
    bytes[24..28].copy_from_slice(&101u32.to_le_bytes());
    reject(bytes, "timestamp reversal");
    let mut bytes = FIXTURE.to_vec();
    bytes[32..40].fill(0xff);
    reject(bytes, "overflow length");
    let mut bytes = FIXTURE.to_vec();
    bytes.extend([0; 7]);
    reject(bytes, "partial trailing header");
    let mut bytes = FIXTURE.to_vec();
    // Complete the first OUT on another device. URB data alone would look fine.
    let second_record = 24 + 16 + 27 + 16;
    bytes[second_record + 16 + 19] ^= 2;
    reject(bytes, "device swap");
}

#[test]
fn trace_commands_and_data_must_be_one_complete_read() {
    for (transfer, at, reason) in [
        (3, 24, "board type"),
        (7, 25, "firmware state"),
        (7, 40, "firmware version"),
        (8, 20, "baud"),
        (10, 20, "pin"),
        (12, 24, "parity"),
        (13, 16, "configuration refusal"),
        (14, 2, "envelope length check"),
        (15, 10, "wrong acknowledgement"),
        (15, 28 + 10, "wrong completion"),
        (15, 28 + 16, "failure status"),
        (16, 24, "serial length"),
        (17, 52 + 16, "RX status"),
        (17, 52 + 24, "RX length"),
        (19, 52 + 28 + 8, "DS2 checksum"),
        (21, 16, "channel close error"),
        (23, 16, "device close error"),
    ] {
        let mut t = tape();
        t[transfer].1[at] ^= 1;
        reject(capture(&t), reason);
    }
    let mut t = tape();
    t[17].1.drain(28..52);
    reject(capture(&t), "missing completion");
    let mut t = tape();
    // The full count reply precedes its completion. Reject even if both
    // envelopes arrive together and every DS2 byte is correct.
    t[17].1[28..].rotate_left(24);
    reject(capture(&t), "premature RX");
    let mut t = tape();
    let count = &mut t[17].1[80..];
    count[2] = 0xb1;
    count[4] ^= 0x11;
    reject(capture(&t), "negative DS2 with valid checksum");
    let mut t = tape();
    let q = &mut t[18].1[28..];
    q[3] ^= 1;
    q[4] ^= 1;
    reject(capture(&t), "wrong block with valid checksum");
    let mut t = tape();
    t.truncate(20);
    reject(capture(&t), "missing cleanup");
    serial(&mut t, "tx", &[0xed, 5, 4, 1, 0xed]);
    serial(&mut t, "rx", &[0xed, 9, 0xa0, 2, 0x17, 0x63, 0x30, 1, 3]);
    close(&mut t);
    reject(capture(&t), "extra valid request");
}

fn serial_pair(t: &mut Vec<Bulk>, request: &[u8], response: &[u8]) {
    for (direction, data) in [("tx", request), ("rx", response)] {
        let mut frame = vec![0xed, data.len() as u8 + 3];
        frame.extend(data);
        frame.push(frame.iter().fold(0, |x, b| x ^ b));
        serial(t, direction, &frame);
    }
}

#[test]
fn trace_export_uses_the_specific_parking_or_heater_method() {
    for name in ["PAM", "AHCM"] {
        let mut t = open();
        serial_pair(&mut t, &[0], &[0xa0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
        if name == "PAM" {
            for block in [1, 2] {
                let mut data = [0; 29];
                data[0] = 0xa0;
                data[3] = if block == 1 { 0x80 } else { 0x40 };
                serial_pair(&mut t, &[4, block], &data);
            }
        } else {
            serial_pair(&mut t, &[4, 0], &[0xa0, 1]);
            serial_pair(&mut t, &[4, 1], &[0xa0, 1, 2, 8, 1]);
        }
        close(&mut t);
        let result = inspect_usb_trace(capture(&t), name.into(), VIN.into());
        let reference = result.reference.expect(&result.summary);
        check_ds2_export(&reference, if name == "PAM" { "parking" } else { "heater" });
        let review = if name == "PAM" {
            crate::gateway_review(reference, 2008, ENGINE.into())
        } else {
            crate::heater_review(reference, 2008, ENGINE.into())
        };
        assert!(review.is_some());
        assert_eq!(review, result.review);
        reject(capture(&t), "cannot use this shape as BPM");
    }
}

#[test]
#[ignore = "Set RR_USBPCAP_ROOT to the original public Windows capture directory"]
fn trace_original_board_and_can_captures() {
    use sha2::{Digest, Sha256};
    let root = std::path::PathBuf::from(std::env::var_os("RR_USBPCAP_ROOT").unwrap());
    for (name, digest, commands, frames) in [
        (
            "20260913T160645-b1-open-close",
            "b63410c6974e330692dc03e2aa8bc68b305883b4cc77dd8b81225f03e9ce28f9",
            8,
            0,
        ),
        (
            "20260913T161923-e1-obd-mode01-pid00",
            "b754c2676b9501d3bc5b3c2a1925b48eca92b650524d762ea6be969b42b81a31",
            14,
            1,
        ),
        (
            "20260913T161953-e2-obd-mode09-pid02-vin",
            "263d96a4f31006c29bbef49e7ee455b6fef8e0f76dd604e0f74dbff561952b26",
            14,
            3,
        ),
        (
            "20260913T161857-d1-wildcard-pass",
            "ec805b3dd7adc3366546617727fb8b95ccc25406d1b13f54c97141cf42cd9991",
            13,
            9869,
        ),
    ] {
        let bytes = std::fs::read(root.join(name).join("wire.pcap")).unwrap();
        assert_eq!(
            crate::gateway::hex(&Sha256::digest(&bytes)).to_lowercase(),
            digest
        );
        let r = inspect_usb_trace(bytes, "BPM".into(), VIN.into());
        if std::env::var_os("RR_CHECK_PCAPNG").is_some() {
            let ng = std::fs::read(root.join(name).join("wire.pcapng")).unwrap();
            assert!(ng.starts_with(&[10, 13, 13, 10]));
            let other = inspect_usb_trace(ng, "BPM".into(), VIN.into());
            assert_eq!(other.summary, r.summary);
            assert_eq!(other.can_log, r.can_log);
            assert_eq!(other.responses, r.responses);
            assert!(!other.ds2 && other.reference.is_none() && other.review.is_none());
        }
        println!("{name} · {}", r.summary);
        assert!(r.summary.contains("Board 5 · status 1 · firmware 1.1.16.0"));
        assert!(r.summary.contains(&format!("· {commands} commands")));
        if frames == 0 {
            assert!(r.summary.contains("No vehicle channel opened."));
        } else {
            let plural = if frames == 1 { "" } else { "s" };
            assert!(r.summary.ends_with(&format!(
                "HS-CAN · 500 kbit/s · 11-bit · {frames} received frame{plural}"
            )));
        }
        assert!(!r.ds2 && r.reference.is_none() && r.review.is_none());
        // Independent USBPcap walk on hq-mac, including every device timestamp.
        let digest = match frames {
            0 => {
                assert!(r.can_log.is_none());
                continue;
            }
            1 => "879462c0d2606dbeacc03cf235c9c4529472d228e82bbda161a78ecebc1aa09c",
            3 => "47402f44e68db217fe8efc5058c030ab304f6afa0839eb79fe9e053f4f7fc273",
            9869 => "ed648e4ed801c988dbaca9982fbbaaa11d0cc4763e323505d04b357372d20409",
            _ => unreachable!(),
        };
        let log = r.can_log.unwrap();
        assert_eq!(
            crate::gateway::hex(&Sha256::digest(log.as_bytes())).to_lowercase(),
            digest
        );
        assert_eq!(r.responses, frames < 4);
        let a = crate::inspect_log(log, !r.responses);
        assert_eq!(a.damaged, 0);
        assert_eq!(a.packets.len(), if r.responses { 1 } else { frames });
        assert!(!r.ds2 && r.reference.is_none() && r.review.is_none());
    }
}

fn can_tape(node: u16, extended: bool) -> Vec<Bulk> {
    let mut t = vec![];
    for op in [0x100, 0x109, 3, 0x109] {
        command(&mut t, 1, op, &[]);
    }
    let flags = if extended { 0x100 } else { 0 };
    let (rate, h, l) = if node == 0x1501 {
        (125000, 3, 11)
    } else {
        (500000, 6, 14)
    };
    command(&mut t, node, 6, &words(&[flags, rate]));
    command(&mut t, node, 0x12, &words(&[1, h, l]));
    for time in [1234567, 1234600] {
        let mut data = words(&[flags, time, 0x00060006]);
        data.extend([
            0,
            0,
            1,
            0x23,
            0xa1,
            if time == 1234567 { 0x10 } else { 0x18 },
        ]);
        t.push((IN, envelope(0, node, 9, 0, &data)));
    }
    command(&mut t, node, 7, &[]);
    command(&mut t, 1, 5, &[]);
    t
}

#[test]
fn trace_rx_log_preserves_times_width_and_bus() {
    for (node, extended, source, id) in [
        (0x0501, false, "usbHS", "123"),
        (0x1501, true, "usbMS", "00000123"),
        (0x0601, false, "usbHS", "123"),
    ] {
        let file = capture(&can_tape(node, extended));
        if node == 0x0501 {
            assert_eq!(file, include_bytes!("../../tests/fixtures/can-usb.pcap"));
        }
        let r = inspect_usb_trace(file, "BPM".into(), VIN.into());
        assert_eq!(r.responses, node == 0x0601);
        assert!(r.summary.contains(if node == 0x1501 {
            "MS-CAN · 125 kbit/s · 29-bit"
        } else {
            "HS-CAN · 500 kbit/s · 11-bit"
        }));
        assert!(r.reference.is_none() && !r.ds2);
        let log = r.can_log.expect(&r.summary);
        assert_eq!(
            log,
            format!("(1.234567) {source} {id}#A110\n(1.234600) {source} {id}#A118\n")
        );
        let a = crate::inspect_log(log, true);
        assert_eq!(a.packets.len(), 2);
        assert_eq!(a.packets[1].bytes, [0xa1, 0x18]);
        assert_eq!(a.damaged, 0);
    }
}
#[test]
fn trace_can_rejects_bad_frames_pins_or_time() {
    for (idx, offset) in [
        (8, 20),
        (10, 20),
        (12, 16),
        (12, 24),
        (12, 26),
        (12, 29),
        (13, 22),
    ] {
        let mut t = can_tape(0x0501, false);
        t[idx].1[offset] ^= 0x40;
        if idx == 13 {
            t[idx].1[20..24].fill(0);
        }
        let r = inspect_usb_trace(capture(&t), String::new(), String::new());
        assert!(r.can_log.is_none(), "{idx} {offset}");
    }
}

#[test]
fn disconnected_board_queries_are_informational_only() {
    for echo in [false, true] {
        let mut t = vec![];
        if echo {
            command(&mut t, 1, 0x100, &[]);
        }
        command(&mut t, 1, 0x109, &[]);
        let r = inspect_usb_trace(capture(&t), "BPM".into(), VIN.into());
        assert!(r.summary.contains("Board query only"), "{}", r.summary);
        assert!(r.summary.contains("Board 5 · status 1 · firmware 1.1.16.0"));
        assert!(!r.ds2 && r.reference.is_none() && r.can_log.is_none());
        command(&mut t, 1, 3, &[]);
        bad_capture(capture(&t));
    }
}

fn bad_capture(bytes: Vec<u8>) {
    let r = inspect_usb_trace(bytes, "BPM".into(), VIN.into());
    assert!(r.summary.starts_with("Cannot use"), "{}", r.summary);
    assert!(!r.ds2 && r.reference.is_none() && r.review.is_none() && r.can_log.is_none());
}

const BODY_NG: &[u8] = include_bytes!("../../tests/fixtures/body-usb.pcapng");
const CAN_NG: &[u8] = include_bytes!("../../tests/fixtures/can-usb.pcapng");

#[test]
fn wireshark_conversions_match_both_classic_exports() {
    check_body(BODY_NG.to_vec());
    for (classic, ng) in [
        (FIXTURE, BODY_NG),
        (
            include_bytes!("../../tests/fixtures/can-usb.pcap").as_slice(),
            CAN_NG,
        ),
    ] {
        let read = |file: &[u8]| inspect_usb_trace(file.to_vec(), "BPM".into(), VIN.into());
        let a = read(classic);
        let b = read(ng);
        assert!(a.reference.is_some() || a.can_log.is_some());
        assert_eq!(a.summary, b.summary);
        assert_eq!(a.reference, b.reference);
        assert_eq!(a.can_log, b.can_log);
        assert_eq!(a.review, b.review);
    }
}

// Construct packet containers independently of the reader. These fixtures
// use optional blocks and nanosecond precision absent in the editcap files.
fn block(kind: u32, mut body: Vec<u8>) -> Vec<u8> {
    body.resize(body.len().next_multiple_of(4), 0);
    let len = body.len() as u32 + 12;
    let mut b = words(&[kind, len]);
    b.extend(body);
    b.extend(len.to_le_bytes());
    b
}

fn ng_packets(classic: &[u8], resolution: u8) -> Vec<Vec<u8>> {
    let mut out = vec![
        block(0x0a0d0d0a, words(&[0x1a2b3c4d, 1, u32::MAX, u32::MAX])),
        block(1, words(&[249, 0, 0x10009, u32::from(resolution), 0])),
    ];
    let mut input = &classic[24..];
    while !input.is_empty() {
        let field = |i| u32::from_le_bytes(input[i..i + 4].try_into().unwrap());
        let us = u64::from(field(0)) * 1_000_000 + u64::from(field(4));
        let ticks = us * if resolution == 9 { 1000 } else { 1 };
        let size = field(8);
        let mut b = words(&[0, (ticks >> 32) as u32, ticks as u32, size, size]);
        b.extend(&input[16..16 + size as usize]);
        b.resize(b.len().next_multiple_of(4), 0);
        b.extend(words(&[0x80004, 0, 0, 0]));
        out.push(block(6, b));
        input = &input[16 + size as usize..];
    }
    out.push(block(5, words(&[0, 0, 0, 0x80005, 0, 0, 0x80007, 0, 0, 0])));
    out
}

#[test]
fn pcapng_integrity_guards() {
    for orig in [
        FIXTURE,
        include_bytes!("../../tests/fixtures/can-usb.pcap").as_slice(),
    ] {
        let parts = ng_packets(orig, 6);
        let stats = parts.len() - 1;
        let r = inspect_usb_trace(parts.concat(), "BPM".into(), VIN.into());
        assert!(
            r.reference.is_some() || r.can_log.is_some(),
            "{}",
            r.summary
        );
        for (index, offset) in [
            (0, 4),
            (0, 8),
            (0, 12),
            (0, 16),
            (0, 24), // size, endian, version, section length, trailer
            (1, 8),
            (1, 12),
            (1, 20),
            (1, 26), // link type, snap length, resolution, end marker
            (2, 0),
            (2, 8),
            (2, 20),
            (2, 24),
            (2, 71), // kind, ID, both lengths, padding
            (2, 76),
            (stats, 8),
            (stats, 24),
            (stats, 36), // packet loss, stats ID, interface and OS loss
        ] {
            let mut bad = parts.clone();
            bad[index][offset] ^= 1;
            bad_capture(bad.concat());
        }
        let mut bad = parts.clone();
        bad[1] = block(1, words(&[249, 0, 0x10009, 6, 0x10009, 9, 0]));
        bad_capture(bad.concat());
        let mut extra = parts.clone();
        extra.insert(3, parts[1].clone());
        bad_capture(extra.concat());
        let mut junk = parts.concat();
        junk.extend(&parts[0]);
        bad_capture(junk);
        let mut damaged = parts.clone();
        let n = damaged[2].len();
        // An empty comment fills the spare word before the end marker.
        // Check the clean form first to isolate the packet error flag.
        damaged[2][n - 20..n - 4].copy_from_slice(&words(&[0x40002, 1, 1, 0]));
        let clean = inspect_usb_trace(damaged.concat(), "BPM".into(), VIN.into());
        assert_eq!(clean.summary, r.summary);
        damaged[2][n - 13] |= 0x80;
        bad_capture(damaged.concat());
        for len in [0, 8, 11, 13, 16, u32::MAX] {
            let mut bad = parts.clone();
            bad[2][4..8].copy_from_slice(&len.to_le_bytes());
            bad_capture(bad.concat());
        }
    }
}

#[test]
fn pcapng_preserves_submicrosecond_order_and_ds2_deadline() {
    let mut parts = ng_packets(FIXTURE, 9);
    check_body(parts.concat());
    let set_time =
        |p: &mut [u8], t: u64| p[12..20].copy_from_slice(&words(&[(t >> 32) as u32, t as u32]));
    let mut bad = parts.clone();
    set_time(&mut bad[2], 100_001_000_002);
    set_time(&mut bad[3], 100_001_000_001);
    bad_capture(bad.concat());
    // First DS2 request is OUT transfer 15. IN transfer 16 contains its completion and reply.
    let tx = 100_015_000_000;
    for (i, p) in parts[33..].iter_mut().enumerate() {
        if p[0] == 6 {
            set_time(p, tx + 5_000_000_000 + i as u64 * 1000);
        }
    }
    check_body(parts.concat());
    for (i, p) in parts[33..].iter_mut().enumerate() {
        if p[0] == 6 {
            set_time(p, tx + 5_000_000_001 + i as u64 * 1000);
        }
    }
    bad_capture(parts.concat());
    let mut overflow = ng_packets(FIXTURE, 6);
    set_time(&mut overflow[2], u64::MAX);
    bad_capture(overflow.concat());
}

#[test]
fn classic_nanoseconds_match_microseconds() {
    let mut b = FIXTURE.to_vec();
    b[..4].copy_from_slice(&0xa1b23c4du32.to_le_bytes());
    let mut i = 24;
    while i < b.len() {
        let us = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap());
        b[i + 4..i + 8].copy_from_slice(&(us * 1000).to_le_bytes());
        i += 16 + u32::from_le_bytes(b[i + 8..i + 12].try_into().unwrap()) as usize;
    }
    let a = inspect_usb_trace(FIXTURE.to_vec(), "BPM".into(), VIN.into());
    let other = inspect_usb_trace(b.clone(), "BPM".into(), VIN.into());
    assert_eq!(a.reference, other.reference);
    b[28..32].copy_from_slice(&1_000_000_000u32.to_le_bytes());
    bad_capture(b);
}

#[test]
fn trace_unknown_bootloader_cannot_export_can_or_ds2() {
    for mut t in [tape(), can_tape(0x0601, false)] {
        for index in [3, 7] {
            t[index].1[36] ^= 1;
        }
        let r = inspect_usb_trace(capture(&t), "BPM".into(), VIN.into());
        assert!(
            r.summary.contains("bootloader 1.1.8.1") && r.summary.contains("No export."),
            "{}",
            r.summary
        );
        assert!(
            !r.ds2
                && !r.responses
                && r.can_log.is_none()
                && r.reference.is_none()
                && r.review.is_none()
        );
    }
}

#[test]
fn version_queries_require_both_words_and_redact_serial() {
    // Tests only. Sequence and widths from B2. The serial is fictional.
    let mut t = open();
    t.truncate(8);
    for (selector, value) in [(43, 0x01011000), (42, 0x01010800)] {
        command(&mut t, 1, 12, &words(&[selector]));
        let seq = (t.len() / 2) as u16;
        t.last_mut().unwrap().1 = envelope(0, 1, 0x800c, seq, &words(&[0, 0, selector, value]));
    }
    command(&mut t, 1, 0x13, &words(&[0]));
    let mut payload = vec![0; 12];
    payload.extend_from_slice(b"REDACTEDTEST0001\0");
    t.last_mut().unwrap().1 = envelope(0, 1, 0x8013, 7, &payload);
    command(&mut t, 1, 5, &[]);
    let read = |rows: &[Bulk]| inspect_usb_trace(capture(rows), String::new(), String::new());
    let result = read(&t);
    assert!(
        result.summary.contains("Both version queries match"),
        "{}",
        result.summary
    );
    assert!(
        !result.summary.contains("REDACTED")
            && result.can_log.is_none()
            && result.reference.is_none()
    );
    for (i, offset) in [
        (3, 36),
        (7, 36),
        (8, 16),
        (9, 24),
        (9, 28),
        (10, 16),
        (11, 24),
        (11, 28),
        (12, 16),
        (13, 24),
        (13, 44),
    ] {
        let mut bad = t.clone();
        bad[i].1[offset] ^= 1;
        assert!(
            read(&bad).summary.starts_with("Cannot use"),
            "{i} at {offset}"
        );
    }
    for length in [10, 12] {
        let mut partial = t[..length].to_vec();
        command(&mut partial, 1, 5, &[]);
        assert!(read(&partial).summary.starts_with("Cannot use"));
    }
}

#[test]
#[ignore = "Set RR_USBPCAP_ROOT to the unmodified B2 and F1 capture directories"]
fn trace_original_version_and_power() {
    use sha2::{Digest, Sha256};
    let root = std::path::PathBuf::from(std::env::var_os("RR_USBPCAP_ROOT").unwrap());
    for (name, digest, line) in [
        (
            "20260913T162339-b2-version",
            "692fdf659b5e191f9bd8bad3ae57d7c63a50e07e879da7c9993f3732bba16c44",
            "Both version queries match the board reply. Serial withheld.",
        ),
        (
            "20260913T161407-f1-vbatt",
            "14c68e001baa776ca3c24257bf588e013161f202e495f2be1567ce5794dc36c6",
            "samples 2 · min 13966 mV · max 14073 mV",
        ),
    ] {
        let bytes = std::fs::read(root.join(name).join("wire.pcap")).unwrap();
        assert_eq!(
            crate::gateway::hex(&Sha256::digest(&bytes)).to_lowercase(),
            digest
        );
        let result = inspect_usb_trace(bytes, String::new(), String::new());
        assert!(
            result
                .summary
                .contains("firmware 1.1.16.0 · bootloader 1.1.8.0"),
            "{}",
            result.summary
        );
        assert!(result.summary.contains(line), "{}", result.summary);
        assert!(
            !result.ds2
                && !result.responses
                && result.reference.is_none()
                && result.can_log.is_none()
        );
    }
}
