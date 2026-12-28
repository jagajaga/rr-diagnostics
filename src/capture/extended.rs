//! UDS 59 06 replies. Matching the DTC and status to an unchanged list
//! cannot establish a manufacturer-specific record layout or vehicle identity.
use super::{Analysis, archive::valid_faults, dtc};

const RAW_LIMIT: usize = 192;

#[derive(Default, Debug, uniffi::Record, serde::Serialize)]
pub struct ExtendedRecord {
    pub source: String,
    pub code: String,
    pub status: u8,
    pub raw: String,
    pub matched: bool,
    pub issue: String,
    pub cycles_since_last: Option<u8>,
    pub passed_since_last: Option<u8>,
    pub cycles_since_first: Option<u8>,
    pub occurrences: Option<u8>,
    pub test_now: Option<i8>,
}

pub(super) fn describe(data: &[u8]) -> Option<String> {
    let [0x59, 6, hi, lo, suffix, status, payload @ ..] = data else {
        return None;
    };
    Some(format!(
        "UDS extended record · {}-{suffix:02X} · status {status:02X} · {} data bytes",
        dtc(&[*hi, *lo]),
        payload.len()
    ))
}

// Reject the entire interpretation on a non-pair or unfamiliar number. An
// unknown number might introduce a longer field that shifts all later pairs.
fn candidates(data: &[u8], record: &mut ExtendedRecord) -> Result<(), &'static str> {
    if data.is_empty() {
        return Err("No extended data returned");
    }
    if data.len() % 2 != 0 {
        return Err("Extended data does not fit one-byte pairs");
    }
    let mut values = [None; 5];
    for pair in data.chunks_exact(2) {
        let index = match pair[0] {
            1..=4 => usize::from(pair[0] - 1),
            0x10 => 4,
            _ => return Err("Unrecognized extended record layout"),
        };
        if values[index].replace(pair[1]).is_some() {
            return Err("Duplicate extended record number");
        }
    }
    record.cycles_since_last = values[0];
    record.passed_since_last = values[1];
    record.cycles_since_first = values[2];
    record.occurrences = values[3];
    record.test_now = values[4].map(|v| v as i8);
    Ok(())
}

fn sequence(log: &str, a: &Analysis) -> Result<usize, &'static str> {
    if a.truncated
        || a.damaged != 0
        || a.skipped != 0
        || a.sequence_gaps != 0
        || a.scan_outcome.as_ref().is_some_and(|s| {
            s.operation != "extended"
                || s.cleanup_uncertain
                || s.incomplete
                || s.unanswered_windows != 0
        })
    {
        return Err("Need an intact, separate extended record read");
    }
    let [vin] = a.vins.as_slice() else {
        return Err("Need one VIN from this module");
    };
    let year = crate::identify(vin.clone()).ok_or("Unknown VIN")?.year;
    let source = &a.packets[0].source;
    if !crate::survey_routes(year)
        .iter()
        .any(|r| r.source == *source)
    {
        return Err("No matching module route for this VIN");
    }
    // Check individual frame times as well as reconstructed packet order.
    let mut last = 0.0;
    for line in log.lines().skip(usize::from(a.scan_outcome.is_some())) {
        let (t, id, _) = super::parse(line).ok_or("Expected only CAN replies")?;
        if id != *source || t < last {
            return Err("Mixed sources or out-of-order frames");
        }
        last = t;
    }
    let mut replies = a.packets.iter().map(|p| p.bytes.as_slice()).peekable();
    let mut read = |service| {
        while replies.next_if(|p| *p == [0x7f, service, 0x78]).is_some() {}
        replies
            .next()
            .ok_or("Missing response or fault list recheck")
    };
    if read(0x22)?.strip_prefix(&[0x62, 0xf1, 0x90]) != Some(vin.as_bytes()) {
        return Err("Expected module VIN first");
    }
    let opening = read(0x19)?;
    if !valid_faults(opening) {
        return Err("Missing or ambiguous opening fault list");
    }
    let [0x59, 6, a, b, suffix, status, ..] = read(0x19)? else {
        return Err("Unexpected extended record sequence");
    };
    if !opening[3..]
        .chunks_exact(4)
        .any(|r| r == [*a, *b, *suffix, *status])
    {
        return Err("Fault code, suffix or status differs from the fault list");
    }
    if read(0x19)? != opening || replies.next().is_some() {
        return Err("Fault list changed or unexpected extra reply");
    }
    Ok((opening.len() - 3) / 4)
}

pub(super) fn summarize(log: &str, a: &mut Analysis) {
    let mut records = vec![];
    for packet in &a.packets {
        let [0x59, 6, hi, lo, suffix, status, data @ ..] = packet.bytes.as_slice() else {
            continue;
        };
        if packet.description.is_none()
            || packet.source.starts_with("K-line ")
            || packet.source.starts_with("DS2 ")
            || packet.source.starts_with("I-bus ")
        {
            continue;
        }
        records.push((
            ExtendedRecord {
                source: packet.source.clone(),
                code: format!("{}-{suffix:02X}", dtc(&[*hi, *lo])),
                status: *status,
                raw: data
                    .iter()
                    .take(RAW_LIMIT)
                    .map(|b| format!("{b:02X}"))
                    .collect(),
                ..Default::default()
            },
            data,
        ));
    }
    if records.is_empty() {
        return;
    }
    let check = sequence(log, a);
    if let Ok(count) = check {
        // This exact sequence consists of two identical fault lists and
        // nothing else contributing faults. The recheck is not another fault.
        a.faults.truncate(count);
    }
    for (mut record, data) in records {
        record.matched = check.is_ok();
        if let Err(reason) = check.and_then(|_| candidates(data, &mut record)) {
            record.issue = reason.into();
        }
        if data.len() > RAW_LIMIT {
            record.issue.push_str(" · Raw data limited to 192 bytes");
        }
        a.extended_records.push(record);
    }
}
