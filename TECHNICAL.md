# Technical scope and evidence

## Design

[IDS/SDD training](https://www.jlridssddmongoose.com/index.php?attachment_id=28&dispatch=attachments.getfile) describes a vehicle communications interface, J2534 pass-through, diagnostic sessions, vehicle identity, DTC collection, symptoms and guided applications. [Working with SDD](https://www.jlridssddmongoose.com/index.php?attachment_id=48&dispatch=attachments.getfile) covers the session workflow. A J2534 API contract does not define the USB wire protocol or the OEM data behind applications. Clearing memory can destroy evidence used by a guided diagnostic session. Preserve a baseline first.

RR Diagnostics keeps the SwiftUI session in Mac/Session.swift. UniFFI exports Rust records, the local SDD index and single-use survey and monitor controls. The synthetic model exists only in the test target. USB inventory and descriptor inspection read metadata. The separate USB view can run a confirmed operation, including fixed OBD requests. MCP can inspect numeric USB metadata with explicit setup and request in-app review. Only the operator can authorize an adapter operation. There is no SDD application runtime, guided test execution, programming, security access, CCF writer or verified OEM command database.

## Vehicle selection

[Rimmer Bros catalogue, vehicle identification](https://rimmerbros.com/images/PDFs/Range_Rover_L322_Catalogue_2018.pdf#page=6) gives two position maps. SALLMA uses engine character 8. SALM with body character 1 uses engine character 7. Both use character 10 for year. The parser checks known patterns and consistency with the profile list, not the VIN check digit or actual build record. It rejects unfamiliar variations. DPF indicates the positive factory code 7 or J only. Selecting a profile manually cannot determine the DPF.

| Model year | Selectable reference profiles |
| --- | --- |
| 2002–05 | 3.0 Td6, BMW 4.4 V8 |
| 2006 | 3.0 Td6, AJ 4.4 V8, supercharged 4.2 V8 |
| 2007–09 | 3.6 TDV8, AJ 4.4 V8, supercharged 4.2 V8 |
| 2010 | 3.6 TDV8, 5.0 V8 naturally aspirated and supercharged |
| 2011–12 | 4.4 TDV8, 5.0 V8 naturally aspirated and supercharged |

These are broad model-year groups. Equipment, markets and production change points vary. [Blackbox's L322 matrix](https://www.blackbox-solutions.com/site/support/download?id=84) separates DS2, KW2K, MOST and CAN systems and lists diesel V8 management and ride level on 500 kbit/s CAN and gateway on 125 kbit/s CAN. See also [2005–09](https://www.blackbox-solutions.com/site/product?sku=SM131) and [2010–12](https://www.blackbox-solutions.com/site/product?sku=SM136) coverage. None supplies a universal addressing table. DS2 supports offline framing and [selected bench reads](#ds2-read-approval). Direct optical MOST access is unsupported. No ECU address is inferred from a module name.

## Index provenance

- data/tdv8.txt contains 475 unique code identifiers from the [L320 3.6 TDV8 ECM index](https://workshop-manuals.com/landrover/range_rover_sport_l320_2007_2013/general_information/oem_general_information/general_information_diagnostic_trouble_code_dtc_index_tdv8_3/diagnostic_trouble_code_dtc_index_tdv8_3_6l_diesel_dtc_engin/engine_control_module_ecm_3_6l_tdv8/). This is a related engine reference only. Short summaries cover selected groups. The rest are identifiers. The [L322 owner discussion](https://www.fullfatrr.com/forum/post511591.html) is anecdotal evidence for P132B and supplies no ECU protocol.
- The five suspension identifiers appear in [LTB00269 issue 4, indexed under LM 4.4](https://charm.li/Land%20Rover/2008/Range%20Rover%20%28LM%29%20V8-4.4L/Repair%20and%20Diagnosis/Technical%20Service%20Bulletins/All%20Technical%20Service%20Bulletins/Suspension%20-%20Suspension%20%20Lamp%20ON%2FDTC%27s%20Set/). A bulletin mention does not establish applicability to a particular diesel or a diagnosis.
- data/lm.txt stores chart identifiers by LM petrol year and engine with a link to the corresponding Operation CHARM index. tools/index.py reproduces the extraction. Pages for 2006 lacked direct entries. Subtype separators are normalized. No repair instructions, ECU images or OEM software are bundled. Counts include base codes and variants. There is no complete L322 database.

## Private fault library

The [research report](reports/L322%20diagnostic%20evidence%20and%20gaps.md) records the source, size, hash and independent counts for the [JLR installer](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe). The reader is specific to those bytes. It checks SHA-256, reads the 87-byte InstallShield descriptors for English help entries 11646 through 17816 in data1.hdr and inflates the selected English help, rule, catalogue, symptom, snapshot and converter blocks from data2.cab. Compare the [unshield format implementation](https://github.com/twogood/unshield/blob/96680ed2147ae9c8366ba659838980cee64ec0d0/lib/file.c). No SDD executable runs. No firmware, guided routines, protected files or OEM text ship with this project.

The importer requires the L322 model, year group and either no engine condition or a matching TYPE. It formats decimal fault types as two hex digits. It collects possible causes only from a single matching help selection for that group and engine condition. The 11,524 definitions include 5,187 with possible causes. Unqualified records may still require different equipment. In SDD 169, data/ids/MODEL_YEAR_BREAKPOINTS.xml lists MY04_5 under 2004 and 2005 but labels it 2004.5–05. It lists both MY06 and MY07 under 2006. Lookups preserve the group on every candidate. Automatic MCP fault association is withheld for 2004 and 2006. The 2007–09 engines use MY07 and 2010–12 use MY10. These mappings alone cannot prove application to a controller.

The [2009 workshop VIN charts](https://lemon-manuals.la/Land%20Rover/2009/Range%20Rover%20HSE/Repair%20and%20Diagnosis%20%28Single%20Page%29/General%20Information/Identification/Identification%20Codes/Identification%20Codes/Description%20%26%20Operation/) give engine character 3 for the 4.2 supercharged petrol in both VIN layouts. The parts catalogue gives 4. Both are accepted as candidates in 2006–09 only. Review these against a build record before relying on them. The [legacy audit](reports/L322%20legacy%20networks%20and%20SDD%20tables.md) discusses the conflict and the physical access evidence.

A private test on Apple Silicon used the genuine installer and compared the counts with separately extracted XML. To repeat with an authorized copy, set SDD_FILE to its path and run `cargo test --locked --release --lib sdd::tests::genuine -- --ignored`. Set SDD_INDEX only to a new private output path if a test export is needed. The app writes a mode 0600 cache and checks its deterministic SHA-256 on reopening. Do not publish this cache. With RR_SDD_TEST_INDEX set to its path, tests/mcp.py and check-ui.sh exercise local results. Rendered screenshots may contain restricted data.

## Linked workshop checks

The private English DTC help index retains 9,890 nonempty help links across 8,521 distinct group, engine, module and exact code combinations. The links include repeated pages and contain 80,273 ordered lines. The 2008 3.6 TDV8 profile has 1,079 linked screens for 1,077 combinations. Counts describe the catalogue. They do not predict the modules or faults on a car.

For each eligible definition the importer resolves the fault-type link first and the base link second, within that same XML file. The exact engine condition selects 8,450 nonempty screens. Before considering general pages, the exact pass leaves 5,460 unmatched links, 119 ambiguous links, 108 references to absent screens, 6,747 empty screens and 73 containing only spacers. It skips blank `empty$I` markers. It preserves headings, repeated terms, cautions and conditions in order. A missing term invalidates its screen. The exact lookup requires the stored code, including leading zeroes and any suffix, even when the linked screen is a base reference.

The [engine selection research](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/adr/ADR-0054-what-may-be-wrong-where-a-code-is-kept.md) prompted a separate audit of unmatched English L322 links. For an engine-qualified definition without an exact fault-type selection, the importer accepts a general page only when the file has one offer for that model and year group, the offer has no conditions and its name is exactly `FLT_TYPE_<suffix>_DTC_<code>_<module>_HLP`. A second offer, even one with an unknown equipment condition, prevents this match. The engine filter still applies to the fault definition. The UI notes the lack of an engine qualifier on this page and [MCP](MCP.md#workshop-lookup) reports `general fault type`. No additional text enters the engine-specific cause lists.

This recovers 1,440 links containing 9,602 ordered lines. MY06 has 499 PCM, 262 VDM and 140 TCCM links, MY07 has 474 PCM links for petrol engines, and MY10 has 65 GSM links for V8 diesel. The 2008 3.6 TDV8 counts are unchanged. For example, P0336-31 retains the exact PCM fault-type screen. The two competing base selections for that engine remain excluded.

**Workshop** performs a manual search within the selected profile. Each term must match in a single screen or its definition. A logger flag means the source text mentions “data logger” or “datalogger”. There are 399 such lines in all, including 107 in the 2008 diesel profile. The latter include 105 action lines specific to the V8 diesel and two mentions without an engine qualifier. The app never translates a mention into a diagnostic identifier. For example, the PCM check linked to P132B-22 calls for angle observations. The two airflow bank channels cannot establish those angles.

For a response log the automatic link requires a recognized profile outside the ambiguous model-year breakpoints, the exact module candidate and fault suffix, a UDS fault response and a VIN response on that source. Confirm the adapter routing and physical module before using a reference. A match does not prove a cause, a safe procedure or actuator support.

To check a private export, run `python3 tools/check_workshop.py /path/to/english/rds-dtc-help /path/to/SDD169.json`. The independent XML reader compares every linked screen, reference, text line and logger flag. The earlier workshop-only extension and its independent reconstruction both produced 16,836,171 bytes with SHA-256 `5f50dfb558f16d50e397321ed3cc6b87080c2865c1846c4bf5d13aacc4782353`. The index with [service rules](#service-references) and general fault-type links is 18,382,060 bytes with SHA-256 `4ebe7ece890470a7b93a4453d629ff21beaf1e5ec9633c4242d2cec42b0710cf`. An independent XML reconstruction using the previous cache for unchanged fields produced the same digest. The private checks on the Mac use `RR_SDD_TEST_INDEX` with `out/render --workshop` and `RR_MCP_WORKSHOP_ONLY=1 python3 tests/mcp.py`. Set `RR_SDD_LEGACY_INDEX` to verify upgrade behavior.

## Symptom and test reference matching

The [legacy network and data report](reports/L322%20legacy%20networks%20and%20SDD%20tables.md) describes the source relationships. The importer uses SPA descriptors 1381, 1396, 1462 and 1546, English Odyssey 18473–18476 and symptom taxonomy 18517. The failure dictionary at 11647 has 256 byte values and a separate -1 sentinel that the importer skips. A missing failure code remains distinct from 00. Native hexadecimal IDs keep their prefix and uppercase spelling in the index. They have no inferred DS2 address or OBD meaning.

Each of the 9,594 source rules retains its own conditions, symptom and module. An English link means an exact procedure ID occurs in the corresponding Odyssey group. A missing symptom name leaves the original path. Profile filtering excludes contradicting engine, displacement and fuel terms, including negations. The lookup assumes diesel or unleaded petrol according to the selected original engine profile. It does not evaluate SDD session permissions, steering position, audio equipment or transmission expressions. These remain unverified. For 2008 3.6 TDV8 the filter retains 3,484 of 4,369 rules across 29 module labels, before symptom and equipment verification. These are candidate references only.

To compare every imported rule against a separately extracted authorized installer, run `python3 tests/compare_sdd.py /path/to/unshield-root /path/to/SDD169.json`. This offline comparison uses the original XML hierarchy. The synthetic Rust tests exercise negation, absent suffixes and unresolved requirements without OEM data.

## Service references

The verified SDD importer intersects each group’s 441 English service IDs with candidate procedure IDs found in its recommendation tables. It checks matching IDs, titles and expected row counts before exporting a deterministic index. See the [underlying data survey](reports/L322%20legacy%20networks%20and%20SDD%20tables.md#a-shared-service-catalogue-overstates-usable-coverage). The four groups have 4, 45, 55 and 108 matched references. The 212 entries count the same reference again if it occurs in another group. The 2006 profile deliberately includes both MY06 and MY07. The catalogue remains searchable with older verified indexes. Importing the original installer again adds the conditions behind the year-group entries.

The rule reader resolves service references within their original recommendation folder, group and rule. It reads L322 expression tables at installer descriptors 1015–1018 and the English symptom taxonomy at 18517. The shortcut path identifies a symptom, even where the shortcut number differs from its final path segment. A decimal failure byte becomes a two-digit hexadecimal suffix. An absent suffix stays absent. Procedure 73510 has no corresponding English catalogue entry in MY07 or MY10, so those four rule mentions are excluded.

| Group | Entries | Rules | Conditions | Symptom and DTC links |
|---|---:|---:|---:|---:|
| MY04_5 | 4 | 12 | 22 | 26 |
| MY06 | 45 | 109 | 220 | 236 |
| MY07 | 55 | 142 | 265 | 268 |
| MY10 | 108 | 310 | 671 | 1,009 |
| Total | 212 | 573 | 1,178 | 1,539 |

These totals include repeated references in separate rules. Of the 1,539 links, 463 refer to faults and 38 of those omit the failure byte. The reader retains term order, polarity and individual expression links in the private index. Each linked expression row in this edition has one leaf. Compound rows, missing paths or ambiguous definitions cause the import to fail. The [independent XML check](tools/check_service_rules.py) compares every reference, rule, condition and ordered link.

The app and [MCP evidence lookup](MCP.md#check-service-conditions) compare only engine family, displacement and fuel against the selected profile. They keep conflicts visible. Session flags, global values, installed options, symptoms, faults and permissions remain unresolved. The app does not combine these into a pass or fail result. An inverted restriction rule is a separate occurrence, never an authorization. For MY07, reference 64310 includes both a diesel engine condition and a heater equipment check. The MY10 link from RLM C1A03-1C to height calibration 66030 is absent in MY07. The catalogue supplies no safe execution sequence or calibration values.

The original installer on Apple Silicon and an independent reconstruction using the previously verified workshop index both produced a 17,140,725-byte index with SHA-256 `480e236a5891936ec561bf7b1e628f54dbeeba511b84de8b4a270290e316b42f`. All five earlier cache formats remain readable. To verify a private installation on the build Mac, run the focused checks below with authorized local copies. The installer, XML and generated index stay outside the release.

```sh
SDD_FILE=/private/SDD_169.00.001_FULL.exe SDD_INDEX=/private/new-index.json cargo test --locked --lib sdd::tests::genuine -- --ignored
python3 tools/check_service_rules.py /private/extracted /private/new-index.json
python3 tests/services.py /path/to/rr-mcp /private/new-index.json /private/old-index.json
```

In MY07, the ABS search includes VDM, the vehicle dynamics controller. See the [L322 network table](https://www.blackbox-solutions.com/site/product?sku=SM131) and the MY07 VDM definition for C1A99-01 in SDD 169. This alias changes search and display only. The 2008 TDV8 group returns 144 VDM code definitions. The [heater guide](docs/ahcm.md) explains the separate AHCM and FBH terminology and diagnostic path.

## Recorded measurements

The SDD 169 importer reads English Gradex converter records 18520–20373 and snapshot descriptors 20374–20379. The latter cover ordinary and bit-level data identifiers (DIDs) at three levels of specificity. Of 15,281 field records, 463 select the L322 explicitly, 2,568 select a module without a vehicle model and 3,806 have neither restriction. The other models are excluded. This leaves 6,837 possible layouts across 1,343 DIDs and 509 referenced converters. The search applies year, engine family and displacement when specified. The **L322 only** filter requires an explicit model condition. The 2008 V8 diesel selection has 37 L322 year matches without engine restrictions and 15 with them.

The reader accepts a single positive 62 response with a two-byte identifier and exactly the expected data length. It assumes one DID per response. Verify that assumption against request logs. In raw mode only explicit field exploration interprets single-frame candidates. Multi-frame responses require a response-only ISO-TP recording. Selecting a source does not identify its ECU. Multiple layouts can match. Unknown, differing or multiple decoded VINs block matching to the selected profile. Logs without a VIN rely on operator selection.

The [published SDD field analysis](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/F11_TESTER_APPLICATION.md) describes big-endian byte ranges, right shift, then mask. Bytes are zero-based after the identifier. A missing single-byte position selects byte zero. Where valid the importer uses the declared offset-first linear formula and displays a state only for a unique range match. It withholds 153 invalid layouts, retains raw counts for 113 unverified map conversions and suppresses one disputed state. There are 6,570 linear candidates, including generic definitions. Synthetic replies exercise RPM, paired 2008 diesel airflow conversions and profile mismatch. They do not prove vehicle support.

An independent check of the [2010 recording](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_195036.csv) found 128 single-frame 9A06 replies on 73B. The generic SDD table offers 12 fields. Its flame field selects bit 4 of data byte 1, high 93 times. The [recorder's monitor](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/firmware/fbh-status-esp8266/README.md) uses bit 12 of the first big-endian word, high 65 times. The two disagree on 28 rows. Without a synchronized reference, the app leaves the SDD field as raw counts and shows a warning. A separate 2008 recording and a confirmed diagnostic route are still needed.

## Input and verification

Use UTF-8 logs up to 8 MiB. The reader processes at most 100,000 lines. In response mode pre-filter to diagnostic responses. Select raw CAN for unfiltered candump traffic. Raw mode bypasses ISO-TP and service decoding. Unrelated broadcasts can look like services. Examples are synthetic.

```
(0.050) can0 7E8#04410C0C80
(0.060) can1 18DAF110#0447010401
(0.070) kwp 85F1105801C14008E8
```

Raw mode also accepts the exact CSV header `epoch,seq,ms,id,dlc,data`. The reader uses milliseconds, preserves eight-digit padded IDs without inferring their wire width and groups sources by epoch. A reset or jump between valid rows increments the discontinuity count. This cannot identify the cause of data loss. The [2010 L322 capture](https://github.com/TERRANZ/l322FBHMonitor/blob/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_195036.csv) yielded 51,695 raw packets, 68 identifiers and 45 discontinuities on Apple Silicon. Set RR_2010_CSV to the local path for `cargo test --locked --test reader l322_public_capture -- --ignored` and the optional MCP and render checks.

Classic CAN uses 3 or 8 hex ID digits, normal addressing and at most eight bytes. Each interface and identifier has separate ISO-TP reassembly with sequence rollover, a one-second gap limit and a 256-stream cap. The file reader generates no flow control. The input must already contain the responses. Extended addressing and CAN FD are unsupported. K-line input uses a physical-address ISO 14230 header, optional explicit length and additive checksum.

Recognized candidates include OBD VIN, ECU name and UDS F190, OBD PIDs 00/04/05/0B/0C/0D/0F/10/1C/20/21/23/40/42/59, count-prefixed OBD stored/pending/permanent DTCs, KWP 58 count and three-byte records, UDS 59 02 status mask and four-byte records, and negative responses. SAE-style decoding assumes a compatible DTC format. Status bytes appear in brackets. No request matching, format negotiation or VIN authenticity checks occur. Unknown records, partial messages and disconnected streams cannot prove an ECU is healthy.

For each UDS 59 02 fault the reader retains the availability mask from that same packet. The Mac app displays only set bits in both the status and the mask, and warns about out-of-mask bits. See the [AUTOSAR diagnostics status definitions](https://www.autosar.org/fileadmin/standards/R21-11/AP/AUTOSAR_SWS_Diagnostics.pdf#page=28). Historical records remain visible when a later response contains zero records. The last positive count and the last negative response are tracked separately. Stored, pending and permanent OBD counts are independent and scoped to one source.

### Legacy DS2 framing

In **Open responses** or MCP capture mode, each line can contain a timestamp in seconds, the literal `ds2` and one complete response in hexadecimal. For example, `(0.5) ds2 4304A0E7` is a synthetic framing test. The complete wire frame is retained including address, total length, status and XOR check byte. Only A0 statuses contribute candidate responders. Other status values remain available without interpretation. See the [independent DS2 description](https://github.com/kmalinich/node-bmw-ref/blob/6db71a9491d58f87c89dafda34538989df763a0b/ds2/protocol.txt).

The reader also accepts [version 1 serial JSONL recordings](https://github.com/jjshoots/e36cli/tree/adc19df4ecdb1745fa89ce2cd809eae1ad729117/car/captures) beginning with a session event. Only use this for classical DS2. Each transaction starts with a complete tx frame, optionally followed by a single matching echo. The reader assembles split rx chunks for one same-address reply, checks length, monotonic chunk times and XOR, and rejects trailing bytes. The five-second limit is an offline association bound. It has no bearing on wire timing. The summary records the last fragment time. Keep the original recording to preserve the requests.

Optional regression tests use the unmodified BMW E36 recordings car-koeo-ident.jsonl, car-koeo-dtc.jsonl and car-koeo-scan.jsonl. Set RR_DS2_FIXTURES to their directory and run `cargo test --locked --test reader ds2_public_recordings -- --ignored` and `/usr/bin/python3 tests/mcp.py`. The first two recordings contain three accepted replies of 46, 35 and 9 bytes. The scan has three accepted replies and twelve transactions without captured replies. An incomplete frame with 13 of 16 bytes never becomes a responder. Read events distinguish incomplete frames from missing replies. A DS2 reply never passes through the OBD decoder, fault lookup or SDD measurement decoder. No BMW ECU definition, active K-line access, DS2 variant support or Range Rover compatibility follows from these recordings.

### Pin 8 and the cluster

The [wiring and service report](reports/L322%20I%20bus%20through%20OBD.md) traces the 2008 diagnostic socket to the cluster and the cluster to the parking-aid module on its separate I-bus. The cluster mediates selected services. Do not join the vehicle wires, reroute the Mongoose pins or apply a logic-level USB interface to either circuit. No reviewed evidence identifies a general frame tunnel, an OBD clock setter or an arbitrary display writer.

Two different paths are useful for validation.

* **At the diagnostic socket only** use an authorized, independently monitored IDS parking-aid read as the baseline. Preserve the tool report, adapter identity and original trace. Confirm the line, direction, timing, module part and software independently. A USB trace needs adapter decoding before using any serial bytes. Compare the app's fixed requests on an isolated, instrumented bench with a matching cluster and module. Stop if the observed route, framing, power or module identity differs.
* **For internal traffic** add an independent, protected, receive-only automotive observer with transmit physically disabled. This needs separate access to the I-bus and a matching diagram. A qualified bench setup can record it alongside a separate pin 8 monitor on a common timebase. Keep both inputs electrically separate. The Mac app imports the recordings. The Mongoose driver does not expose a raw I-bus channel.

**Check pin 8 setup** is for a disconnected vehicle end. The board must already be running matching firmware in state 1. A bootloader reply ends the check before channel selection. The app requests resource 0301 at 9600 baud, pin 8 and parity parameter 16 hex with value 2. It attempts channel close even on failure. No firmware jump, vehicle power requirement or diagnostic transmission is part of this check. Direct USB includes the normal initial echo. The [public USB serial transcript](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/evidence/mongoose-probe-2026-09-12/kline_probe.txt) shows a successful pin 7 selection, lists 8 in an error and accepts invalid parity. Channel acknowledgement alone says nothing about actual switching or 8E1 on the wire.

### Body module reference

[Five DS2 fault memory layouts](docs/body-ds2.md) share the pin 8 transport. The reader binds a single module, observed node and exact identification reply to a fixed method. A new read cannot exceed the recorded request sequence. Neither the file label nor a matching identification reply can establish physical module compatibility.

### DS2 read approval

The [MCP actions](MCP.md#request-a-ds2-fault-read) request one new fault read. A local relay message carries the action and a random review code. The app supplies the independent file, module and transport. Approval is tied to the pending request, selected profile, transport, current session revision and reference review. Reopening the same file invalidates an earlier review.

After a read, the Mac [validates the recording](src/capture/ds2_result.rs) against the reference before offering to share. It checks the VIN label, address and full identification reply. The parking aid must return both blocks. A body read can use a prefix of the approved sequence when fewer blocks are needed. Heater record count cannot exceed the reference count or eight. A reference labelled FBH produces an AHCM recording. The record bytes can change between the reference and the new read.

Both relay endpoints recheck the complete response format for the requested family, with a 64 KiB limit. Only the Mac has the independent file for comparison. Each recorded reply must complete after its request and before the next request. The client receives the new snapshot only after separate approval. This protects the scope of the request. It cannot authenticate file labels, the device or the module.

Stop or a withdrawn request allows an in-flight command to finish. The driver checks cancellation before the next command and still attempts cleanup. A failed channel, device or outer USB close invalidates the recording. The parking peer exercises cancellation before the first command and after each of 16 sends, including cleanup. The focused Mac check is `out/render --ds2-consent`. It runs against the MCP helper and injected device responses. There is no physical DS2 evidence for this L322.

### Heater reference

The [AHCM bench experiment](docs/ahcm.md#guarded-bench-read) shares the pin 8 transport. It uses its own identification and counted fault exchanges, with a hard limit of eight records. Its reference and the parking-aid reference cannot be substituted for each other.

### Parking aid reference

The active bench experiment is limited to 2007–09 L322 profiles. It has **no preset parking-aid address**. Review the [DS2 routing research](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0029-k-line-ds2-and-kwp2000-for-the-legacy-buses.md), [DS2 commands](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/ds2/src/lib.rs) and [PAM block layout](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/ds2/src/fault_memory.rs). The mapping to this vehicle and its firmware is unverified. Only use an independent successful transaction from the exact bench module. Never synthesize missing requests or infer an address from a BMW log. If IDS uses another sequence, retain that evidence for review.

Use UTF-8 JSONL up to 64 KiB and 1,024 lines. The first object has exactly the following fields. Replace the placeholder privately with the actual uppercase VIN. The file author supplies that label. It cannot authenticate the module and is never counted as a VIN reply.

```json
{"event":"session","version":1,"protocol":"DS2","pin":8,"module":"PAM","vin":"<actual VIN>","origin":"reference"}
```

Each following object has only `t` (nondecreasing seconds), `dir` (`tx` or `rx`) and `data` (continuous hexadecimal bytes). Supply three complete transactions at one observed node. Each starts with one outgoing frame, followed within five seconds by one accepted reply, optionally split over multiple rows with at most one matching echo. The DS2 length includes all bytes and their XOR must be zero. The only allowed services are identification 00 followed by 04 01 and 04 02. Each A0 block must contain one header byte and nine three-byte slots. Bits 80 or 40 hex in the second byte flag a slot, 40 marks the present bit. Slots 1–18 are candidates only. They never add to standardized fault counts. Check the original bytes and tool report.

In **USB devices → Read parking aid (DS2) → Open reference**, select the file. Verify the VIN label, observed node, exact generated frames and transport before confirming. The file controls the node and expected identity. Rust regenerates the three fixed reads and has no arbitrary replay operation. Local files can be falsified. Never use an untrusted reference. A profile match cannot verify the connected vehicle. Opening a file and sharing it via MCP never starts the operation.

The powered bench path uses the existing device, board and power checks. A bootloader state may trigger a jump to installed firmware. Each attempt rechecks power and waits up to 1.3 seconds after command acceptance for serial data. The implementation assumes [the proposed inbound line layout](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/mongoose-jlr/src/kline.rs), zero receive status and a matching 0106 transmission indication. These assumptions can reject a functioning device. A missing confirmation, malformed response or changed identification halts subsequent requests. Save output and the original JSONL separately. Recorded TX denotes an attempt, and timestamps are host observations. The app writes `recording` or `incomplete` as origin. Neither can serve as a reference. Only a complete exchange gets slot annotations. A software peer tests these paths. No vehicle has confirmed the hardware, reply layout, address or behavior.

### I-bus recordings

Use **Session → Open responses** with one frame per line in the form `(seconds) ibus HEX`. For unknown timestamps use `(?)`. The [public BMW E53 example](https://github.com/kmalinich/node-bmw-ref/blob/6db71a9491d58f87c89dafda34538989df763a0b/ibus/e53/log-e53.txt#L93) becomes `(?) ibus 800CE724010031373A343920207F`. Keep the source, length, destination, command, payload and check byte. Total length equals the second byte plus two. XOR must be zero. Untimed packets remain in file order, carry a negative time sentinel internally, display as untimed, give null in MCP and do not produce chart points. The 299-frame reference has four display updates, three queries and zero time inputs.

**Time input candidates** use the [BMW input reference](https://github.com/piersholt/wilhelm-docs/blob/7fa1b69bfe653064e8636b0ab028829473743242/gt/40.md#time) and [two annotated examples](https://github.com/kmalinich/node-bmw-ref/blob/6db71a9491d58f87c89dafda34538989df763a0b/ibus/bus-lib-full.txt#L312-L313). Only the exact two-field time layout is recognized. A 12 without a PM bit can mean midnight or noon. Both readings stay visible. [AM/PM display text](https://github.com/kmalinich/node-bmw-ref/blob/6db71a9491d58f87c89dafda34538989df763a0b/ibus/bus-lib-full.txt#L1383) is normalized to 24-hour time. Queries, input and display text are distinct observations.

The session and report show the first 20 entries with one-based packet numbers. Inspect frames to see all packets. For each entry, the first display in each direction qualifies only within five seconds, with a different timestamp and no intervening input. An unreadable display blocks further search on that side. The interval is a review aid, never a response deadline. Missing times, time reversal, malformed, skipped or truncated records and ordinary mixed-bus logs withhold comparisons. For paired CSV the entry must be strictly between the pin 8 request and reply to list those packet numbers. The [test CSV](tests/fixtures/ibus-clock.csv) combines independent examples with invented timing solely to exercise these rules. It provides no vehicle evidence. A matching display cannot prove hand movement, an accepted command or an OBD gateway.

For two synchronized observers, import the exact CSV header `seconds,channel,frame` with one complete frame per row. Use positive or zero seconds on one monotonic clock, `pin8-tx` for tester requests, `pin8-rx` for replies, and `ibus` for separate observations. Use compact hex with no spaces. Exclude local echo and retain original captures separately. Each row represents one complete frame, in acquisition order. The reader counts intervening I-bus frames for a subsequent same-address DS2 reply within five seconds. It never uses an internal frame as a diagnostic responder. A malformed or truncated file suppresses all associations. Results appear in Systems, packet details, events and MCP. A timing association can include unrelated broadcasts. Compare against identical idle windows and repeat with the known-good tester before drawing conclusions. Paired files cannot activate the adapter.

[MCP comparisons](MCP.md#compare-timed-i-bus-recordings) can now check independently recorded time or text against validated I-bus data bytes. The paired CSV parser identifies completed pin 8 exchanges. Their bytes never participate in a text or time match. Separate checks cover checksum damage, packet order, command changes, empty controls and midnight rollover.

## Component review

- [ecu_diagnostics](https://github.com/rnd-ash/ecu_diagnostics) 0.108.0 supplies the DTC formatter. The parser uses strict length checks before interpreting records. No dynamic ECU session runs.
- [OpenVehicleDiag](https://github.com/rnd-ash/OpenVehicleDiag/tree/0d9a6bd) separates ECU data from transport and documents an ECU schema. Its Mercedes parser does not supply L322 definitions.
- [GenericDiagnosticTool](https://github.com/jakka351/GenericDiagnosticTool) describes a general J2534 tool. The requested repository returned 404 during clone and API retrieval. No code from it was used.
- [nusb](https://github.com/kevinmehall/nusb) 0.2.11 provides macOS enumeration and descriptor access. Opening a selected device to inspect configurations does not claim an interface or change its configuration.
- [libj2534_mongoose](https://github.com/roffe/libj2534_mongoose/tree/7900d3a9b6b5b5a5423e72507a1850512f52fdd3) targets MongoosePro GM II 18e1:0107 using USB CDC-ACM. bench/gm contains the C driver, header and fake-port test. On the build Mac a second PTY open succeeded despite TIOCEXCL. The Darwin patch adds flock and tests contention between cooperating clients. Other clients can still ignore it. The bench tests cover virtual CAN paths, ISO-TP and disconnect handling. This is no evidence for JLR firmware or physical bus routing.

## MongoosePro JLR transport evidence

The [independent ARM64 driver](https://github.com/wheelerlaw/mongoosepro-arm64/blob/8eddee59786183654def80b04ded1bcbe4daf3a5/dtmonpro.c) and [device definition](https://github.com/wheelerlaw/mongoosepro-arm64/blob/8eddee59786183654def80b04ded1bcbe4daf3a5/dtmonpro.inf) describe 18E1:0104. They rely on a separate vendor library for pass-through commands. The [older JLR listing](https://www.drivermax.com/Mongoose-JLR-SAE-J2534-USB-OBD-II-Interface-Drew-Technologies-Inc_USB-VID-18E1-PID-0022-01_02_12-2010-09-15-3286020-driver.htm) associates 18E1:0022 with a different generation. These IDs are identification clues, not firmware attestations.

The native Rust test in src/mongoose.rs requires exactly one 18E1:0104 device and one bulk endpoint per direction plus an interrupt input. It claims the relevant interfaces without detaching kernel drivers, sends vendor request DB with value 1, tries a bounded interrupt read and attempts closure with value 0 even after an open error. The interrupt byte remains uninterpreted. The test does not send bulk data, select a vehicle network or issue diagnostic commands. The MCP server cannot start this operation. Fake-device tests cover unexpected descriptors, missing confirmation, failed opening, interrupt timeout and failed close. The real device remains untested.

## Bounded CAN sessions

The independent Rust transport in src/wire.rs uses field layouts and observations from dgcarr’s [MongoosePro JLR Linux project](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver), including its [protocol notes](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/PROTOCOL.md), [validation report](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/docs/VALIDATION.md) and [capture collection](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/tree/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures). The E1 and E2 USBPcap records are from a 2017 Volvo XC60, not a Range Rover. The project is LGPL-2.1-or-later. No vendor library or firmware is included. The test replays selected packet bytes, including an upstream-redacted E2 payload, through a simulated USB peer. Its control replies, packet splitting, fault data and timings are simulated. The redacted identifier contains an invalid VIN character and must remain undecoded.

The USB serial route uses the macOS callout with USB vendor 18E1 and product 0104 as reported by serialport. It ignores dial-in twins and refuses ambiguous ports. Opening is exclusive, 115200 baud, 8N1 with no flow control. The first request is 0109 without a vendor control transfer or echo, following [published serial observations](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/F1_MONGOOSE_TRANSPORT.md). A Mac pseudo-terminal test covers the exact request, split reply, timeout and disconnect. No automatic retry occurs on another transport.

For direct USB the active layout must expose bulk OUT 01 and IN 82 on the same interface plus interrupt IN 83. The application uses nusb and does not detach a kernel driver. macOS may refuse a claim. Board identification sends echo and board-info requests. The CAN operations require a type 5 board reporting firmware 1.1.16.0 and bootloader 1.1.8.0. Both transports check [firmware startup](#firmware-startup) before opening the device. After open the driver rereads board identity and checks the [connector indication](#connector-power-indication). HS uses 500 kbit/s on pins 6 and 14. MS uses 125 kbit/s on pins 3 and 11. All operations are operator initiated. The CAN operations use fixed requests. The separate DS2 bench path uses an address from an operator-selected recording.

| Operation | Requested traffic | Capture |
| --- | --- | --- |
| Record both CAN buses | Request listen-only on 0501 and 1501 together, wildcard filters for each width. No diagnostic transmission or flow control. | Up to 15, 60 or 180 seconds in separate 90,000-frame clips |
| Record CAN traffic | Channel 0501 or 1501, listen flag and wildcard pass filter. Electrical silence unverified. | Four seconds, up to 50,000 nonempty classic data frames of the selected width |
| Identify vehicle by VIN | Up to ten physical 22 F1 90 reads with ISO-TP flow control | First VIN candidate, no fault request |
| Discover UDS responders | Fixed physical addresses, 22 F1 90 and conditional 19 02 AF with host ISO-TP flow control | VIN candidate and status-filtered fault records on the chosen bus |
| Scan both CAN buses | Year-specific HS then MS candidates with per-target VIN and gated fault reads | One log and an adapter journal, including incomplete operations |
| Media module scan | 2010–12 MS-CAN gateway and ten optional destinations with VIN and conditional fault reads | [Read sequence and limits](#media-module-scan) |
| Scan faults by address | Two opening VIN checks, then conditional 19 02 AF at fixed addresses, including some without a VIN reply | [Eligibility and interpretation](#scan-faults-by-address) |
| Detailed two-bus scan | Survey routes with 19 03, indexed 19 04, rechecks and six fixed 22 identifiers after matching VIN and valid fault list | [Per-source coverage](#detailed-two-bus-scan), raw replies, part numbers and journal |
| Extended records | [One selected fault](docs/snapshots.md#extended-fault-records) on a survey route, VIN, 19 02 AF, 19 06 for that DTC and a fault recheck | Up to 192 bytes following the DTC status, candidate counters and adapter journal |
| Record SDD measurement | One candidate route, VIN check and individual 22 reads for one to six identifiers | Up to 30 replies total and all eligible fields in the selected identifiers |
| Read OBD identity | Channel 0601, ISO 15765, 7DF with 01 00 and 09 02 | 7E8, flow control on 7E0 |
| Read 29-bit emissions | [Support and live values](docs/obd29.md) on raw 0501 to 18DB33F1 | Up to eight 18DAF1xx addresses, no flow control |
| Read 29-bit OBD faults | [Stored, pending and permanent](docs/fault29.md) on raw 0501 to 18DB33F1 | Physical flow control for validated first frames only |
| Read 29-bit calibration IDs | [Service 09](#29-bit-emissions-software) on raw 0501 to 18DB33F1 | Rechecked identifiers and support masks, no VIN query |
| Read OBD calibration IDs | [Service 09](#obd-calibration-identifiers) on 0601 to 7DF. Support, advertised identifiers and verification numbers, ID recheck. | 7E8 and 7E9, up to four requests |
| Read OBD freeze frame | [Service 02](#obd-freeze-frames) on 0601 to 7DF. Frame 00 only. | 7E8 and 7E9, up to nine requests |
| Read 29-bit freeze frame | [Service 02](#obd-freeze-frames) to 18DB33F1. Frame 00 only. | 18DAF1xx, up to nine requests |
| Scan OBD responses | Same channel and destination, 09 0A, 03, 07, 0A, 01 05, 01 0C, 01 0D | 7E8 and 7E9, flow control on 7E0 and 7E1 |

The raw CAN implementation draws on a [bench MS trace](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/evidence/mongoose-probe-2026-09-06/listen_ms.txt), [CAN protocol audit](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/F2_CAN_PROTOCOL_AUDIT.md), [filter evidence](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0043-one-pass-filter-on-every-can-channel-before-it-listens.md) and [cross-model VIN search order](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/knowledge/documented/car_number_addresses.json). In **Discover UDS responders**, for 29-bit normal fixed addressing the selected targets are 2A and 10 on HS and 52, 80 and D8 on MS, tester F1. For 11-bit identifiers the request addresses are 7B4, 756, 726 and 7E0 on HS and 726 on MS, replies at request plus eight. See [ISO-TP framing](https://docs.kernel.org/networking/iso15765-2.html). Each address must independently return a recognized VIN before a fault request. Different VINs or incompatible year and width stop discovery. The fault mask AF comes from a [Discovery 4 capture](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json). This sequence has no L322 hardware validation. No clear operation is implemented. Modules that cannot answer VIN, use another protocol or have other addresses remain outside this scan.

See the [H3 read log](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-script-h3-20260919T081902Z-per-id-fix.txt) for the name and fault requests. The validation report covers the three live PIDs in a separate raw CAN test. The combined sequence here has only run against software. Request transmission requires a matching 0106 indication. Queue acceptance alone is insufficient. The journal counts a decoded matching service and PID in the 1.3 second window as an answer. Delayed or unrelated replies can still be misattributed. No physical ECU identity follows from a CAN ID. The app checks connector power between requests, attempts to remove installed filters and close the channel and device on error, and preserves partial results. A failed cleanup leaves state uncertain. Stop testing and isolate the adapter.

The single-bus and scan logs use device timestamps in microseconds and omit USB metadata, sent requests and adapter indications. Preserve the separate output alongside the log. Device timer rollover, unsupported responses and incomplete multi-frame records limit interpretation. The log does not attest to its source. Both CAN routes require physical validation. K-line electrical initialization and manufacturer service procedures are unavailable.

### Command numbers and reply boundaries

A detailed inspection can send more than 255 adapter commands. The native driver now cycles from 1 through 255 in the 16-bit little-endian sequence field. This matches the [reference driver](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/src/session.cpp#L50-L64) and the [observed rollover](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-filter-probe-20260913T113817Z.trace#L511-L514). The earlier driver sent 256 at the first rollover. There is no evidence about how the target firmware handles higher values. These numbers belong to adapter commands. ISO-TP consecutive frames use a separate counter.

One command is outstanding at a time. The driver checks both routing words, the operation and the full sequence word. It rejects a response that started in the decoder before its command, an unmatched command reply, a second transmit completion or a completion outside a pending transmission. A matching CAN response before transmission confirmation stops the read. Unsolicited receive frames do not consume command numbers. The [20,000-command test on a reference adapter](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-sequence-burst-20260913T121643Z.txt) supports reuse after a reply. Neither a counter nor a repeated selector can exclude a delayed, identical reply arriving after reuse.

Every UDS module read, including quick survey and single-bus discovery, checks for pending bytes or frames before the request and listens for 50 ms after a reply or timeout. An extra frame from the target or a truncated envelope stops the scan. This interval is a host check, with no established ECU timing guarantee. A failed filter removal is reported as uncertain cleanup even when channel and device close subsequently succeed. The driver does not retry the same removal. Buffered data after close also flags uncertainty.

The [optional offline test](src/wire/tests/filter_trace.rs) checks the SHA-256 digest of the [reference trace](https://raw.githubusercontent.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-filter-probe-20260913T113817Z.trace) before processing it. Set `RR_FILTER_TRACE` to a local copy and run `cargo test --locked --lib wire::tests::filter_trace -- --include-ignored`. A software transport compares all 1,041 outgoing envelopes, supplies the recorded responses in their original chunks and checks four rollovers and one expected adapter refusal. The trace supplies the operations and payloads. The driver supplies framing, sequence numbers and response matching. No recorded operation can reach USB. The regular regression test splits two original exchanges into single bytes across a rollover. The [probe notes](https://raw.githubusercontent.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-filter-probe-20260913T113817Z.txt) describe an adapter with no vehicle or external power.

### Simultaneous CAN recordings

The app requests the same HS and MS settings as the separate listeners, leaving HS open during MS setup. [ADR-0043](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0043-one-pass-filter-on-every-can-channel-before-it-listens.md) records filter acceptance on each bus. The [passive reader](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/crates/mongoose-jlr/src/passive.rs) provides reference field layouts. Neither source verifies simultaneous reception on the target hardware. Even acknowledgement of the listen flag cannot establish electrical silence.

After the two channels and four filters are configured, the recorder starts a monotonic clock. It excludes setup traffic. The approximate host start time in microseconds since the Unix epoch is recorded in session.txt. Host timestamps include transport, buffering, scheduling and storage delays. Preserve the device counter separately. Its rollover, relationship between channels and units on other firmware have yet to be verified.

A fresh 0700 subdirectory contains 0600 files on filesystems supporting Unix permissions. The recorder caps a session at two million frames and 64 markers. Clips use the header `host_us,adapter_us,bus,id,flags,data`. The time axis is host elapsed microseconds, the second value is the raw 32-bit device counter. The bus is hs0 or ms0. Three or eight hex digits preserve identifier width. The flags field is the raw status. Bytes are hex in wire order. A mark row has the elapsed time, an empty device counter, mark, its sequence number and two empty fields. The end row substitutes end and one of elapsed, stopped, next or partial. Check session.txt independently for errors during cleanup.

The importer suppresses marker comparisons on malformed, partial or unterminated clips. For each marker and source it compares frames of equal length up to one second on each side inside this clip. It requires two or more frames on each side, excludes exact ties, and retains bits that stay fixed on each side but differ across the event. The report lists up to 20 differing sources per marker. Sparse traffic, jitter, rollover across clips and simultaneous changes limit interpretation. No continuity is assumed between files. Software peer tests cover 90,001 frames, rotation, both widths, cancellation, refusal, overflow, disconnection and attempted cleanup of both channels. The software peer rejects any CAN transmit request on this path.

### Whole recording approval

The [MCP timeline request](MCP.md#request-a-dual-can-recording) adds a dedicated request type T. The app creates a fresh recorder after the user reviews the setup and chooses a directory. Setup, request identity and the open session revision must still match when the folder picker returns. Ordinary recording leaves the in-memory copy disabled.

The recorder copies each accepted row into a private buffer while saving the CSV files. Only the disk files have intermediate `next` footers and repeated headers at 90,000-frame boundaries. The buffer keeps one continuous sequence of frames, host times, adapter ticks and numbered markers. It includes a single final `elapsed` or `stopped` footer. It never imports a folder or reopens a clip for sharing. Later edits on disk cannot change the approved bytes. A known capture, power, channel cleanup, USB close or report error prevents release. Reaching the recorder safety cutoff during collection leaves a partial recording on disk.

Only the original request ID can receive the one-use review. The second local approval shares raw bytes with flag 1. The existing snapshot method cannot answer this request. A nonblocking socket writer waits for capacity and stops on revocation or a transfer timeout. The helper accepts at most 128 MiB, two million frames, 8,192 distinct bus and identifier combinations, 64 consecutively numbered markers starting at 1 and 200 seconds of host elapsed time. At least one frame is required. The maximum selectable duration is 180 seconds. The helper analyzes the whole stream so marker comparisons and independent observations can span a rotation. Ordinary files keep the original import limits. The client can retrieve packets in inclusive host-time windows, including packets from the same timestamp.

[Adapter tests](src/wire/tests/timeline_tests.rs) run a simulated Mongoose through rotation, replace and delete the clips, then deliver the original review across a real Unix socket. [Relay tests](src/bridge.rs) check a 120 MB transfer, cancellation with a slow reader and superseded requests. The [helper test](tests/mcp.py) uses 160,000 synthetic frames across two buses and a marker at the split. Set `RR_TIMELINE_LIMIT_TEST=1` for the additional two-million-frame boundary test. The tests validate software only. Independent bench measurements of signal levels, adapter behavior and frame loss are still required.

### Clock observations

See [L322 clock through OBD alone](reports/L322%20clock%20through%20OBD%20alone.md) for the two 2010 recordings. On raw CAN the reader checks each source for a calendar interpretation of bytes 2–7 in eight-byte records without filtering by ID. Every sample must contain a valid binary date and time in 2000–2099. It requires ten advances over at least ten recording seconds with no backward movement. The difference between elapsed calendar and capture time must stay within 1.5 seconds of the initial offset, a heuristic that tolerates whole-second quantization and modest jitter. It counts only adjacent 59 to 00 second transitions one second apart. It reports at most 20 candidates, including on logger files with known sequence gaps. Gaps remain unobserved. Malformed or truncated logs suppress this check. A time correction can itself break the progression test.

A second pass checks for jumps of at least 30 seconds in either direction after subtracting elapsed recording time. It requires a time-ordered file without known sequence gaps. The same source must be sampled throughout at intervals of at most two seconds, with positive elapsed time across each jump. Each uninterrupted run, including the first and last, must independently pass the ten-second progression test above. A single spike, bad date or short run disqualifies that source. The reader shows up to 20 jumps in source order. The shift is rounded to whole seconds. A marker within two seconds of the first new value supplies a timing comparison. A reset, independent clock or change of source behind a shared CAN identifier can also explain a jump.

These thresholds are analysis choices. They can miss small corrections, sparse broadcasts, missing traffic and changes near a clip boundary. The [synthetic test](tests/fixtures/clockstep.csv) advances one minute beyond elapsed time. Both public 2010 recordings have sequence gaps and are ineligible for jump detection. No 2008 setter or display operation was tested.

With independently noted readings, [compare_clock](MCP.md#review-saved-evidence) checks a clean recording for adjacent hour and minute bytes in binary or BCD in either order, or ASCII HH:MM. A position must match every frame of the same source and size within every window. These are hypotheses. No identifier or pattern establishes the receiving ECU, permission to write or a clock-setting command.

### Scan outcome preservation

New nonempty UDS survey, discovery, manufacturer and OBD response logs can start with `# rr-scan-v1 ` and a JSON object. The writer projects completion, cancellation, cleanup, skipped route and missed response counts from the adapter journal. It excludes free text, USB descriptors and error details. The reader limits this header to 1 KiB and validates the field set and route syntax. Treat it as untrusted metadata. An absent header leaves the outcome unknown. A reached route cannot prove a request was sent. Keep the original journal separately for transport diagnosis. The header never authorizes a request.

### Connector power indication

Before opening a vehicle channel and at the existing checkpoints during reads, the driver requests value 3 using device operation 000C. It requires a successful status, a 28-byte reply body and the same value ID. The [F1 USB capture](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/windows/20260913T161407-f1-vbatt/wire.pcap) supplies two complete request and reply pairs for the [replay test](src/wire/tests/power_tests.rs). They decode to 14,073 and 13,966 mV. No firmware or pin measurement has been verified on the target cable.

[Independent MongoosePro observations](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/adr/ADR-0030-the-battery-read-and-shown-as-a-standing-indicator.md#L671-L726) include readings up to 7,900 mV on a disconnected input and a repeated 36,264 mV saturation value on a different adapter. RR Diagnostics adopts the same rejection limits. Below 9,000 mV a disconnected input and a low supply cannot be distinguished. At or above 36,264 mV the signal is treated as off scale. Either condition stops the operation and the driver attempts cleanup. **These bounds only filter two known adapter failure modes.** A reading inside the bounds cannot establish electrical safety, a connected vehicle, ignition state, battery health or suitability for programming. Check the actual supply independently.

**USB devices → Save output** records the count and range of accepted indications. A rejected raw value appears separately with the failure reason. The check adds no commands to disconnected USB inventory, board identification or pin selection. No programming voltage is requested.

### OBD calibration identifiers

[ISO 15031-5:2006 §7.9](https://share.qclt.com/%E6%B1%BD%E8%BD%A6%E8%AF%8A%E6%96%AD%E5%8D%8F%E8%AE%AE2/ISO-15031-5%5B1%5D.pdf#page=113) defines Service 09. The [published examples](https://share.qclt.com/%E6%B1%BD%E8%BD%A6%E8%AF%8A%E6%96%AD%E5%8D%8F%E8%AE%AE2/ISO-15031-5%5B1%5D.pdf#page=117) and [Annex G, table G.6](https://share.qclt.com/%E6%B1%BD%E8%BD%A6%E8%AF%8A%E6%96%AD%E5%8D%8F%E8%AE%AE2/ISO-15031-5%5B1%5D.pdf#page=188) describe identifiers, verification numbers and their order. The [reader](src/capture/calibration.rs) uses the ISO 15765-4 format only. The [Mongoose capture archive](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/tree/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/windows) supplies a VIN exchange for adapter framing. It does not validate these requests on a V168 or L322.

The [driver](src/wire/calibration.rs) sends 11-bit functional requests to 7DF at 500 kbit/s on pins 6 and 14. It accepts 7E8 and 7E9, with adapter flow control on 7E0 and 7E1. After `09 00`, the support mask of each source determines which replies to expect. Send `09 04` for CALIDs and `09 06` for CVNs only if advertised. Repeat `09 04` if used. Reject a changed list, missing advertised reply, unexpected source, duplicate result or broken ISO-TP sequence. Keep both sources separate, even when they answer in a different order.

The normal response window is 1.3 seconds. During `09 06`, a `7F 09 78` response can extend the wait by [up to five seconds](https://share.qclt.com/%E6%B1%BD%E8%BD%A6%E8%AF%8A%E6%96%AD%E5%8D%8F%E8%AE%AE2/ISO-15031-5%5B1%5D.pdf#page=30). The app limits this to four pending replies per source and twelve seconds per request. Consecutive frames must arrive within one second. A device clock reversal interrupts the read. These limits can exclude legitimate slow replies.

Accept up to 16 records per type and source. Each identifier occupies 16 bytes of printable ASCII with optional trailing zero padding. Preserve spaces and all eight hexadecimal digits of each four-byte CVN. When both counts match, show the values together in reply order. Otherwise keep separate lists because an identifier can have several CVNs. A source address alone cannot identify a physical module or establish that a calibration is original.

Both ends of the [MCP exchange](MCP.md#request-obd-calibration-identifiers) check the complete tagged recording, capped at 16,384 bytes. Individual untagged replies can still appear in the packet list. The [synthetic recording](tests/fixtures/obd-calibration.log) exercises Session and Report. The [software peer](src/wire/tests/calibration_tests.rs) also exercises interleaved frames, sequence wraparound, malformed inputs and a delayed response over a virtual Mac serial pair. No physical adapter or ECU was involved.

### 29-bit emissions software

This separate isolated bench read uses the [same Mode 09 identifier and CVN definitions](#obd-calibration-identifiers). The [network layer](src/wire/segmented.rs) follows the 29-bit addressing and flow-control layout from [ISO 15765-4:2005, tables 5 and 7](https://law.resource.org/pub/us/cfr/ibr/inc/iso/iso.15765-4.2005.pdf#page=19). The operator chooses this read explicitly. There is no automatic switch of protocol or fallback on silence.

1. On HS-CAN at 500 kbit/s on pins 6/14, send `09 00` to 18DB33F1. Accept up to eight 18DAF1xx addresses, excluding F1 and FF. Record each support mask separately.
2. Send `09 04` if advertised by any responder. Expect exactly the sources advertising 04. Repeat with `09 06` for the sources advertising 06. Keep support-only addresses separate. Stop if none advertises either type.
3. For a valid segmented first frame, send a single physical Continue To Send on 18DAxxF1 to that source. Require its confirmation before accepting that source's consecutive frames. Other sources can still reply while a transmission is in progress. This bounds the operation at five functional requests and 24 physical flow controls.
4. Repeat `09 04` when used. Require exact agreement including record order. Finish with `09 00` and require identical sources and masks. These checks cover what was reported during one operation. They cannot authenticate the controller, determine whether the firmware was modified or prove a file is safe to install.

Only CVN requests can extend a 1.3-second window on a valid `7F 09 78`. Each responder has its own pending timer, with at most four extensions of up to five seconds each and a twelve-second cap on the window. After all expected replies resolve, preserve the original window and at least 100 ms to detect extra replies, subject to the cap. The [driver tests](src/wire/tests/cal29_tests.rs) include a delayed response on a Mac virtual serial port. A [full-capacity synthetic test](src/wire/cal29.rs) replays eight addresses with 16 IDs and 16 verification numbers each. No vehicle compatibility follows from these checks.

The [MCP request](docs/cal29-mcp.md) uses a separate grant from the 11-bit operation. A clean recording up to 32,768 bytes must replay in full. Reports preserve each source and pair IDs with CVNs only where counts match. A software number chosen in **Configuration → Factory files** remains a private [catalogue search](docs/factory-packages.md).

### OBD freeze frames

**Experimental, isolated bench only.** [ISO 15031-5:2006 §7.2](https://share.qclt.com/%E6%B1%BD%E8%BD%A6%E8%AF%8A%E6%96%AD%E5%8D%8F%E8%AE%AE2/ISO-15031-5%5B1%5D.pdf#page=87) and [SAE J1979, May 2007, §7.2](https://yabb.autonerdz.com/yabbfiles/Attachments/1979v3.pdf#page=76) describe the generic service. The [MongoosePro validation report](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/docs/VALIDATION.md#L694-L698) explicitly excludes Mode 02. No L322 or V168 adapter has been validated.

The 11-bit read uses the OBD scan's HS channel, two filters and 1.3 s receive windows. The adapter handles ISO-TP framing for the functional request to 7DF. The [29-bit read](src/wire/freeze29.rs) sends single frames on raw HS-CAN to 18DB33F1. It expects eight-byte CAN frames from up to eight 18DAF1xx addresses, excluding F1 and FF. It checks transmit confirmation, response length, source, frame number and adapter time for each 1.3-second window. There is no physical retry or fallback to another route. The [software peer](src/wire/tests/freeze29_tests.rs) exercises the request and response sequence, including cancellation and malformed traffic. The [example recording](tests/fixtures/freeze29.log) is synthetic.

Both reads use the same [plan](src/wire/freeze.rs). The table shows hexadecimal service bytes. The third byte selects frame 00. Only one PID is requested per window.

| Step | Request | Required evidence |
| --- | --- | --- |
| Discover | `02 00 00` | `42 00 00` plus a four-byte mask per responder. Bit 31 advertises PID 01. Require bit 30 for the trigger. |
| Identify | `02 02 00` | `42 02 00` plus two code bytes from each source advertising PID 02. Zero means no saved frame at that source. Silence leaves the result unknown. |
| Read | `02 pp 00` | In order, request supported PIDs 04 load, 05 coolant, 0B absolute manifold pressure, 0C RPM, 0D road speed and 10 mass airflow. Each responding source must have a nonzero trigger and advertise that PID. Use the same units as Mode 01. |
| Recheck | `02 02 00` | When any source has saved readings, all original trigger replies must repeat, including zero replies. |

Stop after a request on cancellation. Stop on missing transmit confirmation, extra or malformed packets, missing expected replies, a changed source or trigger, loss of power or a negative response. Incomplete results can be reviewed locally. Data from a missing responder cannot be reconstructed. A matching trigger cannot exclude a new fault with the same code. A shared MAP reading cannot identify an individual turbo fault.

The [reader](src/capture/obd.rs) accepts single-PID responses in diagnostic logs. It groups by interface, response ID and frame number. It also recognizes imported 7E8–7EF and 18DAF1xx response candidates, with tester and FF excluded from the latter. The 11-bit bench read uses 7E8 and 7E9 only. Imported values may have no trigger recheck. Those remain unlinked. A linked group requires a clean recording, distinct readings between matching nonzero trigger replies, monotonic receive times and consistency with any support mask. The app's own labelled scan additionally requires the supported subset in scan order. The reader limits input to 256 groups and 16 values per group. Receive times cannot timestamp the original fault. Raw CAN mode performs no diagnostic decoding.

[Figure 3.1.5c of Fernando Bocanegra Gallardo’s report](https://lcsi.umh.es/docs/pfcs/PFC_TFG_Bocanegra_Fernando.pdf#page=23) shows different support masks for 7E8, 7EA and 7EB. The [software peer](src/wire/tests/freeze_tests.rs) uses its 7E8 mask in one test and checks that 0B is omitted. The trigger, measurements and USB envelopes in this test are synthetic. A second test runs separate responder masks and faults over a virtual Mac serial pair. Both need comparison against independently recorded adapter traffic and an authoritative diagnostic report on the target vehicle.

### OBD monitor

The confirmed monitor uses the same ISO channel, HS bus, power checks, 7DF destination and two filters as the OBD scan. It first requests 01 00. Each 41 00 response supplies a [big-endian PID bitmap](https://www.totalcardiagnostics.com/support/Knowledgebase/Article/View/104/0/obd2-pids-for-programmers-technical). Bit 31 represents PID 01. The poll order is 0C, 05, 0D, 04, 0B, 0F and 10, restricted to supported PIDs. See the [standard PID conversions](https://www.csselectronics.com/pages/obd2-pid-table-on-board-diagnostics-j1979). These are generic measurements with no bank assignment or manufacturer thresholds.

The driver starts up to 36 data requests over a 60-second scheduling window after discovery. A stop request takes effect between requests. A missing, malformed, duplicate or conflicting response window halts polling. Each accepted source must have advertised the returned PID. A single valid reply can satisfy a window even if the second source is silent. The app drains accepted readings every half second. The original log can also contain rejected replies. The driver rejects repeated or reversed times between windows and out-of-order replies within a window. Save the report for the adapter journal. No physical timing or sampling frequency has been established.

The [dedicated MCP grant](MCP.md#request-obd-telemetry) requires a fresh recording and separate permission to share. Both ends check the 8,192-byte limit and reconstruct the sequence from the response log. The optional `obd_windows` array in the scan header holds a responder mask for each window, including the initial support read. Bit 0 represents 7E8 and bit 1 represents 7E9. This preserves boundaries when consecutive requests use the same PID. A complete run has 37 nonempty windows. The header counts all absent addresses, while the report counts missed readings only for advertised PIDs. A missing header, older recording, interruption, uncertain cleanup or inconsistent sequence leaves individual responses available for inspection without a complete telemetry summary. The checks establish internal consistency only.

### UDS fault snapshots

[Stored fault conditions](docs/snapshots.md) describes the fixed read sequence, evidence requirements and limits. A response log can carry the advisory operation `snapshot`. The app reconstructs the records from received ISO-TP bytes. Source and full three-byte code determine which fault details display them. Missing layouts leave raw data only.

### Manufacturer monitor

This is an isolated bench experiment. The design combines [UDS ReadDataByIdentifier](https://uds.readthedocs.io/en/stable/pages/knowledge_base/service.html), [published live read research](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0022-live-reading-the-same-reads-repeated-at-a-stated-cadence.md), the [compiled survey routes](#two-bus-survey) and [verified SDD 169 snapshot layouts](#recorded-measurements). These sources do not demonstrate that a particular ECU will respond to a live read. The driver never sweeps identifiers.

* A verified private library must name the L322 year group and the exact module. Engine family and displacement filters apply wherever present. A single compiled route must exist. Generic and module-only definitions are ineligible.
* A candidate layout contains one module and one identifier. The data must fit one classic ISO-TP single frame after the positive response service and two identifier bytes. Different lengths, conflicting names or overlapping bit assignments exclude the entire layout. Conversion warnings exclude the layout except for the [full-width map case](#unscaled-monitor-readings) below. Equivalent rows collapse after profile filtering. For the 4.4 TDV8, TCM DD02 has incompatible temperature and voltage interpretations in the same byte. That combination is excluded.
* Rust resolves the selection again before accessing USB. The module must answer the VIN request with a recognized VIN matching year and engine on its own response address. The driver then polls one to six distinct identifiers on that same route in the approved order. Every request is a separate 22 read in the default session. It checks power and cancellation between reads. No session change, security access, reset, actuator control or write occurs.
* At most 30 polls start in a 60-second window after identity checks, with at least 250 ms between reads. The scheduler plans whole rounds, so four identifiers receive up to seven polls each. Service, identifier, length and source must match. A refusal, silence, extra observed reply, incomplete envelope or non-increasing measurement timestamp halts polling. The 50 ms quiet check cannot exclude every delayed response. A pending response may extend the current request. Device timestamps can wrap. Neither timing nor bus behavior is physically verified.
* A saved response log carries the advisory operation `measurement`. The app and helper recompute channels from the response bytes with a verified library. Replay requires one source, a recognized VIN and strictly increasing measurement times. The original single-identifier format still requires the same identifier on every data reply. Multi-identifier logs carry an ordered numeric `monitor_dids` array. The decoder checks every reply in order against the entire planned number of rounds and the independently resolved layouts. A missing reply, wrong identifier or partial round prevents automatic reconstruction. Interrupted or malformed sessions retain raw evidence. The log carries no permission to transmit.

| Profile | Choices | Fields | Candidate modules |
| --- | ---: | ---: | ---: |
| 2007–09 3.6 TDV8 | 30 | 45 | 11 |
| 2007–09 4.2 V8 SC | 43 | 62 | 11 |
| 2007–09 4.4 V8 AJ | 44 | 63 | 11 |
| 2010 3.6 TDV8 | 27 | 40 | 8 |
| 2011–12 4.4 TDV8 | 32 | 45 | 8 |
| 2010–12 5.0 V8 SC | 35 | 54 | 8 |
| 2010–12 5.0 V8 | 36 | 55 | 8 |

With `RR_SDD_TEST_INDEX` pointing to the private verified cache, run `cargo test --locked --lib measurement -- --ignored --nocapture` on the build Mac. Across the individual years, the software peer exercised 655 profile and route choices, 19,650 polls and 29,010 synthetic samples. It compares all reopened sample times, labels, sources and values with the stream. Unit tests omit the poll delay. A separate [synthetic paired recording](tests/fixtures/interleaved.log) exercises PCM 0504 and 0505 on the 2008 TDV8 profile. The private SDD 169 MY07 V8DIESEL snapshot definitions give a two-byte count and a factor of 0.36 kg/h per count for both banks. This still needs comparison with a known-good live reference. The shared horizontal axis uses elapsed time from the first measurement reply. Separate vertical scales allow different units. CSV rows retain the device clock and response order without interpolation. [The synthetic log](tests/fixtures/measurement.log) is an offline regression fixture.

### Unscaled monitor readings

The English SDD 169 `gradex/Snapshot/Fully Qualified DID Formatting.xml` and the referenced files in `gradex/Converters` establish the payload sizes below. To check a candidate, match the module, L322 year group and engine restrictions before looking up the converter. The generic D906 bit entry and the module-only TCCM D118 entry describe other contexts. A DID on its own cannot identify the signal.

| 2008 3.6 TDV8 module | DID | Field | Bytes | Raw observations at adjacent map breakpoints |
| --- | --- | --- | ---: | --- |
| Transfer case (TCCM) | D902 | Clutch calibration angle | 1 | 127 maps to 254000 and 128 to −256000 |
| Transfer case (TCCM) | D906 | Control motor angle | 2 | 32767 maps to 2047937 and 32768 to −2048000 |
| Parking brake (PBM) | D118 | Motor current | 2 | 32767 maps to 3276700 and 32768 to −3276800 |

These are converter table numbers. Interpreting them directly in degrees or amperes would be misleading. D906 maps 65535 to zero. The MY10 PBM D118 converter maps 32767 to 327.6, unlike MY07. There is no verified common divisor or signed physical scale. The table names refer to controller variables. Reading the clutch calibration angle field cannot perform a calibration.

The [reader](src/sdd/measurements.rs) accepts only one qualified row covering the entire one- or two-byte payload, with zero shift, a full mask, a verified map entry and no assigned unit. It retains the unsigned big-endian value. The same criteria include two extra MY10 petrol PCM layouts (0917 and F456). They do not add a route to the earlier petrol or diesel profiles. The [synthetic recording](tests/fixtures/unscaled.log) exercises values 32767, 32768 and 65535. None of these candidates establishes live ECU support.

The [measurement grant](src/wire/measurement/grant.rs) derives the expected route and reply widths from the operator-selected catalogue keys. The Mac checks before offering to share and the helper checks again before exposing a recording. The older one-key format omits the plan from its header, so both endpoints compare each reassembled positive reply. A matching incomplete prefix remains marked incomplete. With the verified index set in `RR_SDD_TEST_INDEX`, run `RR_RAW_MONITOR_ONLY=1 /usr/bin/python3 tests/mcp.py` and `out/render --measurements` to exercise synthetic relay requests and refusals.

### VIN search

**Isolated bench only.** The [SDD search description](https://github.com/Oleg-mk/jlr-scanner/blob/a751a2d438af193c726f319b2630f07dabae486c/docs/adr/ADR-0049-a-car-that-names-itself.md) and its [address list](https://github.com/Oleg-mk/jlr-scanner/blob/a751a2d438af193c726f319b2630f07dabae486c/fixtures/knowledge/documented/car_number_addresses.json) describe a search across multiple vehicle programmes. The module names are hints. They cannot establish fitment or identify the responding ECU on an L322.

| Step | Bus | Candidate | Request | Reply |
| --- | --- | --- | --- | --- |
| 1 | HS | PBM | 7B4 | 7BC |
| 2 | HS | PBM | 756 | 75E |
| 3 | HS | BCM | 726 | 72E |
| 4 | MS | BCM | 726 | 72E |
| 5 | HS | PCM | 7E0 | 7E8 |
| 6 | HS | PBM | 18DA2AF1 | 18DAF12A |
| 7 | MS | BCM | 18DA52F1 | 18DAF152 |
| 8 | HS | PCM | 18DA10F1 | 18DAF110 |
| 9 | MS | ACM | 18DA80F1 | 18DAF180 |
| 10 | MS | GWM | 18DAD8F1 | 18DAF1D8 |

The reader closes the channel before changing bus or identifier width. It filters for one reply ID at a time and sends only UDS 22 F1 90 and required ISO-TP flow control. Silence for 1.1 seconds or 7F 22 31 advances the search. A first pending 7F 22 78 starts a five-second deadline. Other refusals, malformed replies, an unanswered pending reply, unexpected traffic, power or cleanup errors and operator cancellation stop the search. A first positive reply ends the search even if the VIN is unrecognized.

Only an uninterrupted new search can select a profile. The catalogue must match the 17 characters and the expected addressing group (2005–09 extended or 2010–12 standard). There is no 2002–04 legacy fallback. Reopened logs retain the previous profile. An advisory `identify` header, matching count of silent windows, ordered refusal and pending records and one final VIN response are needed for a candidate. This cannot authenticate a file or prove vehicle identity. Fault surveys still require their own operator review and a VIN from each target.

The [software peer](src/wire/tests/vin_tests.rs) tests request order and interruptions. To compare the 60 reference records, download the pinned address list above and run `RR_VIN_ROUTES=/path/to/car_number_addresses.json cargo test --locked --test reader vin_search_manifest -- --ignored`. No physical VIN exchange has been validated.

### Two-bus survey

**Experimental, isolated bench only.** This is a separate operator-confirmed action. It uses a fixed plan based on the selected profile, never a range scan. The table below lists candidate request addresses, in hexadecimal. They are hypotheses for testing. A row is neither a list of fitted modules nor proof that any one of them accepts these services.

| Model year | HS on 6/14 | MS on 3/11 |
| --- | --- | --- |
| 2007–09 | PBM 2A, PCM 10, TCM 18, TCCM 19, RDCM 1A, ATCM 1C, VDM 20, RLM 2B, SASM 32, RCM 58, OCS 5A, IPC 60, FLM 70 | ACM 80, RDUM 6D, RHVAC 99, DCSM 9C, RBM BA, VIM C0, TPM DA |
| 2010–12 | PBM 756, PCM 7E0, IPC 720, RCM 737, ABS 760, TCCM 761, OCS 765, ATCM 792, RDCM 795, RLM 7D3, TCM 7E1 | ACM 727, RDUM 705, RBM 766, DCSM 776, RHVAC 785 |

The [JLR installer](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe) includes a **cross-model** monitor dictionary in `CURRENT_PAG_UTILS_RUNTIME/CANLinkMonitorData.xml`. For each row compare the module description and mnemonic with the matching programme filenames in `CURRENT_JLR_XCL_XML_DATA_XML/Xml/L322_200700` and `L322_201000` and the network columns in [SM131](https://www.blackbox-solutions.com/site/product?sku=SM131) and [SM136](https://www.blackbox-solutions.com/site/product?sku=SM136). All 36 candidate combinations have corresponding names and dictionary entries. This only cross-checks names and topology. The dictionary includes alternatives and address reuse. The filenames do not state physical routes. No protected files were decoded. Equipment, region and controller revisions still matter.

The earlier table uses one-byte physical addresses. Format each request as 18DA TA F1 and each expected reply as 18DA F1 TA following the [normal fixed addressing analysis and December amendment](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0017-derived-normal-fixed-identifiers.md). The later table uses 11-bit requests and a candidate response at request plus eight. All 11 later HS pairs and the ACM pair also appear on the corresponding buses in the [Discovery 4 session](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json). The other four MS pairs are derived from the dictionary and convention only. Do not extend these routes to other addresses by analogy. In particular 733 has conflicting labels, 797 is shared, and later VIM bus evidence differs by model. The survey excludes these, early transitional years, DS2 and optical nodes. The ACM address can only test the electrical gateway.

The reader checks the parking brake and powertrain destinations first. If neither supplies a matching VIN it stops. An invalid or conflicting VIN, wrong year or wrong engine ends the run. Every fault query requires the same target to have returned the matching VIN. A refusal or silence during VIN lookup skips that target's fault query. The two channels open sequentially on the same connection. Failures during HS close prevent MS open. The operator can stop at request boundaries. An in-flight ISO-TP response may still require flow control. Known transport failures, including [discard, overflow, transport timeout and power loss indications](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/evidence/MONGOOSE_STATUS_WORDS_2026-11-14.md), interrupt the operation. Always inspect the separate USB journal for failed cleanup, skipped addresses and unanswered requests.

The scripted adapter tests cover both widths, VIN and engine mismatches, silence, refusals, power loss, cancellation and channel closure. A macOS pseudo-terminal also exercises all 20 earlier candidates through the native serial transport with a synthetic peer. For the independent response comparison, set `RR_D4_SESSION` to the external Discovery 4 JSON path when running `tests/mcp.py`. Only the 30 positive fault-read payloads are interpreted, with synthetic framing and timing. They contain 10 fault records and 23 empty replies. This checks decoding, without confirming a single L322 ECU. The [synthetic survey](tests/survey.log) covers two networks, two refusals and an explicit empty response. Set `RR_SURVEY_FIXTURE` to its absolute path for `./verify.sh`.

### Scan faults by address

**Isolated bench only.** This separately approved operation uses the [same candidate routes](#two-bus-survey). It tests whether a controller can report faults when it cannot supply a VIN. The survey and detailed scan retain their stricter requirement for a matching VIN at every queried address.

1. Request `22 F1 90` on HS at the parking brake and powertrain addresses before any fault requests. Require at least one recognized L322 VIN for the selected year and engine. Every VIN received throughout the scan must match it.
2. Reuse those two results and request the VIN at each remaining address in order. At each route request [faults by status mask](https://udsoncan.readthedocs.io/en/latest/udsoncan/services.html#udsoncan.services.ReadDTCInformation.Subfunction.reportDTCByStatusMask) once with `19 02 AF` after a match, VIN silence or a VIN [negative response](https://uds.readthedocs.io/en/latest/pages/knowledge_base/diagnostic_message.html) of `11` (service unsupported) or `31` (out of range). Other final refusals skip that read. A pending reply does not authorize a new request.
3. Switch from HS to MS only after closing HS. Stop starting new requests after 120 seconds. Power, transport, VIN conflicts and invalid replies can end the scan early. [ISO-TP](https://docs.kernel.org/networking/iso15765-2.html) flow control can transmit during a read. No session change, fault clearing or writes are requested.

The [driver](src/wire/address.rs) implements an experimental policy. A fault list without a matching VIN belongs to the bus and address. The module name is a candidate. Zero records means an explicit empty reply for mask AF. Silent, skipped and refused reads have no count. Neither a VIN from another address nor a fault response proves module identity or fitment.

The [reader](src/capture/address.rs) checks the sequence of replies against the plan, opening VIN, negative responses and unanswered windows. A stopped, incomplete or inconsistent log cannot supply the full table. This is a consistency check on a saved response log. It cannot authenticate the file, prove a request was sent or attribute a reply to a particular physical ECU.

The [synthetic 2008 example](tests/fixtures/address.log) has five returned lists, three without a local VIN. A software peer tests both address widths and the earlier plan over a Mac virtual serial port. For the optional comparison set `RR_D4_SESSION` to the [Discovery 4 recording](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json) and run `cargo test --locked --lib address_scan_replays_overlapping_discovery4_read_responses -- --ignored`. Of 12 overlapping pairs, 11 returned lists containing three records in total. The replay uses read responses only. It cannot validate an L322 route, Mongoose firmware or electrical behaviour.

### Media module scan

**2010–12 only, experimental, isolated bench only.** The [fixed table](src/wire/media.rs) covers one audio gateway and ten optional destinations. This operation is separate from the two-bus scans. It opens one 11-bit MS-CAN channel at 125 kbit/s on pins 3/11. Each row has its own exact receive filter. It neither drives a fibre interface nor tests optical continuity.

| Candidate | Request | Reply candidate | Independent 2010 Discovery 4 fault read |
| --- | --- | --- | --- |
| ACM · audio gateway | 727 | 72F | Answered |
| AAM · amplifier | 7A4 | 7AC | Answered |
| APIM · accessory interface | 7D0 | 7D8 | Answered |
| DABM · digital radio | 7D6 | 7DE | Silent |
| DACMC · digital audio C | 7D5 | 7DD | Silent |
| FEM · front entertainment | 784 | 78C | Answered |
| REM · rear entertainment | 771 | 779 | Silent |
| SRM · satellite audio | 782 | 78A | Silent |
| TEL · telephone | 781 | 789 | Answered |
| TVM · television | 707 | 70F | Silent |
| CDP · CD player | 770 | 778 | No sample |

The [JLR SDD 169](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe) monitor dictionary and the L322_201000 filenames agree with all 11 candidates. The dictionary is shared by many vehicles and contains alternative descriptions. [ADR-0039](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0039-the-most-modules-by-their-own-address-the-network-addressed-sub-networks.md) describes the MY10 SUB_MOST rows and the convention of a reply eight above the request. TVM appears twice at the same address and gets one probe. The [route records](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/knowledge/documented/mongoose_jlr_network_addressed_routes.json) give the model years, bus and connector. The [Discovery 4 session](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json) documents fault reads on another programme. It supplies no evidence for local VIN support on the L322. Earlier L322 media routes use a different enhanced 29-bit format. How its network fields combine remains unresolved, including for the 2008 TDV8.

The scan starts with ACM. A missing or refused gateway VIN ends the scan. Each destination, including ACM, must return a matching VIN to `22 F1 90` before the driver asks that destination for faults with `19 02 AF`. A downstream VIN refusal or silence skips the fault request. A mismatched year, engine or VIN stops the scan. Unsupported requests can leave all downstream results unknown even when the equipment is fitted. The reader stops on malformed ISO-TP, invalid or duplicate fault records, inconsistent status masks, unexpected traffic or loss of power indication. The driver checks a 90-second deadline before starting another request. A pending transfer can finish. Check the journal and preserve any partial reply log.

The [scripted adapter](src/wire/tests/media_tests.rs) exercises the on-wire sequence including a virtual Mac serial port. To independently check the table, set `SDD` to the local extraction root and `SCANNER` to jlr-scanner commit `9b99dc348205b899a6d03372714c91000691da0b`. The optional check reads only the XML dictionary, module filenames and two public fixtures.

```sh
python3 tests/verify_media.py \
  "$SDD/CURRENT_PAG_UTILS_RUNTIME/CANLinkMonitorData.xml" \
  "$SDD/CURRENT_JLR_XCL_XML_DATA_XML/Xml/L322_201000" \
  "$SCANNER/fixtures/knowledge/documented/mongoose_jlr_network_addressed_routes.json" \
  "$SCANNER/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json"
```

### Detailed two-bus scan

**Experimental, isolated bench only.** An operator selects this longer operation independently of the quick survey. It uses the same fixed routes and VIN checks above. Only a verified procedure with explicit approval could enable a write. This operation never clears faults, enters a programming session or changes configuration.

1. For each matching module, read the status-filtered fault list. A silent or negative reply to the initial VIN or fault request ends that module’s pass. A malformed list stops the scan. Empty lists may still have indexed records outside mask AF.
2. Read the [snapshot index](docs/snapshots.md) with 19 03. Silence or a negative response with code 11, 12 or 31 skips the stored records and rechecks on that source. Their contents remain unknown. Other refusals of the index stop the scan.
3. Validate every key before reading any listed record. Read at most 32 per module and 64 overall. An index exceeding either limit stops the run before the first record of that group. Request only listed records with 19 04. Read the index and fault list again, including for an empty index. Both must match the opening replies byte for byte.
4. Ask for the six fixed [part identifiers](docs/module-parts.md) in order, even after an unavailable initial index. Only a 7F 22 31 refusal permits the next part read. Silence, malformed data or another refusal stops the run. The part roles remain hypotheses.
5. The driver checks power, cancellation, queued data and time before requests. The scheduling window is 180 seconds, with a 50,000-frame capture ceiling. A transfer in progress and cleanup can finish later. Save partial logs and the adapter journal. Do not treat a completed scan as proof of full equipment coverage.

The `inspection` log header carries the same advisory missing-route and timeout counts as a quick survey. The reader checks one VIN, an opening parking brake or powertrain VIN reply, contiguous sources in route order and each module’s own evidence. A missed window elsewhere cannot supply or invalidate a reply on this source. Only a consistent group with both rechecks and the six part responses (including allowed refusals) gets a single copy of each repeated fault in the fault list. An incomplete session or uncertain cleanup prevents that consolidation. Both original packets remain available.

The [scripted tests](src/wire/tests/inspection_tests.rs) cover the two addressing groups. On macOS, a pair of pseudo-terminals also exercises the native serial driver through 512 adapter commands, ten simulated matching modules, 61 snapshot records and ten VIN refusals. The second rollover falls on the MS-CAN channel close. The [example recording](tests/fixtures/inspection.log) independently demonstrates two consistent groups and an unavailable index. No physical Mongoose or L322 response has been established by these checks.

### Firmware startup

The disconnected board check stops after identification. The detached pin 8 check requires already running firmware. Neither starts firmware.

For approved active sessions, the driver checks the type and both version words. When a matching board reports state 2 and a zero tick, it requests the installed firmware once (0103). The driver waits for acknowledgement, then polls board info (0109) at 100 ms intervals with a five-second deadline. It waits through matching bootloader replies or a running state with a zero tick. A fresh state 1 reply with a nonzero tick is required after the jump before device open (0003). A board already in state 1 skips the jump. The driver rechecks type, versions and state after open. It never writes a firmware image.

A missing reply, conflicting state, changed version, unexpected frame or trailing bytes in the same startup read ends the attempt. There is no automatic retry after a missing response. In cancellable sessions Stop lets the in-flight response finish, prevents the next startup step and preserves cleanup for attempted opens.

| Independent evidence | Limit |
|---|---|
| [Discovery](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-discovery-20260912T2030.trace) reports type 5, state 2, zero tick. The [cold open](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-open-close-20260912T2031.trace) reply arrives 62.854 ms after jump acknowledgement. | Separate sessions. That driver sent open immediately and received board info afterwards. |
| [Already running](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-inspect-20260912T2036.trace) reports status 7 with a specific message, then a zero open tick. | Only that exact message is accepted for status 7. A tick comparison across open cannot establish identity. |
| The [serial bench report](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/evidence/F2_MONGOOSE_FIRMWARE_STATE_2026-09-06.md) observed running firmware by the first check at 241 ms. | The [polling policy](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/adr/ADR-0018-mongoose-firmware-handshake-and-resource-routes.md) is a host timeout. Actual startup time on the target V168 remains unknown. |

The [cold-start tests](src/wire/tests/startup_tests.rs) simulate a USB peer and a serial pseudo-terminal. The [original serial reply](docs/serial-board.md) and B1 USB recording verify identification separately. No test establishes physical compatibility with the owner's adapter or L322.

## Hardware evidence needed

1. Save USB inventory with the target cable absent and present, then its endpoint descriptors. Include the exact label and revision. Redact unrelated devices and serial numbers. SDD V168 alone cannot identify firmware.
2. Provide an authorized capture of successful adapter initialization and a read-only identification session using the same unit, with timing, direction, interface and endpoint numbers retained. Remove personal identifiers before sharing. The binary comparison tool accepts up to 4 MiB from one direction starting at a complete GM II frame boundary. It checks the reference envelope and can list candidate raw CAN RX frames. It cannot certify hardware identity.
3. Validate against an isolated bench and independent CAN monitor before any vehicle traffic. Verify disconnect behavior, power requirements, bus selection, timing and responder identity. For each vehicle variant obtain the correct module part numbers, diagnostic descriptions and known-good read-only traces. Test profiles separately.
4. Keep writes absent until exact procedures, preconditions, abort and recovery paths, feedback and explicit operation-specific confirmations can be verified on appropriate equipment. No simulator value, address or timing is a service specification.

No physical adapter, vehicle, workshop calibration or interactive desktop was tested. The build host reported no devices. No diagnostic packet was sent to a vehicle.

## Local MCP connection

The helper speaks stdio to the client. A media scan uses request type A. Both ends require a tagged media response log starting at ACM and following the fixed MS address order. A detailed scan uses request type I. Both ends restrict this grant to a tagged inspection log on the fixed CAN reply addresses of a single addressing group. Partial captures remain available after separate approval. With `--app` it can send a fixed request kind and four random bytes to `~/.rr-diagnostics/v1.sock`. A measurement request appends seven bytes for the year, engine choice and index key. Both the helper and the app look up the option independently. No transport settings, CAN IDs or diagnostic bytes cross this socket in a request. The app creates that Unix socket only while the listener is enabled. It requires a private directory owned by the current account and takes an exclusive file lock. The code correlates requests within that account. It provides no cryptographic authentication. Trust other processes running under that account. There is no TCP listener.

One socket gets one request, a monotonic local ID and at most one approved result. Ordinary capture requests allow a UTF-8 log up to 8 MiB. Only a [whole recording](#whole-recording-approval) gets a larger allowance. The response carries raw and example flags and a big-endian size. No paths or client-provided text are accepted. A changed revision invalidates approval. The helper checks the connection and expiration before providing a snapshot to each tool. The operator can stop a scan or revoke a grant. When the app observes a disconnection it requests cancellation of the associated survey or measurement. A request in flight can finish.

With `--app --usb`, a separate call to `collect_usb` can enumerate the Mac even when the listener is off. The baseline uses transient nusb device IDs. A match is a DrewTech vendor ID, a local manufacturer or product hint, or a change since the baseline. Two consecutive samples are preferred. A zero-second check or deadline may return a single sample. The 18E1:0104 layout check shares the direct driver's validation function. The metadata tool sends no firmware or ECU commands. No hardware provenance is inferred from this report.

## USBPcap recordings

The [offline importer](docs/usb-traces.md) checks a single USB session, compares board replies and extracts supported CAN or DS2 recordings. Four original public USB files and two generated fixtures exercise the Mac reader in both classic pcap and Wireshark pcapng. A [published serial reply](docs/serial-board.md) also exercises both disconnected identification paths over a virtual Mac serial port. The serial driver and importer reject DS2 responses that begin before matching transmit confirmation, while allowing a split local echo.

## Disconnected board check

The [operator workflow](MCP.md#optional-board-check-with-any-supported-client) is separate from the metadata watch. The helper sends a board request (`W` and the four code bytes) to the app. A request alone starts no adapter action. Only a local operator can select the transport. Review enumerates the candidates again and requires one matching 18E1:0104 device and the reference endpoint layout. The single-use approval is bound to the local request, device ID, USB release, active configuration bytes and any selected serial port. A fresh check occurs before sending and after a successful exchange. These observations cannot authenticate hardware or detect every physical swap.

Direct access requests a USB session, an echo and board information. It attempts USB session close even after an open error. USB serial sends only the board query. The reader checks framing, type, command sequence, status and response size. It rejects unexpected initial replies and buffered trailing data. A successful response may still differ from the reference. The reference requires type 5, state 1 or 2, firmware 1.1.16.0 and bootloader 1.1.8.0. Both version words come from the same existing reply. The [independent version queries](docs/usb-traces.md#independent-comparison) are checked offline only. This check issues no firmware jump, voltage request, channel setup or vehicle command.

The reply uses flag 4 and a fourteen-byte payload. It contains a transport byte (0 direct or 1 serial), two USB release bytes, a result byte, board kind, status, four firmware bytes and four bootloader bytes. Integers use big-endian order on the relay. The final ten bytes must be zero on failure. The app rejects legacy `B` requests and the helper rejects ten-byte replies. Result 0 means a board reply was received. Results 1 through 4 denote a rejected review, transport error, invalid or missing reply, and uncertain cleanup. Both relay endpoints reject a capture in place of a board result and vice versa. A cancelled request can leave an approved operation in flight. Its result stays local if that grant is gone.

The optional test uses the [public B1 Windows USBPcap file](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/windows/20260913T160645-b1-open-close/wire.pcap). Set `RR_B1_PCAP` to a local copy and run `cargo test --locked --lib replay_unmodified_usb_responses -- --ignored`. It verifies the file digest, feeds the original echo and board replies to the driver and checks type 5, status 1, firmware 1.1.16.0 and bootloader 1.1.8.0. The first 14 bytes of both outgoing requests match. This driver sends zeros for the two remaining bytes where the Windows trace has other values. Firmware acceptance of those requests still needs a physical test. The normal suite uses selected fields only, including all 183 interior split points in a 184-byte reply.

The optional interoperability test uses a local copy of Claude Persist 1.4.1 for macOS and JDK 17. After building, set JAVA_HOME and PERSIST_JARS to the JDK home and the app's Contents/app directory respectively. Run `tests/persist.sh`. This uses the published McpConfig, LocalMcp and StdioMcp classes, a temporary settings directory and a synthetic survey. It includes a one-second USB metadata check, rejection before local review when no matching device is present, local decline if a matching device is present, and an independently granted synthetic log. It exercises no signed-in chat, permission dialogs or vehicle commands. The client and JDK are external test dependencies only.


### First-contact verification

The MCP process keeps the numeric USB metadata and enumeration key for one minute after a stable observation. Each board request takes the observation before rechecking the device. It cannot be reused after a refusal or transport error. A watch started before a release or a newer watch cannot publish a stale result. The USB recheck reads descriptors only. The Mac still selects the transport and independently requires approval. An enumeration key cannot authenticate hardware or prove cable compatibility. There is no physical test of disconnection and replacement during the interval between the helper check and the Mac review.

`tests/build_usb_peer.py` builds an isolated test executable under `out/` for the successful approval path. The peer uses the same stdio handler and substitutes inventory and its recheck with synthetic outcomes. It requires a marked temporary home. The application archive contains only the production helper. The packaged helper tests cover rejection without inventory and isolation from capture requests. The peer tests also cover expiry through separate Rust time checks, an interrupted watch, single use, simulated replacement and malformed replies. No test transmits to a vehicle.
