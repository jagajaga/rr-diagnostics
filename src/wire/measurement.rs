//! An operator-selected 0x22 read. Addresses come from the compiled survey,
//! never from the log, the UI, or the SDD index. No DID sweep.
mod freeze;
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

const MAX_POLLS: usize = 30;
const LIMIT: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_millis(250);

#[derive(uniffi::Record, serde::Serialize, Debug)]
pub struct MonitorOption {
    pub key: u32,
    pub module: String,
    pub identifier: String,
    pub title: String,
    pub source: String,
    pub review: String,
}
struct Selection {
    route: Route,
    did: u16,
    size: u16,
    fields: Vec<Measurement>,
}

impl Selection {
    fn option(&self) -> MonitorOption {
        let f = &self.fields[0];
        let r = self.route.candidate();
        let bus = if self.route.bus.medium() {
            "MS-CAN 125 kbit/s · pins 3/11"
        } else {
            "HS-CAN 500 kbit/s · pins 6/14"
        };
        let title = if self.fields.len() == 1 {
            f.name.clone()
        } else {
            format!("{} (+{} fields)", f.name, self.fields.len() - 1)
        };
        let review = format!(
            "Isolated bench only · {bus}\n{} candidate · {} → {}\nRead VIN (22 F1 90) first. Only a matching year and engine allow 22 {:02X} {:02X} · up to {MAX_POLLS} reads in 60 s.\n{}\nSDD snapshot layout only. Live support and scaling are unverified. May wake modules and replace the session. Logs contain the VIN.",
            r.module,
            r.request_id,
            r.source,
            self.did >> 8,
            self.did & 255,
            self.fields
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        MonitorOption {
            key: f.key,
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
                let value = db
                    .series(
                        year,
                        engine,
                        m.key,
                        &packet.source,
                        false,
                        std::slice::from_ref(packet),
                    )
                    .first()
                    .and_then(|p| p.value)
                    .ok_or("Unexpected measurement layout")?;
                let unit = if m.unit == "int" || m.unit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", m.unit)
                };
                Ok(Reading {
                    time: packet.time,
                    source: packet.source.clone(),
                    signal: format!("{} {} · {}{unit}", m.module, m.identifier, m.name),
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
                let fields = unique_layout(fields, size)?;
                if id.len() != 4 || did == 0xf190 {
                    return None;
                }
                Some(Selection {
                    route,
                    did,
                    size,
                    fields,
                })
            })
            .collect()
    }
    fn selection(&self, year: u16, engine: &str, key: u32) -> Result<Selection, String> {
        self.selections(year, engine)
            .into_iter()
            .find(|s| s.fields[0].key == key)
            .ok_or_else(|| "No qualified SDD measurement for this profile and route".into())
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
    pub fn record_measurement(
        self: Arc<Self>,
        year: u16,
        engine: String,
        key: u32,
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
        if let Err(e) = self.selection(year, &engine, key) {
            return reject(e);
        }
        if !control.begin() {
            return reject("A fresh monitor control is required".into());
        }
        let mut result =
            crate::mongoose::capture(Mode::Measurement(self, year, engine, key, control), serial);
        result.log =
            crate::annotate_scan(result.log, result.note.clone(), "measurement".into(), year);
        result
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn quiet_after_read(&mut self) -> Result<(), String> {
        self.collect(50)?;
        if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
            return Err("Unexpected additional response or incomplete adapter data".into());
        }
        Ok(())
    }
    pub(super) fn measure(
        &mut self,
        db: &Sdd,
        year: u16,
        engine: &str,
        key: u32,
        control: &MonitorControl,
    ) -> Result<(), String> {
        let selected = db.selection(year, engine, key)?;
        let Route {
            bus,
            target,
            module,
        } = selected.route;
        let source = selected.route.candidate().source;
        control.check()?;
        self.start_raw(bus, false)?;
        self.power()?;
        self.add_filter(bus.channel(), &bus.filter(Some(target)))?;
        self.inbox.rx = Some(target.1);
        control.check()?;
        let data = self
            .read_module(bus, target, Read::Vin)?
            .ok_or("Missing module VIN. Measurement withheld.")?;
        self.quiet_after_read()?;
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
            "VIN match · {year} {engine} · {module} candidate · DID {:04X}",
            selected.did
        )
        .unwrap();
        let until = Instant::now() + LIMIT;
        let mut previous = None;
        for i in 0..MAX_POLLS {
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
            if !self.rx.is_empty() || !self.inbox.frames.is_empty() {
                return Err("Unexpected data before measurement request".into());
            }
            let bytes = self
                .read_module(bus, target, Read::Measurement(selected.did, selected.size))?
                .ok_or("Missing or negative measurement reply")?;
            self.quiet_after_read()?;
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
                "{module} · {}/{MAX_POLLS} replies · {} fields",
                i + 1,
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
        if a.damaged != 0
            || a.truncated
            || a.sequence_gaps != 0
            || !a.scan_outcome.as_ref().is_some_and(|s| {
                s.operation == "measurement"
                    && !s.incomplete
                    && !s.cleanup_uncertain
                    && s.unanswered_windows == 0
            })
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
        let [0x62, hi, lo, ..] = rest[0].bytes.as_slice() else {
            return vec![];
        };
        let did = u16::from_be_bytes([*hi, *lo]);
        let Some(s) = self
            .selections(p.year, &p.engine)
            .into_iter()
            .find(|s| s.did == did && s.route.candidate().source == first.source)
        else {
            return vec![];
        };
        let mut out = vec![];
        let mut last = None;
        for packet in rest {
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
    #[ignore = "requires the private SDD 169 index"]
    fn check_factory_monitor_choices() {
        let db = Sdd::open(std::env::var("RR_SDD_TEST_INDEX").unwrap());
        assert!(db.problem().is_empty());
        for p in crate::profiles() {
            let s = db.selections(p.year, &p.engine);
            let expected = match (p.year, p.engine.as_str()) {
                (2007..=2009, "3.6 TDV8") => (27, 42, 11),
                (2007..=2009, "4.2 V8 SC") => (40, 59, 11),
                (2007..=2009, "4.4 V8 AJ") => (41, 60, 11),
                (2010, "3.6 TDV8") => (24, 37, 8),
                (2011..=2012, "4.4 TDV8") => (29, 42, 8),
                (2010..=2012, "5.0 V8 SC") => (30, 49, 8),
                (2010..=2012, "5.0 V8") => (31, 50, 8),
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
