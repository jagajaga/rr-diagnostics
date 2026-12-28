# Technical scope and evidence

## Design

[IDS/SDD training](https://www.jlridssddmongoose.com/index.php?attachment_id=28&dispatch=attachments.getfile) describes a vehicle communications interface, J2534 pass-through, diagnostic sessions, vehicle identity, DTC collection, symptoms and guided applications. [Working with SDD](https://www.jlridssddmongoose.com/index.php?attachment_id=48&dispatch=attachments.getfile) covers the session workflow. A J2534 API contract does not define the USB wire protocol or the OEM data behind applications. Clearing memory can destroy evidence used by a guided diagnostic session. Preserve a baseline first.

RR Diagnostics keeps the SwiftUI session in Mac/Session.swift. UniFFI exports Rust records and a mutex-protected simulator object. The imported-data parser has no reference to simulator actions. USB inventory and descriptor inspection read metadata. The separate USB view can run a confirmed operation, including fixed OBD requests. MCP has no adapter operation. There is no SDD application runtime, guided diagnosis, programming, security access, CCF writer or verified OEM command database.

## Vehicle selection

[Rimmer Bros catalogue, vehicle identification](https://rimmerbros.com/images/PDFs/Range_Rover_L322_Catalogue_2018.pdf#page=6) gives two position maps. SALLMA uses engine character 8. SALM with body character 1 uses engine character 7. Both use character 10 for year. The parser checks known patterns and consistency with the profile list, not the VIN check digit or actual build record. It rejects unfamiliar variations. DPF indicates the positive factory code 7 or J only. Selecting a profile manually cannot determine the DPF.

| Model year | Available simulation profiles |
| --- | --- |
| 2002–05 | 3.0 Td6, BMW 4.4 V8 |
| 2006 | 3.0 Td6, AJ 4.4 V8, supercharged 4.2 V8 |
| 2007–09 | 3.6 TDV8, AJ 4.4 V8, supercharged 4.2 V8 |
| 2010 | 3.6 TDV8, 5.0 V8 naturally aspirated and supercharged |
| 2011–12 | 4.4 TDV8, 5.0 V8 naturally aspirated and supercharged |

These are broad model-year groups. Equipment, markets and production change points vary. [Blackbox's L322 matrix](https://www.blackbox-solutions.com/site/support/download?id=84) separates DS2, KW2K, MOST and CAN systems and lists diesel V8 management and ride level on 500 kbit/s CAN and gateway on 125 kbit/s CAN. See also [2005–09](https://www.blackbox-solutions.com/site/product?sku=SM131) and [2010–12](https://www.blackbox-solutions.com/site/product?sku=SM136) coverage. None supplies a universal addressing table. Simulator bus labels are illustrative. DS2 and MOST are unsupported. No ECU address is inferred from a module name.

## Index provenance

- data/tdv8.txt contains 475 unique code identifiers from the [L320 3.6 TDV8 ECM index](https://workshop-manuals.com/landrover/range_rover_sport_l320_2007_2013/general_information/oem_general_information/general_information_diagnostic_trouble_code_dtc_index_tdv8_3/diagnostic_trouble_code_dtc_index_tdv8_3_6l_diesel_dtc_engin/engine_control_module_ecm_3_6l_tdv8/). This is a related engine reference only. Short summaries cover selected groups. The rest are identifiers. The [L322 owner discussion](https://www.fullfatrr.com/forum/post511591.html) is anecdotal evidence for P132B and supplies no ECU protocol.
- The five suspension identifiers appear in [LTB00269 issue 4, indexed under LM 4.4](https://charm.li/Land%20Rover/2008/Range%20Rover%20%28LM%29%20V8-4.4L/Repair%20and%20Diagnosis/Technical%20Service%20Bulletins/All%20Technical%20Service%20Bulletins/Suspension%20-%20Suspension%20%20Lamp%20ON%2FDTC%27s%20Set/). A bulletin mention does not establish applicability to a particular diesel or a diagnosis.
- data/lm.txt stores chart identifiers by LM petrol year and engine with a link to the corresponding Operation CHARM index. tools/index.py reproduces the extraction. Pages for 2006 lacked direct entries. Subtype separators are normalized. No repair instructions, ECU images or OEM software are bundled. Counts include base codes and variants. There is no complete L322 database.

## Private fault library

The [research report](reports/L322%20diagnostic%20evidence%20and%20gaps.md) records the source, size, hash and independent counts for the [JLR installer](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe). The reader is specific to those bytes. It checks SHA-256, reads the 87-byte InstallShield descriptors for English help entries 11646 through 17816 in data1.hdr and inflates the selected English help, snapshot and converter blocks from data2.cab. Compare the [unshield format implementation](https://github.com/twogood/unshield/blob/96680ed2147ae9c8366ba659838980cee64ec0d0/lib/file.c). No SDD executable runs. No firmware, guided routines, protected files or OEM text ship with this project.

The importer requires the L322 model, year group and either no engine condition or a matching TYPE. It formats decimal fault types as two hex digits. It follows help-screen links only with one matching selection for that group and engine condition. The 11,524 definitions include 5,187 with possible causes. Unqualified records may still require different equipment. MY04_5 is used for 2005 only because the year selector cannot express a midyear change. These group mappings are candidates.

A private test on Apple Silicon used the genuine installer and compared the counts with separately extracted XML. To repeat with an authorized copy, set SDD_FILE to its path and run `cargo test --locked --release --lib sdd::tests::genuine -- --ignored`. Set SDD_INDEX only to a new private output path if a test export is needed. The app writes a mode 0600 cache and checks its deterministic SHA-256 on reopening. Do not publish this cache. With RR_SDD_TEST_INDEX set to its path, tests/mcp.py and check-ui.sh exercise local results. Rendered screenshots may contain restricted data.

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

Recognized candidates include OBD VIN, ECU name and UDS F190, OBD PIDs 00/05/0B/0C/0D/10/42, count-prefixed OBD stored/pending/permanent DTCs, KWP 58 count and three-byte records, UDS 59 02 status mask and four-byte records, and negative responses. SAE-style decoding assumes a compatible DTC format. Status bytes appear in brackets. No request matching, format negotiation or VIN authenticity checks occur. Unknown records, partial messages and disconnected streams cannot prove an ECU is healthy.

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

For direct USB the active layout must expose bulk OUT 01 and IN 82 on the same interface plus interrupt IN 83. The application uses nusb and does not detach a kernel driver. macOS may refuse a claim. Board identification sends echo and board-info requests. The CAN operations require a type 5 board reporting firmware 1.1.16.0. In bootloader state the app requests a jump to installed firmware. It opens the device, rereads identity and checks for a nonzero connector power indication. This is not a voltage safety assessment. HS uses 500 kbit/s on pins 6 and 14. MS uses 125 kbit/s on pins 3 and 11. All operations are operator initiated. No imported bytes can be transmitted.

| Operation | Requested traffic | Capture |
| --- | --- | --- |
| Record CAN traffic | Channel 0501 or 1501, listen flag and wildcard pass filter. Electrical silence unverified. | Four seconds, up to 50,000 nonempty classic data frames of the selected width |
| Discover UDS responders | Fixed physical addresses, 22 F1 90 and conditional 19 02 AF with host ISO-TP flow control | VIN candidate and status-filtered fault records on the chosen bus |
| Read OBD identity | Channel 0601, ISO 15765, 7DF with 01 00 and 09 02 | 7E8, flow control on 7E0 |
| Scan OBD responses | Same channel and destination, 09 0A, 03, 07, 0A, 01 05, 01 0C, 01 0D | 7E8 and 7E9, flow control on 7E0 and 7E1 |

The raw CAN implementation draws on a [bench MS trace](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/evidence/mongoose-probe-2026-09-06/listen_ms.txt), [CAN protocol audit](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/F2_CAN_PROTOCOL_AUDIT.md), [filter evidence](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/docs/adr/ADR-0043-one-pass-filter-on-every-can-channel-before-it-listens.md) and [cross-model VIN search order](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/knowledge/documented/car_number_addresses.json). For 29-bit normal fixed addressing the selected targets are 2A and 10 on HS and 52, 80 and D8 on MS, tester F1. For 11-bit identifiers the request addresses are 7B4, 756, 726 and 7E0 on HS and 726 on MS, replies at request plus eight. See [ISO-TP framing](https://docs.kernel.org/networking/iso15765-2.html). Each address must independently return a recognized VIN before a fault request. Different VINs or incompatible year and width stop discovery. The fault mask AF comes from a [Discovery 4 capture](https://github.com/Oleg-mk/jlr-scanner/blob/9b99dc348205b899a6d03372714c91000691da0b/fixtures/captured/l319_my10_fault_code_pass_and_clear_2026-12-03.json). This sequence has no L322 hardware validation. No clear operation is implemented. Modules that cannot answer VIN, use another protocol or have other addresses remain outside this scan.

See the [H3 read log](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/linux-script-h3-20260919T081902Z-per-id-fix.txt) for the name and fault requests. The validation report covers the three live PIDs in a separate raw CAN test. The combined sequence here has only run against software. Request transmission requires a matching 0106 indication. Queue acceptance alone is insufficient. The journal counts a decoded matching service and PID in the 1.3 second window as an answer. Delayed or unrelated replies can still be misattributed. No physical ECU identity follows from a CAN ID. The app checks connector power between requests, attempts to remove installed filters and close the channel and device on error, and preserves partial results. A failed cleanup leaves state uncertain. Stop testing and isolate the adapter.

The CAN log uses device timestamps in microseconds and omits USB metadata, sent requests and adapter indications. Preserve the separate output alongside the log. Device timer rollover, unsupported responses and incomplete multi-frame records limit interpretation. The log does not attest to its source. Both CAN routes require physical validation. K-line electrical initialization and manufacturer service procedures are unavailable.

## Hardware evidence needed

1. Save USB inventory with the target cable absent and present, then its endpoint descriptors. Include the exact label and revision. Redact unrelated devices and serial numbers. SDD V168 alone cannot identify firmware.
2. Provide an authorized capture of successful adapter initialization and a read-only identification session using the same unit, with timing, direction, interface and endpoint numbers retained. Remove personal identifiers before sharing. The binary comparison tool accepts up to 4 MiB from one direction starting at a complete GM II frame boundary. It checks the reference envelope and can list candidate raw CAN RX frames. It cannot certify hardware identity.
3. Validate against an isolated bench and independent CAN monitor before any vehicle traffic. Verify disconnect behavior, power requirements, bus selection, timing and responder identity. For each vehicle variant obtain the correct module part numbers, diagnostic descriptions and known-good read-only traces. Test profiles separately.
4. Keep writes absent until exact procedures, preconditions, abort and recovery paths, feedback and explicit operation-specific confirmations can be verified on appropriate equipment. No simulator value, address or timing is a service specification.

No physical adapter, vehicle, workshop calibration or interactive desktop was tested. The build host reported no devices. No diagnostic packet was sent to a vehicle.
