//! dgcarr's linux-filter-probe-20260913T113817Z.trace, firmware 1.1.16.0.
//! USB-only bench probe. Replay the packet bytes and read boundaries, not timing.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Default)]
struct Replay {
    sent: Option<Vec<u8>>,
    chunks: VecDeque<Vec<u8>>,
}

impl Pipe for Replay {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        assert!(self.sent.replace(data.to_vec()).is_none());
        Ok(())
    }

    fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
        assert!(self.sent.is_some());
        Ok(self.chunks.pop_front())
    }
}

// Keep this concrete. No recorded operation can reach a physical Pipe.
fn exchange_bytes(
    link: &mut Link<'_, Replay>,
    outbound: Vec<u8>,
    chunks: Vec<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    link.pipe.chunks = chunks.into();
    let response = link.command(word(&outbound, 4), word(&outbound, 8), &outbound[16..]);
    assert_eq!(link.pipe.sent.take().unwrap(), outbound);
    assert!(link.pipe.chunks.is_empty() && link.rx.is_empty());
    response
}

#[test]
fn filter_trace_wrap_with_bytewise_input() {
    // Trace lines 511–514. Deliberately split every header and payload byte.
    let mut pipe = Replay::default();
    let mut link = link(&mut pipe);
    link.seq = 254;
    for (outbound, inbound) in [
        (
            "1c00fa51010500000d00ff00000000000000000000000104000007ff000001f9",
            "1800fe51000001050d80ff00000000000000000090c90000f0340000",
        ),
        (
            "1c00fa51010500000d000100000000000000000000000104000007ff000001fa",
            "1800fe51000001050d80010000000000000000003063990090360000",
        ),
    ] {
        let expected = hex(inbound);
        let chunks = expected.iter().map(|&byte| vec![byte]).collect();
        let response = exchange_bytes(&mut link, hex(outbound), chunks).unwrap();
        assert_eq!(response, expected[4..]);
    }
}

#[test]
#[ignore = "Optional public MongoosePro filter probe, see TECHNICAL.md"]
fn filter_trace_all_1041_exchanges() {
    let trace = std::fs::read_to_string(std::env::var("RR_FILTER_TRACE").unwrap()).unwrap();
    assert_eq!(
        &Sha256::digest(trace.as_bytes())[..],
        hex("75f06a81dd7875d3e1e8977979e208894ececcd35c8ee1cb077f8e0ba0b8d97e")
    );
    let mut exchanges: Vec<(Vec<u8>, Vec<Vec<u8>>)> = Vec::new();
    for row in trace.lines().skip(1) {
        let mut fields = row.split_ascii_whitespace().skip(1);
        let direction = fields.next().unwrap();
        let bytes = hex(fields.next().unwrap());
        match direction {
            "OUT" => exchanges.push((bytes, Vec::new())),
            "IN" => exchanges.last_mut().unwrap().1.push(bytes),
            _ => panic!("Unknown transfer direction"),
        }
    }
    assert_eq!(exchanges.len(), 1041);
    let mut pipe = Replay::default();
    let mut link = link(&mut pipe);
    for (i, (outbound, chunks)) in exchanges.into_iter().enumerate() {
        assert_eq!(word(&outbound, 10) as usize, i % 255 + 1);
        let expected = chunks.concat();
        let response = exchange_bytes(&mut link, outbound, chunks);
        if i + 1 == 1036 {
            // The probe deliberately removed a handle after clearing the table.
            assert_eq!(long(&expected, 16), 0x200);
            assert_eq!(
                response.unwrap_err(),
                "Adapter command 000E failed, status 00000200"
            );
        } else {
            assert_eq!(response.unwrap(), expected[4..], "exchange {}", i + 1);
        }
    }
}
