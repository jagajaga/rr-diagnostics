//! Functional HS-CAN emissions fault reads. ISO 15765-4:2005 tables 5 and 7.
//! Only a first frame from a discovered source can elicit physical flow control.
use super::obd29::{FUNCTIONAL, MASK, RESPONSE, row};
use super::{Bus, CAN, Link, Pipe, SurveyControl, Transmission, long, word};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const SERVICES: [u8; 5] = [1, 3, 7, 10, 1];

struct Transfer {
    size: usize,
    bytes: Vec<u8>,
    seq: u8,
    last: u32,
    released: bool,
}

#[derive(Default)]
struct Source {
    mask: u32,
    codes: [Option<Vec<String>>; 3],
    refusal: [Option<u8>; 3],
}

impl Source {
    fn record(&mut self, phase: usize, payload: &[u8]) {
        self.codes[phase - 1] = Some(
            payload[2..]
                .chunks_exact(2)
                .map(crate::capture::dtc)
                .collect(),
        );
    }

    fn counts(&self) -> [Option<usize>; 3] {
        self.codes
            .each_ref()
            .map(|list| list.as_ref().map(Vec::len))
    }
}

#[derive(Default)]
struct Session {
    index: usize,
    sources: BTreeMap<u8, Source>,
    seen: BTreeSet<u8>,
    transfers: BTreeMap<u8, Transfer>,
    time: Option<u32>,
}

fn check_codes(data: &[u8]) -> Result<(), String> {
    let mut codes = BTreeSet::new();
    if data
        .chunks_exact(2)
        .any(|pair| pair == [0, 0] || !codes.insert(pair))
    {
        return Err("Zero or duplicate fault in one response".into());
    }
    Ok(())
}

impl Session {
    fn finish(&mut self) -> Result<(), String> {
        if self.sources.is_empty()
            || !self.transfers.is_empty()
            || (matches!(self.index, 1 | 4) && self.seen.len() != self.sources.len())
        {
            return Err("Missing source or incomplete 29-bit fault response".into());
        }
        self.seen.clear();
        self.index += 1;
        Ok(())
    }

    fn frame(&mut self, id: u32, time: u32, f: &[u8]) -> Result<(), String> {
        let src = id as u8;
        if id & !0xff != RESPONSE
            || matches!(src, 0xf1 | 0xff)
            || self.index > 0 && !self.sources.contains_key(&src)
        {
            return Err(format!("Unexpected 29-bit source {id:08X}"));
        }
        if self
            .time
            .is_some_and(|last| time < last || time == last && self.seen.is_empty())
        {
            return Err("Invalid adapter time between 29-bit replies".into());
        }
        self.time = Some(time);
        let sid = SERVICES[self.index];
        if f[0] >> 4 == 2 {
            let t = self
                .transfers
                .get_mut(&src)
                .ok_or("Unexpected consecutive frame")?;
            if !t.released || f[0] & 15 != t.seq || time - t.last > 1_000_000 {
                return Err("Early, late or out-of-sequence consecutive frame".into());
            }
            t.last = time;
            t.seq = (t.seq + 1) & 15;
            let n = (t.size - t.bytes.len()).min(7);
            t.bytes.extend_from_slice(&f[1..=n]);
            if t.bytes.len() == t.size {
                check_codes(&t.bytes[2..])?;
                self.sources
                    .get_mut(&src)
                    .unwrap()
                    .record(self.index, &t.bytes);
                self.transfers.remove(&src);
            }
            return Ok(());
        }
        if !self.seen.insert(src) || self.seen.len() > 8 {
            return Err("Duplicate or excess fault responder".into());
        }
        if sid == 1 {
            if f[..3] != [6, 0x41, 0] {
                return Err("Expected Mode 01 support mask".into());
            }
            let mask = u32::from_be_bytes(f[3..7].try_into().unwrap());
            if self.index == 0 {
                self.sources.insert(
                    src,
                    Source {
                        mask,
                        ..Default::default()
                    },
                );
            } else if self.sources[&src].mask != mask {
                return Err("Changed PID mask".into());
            }
            return Ok(());
        }
        if let [3, 0x7f, service, code, ..] = f {
            if sid != 3 && *service == sid && matches!(code, 0x11 | 0x12 | 0x31) {
                self.sources.get_mut(&src).unwrap().refusal[self.index - 1] = Some(*code);
                return Ok(());
            }
            return Err(format!(
                "{id:08X} · negative response {service:02X} {code:02X}"
            ));
        }
        let (size, bytes) = match f[0] {
            n @ 2..=7 => (usize::from(n), &f[1..=usize::from(n)]),
            0x10..=0x12 => {
                let size = usize::from(f[0] & 15) * 256 + usize::from(f[1]);
                if size < 8 {
                    return Err("Invalid first frame size".into());
                }
                (size, &f[2..])
            }
            _ => return Err("Unexpected 29-bit fault frame".into()),
        };
        if bytes[0] != sid + 64 || size != 2 + 2 * usize::from(bytes[1]) {
            return Err("Unexpected fault service or count".into());
        }
        check_codes(&bytes[2..])?;
        if size > 7 {
            self.transfers.insert(
                src,
                Transfer {
                    size,
                    bytes: bytes.to_vec(),
                    seq: 1,
                    last: time,
                    released: false,
                },
            );
        } else {
            self.sources
                .get_mut(&src)
                .unwrap()
                .record(self.index, bytes);
        }
        Ok(())
    }

    fn summary(&self) -> String {
        let show = |n: Option<usize>| n.map(|v| v.to_string()).unwrap_or("unavailable".into());
        self.sources
            .iter()
            .map(|(src, s)| {
                let [a, b, c] = s.counts();
                format!(
                    "hs0 18DAF1{src:02X} · Stored {} · Pending {} · Permanent {}",
                    show(a),
                    show(b),
                    show(c)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// Received frames cannot prove transmission or freshness. The separate
// operator grant binds a completed live read to the current session.
fn verify(log: &str) -> Option<Session> {
    if log.len() > 131072 {
        return None;
    }
    let (header, raw) = log.strip_suffix('\n')?.split_once('\n')?;
    let clean = crate::ScanOutcome {
        operation: "fault29".into(),
        ..Default::default()
    };
    if header.strip_prefix("# rr-scan-v1 ")? != serde_json::to_string(&clean).ok()? {
        return None;
    }
    let mut s = Session::default();
    for line in raw.split('\n') {
        let r = row(line)?;
        let f = r.frame;
        let sid = match f[0] {
            0x20..=0x2f => SERVICES[s.index],
            0x10..=0x12 => f[2].checked_sub(64)?,
            3 if f[1] == 0x7f => f[2],
            _ => f[1].checked_sub(64)?,
        };
        let next = match sid {
            1 if s.index == 0 => 0,
            3 => 1,
            7 => 2,
            10 => 3,
            1 => 4,
            _ => return None,
        };
        if next < s.index {
            return None;
        }
        while next > s.index {
            s.finish().ok()?;
        }
        s.frame(r.id, r.time, &f).ok()?;
        if let Some(t) = s.transfers.get_mut(&(r.id as u8)) {
            t.released = true;
        }
    }
    if s.index != 4 {
        return None;
    }
    s.finish().ok()?;
    Some(s)
}

#[uniffi::export]
pub fn fault29_log(log: String) -> bool {
    verify(&log).is_some()
}

#[uniffi::export]
pub fn fault29_summary(log: String) -> String {
    verify(&log).map(|s| s.summary()).unwrap_or_default()
}

pub fn fault29_report(log: &str) -> Option<serde_json::Value> {
    use serde_json::json;
    let s = verify(log)?;
    let mut sources = BTreeMap::new();
    let mut codes = BTreeMap::new();
    let mut refusals = BTreeMap::new();
    for (src, r) in s.sources {
        let key = format!("hs0 18DAF1{src:02X}");
        let [stored, pending, permanent] = r.counts();
        sources.insert(
            key.clone(),
            json!({
                "mask":format!("{:08X}",r.mask),
                "stored":stored,"pending":pending,"permanent":permanent
            }),
        );
        let [stored, pending, permanent] = r.codes;
        codes.insert(
            key.clone(),
            json!({"stored":stored,"pending":pending,"permanent":permanent}),
        );
        let [_, pending, permanent] = r.refusal;
        if pending.is_some() || permanent.is_some() {
            refusals.insert(key, json!({"pending":pending,"permanent":permanent}));
        }
    }
    Some(json!({
        "sources":sources,"codes":codes,"refusals":refusals,
        "limits":"Emissions only. Null means unavailable, including silence or refusal. Counts are per response. Addresses do not establish ECU identity. No physical validation."
    }))
}

#[derive(Default)]
pub(super) struct Guard {
    session: Session,
    active: bool,
    request_confirmed: bool,
    flow: Option<u8>,
}

impl Guard {
    pub(super) fn check(&mut self, b: &[u8], seq: u16, sent: bool) -> Result<(), String> {
        if !self.active || b.len() < 20 || word(b, 0) != 0 || word(b, 2) != CAN {
            return Err("Unexpected 29-bit fault traffic outside active CAN request".into());
        }
        let status = long(b, 12);
        match word(b, 4) {
            10 if !sent && word(b, 6) == seq && b.len() == 20 && status == 0x106 => {
                if let Some(src) = self.flow.take() {
                    self.session
                        .transfers
                        .get_mut(&src)
                        .ok_or("Missing flow control target")?
                        .released = true;
                } else if self.request_confirmed {
                    return Err("Duplicate 29-bit fault request confirmation".into());
                } else {
                    self.request_confirmed = true;
                }
                Ok(())
            }
            9 if self.request_confirmed
                && status == 0x100
                && b.len() == 36
                && word(b, 20) == 12
                && word(b, 22) == 12 =>
            {
                let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
                self.session.frame(id, long(b, 16), &b[28..])
            }
            _ => Err("Unexpected 29-bit fault adapter status, confirmation or response".into()),
        }
    }
}

impl<T: Pipe> Link<'_, T> {
    fn fault29_send(
        &mut self,
        id: u32,
        frame: [u8; 8],
        control: &SurveyControl,
    ) -> Result<(), String> {
        let mut data = 0x100u32.to_le_bytes().to_vec();
        data.extend(1000u32.to_le_bytes());
        data.extend(12u32.to_le_bytes());
        data.extend(id.to_be_bytes());
        data.extend(frame);
        control.check()?;
        self.command(CAN, 8, &data)?;
        Ok(())
    }

    fn fault29_window(&mut self, control: &SurveyControl, sid: u8) -> Result<(), String> {
        control.check()?;
        self.power()?;
        control.check()?;
        control.step.fetch_add(1, Ordering::Release);
        let g = self.fault29.as_mut().unwrap();
        g.active = true;
        g.request_confirmed = false;
        writeln!(self.journal, "{FUNCTIONAL:08X} · service {sid:02X}").unwrap();
        let size = if sid == 1 { 2 } else { 1 };
        self.fault29_send(FUNCTIONAL, [size, sid, 0, 0, 0, 0, 0, 0], control)?;
        let end = Instant::now() + Duration::from_millis(1300);
        loop {
            control.check()?;
            // Drain complete or fragmented USB messages before issuing a
            // physical CTS. Other sources may respond during a CTS command.
            if self.rx.is_empty() && self.tx == Transmission::Confirmed {
                let g = self.fault29.as_mut().unwrap();
                if let Some((&src, _)) = g.session.transfers.iter().find(|(_, t)| !t.released) {
                    if Instant::now() >= end {
                        return Err("Flow control window expired".into());
                    }
                    g.flow = Some(src);
                    let dest = 0x18da00f1 | (u32::from(src) << 8);
                    writeln!(self.journal, "{dest:08X} · ISO-TP flow control").unwrap();
                    self.fault29_send(dest, [0x30, 0, 0, 0, 0, 0, 0, 0], control)?;
                    continue;
                }
            }
            let Some(b) = self.next(end)? else { break };
            self.ingest(&b)?;
        }
        let g = self.fault29.as_mut().unwrap();
        g.active = false;
        if self.tx != Transmission::Confirmed
            || !self.rx.is_empty()
            || g.flow.is_some()
            || !g.request_confirmed
        {
            return Err("Incomplete 29-bit fault transmission or adapter reply".into());
        }
        g.session.finish()?;
        control.check()
    }

    pub(super) fn read_fault29(&mut self, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        self.fault29 = Some(Guard::default());
        self.start_raw(Bus::Hs29, false)?;
        self.discovering = false;
        let mut filter = Bus::Hs29.filter(None);
        filter[8..12].copy_from_slice(&MASK.to_be_bytes());
        filter[12..].copy_from_slice(&RESPONSE.to_be_bytes());
        control.check()?;
        self.add_filter(CAN, &filter)?;
        for sid in SERVICES {
            self.fault29_window(control, sid)?;
        }
        writeln!(
            self.journal,
            "{}",
            self.fault29.as_ref().unwrap().session.summary()
        )
        .unwrap();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOG: &str = include_str!("../../tests/fixtures/fault29.log");
    const FIRST: &str = "hs0 18DAF110";
    const SECOND: &str = "hs0 18DAF118";

    #[test]
    fn report_distinguishes_silence_refusal_and_zero() {
        let r = fault29_report(LOG).unwrap();
        assert_eq!(
            r["codes"][FIRST]["stored"],
            serde_json::json!(["P0299", "P0234", "P0101"])
        );
        assert_eq!(r["codes"][SECOND]["pending"], serde_json::json!([]));
        assert_eq!(
            r["codes"][SECOND].get("permanent"),
            Some(&serde_json::Value::Null)
        );
        assert_eq!(r["refusals"], serde_json::json!({}));
        let refused = LOG.replace("024700AAAAAAAAAA", "037F0711AAAAAAAA");
        let r = fault29_report(&refused).unwrap();
        assert!(r["codes"][SECOND]["pending"].is_null());
        assert_eq!(r["refusals"][SECOND]["pending"], 17);
        assert!(fault29_report(&refused.replace("037F0711", "037F0778")).is_none());
    }

    #[test]
    fn scope_order_and_framing() {
        for (from, to) in [
            ("fault29", "obd29"),
            ("false", "true"),
            ("hs0", "ms0"),
            ("18DAF1", "98DAF1"),
            ("18DAF110", "18DAF1FF"),
            ("18DAF110", "18DAF1F1"),
            ("1.400000", "1.40000"),
            ("1.400000", "01.400000"),
            ("2.810000", "3.800001"),
            ("2.800000", "1.400001"),
            ("10084303", "10094303"),
            ("210101", "220101"),
            ("210101", "210299"),
            ("210101", "210000"),
            ("024300", "024700"),
            ("024300", "037F03"),
            ("044701", "044A01"),
            ("5.600000", "4.200000"),
            ("7.000001", "4295.000000"),
            (
                "7.000001) hs0 18DAF118#0641000018",
                "7.000001) hs0 18DAF118#0641000019",
            ),
        ] {
            let bad = LOG.replace(from, to);
            assert_ne!(bad, LOG);
            assert!(!fault29_log(bad.clone()), "{from} {to}");
            assert!(fault29_summary(bad).is_empty());
        }
        for i in 0..LOG.len() {
            assert!(verify(&LOG[..i]).is_none(), "prefix {i}");
        }
        for i in [0, 1, 2, 3, 4, 5, 9, 10] {
            let removed = LOG
                .split_inclusive('\n')
                .enumerate()
                .filter(|(k, _)| *k != i)
                .map(|(_, l)| l)
                .collect::<String>();
            assert!(verify(&removed).is_none(), "removed {i}");
        }
    }

    #[test]
    fn longest_count_with_sequence_rollover_matches_mac_decoder() {
        let mut log = LOG.split_inclusive('\n').take(3).collect::<String>();
        log.push_str("(2.800000) hs0 18DAF110#120043FF00010002\n");
        let payload = (3u16..=255).flat_map(u16::to_be_bytes).collect::<Vec<_>>();
        for (i, chunk) in payload.chunks(7).enumerate() {
            let mut f = [0xaa; 8];
            f[0] = 0x20 | ((i + 1) & 15) as u8;
            f[1..=chunk.len()].copy_from_slice(chunk);
            writeln!(
                log,
                "(2.{:06}) hs0 18DAF110#{:016X}",
                800001 + i,
                u64::from_be_bytes(f)
            )
            .unwrap();
        }
        log.push_str("(2.850000) hs0 18DAF118#024300AAAAAAAAAA\n");
        log.push_str(&LOG[LOG.find("(4.200000)").unwrap()..]);
        let r = fault29_report(&log).unwrap();
        let data = crate::inspect_log(log, false);
        assert_eq!(data.damaged, 0);
        let codes = data
            .faults
            .iter()
            .filter(|f| f.service == 0x43)
            .map(|f| &f.code)
            .collect::<Vec<_>>();
        assert_eq!(codes.len(), 255);
        assert_eq!(r["codes"][FIRST]["stored"], serde_json::json!(codes));
    }
}
