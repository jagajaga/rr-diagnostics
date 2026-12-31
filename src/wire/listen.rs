//! One bounded, serial-only receive pass. The independent packet check limits
//! the host's commands. It cannot certify electrical silence or pin routing.
use super::*;

struct Listen<'a, T, F> {
    io: &'a mut T,
    stable: F,
    opening: bool,
    standard: bool,
}

impl<T: Pipe, F: Fn() -> bool> Pipe for Listen<'_, T, F> {
    fn needs_echo(&self) -> bool {
        false
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        self.io.receive(timeout)
    }

    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let data = b.get(16..).ok_or("Missing adapter header")?;
        let node = word(b, 4);
        let op = word(b, 8);
        let allowed = match (node, op) {
            (DEVICE, 0x109 | 0x103) | (CAN | MS, 7) => data.is_empty(),
            (DEVICE, 12) => data == [3, 0, 0, 0],
            (CAN, 6) if self.standard => data == [0, 0, 0, 0x10, 0x20, 0xa1, 7, 0],
            (CAN, 13) if self.standard => data == [0, 0, 0, 0, 0, 0, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0],
            (MS, _) if self.standard => false,
            (CAN, 6) => data == [0, 1, 0, 0x10, 0x20, 0xa1, 7, 0],
            (MS, 6) => data == [0, 1, 0, 0x10, 0x48, 0xe8, 1, 0],
            (CAN, 18) => data == [1, 0, 0, 0, 6, 0, 0, 0, 14, 0, 0, 0],
            (MS, 18) => data == [1, 0, 0, 0, 3, 0, 0, 0, 11, 0, 0, 0],
            (CAN | MS, 13) => data == [0, 0, 0, 0, 0, 1, 1, 4, 0, 0, 0, 0, 0, 0, 0, 0],
            (CAN | MS, 14) => data.len() == 8 && data[..4] == [0; 4],
            _ => false,
        };
        if !allowed || b != request(node, op, word(b, 10), data) {
            return Err("Command outside CAN listen sequence".into());
        }
        // Filter removal and close on the original file descriptor are still
        // required after the operator withdraws permission.
        if !matches!(op, 14 | 7) && !(self.stable)() {
            return Err("USB connection or recording request changed".into());
        }
        if op == 6 {
            self.opening = true;
        }
        self.io.send(b)
    }
}

/// Keep the full candump local. Only the frame and distinct ID totals for
/// HS followed by MS may be returned over the count-only relay.
pub(crate) fn listen_29(
    io: &mut impl Pipe,
    stable: impl Fn() -> bool,
) -> Result<(String, [u16; 4]), String> {
    let mut pipe = Listen {
        io,
        stable,
        opening: false,
        standard: false,
    };
    let mut link = link(&mut pipe);
    let (board, tick) = link.identify(&Mode::StartupOnly)?;
    link.ensure_running(&Mode::StartupOnly, board, tick)?;
    let mut counts = [0; 4];
    for (bus, totals) in [Bus::Hs29, Bus::Ms29]
        .into_iter()
        .zip(counts.chunks_exact_mut(2))
    {
        link.listen_ids = Some(Default::default());
        link.power()?;
        if !link.rx.is_empty() {
            return Err("Unexpected data before opening CAN".into());
        }
        let start = link.count;
        link.pipe.opening = false;
        let result = link
            .start_raw(bus, true)
            .and_then(|_| link.add_filter(bus.channel(), &bus.filter(None)))
            .and_then(|_| link.collect(2000));
        // start_raw selects a channel before sending. If the approval was
        // revoked before the open could leave this host, do not send a close.
        let errors = if link.pipe.opening {
            link.close()
        } else {
            Vec::new()
        };
        if !errors.is_empty() {
            return Err(format!("CAN cleanup uncertain · {}", errors.join(" · ")));
        }
        result?;
        // Link::ingest caps the whole log at 50,000 accepted frames.
        totals[0] = (link.count - start) as u16;
        totals[1] = link.listen_ids.take().unwrap().len() as u16;
        if !(link.pipe.stable)() {
            return Err("USB connection or recording request changed".into());
        }
    }
    Ok((link.log, counts))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listen_29_blocks_active_or_malformed_commands() {
        struct NoWrites;
        impl Pipe for NoWrites {
            fn receive(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                unreachable!()
            }
            fn send(&mut self, _: &[u8]) -> Result<(), String> {
                panic!("command escaped")
            }
        }
        let mut protected = Listen {
            io: &mut NoWrites,
            stable: || true,
            opening: false,
            standard: false,
        };
        for packet in [
            request(CAN, 8, 1, &[0; 24]),
            request(MS, 8, 1, &[0; 24]),
            request(CAN, 6, 1, &[0, 1, 0, 0, 0x20, 0xa1, 7, 0]),
            request(MS, 6, 1, &[0, 1, 0, 0x10, 0x20, 0xa1, 7, 0]),
            request(CAN, 13, 1, &Bus::Hs11.filter(None)),
            request(DEVICE, 3, 1, &[]),
            request(DEVICE, 12, 1, &[4, 0, 0, 0]),
            request(pin8::LINE, 6, 1, &[0; 8]),
            request(ISO, 7, 1, &[]),
            vec![0; 15],
        ] {
            assert!(protected.send(&packet).is_err());
        }
        let mut wrong = request(CAN, 7, 1, &[]);
        wrong[12] = 1;
        assert!(protected.send(&wrong).is_err());
    }
}

pub(crate) const DASHBOARD_HEADER: &str = "# rr-dashboard-v1";
pub(crate) const HEADER: &str = "# rr-hs-watch-v1";

pub(crate) fn changes(
    ids: &std::collections::BTreeSet<u32>,
    baseline: &std::collections::BTreeSet<u32>,
) -> String {
    let diff = |a: &std::collections::BTreeSet<u32>, b: &std::collections::BTreeSet<u32>| {
        let n = a.difference(b).count();
        let mut list = a
            .difference(b)
            .take(6)
            .map(|id| format!("{id:X}"))
            .collect::<Vec<_>>()
            .join(" ");
        if n > 6 {
            write!(list, " …").unwrap();
        }
        format!("{n} [{list}]")
    };
    format!(
        "added {} · absent {}",
        diff(ids, baseline),
        diff(baseline, ids)
    )
}

// Observe separate channel widths. Never issue an op 8 or infer vehicle
// status from how much broadcast traffic an adapter happened to report.
pub(crate) fn activity(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> bool,
) -> crate::VehicleCapture {
    watch_windows(io, control, stable, false, Duration::from_secs(2))
}

pub(crate) fn dashboard(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> bool,
) -> crate::VehicleCapture {
    watch_windows(io, control, stable, true, Duration::from_secs(2))
}

pub(super) fn watch_windows(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> bool,
    dashboard: bool,
    interval: Duration,
) -> crate::VehicleCapture {
    use std::collections::BTreeSet;
    let (header, plan): (&str, &[(Bus, u32)]) = if dashboard {
        (DASHBOARD_HEADER, &[(Bus::Ms29, 90)])
    } else {
        (HEADER, &[(Bus::Hs11, 1), (Bus::Hs29, 10), (Bus::Hs11, 1)])
    };
    let total: u32 = plan.iter().map(|(_, n)| n).sum();
    let mut next_mark = 1;
    let mut pipe = Listen {
        io,
        stable: || control.check().is_ok() && stable(),
        opening: false,
        standard: false,
    };
    let mut link = link(&mut pipe);
    writeln!(link.log, "{header}").unwrap();
    let mut step = 0;
    let result = (|| -> Result<(), String> {
        control.check()?;
        let (board, tick) = link.identify(&Mode::StartupOnly)?;
        control.check()?;
        link.ensure_running(&Mode::StartupOnly, board, tick)?;
        let mut first: [Option<BTreeSet<u32>>; 2] = [None, None];
        for &(bus, n) in plan {
            control.check()?;
            link.pipe.standard = !bus.extended();
            link.pipe.opening = false;
            link.listen_ids = Some(Default::default());
            let bits = if bus.extended() { 29 } else { 11 };
            link.power()?;
            if !link.rx.is_empty() {
                return Err("Unexpected data before opening CAN".into());
            }
            let capture = (|| -> Result<(), String> {
                link.start_raw(bus, true)?;
                link.add_filter(bus.channel(), &bus.filter(None))?;
                if dashboard {
                    control.begin_display();
                }
                let start = Instant::now();
                for i in 1..=n {
                    control.check()?;
                    if !(link.pipe.stable)() {
                        return Err("USB connection changed".into());
                    }
                    step += 1;
                    control
                        .step
                        .store(step, std::sync::atomic::Ordering::Release);
                    let initial = link.count;
                    let rejected = link.rejected_can;
                    let prefix = format!("{step}/{total} · {bits}-bit");
                    writeln!(link.log, "# window {prefix}").unwrap();
                    // Dashboard windows share one deadline to avoid accumulating
                    // the USB identity check and log formatting times over 90 passes.
                    let end = if dashboard {
                        start + interval * i
                    } else {
                        Instant::now() + interval
                    };
                    if dashboard && Instant::now() >= end {
                        return Err("Missed dashboard recording window".into());
                    }
                    while Instant::now() < end {
                        control.check()?;
                        if let Some(frame) =
                            link.next(end.min(Instant::now() + Duration::from_millis(100)))?
                        {
                            if dashboard {
                                control.flush_display(&mut link.log, &mut next_mark, false);
                            }
                            link.ingest(&frame)?;
                        }
                    }
                    let ids: BTreeSet<_> = link.listen_ids.as_mut().unwrap().drain().collect();
                    let line = format!(
                        "{prefix} · {} frames · {} IDs · {} excluded",
                        link.count - initial,
                        ids.len(),
                        link.rejected_can - rejected
                    );
                    let reference = &mut first[usize::from(bus.extended())];
                    let difference = if let Some(baseline) = reference {
                        changes(&ids, baseline)
                    } else {
                        *reference = Some(ids);
                        "First window for this format".into()
                    };
                    control.activity(format!("{line} · {difference}"));
                    writeln!(link.journal, "{line} · {difference}").unwrap();
                    writeln!(link.log, "# observed {line} · {difference}").unwrap();
                }
                Ok(())
            })();
            if dashboard {
                // Close before teardown, even on a USB error or cancellation.
                control.flush_display(&mut link.log, &mut next_mark, true);
            }
            if link.pipe.opening {
                let errors = link.close();
                if !errors.is_empty() {
                    return Err(format!("Cleanup uncertain · {}", errors.join(" · ")));
                }
            }
            capture?;
            control.check()?;
            if !(link.pipe.stable)() {
                return Err("USB connection changed".into());
            }
        }
        Ok(())
    })();
    let mut note=match result{
        Ok(()) if dashboard && link.count > 0 => format!("Dashboard recording complete · {total} windows · MS-CAN"),
        Ok(()) if link.count>0=>"HS traffic recorded. Changes are relative to the first two seconds of each format. Ignition and module status unknown.".to_owned(),
        Ok(())=>"Incomplete session · No frames recorded. Check the adapter and bus.".to_owned(),
        Err(e)=>format!("Incomplete session · {e}"),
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

// The foreground Mac workflow uses a fresh passive observation on this
// serial connection only. A replay, imported VIN or AI session cannot start it.
pub(crate) fn automatic(
    io: &mut impl Pipe,
    watch: &SurveyControl,
    scan: &SurveyControl,
    stable: impl Fn() -> bool,
) -> crate::AutoReading {
    let mut pipe = Listen {
        io,
        stable: || watch.check().is_ok() && stable(),
        opening: false,
        standard: false,
    };
    let mut observer = link(&mut pipe);
    observer.automatic = true;
    writeln!(observer.log, "{HEADER}").unwrap();
    let result = (|| -> Result<(), String> {
        watch.check()?;
        let (board, tick) = observer.identify(&Mode::StartupOnly)?;
        observer.ensure_running(&Mode::StartupOnly, board, tick)?;
        observer.power()?;
        if !observer.rx.is_empty() {
            return Err("Unexpected serial data before listening".into());
        }
        observer.listen_ids = Some(Default::default());
        observer.start_raw(Bus::Hs29, true)?;
        observer.add_filter(CAN, &Bus::Hs29.filter(None))?;
        for i in 1..=16 {
            watch.step.store(i, std::sync::atomic::Ordering::Release);
            let end = Instant::now() + Duration::from_secs(1);
            while Instant::now() < end {
                watch.check()?;
                if let Some(frame) =
                    observer.next(end.min(Instant::now() + Duration::from_millis(100)))?
                {
                    observer.ingest(&frame)?;
                }
            }
            if !stable() {
                return Err("USB connection changed".into());
            }
            let ids = observer.listen_ids.as_ref().unwrap();
            watch.activity(format!(
                "{} frames · {} identifiers",
                observer.count,
                ids.len()
            ));
            if ids.iter().any(|id| matches!(id >> 16, 0x18da | 0x18db)) {
                return Err("Diagnostic traffic already present. Close other testers.".into());
            }
        }
        Ok(())
    })();
    let failures = if observer.pipe.opening {
        observer.close()
    } else {
        vec![]
    };
    let mut raw = std::mem::take(&mut observer.log);
    let status = if !failures.is_empty() {
        Err(format!("Cleanup uncertain · {}", failures.join(" · ")))
    } else {
        result.and_then(|_| watch.check())
    };
    if let Err(e) = status {
        writeln!(raw, "# result Incomplete session · {e}").unwrap();
        return crate::AutoReading {
            raw,
            log: String::new(),
            note: e,
            retry: false,
        };
    }
    let a = crate::inspect_log(raw.clone(), true);
    let Some(vin) = crate::capture::diesel_identity(&a) else {
        return crate::AutoReading {
            raw,
            log: String::new(),
            note: "Waiting for a repeated 2008 TDV8 VIN. Check ignition.".into(),
            retry: true,
        };
    };
    watch.step.store(17, std::sync::atomic::Ordering::Release);
    let (note, log) = automatic_addresses(io, scan, &vin, stable);
    crate::AutoReading {
        raw,
        log,
        note,
        retry: false,
    }
}

pub(super) fn automatic_addresses(
    io: &mut impl Pipe,
    scan: &SurveyControl,
    vin: &str,
    stable: impl Fn() -> bool,
) -> (String, String) {
    // All reads remain on the same exclusive callout. Recheck the board
    // and power after closing listen mode, before addressing any module.
    let mut reader = link(io);
    reader.automatic = true;
    let result = (|| -> Result<(), String> {
        scan.check()?;
        if !stable() {
            return Err("USB connection changed".into());
        }
        let (board, tick) = reader.identify(&Mode::StartupOnly)?;
        if !board.reference_match() || board.state != 1 || tick == 0 {
            return Err("Adapter state changed after listening".into());
        }
        reader.power()?;
        if !reader.rx.is_empty() || !stable() {
            return Err("Adapter changed after listening".into());
        }
        reader.address_scan(2008, "3.6 TDV8", scan, Some(vin))
    })();
    let failures = reader.close();
    let mut note = match result.and_then(|_| scan.check()) {
        Ok(()) if stable() => "Address scan finished".to_owned(),
        Ok(()) => "Incomplete session · USB connection changed".to_owned(),
        Err(e) => format!("Incomplete session · {e}"),
    };
    write!(note, " · {} received frames", reader.count).unwrap();
    if !failures.is_empty() {
        write!(note, " Cleanup incomplete · {}", failures.join(", ")).unwrap();
    }
    reader.supply.report(&mut note);
    note.push_str(&reader.journal);
    let log = crate::annotate_scan(reader.log, note.clone(), "address".into(), 2008);
    (note, log)
}
