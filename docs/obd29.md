# 29-bit emissions discovery

**Isolated bench only.** No V168 cable or L322 has been validated. For a first connection use the [USB-only board check](../MCP.md#optional-board-check-with-any-supported-client) with the vehicle end disconnected. That check sends no emissions request.

## Read supported signals

In **USB devices** select **Read 29-bit emissions**, choose the transport and review the request before confirming. The tool sends functional requests, so more than one device may wake and respond. The fixed plan uses HS-CAN at 500 kbit/s on pins 6 and 14. It does not change settings or request VINs, trouble codes or a diagnostic session change.

1. Ask for the service 01 PID 00 support mask on `18DB33F1`. Record up to eight distinct physical responses of the form `18DAF1xx`. The last byte identifies a response source on this bus. Its ECU identity is unknown.
2. Ask once for each of the following PIDs that at least one source advertised, in this order. Each source that advertised a PID must answer exactly once in that window. Other sources must stay silent.
3. Read PID 00 again and compare the entire set of sources and bitmaps with the first replies. If none of the six readings is supported, the two mask requests are the only broadcasts.

| PID in hex | Reading | Default units |
| --- | --- | --- |
| 04 | Calculated engine load | % |
| 05 | Engine coolant temperature | °C |
| 0B | Intake manifold absolute pressure | kPa |
| 0C | Engine speed | rpm |
| 0D | Vehicle speed | km/h |
| 10 | Mass air flow | g/s |

The six conversions use the [default definitions in SAE J1979, May 2007, appendix B](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=122). **When higher PID ranges are advertised, MAP and MAF can require different scales.** The app does not fetch the optional configuration values at 4F and 50 in this read. Confirm the scale independently before using those values. See [tables B60 and B61](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=144). A single pressure or air flow sample cannot identify the condition of a particular turbocharger.

## Interpret the recording

There are up to eight broadcasts and up to 64 single-frame responses. The software allows 1.3 seconds of collection after each adapter transmit acknowledgement. Setup, confirmation, supply checks and cleanup add time. Values arrive sequentially. In **Telemetry**, keep each source separate and compare its timestamps. Open a saved log with **Session → Open responses**.

Read the USB journal before using the data. A repeated mask only confirms consistency of two observed responses. Missing, negative, contradictory or unexpected replies, a partial packet or a failed power check end the read. The driver attempts to release the filter, channel and device on error. Accepted earlier frames may remain available after an interruption. Preserve the journal with the log, since the incoming frames alone cannot establish successful cleanup or trustworthy physical origin.

## Approve a new MCP read

With [app requests enabled](../MCP.md), a client can call `request_session` with `{"action":"obd29"}`. Review the request locally, then approve sharing separately after the read. **Stop** allows a request already in progress to finish and prevents the next broadcast. A stop during cleanup also invalidates the result.

The grant requires a clean `obd29` scan header and 2–64 canonical response lines, up to 16,384 bytes total. The validator checks timestamps, source addresses, the PID sequence, each advertised reply and matching final masks. Timestamps may tie within a response window and must advance between windows. The [synthetic test recording](../tests/fixtures/obd29.log) includes two sources and seven samples. Format checks alone cannot prove freshness. The app ties the new recording to the pending request.

## Evidence and limits

The [Klavkarr compatibility table](https://www.klavkarr.de/compatible/land-rover-rangerover-l322-31000115) lists a 2007 3.6 diesel with 29-bit CAN at 500 kbit/s. Other rows include years outside the nominal range. This is a lead for investigating the 2008 TDV8. It cannot establish the protocol of an individual car. Manufacturer-specific [JLR scans](../TECHNICAL.md#two-bus-survey) and the existing 11-bit emissions reader are independent operations. Neither automatically triggers this read.

[ISO 15765-4:2005 §4.3](https://machdienlythu.vn/wp-content/uploads/2020/12/iso_15765-4.pdf#page=14), [table 5 and DLC rules](https://machdienlythu.vn/wp-content/uploads/2020/12/iso_15765-4.pdf#page=19) and [SAE J1979 tables 125–126](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=71) describe addressing and payloads. This is a manually selected subset. It does not implement the complete protocol selection sequence, automatic busy retries, multi-frame flow control or a standards conformance test.

The [reader](../src/wire/obd29.rs) reuses the experimental Mongoose raw CAN transport. It checks transmit completion, frame width, both adapter lengths, eight CAN bytes, the full source address, the service and PID, and the declared single-frame payload length. Unused padding bytes can vary. A negative reply, including response pending, stops further reads. The [software peer](../src/wire/tests/obd29_tests.rs) checks the transmitted bytes, mixed source capabilities, refusals, incorrect lengths, timing and cleanup. The optional Apple Silicon pseudo-terminal check exercises the actual serial reader with synthetic replies.

```sh
cargo test --locked --lib wire::tests::obd29_tests -- --include-ignored
```

A physical comparison still requires the actual cable, confirmed pin routing, an independently monitored isolated bus and matching ECU responses. No Mongoose filter behavior or vehicle protocol has been verified electrically.
