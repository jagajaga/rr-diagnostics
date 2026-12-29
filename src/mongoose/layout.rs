//! USB topology checks shared by the metadata watch, serial callout and direct USB.
//! Matching the endpoints cannot establish that the board protocol is supported.
use nusb::{Speed, descriptors::ConfigurationDescriptor};
use std::collections::BTreeSet;

pub(super) const READ_SIZE: usize = 8192;

#[derive(Debug)]
pub(super) struct UsbLayout {
    pub interrupt: (u8, u8, usize),
    pub bulk: BulkLayout,
    pub numbers: BTreeSet<u8>,
}

#[derive(Debug)]
pub(super) struct BulkLayout {
    pub number: u8,
    pub rx: usize,
    pub tx: usize,
}

fn bulk_packet(size: usize, speed: Option<Speed>) -> bool {
    match size {
        8 | 16 | 32 | 64 => matches!(speed, None | Some(Speed::Full)),
        512 => matches!(speed, None | Some(Speed::High)),
        1024 => matches!(speed, None | Some(Speed::Super | Speed::SuperPlus)),
        _ => false,
    }
}

// Walk every descriptor. The convenience iterators skip too-short entries and
// stop at malformed tails, which could otherwise hide an additional endpoint.
pub(super) fn validate_configuration(
    config: &ConfigurationDescriptor<'_>,
    speed: Option<Speed>,
) -> Result<UsbLayout, String> {
    let bytes = config.as_bytes();
    if bytes[0] != 9
        || usize::from(u16::from_le_bytes([bytes[2], bytes[3]])) != bytes.len()
        || config.configuration_value() == 0
        || !matches!(config.num_interfaces(), 1 | 2)
    {
        return Err("Unsupported USB configuration header or interface count".into());
    }
    let mut numbers = BTreeSet::new();
    let mut interface = None;
    let mut remaining = 0u8;
    let mut input = None;
    let mut output = None;
    let mut interrupt = None;
    let mut descriptors = config.descriptors();
    for d in descriptors.by_ref() {
        match d.descriptor_type() {
            4 => {
                if remaining != 0 || d.len() != 9 || d[4] == 0 {
                    return Err("USB interface length or endpoint count differs".into());
                }
                if d[3] != 0 || d[2] >= config.num_interfaces() || !numbers.insert(d[2]) {
                    return Err("Unexpected USB interface number or alternate setting".into());
                }
                interface = Some(d[2]);
                remaining = d[4];
            }
            5 => {
                let number = interface.ok_or("USB endpoint before interface")?;
                remaining = remaining.checked_sub(1).ok_or("Extra USB endpoint")?;
                if d.len() != 7 {
                    return Err("Unsupported USB endpoint descriptor length".into());
                }
                // Do not mask off reserved bits or high-bandwidth multipliers.
                let size = usize::from(u16::from_le_bytes([d[4], d[5]]));
                match (d[2], d[3]) {
                    (addr @ (0x01 | 0x82), 2) => {
                        if !bulk_packet(size, speed) {
                            return Err(format!(
                                "Unsupported bulk packet size {size} at {addr:02X}"
                            ));
                        }
                        let slot = if addr == 0x82 {
                            &mut input
                        } else {
                            &mut output
                        };
                        if slot.replace((number, size)).is_some() {
                            return Err(format!("Duplicate USB endpoint {addr:02X}"));
                        }
                    }
                    (0x83, 3) if interrupt.is_none() && (1..=1024).contains(&size) && d[6] != 0 => {
                        interrupt = Some((number, 0x83, size, d[6]));
                    }
                    _ => return Err(format!("Unexpected or invalid USB endpoint {:02X}", d[2])),
                }
            }
            // Interface associations, class-specific and companion descriptors
            // do not supply standard interfaces or endpoints.
            11 | 0x20..=0xff => (),
            _ => return Err("Unexpected USB descriptor type".into()),
        }
    }
    if !descriptors.as_bytes().is_empty()
        || remaining != 0
        || numbers.len() != usize::from(config.num_interfaces())
    {
        return Err("Incomplete USB descriptors or inconsistent counts".into());
    }
    let (bulk, rx) = input.ok_or("Missing JLR bulk input")?;
    let (out, tx) = output.ok_or("Missing JLR bulk output")?;
    let (number, addr, size, interval) = interrupt.ok_or("Missing JLR interrupt input")?;
    if bulk != out || (rx != tx && rx.max(tx) > 64) {
        return Err("JLR bulk endpoints require a shared interface and link speed".into());
    }
    if (rx <= 64 && size > 64) || (rx > 64 && interval > 16) {
        return Err("USB interrupt size or interval incompatible with bulk endpoints".into());
    }
    Ok(UsbLayout {
        interrupt: (number, addr, size),
        bulk: BulkLayout {
            number: bulk,
            rx,
            tx,
        },
        numbers,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    // Synthetic descriptor shapes, independent of any captured board response.
    const SINGLE: [u8; 39] = [
        9, 2, 39, 0, 1, 1, 0, 128, 50, 9, 4, 0, 0, 3, 255, 0, 0, 0, 7, 5, 0x83, 3, 16, 0, 8, 7, 5,
        1, 2, 64, 0, 0, 7, 5, 0x82, 2, 64, 0, 0,
    ];
    pub(in crate::mongoose) const SPLIT: [u8; 53] = [
        9, 2, 53, 0, 2, 1, 0, 128, 50, 9, 4, 0, 0, 1, 2, 2, 1, 0, 5, 0x24, 0, 0x10, 1, 7, 5, 0x83,
        3, 16, 0, 8, 9, 4, 1, 0, 2, 10, 0, 0, 0, 7, 5, 1, 2, 64, 0, 0, 7, 5, 0x82, 2, 64, 0, 0,
    ];

    fn check(bytes: &[u8], speed: Option<Speed>) -> Result<UsbLayout, String> {
        validate_configuration(&ConfigurationDescriptor::new(bytes).unwrap(), speed)
    }

    #[test]
    fn one_or_two_interfaces_and_class_descriptors() {
        let single = check(&SINGLE, None).unwrap();
        assert_eq!(single.bulk.number, 0);
        assert_eq!(single.interrupt, (0, 0x83, 16));
        assert_eq!(single.numbers, BTreeSet::from([0]));
        let split = check(&SPLIT, Some(Speed::Full)).unwrap();
        assert_eq!(split.bulk.number, 1);
        assert_eq!(split.interrupt, (0, 0x83, 16));
        assert_eq!(split.numbers, BTreeSet::from([0, 1]));
    }

    #[test]
    fn require_usable_packets_for_both_directions() {
        for (speed, sizes) in [
            (Speed::Low, &[][..]),
            (Speed::Full, &[8, 16, 32, 64]),
            (Speed::High, &[512]),
            (Speed::Super, &[1024]),
            (Speed::SuperPlus, &[1024]),
        ] {
            for size in [
                0u16, 1, 8, 16, 32, 63, 64, 65, 128, 256, 512, 1024, 0x840, 0x8040,
            ] {
                let mut raw = SINGLE;
                for offset in [29, 36] {
                    raw[offset..offset + 2].copy_from_slice(&size.to_le_bytes());
                }
                let allowed = sizes.contains(&size);
                assert_eq!(
                    check(&raw, Some(speed)).is_ok(),
                    allowed,
                    "{speed:?} {size}"
                );
                if allowed {
                    assert_eq!(READ_SIZE % usize::from(size), 0);
                    assert!(check(&raw, None).is_ok());
                }
            }
        }
        let mut raw = SINGLE;
        raw[36..38].copy_from_slice(&512u16.to_le_bytes());
        assert!(check(&raw, None).is_err());
    }

    #[test]
    fn malformed_counts_duplicates_and_reserved_bits() {
        for (at, value) in [
            (4, 1),
            (4, 3),
            (5, 0),
            (12, 1),
            (13, 2),
            (25, 0x81),
            (26, 0x83),
            (27, 0),
            (27, 65),
            (28, 8),
            (29, 0),
            (32, 0),
            (33, 1),
            (34, 3),
            (41, 0x82),
            (42, 3),
            (43, 0),
            (44, 8),
            (48, 1),
            (49, 0x82),
            (50, 0),
            (51, 0x80),
        ] {
            let mut raw = SPLIT;
            raw[at] = value;
            assert!(check(&raw, None).is_err(), "accepted {at} = {value}");
        }
        // Both directions present but spread across different interfaces.
        let mut split = SPLIT.to_vec();
        split[13] = 2;
        split[34] = 1;
        split[30..46].rotate_right(7);
        assert!(
            check(&split, None)
                .unwrap_err()
                .contains("shared interface")
        );
    }

    #[test]
    fn reject_hidden_trailing_descriptors() {
        for suffix in [
            &[0][..],
            &[0, 4],
            &[9, 4, 0],
            &[2, 5],
            &[1, 5],
            &[7, 5, 4, 3, 8, 0, 1],
            &[9, 4, 0, 1, 0, 255, 0, 0, 0],
        ] {
            let mut raw = SINGLE.to_vec();
            raw.extend_from_slice(suffix);
            raw[2] = raw.len() as u8;
            assert!(check(&raw, None).is_err(), "{suffix:?}");
        }
    }
}
