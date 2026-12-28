//! LM 2007–09, cluster diagnostic port. The ISO 9141 line carries DS2,
//! never arbitrary I-bus frames. See TECHNICAL.md for the evidence limits.
use super::*;
use crate::capture::{ds2::valid, heater_ds2::Reference as HeaterReference};
use crate::gateway::{Reference, hex, reads, response};

pub(super) const LINE: u16 = 0x0301;
#[derive(Default)]
pub(super) struct Line {
    pub start: Option<Instant>,
    bytes: Vec<u8>,
    early_len: usize,
}

// Before a matching 0106 only a local echo can be attributed to this read.
// Check the whole stream: an early address byte alone could be the start of
// either an echo or a stale reply. The module parser checks the reply itself.
pub(crate) fn ds2_order_valid(request: &[u8], received: &[u8], early_len: usize) -> bool {
    early_len == 0 || (early_len <= request.len() && received.starts_with(request))
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn receive_line(&mut self, b: &[u8]) -> Result<(), String> {
        let start = self
            .line
            .start
            .ok_or("Unexpected serial data outside a read")?;
        if b.len() < 25
            || long(b, 12) != 0
            || word(b, 20) as usize != b.len() - 24
            || self.line.bytes.len() + b.len() - 24 > 260
        {
            return Err("Unrecognized serial record or receive status".into());
        }
        self.line.bytes.extend(&b[24..]);
        if self.tx != Transmission::Confirmed {
            self.line.early_len = self.line.bytes.len();
        }
        self.count += 1;
        writeln!(
            self.log,
            "{}",
            serde_json::json!({"t":start.elapsed().as_secs_f64(),"dir":"rx","data":hex(&b[24..])})
        )
        .unwrap();
        Ok(())
    }
    pub(super) fn select_pin8(&mut self) -> Result<(), String> {
        self.channel = Some(LINE);
        self.command(LINE, 6, &[0, 0, 0, 0, 0x80, 0x25, 0, 0])?;
        self.command(LINE, 0x12, &[1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0])?;
        self.command(LINE, 0x10, &[1, 0, 0, 0, 0x16, 0, 0, 0, 2, 0, 0, 0])?;
        writeln!(self.journal,"\nPin 8 selection and 9600 8E1 request acknowledged. Parity and electrical routing unverified.").unwrap();
        Ok(())
    }
    fn exchange_ds2(
        &mut self,
        start: Instant,
        req: &[u8],
        control: Option<&SurveyControl>,
    ) -> Result<(), String> {
        if req.is_empty() {
            return Err("DS2 read outside the reference".into());
        }
        if let Some(c) = control {
            c.check()?;
        }
        self.power()?;
        if let Some(c) = control {
            c.check()?;
        }
        if !self.rx.is_empty() {
            return Err("Trailing adapter data before DS2 request".into());
        }
        let mut payload = vec![0u8; 12];
        payload[8] = req.len() as u8;
        payload.extend(req);
        self.line = Line {
            start: Some(start),
            ..Line::default()
        };
        let issued = start.elapsed().as_secs_f64();
        writeln!(self.journal, "DS2 request attempted · {}", hex(req)).unwrap();
        writeln!(
            self.log,
            "{}",
            serde_json::json!({"t":issued,"dir":"tx","data":hex(req)})
        )
        .unwrap();
        let result = self
            .command(LINE, 8, &payload)
            .and_then(|_| self.collect(1300));
        self.line.start = None;
        result?;
        if self.tx != Transmission::Confirmed || !self.rx.is_empty() {
            return Err("Unconfirmed DS2 transmission or incomplete envelope".into());
        }
        if !ds2_order_valid(req, &self.line.bytes, self.line.early_len) {
            return Err("DS2 reply started before transmission confirmation.".into());
        }
        Ok(())
    }

    pub(super) fn body(
        &mut self,
        r: crate::capture::body_ds2::Reference,
        control: &SurveyControl,
    ) -> Result<(), String> {
        control.check()?;
        self.select_pin8()?;
        let start = Instant::now();
        let faults = r.run(|request| {
            self.exchange_ds2(start, request, Some(control))?;
            control.check()?;
            Ok(std::mem::take(&mut self.line.bytes))
        })?;
        writeln!(
            self.journal,
            "{} candidate · {} local records · current state unverified",
            r.module,
            faults.len()
        )
        .unwrap();
        Ok(())
    }

    pub(super) fn heater(
        &mut self,
        r: HeaterReference,
        control: &SurveyControl,
    ) -> Result<(), String> {
        control.check()?;
        if r.max_records > 8 || matches!(r.node, 0 | 0xf1 | 0xff) {
            return Err("Invalid heater reference limits".into());
        }
        self.select_pin8()?;
        let start = Instant::now();
        let id = r.request(0);
        self.exchange_ds2(start, &id, Some(control))?;
        if response(&id, &self.line.bytes)? != r.identity {
            return Err("Heater identity differs from reference. Fault reads withheld.".into());
        }

        // FBH method in the MY07 reference. Step 1 reads the count. Only
        // ask for records both demonstrated in the trace and reported now.
        let mut count = 0;
        let mut seen = Vec::new();
        for index in 0..=r.max_records {
            if index > count {
                break;
            }
            let req = r.request(index + 1);
            self.exchange_ds2(start, &req, Some(control))?;
            let bytes = self.line.bytes.as_slice();
            let reply = bytes.strip_prefix(req.as_slice()).unwrap_or(bytes);
            if !valid(reply) || reply == r.identity || reply[0] != r.node || reply[2] != 0xa0 {
                return Err("Missing, negative or malformed heater reply".into());
            }
            if index == 0 {
                if reply.len() != 5 || reply[3] > r.max_records {
                    return Err(
                        "Invalid heater count or more entries than the reference covers".into(),
                    );
                }
                count = reply[3];
                writeln!(
                    self.journal,
                    "DS2 {:02X} · heater reported {count} records",
                    r.node
                )
                .unwrap();
            } else {
                if reply.len() != 8 || reply[3] != count {
                    return Err("Invalid heater record size or changed count".into());
                }
                // The reply carries no proven index. An exact repeated record
                // could be a late copy of a previous reply. Fail closed.
                let record = [reply[4], reply[5], reply[6]];
                if seen.contains(&record) {
                    return Err("Ambiguous duplicate heater record".into());
                }
                seen.push(record);
                writeln!(
                    self.journal,
                    "Heater record {index}/{count} · local code candidate 0x{:02X}{:02X}",
                    record[0], record[1]
                )
                .unwrap();
            }
        }
        Ok(())
    }
    pub(super) fn parking(&mut self, r: Reference) -> Result<(), String> {
        self.select_pin8()?;
        let start = Instant::now();
        for (idx, req) in reads(r.node).iter().enumerate() {
            self.exchange_ds2(start, req, None)?;
            let reply = response(req, &self.line.bytes)?;
            if idx == 0 && reply != r.identity {
                return Err("Identity differs from reference. Fault reads withheld.".into());
            }
            writeln!(
                self.journal,
                "DS2 {:02X} · accepted {} byte reply",
                r.node,
                reply.len()
            )
            .unwrap();
        }
        Ok(())
    }
}
