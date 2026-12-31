//! Raw HS-CAN functional service 01 PID 00 only. Each width gets its own
//! connection and pass-all filter. Retain the traffic even on silence.
//! See TECHNICAL.md for the discovery sequence and timing references.
use super::*;
use std::collections::BTreeMap;

pub(crate) const HEADER: &str = "# rr-obd-probe-v1";
pub(crate) const SOFTWARE_HEADER: &str = "# rr-hs-id-v1";
const QUERY: [u8; 8] = [2, 1, 0, 0, 0, 0, 0, 0];
const MAX_ATTEMPTS: u8 = 6;
const RX_WINDOW: Duration = Duration::from_millis(1300);

#[derive(Default)]
pub(super) struct Window {
    active: bool,
    seen: BTreeMap<u32, Reply>,
}

enum Reply {
    Supported(u32),
    Refused(u8),
}

fn target(extended: bool) -> u32 {
    if extended { 0x18db33f1 } else { 0x7df }
}

fn expected(extended: bool, id: u32) -> bool {
    if extended {
        id & 0x1fffff00 == 0x18daf100 && !matches!(id as u8, 0xf1 | 0xff)
    } else {
        (0x7e8..=0x7ef).contains(&id)
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn check_probe_request(&self, node: u16, data: &[u8]) -> Result<(), String> {
        if node != CAN
            || self.channel != Some(CAN)
            || self.filters.len() != 1
            || !self
                .probe
                .as_ref()
                .is_some_and(|p| p.active && p.seen.is_empty())
            || data.len() != 24
            || long(data, 0) != if self.extended { 256 } else { 0 }
            || long(data, 4) != 1000
            || long(data, 8) != 12
            || data[12..16] != target(self.extended).to_be_bytes()
            || data[16..] != QUERY
        {
            return Err("Outside fixed OBD discovery request".into());
        }
        Ok(())
    }

    pub(super) fn probe_ingest(&mut self, b: &[u8]) -> Result<(), String> {
        if b.len() < 20 || word(b, 0) != 0 || word(b, 2) != CAN || self.channel != Some(CAN) {
            return Err("Unexpected protocol check channel".into());
        }
        let status = long(b, 12);
        let stamp = long(b, 16);
        let window = self.probe.as_mut().unwrap();
        if word(b, 4) == 10 {
            if status != 0x106
                || b.len() != 20
                || word(b, 6) != self.seq
                || self.tx != Transmission::Waiting
                || !window.active
            {
                return Err(format!("Unexpected adapter indication {status:04X}"));
            }
            self.tx = Transmission::Confirmed;
            writeln!(
                self.log,
                "# confirmed seq={} status=0106 adapter_us={stamp}",
                self.seq
            )
            .unwrap();
            return Ok(());
        }
        let width = if self.extended { 8 } else { 3 };
        if word(b, 4) != 9
            || !(28..=36).contains(&b.len())
            || status != if self.extended { 256 } else { 0 }
            || word(b, 20) != word(b, 22)
            || 24 + word(b, 22) as usize != b.len()
        {
            return Err("Invalid frame, flags or width during protocol check".into());
        }
        let id = u32::from_be_bytes(b[24..28].try_into().unwrap());
        if id > if self.extended { 0x1fffffff } else { 0x7ff } || self.count >= 50000 {
            return Err("Invalid CAN identifier or capture limit reached".into());
        }
        let data = &b[28..];
        if data.is_empty() {
            if id == target(self.extended) || expected(self.extended, id) {
                return Err(format!("Empty frame on diagnostic ID {id:X}"));
            }
            // A DLC-zero background frame has no bytes for the log parser.
            // Retain its identity and time without manufacturing a payload.
            writeln!(self.log, "# empty {id:0width$X} adapter_us={stamp}").unwrap();
            self.count += 1;
            return Ok(());
        }
        write!(
            self.log,
            "({}.{:06}) hs0 {id:0width$X}#",
            stamp / 1000000,
            stamp % 1000000
        )
        .unwrap();
        for byte in data {
            write!(self.log, "{byte:02X}").unwrap();
        }
        self.log.push('\n');
        self.count += 1;
        if id == target(self.extended) {
            return Err("Competing tester or transmit echo".into());
        }
        if !expected(self.extended, id) {
            return Ok(());
        }
        if !window.active || self.tx != Transmission::Confirmed {
            return Err(format!(
                "Unexpected response on {id:X} outside confirmed window"
            ));
        }
        let reply = match data {
            [6, 0x41, 0, a, b, c, d, _] => Reply::Supported(u32::from_be_bytes([*a, *b, *c, *d])),
            [3, 0x7f, 1, nrc, _, _, _, _] if *nrc != 0 => Reply::Refused(*nrc),
            _ => return Err(format!("Unexpected PID 00 response on {id:X}")),
        };
        if window.seen.len() >= 8 || window.seen.insert(id, reply).is_some() {
            return Err("Duplicate source or too many OBD responses".into());
        }
        Ok(())
    }

    fn listen_for(&mut self, duration: Duration, control: &SurveyControl) -> Result<(), String> {
        let end = Instant::now() + duration;
        loop {
            control.check()?;
            let Some(frame) = self.next(end)? else { break };
            self.ingest(&frame)?;
        }
        control.check()
    }

    // Only a completely silent response family permits the other width.
    fn probe_width(
        &mut self,
        bus: Bus,
        control: &SurveyControl,
        stable: &impl Fn() -> Result<(), String>,
    ) -> Result<bool, String> {
        let width = if bus.extended() { 29 } else { 11 };
        let id = target(bus.extended());
        control.check()?;
        stable()?;
        self.power()?;
        control.check()?;
        self.probe = Some(Window::default());
        writeln!(self.log, "# open bits={width} bps=500000 filter=all").unwrap();
        self.start_raw(bus, false)?;
        self.discovering = false;
        control.check()?;
        self.add_filter(CAN, &bus.filter(None))?;
        self.listen_for(Duration::from_millis(200), control)?;
        let mut previous = BTreeMap::new();
        let mut busy_sources = Vec::new();
        for attempt in 1..=MAX_ATTEMPTS {
            stable()?;
            control.check()?;
            self.power()?;
            // Drain complete adapter envelopes received with the power reply.
            let boundary = Instant::now() + Duration::from_millis(100);
            while !self.rx.is_empty() {
                let f = self
                    .next(boundary)?
                    .ok_or("Partial USB frame before PID 00")?;
                self.ingest(&f)?;
            }
            control.check()?;
            control.step.store(
                if bus.extended() { 2 } else { 1 },
                std::sync::atomic::Ordering::Release,
            );
            control.activity(format!("{width}-bit · {id:X} · 01 00 · Attempt {attempt}"));
            writeln!(self.log, "# attempt {attempt} window_ms=1300").unwrap();
            let start = self.count;
            let mut payload = if bus.extended() { 256u32 } else { 0 }
                .to_le_bytes()
                .to_vec();
            payload.extend(1000u32.to_le_bytes());
            payload.extend(12u32.to_le_bytes());
            payload.extend(id.to_be_bytes());
            payload.extend(QUERY);
            self.probe.as_mut().unwrap().active = true;
            self.command(CAN, 8, &payload)?;
            let end = Instant::now() + Duration::from_millis(1100);
            while self.tx != Transmission::Confirmed {
                control.check()?;
                let f = self.next(end)?.ok_or("Missing transmit confirmation")?;
                self.ingest(&f)?;
            }
            self.listen_for(RX_WINDOW, control)?;
            // Leave a complete final P2 interval after any late responder.
            for _ in 0..=8 {
                let n = self.probe.as_ref().unwrap().seen.len();
                self.listen_for(Duration::from_millis(50), control)?;
                if self.probe.as_ref().unwrap().seen.len() == n {
                    break;
                }
            }
            let window = self.probe.as_mut().unwrap();
            window.active = false;
            let seen = std::mem::take(&mut window.seen);
            if busy_sources.iter().any(|id| !seen.contains_key(id)) {
                return Err("Busy source disappeared during retry".into());
            }
            busy_sources.clear();
            let mut busy = false;
            let mut refusal = false;
            let mut masks = BTreeMap::new();
            for (&source, r) in &seen {
                let detail = match *r {
                    Reply::Supported(mask) => {
                        masks.insert(source, mask);
                        format!("41 00 · Supported PID mask {mask:08X}")
                    }
                    Reply::Refused(nrc) => {
                        if nrc == 0x21 {
                            busy_sources.push(source);
                        }
                        busy |= nrc == 0x21;
                        refusal |= nrc != 0x21;
                        format!("7F 01 {nrc:02X}")
                    }
                };
                writeln!(self.journal, "{source:X} · {detail}").unwrap();
                writeln!(self.log, "# reply {source:X} {detail}").unwrap();
            }
            let count = self.count - start;
            let summary = format!(
                "{width}-bit · {id:X} · {count} received frames · {} masks · {} negative replies",
                masks.len(),
                seen.len() - masks.len()
            );
            control.activity(summary.clone());
            writeln!(self.journal, "{summary}").unwrap();
            writeln!(self.log, "# window {summary}").unwrap();
            if previous.iter().any(|(s, m)| masks.get(s) != Some(m)) {
                return Err("Response mask changed or disappeared during retry".into());
            }
            if refusal {
                return Err("PID 00 refused. No fallback.".into());
            }
            if !busy {
                if seen.is_empty() && attempt > 1 {
                    return Err("No answer after busy".into());
                }
                return Ok(seen.is_empty());
            }
            if attempt == MAX_ATTEMPTS {
                return Err("Busy replies persisted".into());
            }
            previous = masks;
            self.listen_for(Duration::from_millis(200), control)?;
        }
        unreachable!()
    }
}

pub(crate) fn run(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> Result<(), String>,
) -> crate::VehicleCapture {
    let mut link = link(io);
    writeln!(link.log, "{HEADER}").unwrap();
    let result = (|| -> Result<(), String> {
        control.check()?;
        stable()?;
        let (board, tick) = link.identify(&Mode::StartupOnly)?;
        control.check()?;
        link.ensure_running(&Mode::StartupOnly, board, tick)?;
        for bus in [Bus::Hs11, Bus::Hs29] {
            let outcome = link.probe_width(bus, control, &stable);
            let opened = link.channel.is_some();
            let errors = link.close();
            if !errors.is_empty() {
                return Err(format!(
                    "Cleanup uncertain · {} · {}",
                    errors.join(" · "),
                    outcome.err().unwrap_or_default()
                ));
            }
            if link.channel.is_some() {
                return Err("Channel still open".into());
            }
            link.probe = None;
            if opened {
                writeln!(link.log, "# channel closed").unwrap();
            }
            let silent = outcome?;
            control.check()?;
            if !silent {
                return Ok(());
            }
        }
        Err("No positive PID 00 response at either width. ECU status unknown.".into())
    })();
    let mut note = match result {
        Ok(()) => "OBD support reply received. Module identities and fault status remain unknown."
            .to_string(),
        Err(e) => format!("Incomplete protocol check · {e}"),
    };
    link.supply.report(&mut note);
    for line in note.lines() {
        writeln!(link.log, "# result {line}").unwrap();
    }
    note.push('\n');
    note.push_str(&link.journal);
    crate::VehicleCapture {
        note,
        log: link.log,
    }
}

// SDD 169 L322 MY07 IVS software-parts stage. Separate from emissions
// discovery. Confirm the selected vehicle via the cluster before comparing
// software numbers on the three fixed HS candidates. No fault queries.
pub(crate) fn strategy(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> Result<(), String>,
) -> crate::VehicleCapture {
    three_systems(io, control, stable, false)
}

pub(crate) fn three_systems(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> Result<(), String>,
    faults: bool,
) -> crate::VehicleCapture {
    use jlr::{Read, Target};
    let mut link = link(io);
    let header = if faults {
        "# rr-hs-three-v1"
    } else {
        SOFTWARE_HEADER
    };
    writeln!(link.log, "{header}").unwrap();
    link.automatic = faults;
    let result = (|| -> Result<(), String> {
        control.check()?;
        stable()?;
        let (board, tick) = link.identify(&Mode::StartupOnly)?;
        control.check()?;
        link.ensure_running(&Mode::StartupOnly, board, tick)?;
        control.check()?;
        link.power()?;
        control.check()?;
        let bus = Bus::Hs29;
        link.start_raw(bus, false)?;
        for (i, (name, addr)) in [("IPC", 0x60), ("PCM", 0x10), ("TCM", 0x18), ("VDM", 0x20)]
            .into_iter()
            .enumerate()
        {
            control.check()?;
            stable()?;
            link.power()?;
            let target = Target::fixed(addr);
            let did = if i == 0 { 0xf190 } else { 0xf188 };
            let label = if faults && i > 0 {
                format!("{name} · HS {:X} · 19 02 AF", target.0)
            } else {
                format!("{name} · HS {:X} · 22 {did:04X}", target.0)
            };
            control
                .step
                .store(i as u32 + 1, std::sync::atomic::Ordering::Release);
            control.activity(label.clone());
            control.check()?;
            link.add_filter(CAN, &bus.filter(Some(target)))?;
            link.inbox.rx = Some(target.1);
            control.check()?;
            writeln!(link.log, "# request {label}").unwrap();
            // Only continue a multi-frame response after verifying its
            // complete DID prefix and declared 24-byte software field.
            let reply = link.read_module(
                bus,
                target,
                if i == 0 {
                    Read::Vin
                } else if faults {
                    Read::Faults
                } else {
                    Read::Measurement(0xf188, 24)
                },
            )?;
            link.inbox.rx = None;
            link.remove_filter(CAN)?;
            control.check()?;
            let outcome = if i == 0 {
                let v = reply.ok_or(if faults {
                    "No cluster VIN. Skipped fault queries."
                } else {
                    "No cluster VIN. Skipped software queries."
                })?;
                let vin = std::str::from_utf8(&v[3..]).map_err(|_| "Invalid cluster VIN")?;
                if !vin
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                    || !crate::identify(vin.into())
                        .is_some_and(|p| p.year == 2008 && p.engine == "3.6 TDV8")
                {
                    return Err("Cluster VIN does not match the selected profile".into());
                }
                "Profile matched".to_owned()
            } else if let Some(data) = reply {
                if faults {
                    format!("{} records", (data.len() - 3) / 4)
                } else {
                    format!("F188 returned · {}", crate::gateway::hex(&data[3..]))
                }
            } else if let Some(code) = link.inbox.last_negative {
                format!("Refused ({code:02X})")
            } else {
                "No reply".to_owned()
            };
            writeln!(link.journal, "{label} · {outcome}").unwrap();
            writeln!(link.log, "# outcome {label} · {outcome}").unwrap();
            control.activity(format!("{name} · {}", outcome.split(" · ").next().unwrap()));
        }
        Ok(())
    })();
    let errors = link.close();
    let mut note = match result.and_then(|_| control.check()) {
        Ok(()) if faults => "Three-system fault read finished.".to_owned(),
        Ok(()) => "Software ID check finished. Missing replies leave status unknown.".to_owned(),
        Err(e) => format!("Incomplete session · {e}"),
    };
    if !errors.is_empty() {
        write!(note, " Cleanup incomplete · {}", errors.join(" · ")).unwrap();
    }
    link.supply.report(&mut note);
    for line in note.lines() {
        writeln!(link.log, "# result {line}").unwrap();
    }
    note.push('\n');
    note.push_str(&link.journal);
    crate::VehicleCapture {
        note,
        log: link.log,
    }
}
