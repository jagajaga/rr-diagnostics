//! One bounded, serial-only receive pass. The independent packet check limits
//! the host's commands. It cannot certify electrical silence or pin routing.
use super::*;

struct Listen<'a, T, F> {
    io: &'a mut T,
    stable: F,
    opening: bool,
}

impl<T: Pipe, F: Fn() -> bool> Pipe for Listen<'_, T, F> {
    fn needs_echo(&self) -> bool {
        false
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.io.receive(timeout)
    }

    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let data = b.get(16..).ok_or("Missing adapter header")?;
        let node = word(b, 4);
        let op = word(b, 8);
        let allowed = match (node, op) {
            (DEVICE, 0x109 | 0x103) | (CAN | MS, 7) => data.is_empty(),
            (DEVICE, 12) => data == [3, 0, 0, 0],
            (CAN, 6) => data == [0, 1, 0, 0x10, 0x20, 0xa1, 7, 0],
            (MS, 6) => data == [0, 1, 0, 0x10, 0x48, 0xe8, 1, 0],
            (CAN, 18) => data == [1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0],
            (MS, 18) => data == [1, 0, 0, 0, 3, 0, 0, 0, 11, 0, 0, 0],
            (CAN | MS, 13) => data == [0, 0, 0, 0, 0, 1, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0],
            (CAN | MS, 14) => data.len() == 8 && data[..4] == [0; 4],
            _ => false,
        };
        if !allowed || b != request(node, op, word(b, 10), data) {
            return Err("Command outside CAN listen sequence".into());
        }
        // Filter removal and close on the original file descriptor are still
        // required after the operator withdraws permission.
        if !matches!(op, 14 | 7) && !(self.stable)() {
            return Err("USB connection or recording request changed".into());
        }
        if op == 6 {
            self.opening = true;
        }
        self.io.send(b)
    }
}

/// Keep the full candump local. Only the frame and distinct ID totals for
/// HS followed by MS may be returned over the count-only relay.
pub(crate) fn listen_29(
    io: &mut impl Pipe,
    stable: impl Fn() -> bool,
) -> Result<(String, [u16; 4]), String> {
    let mut pipe = Listen {
        io,
        stable,
        opening: false,
    };
    let mut link = link(&mut pipe);
    let (board, tick) = link.identify(&Mode::StartupOnly)?;
    link.ensure_running(&Mode::StartupOnly, board, tick)?;
    let mut counts = [0; 4];
    for (bus, totals) in [Bus::Hs29, Bus::Ms29]
        .into_iter()
        .zip(counts.chunks_exact_mut(2))
    {
        link.listen_ids = Some(Default::default());
        link.power()?;
        if !link.rx.is_empty() {
            return Err("Unexpected data before opening CAN".into());
        }
        let start = link.count;
        link.pipe.opening = false;
        let result = link
            .start_raw(bus, true)
            .and_then(|_| link.add_filter(bus.channel(), &bus.filter(None)))
            .and_then(|_| link.collect(2000));
        // start_raw selects a channel before sending. If the approval was
        // revoked before the open could leave this host, do not send a close.
        let errors = if link.pipe.opening {
            link.close()
        } else {
            Vec::new()
        };
        if !errors.is_empty() {
            return Err(format!("CAN cleanup uncertain · {}", errors.join(" · ")));
        }
        result?;
        // Link::ingest caps the whole log at 50,000 accepted frames.
        totals[0] = (link.count - start) as u16;
        totals[1] = link.listen_ids.take().unwrap().len() as u16;
        if !(link.pipe.stable)() {
            return Err("USB connection or recording request changed".into());
        }
    }
    Ok((link.log, counts))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listen_29_blocks_active_or_malformed_commands() {
        struct NoWrites;
        impl Pipe for NoWrites {
            fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                unreachable!()
            }
            fn send(&mut self, _: &[u8]) -> Result<(), String> {
                panic!("command escaped")
            }
        }
        let mut protected = Listen {
            io: &mut NoWrites,
            stable: || true,
            opening: false,
        };
        for packet in [
            request(CAN, 8, 1, &[0; 24]),
            request(MS, 8, 1, &[0; 24]),
            request(CAN, 6, 1, &[0, 1, 0, 0, 0x20, 0xa1, 7, 0]),
            request(MS, 6, 1, &[0, 1, 0, 0x10, 0x20, 0xa1, 7, 0]),
            request(CAN, 13, 1, &Bus::Hs11.filter(None)),
            request(DEVICE, 3, 1, &[]),
            request(DEVICE, 12, 1, &[4, 0, 0, 0]),
            request(pin8::LINE, 6, 1, &[0; 8]),
            request(ISO, 7, 1, &[]),
            vec![0; 15],
        ] {
            assert!(protected.send(&packet).is_err());
        }
        let mut wrong = request(CAN, 7, 1, &[]);
        wrong[12] = 1;
        assert!(protected.send(&wrong).is_err());
    }
}
