use super::*;
use std::sync::Arc;

// Interrupt on the first fragment of a reply. The rest of that reply must
// still be consumed before cleanup, even when it is a fragmented board ID.
struct StartupPeer {
    fake: Fake,
    echo: bool,
    cold: bool,
    stop_at: usize,
    cancel: Option<Box<dyn FnOnce()>>,
}

impl Pipe for StartupPeer {
    fn needs_echo(&self) -> bool {
        self.echo
    }

    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        assert!(self.fake.queue.is_empty(), "previous reply still in flight");
        assert_eq!(word(data, 4), DEVICE, "unexpected channel command");
        self.fake.send(data)?;
        if word(data, 8) == 0x109 {
            let mut reply: Vec<_> = self.fake.queue.drain(..).flatten().collect();
            let cold = self.cold && !self.fake.ops.contains(&0x103);
            set_board_state(&mut reply, if cold { 2 } else { 1 });
            self.fake.queue.extend(reply.chunks(13).map(<[u8]>::to_vec));
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let part = self.fake.receive(timeout)?;
        if part.is_some()
            && self.fake.ops.len() == self.stop_at
            && let Some(stop) = self.cancel.take()
        {
            stop();
        }
        Ok(part)
    }
}

#[derive(Clone, Copy, Debug)]
enum Operation {
    Survey,
    Monitor,
    Telemetry29,
    Obd29,
    Readiness29,
    Vin29,
    Cal29,
    Freeze29,
    Fault29,
}

fn interrupt(op: Operation, echo: bool, cold: bool, stop_at: usize, fail_close: bool) {
    let survey = Arc::new(SurveyControl::new());
    let monitor = Arc::new(MonitorControl::new());
    let mode = match op {
        Operation::Survey => Mode::Survey(2008, "3.6 TDV8".into(), survey.clone()),
        Operation::Telemetry29 => Mode::Telemetry29(monitor.clone()),
        Operation::Monitor => Mode::Monitor(monitor.clone()),
        Operation::Readiness29 => Mode::Readiness29(survey.clone()),
        Operation::Obd29 => Mode::Obd29(survey.clone()),
        Operation::Vin29 => Mode::Vin29(survey.clone()),
        Operation::Cal29 => Mode::Cal29(survey.clone()),
        Operation::Freeze29 => Mode::Freeze29(survey.clone()),
        Operation::Fault29 => Mode::Fault29(survey.clone()),
    };
    let mut peer = StartupPeer {
        fake: Fake {
            fail_at: if fail_close { 5 } else { 0 },
            ..Default::default()
        },
        echo,
        cold,
        stop_at,
        cancel: Some(Box::new(move || match op {
            Operation::Monitor | Operation::Telemetry29 => monitor.stop(),
            _ => survey.stop(),
        })),
    };
    if stop_at == 0 {
        peer.cancel.take().unwrap()();
    }
    let (note, log) = exchange(&mut peer, mode);
    let mut expected = Vec::new();
    if echo {
        expected.push(0x100);
    }
    expected.push(0x109);
    if cold {
        expected.extend([0x103, 0x109]);
    }
    expected.extend([3, 0x109, 12]);
    assert!(stop_at <= expected.len());
    expected.truncate(stop_at);
    if expected.contains(&3) {
        expected.push(5);
    }
    assert_eq!(
        peer.fake.ops, expected,
        "{op:?} echo={echo} cold={cold} stop={stop_at} · {note}"
    );
    assert!(peer.cancel.is_none() && peer.fake.queue.is_empty());
    assert!(
        log.is_empty() && note.contains("Stopped by operator"),
        "{note}"
    );
    assert_eq!(note.contains("Cleanup incomplete"), fail_close, "{note}");
}

#[test]
fn cold_stop_at_every_startup_reply() {
    for op in [
        Operation::Survey,
        Operation::Monitor,
        Operation::Telemetry29,
        Operation::Obd29,
        Operation::Readiness29,
        Operation::Vin29,
        Operation::Cal29,
        Operation::Freeze29,
        Operation::Fault29,
    ] {
        for stop_at in 0..=7 {
            interrupt(op, true, true, stop_at, false);
        }
    }
}

#[test]
fn serial_stop_without_echo_on_cold_and_running_boards() {
    for cold in [true, false] {
        let count = if cold { 6 } else { 4 };
        for stop_at in 0..=count {
            interrupt(Operation::Readiness29, false, cold, stop_at, false);
            interrupt(Operation::Telemetry29, false, cold, stop_at, false);
            interrupt(Operation::Monitor, false, cold, stop_at, false);
        }
    }
}

#[test]
fn stop_on_device_open_keeps_close_failure_visible() {
    interrupt(Operation::Survey, true, true, 5, true);
}
