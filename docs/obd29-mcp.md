# Read 29-bit emissions samples through MCP

**Use an isolated bench for a fresh read.** This operation sends functional requests. The software tests use synthetic replies. They cannot establish compatibility with a particular V168 adapter or L322. See the [request sequence and hardware limits](obd29.md).

## Ask for one read

1. Enable [app requests](../MCP.md) and connect the client with `rr-mcp --app`. Call `request_session` with `{"action":"obd29"}`. The client cannot choose an address, PID, command, port or path.
2. Show the returned code to the operator. Check the same code in the Mac app and confirm the read there. Review the saved responses and USB journal before separately approving sharing.
3. Poll `coverage` with `{}`. Wait for `app_session.state` to become `ready` and check that the action and code match. If it closes, stop. A true `app_session.synthetic` marks a software source. Even an unmarked recording needs independent verification.
4. Call `diagnose_session` with `{}`. Keep samples from each source separate. Call `request_session` with `{"action":"release"}` when done. Releasing the grant prevents further reads through it. The client can retain information it already received.

## Interpret the result

The `obd29` object appears only for complete response logs that pass the [reader's checks](../src/wire/obd29.rs). The same analysis works offline with `rr-mcp --capture tests/fixtures/obd29.log`, with a separately approved current response recording, and with `analyze_capture` given an inline `log`. A raw CAN recording cannot qualify. If the object is absent, general capture statistics alone do not establish a successful read.

| Field in `obd29` | Meaning |
| --- | --- |
| `sources` | Map of reply source to the eight hex digits of its rechecked service 01 PID 00 mask. An address alone cannot establish module identity. |
| `support_masks` | Map by response source and range, with each checked 00, 20 and 40 bitmap in hex. |
| `compliance` | Category code and description by source, with receipt time. No numeric sample for a standards category. |
| `samples` | Ordered array of `source`, `time` in seconds, `signal` including units and numeric `value`. It can be empty when none of the 11 numeric readings is advertised. |
| `limits` | Interpretation constraints including the default scales used for MAP and MAF. |

In the [synthetic example](../tests/fixtures/obd29.log), `hs0 18DAF110` reports mask `18310000` and 1800 rpm. The second source, `hs0 18DAF118`, reports mask `00180000` and 1801 rpm. The seven samples are sequential. The read does not check fault memory, identify a failed component or change calibration.

## Relay checks

The local request is one action byte `E` plus the four-byte review code. The app and helper independently check the full recording. Only flags 0 and 2 (synthetic) are allowed. A four-byte big-endian length must specify between 1 and 16,384 UTF-8 bytes. The helper rejects oversize headers before reading the body. A grant for 11-bit telemetry, freeze frames or calibration data cannot substitute for this read.
