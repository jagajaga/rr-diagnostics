//! Dedicated Mac approvals and MCP grants for the three DS2 fault reads.
//! A recording is never promoted to a reference. Only the operator's Mac
//! has the reference, so only it can bind the result to that exact plan.
use super::{body_ds2, ds2, heater_ds2};
use crate::gateway;

fn check(log: &str, action: &str, approval: Option<(&str, u16, &str)>) -> Result<bool, String> {
    if log.len() > 65_536 || approval.is_some_and(|(file, _, _)| file.len() > 65_536) {
        return Ok(false);
    }
    let a = ds2::read_recording(log);
    if a.truncated || a.damaged != 0 || a.skipped != 0 || a.responders.len() != 1 {
        return Ok(false);
    }
    Ok(match action {
        "heater" => {
            let r = approval
                .map(|(file, year, engine)| heater_ds2::Reference::load(file, year, engine))
                .transpose()?;
            heater_ds2::recorded(log, &a, r.as_ref())
        }
        "body" => {
            let r = approval
                .map(|(file, year, engine)| body_ds2::Reference::load(file, year, engine))
                .transpose()?;
            body_ds2::recorded(log, &a, r.as_ref())
        }
        "parking" => {
            let r = approval
                .map(|(file, year, engine)| gateway::Reference::load(file, year, engine))
                .transpose()?;
            gateway::recorded(log, r.as_ref())
        }
        _ => false,
    })
}

pub(crate) fn ds2_recording(log: &str, action: &str) -> bool {
    check(log, action, None).unwrap_or(false)
}

#[uniffi::export]
pub fn ds2_result_matches(
    reference: String,
    log: String,
    action: String,
    year: u16,
    engine: String,
) -> bool {
    check(&log, &action, Some((&reference, year, &engine))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BODY: &str = include_str!("../../tests/fixtures/body.jsonl");
    const ENGINE: &str = "3.6 TDV8";

    fn permits(file: &str, log: &str, action: &str) -> bool {
        ds2_result_matches(file.into(), log.into(), action.into(), 2008, ENGINE.into())
    }

    // Only used in memory. All module bytes and labels are synthetic.
    fn sample(module: &str, node: u8, id: u8, count: u8) -> String {
        let header = BODY
            .lines()
            .next()
            .unwrap()
            .replace("BPM", module)
            .replace("synthetic", "recording");
        let mut lines = vec![header];
        let mut pair = |request: &[u8], reply: &[u8]| {
            for (dir, body) in [("tx", request), ("rx", reply)] {
                let mut frame = vec![node, 3 + body.len() as u8];
                frame.extend(body);
                frame.push(frame.iter().fold(0, |acc, n| acc ^ n));
                lines.push(
                    json!({"dir":dir,"t":lines.len(),"data":gateway::hex(&frame)}).to_string(),
                );
            }
        };
        pair(&[0], &[0xa0, id, 2, 3, 4, 5, 6]);
        if module == "PAM" {
            for block in 1..=2 {
                let mut data = [0; 29];
                data[0] = 0xa0;
                data[1] = block;
                pair(&[4, block], &data);
            }
        } else if module == "RAIN" {
            pair(&[4], &[0xa0, count]);
        } else {
            pair(&[4, 0], &[0xa0, count]);
            for i in 1..=count {
                pair(&[4, i], &[0xa0, count, i, 1, 1]);
            }
        }
        lines.join("\n")
    }

    #[test]
    fn exact_recording_and_approval_scope() {
        for (module, action) in [
            ("PAM", "parking"),
            ("RAIN", "body"),
            ("HVAC", "body"),
            ("AHCM", "heater"),
        ] {
            let log = sample(module, 0xed, 1, 2);
            let file = log.replace("recording", "reference");
            assert!(ds2_recording(&log, action));
            assert!(permits(&file, &log, action));
            assert!(!permits(&log, &log, action));
            assert!(!check(&log, action, Some((&file, 2007, ENGINE))).unwrap_or(false));
            assert!(!check(&log, action, Some((&file, 2008, "4.4 V8 AJ"))).unwrap_or(false));
            for other in ["parking", "body", "heater", "current", ""] {
                assert_eq!(ds2_recording(&log, other), other == action);
            }
            // Same model, engine and shape. Each different binding must fail.
            for other in [
                sample(module, 0xec, 1, 2),
                sample(module, 0xed, 7, 2),
                log.replace("123456", "123455"),
            ] {
                assert!(ds2_recording(&other, action));
                assert!(!permits(&file, &other, action));
            }
            for bad in [
                file.clone(),
                log.replace("recording", "incomplete"),
                log.replace("recording", "synthetic"),
                log.replace("\"t\":2", "\"t\":1"),
                log.replace("\"t\":3", "\"t\":2"),
                log.replacen("\"rx\"", "\"tx\"", 1),
                log.replace("\"pin\":8", "\"pin\":7"),
                log.replace("\"t\":1", "\"t\":1,\"extra\":1"),
                log.rsplit_once('\n').unwrap().0.to_string(),
                format!("{log}{}", " ".repeat(65_536)),
            ] {
                assert_ne!(bad, log);
                assert!(!ds2_recording(&bad, action), "{module}");
                assert!(!permits(&file, &bad, action));
            }
        }
    }

    #[test]
    fn fewer_requests_allowed_but_no_new_requests_or_modules() {
        for (module, action) in [("AHCM", "heater"), ("HVAC", "body")] {
            let file = sample(module, 0xed, 1, 2).replace("recording", "reference");
            for n in 0..=3 {
                let log = sample(module, 0xed, 1, n);
                assert!(ds2_recording(&log, action));
                assert_eq!(permits(&file, &log, action), n <= 2);
            }
        }
        let log = BODY.replace("synthetic", "recording");
        let file = BODY.replace("synthetic", "reference");
        assert!(permits(&file, &log, "body"));
        let other = log.replace("BPM", "SCLM");
        assert!(ds2_recording(&other, "body"));
        assert!(!permits(&file, &other, "body"));
    }

    #[test]
    fn heater_alias_limits_and_duplicate_replies() {
        let log = sample("AHCM", 0xed, 1, 8);
        let file = log.replace("recording", "reference").replace("AHCM", "FBH");
        assert!(permits(&file, &log, "heater"));
        assert!(!ds2_recording(&log.replace("AHCM", "FBH"), "heater"));
        assert!(!ds2_recording(&sample("AHCM", 0xed, 1, 9), "heater"));
        let mut lines: Vec<String> = log.lines().map(String::from).collect();
        lines[8] = lines[6].replace("\"t\":6", "\"t\":8");
        let duplicate = lines.join("\n");
        assert_eq!(crate::analyze(duplicate.clone()).heater_faults.len(), 8);
        assert!(!permits(&file, &duplicate, "heater"));
        assert!(!ds2_recording(&duplicate, "heater"));
        let offline =
            include_str!("../../tests/fixtures/ahcm.jsonl").replace("synthetic", "recording");
        assert!(!ds2_recording(&offline, "heater"));
    }
}
