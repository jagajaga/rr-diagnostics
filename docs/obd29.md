# 29-bit emissions discovery

**Isolated bench only.** One board 5 adapter returned emissions data on one 2008 L322 3.6 TDV8. Its PCM did not advertise PID 33. The barometric pressure path has only scripted coverage. For a first connection use the [USB-only board check](../MCP.md#optional-board-check-with-any-supported-client) with the vehicle end disconnected. That check sends no emissions request.

## Read supported signals

In **USB devices** select **Read 29-bit emissions**, choose the transport and review the request before confirming. The tool sends functional requests, so more than one device may wake and respond. The fixed plan uses HS-CAN at 500 kbit/s on pins 6 and 14. It does not change settings or request VINs, trouble codes or a diagnostic session change.

1. Ask for the service 01 PID 00 support mask on `18DB33F1`. Record up to eight distinct physical responses of the form `18DAF1xx`. The last byte identifies a response source on this bus. Its ECU identity is unknown.
2. If a source advertises PID 20, request that mask. Use the same rule for 40 within the 20 mask. Keep each range and source separate. A missing, empty or unexpected continuation mask stops the read.
3. Read the advertised scaling information for pressure (4F), then airflow (50), when a single source advertises both that setting and its corresponding measurement. For each requested setting, every address advertising it must answer. Keep those responses separate even when another address supplies only the scaling information.
4. Ask once for each of the following PIDs that at least one source advertised, in this order. Each source that advertised a PID must answer exactly once in that window. Other sources must stay silent.
5. Recheck requested settings in reverse order and compare all four bytes per source. Recheck every requested mask in reverse order, ending at 00. The sources and bitmaps must match the opening replies. A controller can report support masks without advertising any of the listed data fields.

| PID in hex | Reading | Default units |
| --- | --- | --- |
| 04 | Calculated engine load | % |
| 05 | Engine coolant temperature | °C |
| 0B | Intake manifold absolute pressure | kPa |
| 0C | Engine speed | rpm |
| 0D | Vehicle speed | km/h |
| 0F | Intake air temperature | °C |
| 10 | Mass air flow | g/s |
| 1C | Emissions standards | Category byte, including 06 for EOBD |
| 21 | Distance with malfunction lamp on | km |
| 23 | Fuel rail pressure relative to atmosphere | kPa gauge |
| 33 | [Barometric pressure](https://www.pgmfi.org/files/sae_obdii_j1979_200204.pdf#page=113) when advertised | kPa absolute |
| 42 | Control module voltage | V |
| 59 | Absolute fuel rail pressure | kPa absolute |

## Pressure and airflow

The [SAE J1979 data definitions](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=122) give a default conversion for each signal. [Tables B60 and B61, page 144](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=144) allow each responder to specify its own range. Use byte D for 4F as indicated by the field definition and equation. The narrative example on that page calls it A in one place.

| Data field | Scale setting | Unsupported or zero | Nonzero setting |
| --- | --- | --- | --- |
| 0B, absolute pressure | 4F byte D | raw kPa | raw × D × 10 / 255 kPa |
| 10, airflow | 50 byte A | raw / 100 g/s | raw × A × 10 / 65535 g/s |

The [synthetic test capture](../tests/fixtures/scale29.log) uses a pressure byte of 127 and an airflow word of 58000. Selectors 77 and 100 yield 383.49 kPa and 885.02 g/s. The same bytes with zero selectors would give 127 kPa and 580 g/s. The numbers exercise the standard's examples. They are unrelated to the expected operating range of a TDV8.

Live readings are provisional until the rechecks finish. The driver stops on a missing or changed setting, unexpected source, malformed reply or nonzero reserved bytes B–D of PID 50. For an incomplete or invalid tagged read the log reader retains the packets and withholds MAP and MAF values. This also applies to older logs that advertise a relevant scale without reading it. In an untagged log with a scale reply the reader withholds the affected signal for that source. Keep the original tagged log to allow verification.

The conversions apply to current data from the two 29-bit Mode 01 operations. No scale is copied between sources, into stored freeze frames or across sessions. A single pressure or air flow sample cannot identify the condition of a particular turbocharger.

[Photographs of another 2008 TDV8](https://www.pdsvehicleinspections.com.au/wp-content/uploads/2024/01/2008-Ranger-Rover-Premium-.pdf#page=34) show seven readings. The displayed rail pressure is consistent with both [23](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=128) and [59](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=148). The app scales the original two bytes by 10 and preserves the reference type. A zero distance at 21 cannot exclude previous faults. The [voltage at 42](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=138) comes from an ECU and can differ from the adapter connector reading. No target ECU support follows from the photographs.

## Interpret the recording

There are up to 23 broadcasts and up to 184 single-frame responses. The software allows 1.3 seconds of collection after each adapter transmit acknowledgement. Setup, confirmation, supply checks and cleanup add time. Values arrive sequentially. In **Telemetry**, keep each source separate and compare its timestamps. Open a saved log with **Session → Open responses**.

Read the USB journal before using the data. A repeated mask only confirms consistency of two observed responses. Missing, negative, contradictory or unexpected replies, a partial packet or a failed power check end the read. The driver attempts to release the filter, channel and device on error. Accepted earlier frames may remain available after an interruption. Preserve the journal with the log, since the incoming frames alone cannot establish successful cleanup or trustworthy physical origin.

## Record repeated readings

In **Telemetry** choose **OBD 29-bit**, select the USB transport, and choose **Review recording…**. Check the request and approve it on the Mac. Use an isolated test bus. There is no automatic switch between address widths. This operation only reads current data. It cannot change a setting, read a VIN or confirm which engine or turbocharger is fitted.

The recorder discovers the same masks and keeps the same per-source checks as the single read. It excludes the compliance category (1C) and the distance counter (21). For each remaining PID in the table, at least one source must advertise it before it enters the polling list. An empty list ends the operation. Each requested scale takes two windows, one to read and one to recheck. For N signals and S scale PIDs, the recorder makes floor((36 − 2 × S) / N) complete passes through the list. With two signals this gives 18 passes without scale reads or 16 with both settings. It then verifies the settings and support masks in reverse order.

- A request has a 1.3 s response window. At most 42 requests, including masks, can yield 336 responses. The 60 s polling budget starts before channel setup. The current request can finish and the adapter still needs to close. The span between the first and last adapter timestamps must also be under 60 s.
- Graphs update after each complete response window. **Together** places signals from one address on a common time axis with independent scales. If several addresses reply, choose each channel by source. MAP and RPM arrive at different times. Never treat a pressure observation as a commanded boost value.
- Use **Stop** to interrupt polling. Previously received frames can remain in an incomplete log. Check **USB devices** for the failure and save the log with the report. The mask recheck and successful cleanup are required for a complete recording.
- Use **Export all…** in the combined view or **Export channel…** in the single view. Save the original responses for replay. A [fresh recording requested by MCP](../MCP.md#request-29-bit-obd-telemetry) requires separate approval to share.

The [synthetic recording](../tests/fixtures/telemetry29.log) contains 18 MAP and 18 RPM observations from one invented test source. The [virtual peer](../src/wire/tests/obd29_tests.rs) also covers eight sources, mixed support, changed masks, partial replies, timeouts, stop and failed cleanup. These tests establish software behavior only.

## Read emissions readiness

On an isolated test bench, choose **USB devices → Read 29-bit OBD readiness** and review the plan. An [AI request](../MCP.md#request-29-bit-readiness) requires separate approval. This operation uses the same raw HS-CAN transport as the single emissions read. No physical adapter or L322 has been validated.

The app asks for Mode 01 support masks 00, 20 and 40, following continuation bits only. At least one address must advertise PID 01 or 41. The app requests each advertised item in the table once, then repeats the masks in reverse. That makes at most 12 functional requests to 18DB33F1 with 1.3 seconds per window plus adapter overhead. Responses must come from the expected set of up to eight 18DAF1xx addresses. A missing, extra or malformed reply, a changed mask or an incomplete session prevents a verified report. Save the original responses.

| PID in hex | Per-source observation |
| --- | --- |
| 01 | Malfunction indicator lamp (MIL) request, reported emissions code count, monitor support and completion since clear |
| 30 | Warm-up cycles since clear |
| 31 | Distance since clear in km |
| 41 | Monitor enable and completion flags in the current monitoring cycle |
| 4D | Engine run time with the lamp commanded on, in minutes |
| 4E | Engine run time since clear, in minutes |

Open **Systems** to compare addresses. A lamp request is what the controller reports. Check the visible lamp independently. A count does not identify a fault. Save [fault records](fault29.md) separately. A short elapsed time cannot establish why the counters were reset. A battery disconnect can also affect them. Missing values stay unknown, and counters at the reporting limit may understate the actual totals.

The decoder uses PID 01 byte B bit 3 to select the monitor layout separately for each source. A compression layout can include boost pressure and particulate filter monitors. These flags cannot establish a failed turbo or filter. The app shows only supported monitors. It withholds cycle details without PID 01 or when PID 41 has a different layout or reserved bits set. A monitor can be disabled for the rest of a cycle and still report completion. Completion alone gives no pass or fail verdict.

See SAE J1979 (May 2007) [B2](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=114), [B36–37](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=131), [B46](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=135) and [B58–59](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=142). The [decoder tests](../src/capture/readiness.rs) use the PID 01 fields from tables 133–134 and the bit definitions in B2. The [two-source session](../tests/fixtures/readiness29.log) is synthetic.

## Approve a new MCP read

With [app requests enabled](../MCP.md), a client can call `request_session` with `{"action":"obd29"}`. Review the request locally, then approve sharing separately after the read. **Stop** allows a request already in progress to finish and prevents the next broadcast. A stop during cleanup also invalidates the result.

The grant requires a clean `obd29` scan header and 2–184 canonical response lines, up to 16,384 bytes total. The validator checks timestamps, source addresses, the PID sequence, each advertised reply and matching final settings and masks. Timestamps may tie within a response window and must advance between windows. The [synthetic test recording](../tests/fixtures/obd29.log) includes two sources and seven samples. Format checks alone cannot prove freshness. The app ties the new recording to the pending request.

## Evidence and limits

The [Klavkarr compatibility table](https://www.klavkarr.de/compatible/land-rover-rangerover-l322-31000115) lists a 2007 3.6 diesel with 29-bit CAN at 500 kbit/s. Other rows include years outside the nominal range. This is a lead for investigating the 2008 TDV8. It cannot establish the protocol of an individual car. Manufacturer-specific [JLR scans](../TECHNICAL.md#two-bus-survey) and the existing 11-bit emissions reader are independent operations. Neither automatically triggers this read.

[ISO 15765-4:2005 §4.3](https://machdienlythu.vn/wp-content/uploads/2020/12/iso_15765-4.pdf#page=14), [table 5 and DLC rules](https://machdienlythu.vn/wp-content/uploads/2020/12/iso_15765-4.pdf#page=19) and [SAE J1979 tables 125–126](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=71) describe addressing and payloads. This is a manually selected subset. It does not implement the complete protocol selection sequence, automatic busy retries, multi-frame flow control or a standards conformance test.

The [reader](../src/wire/obd29.rs) reuses the experimental Mongoose raw CAN transport. It checks transmit completion, frame width, both adapter lengths, eight CAN bytes, the full source address, the service and PID, and the declared single-frame payload length. Unused padding bytes can vary. A negative reply, including response pending, prevents the next request. The reader retains other valid sources through the current window and marks the read incomplete. The separate [protocol check](../TECHNICAL.md#investigating-a-silent-controller) can retry a busy response. The [software peer](../src/wire/tests/obd29_tests.rs) checks the transmitted bytes, mixed source capabilities, refusals, incorrect lengths, timing and cleanup. The optional Apple Silicon pseudo-terminal check exercises the actual serial reader with synthetic replies.

```sh
cargo test --locked --lib wire::tests::obd29_tests -- --include-ignored
```

A physical comparison still requires the actual cable, confirmed pin routing, an independently monitored isolated bus and matching ECU responses. No Mongoose filter behavior or vehicle protocol has been verified electrically.
