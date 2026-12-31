//! Read-only parked collection for the reference serial adapter.
use rrdiagnostics::*;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::time::{Duration, SystemTime};
fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let Some(mode) = args.first().map(String::as_str) else {
        println!("No read authorized");
        return Ok(());
    };
    let inv = mode == "inventory" && args.len() == 4;
    if args.get(1).map(String::as_str) != Some("parked-confirmed")
        || !inv
            && (args.len() != 2
                || !matches!(
                    mode,
                    "obd29"
                        | "freeze29"
                        | "fault29"
                        | "readiness29"
                        | "cal29"
                        | "telemetry29"
                        | "protocol"
                        | "address"
                        | "ms29"
                        | "hs29"
                        | "ms11"
                        | "hs11"
                        | "watch"
                        | "monitor"
                        | "freeze"
                        | "calibration"
                        | "scan"
                ))
    {
        std::process::exit(64)
    }
    let reference = if inv {
        if fs::metadata(&args[2])?.len() > 8 * 1024 * 1024 {
            std::process::exit(65)
        }
        let v = fs::read_to_string(&args[2])?;
        if !address_log(v.clone()) || module_review(v.clone(), args[3].clone()).is_empty() {
            std::process::exit(65)
        }
        v
    } else {
        String::new()
    };
    let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join("Library/Application Support/RRDiagnostics/Recordings")
        .join(format!(
            "RR-{}-{}",
            mode,
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        ));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    println!("Recording {}", dir.file_name().unwrap().to_string_lossy());
    for _ in 0..2 {
        let p = automatic_power(false);
        println!("{} mV {}", p.millivolts, p.issue);
        if !p.ready || p.millivolts < 12200 {
            println!("Hold for stable power");
            std::process::exit(3);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let c = Default::default();
    let v = match mode {
        "address" => {
            let r = automatic_read(Default::default(), c);
            fs::write(dir.join("CAN.log"), r.raw)?;
            VehicleCapture {
                log: r.log,
                note: r.note,
            }
        }
        "inventory" => inventory_capture(&reference, &args[3], true, c),
        "obd29" => emissions_capture(true, true, c),
        "readiness29" => readiness29_capture(true, true, c),
        "freeze29" => freeze29_capture(true, true, c),
        "cal29" => cal29_capture(true, true, c),
        "fault29" => fault29_capture(true, true, c),
        "telemetry29" => telemetry29_capture(true, true, Default::default()),
        "protocol" => protocol_capture(true, c),
        "watch" => activity_capture(true, c),
        "monitor" => monitor_capture(true, true, Default::default()),
        "scan" => jlr_capture("cdc-scan".into(), true),
        "freeze" => freeze_capture(true, true, c),
        "calibration" => calibration_capture(true, true, c),
        "ms29" | "hs29" | "ms11" => jlr_capture(format!("cdc-listen-{mode}"), true),
        "hs11" => jlr_capture("cdc-listen".into(), true),
        _ => unreachable!(),
    };
    let raw = matches!(
        mode,
        "protocol" | "watch" | "ms29" | "hs29" | "ms11" | "hs11"
    );
    let log = if raw || inv || mode == "address" || mode == "scan" {
        v.log
    } else {
        annotate_scan(v.log, v.note.clone(), mode.into(), 2008)
    };
    let file = dir.join(if raw { "CAN.log" } else { "Responses.log" });
    fs::write(&file, &log)?;
    fs::write(dir.join("Journal.txt"), &v.note)?;
    assert_eq!(fs::read_to_string(file)?, log);
    println!(
        "{}",
        v.note
            .lines()
            .filter(|l| !l.contains("→"))
            .take(10)
            .collect::<Vec<_>>()
            .join("\n")
    );
    let log_for_check = if mode == "address" {
        log.clone()
    } else {
        String::new()
    };
    let a = inspect_log(log, raw);
    println!(
        "Packets {} damaged {}, skipped {}, samples {}",
        a.packets.len(),
        a.damaged,
        a.skipped,
        a.samples.len()
    );
    for r in a.address_results {
        println!(
            "{} {} {} {:?}",
            r.module, r.identity, r.fault_response, r.records
        );
    }
    for f in a.faults {
        println!("{} {} {:?}", f.source, f.code, f.status);
    }
    for r in a.samples.iter().take(16) {
        println!("{} {} {}", r.source, r.signal, r.value);
    }
    if v.note.contains("Cleanup")
        || v.note.contains("Incomplete")
        || a.damaged > 0
        || a.truncated
        || a.packets.is_empty()
        || (mode == "address" && !address_log(log_for_check))
    {
        std::process::exit(4)
    }
    Ok(())
}
