mod suspension;
pub use suspension::*;
mod configuration;
pub use configuration::*;
pub mod bridge;
mod sdd;
pub use sdd::*;
mod mongoose;
pub use mongoose::{AutoPower, AutoReading, automatic_power, automatic_read, three_faults};
pub use mongoose::{
    UsbTraceReview, activity_capture, inspect_usb_trace, protocol_capture, strategy_capture,
};
pub use mongoose::{dashboard_capture, inventory_capture};
mod wire;
pub use mongoose::{
    cal29_capture, emissions_capture, fault29_capture, freeze29_capture, readiness29_capture,
    telemetry29_capture, vin29_capture,
};
pub use wire::cal29::{cal29_log, vin29_log};
pub use wire::calibration::calibration_capture;
pub use wire::fault29::{fault29_log, fault29_report, fault29_summary};
pub use wire::freeze::freeze_capture;
pub use wire::obd29::readiness29_log;
pub use wire::{emissions_log, telemetry29_log};
#[uniffi::export]
pub fn calibration_log(log: String) -> bool {
    capture::calibration_log(&log)
}

#[uniffi::export]
pub fn freeze29_log(log: String) -> bool {
    if log.len() > 4096 {
        return false;
    }
    let Some((header, body)) = log.split_once('\n') else {
        return false;
    };
    let clean = ScanOutcome {
        operation: "freeze29".into(),
        ..Default::default()
    };
    header
        .strip_prefix("# rr-scan-v1 ")
        .is_some_and(|json| serde_json::to_string(&clean).is_ok_and(|expected| json == expected))
        && wire::freeze29::valid_rows(body)
}

#[uniffi::export]
pub fn freeze_log(log: String) -> bool {
    capture::freeze_log(&log)
}

pub use mongoose::{
    BoardCheck, BoardObservation, BoardReport, UsbBaseline, collect_usb, mongoose_bench,
    prepare_usb, watch_usb, watch_usb_until,
};
pub use mongoose::{
    VehicleCapture, address_capture, inspection_capture, jlr_capture, jlr_targets, media_capture,
    survey_capture,
};
use nusb::MaybeFuture;
pub use wire::{CandidateRoute, SurveyControl, media_routes, survey_routes};
pub use wire::{archive_capture, archive_review};
pub use wire::{extended_capture, extended_review};
pub use wire::{module_capture, module_review};
pub use wire::{snapshot_capture, snapshot_review};
pub use wire::{vehicle_match, vehicle_search, vin_search_routes};
mod advice;
pub use advice::*;
mod capture;
pub use capture::*;
pub use mongoose::{gateway_capture, monitor_capture};
mod gateway;
pub use gateway::gateway_review;
pub use mongoose::{body_capture, body_review, heater_capture, heater_review, record_networks};
pub use wire::timeline::{TimelineControl, TimelineInfo, TimelineProgress, TimelineReview};
pub use wire::{MAX_MONITOR_KEYS, MonitorControl, MonitorOption};
uniffi::setup_scaffolding!();

/// Inventory only. No configuration selection, claims, resets or endpoint writes.
#[uniffi::export]
pub fn usb_inventory() -> String {
    let devices = match nusb::list_devices().wait() {
        Ok(ds) => ds,
        Err(e) => return format!("USB enumeration failed: {e}"),
    };
    let mut lines = Vec::new();
    for d in devices {
        lines.push(format!(
            "{:04X}:{:04X}   revision {:04X}   class {:02X}   {} {}{}",
            d.vendor_id(),
            d.product_id(),
            d.device_version(),
            d.class(),
            d.manufacturer_string().unwrap_or(""),
            d.product_string().unwrap_or(""),
            mongoose::identity(d.vendor_id(), d.product_id())
        ));
        if (d.vendor_id(), d.product_id()) == (0x18e1, 0x0104) {
            lines.push(mongoose::serial_status());
        }
        for i in d.interfaces() {
            lines.push(format!(
                "    Interface {}   {:02X}/{:02X}/{:02X}",
                i.interface_number(),
                i.class(),
                i.subclass(),
                i.protocol()
            ))
        }
    }
    if lines.is_empty() {
        "No USB devices reported.".into()
    } else {
        lines.join("\n")
    }
}

#[uniffi::export]
pub fn lookup(query: String) -> Vec<String> {
    let q = query.trim().to_ascii_uppercase();
    let mut list = Vec::new();
    for c in include_str!("../data/tdv8.txt")
        .lines()
        .filter(|c| c.starts_with(&q))
    {
        let area = match &c[..5] {
            "P132B" => "Turbo A control performance",
            "P132C" => "Turbo A control voltage",
            "P132A" => "Turbo A control electrical",
            "P132D" => "Turbo B control electrical",
            "P132F" => "Turbo B control voltage",
            "P0236" | "P0237" | "P0238" => "Boost sensor A",
            "P0240" | "P0241" | "P0242" => "Boost sensor B",
            "P132E" => "Turbo B control performance",
            "P0401" => "Low EGR A flow",
            "P0402" => "High EGR A flow",
            "P006A" => "Manifold pressure / airflow correlation",
            "P0087" => "Low rail pressure",
            "P0088" => "High rail pressure",
            "P0089" => "Fuel pressure regulation",
            "P0001" | "P0003" | "P0004" => "Fuel volume control circuit",
            "P0047" | "P0048" => "Boost control A circuit",
            "P004C" | "P004D" => "Boost control B circuit",
            "P0101" | "P0102" | "P0103" => "Air mass sensor A",
            "P0117" | "P0118" => "Coolant temperature input",
            "P0335" | "P0336" => "Crank position signal",
            "P0340" | "P0341" => "Cam position signal",
            _ => "ECM reference",
        };
        list.push(format!("{c}   {area}  ·  L320 3.6 TDV8 cross-reference"));
    }
    for c in ["C1A20-64", "C1130-7A", "C1131-92", "C1A27-14", "C1A27-12"] {
        if c.starts_with(&q) {
            list.push(format!(
                "{c}   Ride level / compressor  ·  LTB00269, verify VIN applicability"
            ))
        }
    }
    list
}

#[derive(uniffi::Record, Clone, Debug, serde::Serialize)]
pub struct Profile {
    pub year: u16,
    pub engine: String,
    pub network: String,
    pub dpf: bool,
}

#[uniffi::export]
pub fn profiles() -> Vec<Profile> {
    let mut list = vec![];
    for year in 2002..=2012 {
        let engines: &[&str] = match year {
            2002..=2005 => &["3.0 Td6", "4.4 V8 BMW"],
            2006 => &["3.0 Td6", "4.4 V8 AJ", "4.2 V8 SC"],
            2007..=2009 => &["3.6 TDV8", "4.4 V8 AJ", "4.2 V8 SC"],
            2010 => &["3.6 TDV8", "5.0 V8", "5.0 V8 SC"],
            _ => &["4.4 TDV8", "5.0 V8", "5.0 V8 SC"],
        };
        for engine in engines {
            let network = match year {
                2002..=2004 => {
                    "Early architecture · DS2 and KWP recordings · no active legacy reads"
                }
                2005 => "Transition year · verify CAN and legacy modules by VIN",
                2006 => "MY06 or MY07 · confirm module routing by VIN and build",
                2007..=2009 => "Mixed networks · 500 and 125 kbit/s CAN · legacy modules possible",
                _ => "Late architecture · 11-bit CAN diagnostics · verify equipment by VIN",
            };
            list.push(Profile {
                year,
                engine: engine.to_string(),
                network: network.into(),
                dpf: false,
            })
        }
    }
    list
}

/// Rimmer Bros L322 catalogue, vehicle identification. No check digit validation.
#[uniffi::export]
pub fn identify(vin: String) -> Option<Profile> {
    let vin = vin.trim().to_ascii_uppercase();
    let b = vin.as_bytes();
    if b.len() != 17
        || !b
            .iter()
            .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase() && !b"IOQ".contains(c))
        || b[10] != b'A'
        || !b[11..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let code = if vin.starts_with("SALLMA")
        && matches!(b[6], b'M' | b'K')
        && matches!(b[8], b'3' | b'4')
    {
        b[7]
    } else if vin.starts_with("SALM") && b[5] == b'1' && b[7] == b'4' {
        b[6]
    } else {
        return None;
    };
    let year = 2002 + b"23456789ABC".iter().position(|c| *c == b[9])? as u16;
    let name = match code {
        b'A' | b'B' => "4.4 V8 BMW",
        b'C' => "3.0 Td6",
        b'5' => "4.4 V8 AJ",
        b'3' | b'4' => "4.2 V8 SC",
        b'2' | b'7' => "3.6 TDV8",
        b'D' => "5.0 V8",
        b'E' => "5.0 V8 SC",
        b'H' | b'J' => "4.4 TDV8",
        _ => return None,
    };
    let mut p = profiles()
        .into_iter()
        .find(|p| p.year == year && p.engine == name)?;
    p.dpf = matches!(code, b'7' | b'J');
    Some(p)
}

#[uniffi::export]
pub fn usb_descriptors(id: String) -> String {
    let Ok(ds) = nusb::list_devices().wait() else {
        return "USB enumeration failed".into();
    };
    let mut out = String::new();
    for d in ds.filter(|d| {
        format!("{:04X}:{:04X}", d.vendor_id(), d.product_id()) == id.trim().to_ascii_uppercase()
    }) {
        out.push_str(&format!("{} revision {:04X}\n", id, d.device_version()));
        match d.open().wait() {
            Ok(dev) => {
                for config in dev.configurations() {
                    for i in config.interface_alt_settings() {
                        out.push_str(&format!(
                            "Interface {} class {:02X}/{:02X}/{:02X}\n",
                            i.interface_number(),
                            i.class(),
                            i.subclass(),
                            i.protocol()
                        ));
                        for e in i.endpoints() {
                            out.push_str(&format!(
                                "    {:02X} {:?} max {} bytes\n",
                                e.address(),
                                e.transfer_type(),
                                e.max_packet_size()
                            ))
                        }
                    }
                }
            }
            Err(e) => out.push_str(&format!("Descriptor access failed: {e}\n")),
        }
    }
    if out.is_empty() {
        "No device matches. Use VVVV:PPPP from Scan USB.".into()
    } else {
        out
    }
}

#[derive(uniffi::Record)]
pub struct Charts {
    pub url: String,
    pub codes: Vec<String>,
}
#[uniffi::export]
pub fn charts(year: u16, engine: String, query: String) -> Option<Charts> {
    let q = query.trim().to_ascii_uppercase();
    let prefix = format!("{year}|{engine}|");
    for line in include_str!("../data/lm.txt").lines() {
        if let Some(tail) = line.strip_prefix(&prefix) {
            let (url, entries) = tail.split_once('|')?;
            return Some(Charts {
                url: url.into(),
                codes: entries
                    .split_ascii_whitespace()
                    .filter(|c| c.starts_with(&q))
                    .map(str::to_string)
                    .collect(),
            });
        }
    }
    None
}
