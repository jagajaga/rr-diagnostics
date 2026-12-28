# Stored fault conditions

An ECU may store sensor values when it records a fault. To examine them, open a diagnostic response log in **Session → Open responses**. In **Fault codes**, select the module and full code, including its suffix. Expand **Stored bytes** for the payload. **Systems** also shows snapshots that lack a corresponding fault list. **Report** preserves the raw payloads and available interpretations.

The timestamp records receipt of the final packet. It cannot date the original fault. A snapshot can outlast the condition that caused it. These records never count as additional faults or live telemetry. Neither a missing record nor a refusal establishes a healthy ECU.

## Reading one fault on an isolated bench

**No physical adapter, ECU or L322 has been validated.** The app requires a saved scan and operator confirmation. Hardware work must first establish the adapter revision, electrical behavior, route, ECU variant and permission to issue these requests.

1. Save the original response log. Choose the matching vehicle profile and one UDS fault from the saved scan. Review its source, code and status.
2. Select the transport and **Review snapshot read…** in the fault detail. Check the selected module, bus, addresses, VIN suffix and planned requests. Approval applies to that session, profile, transport and fault only. The new recording replaces the view.
3. The app reads the VIN and faults again, then asks for the snapshot index. It can read up to four explicitly listed records for the selected fault. **Snapshot · Stop** cancels between requests. A pending transfer can take several seconds to finish.
4. Save the new log and review the session journal, including any rejection or incomplete cleanup. If there are no received frames the original session stays open. Logs may contain VINs.

## Protocol and checks

The request shapes follow [ReadDTCInformation in udsoncan](https://github.com/pylessard/python-udsoncan/blob/07d7be1fcfd17e41af9a30f1c5573774e45bcdbd/udsoncan/services/ReadDTCInformation.py) and the [UDS response definitions](https://docs.rs/uds_protocol/latest/uds_protocol/enum.ReadDTCInfoResponse.html). The [jlr-scanner implementation](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/uds/src/dtc.rs) illustrates the need for externally supplied field lengths. Generic UDS support cannot establish which L322 module implements these services.

| Request | Required evidence to continue |
| --- | --- |
| 22 F1 90 | The compiled route for a 2007–12 VIN must match the source in the saved scan. The fresh F190 reply must match all 17 VIN bytes. |
| 19 02 AF | A single matching three-byte DTC including its suffix, with at least one requested and available status bit set. |
| 19 03 | The 59 03 response contains groups of three DTC bytes and a record number. Only records for the matching DTC are eligible. A repeated number, FF wildcard or more than four matches stops the read before any 19 04. |
| 19 04 plus DTC and record number | The 59 04 response echoes that DTC and record number. Preserve the status, nonzero identifier count and payload. The driver stops on missing, unexpected or negative responses, except for the bounded response-pending wait. |

The initial scan needs one recognized VIN and one matching-source F190 response before a single 59 02 reply on that source. Incomplete, damaged, unsupported or cleanup-uncertain logs cannot authorize a read. No addressing, arbitrary requests or record numbers are accepted from the AI client. No automatic follow-up runs during a vehicle survey.

## Interpreting records

The decoder expects a single record per response with two-byte big-endian identifiers. A complete multi-record response to an external wildcard request may appear as a first header and an opaque remainder. Keep the original packets. Conversion requires a clean recording, same-source VIN evidence and the matching [private SDD 169 measurements](../TECHNICAL.md#manufacturer-monitor). The app also checks the selected year and engine. Conversion uses at most 32 distinct identifiers of known lengths for one module and profile. Unrecognized or duplicate identifiers, overlaps, truncation or bytes left over suppress conversion of the whole record. The original bytes remain available.

The [synthetic test capture](../tests/fixtures/snapshot.log) uses a 2008 3.6 TDV8 profile and two PCM fields. It illustrates how a record could contain readings for both banks. It supplies no evidence that these fields occur together on a real vehicle. The private library tests exercise 589 profile and identifier combinations producing 901 fields in simulated data. The [independent check](../tests/verify_snapshot.py) uses udsoncan 1.26.1 to check the request bytes, DTC, status, record number and raw values. The physical response, meanings, scaling and sensor accuracy still require comparison with a known-good reference.
