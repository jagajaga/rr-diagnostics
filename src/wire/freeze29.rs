//! Frame zero, service 02 only. Discover support independently of service 01.
//! The fixed plan checks advertised sources and re-reads the triggering DTC.
use super::{Bus, CAN, Link, Pipe, SurveyControl, Transmission, freeze, long, obd29, word};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::Ordering;

const MAX_SOURCES: usize = 8;
type Replies = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
pub(super) struct Guard {
    pid: Option<u8>,
    last_time: Option<u32>,
    replies: Replies,
}

impl Guard {
    pub(super) fn check(&mut self, b: &[u8], seq: u16, sent: bool) -> Result<(), String> {
        if self.pid.is_none() || b.len() < 20 || word(b, 0) != 0 || word(b, 2) != CAN {
            return Err("Unexpected 29-bit freeze frame channel or window".into());
        }
        match word(b, 4) {
            10 if !sent && b.len() == 20 && word(b, 6) == seq && long(b, 12) == 0x106 => Ok(()),
            9 if sent
                && b.len() == 36
                && long(b, 12) == 0x100
                && word(b, 20) == 12
                && word(b, 22) == 12 =>
            {
                self.frame(obd29::Row {
                    time: long(b, 16),
                    id: u32::from_be_bytes(b[24..28].try_into().unwrap()),
                    frame: b[28..].try_into().unwrap(),
                })
            }
            _ => Err("Invalid 29-bit freeze frame indication or envelope".into()),
        }
    }

    fn frame(&mut self, row: obd29::Row) -> Result<(), String> {
        let obd29::Row { time, id, frame } = row;
        let pid = self.pid.ok_or("Unexpected freeze frame outside request")?;
        if id & obd29::MASK != obd29::RESPONSE || id > 0x1fffffff || matches!(id as u8, 0xf1 | 0xff)
        {
            return Err(format!("Unexpected freeze frame source {id:08X}"));
        }
        if self
            .last_time
            .is_some_and(|last| time < last || (time == last && self.replies.is_empty()))
        {
            return Err("Repeated or reversed freeze frame adapter time".into());
        }
        self.last_time = Some(time);
        let length = match pid {
            0 => 7,
            2 | 12 | 16 => 5,
            4 | 5 | 11 | 13 => 4,
            _ => return Err(format!("Unexpected frame 00 PID {pid:02X}")),
        };
        if let [3, 0x7f, 2, code, ..] = frame {
            return Err(format!(
                "{id:08X} · frame 00 PID {pid:02X} · negative response {code:02X}"
            ));
        }
        if frame[..4] != [length, 0x42, pid, 0] {
            return Err(format!(
                "{id:08X} · invalid frame 00 reply for PID {pid:02X}"
            ));
        }
        let source = format!("hs0 {id:08X}");
        if self.replies.len() >= MAX_SOURCES || self.replies.contains_key(&source) {
            return Err(format!(
                "Duplicate or excessive freeze frame responder {id:08X}"
            ));
        }
        self.replies
            .insert(source, frame[4..=usize::from(length)].to_vec());
        Ok(())
    }

    fn finish(&mut self) -> Result<Replies, String> {
        self.pid = None;
        if self.replies.is_empty() {
            return Err("No 29-bit freeze frame reply".into());
        }
        Ok(std::mem::take(&mut self.replies))
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn read_freeze29(&mut self, control: &SurveyControl) -> Result<(), String> {
        control.check()?;
        self.freeze29 = Some(Guard::default());
        self.start_raw(Bus::Hs29, false)?;
        self.discovering = false;
        let mut filter = Bus::Hs29.filter(None);
        filter[8..12].copy_from_slice(&obd29::MASK.to_be_bytes());
        filter[12..].copy_from_slice(&obd29::RESPONSE.to_be_bytes());
        control.check()?;
        self.add_filter(CAN, &filter)?;
        let result = freeze::plan(|pid| {
            control.check()?;
            self.power()?;
            control.check()?;
            control.step.fetch_add(1, Ordering::Release);
            let mut data = 0x100u32.to_le_bytes().to_vec();
            data.extend(1000u32.to_le_bytes());
            data.extend(12u32.to_le_bytes());
            data.extend(obd29::FUNCTIONAL.to_be_bytes());
            data.extend([3, 2, pid, 0, 0, 0, 0, 0]);
            writeln!(self.journal, "{:08X} · 02 {pid:02X} 00", obd29::FUNCTIONAL).unwrap();
            self.freeze29.as_mut().unwrap().pid = Some(pid);
            self.command(CAN, 8, &data)?;
            self.collect(1300)?;
            if self.tx != Transmission::Confirmed || !self.rx.is_empty() {
                return Err("Incomplete 29-bit freeze frame transmission or adapter reply".into());
            }
            control.check()?;
            self.freeze29.as_mut().unwrap().finish()
        })?;
        self.journal.push_str(result);
        Ok(())
    }
}

// Adjacent windows always request different PIDs, including the final trigger
// recheck. An empty trigger short-circuits the plan before any recheck.
pub(crate) fn valid_rows(body: &str) -> bool {
    if !body.ends_with('\n') || body.len() > (freeze::PIDS.len() + 3) * MAX_SOURCES * 64 {
        return false;
    }
    let mut rows = body.split_terminator('\n').map(obd29::row).peekable();
    let mut guard = Guard::default();
    freeze::plan(|pid| {
        guard.pid = Some(pid);
        while let Some(Some(row)) = rows.peek() {
            if row.frame[2] != pid {
                break;
            }
            guard.frame(rows.next().unwrap().unwrap())?;
        }
        guard.finish()
    })
    .is_ok()
        && rows.next().is_none()
}
