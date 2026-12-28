# Stored fault conditions

An ECU may store sensor values when it records a fault. To examine them, open a diagnostic response log in **Session → Open responses**. In **Fault codes**, select the module and full code, including its suffix. Expand **Stored bytes** for the payload. **Systems** also shows snapshots that lack a corresponding fault list. **Report** preserves the raw payloads and available interpretations.

The timestamp records receipt of the final packet. It cannot date the original fault. A snapshot can outlast the condition that caused it. These records never count as additional faults or live telemetry. Neither a missing record nor a refusal establishes a healthy ECU.

## Collecting several modules

On an isolated bench, **USB devices → Detailed two-bus scan** requests indexed records and part numbers on the [survey routes](../TECHNICAL.md#detailed-two-bus-scan). Each responder needs its own matching VIN and valid fault list. **Systems** and **Report** distinguish the sources. A missing index leaves the snapshot contents unknown even when part numbers were received. Review the [per-module results through MCP](../MCP.md#review-a-detailed-scan) after separate sharing approval.

## Collecting a module’s indexed records

**Isolated bench only.** Save the source log. In **Systems**, select a module with its own matching VIN reply and choose **Faults & snapshots**. Review the transport, profile, addresses and VIN suffix in **Review read…**. Only **Read** approves this collection. Stop cancels between requests. Save the new log and check the adapter output for errors.

After confirming the full VIN, the reader requests the fault list under status mask AF and the snapshot index. The index may include codes outside that filter. The reader validates the entire list before requesting any records. It rejects duplicate keys, a zero DTC, wildcard record FF or more than 32 entries. It asks for each explicit DTC and record in order, then reads the index and fault list again. A refusal, timeout, mismatch or cancellation can leave useful partial data.

**Snapshot coverage** counts matching keys. The report lists missing and unexpected records. **Consistent** requires a clean recording on one candidate route with both rechecks matching byte for byte. The two identical fault lists count once in the fault view. The log retains both replies. This checks the recorded sequence only. It cannot authenticate an imported file, establish record meanings or detect changes that reversed between reads. Single-fault reads below intentionally omit the rechecks.

The [synthetic archive](../tests/fixtures/archive.log) has one fault in the filtered list and two indexed records with different suffixes. The [independent decoder check](../tests/verify_snapshot.py) checks both. The [legacy 2006–09 tool guide, p. 17](https://www.fullfatrr.com/gallery/albums/userpics/10672/IIDToolV2.18.05-RR06.pdf#page=17) describes reviewing fault information before erasing it. A [published clear and readback](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json) concerns a 2010 Discovery 4. We have no equivalent confirmation for this L322. Clearing remains disabled.

## Reading one fault on an isolated bench

**No physical adapter, ECU or L322 has been validated.** The app requires a saved scan and operator confirmation. Hardware work must first establish the adapter revision, electrical behavior, route, ECU variant and permission to issue these requests.

1. Save the original response log. Choose the matching vehicle profile and one UDS fault from the saved scan. Review its source, code and status.
2. Select the transport and **Review read…** in the fault detail. Check the selected module, bus, addresses, VIN suffix and planned requests. Approval applies to that session, profile, transport and fault only. The new recording replaces the view.
3. The app reads the VIN and faults again, then asks for the snapshot index. It can read up to four explicitly listed records for the selected fault. **Read · Stop** cancels between requests. A pending transfer can take several seconds to finish.
4. Save the new log and review the session journal, including any rejection or incomplete cleanup. If there are no received frames the original session stays open. Logs may contain VINs.

## Single-fault protocol and checks

The request shapes follow [ReadDTCInformation in udsoncan](https://github.com/pylessard/python-udsoncan/blob/07d7be1fcfd17e41af9a30f1c5573774e45bcdbd/udsoncan/services/ReadDTCInformation.py) and the [UDS response definitions](https://docs.rs/uds_protocol/latest/uds_protocol/enum.ReadDTCInfoResponse.html). The [jlr-scanner implementation](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/uds/src/dtc.rs) illustrates the need for externally supplied field lengths. Generic UDS support cannot establish which L322 module implements these services.

| Request | Required evidence to continue |
| --- | --- |
| 22 F1 90 | The compiled route for a 2007–12 VIN must match the source in the saved scan. The fresh F190 reply must match all 17 VIN bytes. |
| 19 02 AF | A single matching three-byte DTC including its suffix, with at least one requested and available status bit set. |
| 19 03 | The 59 03 response contains groups of three DTC bytes and a record number. Only records for the matching DTC are eligible. A repeated number, FF wildcard or more than four matches stops the read before any 19 04. |
| 19 04 plus DTC and record number | The 59 04 response echoes that DTC and record number. Preserve the status, nonzero identifier count and payload. The driver stops on missing, unexpected or negative responses, except for the bounded response-pending wait. |

The initial scan needs one recognized VIN and one matching-source F190 response before a single 59 02 reply on that source. Incomplete, damaged, unsupported or cleanup-uncertain logs cannot authorize a read. No addressing, arbitrary requests or record numbers are accepted from the AI client. No automatic follow-up runs during a vehicle survey.

## Interpreting records

The decoder expects a single record per response with two-byte big-endian identifiers. A complete multi-record response to an external wildcard request may appear as a first header and an opaque remainder. Keep the original packets. Conversion requires a clean recording, same-source VIN evidence and the matching [private SDD 169 measurements](../TECHNICAL.md#manufacturer-monitor). The app also checks the selected year and engine. Conversion uses at most 32 distinct identifiers of known lengths for one module and profile. Unrecognized or duplicate identifiers, overlaps, truncation or bytes left over suppress conversion of the whole record. The original bytes remain available. A [full-width map field](../TECHNICAL.md#unscaled-monitor-readings) can be shown as an unsigned raw count while the physical conversion remains unknown.

The [synthetic test capture](../tests/fixtures/snapshot.log) uses a 2008 3.6 TDV8 profile and two PCM fields. It illustrates how a record could contain readings for both banks. It supplies no evidence that these fields occur together on a real vehicle. The private library tests exercise 655 profile and identifier combinations producing 967 fields in simulated data. The [independent check](../tests/verify_snapshot.py) uses udsoncan 1.26.1 to check the request bytes, DTC, status, record number and raw values. The physical response, meanings, scaling and sensor accuracy still require comparison with a known-good reference.

## Extended fault records

**Fault codes → Extended records** is a separate, read-only experiment for one selected UDS fault. A snapshot holds conditions recorded with a fault. An extended record may hold counters. The two can be available independently.

On an isolated test bench, save the original responses first. Select the fault, including its suffix, and choose **Extended records** under the fault details. Select the transport and choose **Review read…**. Check the vehicle, module, source, code and exact request before confirming. The new recording replaces the open session and includes the VIN. Save the original adapter output separately. The app can only review a compiled [CAN route](../TECHNICAL.md#two-bus-survey) with one recognized VIN reply and an unambiguous fault list from that source. It accepts a second identical list only when the corresponding archive, inspection or extended read passes the sequence checks.

1. Read the selected module's VIN again with `22 F1 90`. Require the entire VIN to match.
2. Read faults with `19 02 AF`. Require the original three-byte code, including its suffix, and an eligible status. Other stored faults may not appear under that mask.
3. Request `19 06`, those three bytes and `FF` for all extended records **of that code only**. Before sending ISO-TP flow control, check the response service, subfunction, code, current status and total length. Allow at most 192 data bytes after status. An empty positive response supplies no counters.
4. Repeat the fault read. Require exactly the same bytes as in step 2, including status mask, order and all records. Stop on missing, conflicting or negative replies. A matching response-pending indication may precede the final answer.

The [request test in jlr-scanner](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/uds-execution/tests/f10_uds_execution.rs#L528-L533) and [udsoncan's UDS implementation](https://udsoncan.readthedocs.io/en/latest/_modules/udsoncan/services/ReadDTCInformation.html) agree on the request. Record lengths and meanings depend on the controller. Our [independent decoder check](../tests/verify_extended.py) uses udsoncan 1.26.1 with the one-byte lengths defined for the [synthetic test](../tests/fixtures/extended.log). The [upstream evidence](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0052-when-a-code-was-set-as-its-module-wrote-it-down.md) also describes fixture testing only.

### How to read the result

The report preserves the source, full fault code, status and up to 192 raw bytes per record. Keep the original file for longer imported replies. A matched result means the response sequence and fault lists agree. It cannot authenticate the file or establish the ECU's layout. Only a separate, intact recording with a matching sequence can produce the following [candidate interpretations](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/diagnostic-session/src/fault_records.rs#L219-L252).

| Record number in hex | Possible one-byte value |
| --- | --- |
| 01 | Operation cycles since last occurrence |
| 02 | Passed cycles since last occurrence |
| 03 | Operation cycles since first occurrence |
| 04 | Occurrence count |
| 10 | Signed test counter |

An unknown number, a repeated number or an incomplete pair suppresses **all** candidate values. Each missing value remains unknown. No calendar date, odometer value, severity, present failure or cause follows from a counter. Compare the raw payload with a known-good read from the same ECU and software revision. No live L322 response has been verified.
