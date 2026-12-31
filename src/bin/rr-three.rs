use rrdiagnostics::*;
use std::os::unix::fs::DirBuilderExt;
fn main() {
    if std::env::args().nth(1).as_deref() != Some("parked-II-confirmed") {
        assert!(three_faults(false, Default::default()).log.is_empty());
        println!("No read authorized");
        return;
    }
    let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join("Library/Application Support/RRDiagnostics/Recordings")
        .join(format!(
            "RR-Three-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        ));
    std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    println!("Recording {}", dir.file_name().unwrap().to_string_lossy());
    for _ in 0..2 {
        let p = automatic_power(false);
        println!("{} mV {}", p.millivolts, p.issue);
        if !p.ready {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let r = three_faults(true, Default::default());
    std::fs::write(dir.join("CAN.log"), &r.log).unwrap();
    std::fs::write(dir.join("Journal.txt"), &r.note).unwrap();
    println!("{}", r.note);
    for f in analyze(r.log).faults {
        println!("{} {} {:?}", f.source, f.code, f.status);
    }
}
