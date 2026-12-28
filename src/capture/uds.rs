//! Summarize received UDS packets only. A bus address is never proof of ECU identity.
use super::Analysis;
use std::collections::BTreeMap;

#[derive(Default, Debug, serde::Serialize, uniffi::Record)]
pub struct UdsSource {
    pub source: String,
    pub module_candidate: Option<String>,
    pub vin_reply: bool,
    pub fault_reply_count: u32,
    pub last_record_count: Option<u32>,
    pub status_availability: Option<u8>,
    pub last_negative: Option<String>,
    pub negative_count: u32,
}

pub(super) fn summarize(a: &Analysis) -> Vec<UdsSource> {
    let mut sources = BTreeMap::<&str, UdsSource>::new();
    for p in &a.packets {
        if p.description.is_none()
            || p.source.starts_with("K-line ")
            || p.source.starts_with("DS2 ")
            || p.source.starts_with("I-bus ")
        {
            continue;
        }
        let entry = || UdsSource {
            source: p.source.clone(),
            ..Default::default()
        };
        match p.bytes.as_slice() {
            [0x62, 0xf1, 0x90, ..] => {
                sources.entry(&p.source).or_insert_with(entry).vin_reply = true
            }
            [0x59, 2, availability, rest @ ..] if rest.len() % 4 == 0 => {
                let row = sources.entry(&p.source).or_insert_with(entry);
                row.fault_reply_count += 1;
                row.last_record_count = Some((rest.len() / 4) as u32);
                row.status_availability = Some(*availability);
            }
            [0x62, 0xf1, low, ..] if super::parts::role(0xf100 | u16::from(*low)).is_some() => {
                sources.entry(&p.source).or_insert_with(entry);
            }
            [0x59, 3 | 4 | 6, ..] => {
                sources.entry(&p.source).or_insert_with(entry);
            }
            [0x7f, sid @ (0x19 | 0x22), nrc] => {
                let row = sources.entry(&p.source).or_insert_with(entry);
                row.last_negative = Some(format!("{sid:02X} · NRC {nrc:02X}"));
                row.negative_count += 1;
            }
            _ => {}
        }
    }
    if !a.vin_search.as_ref().is_some_and(|r| r.profile.is_none())
        && let [vin] = a.vins.as_slice()
        && let Some(profile) = crate::identify(vin.clone())
    {
        for route in crate::survey_routes(profile.year)
            .into_iter()
            .chain(crate::media_routes(profile.year))
        {
            if let Some(row) = sources.get_mut(route.source.as_str())
                && row.vin_reply
            {
                row.module_candidate = Some(route.module);
            }
        }
    }
    sources.into_values().collect()
}

/// A 59 04 response header and its remaining bytes. The timestamp is the
/// receipt of the final packet, never the time at which the fault was set.
#[derive(Clone, Debug, serde::Serialize, uniffi::Record)]
pub struct FreezeFrame {
    pub source: String,
    pub code: String,
    pub time: f64,
    pub status: u8,
    pub record: u8,
    pub count: u8,
    pub data: Vec<u8>,
}

pub(super) fn snapshot(data: &[u8], source: &str, time: f64, out: &mut Analysis) -> Option<String> {
    match data {
        [0x59, 3, records @ ..] if records.len() % 4 == 0 => Some(format!(
            "UDS snapshot index · {} entries",
            records.len() / 4
        )),
        [0x59, 4, a, b, c, status, record, count, rest @ ..]
            if *record != 0xff && *count != 0 && rest.len() >= 3 * usize::from(*count) =>
        {
            let code = format!("{}-{c:02X}", super::dtc(&[*a, *b]));
            out.freeze_frames.push(FreezeFrame {
                source: source.to_owned(),
                code: code.clone(),
                time,
                status: *status,
                record: *record,
                count: *count,
                data: rest.to_vec(),
            });
            Some(format!(
                "UDS snapshot · {code} · record {record:02X} · {count} identifiers · status {status:02X}"
            ))
        }
        _ => None,
    }
}
