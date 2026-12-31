mod broadcast;
pub(crate) use broadcast::diesel_identity;
pub use broadcast::{
    BlockDifference, BroadcastComparison, ConfigurationBroadcast, compare_broadcasts,
};
pub(crate) mod body_ds2;
pub use body_ds2::{BodyFault, BodyMemory};
mod heater_can;
pub(crate) mod heater_ds2;
pub use heater_can::HeaterTrace;
pub use heater_ds2::HeaterFault;
mod events;
pub use events::{
    CanEventMatch, CanEventObservation, CanEventReview, CanEventWindow, match_events,
    review_can_events,
};
pub(crate) mod dashboard;
pub use dashboard::DashboardEvidence;
mod display;
pub use display::{match_display, match_ibus_display};
mod exchanges;
pub use exchanges::ObservedExchange;
mod time_evidence;
pub use time_evidence::{CalendarCandidate, CalendarStep, match_clock, match_ibus_clock};
pub(crate) mod ds2;
mod ds2_result;
pub(crate) use ds2_result::ds2_recording;
pub use ds2_result::ds2_result_matches;
mod ibus;
pub use ibus::ClockInput;
mod paired;
pub(crate) mod timeline;
pub use timeline::EventMarker;
pub(crate) mod module_read;
pub(crate) mod parts;
pub use parts::ModulePart;
pub(crate) mod archive;
pub use archive::SnapshotCoverage;
pub(crate) mod address;
pub use address::{AddressResult, address_log};
mod extended;
pub use extended::ExtendedRecord;
pub(crate) mod readiness;
pub use readiness::ReadinessSource;
pub(crate) mod calibration;
mod obd;
mod telemetry;
pub use calibration::CalibrationSource;
pub(crate) use calibration::{CALIBRATION_LIMIT, calibration_log};
pub(crate) use telemetry::TELEMETRY_LIMIT;
pub use telemetry::{TelemetrySource, telemetry_log};
mod uds;
use ecu_diagnostics::dtc::{DTC, DTCFormatType, DtcStatusByte};
pub use obd::ObdFrame;
use std::collections::{BTreeSet, HashMap};
pub use uds::{FreezeFrame, UdsSource};

#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct VinSearchEvidence {
    pub profile: Option<crate::Profile>,
    pub step: Option<u8>,
    pub source: Option<String>,
    pub reason: String,
}

#[derive(uniffi::Record, Default, Debug)]
pub struct Analysis {
    pub clock_inputs: Vec<ClockInput>,
    pub clock_input_count: u32,
    pub readiness: Vec<ReadinessSource>,
    pub calibrations: Vec<CalibrationSource>,
    pub telemetry_sources: Vec<TelemetrySource>,
    pub configuration_broadcasts: Vec<ConfigurationBroadcast>,
    pub vin_search: Option<VinSearchEvidence>,
    pub address_results: Vec<AddressResult>,
    pub extended_records: Vec<ExtendedRecord>,
    pub snapshot_coverage: Vec<SnapshotCoverage>,
    pub module_parts: Vec<ModulePart>,
    pub freeze_frames: Vec<FreezeFrame>,
    pub obd_frames: Vec<ObdFrame>,
    pub body_memory: Option<BodyMemory>,
    pub heater_faults: Vec<HeaterFault>,
    pub heater_traces: Vec<HeaterTrace>,
    pub exchanges: Vec<ObservedExchange>,
    pub exchange_count: u32,
    pub calendar_steps: Vec<CalendarStep>,
    pub dashboard_evidence: Option<DashboardEvidence>,
    pub calendar_candidates: Vec<CalendarCandidate>,
    pub scan_outcome: Option<ScanOutcome>,
    pub markers: Vec<EventMarker>,
    pub clip_status: Option<String>,
    pub packets: Vec<Packet>,
    pub uds_sources: Vec<UdsSource>,
    pub faults: Vec<Fault>,
    pub truncated: bool,
    pub responders: Vec<String>,
    pub vins: Vec<String>,
    /// Complete F190 responses with seven in-payload zeros. Each adds one
    /// classic CAN frame to the diagnostic log.
    pub padded_vins: u32,
    pub events: Vec<String>,
    pub samples: Vec<Reading>,
    pub skipped: u32,
    pub damaged: u32,
    pub sequence_gaps: u32,
}
#[derive(uniffi::Record, Debug, serde::Serialize)]
pub struct Reading {
    /// Label of a unique SDD converter range, if one matched this sample.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    pub time: f64,
    pub source: String,
    pub signal: String,
    pub value: f64,
}

#[derive(uniffi::Record, Debug, serde::Serialize)]
pub struct Fault {
    pub time: f64,
    pub source: String,
    pub code: String,
    pub service: u8,
    pub status: Option<u8>,
    pub availability: Option<u8>,
}
pub(crate) fn dtc(bytes: &[u8]) -> String {
    DTC {
        format: DTCFormatType::Iso15031_6,
        raw: u16::from_be_bytes([bytes[0], bytes[1]]) as u32,
        status: DtcStatusByte::empty(),
    }
    .get_name_as_string()
}

fn pid(data: &[u8]) -> Option<(&'static str, f64)> {
    match data {
        [4, x] => Some(("Engine load %", f64::from(*x) * 100. / 255.)),
        [5, x] => Some(("Coolant °C", f64::from(*x) - 40.)),
        [11, x] => Some(("MAP kPa", (*x).into())),
        [12, a, b] => Some(("RPM", f64::from(u16::from_be_bytes([*a, *b])) / 4.)),
        [13, x] => Some(("Speed km/h", (*x).into())),
        [16, a, b] => Some(("MAF g/s", f64::from(u16::from_be_bytes([*a, *b])) / 100.)),
        [0x42, a, b] => Some(("Voltage V", f64::from(u16::from_be_bytes([*a, *b])) / 1000.)),
        _ => None,
    }
}

// Service 01 only. A recorded reply cannot extend the on-wire poll list
// or establish a Service 02 freeze-frame layout.
pub(crate) fn current_pid(data: &[u8]) -> Option<(&'static str, f64)> {
    match data {
        [0x33, x] => Some(("Barometric pressure kPa", f64::from(*x))),
        [0x0f, x] => Some(("Intake air °C", f64::from(*x) - 40.)),
        [0x21, a, b] => Some((
            "Distance with MIL km",
            f64::from(u16::from_be_bytes([*a, *b])),
        )),
        [0x23, a, b] => Some((
            "Fuel rail gauge kPa",
            f64::from(u16::from_be_bytes([*a, *b])) * 10.,
        )),
        [0x59, a, b] => Some((
            "Fuel rail absolute kPa",
            f64::from(u16::from_be_bytes([*a, *b])) * 10.,
        )),
        _ => pid(data),
    }
}

use crate::wire::obd29::{Scales, verified_scales};

enum Conversion {
    Standard,
    Observed(HashMap<String, u8>),
    Extended(Scales),
    Monitor(Box<crate::wire::monitor::Poll>),
    Unverified,
}

// Live windows are provisional until the closing scale and mask rechecks.
// Replay uses the same conversion, only after validating the complete log.
pub(crate) fn telemetry29_sample(line: &str, scales: &Scales) -> Option<Reading> {
    let (time, source, frame) = parse(line)?;
    let [len, 0x41, ..] = frame.as_slice() else {
        return None;
    };
    let data = frame.get(2..=usize::from(*len))?;
    let (signal, value) = if matches!(data.first(), Some(11 | 16)) {
        scales.reading(&source, data)?
    } else {
        current_pid(data)?
    };
    Some(Reading {
        state: None,
        time,
        source,
        signal: signal.into(),
        value,
    })
}

pub(crate) fn partial_lighting_vin(data: &[u8]) -> bool {
    data.len() == 27 && data.starts_with(b"\x62\xf1\x90SALL") && data[7..] == [0; 20]
}

pub(crate) fn blank_transfer_vin(data: &[u8]) -> bool {
    data.len() == 27
        && data.starts_with(&[0x62, 0xf1, 0x90])
        && data[3..20] == [32; 17]
        && (data[20..] == [0; 7] || data[20..] == [32; 7])
}

fn decode(
    data: &[u8],
    source: &str,
    time: f64,
    out: &mut Analysis,
    conversion: &Conversion,
) -> Option<String> {
    if source == "hs0 18DAF170" && partial_lighting_vin(data) {
        return Some("Lighting · incomplete VIN · address only".into());
    }
    if source == "hs0 18DAF119" && blank_transfer_vin(data) {
        return Some("Transfer case · blank VIN field · address only".into());
    }
    let records = match data {
        [0x43 | 0x47 | 0x4a, n, r @ ..] if r.len() == 2 * usize::from(*n) => Some((r, 2)),
        [0x58, n, r @ ..] if r.len() == 3 * usize::from(*n) => Some((r, 3)),
        [0x59, 2, _, r @ ..] if r.len() % 4 == 0 => Some((r, 4)),
        _ => None,
    };
    if let Some((bytes, width)) = records {
        for d in bytes.chunks_exact(width) {
            if source == "hs0 18DAF110" && width == 4 && d[..3] == [0, 0, 0] {
                out.events.push(format!(
                    "{time:.3}  {source}  Unidentified zero DTC record · status {:02X}",
                    d[3]
                ));
                continue;
            }
            let code = if width == 4 {
                format!("{}-{:02X}", dtc(d), d[2])
            } else {
                dtc(d)
            };
            out.faults.push(Fault {
                source: source.into(),
                time,
                code,
                service: data[0],
                availability: if width == 4 { Some(data[2]) } else { None },
                status: if width > 2 { Some(d[width - 1]) } else { None },
            })
        }
    }
    match data {
        [0x49, 2, 1, vin @ ..] | [0x62, 0xf1, 0x90, vin @ ..]
            if vin.len() == 17
                && vin.iter().all(|c| {
                    c.is_ascii_digit() || c.is_ascii_uppercase() && !b"IOQ".contains(c)
                }) =>
        {
            let v = std::str::from_utf8(vin).ok()?.to_owned();
            if !out.vins.contains(&v) {
                out.vins.push(v.clone())
            }
            Some(format!("VIN {v}"))
        }
        [0x49, 0 | 4 | 6, ..] if !source.starts_with("K-line ") => calibration::describe(data),
        [0x49, 10, 1, name @ ..]
            if name.len() == 20
                && name
                    .iter()
                    .all(|c| *c == 0 || c.is_ascii_graphic() || *c == 32) =>
        {
            let label = std::str::from_utf8(name)
                .ok()?
                .trim_end_matches(['\0', ' ']);
            (!label.is_empty() && !label.contains('\0')).then(|| format!("OBD ECU name · {label}"))
        }
        [0x41, 0, a, b, c, d] => Some(format!(
            "OBD PID 01–20 support mask {a:02X}{b:02X}{c:02X}{d:02X}"
        )),
        [0x42, ..] => obd::describe(data, source),
        [0x41, base @ (0x20 | 0x40), a, b, c, d] => Some(format!(
            "OBD PID {:02X}–{:02X} support mask {a:02X}{b:02X}{c:02X}{d:02X}",
            base + 1,
            base + 32
        )),
        [0x41, pid @ (0x01 | 0x41), _, _, _, _]
        | [0x41, pid @ 0x30, _]
        | [0x41, pid @ (0x31 | 0x4d | 0x4e), _, _]
            if !source.starts_with("K-line ") =>
        {
            Some(format!("OBD readiness · PID {pid:02X}"))
        }
        [0x41, 0x1c, category] => {
            let name = match category {
                6 => "EOBD",
                7 => "EOBD and OBD-II",
                8 => "EOBD and OBD",
                9 => "EOBD, OBD and OBD-II",
                _ => "standard code",
            };
            Some(format!("OBD compliance · {name} ({category:02X})"))
        }
        [0x41, pid @ (0x4f | 0x50), _, _, _, _] => {
            let name = if *pid == 0x4f { "MAP" } else { "MAF" };
            let state = match conversion {
                Conversion::Extended(_) | Conversion::Monitor(_) => "rechecked",
                _ => "unverified",
            };
            Some(format!("OBD PID {pid:02X} · {name} scale · {state}"))
        }
        [0x41, data @ ..] => {
            let (signal, value) = match (conversion, data.first()) {
                (Conversion::Monitor(poll), _) => poll.reading(source, data)?,
                (Conversion::Extended(scales), Some(11 | 16)) => scales.reading(source, data)?,
                (state, Some(11 | 16)) => {
                    let (name, flag) = if data[0] == 11 {
                        ("MAP", 1)
                    } else {
                        ("MAF", 2)
                    };
                    if matches!(state, Conversion::Unverified)
                        || matches!(state, Conversion::Observed(sources) if sources.get(source).is_some_and(|bits| bits & flag != 0))
                    {
                        return Some(format!("{name} withheld · scale unverified"));
                    }
                    current_pid(data)?
                }
                _ => current_pid(data)?,
            };
            out.samples.push(Reading {
                state: None,
                time,
                source: source.into(),
                signal: signal.into(),
                value,
            });
            if data.first() == Some(&0x42) {
                Some(format!("{signal}  {value:.3}"))
            } else {
                Some(format!("{signal}  {value:.2}"))
            }
        }
        [sid @ (0x43 | 0x47 | 0x4a), n, rest @ ..] if rest.len() == 2 * usize::from(*n) => {
            Some(format!(
                "OBD {} ({n})  {}",
                match sid {
                    0x43 => "stored",
                    0x47 => "pending",
                    _ => "permanent",
                },
                rest.chunks_exact(2).map(dtc).collect::<Vec<_>>().join(", ")
            ))
        }
        [0x58, n, rest @ ..] if rest.len() == 3 * usize::from(*n) => Some(format!(
            "KWP candidate ({n})  {}",
            rest.chunks_exact(3)
                .map(|d| format!("{} [{:02X}]", dtc(d), d[2]))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        [0x59, 6, ..] if !source.starts_with("K-line ") => extended::describe(data),
        [0x59, 3 | 4, ..] if !source.starts_with("K-line ") => {
            uds::snapshot(data, source, time, out)
        }
        [0x59, 2, mask, rest @ ..] if rest.len() % 4 == 0 => Some(format!(
            "UDS mask {mask:02X}  {}",
            rest.chunks_exact(4)
                .map(|d| {
                    if source == "hs0 18DAF110" && d[..3] == [0; 3] {
                        format!("Zero identifier [{:02X}]", d[3])
                    } else {
                        format!("{}-{:02X} [{:02X}]", dtc(d), d[2], d[3])
                    }
                })
                .collect::<Vec<_>>()
                .join(", ")
        )),
        [0x62, 0xf1, low, bytes @ ..] if parts::role(0xf100 | u16::from(*low)).is_some() => {
            parts::decode(out, source, time, 0xf100 | u16::from(*low), bytes)
        }
        [0x62, hi, lo, data @ ..]
            if !data.is_empty()
                && [*hi, *lo] != [0xf1, 0x90]
                && out
                    .scan_outcome
                    .as_ref()
                    .is_some_and(|s| s.operation == "measurement") =>
        {
            Some(format!(
                "UDS data candidate · {:02X}{:02X} · {} bytes",
                hi,
                lo,
                data.len()
            ))
        }
        [0x7f, sid, nrc] => Some(format!("Negative response to {sid:02X} · NRC {nrc:02X}")),
        _ => None,
    }
}

// These three MY07–09 routes were validated first. Additional observed
// replies below are restricted to the 2008 3.6 profile.
// Seven zeros are part of the declared payload, not transport padding.
// Never apply this to another DID, OBD VIN, K-line or arbitrary CAN source.
pub(crate) fn padded_vin_source(source: &str) -> bool {
    matches!(source, "hs0 18DAF12B" | "hs0 18DAF160" | "ms0 18DAF180")
}

pub(crate) fn valid_padded_vin(data: &[u8]) -> bool {
    if data.len() != 27 || !data.starts_with(&[0x62, 0xf1, 0x90]) || data[20..] != [0; 7] {
        return false;
    }
    let vin = &data[3..20];
    vin.iter()
        .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        && std::str::from_utf8(vin)
            .ok()
            .and_then(|v| crate::identify(v.into()))
            .is_some_and(|p| (2007..=2009).contains(&p.year))
}

struct Pending {
    time: f64,
    total: usize,
    seq: u8,
    buf: Vec<u8>,
}
fn parse(line: &str) -> Option<(f64, String, Vec<u8>)> {
    let mut fields = line.split_whitespace();
    let t = fields
        .next()?
        .strip_prefix('(')?
        .strip_suffix(')')?
        .parse::<f64>()
        .ok()?;
    let bus = fields.next()?;
    let (id, hex) = fields.next()?.split_once('#')?;
    if !t.is_finite()
        || !(0.0..1e11).contains(&t)
        || fields.next().is_some()
        || bus.len() > 16
        || !bus.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !matches!(id.len(), 3 | 8)
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || u32::from_str_radix(id, 16).ok()? > if id.len() == 3 { 0x7ff } else { 0x1fffffff }
        || hex.len() > 16
        || hex.is_empty()
        || hex.len() % 2 != 0
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    Some((t, format!("{bus} {}", id.to_ascii_uppercase()), bytes))
}

// A complete physically addressed K-line frame, including additive checksum.
// Text format: (seconds) kwp headerPayloadChecksum
fn kline(line: &str) -> Option<(f64, String, Vec<u8>)> {
    let mut fields = line.split_whitespace();
    let t = fields
        .next()?
        .strip_prefix('(')?
        .strip_suffix(')')?
        .parse::<f64>()
        .ok()?;
    if !(0.0..1e11).contains(&t) || fields.next()? != "kwp" {
        return None;
    }
    let h = fields.next()?;
    if fields.next().is_some()
        || h.len() % 2 != 0
        || !(10..=520).contains(&h.len())
        || !h.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    let b: Vec<_> = (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect();
    if b[0] >> 6 != 2
        || b[..b.len() - 1].iter().copied().fold(0u8, u8::wrapping_add) != *b.last()?
    {
        return None;
    }
    let n = usize::from(b[0] & 63);
    let (offset, len) = if n == 0 {
        (4, usize::from(b[3]))
    } else {
        (3, n)
    };
    if len == 0 || b.len() != offset + len + 1 {
        return None;
    }
    Some((
        t,
        format!("K-line {:02X}", b[2]),
        b[offset..offset + len].to_vec(),
    ))
}

/// Passive classic CAN, normal addressing. Input must already be filtered
/// to diagnostic response IDs. No flow control is transmitted.
#[uniffi::export]
pub fn analyze(log: String) -> Analysis {
    inspect_log(log, false)
}

#[derive(Debug, uniffi::Record)]
pub struct Packet {
    pub source: String,
    pub time: f64,
    pub bytes: Vec<u8>,
    pub description: Option<String>,
}
fn retain(
    out: &mut Analysis,
    t: f64,
    key: String,
    data: Vec<u8>,
    sources: &mut BTreeSet<String>,
    conversion: Option<&Conversion>,
) {
    let description = conversion.and_then(|c| decode(&data, &key, t, out, c));
    if let Some(msg) = &description {
        out.events.push(format!("{t:.3}  {key}  {msg}"));
        sources.insert(key.clone());
    } else if conversion.is_some() {
        out.skipped += 1
    }
    out.packets.push(Packet {
        time: t,
        source: key,
        bytes: data,
        description,
    })
}

// Strict raw logger CSV. Padded identifiers carry no evidence of address width.
fn logger_row(line: &str) -> Option<(u32, u32, u32, String, Vec<u8>)> {
    let mut fields = line.split(',');
    let epoch = fields.next()?.parse::<u32>().ok()?;
    let seq = fields.next()?.parse::<u32>().ok()?;
    let ms = fields.next()?.parse::<u32>().ok()?;
    let id = fields.next()?;
    let dlc = fields.next()?.parse::<usize>().ok()?;
    let data = fields.next()?;
    if fields.next().is_some()
        || id.len() != 8
        || !id.bytes().all(|v| v.is_ascii_hexdigit())
        || u32::from_str_radix(id, 16).ok()? > 0x1fffffff
        || dlc > 8
        || data.len() != 2 * dlc
        || !data.bytes().all(|v| v.is_ascii_hexdigit())
    {
        return None;
    }
    let bytes = (0..data.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&data[i..i + 2], 16).unwrap())
        .collect();
    Some((
        epoch,
        seq,
        ms,
        format!("csv{epoch} {}", id.to_ascii_uppercase()),
        bytes,
    ))
}

// A diagnostic response log can carry advisory run metadata. Never use it to
// identify a vehicle, synthesize replies or authorize requests. No free text
// from USB descriptors, paths, errors or the adapter journal enters the header.
const SCAN_HEADER: &str = "# rr-scan-v1 ";
#[derive(uniffi::Record, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanOutcome {
    pub operation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitor_dids: Vec<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obd_windows: Vec<u8>,
    pub incomplete: bool,
    pub operator_stop: bool,
    pub cleanup_uncertain: bool,
    pub routes_not_reached: Vec<String>,
    pub survey_fault_reads_skipped: Vec<String>,
    pub discovery_fault_reads_skipped: u8,
    pub unanswered_windows: u8,
    pub missing_primary: u8,
    pub missing_secondary: u8,
}

impl ScanOutcome {
    fn valid(&self) -> bool {
        if !self.monitor_dids.is_empty()
            && (self.operation != "measurement"
                || !(2..=crate::MAX_MONITOR_KEYS).contains(&self.monitor_dids.len())
                || self.monitor_dids.contains(&0xf190)
                || self.monitor_dids.iter().collect::<BTreeSet<_>>().len()
                    != self.monitor_dids.len())
        {
            return false;
        }
        if !self.obd_windows.is_empty()
            && (self.operation != "monitor"
                || self.obd_windows.len() > crate::wire::monitor::MAX_READS + 1
                || self.obd_windows.iter().any(|&v| !(1..=3).contains(&v)))
        {
            return false;
        }
        if self.operator_stop && !self.incomplete {
            return false;
        }
        let survey = matches!(
            self.operation.as_str(),
            "survey" | "inspection" | "media" | "address"
        );
        let uds = matches!(
            self.operation.as_str(),
            "identify" | "uds" | "measurement" | "snapshot" | "parts" | "archive" | "extended"
        );
        if !matches!(
            self.operation.as_str(),
            "survey"
                | "address"
                | "inspection"
                | "media"
                | "identify"
                | "uds"
                | "obd"
                | "readiness29"
                | "obd29"
                | "telemetry29"
                | "fault29"
                | "freeze29"
                | "cal29"
                | "vin29"
                | "freeze"
                | "calibration"
                | "scan"
                | "monitor"
                | "measurement"
                | "snapshot"
                | "parts"
                | "archive"
                | "extended"
        ) || (!self.incomplete && !self.routes_not_reached.is_empty())
            || (self.operation != "uds" && self.discovery_fault_reads_skipped != 0)
            || (!survey && !uds && self.operation != "obd29" && self.unanswered_windows != 0)
            || (self.operation == "obd29"
                && (self.missing_primary != 0
                    || self.missing_secondary != 0
                    || self.unanswered_windows > 8))
            || ((survey
                || uds
                || matches!(
                    self.operation.as_str(),
                    "fault29" | "readiness29" | "cal29" | "vin29" | "freeze29" | "telemetry29"
                ))
                && (self.missing_primary != 0 || self.missing_secondary != 0))
        {
            return false;
        }
        let media = (self.operation == "media").then(|| crate::media_routes(2010));
        let mut seen = BTreeSet::new();
        self.routes_not_reached
            .iter()
            .chain(&self.survey_fault_reads_skipped)
            .all(|s| {
                survey
                    && media
                        .as_ref()
                        .is_none_or(|routes| routes.iter().any(|r| r.source == *s))
                    && seen.insert(s)
                    && seen.len() <= 20
                    && s.split_once(' ').is_some_and(|(bus, id)| {
                        matches!(bus, "hs0" | "ms0")
                            && matches!(id.len(), 3 | 8)
                            && id.bytes().all(|b| b.is_ascii_hexdigit())
                            && u32::from_str_radix(id, 16)
                                .is_ok_and(|v| v <= if id.len() == 3 { 0x7ff } else { 0x1fffffff })
                    })
            })
    }

    fn description(&self) -> String {
        let mut lines = vec![format!("Untrusted scan metadata · {}", self.operation)];
        if !self.monitor_dids.is_empty() {
            let ids = self
                .monitor_dids
                .iter()
                .map(|did| format!("{did:04X}"))
                .collect::<Vec<_>>()
                .join(" → ");
            lines.push(format!("Sequential reads · {ids}"));
        }
        if self.incomplete {
            lines.push("Incomplete session".into());
        }
        if self.operator_stop {
            lines.push("Stopped by operator".into());
        }
        if self.cleanup_uncertain {
            lines.push("Cleanup incomplete or uncertain".into());
        }
        if !self.routes_not_reached.is_empty() {
            lines.push(format!(
                "Routes not reached · {}",
                self.routes_not_reached.join(", ")
            ));
        }
        if !self.survey_fault_reads_skipped.is_empty() {
            lines.push(format!(
                "Fault reads skipped · {}",
                self.survey_fault_reads_skipped.join(", ")
            ));
        }
        for (label, count) in [
            (
                "Discovery fault reads skipped",
                self.discovery_fault_reads_skipped,
            ),
            ("Unanswered UDS windows", self.unanswered_windows),
            ("7E8 windows without decoded reply", self.missing_primary),
            ("7E9 windows without decoded reply", self.missing_secondary),
        ] {
            if count > 0 {
                lines.push(format!("{label} · {count}"));
            }
        }
        lines.join("\n")
    }
}

#[uniffi::export]
pub fn annotate_scan(log: String, note: String, operation: String, year: u16) -> String {
    annotate_with_plan(log, &note, operation, year, Vec::new())
}

pub(crate) fn annotate_with_plan(
    log: String,
    note: &str,
    operation: String,
    year: u16,
    monitor_dids: Vec<u16>,
) -> String {
    if !log.starts_with('(') || !note.contains(" received frames") {
        return log;
    }
    let count = |text: &str| u8::try_from(note.matches(text).count()).unwrap_or(u8::MAX);
    let mut outcome = ScanOutcome {
        operation,
        monitor_dids,
        incomplete: note.contains("Incomplete session"),
        operator_stop: note.contains("Stopped by operator"),
        cleanup_uncertain: [
            "Cleanup incomplete",
            "Cleanup uncertain",
            "USB close failed",
        ]
        .iter()
        .any(|s| note.contains(*s)),
        discovery_fault_reads_skipped: count("Unknown vehicle. Fault read skipped."),
        unanswered_windows: count("No response in window"),
        missing_primary: count("7E8 no decoded reply"),
        missing_secondary: count("7E9 no decoded reply"),
        ..Default::default()
    };
    if outcome.operation == "monitor" {
        outcome.obd_windows = telemetry::journal_windows(note);
    }
    if matches!(
        outcome.operation.as_str(),
        "survey" | "inspection" | "media" | "address"
    ) {
        let plan = if outcome.operation == "media" {
            crate::media_routes(year)
        } else {
            crate::survey_routes(year)
        };
        // The journal names a route before configuration and the VIN request.
        // Reaching this line cannot establish that the request went out.
        let mut reached = 0;
        for line in note.lines() {
            if let Some(route) = plan.get(reached)
                && line
                    == format!(
                        "{}/{} · {} candidate · {}",
                        reached + 1,
                        plan.len(),
                        route.module,
                        route.source
                    )
            {
                reached += 1;
            } else if line == "No verified VIN here · skipped fault request" && reached > 0 {
                outcome
                    .survey_fault_reads_skipped
                    .push(plan[reached - 1].source.clone());
            }
        }
        if outcome.incomplete {
            outcome.routes_not_reached = plan.into_iter().skip(reached).map(|r| r.source).collect();
        }
    }
    if outcome.valid()
        && let Ok(json) = serde_json::to_string(&outcome)
    {
        format!("{SCAN_HEADER}{json}\n{log}")
    } else {
        log
    }
}

pub(crate) fn measurement_dids(log: &str) -> Option<Vec<u16>> {
    let header = log.lines().next()?.strip_prefix(SCAN_HEADER)?;
    if header.len() > 1024 {
        return None;
    }
    let outcome = serde_json::from_str::<ScanOutcome>(header).ok()?;
    (outcome.operation == "measurement" && outcome.valid()).then_some(outcome.monitor_dids)
}

pub(crate) fn measurement_count(log: &str) -> Option<usize> {
    Some(measurement_dids(log)?.len().max(1))
}

// A dedicated scan grant must never carry an unrelated log. Accept
// stopped captures (including unfinished ISO-TP) for explicit review.
pub(crate) fn survey_log(log: &str) -> bool {
    scan_log(log, "survey")
}

pub(crate) fn inspection_log(log: &str) -> bool {
    scan_log(log, "inspection")
}

pub(crate) fn media_log(log: &str) -> bool {
    scan_log(log, "media")
}

fn scan_log(log: &str, operation: &str) -> bool {
    let mut lines = log.lines();
    let Some(header) = lines.next().and_then(|line| line.strip_prefix(SCAN_HEADER)) else {
        return false;
    };
    if header.len() > 1024
        || !serde_json::from_str::<ScanOutcome>(header)
            .is_ok_and(|s| s.operation == operation && s.valid())
    {
        return false;
    }
    let mut routes = BTreeSet::new();
    let mut media = if operation == "media" {
        crate::media_routes(2010).into_iter().peekable()
    } else {
        Vec::new().into_iter().peekable()
    };
    for (i, line) in lines.enumerate() {
        let Some((_, source, _)) = parse(line) else {
            return false;
        };
        if operation == "media" {
            // The gateway must be the first responder. Silent optional
            // modules can be skipped. Never revisit an earlier address.
            if i != 0 {
                while media.peek().is_some_and(|r| r.source != source) {
                    media.next();
                }
            }
            if media.peek().is_none_or(|r| r.source != source) || i >= 50000 {
                return false;
            }
            routes.insert(source);
            continue;
        }
        if i == 0 {
            let year = if source.len() == 12 { 2008 } else { 2010 };
            routes.extend(crate::survey_routes(year).into_iter().map(|r| r.source));
        }
        if i >= 50000 || !routes.contains(&source) {
            return false;
        }
    }
    if routes.is_empty() {
        return false;
    }
    if matches!(operation, "survey" | "inspection") {
        // A fault response without an earlier VIN at the same address
        // belongs outside both of these permissions, even if retagged.
        // Partial captures may end before a complete reply is assembled.
        let mut identified = BTreeSet::new();
        let data = analyze(log.into());
        for packet in &data.packets {
            match packet.bytes.as_slice() {
                [0x62, 0xf1, 0x90, vin @ ..]
                    if packet.description.is_some()
                        && std::str::from_utf8(vin)
                            .ok()
                            .and_then(|v| crate::identify(v.into()))
                            .is_some() =>
                {
                    identified.insert(&packet.source);
                }
                [0x59, ..] | [0x7f, 0x19, ..] if !identified.contains(&packet.source) => {
                    return false;
                }
                _ => {}
            }
        }
    }
    true
}

#[uniffi::export]
pub fn inspect_log(log: String, raw: bool) -> Analysis {
    let raw_session = matches!(
        log.lines().next(),
        Some(
            crate::wire::protocol::HEADER
                | crate::wire::listen::HEADER
                | crate::wire::listen::DASHBOARD_HEADER
        )
    );
    let id_check = log.lines().next() == Some(crate::wire::protocol::SOFTWARE_HEADER);
    if raw_session && !raw {
        return Analysis {
            damaged: 1,
            truncated: true,
            events: vec!["Recording includes background traffic. Open as raw CAN.".into()],
            ..Default::default()
        };
    }
    if raw && log.lines().next() == Some(timeline::HEADER) {
        let mut clip = timeline::read(&log);
        time_evidence::detect(&mut clip);
        exchanges::detect(&mut clip);
        broadcast::detect(&mut clip);
        heater_can::detect(&log, &mut clip);
        return clip;
    }
    if !raw && log.lines().next() == Some(paired::HEADER) {
        return paired::read(&log);
    }
    if !raw && log.lines().next().is_some_and(ds2::json_header) {
        let mut a = ds2::read_json(&log);
        crate::gateway::annotate(&log, &mut a);
        heater_ds2::annotate(&log, &mut a);
        body_ds2::annotate(&log, &mut a);
        return a;
    }
    let mut out = Analysis::default();
    let mut pending = HashMap::<String, Pending>::new();
    let mut sources = BTreeSet::new();
    let logger = raw && log.lines().next() == Some("epoch,seq,ms,id,dlc,data");
    // A stripped header cannot turn observed override bytes into default
    // measurements. Only the complete canonical recording can verify them.
    let mut overrides = HashMap::<String, u8>::new();
    if !raw {
        for line in log.lines().take(100000) {
            let Some(prefix) = line.split_once('#').and_then(|(_, data)| data.get(..6)) else {
                continue;
            };
            let flag = if prefix.eq_ignore_ascii_case("06414F") {
                1
            } else if prefix == "064150" {
                2
            } else {
                continue;
            };
            if let Some((_, source, _)) = parse(line) {
                *overrides.entry(source).or_default() |= flag;
            }
        }
    }
    let mut conversion = Conversion::Observed(overrides);
    let mut previous: Option<(u32, u32)> = None;
    for (i, line) in log.lines().enumerate() {
        if i >= 100000 {
            out.truncated = true;
            out.events.push("Stopped at 100000 lines".into());
            break;
        }
        if (raw_session || id_check) && line.starts_with("# ") {
            if line.starts_with("# result Incomplete") || line.contains("Cleanup incomplete") {
                out.truncated = true;
            }
            // Console evidence is advisory. Never interpret a recorded command,
            // acknowledgement or note as a response from the vehicle.
            if line.len() <= 512 && out.events.len() < 500 {
                out.events.push(format!("Recorder · {}", &line[2..]));
            } else {
                out.truncated = true;
            }
            continue;
        }
        if i == 0
            && !raw
            && let Some(data) = line.strip_prefix(SCAN_HEADER)
        {
            if data.len() <= 1024
                && let Ok(meta) = serde_json::from_str::<ScanOutcome>(data)
                && meta.valid()
            {
                out.truncated |= meta.incomplete;
                if matches!(meta.operation.as_str(), "obd29" | "telemetry29") {
                    conversion = verified_scales(&log, meta.operation == "telemetry29")
                        .map_or(Conversion::Unverified, Conversion::Extended);
                }
                if meta.operation == "monitor" {
                    conversion = if let Some((poll, sources)) = telemetry::verify(&log, &meta) {
                        out.telemetry_sources = sources;
                        Conversion::Monitor(Box::new(poll))
                    } else {
                        Conversion::Unverified
                    };
                }
                out.events.push(meta.description());
                out.scan_outcome = Some(meta);
            } else {
                // Never fall back to default MAP/MAF scaling on a damaged scan header.
                conversion = Conversion::Unverified;
                out.damaged += 1;
            }
            continue;
        }
        if logger {
            if i == 0 {
                continue;
            }
            if let Some((epoch, seq, ms, key, bytes)) = logger_row(line) {
                if let Some((old, last)) = previous
                    && (old != epoch || last.wrapping_add(1) != seq)
                {
                    out.sequence_gaps += 1;
                    if out.sequence_gaps <= 100 {
                        out.events.push(format!(
                            "CSV line {} · sequence discontinuity {old}/{last} → {epoch}/{seq}",
                            i + 1
                        ));
                    }
                }
                previous = Some((epoch, seq));
                retain(
                    &mut out,
                    f64::from(ms) / 1000.,
                    key,
                    bytes,
                    &mut sources,
                    None,
                );
            } else {
                out.damaged += 1
            }
            continue;
        }
        if !raw && line.split_whitespace().nth(1) == Some("ibus") {
            ibus::line(line, &mut out);
            continue;
        }
        if !raw && line.split_whitespace().nth(1) == Some("ds2") {
            ds2::line(line, &mut out, &mut sources);
            continue;
        }
        if line.split_whitespace().nth(1) == Some("kwp") {
            if let Some((t, key, data)) = kline(line) {
                retain(
                    &mut out,
                    t,
                    key,
                    data,
                    &mut sources,
                    (!raw).then_some(&Conversion::Standard),
                );
            } else {
                out.damaged += 1
            }
            continue;
        }
        let Some((t, key, b)) = parse(line) else {
            out.damaged += 1;
            continue;
        };
        if raw {
            retain(&mut out, t, key, b, &mut sources, None);
            continue;
        }
        let pci = b[0];
        if pci >> 4 != 2 && pending.remove(&key).is_some() {
            out.damaged += 1
        }
        let mut data = match pci {
            1..=7 if b.len() > pci as usize => b[1..=pci as usize].to_vec(),
            0x10..=0x1f if b.len() == 8 => {
                let total = usize::from(pci & 15) * 256 + usize::from(b[1]);
                if total < 8 || pending.len() >= 256 {
                    out.damaged += 1;
                    continue;
                }
                pending.insert(
                    key,
                    Pending {
                        time: t,
                        total,
                        seq: 1,
                        buf: b[2..].to_vec(),
                    },
                );
                continue;
            }
            0x20..=0x2f => {
                let Some(mut p) = pending.remove(&key) else {
                    out.damaged += 1;
                    continue;
                };
                let need = (p.total - p.buf.len()).min(7);
                if pci & 15 != p.seq || !(0.0..=1.0).contains(&(t - p.time)) || b.len() <= need {
                    out.damaged += 1;
                    continue;
                }
                p.buf.extend(&b[1..=need]);
                if p.buf.len() < p.total {
                    p.seq = (p.seq + 1) % 16;
                    p.time = t;
                    pending.insert(key, p);
                    continue;
                }
                p.buf
            }
            _ => {
                out.damaged += 1;
                continue;
            }
        };
        // Preserve the original frames in the recording and raw view. Only
        // normalize a fully reassembled response for diagnostic consumers.
        if valid_padded_vin(&data)
            && (padded_vin_source(&key)
                || ((out
                    .scan_outcome
                    .as_ref()
                    .is_some_and(|m| m.operation == "address")
                    || matches!(
                        key.as_str(),
                        "hs0 18DAF12A"
                            | "hs0 18DAF110"
                            | "hs0 18DAF120"
                            | "hs0 18DAF132"
                            | "hs0 18DAF158"
                            | "ms0 18DAF1DA"
                    ))
                    && crate::survey_routes(2008).iter().any(|r| r.source == key)
                    && std::str::from_utf8(&data[3..20])
                        .ok()
                        .and_then(|v| crate::identify(v.into()))
                        .is_some_and(|p| p.year == 2008 && p.engine == "3.6 TDV8")))
        {
            data.truncate(20);
            out.padded_vins += 1;
            out.events.push(format!(
                "{t:.3}  {key}  F190 · 27 bytes including seven trailing zeros"
            ));
        }
        retain(&mut out, t, key, data, &mut sources, Some(&conversion));
    }
    out.damaged += pending.len() as u32;
    out.responders = sources.into_iter().collect();
    if !raw {
        if out
            .scan_outcome
            .as_ref()
            .is_some_and(|s| s.operation == "vin29")
        {
            let evidence = crate::wire::cal29::vin_evidence(&log, &out);
            out.events.push(evidence.reason.clone());
            out.vin_search = Some(evidence);
        } else if out
            .scan_outcome
            .as_ref()
            .is_some_and(|s| s.operation == "identify")
        {
            let result = if log.len() > 65536 {
                Err("Oversized identification log")
            } else {
                crate::wire::match_search(&out)
            };
            let evidence = match result {
                Ok((p, i)) => VinSearchEvidence {
                    step: Some((i + 1) as u8),
                    source: out.packets.last().map(|p| p.source.clone()),
                    reason: format!(
                        "Step {} · {} {} candidate · no fault requests",
                        i + 1,
                        p.year,
                        p.engine
                    ),
                    profile: Some(p),
                },
                Err(message) => VinSearchEvidence {
                    step: None,
                    source: None,
                    profile: None,
                    reason: format!("No automatic profile · {message}"),
                },
            };
            out.events.push(format!("VIN search · {}", evidence.reason));
            out.vin_search = Some(evidence);
        }
        parts::mark_conflicts(&mut out);
        obd::summarize(&mut out);
        if out
            .scan_outcome
            .as_ref()
            .is_some_and(|s| s.operation == "monitor")
            && (out.truncated
                || out.damaged != 0
                || out.skipped != 0
                || out.telemetry_sources.is_empty()
                || out.samples.len()
                    != out
                        .telemetry_sources
                        .iter()
                        .map(|s| s.answered as usize)
                        .sum::<usize>())
        {
            out.telemetry_sources.clear();
            out.events.push(
                "OBD telemetry sequence unconfirmed. Treat individual responses as unverified."
                    .into(),
            );
        }
        calibration::summarize(&log, &mut out);
        if out
            .scan_outcome
            .as_ref()
            .is_some_and(|s| s.operation == "readiness29")
        {
            if let Some(rows) = crate::wire::obd29::readiness_sources(&log) {
                out.readiness = rows;
            } else {
                out.events
                    .push("Readiness withheld · incomplete or inconsistent scan".into());
            }
        }
        address::summarize(&log, &mut out);
        out.uds_sources = uds::summarize(&out);
        archive::summarize(&mut out);
        extended::summarize(&log, &mut out);
        ibus::compare(&mut out, &[]);
    } else {
        time_evidence::detect(&mut out);
        exchanges::detect(&mut out);
        broadcast::detect(&mut out);
        heater_can::detect(&log, &mut out);
        if !out.truncated && out.damaged == 0 && out.skipped == 0 && out.sequence_gaps == 0 {
            out.dashboard_evidence = dashboard::dashboard_evidence(&log);
        }
    }
    out
}

/// Compare a single USB endpoint's contiguous binary payload with the
/// GM II envelope. Never infer adapter identity or replay bytes.
#[uniffi::export]
pub fn inspect_stream(bytes: Vec<u8>) -> String {
    let mut pos = 0;
    let mut lines = vec![];
    let mut can = String::new();
    while pos < bytes.len() && lines.len() < 100000 {
        let raw = &bytes[pos..];
        if raw.len() < 16 {
            break;
        }
        let n = u16::from_le_bytes([raw[0], raw[1]]);
        if n < 12
            || n ^ 0x51e6 != u16::from_le_bytes([raw[2], raw[3]])
            || raw.len() < 4 + n as usize
        {
            break;
        }
        let body = &raw[4..4 + n as usize];
        let word = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
        let src = word(2);
        lines.push(format!(
            "{pos:08X}   {src:04X} → {:04X}   cmd {:04X}   seq {:04X}   {n} bytes",
            word(0),
            word(4),
            word(6)
        ));
        if word(4) == 9
            && word(0) == 0
            && matches!(src, 0x0501 | 0x0601)
            && body.len() >= 29
            && body[12..16] == [0; 4]
        {
            let size = word(20) as usize;
            let id = u32::from_be_bytes(body[24..28].try_into().unwrap());
            if (5..=12).contains(&size) && size + 24 == body.len() && id <= 0x7ff {
                let t = u32::from_le_bytes(body[16..20].try_into().unwrap()) as f64 / 1e6;
                let hex = body[28..]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<String>();
                can.push_str(&format!("({t:.6}) res{src:04X} {id:03X}#{hex}\n"));
            }
        }
        pos += n as usize + 4;
    }
    if pos != bytes.len() || lines.is_empty() {
        return format!(
            "Unrecognized, incomplete or oversized stream at offset {pos}. No compatibility inferred."
        );
    }
    let mut text = format!(
        "{} frames match GM II framing only. JLR compatibility unknown.\n{}",
        lines.len(),
        lines.join("\n")
    );
    if !can.is_empty() {
        text.push_str("\nCandidate classic CAN RX frames (unfiltered)\n");
        text.push_str(&can)
    }
    text
}

/// Find bit positions that remain constant within both pairs of captures
/// and differ between states. Unknown direction and meaning. Never replay.
pub fn correlations(logs: [String; 4]) -> Result<serde_json::Value, String> {
    use std::collections::BTreeMap;
    let mut frames = BTreeMap::new();
    for (i, log) in logs.iter().enumerate() {
        if log.len() > 262144 || log.trim().is_empty() {
            return Err("Use four nonempty raw candump logs up to 256 KiB each".into());
        }
        for line in log.lines() {
            let (_, key, b) = parse(line).ok_or("Expected raw candump lines")?;
            let stats = frames
                .entry((key, b.len()))
                .or_insert([(0usize, u64::MAX, 0u64); 4]);
            let mut buf = [0; 8];
            buf[..b.len()].copy_from_slice(&b);
            let v = u64::from_le_bytes(buf);
            stats[i].0 += 1;
            stats[i].1 &= v;
            stats[i].2 |= v;
        }
    }
    let mut hits = vec![];
    let mut compared = 0;
    for ((key, len), s) in frames {
        if s.iter().any(|r| r.0 < 3) {
            continue;
        }
        compared += 1;
        let stable = s.iter().fold(u64::MAX, |m, r| m & !(r.1 ^ r.2));
        let mask = stable & !(s[0].1 ^ s[2].1) & !(s[1].1 ^ s[3].1) & (s[0].1 ^ s[1].1);
        for i in 0..len * 8 {
            if mask & (1 << i) != 0 && hits.len() < 100 {
                hits.push(serde_json::json!({"source":key,"length":len,"byte_index":i/8,"bit_lsb0":i%8,"off":(s[0].1>>i)&1,"on":(s[1].1>>i)&1}))
            }
        }
    }
    Ok(
        serde_json::json!({"groups_compared":compared,"candidates":hits,"limit":100,"warning":"Correlation only. Check independently with negative controls and changed event order. Never infer a write or replay from a correlation."}),
    )
}

// Dedicated MCP grants carry only a complete, explicitly approved frame-zero
// scan. Parse every line, including anything the ordinary log viewer skips.
pub(crate) fn freeze_log(log: &str) -> bool {
    if log.len() > 4096 || !log.starts_with(SCAN_HEADER) {
        return false;
    }
    let a = analyze(log.into());
    let Some(meta) = a.scan_outcome.as_ref() else {
        return false;
    };
    if meta.operation != "freeze"
        || meta.incomplete
        || meta.cleanup_uncertain
        || a.skipped != 0
        || a.truncated
        || a.damaged != 0
        || !(2..=18).contains(&a.packets.len())
        || a.obd_frames.is_empty()
        || log.lines().count() != a.packets.len() + 1
    {
        return false;
    }
    let mut last = 0.;
    for line in log.lines().skip(1) {
        let Some((t, src, b)) = parse(line) else {
            return false;
        };
        if t < last
            || !matches!(src.as_str(), "hs0 7E8" | "hs0 7E9")
            || !matches!(b.as_slice(), [4..=7, 0x42, _, 0, ..])
        {
            return false;
        }
        last = t;
    }
    let mut packets = a.packets.iter().peekable();
    let mut missed = [0u8; 2];
    let result = crate::wire::freeze::plan(|pid| {
        let mut replies = std::collections::BTreeMap::new();
        while let Some(p) = packets.next_if(|p| p.bytes.starts_with(&[0x42, pid, 0])) {
            if replies
                .insert(p.source.clone(), p.bytes[3..].to_vec())
                .is_some()
            {
                return Err("Repeated frame reply".into());
            }
        }
        for (miss, source) in missed.iter_mut().zip(["hs0 7E8", "hs0 7E9"]) {
            *miss += u8::from(!replies.contains_key(source));
        }
        Ok(replies)
    });
    result.is_ok()
        && packets.next().is_none()
        && missed == [meta.missing_primary, meta.missing_secondary]
}
