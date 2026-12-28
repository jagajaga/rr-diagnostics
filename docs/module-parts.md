# Identifying ECU parts

**Systems** lists candidate part numbers reported by a module. Open a diagnostic response log in **Session → Open responses**, then search for a source, role, identifier or part number. Expand a row for the receipt time and original bytes. The two exports retain all part observations. Values from uploaded files can be synthetic. A part number by itself cannot establish which procedure or update is appropriate.

## Evidence and limits

A [published L322 module status report](https://www.fullfatrr.com/gallery/albums/userpics/15719/ECU%20status.pdf#page=2) lists several identifiers against different modules. The VIN shown in that report points to a later L322. Its author reports both current and proposed parts. The [jlr-scanner catalogue investigation](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0033-the-software-a-module-carries-against-jlrs-own-catalogue.md#L36-L45) also found that the identifier for a role can vary. In the [SDD 169 installer](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe), the legacy MCP network_results.xml uses F188 for a software part number. The legacy IVS archive directory in this extraction contains a dummy file. A separate L322 IVS file in COMMON_JLR_SMPACK_XML uses the EXML format and remains outside this reader. This release has no verified compatibility or update database.

| Identifier | Interpretation to check against the actual module | Scope |
| --- | --- | --- |
| F111, F191 | Hardware | Response logs and experimental bench read |
| F112, F113 | Assembly | Response logs and experimental bench read |
| F188 | Software strategy | Response logs and experimental bench read |
| F124 | Calibration | Response logs and experimental bench read |
| F122 | Software strategy | Response logs only |
| F125, F126 | Calibration | Response logs only |
| F108, F120 | Signal configuration | Response logs only |

Each identifier remains a separate observation. Different values for F112 and F113 can coexist. A conflict means different bytes for the same bus, CAN ID with its width and data identifier within one recording. Even padding changes count. No entry gives a software version order or authorizes programming.

## Reading one module on a bench

**No physical Mongoose or L322 has been validated.** Verify the cable, power, bus routing and intended module independently on an isolated bench. These reads can wake a module. Never connect an unverified adapter to a vehicle for this experiment.

1. Save a complete response scan. Select the matching vehicle profile and module in **Systems**. The module must have supplied its own VIN on a [candidate route](../TECHNICAL.md#two-bus-survey) for 2007–12. Earlier models have no active parts plan.
2. In the module read picker, choose **Part numbers**, then the USB transport and **Review read…**. Check the planned requests, addresses and VIN suffix. Only the operator can approve the read. The new recording replaces the view when frames are available.
3. The app asks the selected module for its VIN again and compares all 17 bytes. On a match, it reads F111, F191, F112, F113, F188 and F124 individually in that order. **Read · Stop** cancels between requests. A pending transfer may take several seconds.
4. Save the new log and the report. Check the journal for refusals, power loss, partial replies and cleanup. The log may contain a full VIN. A refusal leaves the corresponding value unknown.

The [UDS read service](https://udsoncan.readthedocs.io/en/latest/_modules/udsoncan/services/ReadDataByIdentifier.html) uses 22 with a two-byte identifier. A positive reply starts with 62 and the same identifier. This implementation bounds a single part value at 1–64 bytes. It continues after [negative response 31](https://udsoncan.readthedocs.io/en/latest/_modules/udsoncan/ResponseCode.html) only for a part read. Code 78 allows a bounded wait. Silence, other refusals, conflicts in the transport, malformed replies and unconfirmed transmission stop further reads. There is no session change, security access, reset, programming or arbitrary request field.

## Checking the results

The decoder expects a single identifier per reply. It does not interpret broadcast traffic as diagnostic responses. Text is a candidate when at least three ASCII characters form a token containing a digit, with alphanumeric ends and only hyphen, period or underscore as separators. It ignores trailing spaces, zero and FF padding for display only. Binary, all-zero and unrecognized values remain available as hex. A positive reply alone cannot prove the identity of the sender.

The [software peer](../src/wire/tests/parts_tests.rs) checks 34 simulated conversations across both CAN networks and address widths. The [independent parser check](../tests/verify_parts.py) uses udsoncan 1.26.1 on the [synthetic recording](../tests/fixtures/parts.log). Verification on a 2008 TDV8 still needs actual responses, a matching independent tool report and comparison to the labels on the fitted units. Never infer that a later L322 identifier works on the 2008 model.

### Report format cross-check

The three-page L322 status report linked above contains 148 labelled part rows. For an independent parser check, we joined line breaks after hyphens and selected the first value on each row. We retained only uppercase alphanumeric part tokens with optional internal hyphens and at least one digit. This left 137 entries, including repeated numbers. The 11 excluded rows contained unknown values or non-numeric text. We wrapped each retained value separately in a synthetic positive response with its printed identifier and passed it through MCP. All 137 retained their part text and matched the reported role. No VIN or serial number from the document was used in the test. This checks the display and parser against the report's vocabulary. It supplies no evidence about the wire encoding on the vehicle.
