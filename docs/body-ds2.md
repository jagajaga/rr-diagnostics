# Body fault memory on 2007–09 L322s

The **Read body faults (DS2)** action reads one module on an isolated bench. It requires an independent recording of a successful read from that module. The app has no preselected node addresses. There is no physical Mongoose or L322 validation. Use the offline reader when you have a recording.

## Read the evidence

Open the original JSONL file in **Session → Open responses**. A complete supported exchange adds a card to **Session**, **Systems** and **Fault codes**. It shows the source, module label, vehicle profile from the file, raw record bytes and possible local fault numbers. Select the same year and engine before using the optional SDD library. Keep unmatched codes unresolved. Check a matching number against the diagnostic report for that specific module.

The [synthetic BPM file](../tests/fixtures/body.jsonl) is for offline tests only. Never use its address or contents for a bench read. Its two records illustrate how to interpret the results.

| Bytes | Candidate code | Possible flag and count | MY07 SDD 169 lookup |
| --- | --- | --- | --- |
| 17 63 | 0x0117 | Set, 3 | No match |
| 30 01 | 0x0030 | Clear, 1 | BPM entry |

A clear flag cannot establish that the fault has been resolved. An explicit empty reply only means zero records under that layout. A missing, refused or invalid reply cannot yield an empty result. If the exchange is incomplete, inspect **Packets** and the adapter output. Raw bytes may still be available. The [MCP report](../MCP.md#review-ds2-body-module-records) and session export keep the results separate from standard fault codes. Treat the full recording as private. It can contain a VIN, component identification and serial numbers.

## Establish a reference

Use an unmodified, independently observed read with a trusted diagnostic report and electrical evidence for the same controller. Do not invent missing messages or relabel test data. Save the original recording separately. The [wiring investigation](../reports/L322%20legacy%20networks%20and%20SDD%20tables.md) distinguishes the diagnostic connection to the instrument cluster from its internal buses. **Do not bridge them.** A socket trace cannot establish how the cluster routes a specific request.

The supported input is UTF-8 JSONL up to 64 KiB with no extra fields. Use the following header structure with the actual observed module and the vehicle VIN label.

```json
{"event":"session","version":1,"protocol":"DS2","pin":8,"module":"<observed module>","vin":"<actual 17-character VIN>","origin":"reference"}
```

* Each subsequent object has `t` in seconds from a common monotonic clock, `dir` of `tx` or `rx` and `data` as continuous hex bytes. Preserve the address, length, command or reply status and XOR byte. Start each exchange with one complete request. The reply can be fragmented and can include one exact echo. Its last fragment must arrive within five seconds.
* A bench reference starts with identification, then the exact read sequence below. The unverified identity must have at least six payload bytes, with some data other than 00 or FF. The app excludes addresses 00, F1 and FF. It accepts a missing identification exchange only for offline analysis of a reference or synthetic file.
* The app labels its own completed reads `recording`. An interrupted run or failed cleanup is labelled `incomplete`. Neither can authorize another read. A `synthetic` file is also ineligible. These labels are unauthenticated. A VIN in a file does not identify a live ECU.

## Bench operation

1. Confirm the adapter revision, power, serial routing, voltage levels and parity independently. The [pin 8 setup](../TECHNICAL.md#pin-8-and-the-cluster) requests 9600 baud, 8E1. Acknowledgement cannot verify those electrical settings. Only use independently monitored, isolated equipment. The test can start adapter firmware and wake a controller.
2. Select the file's year and engine. In **USB devices**, choose **Read body faults (DS2)**, select a transport and use **Open reference…**. Save any unsaved session first.
3. Choose **Review and run…**. Compare the module, address, VIN label, expected identity and list of permitted reads with the original trace before confirming. The driver regenerates the request frames from the method. It cannot transmit an arbitrary byte string from the file.
4. The driver reads identification and compares the entire reply. A mismatch prevents fault queries. It checks power before each request and waits for transmission confirmation. If the live count requires blocks outside the approved sequence, the driver stops before requesting any blocks. A smaller count can shorten the sequence. Stop takes effect at a request boundary. There is no automatic retry, session change, clear, output control or coding.
5. Keep the USB journal and full response log together. Check the actual independent report and raw data before drawing conclusions. A successful read alone cannot establish controller identity or coverage.

An [MCP body request](../MCP.md#request-a-ds2-fault-read) uses the same approval steps in **AI connection**. The client cannot choose a controller or send an address. After the read, verify the result and decide separately whether to share it.

## Method evidence and constraints

The [MY07 DS2 investigation](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0029-k-line-ds2-and-kwp2000-for-the-legacy-buses.md#amendment-2026-12-19-the-pin-sdd-opens-the-twelve-fault-memories-and-the-two-blocks), [method associations](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/knowledge/documented/kline_fault_memory_methods.json) and [example exchanges](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/ds2/src/fault_memory.rs#L614-L786) describe software tests. They provide no successful physical L322 exchange. The [RR reader](../src/capture/body_ds2.rs) uses a strict subset and imposes its own bounds. Identification uses command 00. Count and numbered reads use command 04 with block 00 for count. RAIN uses 04 without a block. All numbers in command and mask descriptions are hexadecimal.

| File module | Controller | Supported shape | Candidate interpretation |
| --- | --- | --- | --- |
| BPM | Body | Up to two pages of 16 records | Ten-bit number from byte one and the top two bits of byte two. Possible flag 20 and low five bits as count |
| SCLM | Steering column lock | Up to two pages of 10 records | First byte, including zero. Same possible flag and count as BPM |
| HVAC | Climate | At most 16 numbered entries. Require the total in each response and three record bytes | First byte and low nibble of byte two. Possible flag when 40 is set and 80 is clear. Preserve the third byte |
| LCM | Lighting | For a nonzero count, blocks 1 through 12 in decimal except 6 and 10. Maximum 64 records | First byte, possible flag 20 in the second. The method is called FLM in the research. Never look up a local LCM number under FLM |
| RAIN | Rain sensor | One byte, zero for none | Nonzero byte as local number. No status inferred |

Paged and lighting blocks must include a count matching the unpadded two-byte records that follow. Require agreement with the initial total. Reject repeated local numbers and inconsistent lengths. For example, the upstream lighting test gives an initial count of one and then two records. RR rejects that exchange and tests a matching total separately. These restrictions can reject real variants. A repeated empty reply or an answer without a block index cannot prove which request triggered it.

**Climate mask limitation.** In the MY07 group of the private [SDD 169](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe) index, 130 of 390 HVAC entries have a nonzero upper nibble in the low byte. The proposed mask cannot produce those numbers. This rules out complete coverage under the candidate layout. A masked match could be coincidental. Keep the full bytes and seek an exact reference report.

The separate [heater](ahcm.md) and [parking aid](../TECHNICAL.md#parking-aid-reference) readers have different reference formats and read sequences. The seat method requires a mode transition and is excluded here. No compatibility is inferred for earlier or later model years.

## Reproduce the software checks

Use `cargo test --locked --lib wire::tests::body_tests` for the [software adapter](../src/wire/tests/body_tests.rs) and `cargo test --locked --test reader body_ds2` for altered recordings. The virtual serial test uses a synthetic 2008 BPM response that differs from the reference. On a Mac with the test executable built, run `out/render --body`. With a private index, set `RR_SDD_TEST_INDEX` to its path for the Swift check and `tests/mcp.py`. CI uses synthetic input and requires no private data.
