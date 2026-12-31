//! Operator-selected 0x22 reads. Addresses come from the compiled survey,
//! never from the log, the UI, or the SDD index. No DID sweep.
mod freeze;
pub(crate) mod grant;
use super::{
    Link, Mode, MonitorControl, Pipe,
    jlr::Read,
    survey::{Route, plan},
};
use crate::{Measurement, Packet, Reading, Sdd, VehicleCapture};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MAX_MONITOR_KEYS: usize = 6;
const MAX_POLLS: usize = 30;

// Keep the same overall request budget and never schedule a partial round.
fn poll_count(width: usize) -> usize {
    MAX_POLLS / width * width
}
const LIMIT: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_millis(250);

#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct MonitorOption {
    pub key: u32,
    pub module: String,
    pub identifier: String,
    pub title: String,
    pub raw_count: bool,
    pub source: String,
    pub review: String,
}
struct Selection {
    route: Route,
    did: u16,
    size: u16,
    fields: Vec<Measurement>,
    raw_count: bool,
}

fn review(items: &[Selection]) -> String {
    let first = &items[0];
    let route = first.route.candidate();
    let bus = if first.route.bus.medium() {
        "MS-CAN 125 kbit/s · pins 3/11"
    } else {
        "HS-CAN 500 kbit/s · pins 6/14"
    };
    let mut text = format!(
        "Isolated bench only · {bus}\n{} candidate · {} → {}\nRead VIN (22 F1 90) first. Year and engine must match. ",
        route.module, route.request_id, route.source
    );
    let count = poll_count(items.len());
    if items.len() > 1 {
        writeln!(
            text,
            "Up to {} rounds ({count} reads in 60 s). Each reply has its own timestamp.",
            count / items.len()
        )
        .unwrap();
    } else {
        writeln!(text, "Up to {count} reads in 60 s.").unwrap();
    }
    for item in items {
        let names = item
            .fields
            .iter()
            .map(|f| item.label(f))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            text,
            "{:04X} (22 {:02X} {:02X}) · {names}",
            item.did,
            item.did >> 8,
            item.did & 255
        )
        .unwrap();
    }
    if items.iter().any(|s| s.raw_count) {
        text.push_str(
            "A raw count preserves unsigned bytes only. Sign and physical units are unknown.\n",
        );
    }
    text.push_str("SDD snapshot layouts only. Live support and scaling are unverified. May wake modules and replace the session. Logs contain the VIN.");
    text
}

impl Selection {
    fn label(&self, f: &Measurement) -> String {
        if self.raw_count {
            format!("raw count ({}-bit) · {}", self.size * 8, f.name)
        } else {
            f.name.clone()
        }
    }

    fn option(&self) -> MonitorOption {
        let f = &self.fields[0];
        let r = self.route.candidate();
        let title = if self.fields.len() == 1 {
            self.label(f)
        } else {
            format!("{} (+{} fields)", f.name, self.fields.len() - 1)
        };
        let review = review(std::slice::from_ref(self));
        MonitorOption {
            key: f.key,
            raw_count: self.raw_count,
            module: r.module,
            identifier: f.identifier.clone(),
            title,
            source: r.source,
            review,
        }
    }

    fn samples(
        &self,
        db: &Sdd,
        year: u16,
        engine: &str,
        packet: &Packet,
    ) -> Result<Vec<Reading>, String> {
        self.fields
            .iter()
            .map(|m| {
                let series = db.series(
                    year,
                    engine,
                    m.key,
                    &packet.source,
                    false,
                    std::slice::from_ref(packet),
                );
                let [point] = series.as_slice() else {
                    return Err("Unexpected measurement layout".into());
                };
                let value = match (self.raw_count, point.value) {
                    (true, None) if point.state.is_none() => f64::from(point.raw),
                    (false, Some(value)) => value,
                    _ => return Err("Unexpected measurement conversion".into()),
                };
                let unit = if m.unit == "int" || m.unit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", m.unit)
                };
                Ok(Reading {
                    state: point.state.clone(),
                    time: packet.time,
                    source: packet.source.clone(),
                    signal: format!("{} {} · {}{unit}", m.module, m.identifier, self.label(m)),
                    value,
                })
            })
            .collect()
    }
}

impl Sdd {
    fn selections(&self, year: u16, engine: &str) -> Vec<Selection> {
        if !self.verified || !(2007..=2012).contains(&year) {
            return vec![];
        }
        let routes = plan(year);
        let mut groups = BTreeMap::new();
        for f in self.qualified_fields(year, engine) {
            groups
                .entry((f.module.clone(), f.identifier.clone()))
                .or_insert_with(Vec::new)
                .push(f);
        }
        groups
            .into_iter()
            .filter_map(|((module, id), fields)| {
                let mut candidates = routes.iter().filter(|r| r.module == module);
                let route = *candidates.next()?;
                if candidates.next().is_some() {
                    return None;
                }
                let did = u16::from_str_radix(&id, 16).ok()?;
                let size = fields.first()?.length;
                // Exactly one qualified row, never a partial or conflicting map.
                let raw_count = fields.len() == 1 && self.full_width_map(&fields[0]);
                let fields = if raw_count {
                    fields
                } else {
                    unique_layout(fields, size)?
                };
                if id.len() != 4 || did == 0xf190 {
                    return None;
                }
                Some(Selection {
                    route,
                    raw_count,
                    did,
                    size,
                    fields,
                })
            })
            .collect()
    }
    pub fn monitor_dids(&self, year: u16, engine: &str, keys: &[u32]) -> Result<Vec<u16>, String> {
        Ok(self
            .resolve_monitor(year, engine, keys)?
            .iter()
            .map(|s| s.did)
            .collect())
    }

    fn resolve_monitor(
        &self,
        year: u16,
        engine: &str,
        keys: &[u32],
    ) -> Result<Vec<Selection>, String> {
        if !(1..=MAX_MONITOR_KEYS).contains(&keys.len()) {
            return Err("Select one to six readings on one module".into());
        }
        let mut options = self.selections(year, engine);
        let mut items: Vec<Selection> = Vec::with_capacity(keys.len());
        for &key in keys {
            let index = options
                .iter()
                .position(|s| s.fields[0].key == key)
                .ok_or("Select distinct qualified SDD measurements for this profile")?;
            let item = options.swap_remove(index);
            // selections() already requires one unambiguous route per module.
            if items
                .iter()
                .any(|s| s.did == item.did || s.route.module != item.route.module)
            {
                return Err("Choose distinct identifiers on the same module".into());
            }
            items.push(item);
        }
        Ok(items)
    }
}
#[uniffi::export]
impl Sdd {
    pub fn monitor_options(&self, year: u16, engine: String) -> Vec<MonitorOption> {
        self.selections(year, &engine)
            .iter()
            .map(Selection::option)
            .collect()
    }
    pub fn monitor_review(&self, year: u16, engine: String, keys: Vec<u32>) -> Option<String> {
        Some(review(&self.resolve_monitor(year, &engine, &keys).ok()?))
    }
    pub fn record_measurement(
        self: Arc<Self>,
        year: u16,
        engine: String,
        key: u32,
        serial: bool,
        confirmed: bool,
        control: Arc<MonitorControl>,
    ) -> VehicleCapture {
        self.record_measurements(year, engine, vec![key], serial, confirmed, control)
    }
    pub fn record_measurements(
        self: Arc<Self>,
        year: u16,
        engine: String,
        keys: Vec<u32>,
        serial: bool,
        confirmed: bool,
        control: Arc<MonitorControl>,
    ) -> VehicleCapture {
        let reject = |note| VehicleCapture {
            note,
            log: String::new(),
        };
        if !confirmed {
            return reject("Explicit operator confirmation required".into());
        }
        let mut dids = match self.monitor_dids(year, &engine, &keys) {
            Ok(ids) => ids,
            Err(e) => return reject(e),
        };
        if dids.len() == 1 {
            dids.clear(); // Keep the original one-identifier log format.
        }
        if !control.begin() {
            return reject("A fresh monitor control is required".into());
        }
        let mut result =
            crate::mongoose::capture(Mode::Measurement(self, year, engine, keys, control), serial);
        result.log = crate::capture::annotate_with_plan(
            result.log,
            &result.note,
            "measurement".into(),
            year,
            dids,
        );
        result
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn measure(
        &mut self,
        db: &Sdd,
        year: u16,
        engine: &str,
        keys: &[u32],
        control: &MonitorControl,
    ) -> Result<(), String> {
        let items = db.resolve_monitor(year, engine, keys)?;
        let first = &items[0];
        let Route {
            bus,
            target,
            module,
        } = first.route;
        let source = first.route.candidate().source;
        control.check()?;
        self.start_raw(bus, false)?;
        self.power()?;
        self.add_filter(bus.channel(), &bus.filter(Some(target)))?;
        self.inbox.rx = Some(target.1);
        control.check()?;
        // The reference PCM declared the seven trailing zeros as part of
        // F190. Keep the four frames and validate the profile before polling.
        let vin_read = if year == 2008
            && engine == "3.6 TDV8"
            && module == "PCM"
            && source == "hs0 18DAF110"
        {
            Read::SurveyVin2008
        } else {
            Read::Vin
        };
        let data = self
            .read_module(bus, target, vin_read)?
            .ok_or("Missing module VIN. Measurement withheld.")?;
        let vin = std::str::from_utf8(&data[3..]).map_err(|_| "Invalid VIN bytes")?;
        if !vin
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            || !crate::identify(vin.into()).is_some_and(|p| p.year == year && p.engine == engine)
        {
            return Err("VIN and selected year or engine disagree. Measurement withheld.".into());
        }
        writeln!(
            self.journal,
            "VIN match · {year} {engine} · {module} candidate · DID {}",
            items
                .iter()
                .map(|s| format!("{:04X}", s.did))
                .collect::<Vec<_>>()
                .join(" → ")
        )
        .unwrap();
        let until = Instant::now() + LIMIT;
        let mut previous = None;
        let polls = poll_count(items.len());
        for i in 0..polls {
            let selected = &items[i % items.len()];
            control.check()?;
            if !cfg!(test) {
                let ready = Instant::now() + INTERVAL;
                while Instant::now() < ready {
                    control.check()?;
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            self.power()?;
            control.check()?;
            if Instant::now() >= until {
                return Err("Measurement time limit reached".into());
            }
            let bytes = self
                .read_module(bus, target, Read::Measurement(selected.did, selected.size))?
                .ok_or("Missing or negative measurement reply")?;
            let stamp = self.inbox.timestamp;
            if previous.is_some_and(|last| last >= stamp) {
                return Err("Repeated or reversed adapter time".into());
            }
            previous = Some(stamp);
            let packet = Packet {
                time: f64::from(stamp) / 1e6,
                source: source.clone(),
                bytes,
                description: None,
            };
            control.publish(selected.samples(db, year, engine, &packet)?);
            writeln!(
                self.journal,
                "{module} · {}/{polls} replies · {:04X} · {} fields",
                i + 1,
                selected.did,
                selected.fields.len()
            )
            .unwrap();
        }
        self.inbox.rx = None;
        self.remove_filter(bus.channel())
    }
}

// Compare masks in payload coordinates after applying the profile. A repeated
// equivalent definition is harmless. Different meanings for one bit are not.
fn unique_layout(rows: Vec<Measurement>, size: u16) -> Option<Vec<Measurement>> {
    if !(1..=4).contains(&size) {
        return None;
    }
    let mut result: Vec<Measurement> = vec![];
    let mut occupied = 0u32;
    for f in rows {
        if f.length != size
            || !f.warning.is_empty()
            || f.name.is_empty()
            || f.start < 0
            || f.end < f.start
            || f.end >= size as i16
            || f.mask == 0
        {
            return None;
        }
        let width = (f.end - f.start + 1) as u32 * 8;
        if u32::from(f.shift) + 32 - f.mask.leading_zeros() > width {
            return None;
        }
        if result.iter().any(|p| {
            p.name == f.name
                && p.start == f.start
                && p.end == f.end
                && p.mask == f.mask
                && p.shift == f.shift
                && p.converter == f.converter
                && p.unit == f.unit
        }) {
            continue;
        }
        let bits = f.mask << (8 * (size as i16 - 1 - f.end) as u32 + u32::from(f.shift));
        if occupied & bits != 0 || result.iter().any(|p| p.name == f.name) {
            return None;
        }
        occupied |= bits;
        result.push(f);
    }
    (!result.is_empty()).then_some(result)
}

impl Sdd {
    // Reconstruct from the actual response bytes, never from saved values.
    // Log metadata is advisory and never authorizes a transmission.
    pub fn recorded_monitor(&self, a: &crate::Analysis) -> Vec<Reading> {
        let Some(meta) = &a.scan_outcome else {
            return vec![];
        };
        if a.damaged != 0
            || a.truncated
            || a.sequence_gaps != 0
            || meta.operation != "measurement"
            || meta.incomplete
            || meta.cleanup_uncertain
            || meta.unanswered_windows != 0
            || !(2..=256).contains(&a.packets.len())
        {
            return vec![];
        }
        let [vin] = a.vins.as_slice() else {
            return vec![];
        };
        let Some(p) = crate::identify(vin.clone()) else {
            return vec![];
        };
        // An interim 78 on service 22 can precede either the VIN or the reading.
        // Never skip any other refusal or a trailing pending response.
        let pending = |p: &Packet| p.bytes == [0x7f, 0x22, 0x78];
        if a.packets.iter().any(|p| p.source != a.packets[0].source)
            || a.packets.last().is_some_and(pending)
        {
            return vec![];
        }
        let replies: Vec<_> = a.packets.iter().filter(|p| !pending(p)).collect();
        if !(2..=MAX_POLLS + 1).contains(&replies.len()) {
            return vec![];
        }
        let (first, rest) = replies.split_first().unwrap();
        if !first.bytes.starts_with(&[0x62, 0xf1, 0x90]) || &first.bytes[3..] != vin.as_bytes() {
            return vec![];
        }
        let order = &meta.monitor_dids;
        // Preserve the single-identifier log format. Never infer a new
        // recording plan from a mixture of otherwise plausible replies.
        let legacy;
        let order = if !order.is_empty() {
            if !(2..=MAX_MONITOR_KEYS).contains(&order.len())
                || rest.len() != poll_count(order.len())
            {
                return vec![];
            }
            order.as_slice()
        } else {
            let [0x62, hi, lo, ..] = rest[0].bytes.as_slice() else {
                return vec![];
            };
            legacy = [u16::from_be_bytes([*hi, *lo])];
            &legacy
        };
        let options = self.selections(p.year, &p.engine);
        let mut items: Vec<&Selection> = vec![];
        for &did in order {
            let mut candidates = options
                .iter()
                .filter(|s| s.did == did && s.route.candidate().source == first.source);
            let Some(item) = candidates.next() else {
                return vec![];
            };
            if candidates.next().is_some()
                || items
                    .iter()
                    .any(|s| s.did == did || s.route.module != item.route.module)
            {
                return vec![];
            }
            items.push(item);
        }
        let mut out = vec![];
        let mut last = None;
        for (packet, s) in rest.iter().zip(items.iter().cycle()) {
            if !packet.time.is_finite() || last.is_some_and(|t| t >= packet.time) {
                return vec![];
            }
            last = Some(packet.time);
            let Ok(values) = s.samples(self, p.year, &p.engine, packet) else {
                return vec![];
            };
            out.extend(values);
        }
        out
    }
}
#[uniffi::export]
impl Sdd {
    pub fn reopen_measurement(&self, log: String) -> crate::Analysis {
        let mut a = crate::analyze(log);
        let samples = self.recorded_monitor(&a);
        if !samples.is_empty() {
            a.samples = samples
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contradictory_layouts_and_untrusted_indexes_are_withheld() {
        let db = crate::sdd::test_monitor_library();
        let f = db.qualified_fields(2008, "3.6 TDV8")[0].clone();
        assert_eq!(
            unique_layout(vec![f.clone(), f.clone()], 2).unwrap().len(),
            1
        );
        let mut conflict = f.clone();
        conflict.name = "Contradiction".into();
        conflict.end = 0;
        conflict.mask = 1;
        assert!(unique_layout(vec![f.clone(), conflict.clone()], 2).is_none());
        let mut other = f.clone();
        other.mask = 1;
        assert_eq!(unique_layout(vec![other, conflict], 2).unwrap().len(), 2);
        {
            let mut bad = f;
            bad.warning = "uncertain".into();
            assert!(unique_layout(vec![bad], 2).is_none());
        }
        let forged: Sdd = serde_json::from_slice(&db.export_index()).unwrap();
        assert!(forged.monitor_options(2008, "3.6 TDV8".into()).is_empty());
        assert!(
            db.clone()
                .record_measurement(2008, "3.6 TDV8".into(), 0, false, false, Arc::default())
                .note
                .contains("confirmation")
        );
        let control = Arc::new(MonitorControl::default());
        control.stop();
        assert!(
            db.record_measurement(2008, "3.6 TDV8".into(), 0, false, true, control)
                .note
                .contains("fresh")
        );
    }

    #[test]
    fn restore_only_one_clean_matched_series() {
        let db = crate::sdd::test_monitor_library();
        let vin = include_str!("../../tests/survey.log")
            .lines()
            .take(3)
            .collect::<Vec<_>>()
            .join("\n");
        let body = format!(
            "{vin}\n(0.35) hs0 18DAF110#0562050400640000\n(0.62) hs0 18DAF110#0562050400C80000\n"
        );
        let log = crate::annotate_scan(
            body.clone(),
            "5 received frames".into(),
            "measurement".into(),
            2008,
        );
        let a = db.reopen_measurement(log.clone());
        assert_eq!(
            a.samples.iter().map(|s| s.value).collect::<Vec<_>>(),
            vec![10., 20.]
        );
        let with_pending = log.replace("(0.35)", "(0.30) hs0 18DAF110#037F227800000000\n(0.35)");
        assert_eq!(db.reopen_measurement(with_pending.clone()).samples.len(), 2);
        for bad in [
            with_pending.replace("7F2278", "7F2231"),
            format!("{log}(0.66) hs0 18DAF110#037F227800000000\n"),
            body,
            log.replace("measurement", "monitor"),
            log.replace("18DAF110", "18DAF118"),
            log.replace("050400C8", "050500C8"),
            log.replace("(0.62)", "(0.35)"),
            log.replace("incomplete\":false", "incomplete\":true"),
            log.replace("53414C", "53414D"),
            format!("{log}junk\n"),
        ] {
            assert_ne!(bad, log);
            assert!(db.reopen_measurement(bad).samples.is_empty());
        }
    }

    #[test]
    fn interleaved_log_requires_the_whole_ordered_plan() {
        let db = Sdd::test_group_library();
        let log = include_str!("../../tests/fixtures/interleaved.log");
        let body = log.split_once('\n').unwrap().1;
        let annotated = crate::capture::annotate_with_plan(
            body.into(),
            "33 received frames",
            "measurement".into(),
            2008,
            vec![0x0504, 0x0505],
        );
        assert_eq!(annotated, log);
        let sample = db.reopen_measurement(annotated);
        assert_eq!(sample.samples.len(), 30);
        for (i, r) in sample.samples.iter().enumerate() {
            assert!(r.signal.contains(if i % 2 == 0 { "0504" } else { "0505" }));
            assert_eq!(r.value, 10. + i as f64);
            assert!((r.time - (0.35 + i as f64 * 0.30)).abs() < 1e-8);
        }
        let interim = log.replace("(0.65)", "(0.62) hs0 18DAF110#037F227800000000\n(0.65)");
        assert_eq!(db.reopen_measurement(interim.clone()).samples.len(), 30);
        for bad in [
            log.replace("1284,1285", "1285,1284"),
            log.replace("1284,1285", "1284,1284"),
            log.replace("1284,1285", "1284"),
            log.replace("1284,1285", "1284,1285,1,2,3,4,5"),
            log.replace("1284,1285", "1284,61840"),
            log.replace("measurement", "inspection"),
            log.replace(r#""monitor_dids":[1284,1285],"#, ""),
            log.replace(
                r#""cleanup_uncertain":false"#,
                r#""cleanup_uncertain":true"#,
            ),
            log.replace(r#""incomplete":false"#, r#""incomplete":true"#),
            log.replacen("0505006E", "0504006E", 1),
            log.replacen("18DAF110#05620505", "18DAF118#05620505", 1),
            log.replace("(0.65)", "(0.35)"),
            log.replace("05620505", "04620505"),
            interim.replace("7F2278", "7F2231"),
            log.lines().take(32).collect::<Vec<_>>().join("\n"),
            log.lines().take(31).collect::<Vec<_>>().join("\n"),
            format!("{log}(9.35) hs0 18DAF110#0562050400640000\n"),
        ] {
            assert_ne!(bad, log);
            assert!(
                db.reopen_measurement(bad.clone()).samples.is_empty(),
                "{bad}"
            );
        }
    }

    #[test]
    fn review_and_confirmation_match_the_order_of_the_reads() {
        let db = Sdd::test_group_library();
        let keys = vec![2, 0];
        let text = db
            .monitor_review(2008, "3.6 TDV8".into(), keys.clone())
            .unwrap();
        assert!(text.contains("15 rounds (30 reads"));
        assert!(text.find("22 05 05").unwrap() < text.find("22 05 04").unwrap());
        for invalid in [
            vec![],
            vec![0, 0],
            vec![0, 8],
            vec![0, 1],
            vec![0, 2, 3, 4, 5, 6, 7],
        ] {
            assert!(
                db.monitor_review(2008, "3.6 TDV8".into(), invalid)
                    .is_none()
            );
        }
        let control = Arc::new(MonitorControl::default());
        let result =
            db.record_measurements(2008, "3.6 TDV8".into(), keys, false, false, control.clone());
        assert!(result.log.is_empty() && result.note.contains("confirmation"));
        assert!(control.begin());
    }

    #[test]
    #[ignore = "requires the private SDD 169 index"]
    fn check_factory_monitor_choices() {
        let db = Sdd::open(std::env::var("RR_SDD_TEST_INDEX").unwrap());
        assert!(db.problem().is_empty());
        for p in crate::profiles() {
            let s = db.selections(p.year, &p.engine);
            let expected = match (p.year, p.engine.as_str()) {
                (2007..=2009, "3.6 TDV8") => (30, 45, 11),
                (2007..=2009, "4.2 V8 SC") => (43, 62, 11),
                (2007..=2009, "4.4 V8 AJ") => (44, 63, 11),
                (2010, "3.6 TDV8") => (27, 40, 8),
                (2011..=2012, "4.4 TDV8") => (32, 45, 8),
                (2010..=2012, "5.0 V8 SC") => (35, 54, 8),
                (2010..=2012, "5.0 V8") => (36, 55, 8),
                _ => (0, 0, 0),
            };
            let modules = s
                .iter()
                .map(|v| v.route.module)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(
                (
                    s.len(),
                    s.iter().map(|r| r.fields.len()).sum::<usize>(),
                    modules.len()
                ),
                expected,
                "{} {}",
                p.year,
                p.engine
            );
            for v in s {
                if p.engine == "4.4 TDV8" && v.route.module == "TCM" {
                    assert_ne!(v.did, 0xdd02)
                }
                let opt = v.option();
                let mut bytes = vec![0x62, (v.did >> 8) as u8, v.did as u8];
                bytes.resize(v.size as usize + 3, 0);
                let packet = Packet {
                    time: 1.,
                    source: opt.source,
                    bytes,
                    description: None,
                };
                assert_eq!(
                    v.samples(&db, p.year, &p.engine, &packet).unwrap().len(),
                    v.fields.len()
                );
            }
        }
    }
}
