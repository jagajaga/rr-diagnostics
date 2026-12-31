//! Look for minute cadence without knowing how (or whether) the car represents
//! wall time. A duration counter can pass exactly the same test.
use super::{Recording, Sample};

fn minute(raw: u8, packed: bool) -> Option<u8> {
    let n = if packed {
        let ones = raw & 15;
        if ones > 9 {
            return None;
        }
        (raw >> 4) * 10 + ones
    } else {
        raw
    };
    (n < 60).then_some(n)
}

// Every transition brackets a possible minute boundary. Shift all three
// brackets back to the first one and require a common phase. Also account
// for the unchanged runs before and after the boundaries.
fn cadence(
    samples: &[Sample],
    modulus: u8,
    read: impl Fn(&Sample) -> Option<u8>,
) -> Option<(u8, f64, f64)> {
    let first = &samples[0];
    let last = samples.last()?;
    let start = read(first)?;
    if read(last)? != (start + 3) % modulus {
        return None;
    }
    let mut previous = start;
    let mut count = 0;
    let mut lo = (last.time - 180.).max(first.time);
    let mut hi = (first.time + 60.).min(last.time - 120.);
    for pair in samples.windows(2) {
        let current = read(&pair[1])?;
        if current == previous {
            continue;
        }
        if current != (previous + 1) % modulus || count == 3 {
            return None;
        }
        let offset = 60. * f64::from(count);
        lo = lo.max(pair[0].time - offset);
        hi = hi.min(pair[1].time - offset);
        if lo > hi + 0.25 {
            return None;
        }
        previous = current;
        count += 1;
    }
    (count == 3).then_some((start, lo - 0.125, hi + 0.125))
}

impl Recording {
    pub(super) fn minute_search(&self, out: &mut Vec<String>) {
        let mut checked = 0;
        let mut hits = 0;
        let mut toggles = 0;
        let mut toggles_shown = Vec::new();
        for (src, samples) in &self.sources {
            let first = &samples[0];
            if first.size == 0 || !self.continuous(samples, 2.) {
                continue;
            }
            checked += 1;
            // The low bit of a free-running minute counter also toggles at
            // minute boundaries, even when its value is outside 0..59.
            for bit in 0..first.size * 8 {
                let read = |s: &Sample| Some((s.data[bit / 8] >> (bit % 8)) & 1);
                if let Some((_, lo, hi)) = cadence(samples, 2, read) {
                    toggles += 1;
                    if toggles <= 4 {
                        toggles_shown.push(format!(
                            "{src} · byte {} bit {} · first toggle at {:.2}–{:.2} s",
                            bit / 8,
                            bit % 8,
                            (lo - self.first).max(0.),
                            hi - self.first
                        ));
                    }
                }
            }
            for packed in [false, true] {
                let width = if packed { 7 } else { 6 };
                for offset in 0..=first.size as u32 * 8 - width {
                    for little in [true, false] {
                        // Test byte-local fields once. BE offsets start at the MSB.
                        if !little && offset % 8 + width <= 8 {
                            continue;
                        }
                        let shift = if little { offset } else { 64 - width - offset };
                        let read = |s: &Sample| {
                            let bits = if little {
                                u64::from_le_bytes(s.data)
                            } else {
                                u64::from_be_bytes(s.data)
                            };
                            minute(
                                ((bits >> shift) & if packed { 127 } else { 63 }) as u8,
                                packed,
                            )
                        };
                        if let Some((start, lo, hi)) = cadence(samples, 60, read) {
                            hits += 1;
                            if hits <= 4 {
                                let kind = if packed { "BCD" } else { "binary" };
                                let order = if little { "LSB first" } else { "MSB first" };
                                out.push(format!(
                                    "{src} · {kind} bit {offset} ({order}) · {start:02} → {:02} → {:02} → {:02} · first step at {:.2}–{:.2} s",
                                    (start+1)%60,(start+2)%60,(start+3)%60, (lo-self.first).max(0.), hi-self.first
                                ));
                            }
                        }
                    }
                }
            }
        }
        let ids = if checked == 1 { "ID" } else { "IDs" };
        let fields = if hits == 1 { "field" } else { "fields" };
        out.push(format!(
            "Minute search · {checked} {ids} checked · {hits} {fields} with three steps a minute apart."
        ));
        if toggles > 0 {
            let unit = if toggles == 1 { "bit" } else { "bits" };
            out.push(format!("{toggles} {unit} toggled once per minute. Counting starts at bit zero, least significant first."));
            out.extend(toggles_shown);
        }
        if hits > 0 || toggles > 0 {
            out.push("Up to four of each shown. A timer can look identical. Compare with the hands in a second recording.".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(change: impl Fn(usize) -> u16) -> Recording {
        let mut r = Recording::default();
        for j in 0..1800 {
            let value = change(j);
            r.push(
                &format!("({}.{}) ms0 01234567#{value:04X}", j / 10, j % 10),
                true,
            )
            .unwrap();
        }
        r
    }

    fn scan(r: &Recording) -> String {
        let mut out = vec![];
        r.minute_search(&mut out);
        out.join(" ")
    }

    #[test]
    fn resolves_packed_binary_and_bcd_across_byte_and_hour_boundaries() {
        let bcd = make(|j| [0x58, 0x59, 0, 1][(j + 400) / 600] << 5 | (j & 15) as u16);
        let text = scan(&bcd);
        assert!(
            text.contains("BCD bit 4 (MSB first) · 58 → 59 → 00 → 01"),
            "{text}"
        );
        let le = make(|j| u16::swap_bytes([59, 0, 1, 2][(j + 400) / 600] << 6));
        let text = scan(&le);
        assert!(
            text.contains("binary bit 6 (LSB first) · 59 → 00 → 01"),
            "{text}"
        );
    }

    #[test]
    fn checks_minute_ticks_without_assuming_a_clock_value() {
        let r = make(|j| (u16::from(j >= 200) + u16::from(j >= 800) + u16::from(j >= 1400)) << 15);
        let text = scan(&r);
        assert!(
            text.contains("byte 0 bit 7 · first toggle") && text.contains("0 fields"),
            "{text}"
        );
    }

    #[test]
    fn rejects_drift_spikes_missing_edges_and_gaps() {
        let good = |j: usize| ((j + 400) / 600) as u16;
        let mut lost = make(good);
        lost.sources.values_mut().next().unwrap().drain(800..840);
        for bad in [
            lost,
            make(|j| good(j) + u16::from(j == 1025)),
            make(|j| good(j).min(2)),
            make(|j| ((j + 400) / 590) as u16),
            make(|j| j as u16),
        ] {
            let text = scan(&bad);
            assert!(
                text.contains("0 fields") && !text.contains("first toggle"),
                "{text}"
            );
        }
    }
}
