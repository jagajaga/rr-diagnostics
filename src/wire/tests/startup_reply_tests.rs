//! Synthetic peer only. Coalesce data into the same USB or serial read so
//! the driver can detect it before sending the next command.
use super::*;

const START: [u16; 5] = [0x109, 0x103, 0x109, 3, 0x109];

#[derive(Clone, Copy, Debug)]
enum Noise {
    Partial,
    FutureReply,
    IndicationBefore,
    IndicationAfter,
}

struct Startup {
    fake: Fake,
    echo: bool,
    stage: usize,
    noise: Noise,
}

impl Pipe for Startup {
    fn needs_echo(&self) -> bool {
        self.echo
    }

    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        self.fake.send(b)?;
        if matches!(word(b, 8), 0x100 | 5) {
            return Ok(());
        }
        let stage = self.fake.ops.len() - 1 - usize::from(self.echo);
        assert!(
            stage <= self.stage,
            "Unexpected startup command after noise"
        );
        assert_eq!(word(b, 8), START[stage]);
        let mut reply: Vec<u8> = self.fake.queue.drain(..).flatten().collect();
        if START[stage] == 0x109 {
            set_board_state(&mut reply, if stage == 0 { 2 } else { 1 });
        }
        if stage == self.stage {
            match self.noise {
                Noise::Partial => reply.push(0x15),
                Noise::FutureReply => {
                    // The next command would be the jump, firmware poll,
                    // device open, board recheck or connector voltage query.
                    let op = START.get(stage + 1).copied().unwrap_or(12);
                    let mut future = Fake::default();
                    let seq = word(b, 10) + 1;
                    let selector = 3u32.to_le_bytes();
                    let payload: &[u8] = if op == 12 { &selector } else { &[] };
                    future.send(&request(DEVICE, op, seq, payload))?;
                    reply.extend(future.queue.into_iter().flatten());
                }
                Noise::IndicationBefore => {
                    let mut indication = hex(FIRST);
                    indication.extend(reply);
                    reply = indication;
                }
                Noise::IndicationAfter => reply.extend(hex(FIRST)),
            }
        }
        self.fake.queue.push_back(reply);
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.fake.receive(timeout)
    }
}

#[test]
fn unexpected_startup_bytes_stop_before_the_next_command() {
    for echo in [false, true] {
        for stage in 0..START.len() {
            for noise in [
                Noise::Partial,
                Noise::FutureReply,
                Noise::IndicationBefore,
                Noise::IndicationAfter,
            ] {
                let mut peer = Startup {
                    fake: Fake::default(),
                    echo,
                    stage,
                    noise,
                };
                let (note, log) = exchange(&mut peer, Mode::Obd);
                let mut expected = if echo { vec![0x100] } else { vec![] };
                expected.extend_from_slice(&START[..=stage]);
                if expected.contains(&3) {
                    expected.push(5);
                }
                assert_eq!(
                    peer.fake.ops, expected,
                    "echo={echo}, stage={stage}, noise={noise:?}, {note}"
                );
                assert!(note.contains("Incomplete") && log.is_empty(), "{note}");
            }
        }
    }
}
