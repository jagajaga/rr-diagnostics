//! Connector sense on the reference Mongoose. Never infer ignition or safe
//! operating voltage from this indication. Evidence in TECHNICAL.md.
use super::{DEVICE, Link, Pipe, long};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Supply {
    samples: u32,
    min: u32,
    max: u32,
}

impl Supply {
    fn observe(&mut self, mv: u32) -> Result<(), String> {
        // Upstream measured noise up to 7.9 V on a bare connector and a
        // repeated saturated code of 36264 mV on another adapter.
        if mv < 9000 {
            return Err(format!(
                "Missing vehicle power indication · raw {mv} mV. Disconnected input or low supply. Check the bench independently."
            ));
        }
        if mv >= 36264 {
            return Err(format!(
                "Connector reading off scale · raw {mv} mV. Power unknown. Check the adapter and bench independently."
            ));
        }
        if self.samples == 0 {
            self.min = mv;
        }
        self.samples += 1;
        self.min = self.min.min(mv);
        self.max = self.max.max(mv);
        Ok(())
    }

    pub(super) fn report(&self, note: &mut String) {
        if self.samples > 0 {
            write!(note,"\nConnector indications · samples {} · min {} mV · max {} mV · unverified adapter readings",self.samples,self.min,self.max).unwrap();
        }
    }
}

impl<T: Pipe> Link<'_, T> {
    pub(super) fn sense(&mut self) -> Result<u32, String> {
        let v = self.command(DEVICE, 12, &3u32.to_le_bytes())?;
        if v.len() != 28 || long(&v, 20) != 3 {
            return Err("Missing vehicle power indication · invalid connector reply".into());
        }
        Ok(long(&v, 24))
    }
    pub(super) fn power(&mut self) -> Result<(), String> {
        let mv = self.sense()?;
        if self.automatic && !super::auto_range(mv) {
            return Err(format!(
                "Automatic scan stopped · connector indication {mv} mV"
            ));
        }
        self.supply.observe(mv)
    }
}
