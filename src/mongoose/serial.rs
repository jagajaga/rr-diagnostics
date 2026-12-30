//! Native macOS CDC callout only. Never accept a raw path from a client.
use super::*;
use serialport::{SerialPort, SerialPortInfo, SerialPortType, TTYPort};
use std::io::{ErrorKind, Read, Write};

fn select(ports: Vec<SerialPortInfo>) -> Result<String, String> {
    let mut matching = ports.into_iter().filter(|p| {
        p.port_name.starts_with("/dev/cu.")
            && matches!(&p.port_type,SerialPortType::UsbPort(u) if (u.vid,u.pid)==(0x18e1,0x0104))
    });
    let candidate = matching
        .next()
        .ok_or("No JLR USB serial port. Check USB inventory and cable type.")?;
    if matching.next().is_some() {
        return Err("Multiple matching USB serial ports. Connect only one.".into());
    }
    Ok(candidate.port_name)
}

pub(super) fn path() -> Result<String, String> {
    select(serialport::available_ports().map_err(|e| e.to_string())?)
}

pub(super) struct Cdc(TTYPort);
impl Pipe for Cdc {
    fn needs_echo(&self) -> bool {
        false
    }
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.0
            .set_timeout(Duration::from_secs(1))
            .map_err(|e| e.to_string())?;
        let n = self.0.write(data).map_err(|e| e.to_string())?;
        if n != data.len() {
            return Err("Short serial write. Transmission state unknown.".into());
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.0.set_timeout(timeout).map_err(|e| e.to_string())?;
        let mut data = vec![0; 8192];
        match self.0.read(&mut data) {
            Ok(0) => Err("USB serial disconnected".into()),
            Ok(n) => {
                data.truncate(n);
                Ok(Some(data))
            }
            Err(e) if e.kind() == ErrorKind::TimedOut => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
}

pub(super) fn open(name: &str) -> Result<Cdc, String> {
    let port = serialport::new(name, 115_200)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_secs(1))
        .open_native()
        .map_err(|e| format!("Cannot open {name} · {e}"))?;
    if !port.exclusive() || name != path()? {
        return Err("Could not verify an exclusive, stable JLR serial port".into());
    }
    Ok(Cdc(port))
}
pub(super) fn run(mode: Mode) -> Result<(String, String), String> {
    let (target, device, _) = board::inspect(true)?;
    let name = target.port.as_deref().ok_or("Missing USB callout.")?;
    let mut pipe = open(name)?;
    board::recheck(&target, &device)?;
    let (note, log) = exchange(&mut pipe, mode);
    Ok((format!("USB serial · {name}\n{note}"), log))
}

#[cfg(test)]
pub(crate) fn serial_test_pipe(port: TTYPort) -> impl Pipe {
    Cdc(port)
}

#[cfg(test)]
pub(crate) fn serial_survey_test(port: TTYPort, mode: Mode) -> (String, String) {
    exchange(&mut Cdc(port), mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn port(name: &str, pid: u16) -> SerialPortInfo {
        SerialPortInfo {
            port_name: format!("/dev/{name}"),
            port_type: SerialPortType::UsbPort(serialport::UsbPortInfo {
                vid: 0x18e1,
                pid,
                serial_number: None,
                manufacturer: None,
                product: None,
            }),
        }
    }
    #[test]
    fn only_a_unique_jlr_callout() {
        let a = port("cu.usbmodem1", 0x104);
        let b = port("tty.usbmodem1", 0x104);
        let c = port("cu.usbmodem2", 0x107);
        assert!(select(vec![b.clone(), c.clone()]).is_err());
        assert_eq!(select(vec![a.clone(), b, c]).unwrap(), a.port_name);
        assert!(select(vec![a, port("cu.usbmodem3", 0x104)]).is_err());
        assert!(
            jlr_capture("cdc-board".into(), false)
                .note
                .contains("confirmation")
        );
    }
    fn synthetic_reply() -> [u8; 184] {
        let mut reply = [0; 184];
        reply[..12].copy_from_slice(&[180, 0, 82, 81, 0, 0, 1, 0, 9, 129, 1, 0]);
        reply[24..26].copy_from_slice(&[5, 2]);
        reply[36..40].copy_from_slice(&[0, 8, 1, 1]);
        reply[40..44].copy_from_slice(&[0, 16, 1, 1]);
        reply
    }

    #[test]
    fn guided_check_over_serial_has_no_echo_or_vehicle_commands() {
        for cold in [false, true] {
            let (mut peer, host) = TTYPort::pair().unwrap();
            peer.set_timeout(Duration::from_secs(2)).unwrap();
            let other = std::thread::spawn(move || {
                let mut sequence = 0u16;
                let mut expect = |route: u16, op: u16, body: &[u8], reply: &[u8]| {
                    sequence += 1;
                    let len = 12 + body.len() as u16;
                    let mut expected = Vec::new();
                    for field in [len, len ^ 0x51e6, route, 0, op, sequence, 0, 0] {
                        expected.extend(field.to_le_bytes());
                    }
                    expected.extend(body);
                    let mut actual = vec![0; expected.len()];
                    peer.read_exact(&mut actual).unwrap();
                    assert_eq!(actual, expected);
                    let n = 20 + reply.len() as u16;
                    let tick = u16::from(op == 0x109 && reply.get(1) == Some(&1));
                    for v in [
                        n,
                        n ^ 0x51e6,
                        0,
                        route,
                        op | 0x8000,
                        sequence,
                        0,
                        0,
                        0,
                        0,
                        tick,
                        0,
                    ] {
                        peer.write_all(&v.to_le_bytes()).unwrap();
                    }
                    peer.write_all(reply).unwrap();
                };
                let mut board = synthetic_reply();
                if cold {
                    expect(1, 0x109, &[], &board[24..]);
                    expect(1, 0x103, &[], &[0]);
                }
                board[25] = 1;
                // Board tick occupies the last four bytes of the reply header.
                expect(1, 0x109, &[], &board[24..]);
                expect(0x301, 6, &[0, 0, 0, 0, 128, 37, 0, 0], &[]);
                expect(0x301, 18, &[1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0], &[]);
                expect(0x301, 16, &[1, 0, 0, 0, 22, 0, 0, 0, 2, 0, 0, 0], &[]);
                expect(0x301, 7, &[], &[]);
                for (route, rate, hi, lo) in [(0x501, 500000u32, 6, 14), (0x1501, 125000, 3, 11)] {
                    let mut listen = vec![0, 0, 0, 16];
                    listen.extend(rate.to_le_bytes());
                    expect(route, 6, &listen, &[]);
                    expect(route, 18, &[1, 0, 0, 0, hi, 0, 0, 0, lo, 0, 0, 0], &[]);
                    for width in [0, 1] {
                        expect(
                            route,
                            13,
                            &[0, 0, 0, 0, 0, width, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0],
                            &[50 + width, 0, 0, 0],
                        );
                    }
                    for handle in [51, 50] {
                        expect(route, 14, &[0, 0, 0, 0, handle, 0, 0, 0], &[]);
                    }
                    expect(route, 7, &[], &[]);
                }
                peer
            });
            let mut pipe = Cdc(host);
            let result = crate::wire::adapter_check(&mut pipe, || true);
            let mut peer = other.join().unwrap();
            assert_eq!(result.unwrap().state, 1);
            peer.set_timeout(Duration::from_millis(50)).unwrap();
            assert_eq!(peer.read(&mut [0]).unwrap_err().kind(), ErrorKind::TimedOut);
        }
    }

    fn one_request(reply: [u8; 184], check: impl FnOnce(&mut Cdc)) {
        let (mut peer, host) = TTYPort::pair().unwrap();
        peer.set_timeout(Duration::from_secs(2)).unwrap();
        let other = std::thread::spawn(move || {
            let mut request = [0; 16];
            peer.read_exact(&mut request).unwrap();
            assert_eq!(
                request,
                [12, 0, 234, 81, 1, 0, 0, 0, 9, 1, 1, 0, 0, 0, 0, 0]
            );
            peer.write_all(&reply[..3]).unwrap();
            std::thread::sleep(Duration::from_millis(12));
            peer.write_all(&reply[3..]).unwrap();
            peer
        });
        let mut cdc = Cdc(host);
        check(&mut cdc);
        let mut peer = other.join().unwrap();
        // On Darwin a write can return before bytes_to_read sees it.
        // Keep both ends open and wait for any extra request or retry.
        peer.set_timeout(Duration::from_millis(50)).unwrap();
        assert_eq!(peer.read(&mut [0]).unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(cdc.receive(Duration::from_millis(25)).unwrap().is_none());
        drop(peer);
        assert!(cdc.receive(Duration::from_millis(250)).is_err());
    }

    fn check_board(reply: [u8; 184]) {
        one_request(reply, |cdc| {
            assert_eq!(
                crate::wire::board_only(cdc).unwrap(),
                crate::wire::BoardIdentity {
                    kind: 5,
                    state: 2,
                    firmware: 0x01011000,
                    bootloader: 0x01010800
                }
            );
        });
        one_request(reply, |cdc| {
            let (note, log) = exchange(cdc, Mode::Identify);
            assert!(
                note == "Board 5 · status 2 · firmware 1.1.16.0 · bootloader 1.1.8.0. No CAN channel opened."
            );
            assert!(log.is_empty());
        });
    }

    #[test]
    fn serial_board_identification() {
        check_board(synthetic_reply());
    }

    #[test]
    fn serial_board_rejects_mismatched_replies_without_retry() {
        // Verifier, both routing words, opcode, response flag, both sequence bytes and status.
        for offset in [2, 4, 6, 8, 9, 10, 11, 16] {
            let mut reply = synthetic_reply();
            reply[offset] ^= if offset == 9 { 0x80 } else { 1 };
            one_request(reply, |cdc| {
                assert!(crate::wire::board_only(cdc).is_err(), "offset {offset}");
            });
        }
    }

    #[test]
    #[ignore = "Optional original USB serial reply, see docs/serial-board.md"]
    fn serial_board_replays_published_reply() {
        use sha2::{Digest, Sha256};
        let hex = std::fs::read_to_string(std::env::var("RR_SERIAL_BOARD_HEX").unwrap()).unwrap();
        assert_eq!(
            crate::gateway::hex(&Sha256::digest(hex.as_bytes())).to_lowercase(),
            "c43a691c12d15327632fca542eba0dc3da07413134b5d79654324142c99839f6"
        );
        let mut bytes = hex.split_ascii_whitespace();
        let reply = std::array::from_fn(|_| u8::from_str_radix(bytes.next().unwrap(), 16).unwrap());
        assert!(bytes.next().is_none());
        check_board(reply);
    }
}
