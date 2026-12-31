//! Read a single vehicle-matched address from a completed address scan.
//! All additional requests are derived from the compiled routes and from
//! the module's own snapshot index. No DTC is supplied by the caller.
use super::{jlr::Read, *};
use crate::capture::archive::{index, record_key};

pub(crate) fn inventory(
    io: &mut impl Pipe,
    control: &SurveyControl,
    stable: impl Fn() -> Result<(), String>,
    request: &targeted::Request,
) -> crate::VehicleCapture {
    let mut l = link(io);
    l.automatic = true;
    let r = request.route;
    let result = (|| -> Result<(), String> {
        stable()?;
        control.check()?;
        let (board, tick) = l.identify(&Mode::StartupOnly)?;
        l.ensure_running(&Mode::StartupOnly, board, tick)?;
        l.power()?;
        l.start_raw(r.bus, false)?;
        l.add_filter(r.bus.channel(), &r.bus.filter(Some(r.target)))?;
        l.inbox.rx = Some(r.target.1);
        let deadline = Some(Instant::now() + Duration::from_secs(30));
        let query = |l: &mut Link<'_, _>, read| {
            stable()?;
            l.checked_query(r, control, read, deadline)
        };
        let vin = query(&mut l, Read::SurveyVin2008)?.ok_or("Missing module VIN")?;
        if &vin[3..] != request.vin.as_bytes() {
            return Err("VIN mismatch".into());
        }
        let mut count = 0;
        if let Some(first) = query(&mut l, Read::SnapshotIndex)? {
            let keys = if r.module == "PCM" {
                let (keys, ignored) = diesel_index(&first)?;
                writeln!(
                    l.journal,
                    "PCM snapshot index · {ignored} zero or repeated keys omitted"
                )
                .unwrap();
                keys
            } else {
                index(&first)?
            };
            for &[a, b, c, n] in &keys {
                let Some(data) = query(&mut l, Read::Snapshot([a, b, c], n))? else {
                    writeln!(
                        l.journal,
                        "Snapshot unavailable · {a:02X}{b:02X}{c:02X} #{n:02X}"
                    )
                    .unwrap();
                    continue;
                };
                if record_key(&data) != Some([a, b, c, n]) {
                    return Err("Snapshot does not match index".into());
                }
                count += 1;
            }
            if !keys.is_empty() && query(&mut l, Read::SnapshotIndex)?.as_ref() != Some(&first) {
                return Err("Snapshot index changed".into());
            }
            writeln!(
                l.journal,
                "Received {count} of {} indexed snapshots",
                keys.len()
            )
            .unwrap();
        } else {
            writeln!(l.journal, "No snapshot index returned").unwrap();
        }
        let mut parts = 0;
        for did in PART_IDS {
            if let Some(bytes) = query(&mut l, Read::Part(did))? {
                writeln!(l.journal, "Part {did:04X} · {} bytes", bytes.len() - 3).unwrap();
                parts += 1;
            } else if !matches!(l.inbox.last_negative, Some(0x31)) {
                writeln!(l.journal, "Part reads stopped at {did:04X}").unwrap();
                break;
            }
        }
        writeln!(l.journal, "Received {parts} identification fields").unwrap();
        stable()
    })();
    let errors = l.close();
    let mut note = match result {
        Ok(()) => format!("{} inventory finished", r.module),
        Err(e) => format!("Incomplete inventory · {e}"),
    };
    if !errors.is_empty() {
        write!(note, " Cleanup incomplete · {}", errors.join(", ")).unwrap();
    }
    l.supply.report(&mut note);
    note.push_str(&l.journal);
    crate::VehicleCapture { log: l.log, note }
}

// This PCM reported two all-zero identifiers and two identical entries
// for one record. Never send a zero diagnostic code or request a duplicate.
// Keep the full original response and repeat it for exact byte comparison.
fn diesel_index(first: &[u8]) -> Result<(Vec<[u8; 4]>, usize), &'static str> {
    let rows = first.strip_prefix(&[0x59, 3]).ok_or("Missing index")?;
    if rows.len() % 4 != 0 || rows.len() / 4 > crate::capture::archive::MAX_RECORDS {
        return Err("Invalid index length");
    }
    let mut keys = vec![];
    let mut ignored = 0;
    for row in rows.chunks_exact(4) {
        let key: [u8; 4] = row.try_into().unwrap();
        if key[3] == 0xff {
            return Err("Unsupported snapshot number");
        }
        if key[..3] == [0; 3] || keys.contains(&key) {
            ignored += 1;
            continue;
        }
        keys.push(key);
    }
    Ok((keys, ignored))
}
#[test]
fn diesel_snapshot_index_excludes_zero_and_deduplicates() {
    let data = [
        0x59, 3, 0, 0, 0, 16, 0, 0, 0, 16, 4, 0x80, 19, 16, 6, 0x5e, 0, 16, 0x12, 0x3a, 34, 16,
        0x12, 0x3a, 34, 16,
    ];
    assert_eq!(
        diesel_index(&data),
        Ok((
            vec![[4, 0x80, 19, 16], [6, 0x5e, 0, 16], [0x12, 0x3a, 34, 16]],
            3
        ))
    );
    assert!(index(&data).is_err());
    assert!(diesel_index(&data[..data.len() - 1]).is_err());
    assert!(diesel_index(&[0x59, 3, 1, 1, 1, 255]).is_err());
}
