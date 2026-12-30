//! Check the bytes being offered under a measurement grant. A one-key
//! recording has no DID list in its header, so the replies are essential.
use super::{Sdd, poll_count};
use crate::Analysis;

pub(crate) const MAX_LOG: usize = 16 * 1024;

pub(crate) struct MonitorPlan {
    year: u16,
    engine: String,
    source: String,
    items: Vec<(u16, u16)>,
}

impl Sdd {
    pub(crate) fn monitor_plan(
        &self,
        year: u16,
        engine: &str,
        keys: &[u32],
    ) -> Result<MonitorPlan, String> {
        let options = self.resolve_monitor(year, engine, keys)?;
        Ok(MonitorPlan {
            year,
            engine: engine.into(),
            source: options[0].route.candidate().source,
            items: options.into_iter().map(|s| (s.did, s.size)).collect(),
        })
    }
}

#[uniffi::export]
impl Sdd {
    pub fn matches_measurement(
        &self,
        year: u16,
        engine: String,
        keys: Vec<u32>,
        log: String,
    ) -> bool {
        log.len() <= MAX_LOG
            && self
                .monitor_plan(year, &engine, &keys)
                .is_ok_and(|plan| plan.matches(log.lines().count(), &crate::analyze(log)))
    }
}

impl MonitorPlan {
    pub(crate) fn matches(&self, lines: usize, a: &Analysis) -> bool {
        let Some(meta) = a.scan_outcome.as_ref() else {
            return false;
        };
        let [vin] = a.vins.as_slice() else {
            return false;
        };
        // One header, three classic frames for F190 (four only after exact
        // padding verification), and one per measurement or response pending.
        if meta.operation != "measurement"
            || meta.cleanup_uncertain
            || a.damaged != 0
            || a.skipped != 0
            || a.sequence_gaps != 0
            || a.truncated != meta.incomplete
            || !(2..=256).contains(&a.packets.len())
            || a.padded_vins > 1
            || lines != a.packets.len() + 3 + a.padded_vins as usize
            || !crate::identify(vin.clone())
                .is_some_and(|p| p.year == self.year && p.engine == self.engine)
            || a.packets.iter().any(|p| p.source != self.source)
        {
            return false;
        }
        if self.items.len() == 1 {
            if !meta.monitor_dids.is_empty() {
                return false;
            }
        } else if meta
            .monitor_dids
            .iter()
            .copied()
            .ne(self.items.iter().map(|x| x.0))
        {
            return false;
        }
        let pending = |p: &crate::Packet| p.bytes == [0x7f, 0x22, 0x78];
        let mut replies = a.packets.iter().filter(|p| !pending(p));
        if !replies.next().is_some_and(|p| {
            p.bytes.starts_with(&[0x62, 0xf1, 0x90]) && &p.bytes[3..] == vin.as_bytes()
        }) {
            return false;
        }
        let limit = poll_count(self.items.len());
        let mut last = None;
        let mut n = 0;
        for packet in replies {
            let (did, size) = self.items[n % self.items.len()];
            let [hi, lo] = did.to_be_bytes();
            if n == limit
                || !packet.bytes.starts_with(&[0x62, hi, lo])
                || packet.bytes.len() != 3 + usize::from(size)
                || last.is_some_and(|t| t >= packet.time)
            {
                return false;
            }
            n += 1;
            last = Some(packet.time);
        }
        // A stopped, explicitly shared prefix keeps its incomplete flag.
        // Never present it as a complete interleaved series.
        n > 0
            && !a.packets.last().is_some_and(pending)
            && (meta.incomplete
                || (meta.unanswered_windows == 0 && (self.items.len() == 1 || n == limit)))
    }
}

#[test]
fn padded_vin_measurement_grant_requires_exact_frame_count() {
    // Synthetic response shape only. No selection from the live catalogue.
    let plan = MonitorPlan {
        year: 2008,
        engine: "3.6 TDV8".into(),
        source: "hs0 18DAF160".into(),
        items: vec![(0x1234, 1)],
    };
    let body = "(1.0) hs0 18DAF160#101B62F19053414C\n(1.1) hs0 18DAF160#214C4D414D373338\n(1.2) hs0 18DAF160#2241313233343536\n(1.3) hs0 18DAF160#2300000000000000\n(1.4) hs0 18DAF160#046212340A\n";
    let log = crate::annotate_scan(
        body.into(),
        "5 received frames".into(),
        "measurement".into(),
        2008,
    );
    let a = crate::analyze(log.clone());
    assert!(plan.matches(log.lines().count(), &a));
    assert!(!plan.matches(log.lines().count() - 1, &a));
    assert!(!plan.matches(log.lines().count() + 1, &a));
    assert!(!plan.matches(
        log.lines().count(),
        &crate::analyze(log.replace("#2300", "#2301"))
    ));
}
