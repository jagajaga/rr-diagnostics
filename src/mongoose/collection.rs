//! Numeric USB evidence for first contact. No interfaces claimed or model commands.
//! Names may be useful for matching a clone locally. Never include them in the report.
use super::*;
use serde_json::{Value, json};
use std::time::Instant;

fn recognized(vid: u16, descriptions: [Option<&str>; 2]) -> bool {
    vid == 0x18e1
        || descriptions.into_iter().flatten().any(|name| {
            let name = name.to_ascii_lowercase();
            ["mongoose", "drewtech", "drew tech", "jlr"]
                .iter()
                .any(|key| name.contains(key))
        })
}

#[derive(Clone, PartialEq, Eq)]
struct Item<K> {
    key: K,
    vid: u16,
    pid: u16,
    revision: u16,
    candidate: bool,
}
fn select<'a, K: Eq>(baseline: &[Item<K>], current: &'a [Item<K>]) -> Vec<&'a Item<K>> {
    current
        .iter()
        .filter(|item| item.candidate || !baseline.contains(item))
        .collect()
}

fn scan() -> Result<Vec<(Item<nusb::DeviceId>, nusb::DeviceInfo)>, String> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|_| "USB enumeration failed")?;
    Ok(devices
        .map(|d| {
            (
                Item {
                    key: d.id(),
                    vid: d.vendor_id(),
                    pid: d.product_id(),
                    revision: d.device_version(),
                    candidate: recognized(
                        d.vendor_id(),
                        [d.manufacturer_string(), d.product_string()],
                    ),
                },
                d,
            )
        })
        .collect())
}
// Keep the enumeration identity and configuration off the MCP interface.
// This digest correlates two observations on one Mac. It is not a device
// credential or proof of adapter authenticity.
pub(crate) type BoardMatch = [u8; 18];

fn fingerprint(registry: u64, release: u16, config: &[u8]) -> BoardMatch {
    use sha2::{Digest, Sha256};
    let hash = Sha256::new()
        .chain_update(b"rr-board-v1")
        .chain_update(registry.to_be_bytes())
        .chain_update(release.to_be_bytes())
        .chain_update(config)
        .finalize();
    let mut result = [0; 18];
    result[..2].copy_from_slice(&release.to_be_bytes());
    result[2..].copy_from_slice(&hash[..16]);
    result
}

pub(super) fn board_match(info: &nusb::DeviceInfo, config: &[u8]) -> Option<BoardMatch> {
    #[cfg(target_os = "macos")]
    return Some(fingerprint(
        info.registry_entry_id(),
        info.device_version(),
        config,
    ));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (info, config);
        None
    }
}

fn inspect(info: &nusb::DeviceInfo) -> (Value, Option<BoardMatch>) {
    let interfaces=info.interfaces().take(32).map(|i|json!({
        "number":i.interface_number(),"class":i.class(),"subclass":i.subclass(),"protocol":i.protocol()
    })).collect::<Vec<_>>();
    let mut report =
        json!({"interfaces":interfaces,"status":"unverified_identifier","device_opened":false});
    if (info.vendor_id(), info.product_id()) != (0x18e1, 0x0104) {
        return (report, None);
    }
    report["one_matching_serial_port"] = json!(serial::path().is_ok());
    let Ok(device) = info.open().wait() else {
        report["status"] = json!("descriptor_access_failed");
        return (report, None);
    };
    report["device_opened"] = json!(true);
    let Ok(config) = device.active_configuration() else {
        report["status"] = json!("no_active_configuration");
        return (report, None);
    };
    let binding = describe_config(&mut report, &config, info.speed())
        .then(|| board_match(info, config.as_bytes()))
        .flatten();
    (report, binding)
}

fn describe_config(
    report: &mut Value,
    config: &nusb::descriptors::ConfigurationDescriptor<'_>,
    speed: Option<nusb::Speed>,
) -> bool {
    report["configuration"] = json!({"value":config.configuration_value(), "interfaces":config.num_interfaces(),
        "speed":speed.map(|s|format!("{s:?}"))});
    let mut endpoints = vec![];
    for interface in config.interface_alt_settings() {
        for e in interface.endpoints() {
            if endpoints.len() >= 64 {
                report["status"] = json!("too_many_endpoints");
                return false;
            }
            endpoints.push(json!({"interface":interface.interface_number(),"alternate":interface.alternate_setting(),
                "address":format!("{:02X}",e.address()), "attributes":e.attributes(), "interval":e.interval(),
                "type":format!("{:?}",e.transfer_type()),"max_packet":e.max_packet_size(),"raw_max_packet":e.max_packet_size_raw()}));
        }
    }
    report["endpoints"] = json!(endpoints);
    if let Err(issue) = validate_configuration(config, speed) {
        report["status"] = json!("different_layout");
        report["layout_issue"] = json!(issue);
        return false;
    }
    report["status"] = json!("reference_layout_only");
    true
}

fn describe<K: Eq>(selected: &[&Item<K>]) -> Value {
    let mut report = json!({"state":"no_candidate","active_commands":false,"vehicle_verified":false,
        "next":"No matching USB device. Check the Mac accessory prompt and data cable. Start the watch before inserting an unknown revision."});
    if selected.len() > 1 {
        report["state"] = json!("ambiguous");
        report["next"] = json!(
            "Multiple candidates or USB changes. Repeat with one cable and no other device changes."
        );
    } else if let [item] = selected {
        report["state"] = json!(if item.candidate {
            "possible_adapter"
        } else {
            "unidentified_insertion"
        });
        report["usb_id"] = json!(format!("{:04X}:{:04X}", item.vid, item.pid));
        report["device_release"] = json!(format!("{:04X}", item.revision));
        report["next"] = json!(
            "Check the physical cable label and a known-good reference trace. USB identifiers alone do not establish firmware, bus or vehicle support. Do not send probes."
        );
    }
    report
}

fn advise(report: &mut Value, stable: bool) {
    if !stable && report["metadata"]["status"] == "reference_layout_only" {
        report["metadata"]["status"] = json!("unstable_observation");
        report["next"] = json!(
            "Run a USB watch with wait_seconds 90. Two matching samples are required for board review."
        );
    } else if report["metadata"]["status"] == "reference_layout_only" {
        report["next"] = json!(
            "With the operator present and the vehicle end disconnected, request_session action board asks for local review. Stop after the result. The layout cannot establish firmware or vehicle support."
        );
    }
}

static WATCH: std::sync::Mutex<()> = std::sync::Mutex::new(());
// Kept in this process only. Neither the enumeration key nor a path goes
// over MCP. The app still has to review its own device before opening it.
pub struct BoardObservation {
    item: Item<nusb::DeviceId>,
    metadata: Value,
    binding: BoardMatch,
    at: Instant,
}

fn matches_observation<K: Eq>(
    item: &Item<K>,
    metadata: &Value,
    current: &Item<K>,
    observed: &Value,
    age: Duration,
) -> bool {
    age < Duration::from_secs(60)
        && item == current
        && (item.vid, item.pid) == (0x18e1, 0x0104)
        && item.candidate
        && metadata["status"] == "reference_layout_only"
        && metadata == observed
}

impl BoardObservation {
    pub fn recheck(self) -> Result<BoardMatch, String> {
        let changed = "USB observation expired or changed. Run collect_usb again.";
        if self.at.elapsed() >= Duration::from_secs(60) {
            return Err(changed.into());
        }
        let mut candidates = scan()?.into_iter().filter(|(item, _)| item.candidate);
        let Some((current, info)) = candidates.next() else {
            return Err(changed.into());
        };
        if candidates.next().is_some() || self.item != current {
            return Err(changed.into());
        }
        let (metadata, binding) = inspect(&info);
        if binding != Some(self.binding)
            || !matches_observation(
                &self.item,
                &self.metadata,
                &current,
                &metadata,
                self.at.elapsed(),
            )
        {
            return Err(changed.into());
        }
        Ok(self.binding)
    }
}

pub fn collect_usb(wait_seconds: u8) -> Result<String, String> {
    watch_usb(wait_seconds).map(|(report, _)| report)
}

pub fn watch_usb(wait_seconds: u8) -> Result<(String, Option<BoardObservation>), String> {
    if wait_seconds > 90 {
        return Err("Wait must be 0 to 90 seconds".into());
    }
    let _guard = WATCH
        .try_lock()
        .map_err(|_| "A USB watch is already running")?;
    let start = Instant::now();
    let mut rows = scan()?;
    let baseline = rows
        .iter()
        .map(|(item, _)| item.clone())
        .collect::<Vec<_>>();
    let mut last = None;
    loop {
        let now = rows
            .iter()
            .map(|(item, _)| item.clone())
            .collect::<Vec<_>>();
        let selected = select(&baseline, &now);
        let expired = start.elapsed() >= Duration::from_secs(wait_seconds.into());
        let keys = selected.iter().copied().cloned().collect::<Vec<_>>();
        // Let the device settle for two consecutive samples unless asked for an immediate snapshot.
        let stable = !selected.is_empty() && last.as_ref() == Some(&keys);
        if expired || stable {
            let mut report = describe(&selected);
            report["elapsed_ms"] = json!(start.elapsed().as_millis());
            report["stable_samples"] = json!(stable);
            let mut observation = None;
            if let [only] = selected.as_slice()
                && let Some((_, info)) = rows.iter().find(|(d, _)| d.key == only.key)
            {
                let (metadata, binding) = inspect(info);
                report["metadata"] = metadata;
                advise(&mut report, stable);
                if stable && let Some(binding) = binding {
                    observation = Some(BoardObservation {
                        item: (**only).clone(),
                        binding,
                        metadata: report["metadata"].clone(),
                        at: Instant::now(),
                    });
                }
            }
            return Ok((report.to_string(), observation));
        }
        last = Some(keys);
        std::thread::sleep(Duration::from_millis(500));
        rows = scan()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn board_fingerprint_distinguishes_reinsertions_with_identical_descriptors() {
        let key = fingerprint(0x100000005, 0x104, &[1, 2, 3]);
        assert_eq!(key, fingerprint(0x100000005, 0x104, &[1, 2, 3]));
        assert_eq!(key[..2], [1, 4]);
        assert_ne!(key, fingerprint(5, 0x104, &[1, 2, 3]));
        assert_ne!(key, fingerprint(0x100000005, 0x104, &[1, 2, 4]));
        assert_ne!(key, fingerprint(0x100000005, 0x105, &[1, 2, 3]));
    }

    #[test]
    fn board_observation_requires_same_device_revision_layout_and_freshness() {
        let item = Item {
            key: 12,
            vid: 0x18e1,
            pid: 0x0104,
            revision: 0x100,
            candidate: true,
        };
        let metadata = json!({"status":"reference_layout_only","endpoints":[1,130]});
        let accepts = |now: &Item<i32>, observed: &Value, age| {
            matches_observation(&item, &metadata, now, observed, Duration::from_secs(age))
        };
        assert!(accepts(&item, &metadata, 59));
        assert!(!accepts(&item, &metadata, 60));
        for other in [
            Item {
                key: 13,
                ..item.clone()
            },
            Item {
                revision: 0x101,
                ..item.clone()
            },
            Item {
                pid: 0x22,
                ..item.clone()
            },
            Item {
                candidate: false,
                ..item.clone()
            },
        ] {
            assert!(!accepts(&other, &metadata, 0));
        }
        for other in [
            json!({"status":"reference_layout_only","endpoints":[1,131]}),
            json!({"status":"different_layout"}),
            json!({"status":"unstable_observation"}),
        ] {
            assert!(!accepts(&item, &other, 0));
            assert!(
                !matches_observation(&item, &other, &item, &other, Duration::ZERO)
                    || other["status"] == "reference_layout_only"
            );
        }
    }

    #[test]
    fn usb_watch_requires_two_matching_samples_for_board_advice() {
        for (status, stable, recommend) in [
            ("reference_layout_only", true, true),
            ("reference_layout_only", false, false),
            ("different_layout", true, false),
            ("unverified_identifier", false, false),
        ] {
            let mut r = json!({"metadata":{"status":status},"next":"stop"});
            advise(&mut r, stable);
            assert_eq!(
                r["next"].as_str().unwrap().contains("action board"),
                recommend
            );
            assert_eq!(
                r["metadata"]["status"] == "reference_layout_only",
                recommend
            );
        }
    }

    #[test]
    fn usb_evidence_excludes_unrelated_baseline_and_rejects_ambiguity() {
        let item = |key, vid, pid| Item {
            key,
            vid,
            pid,
            revision: 0x100,
            candidate: recognized(vid, [None, None]),
        };
        let baseline = [item(1, 0xabcd, 0x9876)];
        let before = describe(&select(&baseline, &baseline));
        assert_eq!(before["state"], "no_candidate");
        assert!(!before.to_string().contains("ABCD"));
        let mut now = vec![baseline[0].clone(), item(2, 0x1234, 0x5678)];
        let inserted = describe(&select(&baseline, &now));
        assert_eq!(inserted["usb_id"], "1234:5678");
        assert_eq!(inserted["state"], "unidentified_insertion");
        now.push(item(3, 0x18e1, 0x0104));
        let many = describe(&select(&baseline, &now));
        assert_eq!(many["state"], "ambiguous");
        assert!(many.get("usb_id").is_none());
        let known = describe(&select(&now, &now));
        assert_eq!(known["usb_id"], "18E1:0104");
        assert_eq!(known["vehicle_verified"], false);
        assert!(recognized(0, [Some("Mongoose JLR"), None]));
        assert!(collect_usb(91).is_err());
    }
}

pub(super) fn unique_board() -> Result<nusb::DeviceInfo, String> {
    let mut candidates = scan()?.into_iter().filter(|(item, _)| item.candidate);
    let Some((item, info)) = candidates.next() else {
        return Err("No Mongoose candidate connected.".into());
    };
    if candidates.next().is_some() {
        return Err("Multiple USB candidates. Connect only one adapter.".into());
    }
    if (item.vid, item.pid) != (0x18e1, 0x0104) {
        return Err("This USB ID has no supported board check.".into());
    }
    Ok(info)
}

#[test]
fn report_explains_mismatch_without_granting_review() {
    use super::layout::tests::SPLIT;
    use nusb::{Speed, descriptors::ConfigurationDescriptor};
    let describe = |raw: &[u8]| {
        let mut report = json!({});
        let eligible = describe_config(
            &mut report,
            &ConfigurationDescriptor::new(raw).unwrap(),
            Some(Speed::Full),
        );
        (eligible, report)
    };
    let (eligible, report) = describe(&SPLIT);
    assert!(eligible);
    assert_eq!(report["status"], "reference_layout_only");
    assert_eq!(report["configuration"]["interfaces"], 2);
    assert_eq!(report["configuration"]["speed"], "Full");
    assert!(report.get("layout_issue").is_none());

    let mut raw = SPLIT;
    raw[51] = 8;
    let (eligible, report) = describe(&raw);
    assert!(!eligible);
    assert_eq!(report["status"], "different_layout");
    assert!(
        report["layout_issue"]
            .as_str()
            .unwrap()
            .contains("packet size")
    );
    assert_eq!(report["endpoints"][2]["max_packet"], 64);
    assert_eq!(report["endpoints"][2]["raw_max_packet"], 2112);
    let mut raw = SPLIT;
    raw[33] = 1;
    let (eligible, report) = describe(&raw);
    assert!(!eligible);
    assert_eq!(report["endpoints"][2]["alternate"], 1);
    assert!(
        report["layout_issue"]
            .as_str()
            .unwrap()
            .contains("alternate")
    );
}
