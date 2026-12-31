//! MongoosePro JLR USB transport.
//! Reference: wheelerlaw/mongoosepro-arm64 dtmonpro.c at 8eddee5.
mod board;
mod trace;
#[cfg(test)]
mod trace_tests;
pub use trace::{UsbTraceReview, inspect_usb_trace};
mod collection;
pub use board::{BoardCheck, BoardReport};
pub(crate) use board::{listen_29, review_board};
pub(crate) use collection::BoardMatch;
mod serial;
pub use collection::{
    BoardObservation, UsbBaseline, collect_usb, prepare_usb, watch_usb, watch_usb_until,
};
#[cfg(test)]
pub(crate) use serial::{serial_survey_test, serial_test_pipe};
pub(crate) fn serial_status() -> String {
    serial::path()
        .map(|name| format!("USB serial available · {name}"))
        .unwrap_or_else(|e| e)
}
static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
use crate::wire::{Bus, Mode, Pipe, exchange};
use nusb::{
    Device, MaybeFuture,
    transfer::{
        Buffer, Bulk, ControlOut, ControlType, In, Interrupt, Out, Recipient, TransferError,
    },
};
use std::time::Duration;

pub fn identity(vid: u16, pid: u16) -> &'static str {
    match (vid, pid) {
        (0x18e1, 0x0104) => " · MongoosePro JLR candidate · experimental USB support",
        (0x18e1, 0x0022) => " · legacy JLR candidate · descriptors only",
        (0x18e1, 0x0107) => " · GM II identifier · descriptors only",
        _ => "",
    }
}

mod layout;
use layout::{UsbLayout, validate_configuration};

trait Bench {
    fn session(&mut self, open: bool) -> Result<(), String>;
    fn report(&mut self) -> Result<Vec<u8>, String>;
}

struct Usb<'a> {
    device: &'a Device,
    status: nusb::Endpoint<Interrupt, In>,
    length: usize,
}
impl Bench for Usb<'_> {
    fn session(&mut self, open: bool) -> Result<(), String> {
        self.device
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request: 0xdb,
                    value: u16::from(open),
                    index: 0,
                    data: &[],
                },
                Duration::from_secs(1),
            )
            .wait()
            .map_err(|e| e.to_string())
    }
    fn report(&mut self) -> Result<Vec<u8>, String> {
        self.status
            .transfer_blocking(Buffer::new(self.length), Duration::from_millis(750))
            .into_result()
            .map(|b| b.to_vec())
            .map_err(|e| e.to_string())
    }
}
fn run(io: &mut impl Bench) -> Result<String, String> {
    // A timeout on open leaves device state uncertain. Always attempt close.
    let opened = io.session(true);
    let status = opened.as_ref().ok().map(|_| io.report());
    let closed = io.session(false);
    if let Err(e) = closed {
        return Err(format!(
            "Close failed ({e}). Session state unknown. Disconnect the bench adapter."
        ));
    }
    opened.map_err(|e| format!("Open failed ({e}). Close acknowledged."))?;
    let note = match status {
        Some(Ok(b)) if b.len() == 1 => format!("Interrupt byte {:02X} (uninterpreted).", b[0]),
        Some(Ok(b)) => format!("Unexpected interrupt report length {}.", b.len()),
        Some(Err(e)) => format!("No interrupt report ({e})."),
        None => unreachable!(),
    };
    Ok(format!(
        "USB open and close acknowledged. {note} No vehicle traffic requested. CAN support remains unverified."
    ))
}

struct Pipes {
    input: nusb::Endpoint<Bulk, In>,
    output: nusb::Endpoint<Bulk, Out>,
}
impl Pipe for Pipes {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let done = self
            .output
            .transfer_blocking(bytes.to_vec().into(), Duration::from_secs(1));
        done.status.map_err(|e| e.to_string())?;
        if done.actual_len != bytes.len() {
            return Err("Short USB write".into());
        }
        Ok(())
    }
    fn receive(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        let c = self
            .input
            .transfer_blocking(Buffer::new(layout::READ_SIZE), wait);
        match c.status {
            Ok(()) => Ok(Some(c.buffer.to_vec())),
            Err(TransferError::Cancelled) if c.actual_len == 0 => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
}

fn direct_failure(error: String, mode: Option<&Mode>, serial: bool) -> String {
    if !serial || !error.starts_with("Cannot claim interface") {
        return error;
    }
    let next = match mode {
        None => {
            "USB self-check requires Direct USB. With the vehicle unplugged, choose Read board identity and USB serial."
        }
        Some(Mode::Identify | Mode::StartupOnly | Mode::CheckPin8) => {
            "Keep the vehicle unplugged. Select USB serial and review the operation again."
        }
        _ => "USB serial is available. Review the transport and bench setup before retrying.",
    };
    format!("{error}\n{next}")
}

fn probe(mode: Option<Mode>) -> Result<(String, String), String> {
    let (target, device, layout) = board::inspect(false)?;
    let (mut usb, claims, bulk) = claim(&device, layout)
        .map_err(|e| direct_failure(e, mode.as_ref(), serial::path().is_ok()))?;
    board::recheck(&target, &device)?;
    let Some(mode) = mode else {
        return run(&mut usb).map(|note| (note, String::new()));
    };
    let mut pipe = pipes(&claims, bulk)?;
    let timeline = match &mode {
        Mode::Timeline(recorder) => Some(recorder.control()),
        _ => None,
    };
    let ds2 = mode.ds2_control().cloned();
    if let Some(control) = &ds2 {
        control.check()?;
    }
    let (opened, closed) = session(&mut usb, || exchange(&mut pipe, mode));
    let (mut note, mut log) =
        opened.unwrap_or_else(|e| (format!("USB open failed · {e}"), String::new()));
    if let Some(control) = ds2 {
        finish_ds2(&mut note, &mut log, &control, closed.is_ok());
    }
    if let Err(e) = closed {
        if let Some(control) = timeline {
            control.discard_review();
        }
        note.push_str(&format!(" USB close failed · {e}"))
    }
    Ok((note, log))
}

// The inner channel closes before the USB vendor session. A failure or
// cancellation in the latter must not leave a shareable DS2 recording.
fn finish_ds2(note: &mut String, log: &mut String, control: &crate::SurveyControl, closed: bool) {
    let stopped = control.check().is_err();
    if closed && !stopped {
        return;
    }
    if stopped && !note.contains("Stopped by operator") {
        note.insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    // Only the internally generated session header is eligible for relabelling.
    if let Some((header, _)) = log.split_once('\n')
        && let Ok(mut h) = serde_json::from_str::<serde_json::Value>(header)
        && h["origin"] == "recording"
    {
        h["origin"] = "incomplete".into();
        log.replace_range(..header.len(), &h.to_string());
    }
}

fn session<T>(
    usb: &mut impl Bench,
    read: impl FnOnce() -> T,
) -> (Result<T, String>, Result<(), String>) {
    let result = usb.session(true).map(|_| read());
    (result, usb.session(false))
}

fn claim(
    device: &Device,
    layout: UsbLayout,
) -> Result<(Usb<'_>, Vec<nusb::Interface>, layout::BulkLayout), String> {
    let UsbLayout {
        interrupt: (number, address, length),
        numbers,
        bulk,
    } = layout;
    // No kernel-driver detach or configuration change. Require all relevant interfaces.
    let mut claims = vec![];
    for n in numbers {
        claims.push(
            device.claim_interface(n).wait().map_err(|e| {
                format!("Cannot claim interface {n}: {e}. No control request sent.")
            })?,
        )
    }
    let intf = claims
        .iter()
        .find(|i| i.interface_number() == number)
        .ok_or("Missing interrupt interface")?;
    let status = intf
        .endpoint::<Interrupt, In>(address)
        .map_err(|e| e.to_string())?;
    if status.max_packet_size() != length {
        return Err("Claimed interrupt packet size differs from USB descriptor".into());
    }
    let usb = Usb {
        device,
        status,
        length,
    };
    Ok((usb, claims, bulk))
}

fn pipes(claims: &[nusb::Interface], expected: layout::BulkLayout) -> Result<Pipes, String> {
    let bulk = claims
        .iter()
        .find(|i| i.interface_number() == expected.number)
        .ok_or("Missing JLR bulk interface")?;
    let input = bulk.endpoint::<Bulk, In>(0x82).map_err(|e| e.to_string())?;
    let output = bulk.endpoint::<Bulk, Out>(1).map_err(|e| e.to_string())?;
    if input.max_packet_size() != expected.rx || output.max_packet_size() != expected.tx {
        return Err("Unsupported claimed USB bulk packet size".into());
    }
    Ok(Pipes { input, output })
}

#[derive(uniffi::Record)]
pub struct VehicleCapture {
    pub note: String,
    pub log: String,
}
fn operation_mode(operation: &str) -> Option<Mode> {
    Some(match operation {
        "board" => Mode::Identify,
        "startup" => Mode::StartupOnly,
        "pin8" => Mode::CheckPin8,
        "listen" => Mode::Listen(Bus::Hs11),
        "listen-hs29" => Mode::Listen(Bus::Hs29),
        "listen-ms11" => Mode::Listen(Bus::Ms11),
        "listen-ms29" => Mode::Listen(Bus::Ms29),
        "uds-hs11" => Mode::Discover(Bus::Hs11),
        "uds-hs29" => Mode::Discover(Bus::Hs29),
        "uds-ms11" => Mode::Discover(Bus::Ms11),
        "uds-ms29" => Mode::Discover(Bus::Ms29),
        "obd" => Mode::Obd,
        "obd29" => Mode::Obd29(Default::default()),
        "scan" => Mode::Scan,
        _ => return None,
    })
}

#[uniffi::export]
pub fn jlr_targets(operation: String) -> String {
    match operation_mode(&operation) {
        Some(Mode::Discover(bus)) => bus.address_list(),
        _ => String::new(),
    }
}
#[uniffi::export]
pub fn jlr_capture(operation: String, confirmed: bool) -> VehicleCapture {
    let reject = |message: &str| VehicleCapture {
        note: message.to_string(),
        log: String::new(),
    };
    if !confirmed {
        return reject("Explicit operator confirmation required");
    }
    let serial = operation.strip_prefix("cdc-");
    let Some(mode) = operation_mode(serial.unwrap_or(&operation)) else {
        return reject("Unsupported operation");
    };
    capture(mode, serial.is_some())
}
#[uniffi::export]
pub fn protocol_capture(
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    serial_comparison(confirmed, control, Comparison::Obd)
}

#[uniffi::export]
pub fn strategy_capture(
    year: u16,
    engine: String,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    if year != 2008 || engine != "3.6 TDV8" {
        return VehicleCapture {
            note: "Requires the 2008 3.6 TDV8 profile".into(),
            log: String::new(),
        };
    }
    serial_comparison(confirmed, control, Comparison::Strategy)
}

pub fn three_faults(
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    serial_comparison(confirmed, control, Comparison::Three)
}
enum Comparison {
    Three,
    Obd,
    Strategy,
    Activity,
    Dashboard,
}

#[uniffi::export]
pub fn activity_capture(
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    serial_comparison(confirmed, control, Comparison::Activity)
}

/// Receive only. Dashboard marks are local annotations, never bus commands.
#[uniffi::export]
pub fn dashboard_capture(
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    serial_comparison(confirmed, control, Comparison::Dashboard)
}

fn serial_comparison(
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
    action: Comparison,
) -> VehicleCapture {
    let run = || -> Result<VehicleCapture, String> {
        if !confirmed {
            return Err("Explicit operator confirmation required".into());
        }
        control.check()?;
        let _lock = ACTIVE.try_lock().map_err(|_| "Another session is active")?;
        let (target, device, _) = board::inspect(true)?;
        if target.release != 0x0110 {
            return Err("Requires USB revision 0110".into());
        }
        let mut pipe = serial::open(target.port.as_deref().ok_or("Missing USB callout")?)?;
        board::recheck(&target, &device)?;
        let stable = || board::recheck(&target, &device);
        Ok(match action {
            Comparison::Strategy => crate::wire::protocol::strategy(&mut pipe, &control, stable),
            Comparison::Three => {
                crate::wire::protocol::three_systems(&mut pipe, &control, stable, true)
            }
            Comparison::Obd => crate::wire::protocol::run(&mut pipe, &control, stable),
            Comparison::Dashboard => {
                crate::wire::listen::dashboard(&mut pipe, &control, || stable().is_ok())
            }
            Comparison::Activity => {
                crate::wire::listen::activity(&mut pipe, &control, || stable().is_ok())
            }
        })
    };
    run().unwrap_or_else(|note| VehicleCapture {
        note,
        log: String::new(),
    })
}

#[uniffi::export]
pub fn freeze29_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    guarded_emissions(serial, confirmed, control, Mode::Freeze29)
}

#[uniffi::export]
pub fn readiness29_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    guarded_emissions(serial, confirmed, control, Mode::Readiness29)
}

#[uniffi::export]
pub fn vin29_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    guarded_emissions(serial, confirmed, control, Mode::Vin29)
}

#[uniffi::export]
pub fn cal29_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    guarded_emissions(serial, confirmed, control, Mode::Cal29)
}

#[uniffi::export]
pub fn fault29_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    guarded_emissions(serial, confirmed, control, Mode::Fault29)
}

#[uniffi::export]
pub fn emissions_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    guarded_emissions(serial, confirmed, control, Mode::Obd29)
}

fn guarded_emissions(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
    operation: fn(std::sync::Arc<crate::SurveyControl>) -> Mode,
) -> VehicleCapture {
    if !confirmed || control.check().is_err() {
        return VehicleCapture {
            note: if confirmed {
                "Stopped by operator"
            } else {
                "Explicit operator confirmation required"
            }
            .into(),
            log: String::new(),
        };
    }
    let mut result = capture(operation(control.clone()), serial);
    // Also cover a stop during the outer vendor session close.
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}

#[uniffi::export]
pub fn survey_capture(
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    scan_networks(year, engine, serial, confirmed, control, Mode::Survey)
}

#[uniffi::export]
pub fn address_capture(
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    scan_networks(year, engine, serial, confirmed, control, Mode::Address)
}

#[uniffi::export]
pub fn inspection_capture(
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    scan_networks(year, engine, serial, confirmed, control, Mode::Inspection)
}

#[uniffi::export]
pub fn media_capture(
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    if crate::media_routes(year).is_empty() {
        return VehicleCapture {
            note: "No media scan for this model year".into(),
            log: String::new(),
        };
    }
    scan_networks(year, engine, serial, confirmed, control, Mode::Media)
}

fn scan_networks(
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
    operation: fn(u16, String, std::sync::Arc<crate::SurveyControl>) -> Mode,
) -> VehicleCapture {
    let reject = |message: &str| VehicleCapture {
        note: message.to_owned(),
        log: String::new(),
    };
    if !confirmed {
        return reject("Explicit operator confirmation required");
    }
    if !(2007..=2012).contains(&year)
        || !crate::profiles()
            .iter()
            .any(|p| p.year == year && p.engine == engine)
    {
        return reject("No CAN survey for this model year");
    }
    if control.check().is_err() {
        return reject("Stopped by operator");
    }
    let mut result = capture(operation(year, engine, control.clone()), serial);
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}
#[uniffi::export]
pub fn telemetry29_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::MonitorControl>,
) -> VehicleCapture {
    if !confirmed || !control.begin() {
        return VehicleCapture {
            note: "A new recording and explicit operator confirmation are required".into(),
            log: String::new(),
        };
    }
    let mut result = capture(Mode::Telemetry29(control.clone()), serial);
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}
#[uniffi::export]
pub fn monitor_capture(
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::MonitorControl>,
) -> VehicleCapture {
    if !confirmed || !control.begin() {
        return VehicleCapture {
            note: "A new recording and explicit operator confirmation are required".into(),
            log: String::new(),
        };
    }
    let mut result = capture(Mode::Monitor(control.clone()), serial);
    if control.check().is_err() && !result.note.contains("Stopped by operator") {
        result
            .note
            .insert_str(0, "Incomplete session · Stopped by operator\n");
    }
    result
}
#[uniffi::export]
pub fn gateway_capture(
    log: String,
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    let reject = |note| VehicleCapture {
        note,
        log: String::new(),
    };
    if !confirmed {
        return reject("Explicit operator confirmation required".into());
    }
    if let Err(note) = control.check() {
        return reject(note);
    }
    match crate::gateway::Reference::load(&log, year, &engine) {
        Ok(r) => capture(Mode::Parking(r, control), serial),
        Err(note) => reject(note),
    }
}
#[uniffi::export]
pub fn heater_review(log: String, year: u16, engine: String) -> Option<String> {
    crate::capture::heater_ds2::Reference::load(&log, year, &engine)
        .ok()
        .map(|r| r.review())
}
#[uniffi::export]
pub fn heater_capture(
    log: String,
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    let reject = |note| VehicleCapture {
        note,
        log: String::new(),
    };
    if !confirmed {
        return reject("Explicit operator confirmation required".into());
    }
    if let Err(note) = control.check() {
        return reject(note);
    }
    match crate::capture::heater_ds2::Reference::load(&log, year, &engine) {
        Ok(reference) => capture(Mode::Heater(reference, control), serial),
        Err(note) => reject(note),
    }
}
#[uniffi::export]
pub fn body_review(log: String, year: u16, engine: String) -> Option<String> {
    crate::capture::body_ds2::Reference::load(&log, year, &engine)
        .ok()
        .map(|r| r.review())
}
#[uniffi::export]
pub fn body_capture(
    log: String,
    year: u16,
    engine: String,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    let reject = |note| VehicleCapture {
        note,
        log: String::new(),
    };
    if !confirmed {
        return reject("Explicit operator confirmation required".into());
    }
    if let Err(note) = control.check() {
        return reject(note);
    }
    match crate::capture::body_ds2::Reference::load(&log, year, &engine) {
        Ok(reference) => capture(Mode::Body(reference, control), serial),
        Err(note) => reject(note),
    }
}
#[uniffi::export]
pub fn record_networks(
    folder: String,
    seconds: u16,
    serial: bool,
    confirmed: bool,
    control: std::sync::Arc<crate::TimelineControl>,
) -> String {
    use crate::wire::timeline;
    if !confirmed {
        return "Explicit operator confirmation required".into();
    }
    let folder = std::path::Path::new(&folder);
    let recorder = match timeline::Recorder::prepare(folder, seconds, control.clone()) {
        Ok(r) => r,
        Err(e) => return e,
    };
    let result = capture(Mode::Timeline(recorder), serial);
    let mut note = format!(
        "{} · {seconds} s requested\n{}",
        if serial { "USB serial" } else { "Direct USB" },
        result.note
    );
    let report = timeline::report(folder, &note);
    control.finish_review(report.is_ok());
    if let Err(e) = report {
        note.push_str(&format!("\nSession report failed · {e}"))
    }
    note
}
pub(crate) fn capture(mode: Mode, serial: bool) -> VehicleCapture {
    let reject = |message: &str| VehicleCapture {
        note: message.to_owned(),
        log: String::new(),
    };
    let Ok(_lock) = ACTIVE.try_lock() else {
        return reject("Another session is active");
    };
    match if serial {
        serial::run(mode)
    } else {
        probe(Some(mode))
    } {
        Ok((note, log)) => VehicleCapture { note, log },
        Err(e) => reject(&e),
    }
}

#[uniffi::export]
pub fn mongoose_bench(confirmed: bool) -> String {
    if !confirmed {
        return "Bench confirmation required. No USB request sent.".into();
    }
    let Ok(_lock) = ACTIVE.try_lock() else {
        return "Another session is active".into();
    };
    probe(None).map(|(note, _)| note).unwrap_or_else(|e| e)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        events: Vec<&'static str>,
        fail: &'static str,
    }
    impl Bench for Fake {
        fn session(&mut self, open: bool) -> Result<(), String> {
            let action = if open { "open" } else { "close" };
            self.events.push(action);
            if self.fail == action {
                Err("error".into())
            } else {
                Ok(())
            }
        }
        fn report(&mut self) -> Result<Vec<u8>, String> {
            self.events.push("read");
            if self.fail == "read" {
                Err("timeout".into())
            } else {
                Ok(vec![7])
            }
        }
    }
    #[test]
    fn cleanup_and_faults() {
        for fail in ["", "open", "read", "close"] {
            let mut fake = Fake {
                fail,
                ..Default::default()
            };
            let result = run(&mut fake);
            assert_eq!(fake.events.last(), Some(&"close"));
            assert_eq!(fake.events.len(), if fail == "open" { 2 } else { 3 });
            assert_eq!(result.is_err(), matches!(fail, "open" | "close"));
            if fail == "read" {
                assert!(result.unwrap().contains("No interrupt report"))
            }
        }
    }
    #[test]
    fn ds2_outer_close_or_stop_invalidates_the_header_only() {
        let original =
            include_str!("../tests/fixtures/body.jsonl").replace("synthetic", "recording");
        for (closed, stopped) in [(true, false), (false, false), (true, true), (false, true)] {
            let mut note = String::new();
            let mut log = original.clone();
            let control = crate::SurveyControl::new();
            if stopped {
                control.stop();
            }
            finish_ds2(&mut note, &mut log, &control, closed);
            assert_eq!(note.contains("Stopped by operator"), stopped);
            if closed && !stopped {
                assert_eq!(log, original);
            } else {
                let (header, bytes) = log.split_once('\n').unwrap();
                assert_eq!(bytes, original.split_once('\n').unwrap().1);
                assert!(header.contains("incomplete"));
                assert!(crate::analyze(log).body_memory.is_none());
            }
        }
    }

    #[test]
    fn direct_failure_only_suggests_an_available_transport() {
        let msg = "Cannot claim interface 0: exclusive access. No control request sent.";
        assert_eq!(direct_failure(msg.into(), None, false), msg);
        assert!(direct_failure(msg.into(), None, true).contains("Read board identity"));
        let error = direct_failure(msg.into(), Some(&Mode::StartupOnly), true);
        assert!(
            error.starts_with(msg)
                && error.contains("Select USB serial")
                && error.contains("vehicle unplugged")
        );
    }

    #[test]
    fn guard() {
        assert!(mongoose_bench(false).contains("confirmation"));
        assert_ne!(identity(0x18e1, 0x0107), identity(0x18e1, 0x0104))
    }
}

#[derive(uniffi::Record)]
pub struct AutoPower {
    pub connected: bool,
    pub ready: bool,
    pub millivolts: u32,
    pub issue: String,
}

#[derive(uniffi::Record)]
pub struct AutoReading {
    pub raw: String,
    pub log: String,
    pub note: String,
    pub retry: bool,
}

fn with_serial_board<R>(
    read: impl FnOnce(&mut serial::Cdc, &dyn Fn() -> bool) -> R,
) -> Result<R, String> {
    let _lock = ACTIVE.try_lock().map_err(|_| "Another session is active")?;
    let (target, device, _) = board::inspect(true)?;
    if target.release != 0x0110 {
        return Err("Automatic connection requires USB revision 0110".into());
    }
    let mut pipe = serial::open(target.port.as_deref().ok_or("Missing USB callout")?)?;
    board::recheck(&target, &device)?;
    Ok(read(&mut pipe, &|| {
        board::recheck(&target, &device).is_ok()
    }))
}

#[uniffi::export]
pub fn automatic_power(presence_only: bool) -> AutoPower {
    let mut state = AutoPower {
        connected: false,
        ready: false,
        millivolts: 0,
        issue: String::new(),
    };
    let probe = (|| -> Result<(), String> {
        state.connected = collection::present()?;
        if !state.connected || presence_only {
            return Ok(());
        }
        let mv = with_serial_board(|pipe, _| crate::wire::auto_power(pipe))??;
        state.millivolts = mv;
        state.ready = crate::wire::auto_range(mv);
        Ok(())
    })();
    if let Err(e) = probe {
        state.issue = e;
    }
    state
}

#[uniffi::export]
pub fn automatic_read(
    watch: std::sync::Arc<crate::SurveyControl>,
    scan: std::sync::Arc<crate::SurveyControl>,
) -> AutoReading {
    with_serial_board(|pipe, stable| {
        crate::wire::listen::automatic(pipe, watch.as_ref(), scan.as_ref(), stable)
    })
    .unwrap_or_else(|note| AutoReading {
        note,
        raw: String::new(),
        log: String::new(),
        retry: false,
    })
}

pub fn inventory_capture(
    log: &str,
    source: &str,
    confirmed: bool,
    control: std::sync::Arc<crate::SurveyControl>,
) -> VehicleCapture {
    let run = || -> Result<VehicleCapture, String> {
        if !confirmed || !crate::address_log(log.into()) {
            return Err("Requires confirmation and a completed address scan".into());
        }
        let req = crate::wire::targeted::plan_read(log, source)?;
        if !crate::identify(req.vin.clone())
            .is_some_and(|p| p.year == 2008 && p.engine == "3.6 TDV8")
        {
            return Err("Expected 2008 TDV8".into());
        }
        with_serial_board(|io, stable| {
            crate::wire::inventory::inventory(
                io,
                &control,
                || {
                    if stable() {
                        Ok(())
                    } else {
                        Err("USB connection changed".into())
                    }
                },
                &req,
            )
        })
    };
    run().unwrap_or_else(|note| VehicleCapture {
        note,
        log: String::new(),
    })
}
