// Compile the actual stdio server with local inventory symbols instead of
// the two glob imports from rrdiagnostics. Only run against a test socket.
fn main() {
    if std::env::args().skip(1).eq(["--app", "--usb"]) {
        peer::run()
    }
}

mod peer {
    include!("../src/bin/rr-mcp.rs");

    pub fn run() {
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        assert!(home.starts_with("/tmp") && home.join("rr-test-usb-peer").is_file());
        main().unwrap()
    }

    struct BoardObservation(bool);
    impl BoardObservation {
        fn recheck(self) -> Result<[u8; 18], String> {
            let mut binding = [3; 18];
            binding[..2].copy_from_slice(&0x0100u16.to_be_bytes());
            self.0
                .then_some(binding)
                .ok_or("Test adapter changed".into())
        }
    }

    struct UsbBaseline;
    fn prepare_usb() -> Result<UsbBaseline, String> {
        Ok(UsbBaseline)
    }
    fn watch_usb_until(
        seconds: u8,
        baseline: Option<UsbBaseline>,
        cancelled: impl Fn() -> bool,
    ) -> Result<(String, Option<BoardObservation>), String> {
        // The parent releases the session while this watch is in flight.
        if seconds == 4 {
            let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
            std::fs::write(home.join("watch-started"), "").unwrap();
            let start = std::time::Instant::now();
            while !home.join("finish-watch").exists() {
                if cancelled() {
                    std::fs::write(home.join("watch-cancelled"), "").unwrap();
                }
                if start.elapsed().as_secs() >= 5 {
                    return Err("Test watch timed out".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        let status = match seconds {
            0 => "unstable_observation",
            1 => "different_layout",
            2 => "ambiguous",
            3 | 4 | 90 => "reference_layout_only",
            _ => return Err("Test scan failed".into()),
        };
        let observation =
            (status == "reference_layout_only").then_some(BoardObservation(seconds != 3));
        Ok((
            json!({"synthetic":true, "prepared":baseline.is_some(), "metadata":{"status":status}})
                .to_string(),
            observation,
        ))
    }
}
