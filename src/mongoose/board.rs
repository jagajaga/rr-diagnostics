//! Single-use disconnected checks and a separate, connected listen request.
//! The relay can ask for review, but
//! cannot choose the device, port, transport, opcode or any bytes to send.
use super::{
    ACTIVE, Bench, Device, MaybeFuture, Pipe, UsbLayout, claim, collection, pipes, serial, session,
    validate_configuration,
};
use crate::wire::{BoardIdentity, board_only};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(PartialEq, Eq)]
pub(super) struct Target<K = nusb::DeviceId> {
    id: K,
    pub(super) release: u16,
    config: Vec<u8>,
    pub(super) port: Option<String>,
}

pub(super) fn inspect(serial: bool) -> Result<(Target, Device, UsbLayout), String> {
    inspect_for(serial, None)
}

fn inspect_for(
    serial: bool,
    expected: Option<collection::BoardMatch>,
) -> Result<(Target, Device, UsbLayout), String> {
    let info = collection::unique_board()?;
    let device = info
        .open()
        .wait()
        .map_err(|_| "Cannot inspect this USB adapter.")?;
    let config = device
        .active_configuration()
        .map_err(|_| "No active USB configuration.")?;
    let layout = validate_configuration(&config, info.speed())?;
    if let Some(binding) = expected {
        match_watch(binding, collection::board_match(&info, config.as_bytes()))?;
    }
    let target = Target {
        id: info.id(),
        release: info.device_version(),
        config: config.as_bytes().to_vec(),
        port: if serial { Some(serial::path()?) } else { None },
    };
    Ok((target, device, layout))
}

#[cfg(any(test, feature = "mcp"))]
use crate::wire::version;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Failure {
    Review = 1,
    Transport = 2,
    Invalid = 3,
    Cleanup = 4,
    Startup = 5,
    Pin8 = 6,
    Hs = 7,
    Ms = 8,
}
type Reading = Result<BoardIdentity, Failure>;

fn direct(usb: &mut impl Bench, pipe: &mut impl Pipe) -> Reading {
    let (result, close) = session(usb, || board_only(pipe));
    close.map_err(|_| Failure::Cleanup)?;
    result
        .map_err(|_| Failure::Transport)?
        .map_err(|_| Failure::Invalid)
}

fn checked<K: Eq>(
    expected: &Target<K>,
    actual: &Target<K>,
    read: impl FnOnce() -> Reading,
) -> Reading {
    if actual != expected {
        return Err(Failure::Review);
    }
    read()
}

// Opening a callout or claiming interfaces can race a disconnect.
pub(super) fn recheck(expected: &Target, device: &Device) -> Result<(), String> {
    let info = collection::unique_board()?;
    let actual = Target {
        id: info.id(),
        release: info.device_version(),
        config: device
            .active_configuration()
            .map_err(|_| "USB configuration unavailable.")?
            .as_bytes()
            .to_vec(),
        port: if expected.port.is_some() {
            Some(serial::path()?)
        } else {
            None
        },
    };
    if &actual != expected {
        return Err(
            "Adapter changed during setup. Disconnect and review USB identity again.".into(),
        );
    }
    Ok(())
}

fn run_hardware(expected: &Target, setup: bool) -> Reading {
    let _guard = ACTIVE.try_lock().map_err(|_| Failure::Review)?;
    let (actual, device, layout) = inspect(expected.port.is_some()).map_err(|_| Failure::Review)?;
    checked(expected, &actual, || {
        let stable = || recheck(expected, &device).map_err(|_| Failure::Review);
        let result = if let Some(port) = &expected.port {
            let mut pipe = serial::open(port).map_err(|_| Failure::Transport)?;
            stable()?;
            if setup {
                use crate::wire::AdapterFailure;
                crate::wire::adapter_check(&mut pipe, || stable().is_ok()).map_err(|e| match e {
                    AdapterFailure::Identity => Failure::Invalid,
                    AdapterFailure::Startup => Failure::Startup,
                    AdapterFailure::Changed => Failure::Review,
                    AdapterFailure::Pin8 => Failure::Pin8,
                    AdapterFailure::Hs => Failure::Hs,
                    AdapterFailure::Ms => Failure::Ms,
                    AdapterFailure::Cleanup => Failure::Cleanup,
                })
            } else {
                board_only(&mut pipe).map_err(|_| Failure::Invalid)
            }
        } else {
            if setup {
                return Err(Failure::Review);
            }
            let (mut usb, claims, bulk) = claim(&device, layout).map_err(|_| Failure::Transport)?;
            let mut pipe = pipes(&claims, bulk).map_err(|_| Failure::Transport)?;
            stable()?;
            direct(&mut usb, &mut pipe)
        }?;
        stable()?;
        Ok(result)
    })
}

#[derive(uniffi::Object)]
pub struct BoardCheck {
    setup: bool,
    request_id: u64,
    target: Result<Target, String>,
    started: Instant,
    spent: AtomicBool,
}

fn match_watch(
    expected: collection::BoardMatch,
    actual: Option<collection::BoardMatch>,
) -> Result<(), String> {
    if actual != Some(expected) {
        return Err(
            "USB connection changed after the watch. Decline this request and run a new USB watch."
                .into(),
        );
    }
    Ok(())
}

// Only the specific USB revision observed with the serial receive sequence.
// A fresh watch and the same registry entry, layout and callout are required.
pub(crate) fn listen_29(
    binding: collection::BoardMatch,
    current: impl Fn() -> bool,
) -> Result<(String, [u16; 4]), String> {
    if binding[..2] != 0x0110u16.to_be_bytes() {
        return Err("Recording requires USB revision 0110.".into());
    }
    let _guard = ACTIVE
        .try_lock()
        .map_err(|_| "Another adapter operation is active.")?;
    if !current() {
        return Err("Recording request expired.".into());
    }
    let (target, device, _) = inspect_for(true, Some(binding))?;
    let name = target.port.as_deref().ok_or("Missing USB callout.")?;
    let mut pipe = serial::open(name)?;
    crate::wire::listen_29(&mut pipe, || recheck(&target, &device).is_ok() && current())
}

pub(crate) fn review_board(
    id: u64,
    serial: bool,
    binding: collection::BoardMatch,
    setup: bool,
) -> Arc<BoardCheck> {
    let target = match ACTIVE.try_lock() {
        Ok(_guard) => inspect_for(serial, Some(binding)).map(|(target, _, _)| target),
        Err(_) => Err("Another adapter operation is active.".into()),
    };
    Arc::new(BoardCheck {
        setup,
        request_id: id,
        target,
        started: Instant::now(),
        spent: AtomicBool::new(false),
    })
}
fn approve(
    spent: &AtomicBool,
    age: Duration,
    confirmed: bool,
    read: impl FnOnce() -> Reading,
) -> Reading {
    if !confirmed || age >= Duration::from_secs(60) || spent.swap(true, Ordering::AcqRel) {
        return Err(Failure::Review);
    }
    read()
}

#[uniffi::export]
impl BoardCheck {
    pub fn warning(&self) -> String {
        let Ok(t) = &self.target else {
            return String::new();
        };
        if self.setup {
            return format!(
                "USB serial · 18E1:0104 · revision {:04X}\n\nUnplug the vehicle end. Keep USB connected. Close other diagnostic tools.\n\nRead the board, start installed firmware if needed, check pin 8 at 9600 8E1 and request HS and MS listen settings with both filters. Close each channel. No firmware update or diagnostic payload.\n\nShare only board versions, status and setup result. No recording or port name. Approval expires in one minute.",
                t.release
            );
        }
        let action = if t.port.is_some() {
            "USB serial · request board information once."
        } else {
            "Direct USB · open a USB session, send echo and board information requests, then close."
        };
        format!(
            "18E1:0104 · USB revision {:04X}\n{action}\n\nDisconnect the vehicle end and close other diagnostic tools. No vehicle channel will be opened.\n\nShare the transport, USB revision, result, board type, status, firmware and bootloader versions with this client. It may send them to a provider. No serial number, port path or vehicle log. Approval expires in one minute.",
            t.release
        )
    }
    pub fn issue(&self) -> String {
        self.target.as_ref().err().cloned().unwrap_or_default()
    }
    pub fn run(&self, confirmed: bool) -> Arc<BoardReport> {
        let target = self.target.as_ref().ok();
        let reading = approve(&self.spent, self.started.elapsed(), confirmed, || {
            run_hardware(target.ok_or(Failure::Review)?, self.setup)
        });
        Arc::new(BoardReport {
            setup: self.setup,
            request_id: self.request_id,
            serial: target.is_some_and(|t| t.port.is_some()),
            release: target.map_or(0, |t| t.release),
            reading,
        })
    }
}

#[derive(uniffi::Object)]
pub struct BoardReport {
    pub(crate) setup: bool,
    pub(crate) request_id: u64,
    serial: bool,
    release: u16,
    reading: Reading,
}
impl BoardReport {
    pub(crate) fn payload(&self) -> Vec<u8> {
        let mut bytes = vec![u8::from(self.serial)];
        bytes.extend(self.release.to_be_bytes());
        match self.reading {
            Ok(board) => {
                bytes.extend([0, board.kind, board.state]);
                bytes.extend(board.firmware.to_be_bytes());
                bytes.extend(board.bootloader.to_be_bytes());
            }
            Err(code) => {
                bytes.push(code as u8);
                bytes.resize(crate::bridge::BOARD_BYTES, 0);
            }
        }
        bytes
    }
    #[cfg(test)]
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        Self::decode_for(bytes, false)
    }
    #[cfg(any(test, feature = "mcp"))]
    pub(crate) fn decode_for(bytes: &[u8], setup: bool) -> Option<Self> {
        let &[serial, a, b, result, kind, status, w, x, y, z, i, j, k, l] = bytes else {
            return None;
        };
        if serial > 1 || (result != 0 && bytes[4..] != [0; 10]) {
            return None;
        }
        let reading = match result {
            0 => Ok(BoardIdentity {
                kind,
                state: status,
                firmware: u32::from_be_bytes([w, x, y, z]),
                bootloader: u32::from_be_bytes([i, j, k, l]),
            }),
            1 => Err(Failure::Review),
            2 => Err(Failure::Transport),
            3 => Err(Failure::Invalid),
            4 => Err(Failure::Cleanup),
            5 if setup => Err(Failure::Startup),
            6 if setup => Err(Failure::Pin8),
            7 if setup => Err(Failure::Hs),
            8 if setup => Err(Failure::Ms),
            _ => return None,
        };
        if setup && (serial != 1 || reading.is_ok_and(|b| b.state != 1 || !b.reference_match())) {
            return None;
        }
        Some(Self {
            setup,
            request_id: 0,
            serial: serial == 1,
            release: u16::from_be_bytes([a, b]),
            reading,
        })
    }
    #[cfg(any(test, feature = "mcp"))]
    pub(crate) fn json(&self) -> serde_json::Value {
        use serde_json::json;
        let result = match self.reading {
            Ok(_) if self.setup => "setup_acknowledged",
            Ok(_) => "reply_received",
            Err(Failure::Startup) => "startup_failed",
            Err(Failure::Pin8) => "pin8_failed",
            Err(Failure::Hs) => "hs_setup_failed",
            Err(Failure::Ms) => "ms_setup_failed",
            Err(Failure::Review) => "review_invalid",
            Err(Failure::Transport) => "transport_error",
            Err(Failure::Invalid) => "invalid_reply",
            Err(Failure::Cleanup) => "cleanup_uncertain",
        };
        let mut value = json!({"usb_id":"18E1:0104","device_release":format!("{:04X}",self.release),
            "transport":if self.serial {"usb_serial"}else{"direct_usb"},"result":result,"vehicle_verified":false});
        if self.setup {
            value["pin8_setup_acknowledged"] = json!(
                self.reading.is_ok() || matches!(self.reading, Err(Failure::Hs | Failure::Ms))
            );
            value["hs_setup_acknowledged"] =
                json!(self.reading.is_ok() || self.reading == Err(Failure::Ms));
            value["ms_setup_acknowledged"] = json!(self.reading.is_ok());
            value["electrical_silence_verified"] = json!(false);
            value["electrical_routing_verified"] = json!(false);
            value["can_reception_verified"] = json!(false);
        }
        if let Ok(board) = self.reading {
            value["kind"] = json!(board.kind);
            value["status"] = json!(board.state);
            value["firmware"] = json!(version(board.firmware));
            value["bootloader"] = json!(version(board.bootloader));
            value["reference_match"] = json!(board.reference_match());
        }
        value
    }
}
#[uniffi::export]
impl BoardReport {
    pub fn summary(&self) -> String {
        let label = if self.serial {
            "USB serial"
        } else {
            "Direct USB"
        };
        let message = match self.reading {
            Ok(board) if self.setup => format!("{}. Running tick verified. Pin 8, HS and MS settings acknowledged and channels closed. Routing, reception and electrical silence unverified.", board.summary()),
            Err(Failure::Startup) => "Firmware startup or reference check failed. Pin 8 setup skipped.".into(),
            Err(Failure::Hs) => "HS listen setup failed. MS skipped. Keep the vehicle unplugged.".into(),
            Err(Failure::Ms) => "MS listen setup failed. Keep the vehicle unplugged.".into(),
            Err(Failure::Pin8) => "Pin 8 setup failed. No diagnostic payload sent.".into(),
            Err(Failure::Transport) if !self.serial => "Direct USB unavailable. Close other tools. For a matching serial port, request a new check and choose USB serial.".into(),
            Ok(board) => {
                let verdict = if board.reference_match() {
                    "Reference fields match. Vehicle support remains unverified."
                } else {
                    "Reference mismatch. Stop here."
                };
                format!("{}. {verdict}", board.summary())
            }
            Err(Failure::Review) => "Check expired, adapter changed or busy. Review again.".into(),
            Err(Failure::Transport) => {
                "Could not open the selected transport. Close other tools and inspect USB devices."
                    .into()
            }
            Err(Failure::Invalid) => "No valid board reply. Keep the vehicle disconnected.".into(),
            Err(Failure::Cleanup) => {
                "USB close failed. State unknown. Disconnect the adapter.".into()
            }
        };
        format!(
            "{label} · 18E1:0104 · revision {:04X}\n{message}",
            self.release
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn listen_29_rejects_other_usb_revisions_before_open() {
        for release in [0u16, 0x0102, 0x0111, 0x1001] {
            let mut binding = [0; 18];
            binding[..2].copy_from_slice(&release.to_be_bytes());
            assert!(
                listen_29(binding, || panic!("wrong revision"))
                    .unwrap_err()
                    .contains("0110")
            );
        }
    }

    #[test]
    fn board_review_rejects_missing_or_different_connection() {
        assert!(match_watch([3; 18], Some([3; 18])).is_ok());
        assert!(match_watch([3; 18], None).is_err());
        let mut other = [3; 18];
        other[17] = 4;
        assert!(match_watch([3; 18], Some(other)).is_err());
    }
    #[test]
    fn one_approval_one_adapter() {
        let spent = AtomicBool::new(false);
        for (age, confirmed) in [(0, false), (60, true)] {
            assert_eq!(
                approve(&spent, Duration::from_secs(age), confirmed, || panic!()),
                Err(Failure::Review)
            );
        }
        let target = || Target {
            id: 42,
            release: 256,
            config: vec![1, 2],
            port: Some("port".into()),
        };
        for other in [
            Target { id: 43, ..target() },
            Target {
                release: 257,
                ..target()
            },
            Target {
                config: vec![2, 1],
                ..target()
            },
            Target {
                port: None,
                ..target()
            },
            Target {
                port: Some("new".into()),
                ..target()
            },
        ] {
            assert_eq!(
                checked(&target(), &other, || panic!()),
                Err(Failure::Review)
            );
        }
        assert_eq!(
            approve(&spent, Duration::ZERO, true, || checked(
                &target(),
                &target(),
                || Err(Failure::Transport)
            )),
            Err(Failure::Transport)
        );
        assert_eq!(
            approve(&spent, Duration::ZERO, true, || panic!()),
            Err(Failure::Review)
        );
    }

    #[derive(Default)]
    struct Gate {
        events: Vec<bool>,
        fail: Option<bool>,
    }
    impl Bench for Gate {
        fn session(&mut self, open: bool) -> Result<(), String> {
            self.events.push(open);
            if Some(open) == self.fail {
                return Err("offline".into());
            }
            Ok(())
        }
        fn report(&mut self) -> Result<Vec<u8>, String> {
            panic!("No interrupt read")
        }
    }
    struct Replay {
        packets: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
    }
    impl Pipe for Replay {
        fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.sent.push(bytes.to_vec());
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.packets.pop_front())
        }
    }

    fn replies() -> (Vec<u8>, Vec<u8>) {
        // B1 echo and selected board fields only. Other device data is omitted.
        let echo = vec![12, 0, 234, 81, 0, 0, 1, 0, 0, 129, 1, 0, 0, 0, 228, 0];
        let mut board = vec![180, 0, 82, 81, 0, 0, 1, 0, 9, 129, 2, 0, 0, 0, 25, 119];
        board.resize(184, 0);
        board[24..26].copy_from_slice(&[5, 1]);
        board[36..40].copy_from_slice(&[0, 8, 1, 1]);
        board[40..44].copy_from_slice(&[0, 16, 1, 1]);
        (echo, board)
    }
    fn replay(packets: Vec<Vec<u8>>, fail: Option<bool>) -> (Reading, Vec<Vec<u8>>) {
        let mut usb = Gate {
            fail,
            ..Default::default()
        };
        let mut pipe = Replay {
            packets: packets.into(),
            sent: vec![],
        };
        let result = direct(&mut usb, &mut pipe);
        assert_eq!(usb.events, [true, false]);
        (result, pipe.sent)
    }
    #[test]
    fn direct_rechecks_frame_before_accepting_identity() {
        let (echo, board) = replies();
        for split in 1..board.len() {
            let (r, sent) = replay(
                vec![echo.clone(), board[..split].into(), board[split..].into()],
                None,
            );
            assert_eq!(
                r,
                Ok(BoardIdentity {
                    kind: 5,
                    state: 1,
                    firmware: 0x01011000,
                    bootloader: 0x01010800
                })
            );
            assert_eq!(
                sent,
                [
                    vec![12, 0, 234, 81, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0],
                    vec![12, 0, 234, 81, 1, 0, 0, 0, 9, 1, 2, 0, 0, 0, 0, 0]
                ]
            );
        }
        for i in [0, 2, 4, 6, 8, 10, 16] {
            let mut bad = board.clone();
            bad[i] ^= 1;
            assert_eq!(
                replay(vec![echo.clone(), bad], None).0,
                Err(Failure::Invalid)
            );
        }
        let mut trailing = board.clone();
        trailing.push(0);
        for reply in [board[..183].to_vec(), trailing, vec![]] {
            assert_eq!(
                replay(vec![echo.clone(), reply], None).0,
                Err(Failure::Invalid)
            );
        }
        for wrong in [
            vec![],
            vec![board.clone()],
            vec![[echo.clone(), board.clone()].concat()],
        ] {
            let (status, sent) = replay(wrong, None);
            assert_eq!(status, Err(Failure::Invalid));
            assert_eq!(sent.len(), 1);
        }
        assert_eq!(
            replay(vec![], Some(true)),
            (Err(Failure::Transport), vec![])
        );
        assert_eq!(
            replay(vec![echo, board], Some(false)).0,
            Err(Failure::Cleanup)
        );
    }
    #[test]
    fn report_unmatched_board_without_authorizing_vehicle() {
        for (kind, state, fw, reference) in [
            (5, 1, 0x01011000, true),
            (5, 2, 0x01011000, true),
            (4, 1, 0x01011000, false),
            (5, 3, 0x01011000, false),
            (5, 1, 0x01011001, false),
        ] {
            let report = BoardReport {
                setup: false,
                request_id: 17,
                serial: true,
                release: 0x102,
                reading: Ok(BoardIdentity {
                    kind,
                    state,
                    firmware: fw,
                    bootloader: 0x01010800,
                }),
            };
            let bytes = report.payload();
            assert_eq!(bytes.len(), 14);
            let restored = BoardReport::decode(&bytes).unwrap();
            assert_eq!(restored.summary(), report.summary());
            assert_eq!(restored.json()["reference_match"], reference);
            assert_eq!(restored.json()["vehicle_verified"], false);
            assert_eq!(restored.json()["bootloader"], "1.1.8.0");
            assert!(BoardReport::decode(&bytes[..10]).is_none());
            let mut changed = bytes;
            changed[13] ^= 1;
            let other = BoardReport::decode(&changed).unwrap();
            assert_eq!(other.json()["reference_match"], false);
        }
    }
    #[test]
    #[ignore = "Optional public Linux discovery trace, see TECHNICAL.md"]
    fn replay_unmodified_linux_discovery() {
        use sha2::{Digest, Sha256};
        let trace = std::fs::read_to_string(std::env::var("RR_LINUX_DISCOVERY").unwrap()).unwrap();
        assert_eq!(
            crate::gateway::hex(&Sha256::digest(trace.as_bytes())).to_lowercase(),
            "1ef671b20564eada29cce4ff0f7f3bd34dcd56631eb375200fda950a2505f73e"
        );
        let mut packets = trace.lines().skip(3);
        let mut next = |direction: &str| {
            let mut fields = packets.next().unwrap().split_ascii_whitespace();
            fields.next().unwrap();
            assert_eq!(fields.next(), Some(direction));
            let hex = fields.next().unwrap();
            assert_eq!(hex.len() % 2, 0);
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect::<Vec<_>>()
        };
        let echo = next("OUT");
        let echo_reply = next("IN");
        let board = next("OUT");
        let board_reply = next("IN");
        let (r, sent) = replay(vec![echo_reply, board_reply], None);
        assert_eq!(sent, [echo, board]);
        assert_eq!(
            r,
            Ok(BoardIdentity {
                kind: 5,
                state: 2,
                firmware: 0x01011000,
                bootloader: 0x01010800
            })
        );
    }
    #[test]
    #[ignore = "Optional public B1 USBPcap file, see TECHNICAL.md"]
    fn replay_unmodified_usb_responses() {
        use sha2::{Digest, Sha256};
        let file = std::fs::read(std::env::var("RR_B1_PCAP").unwrap()).unwrap();
        assert_eq!(
            Sha256::digest(&file)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            "b63410c6974e330692dc03e2aa8bc68b305883b4cc77dd8b81225f03e9ce28f9"
        );
        let mut data = &file[24..];
        let mut transfers = vec![];
        while transfers.len() < 4 {
            let size = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
            let record = &data[16..16 + size];
            data = &data[16 + size..];
            let h = u16::from_le_bytes(record[..2].try_into().unwrap()) as usize;
            if matches!(record[21], 1 | 0x82) && h < record.len() {
                transfers.push((record[21], record[h..].to_vec()));
            }
        }
        assert_eq!(
            transfers.iter().map(|t| t.0).collect::<Vec<_>>(),
            [1, 0x82, 1, 0x82]
        );
        let (r, sent) = replay(vec![transfers[1].1.clone(), transfers[3].1.clone()], None);
        assert_eq!(
            r,
            Ok(BoardIdentity {
                kind: 5,
                state: 1,
                firmware: 0x01011000,
                bootloader: 0x01010800
            })
        );
        assert_eq!(sent.len(), 2);
        // The Windows trace varies the last two header bytes. Our requests zero them.
        for (command, index) in sent.iter().zip([0, 2]) {
            assert_eq!(command.len(), transfers[index].1.len());
            assert_eq!(&command[..14], &transfers[index].1[..14]);
            assert_eq!(&command[14..], [0, 0]);
        }
    }
}
