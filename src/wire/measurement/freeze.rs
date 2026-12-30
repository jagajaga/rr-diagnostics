//! Offline conversion of one DTC snapshot record. The identifier count is
//! explicit, but the length of each value depends on the selected ECU layout.
use crate::{FreezeFrame, Packet, Reading, Sdd};
use std::collections::BTreeMap;

#[uniffi::export]
impl Sdd {
    pub fn freeze_values(&self, vin: String, frame: FreezeFrame) -> Vec<Reading> {
        self.decode_freeze(&vin, &frame).unwrap_or_default()
    }
}

impl Sdd {
    fn decode_freeze(&self, vin: &str, frame: &FreezeFrame) -> Option<Vec<Reading>> {
        let count = usize::from(frame.count);
        // Every qualified field spans 1–4 payload bytes plus its two-byte DID.
        if !(1..=32).contains(&count)
            || !(3 * count..=6 * count).contains(&frame.data.len())
            || frame.record == 0xff
            || !frame.time.is_finite()
            || vin.len() != 17
            || !vin
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return None;
        }
        let profile = crate::identify(vin.into())?;
        let mut available = BTreeMap::new();
        for choice in self.selections(profile.year, &profile.engine) {
            if choice.route.candidate().source == frame.source
                && available.insert(choice.did, choice).is_some()
            {
                return None;
            }
        }

        // A complete MY07 RLM record combines two shared fields, two
        // module-wide fields and model-qualified status bits. Only admit
        // this exact layout offline. Never widen live 22 selections.
        if self.verified
            && profile.year == 2008
            && profile.engine == "3.6 TDV8"
            && frame.source == "hs0 18DAF12B"
            && frame.record == 0x10
            && count == 5
            && frame.data.len() == 20
            && [0, 6, 11, 14, 17]
                .iter()
                .enumerate()
                .all(|(i, &pos)| frame.data[pos..pos + 2] == [0xdd, i as u8])
        {
            let route = available.get(&0xdd03)?.route;
            if route.module != "RLM" {
                return None;
            }
            let rows = self.fields(profile.year, &profile.engine, "DD0");
            for (did, size, module) in [
                (0xdd00, 4, ""),
                (0xdd01, 3, "RLM"),
                (0xdd02, 1, "RLM"),
                (0xdd04, 1, ""),
            ] {
                let id = format!("{did:04X}");
                let mut matching = rows.iter().filter(|m| {
                    m.identifier == id && (m.module.is_empty() || m.module == route.module)
                });
                let mut m = matching.next()?.clone();
                if matching.next().is_some()
                    || m.module != module
                    || !m.group.is_empty()
                    || !m.engine.is_empty()
                    || !m.subtype.is_empty()
                    || m.length != size
                {
                    return None;
                }
                if module.is_empty() {
                    m.module = "Shared".into();
                }
                let fields = super::unique_layout(vec![m], size)?;
                if available
                    .insert(
                        did,
                        super::Selection {
                            route,
                            did,
                            size,
                            fields,
                            raw_count: false,
                        },
                    )
                    .is_some()
                {
                    return None;
                }
            }
        }

        let mut remaining = frame.data.as_slice();
        let mut values = Vec::new();
        for _ in 0..count {
            let did = u16::from_be_bytes(remaining.get(..2)?.try_into().ok()?);
            // Remove after use so duplicates and unknown widths abort the
            // entire record. Never search ahead for a recognizable identifier.
            let choice = available.remove(&did)?;
            let (field, rest) = remaining.split_at_checked(2 + usize::from(choice.size))?;
            remaining = rest;
            // Adapt just this DID to the shared 0x62 converter. The adapter
            // stays in memory and never enters the log or live signal series.
            let packet = Packet {
                source: frame.source.clone(),
                time: frame.time,
                bytes: [&[0x62][..], field].concat(),
                description: None,
            };
            values.extend(
                choice
                    .samples(self, profile.year, &profile.engine, &packet)
                    .ok()?,
            );
        }
        remaining.is_empty().then_some(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const VIN: &str = "SALLMAM738A123456";

    fn single() -> FreezeFrame {
        FreezeFrame {
            source: "hs0 18DAF110".into(),
            code: "P132B-22".into(),
            time: 0.125,
            status: 9,
            record: 1,
            count: 1,
            data: vec![5, 4, 0, 100],
        }
    }

    #[test]
    fn restrict_values_to_the_verified_route_and_profile() {
        let db = crate::sdd::test_monitor_library();
        let mut frame = single();
        let values = db.freeze_values(VIN.into(), frame.clone());
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].value, 10.);
        assert_eq!(values[0].time, frame.time);
        assert_eq!(values[0].source, frame.source);
        assert_eq!(values[0].signal, "PCM 0504 · Test flow g/s");
        let unverified: Sdd = serde_json::from_slice(&db.export_index()).unwrap();
        assert!(
            unverified
                .freeze_values(VIN.into(), frame.clone())
                .is_empty()
        );
        for vin in ["SALLMAM538A123456", "SALMF1E40AA123456", "unknown"] {
            assert!(db.freeze_values(vin.into(), frame.clone()).is_empty());
        }
        for source in ["ms0 18DAF110", "hs0 18DAF118", "hs0 7E8"] {
            frame.source = source.into();
            assert!(db.freeze_values(VIN.into(), frame.clone()).is_empty());
        }
        assert_eq!(db.freeze_values("SALMF1E40AA123456".into(), frame).len(), 1);
    }

    #[test]
    fn reject_incomplete_or_duplicate_records_without_partial_values() {
        let db = crate::sdd::test_monitor_library();
        let mut frame = single();
        for (count, data) in [
            (0, vec![5, 4, 0, 100]),
            (1, vec![5, 4, 0]),
            (1, vec![5, 4, 0, 100, 0]),
            (1, vec![5, 4, 0, 100, 2, 1, 5, 4, 0, 200]),
            (2, vec![5, 4, 0, 100, 5, 5, 0, 200]),
            (2, vec![5, 4, 0, 100, 5, 4, 0, 200]),
            (2, vec![5, 5, 0, 100, 5, 4, 0, 200]),
        ] {
            frame.count = count;
            frame.data = data;
            assert!(db.freeze_values(VIN.into(), frame.clone()).is_empty());
        }
        let mut invalid = single();
        invalid.record = 0xff;
        assert!(db.freeze_values(VIN.into(), invalid).is_empty());
    }

    #[test]
    #[ignore = "requires the private SDD 169 index"]
    fn check_factory_snapshot_fields() {
        let db = Sdd::open(std::env::var("RR_SDD_TEST_INDEX").unwrap());
        assert!(db.problem().is_empty());
        let a = crate::analyze(include_str!("../../../tests/fixtures/snapshot.log").into());
        assert!(a.samples.is_empty());
        assert_eq!(a.vins, [VIN]);
        assert_eq!(a.freeze_frames.len(), 1);
        let mut frame = a.freeze_frames.into_iter().next().unwrap();
        let values = db.freeze_values(VIN.into(), frame.clone());
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].value, 36.);
        assert_eq!(values[1].value, 72.);
        assert!(values[0].signal.starts_with("PCM 0504"));
        assert!(values[1].signal.starts_with("PCM 0505"));
        assert!(values.iter().all(|v| v.signal.ends_with("kg/h")));
        frame.data[5] = 4;
        assert!(db.freeze_values(VIN.into(), frame).is_empty());
    }

    #[test]
    #[ignore = "requires the private SDD 169 index"]
    fn check_factory_snapshot_rlm_shared_fields() {
        let db = Sdd::open(std::env::var("RR_SDD_TEST_INDEX").unwrap());
        let mut f = FreezeFrame {
            source: "hs0 18DAF12B".into(),
            count: 5,
            record: 16,
            data: vec![
                0xdd, 0, 0, 0, 0, 100, 0xdd, 1, 0, 1, 0, 0xdd, 2, 49, 0xdd, 3, 1, 0xdd, 4, 60,
            ],
            ..single()
        };
        let r = db.freeze_values(VIN.into(), f.clone());
        assert_eq!(r.len(), 6);
        assert_eq!(r[1].value, 256.);
        assert_eq!(r[2].value, 12.25);
        assert!(r[2].signal.starts_with("RLM DD02"));
        assert_eq!(r[3].state.as_deref(), Some("Yes"));
        assert_eq!(r[4].state.as_deref(), Some("No"));
        assert_eq!(r[5].value, 20.);
        assert!(
            db.selections(2008, "3.6 TDV8")
                .iter()
                .all(|v| v.route.module != "RLM" || !matches!(v.did, 0xdd00..=0xdd02 | 0xdd04))
        );
        assert!(
            db.freeze_values("SALLMAM739A123456".into(), f.clone())
                .is_empty()
        );
        f.record = 1;
        assert!(db.freeze_values(VIN.into(), f.clone()).is_empty());
        f.record = 16;
        f.data[18] = 3;
        assert!(db.freeze_values(VIN.into(), f).is_empty());
    }

    // Build one synthetic, reverse-order record per source from the verified
    // table. Different DID widths must not shift presentation of later fields.
    #[test]
    #[ignore = "requires the private SDD 169 index"]
    fn check_factory_snapshot_groups() {
        let db = Sdd::open(std::env::var("RR_SDD_TEST_INDEX").unwrap());
        assert!(db.problem().is_empty());
        let mut totals = (0, 0);
        for p in crate::profiles().into_iter().filter(|p| p.year >= 2007) {
            let engine = match p.engine.as_str() {
                "3.6 TDV8" => '7',
                "4.4 TDV8" => 'J',
                "4.4 V8 AJ" => '5',
                "4.2 V8 SC" => '3',
                "5.0 V8" => 'D',
                "5.0 V8 SC" => 'E',
                _ => panic!(),
            };
            let year = b"789ABC"[(p.year - 2007) as usize] as char;
            let vin = format!("SALLMAM{engine}3{year}A123456");
            let choices = db.selections(p.year, &p.engine);
            for route in crate::survey_routes(p.year) {
                let mut frame = FreezeFrame {
                    source: route.source,
                    count: 0,
                    data: vec![],
                    ..single()
                };
                let mut expected = Vec::new();
                for choice in choices
                    .iter()
                    .rev()
                    .filter(|c| c.route.module == route.module)
                {
                    frame.count += 1;
                    frame.data.extend(choice.did.to_be_bytes());
                    frame
                        .data
                        .resize(frame.data.len() + usize::from(choice.size), frame.count);
                    for field in &choice.fields {
                        expected.push(format!(
                            "{} {} · {}",
                            field.module,
                            field.identifier,
                            choice.label(field)
                        ));
                    }
                }
                if frame.count == 0 {
                    continue;
                }
                let values = db.freeze_values(vin.clone(), frame.clone());
                assert_eq!(values.len(), expected.len());
                for (value, label) in values.iter().zip(expected) {
                    assert!(value.signal.starts_with(&label));
                    assert_eq!(value.source, frame.source);
                }
                totals.0 += usize::from(frame.count);
                totals.1 += values.len();
                frame.data.pop();
                assert!(db.freeze_values(vin.clone(), frame).is_empty());
            }
        }
        assert_eq!(totals, (655, 967));
    }
}
