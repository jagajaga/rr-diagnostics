# Review both sides of a diagnostic session

Choose **Session → Open raw CAN…** and select a complete RR Diagnostics timeline clip or a time-ordered candump file. A **Recorded exchanges** panel appears when the log contains matching candidate diagnostic requests and replies. The input must include both directions. An ordinary response log, a photograph of the clock or a report from a scan tool alone cannot show what a tool sent.

This is passive analysis of a saved recording. No adapter is opened. None of the observed identifiers, bytes or routes becomes an available command. A missing result can mean a different bus, address, service, transport or incomplete recording.

## Read the evidence

1. Check the bus and both identifiers. Use **Request frames** and **Reply frames** to inspect the two sources. Compare the time span with the original recording. Individual frames may belong to other conversations.
2. Check the service, data or routine identifier and control value if present. **Positive** means a response with matching structure. **Negative** gives the final hexadecimal refusal code. A pending response by itself never counts as a completed pair.
3. For an observed data write with a positive reply, **Matched** or **Different** compares its data bytes against the data bytes returned by the immediately following successful single-identifier read on the same route. The read must finish within five seconds of the write reply. Intervening exchanges, unanswered requests, mismatched identifiers or missing replies leave the comparison blank. A byte match cannot establish persistence, equipment identity or a physical effect.
4. Check whether a marker was close to request start or a possible calendar step was close to the final reply. Each comparison uses the nearest observation within two seconds, in either direction. A change can be observed on another bus. The two sides of a gateway need not use the same CAN ID or the same clock.
5. **Export session** and the diagnostic report include the bounded selection. On an approved raw recording, [MCP reports](../MCP.md#compare-recorded-diagnostic-exchanges) include the same fields. The app keeps at most 100 candidates and MCP selects up to 20. Both favor exchanges with a nearby marker or clock step, then non-read services, then smaller time differences, then earlier requests. The displayed selection is in request order. Keep the original file to inspect omitted traffic.

## Applying this to a 2008 TDV8 clock

A useful reference would show a known tool changing the visible time through the diagnostic socket alone. Preserve the tool model, software version, connection details and time-aligned observations of the analogue hands and any digital display. A head unit with extra interfaces may use a different path. The [2008 investigation](../reports/L322%20clock%20through%20OBD%20alone.md) describes the separate I-bus and diagnostic circuits. A clock report on CAN is insufficient evidence of a setting mechanism.

For an existing recording of a successful adjustment, compare an unchanged interval, a cancelled edit and a repeat of the successful correction at a different time. Keep track of which display moved and whether the correction survived sleep and wake. Compare [brief event matches](display-events.md) independently with the observed exchanges. An ongoing broadcast may show the result without containing the request. A raw CAN recording cannot see a transaction confined to I-bus, pin 8 or the optical ring.

The [synthetic clip](../tests/fixtures/exchanges.csv) tests a segmented exchange followed by a read, a separate refusal and an artificial calendar change. All diagnostic data values are for software tests only. No clock-setting transaction from a 2008 L322 has been verified. Never replay a candidate. The [physical adapter checks](../TECHNICAL.md#bounded-can-sessions) remain outstanding.

## Accepted subset and analysis limits

The [reader](../src/capture/exchanges.rs) follows [ISO-TP framing and flow control](https://docs.kernel.org/networking/iso15765-2.html), [UDS service layouts](https://uds.readthedocs.io/en/stable/pages/knowledge_base/service.html) and [response-pending semantics](https://uds.readthedocs.io/en/stable/pages/knowledge_base/diagnostic_message.html). The time windows and output limits below are conservative local filters. They cannot establish compliance with any particular ECU's negotiated timing.

- Physical 29-bit normal fixed CAN uses 18DAxxF1 and the inverse 18DAF1xx with the same bus name and peer. F1 and FF are excluded as peers. For 11-bit CAN the reader uses the existing [survey](../src/wire/survey.rs), [media](../src/wire/media.rs) and [VIN](../src/wire/vin.rs) candidate pairs on their specified hs0 or ms0 bus, plus the 2010 heater monitor pair below. There is no model-year or module inference. A recording with more than 1,024 distinct candidate routes yields no exchange review.
- The parser supports classical CAN single frames and segmented payloads of 8 to 4,095 bytes. It checks declared size, frame sequence including wrap, opposite-direction flow controls, block sizes and reserved separation codes. It does not measure minimum separation compliance. At most three wait frames per block and a one-second interval between transport frames are accepted.
- The recognized UDS subset covers 22 for one identifier, 2E, 2F with standard control values and 31 with a routine control of 01, 02 or 03. The final positive service, identifier and applicable control must match. A negative response identifies the service only, so a preceding request on that channel is essential. A pending reply must refer to the current service. The initial reply must start within two seconds. Up to four pending replies can each extend the next response window to five seconds, within a 20-second transaction limit.
- Out-of-order timestamps, parser damage, reported gaps or truncation withhold results. Conflicting frames invalidate a pending exchange on that route. Timing uses host observations. Missing packets may be undetectable. No arbitrary request generation, protocol switching or active access follows from a recorded exchange.

## Independent heater recording check

[TERRANZ's monitor](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/firmware/fbh-status-esp8266/README.md) documents a 2010 heater request and reply pair, 733 and 73B, on the 125 kbit/s bus. The [original CSV](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_195036.csv) pads all identifiers and has 45 sequence discontinuities. The general exchange reader deliberately withholds matches on that file. The [specialized heater decoder](ahcm.md) has its own gap and padding checks.

The optional regression verifies the original file hash and a run of 10,143 consecutive sequence numbers, 153670 through 163812. **Only for the test**, the documented pair in this run is labelled as 11-bit ms0, retaining the original times and data. Of 200 frames on those two identifiers, the general reader finds 72 positive single-identifier read pairs. The counts are 20 for 982F, 24 for 9831 and 28 for 9A06. Relabelling the same sample as hs0 yields no pairs. This exercise cannot validate the original identifier width independently or establish a protocol for the 2008 heater.

To repeat with the unmodified capture, set `RR_2010_CSV` to its local path and run the test below on the build Mac.

```sh
cargo test --locked --lib capture::exchanges::tests::heater_recording_excerpt -- --exact --ignored
```
