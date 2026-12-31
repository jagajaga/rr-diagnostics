# RR Diagnostics for Range Rover L322

Native SwiftUI diagnostics for Apple Silicon with a Rust capture reader, experimental MongoosePro JLR driver and MCP server. GPL-3.0-only. **Systems** opens ready to connect to a 2008 3.6 TDV8. Select another model year and engine in the sidebar.

**USB serial identification, firmware startup and a pin 8 setup acknowledgement were reported on one [physical Mongoose](docs/serial-board.md). A separate serial capture on one 2008 TDV8 received diagnostic replies on both CAN networks.** See the [limits of that capture](TECHNICAL.md#field-observations). A native command-line reader using the same Rust engine reached the engine, gearbox and ABS on that vehicle. Other hardware and software combinations remain experimental. The app contains no simulated modules, generated telemetry or ECU write controls. The screenshots use external, synthetic test recordings.

[Download the Apple Silicon build](https://github.com/jagajaga/rr-diagnostics/releases/latest) · [Connect an AI client](MCP.md) · [System coverage and sources](COVERAGE.md) · [2008 TDV8 research guide](docs/2008-tdv8.md)

The [2008 TDV8 network report](reports/2008%20TDV8%20network%20diagnostics.md) compares inspection photos, CAN fault definitions and clock wiring. An MCP client can [ask for a single module read](MCP.md#request-one-module) after you save a scan. The Mac selects the module and checks its VIN before reading parts or fault snapshots.

![RR Diagnostics showing a synthetic capture](docs/session.png)

## Connect a 2008 3.6 TDV8

Open **Systems** with the car parked, plug the Mongoose into the Mac, then connect it to the diagnostic socket. Use ignition position II with the engine off. Close other diagnostic tools. Keep Systems in front until identification starts. macOS may ask to allow the accessory.

**Automatic** is on by default for this profile. It checks the cable, waits for power, listens for the VIN, then attempts a [read-only fault scan](TECHNICAL.md#automatic-connection) across both CAN networks. This may wake controllers. You can stop the scan. A missing reply means the system is unknown. The Rust scan reached 15 of 20 addresses on one parked vehicle. The full sequence in this version of the signed app still needs an independent vehicle retest.

Recordings stay under ~/Library/Application Support/RRDiagnostics/Recordings. Open **Session → Saved scans** to find them. Each folder may contain CAN.log, Responses.log and Journal.txt. These files can include the VIN and are readable by your Mac account. Use Archives for an encrypted copy. A saved log stays on disk until you remove it.

For manual testing, turn Automatic off. The app remembers that choice. Other profiles and test equipment use the existing manual tools.

## Install

On Apple Silicon with macOS 14 or newer, [download the latest release](https://github.com/jagajaga/rr-diagnostics/releases/latest/download/RRDiagnostics-arm64.zip), expand the ZIP and drag RRDiagnostics.app into Applications. Launch it there before setting up the AI client. Versions up to 0.3.71 require this one-time manual upgrade. Run the client setup again if it was pointing to a copy in Downloads or AppTranslocation.

Choose **RR Diagnostics → Check for Updates…** to install a newer [signed release](docs/updates.md) from the app. **Automatically Check for Updates** enables daily checks. You decide when to install. Finish active operations, end shared AI requests and save any unsaved recording first.

AI setup is optional. For a separate disconnected adapter check, use the [MCP guide](MCP.md#check-the-open-app-before-inserting-the-cable).

## Investigate a silent controller

**Session → Record dashboard** starts a [three-minute MS-CAN recording](TECHNICAL.md#dashboard-recording) for a parked 2008 3.6 TDV8. Close other diagnostic tools first. The app checks for minute changes automatically, even with no marks. To study pages too, use **Mark display change** each time the trip page visibly changes. Aim for at least three changes at irregular intervals, waiting for the button to become available between marks. Let the recording finish. Look for **Dashboard timing** in Session. The app saves the raw file locally. Its timing comparison cannot set the clock or change the display. This longer workflow still requires a vehicle trial.

**USB devices → Watch HS traffic** requests listen mode over USB serial. The app shows 12 two-second windows and compares IDs with the first window of each CAN format. On the 2008 3.6 TDV8 it also checks for [repeated VIN fragments](docs/configuration.md#passive-identification-on-the-2008-36-tdv8). Check **Configuration → Raw CAN** for the suggested profile and slot counts. Save the raw recording before another check. This tool sends no diagnostic requests. Electrical silence and reception on real hardware remain unverified. A change in the IDs alone cannot identify an ECU or prove ignition state.

In **USB devices**, choose **Check OBD protocol** to record emissions replies and adapter confirmations, including a silent window. Save this as raw CAN. For a 2008 3.6 TDV8, **Read HS software IDs** checks the cluster VIN and then requests software numbers on the engine, gearbox and ABS routes. Save that session as diagnostic responses. These [two experimental bench checks](TECHNICAL.md#investigating-a-silent-controller) use USB serial. A missing reply leaves fault status unknown.

## Keep a private copy before changes

Open **Archives** to [save an encrypted copy](docs/archives.md) of the open recording, the original SDD summary XML or both. Pairing checks the full VIN. Unlock the archive to verify it and extract the original files into a new folder. The app cannot restore a vehicle from these files.

## Add the local JLR library

In **Code index**, choose **Import installer** and select your authorized copy of [SDD_169.00.001_FULL.exe](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe) from [JLR](https://topix.jaguar.jlrext.com/topix/ui/mylinks). The app checks the full file hash without launching the installer. It saves a private English index at `~/Library/Application Support/RRDiagnostics/SDD169.json`. To remove it, turn off library sharing in connected clients, quit the app and clients, and delete that file.

Search by module, code or prefix. The 2008 3.6 TDV8 selection returns 2,337 candidate records before checking equipment. Expand possible causes where available. Always verify the module, fault suffix and actual build. The separate chart links at the bottom of the index include related models. No SDD group is available for 2002–03. Check midyear applicability for 2004 and the two candidate groups for 2006. See the [coverage audit](reports/L322%20diagnostic%20evidence%20and%20gaps.md) and [legacy networks and SDD tables](reports/L322%20legacy%20networks%20and%20SDD%20tables.md).

### Find workshop checks

For an existing SDD installation, choose **Code index → Fault codes → Update library** and select the original installer again. The new **Workshop** tab searches English fault help by symptom words, module or code. You can use it without a recording. **Data logger only** narrows the search to checks that mention a logger. No command or signal availability is inferred.

Some engine-specific definitions link to a general fault-type page. The sheet marks these pages **No engine qualifier on this page**. The fault still has to match the selected engine, module, code and suffix. [See the selection checks](TECHNICAL.md#linked-workshop-checks). Updating the library also makes these pages available to clients with library access after restart.

From a recorded fault, open **Workshop checks…** in the matching SDD card. Automatic links require the module's own VIN and fault reply and an exact code including the suffix. When the evidence is insufficient, use the manual index and verify the vehicle and controller independently.

Check the group, engine, module, suffix and full sequence, including warnings. The [linked DTC help screens](TECHNICAL.md#linked-workshop-checks) are reference material. Always verify applicability and safety requirements in the complete workshop manual. The app does not perform the listed actions.

**Library sharing includes these references.** If an AI client already has access to the SDD index, it can read the updated library when it restarts. Remove that grant before importing if the client should not receive this text. See [MCP access](MCP.md#workshop-lookup).

### Find a test reference

For older imports missing a tab, select **Code index → Fault codes → Update library** and choose the same installer. Older imports remain readable. Choose **Test references** to search by code or module. A fault lookup from a recording carries the query across tabs. Confirm the selected vehicle profile separately. A full suffix narrows the results. Searching the base code also shows other subtypes.

Each result retains the reporting module, symptom path, reference ID and conditions. Expand **SDD conditions** for the source terms. Check the symptom against the vehicle. Different symptoms can lead to one test. Missing English links and unresolved conditions remain visible. The app has no instructions or vehicle controls for these references.

### Find a service reference

Choose **Code index → Services**. Search by title, procedure ID, condition, symptom or fault code. Expand a result to see the SDD rules that mention it. A five-digit ID selects one procedure within each matching year group. With an older library, use **Code index → Fault codes → Update library…** and select the original installer again. Review [library sharing](MCP.md#check-service-conditions) before updating. Restart the MCP client after the import.

The MY07 group covering 2008 lists 55 references. Searching for “automatic adjustment inoperative” finds suspension diagnostic references through a linked symptom. An engine conflict means that the selected profile contradicts a rule. Even with an engine match, the car’s equipment, current faults and SDD session state remain unverified. Separate rules can target opposite session states. These links help locate relevant checks and cannot run a service.

### Explore measurements

In **Code index → Measurements**, select **L322 only** for fields explicitly qualified for your selected model group and engine family. The 2008 3.6 TDV8 has 52 such candidates, including 15 specific to V8 diesel. Leaving the filter off includes 6,374 broader references. A table match cannot establish that an ECU supports a particular request.

For a recording, choose a source in **Session**, then **SDD fields** in **Signal explorer**. Review the matching identifier, source, byte layout and module. Select a field to plot the recorded samples and export their timestamps, raw counts and calculated values to CSV. Uncertain conversions have no calculated value. Check the [interpretation limits](TECHNICAL.md#recorded-measurements) before drawing conclusions.

### Record a manufacturer measurement

**Isolated bench only. Live module measurements remain unverified.** After importing SDD 169, select the exact profile, open **Telemetry → SDD** and choose a module and measurement. Use **Add reading** for up to five more identifiers on that module. Review the transport, address, VIN requirement, read order and named fields. Confirm only on an isolated test bus. The driver checks the target's VIN before the selected data request. Stop takes effect between requests.

For the 2008 3.6 TDV8 the menu offers 30 candidate readings across 11 module addresses. These cover 45 fields, including independent mass airflow readings for the two banks. For a bank comparison select PCM 0504 and add 0505. This schedules 15 alternating pairs of individual reads. Each reply has its own timestamp. A change in engine conditions between replies can affect the comparison. The [eligibility and timing rules](TECHNICAL.md#manufacturer-monitor) explain why some library entries are absent. The app cannot determine from the catalogue whether a module accepts a live request.

Three choices for this profile carry the **raw count** label. They preserve the transfer-case controller’s clutch and control motor angle fields and the parking-brake module’s motor current field. The [SDD conversion tables](TECHNICAL.md#unscaled-monitor-readings) leave the physical values uncertain. A change across the sign boundary can look like a spike in the graph. Do not interpret it as movement or use it for calibration.

In **Telemetry**, use **Together** to see related channels against elapsed time. Each plot has its own value scale. **Export all** saves one CSV in response order with the original device times. **Single** shows one channel in detail.

Save the response log and report. Reopen a complete log through **Session → Open responses** with the same library to recover its channels. Inspect partial results in **Code index → Measurements**. An [MCP request](MCP.md#request-a-manufacturer-measurement) needs separate approval to record and to share.

## Check 29-bit emissions responses

**USB devices → Read 29-bit emissions** asks for advertised signals on an isolated bench. The [fixed read plan](docs/obd29.md) preserves up to eight 29-bit sources. It checks three ranges of support masks, reads up to 12 advertised parameters once and rechecks each mask. The scan distinguishes gauge and absolute rail pressure. Both 29-bit current-data reads [check MAP and MAF scales per responder](docs/obd29.md#pressure-and-airflow). This is separate from the 11-bit monitor and the manufacturer survey. A [29-bit MCP request](docs/obd29-mcp.md) requires local approval to read and then to share.

**Telemetry → OBD 29-bit** [records repeated readings](docs/obd29.md#record-repeated-readings) on an isolated bench. Review the fixed request before running it. Compare signals over time, export CSV and save the original responses. [MCP recording](MCP.md#request-29-bit-obd-telemetry) has its own approval. Software tests use synthetic responses. The address width and supported signals on the target 2008 TDV8 remain unverified.

**USB devices → Read 29-bit OBD readiness** checks the [lamp request, monitor completion and counters](docs/obd29.md#read-emissions-readiness) for each responding address on an isolated bench. It preserves any reported distance and run time since codes were cleared. No clearing or drive instructions are involved.

**USB devices → Read 29-bit OBD faults** runs a [separate emissions fault read](docs/fault29.md) on an isolated bench. Review stored, pending and permanent counts by reply address in **Fault codes**. Unavailable categories stay separate from explicit zeroes.

## Check ride height and factory records

In **Configuration → Ride height** enter paired workshop measurements and ECU indications for a 2006–09 L322. [Compare the two sides](docs/ride-height.md) and save a report. GAP retired this calculation in favour of guided calibration. RR Diagnostics cannot adjust a sensor.

In **Configuration → Factory files** enter a VIN or exact software number, or select a number from the open session. Choose the original SDD 169 installer. The [local lookup](docs/factory-packages.md) checks as-built and software package names independently. It cannot determine which file to install, change settings or detect a tune.

See the [2008 TDV8 technical report](reports/L322%20live%20controls%20and%20verification.md) for what would verify these functions on the vehicle.

## Identify emissions software

For extended CAN use **USB devices → Read 29-bit calibration IDs** on an isolated bench. This [Mode 09 read](TECHNICAL.md#29-bit-emissions-software) checks the source list and support masks again after reading calibration identifiers and verification numbers. Each [MCP request](docs/cal29-mcp.md) is approved separately. No VIN or software write is requested.

On an isolated bench, **USB devices → Read OBD calibration IDs** asks which information each source supports. Review the request before starting it. **Session** and **Report** show the calibration identifiers (CALIDs) and verification numbers (CVNs) by response address. The app reads the identifiers again to check that they stayed the same. You can reopen a saved log with **Session → Open responses**. An [MCP request](MCP.md#request-obd-calibration-identifiers) needs separate approval to read and to share.

Compare values with a trusted reference for the same ECU and vehicle. These numbers alone cannot tell you whether the car was tuned. This read leaves settings unchanged. The [driver](TECHNICAL.md#obd-calibration-identifiers) has been checked with software peers only.

## Review saved engine conditions

Open an OBD Mode 02 response recording in **Session → Open responses**. In **Fault codes**, select **OBD freeze frames** if the recording also contains a fault list. **Systems** groups the saved readings by response source. The report keeps them separate from live values and UDS snapshots. You can try the [synthetic recording](tests/fixtures/obd-freeze.log) without a vehicle or an SDD import.

On an isolated test bench, open **USB devices** and choose **Read OBD freeze frame** for 11-bit CAN or **Read 29-bit freeze frame** for extended CAN. Each checks what the responders support and reads frame 00. The app rechecks the trigger code before linking it to the saved readings. An [AI client can request this read](MCP.md#request-an-obd-freeze-frame). Starting the read and sharing its result require separate approvals. The [driver](TECHNICAL.md#obd-freeze-frames) has been tested with software peers only.

## Diagnostic screens

- **Systems** shows recorded sources and their replies. Search [ECU part numbers](docs/module-parts.md) and inspect packets, measurements and faults. Expand an identifier to see raw bytes. For one recognized VIN, review candidate routes without matching UDS replies separately. A list of addresses cannot establish fitted equipment.
- **Fault codes** filters records by source, code or system. Review the timestamp, subtype and UDS status flags supported by that reply. [Stored snapshots](docs/snapshots.md) show captured fault conditions separately from live readings. For a saved fault, [Extended records](docs/snapshots.md#extended-fault-records) can show possible occurrence and cycle counts with the raw bytes. These interpretations need ECU validation. For an isolated bench, review one fault or choose **Systems → Faults & snapshots** to collect a module’s indexed records. Check the counts and rechecks before comparing readings. A matching VIN and unambiguous year allow automatic cross-references for a candidate module. **Code index** and **Test references** provide manual lookup.
- **Telemetry** groups OBD and manufacturer measurements by source and signal. Each plot shows up to 3,000 recent points in capture order. Export a full channel with timestamps to CSV. Inspect the matching SDD fields in **Code index**.
- **Configuration** opens a saved [SDD configuration summary](docs/configuration.md) and compares the active settings with other sources. Filter differences and unavailable values separately. Choose **Compare…** to [compare two sessions for the same VIN and source](docs/configuration.md#compare-two-session-summaries). The app keeps this file local unless you explicitly share it. **Raw CAN** [compares repeated fragments](docs/configuration.md#compare-raw-recordings) from two recordings. Two 2010 files support this observation. Individual settings and applicability to the 2008 diesel remain unverified.
- **Report** saves the selected profile, recorded VINs, results by source, fault statuses, signal ranges and available adapter journal. Keep the original log too. Check for private information before sharing.

## Investigate a capture

1. Open a diagnostic response log or unfiltered classic CAN capture in **Session**. **Open responses** supports ISO-TP, KWP and [classical DS2 frames or serial JSONL](TECHNICAL.md#legacy-ds2-framing). For raw traffic use candump or CSV with the header `epoch,seq,ms,id,dlc,data`. The app builds its source list from the file.
2. Select any source. **Signal explorer** shows timestamps, bytes and available interpretations. Unknown payloads remain accessible.
3. To test a field, enter an optional hex prefix, zero-based starting bit, width from 1 to 32, signedness, byte order, scale and offset. Start counts from the beginning of the payload including the prefix. Big endian counts from the most significant bit and little endian from the least. The plot displays up to 3,000 recent points. CSV exports the full selected series.
4. **AI connection** sets up Claude-Persist for macOS, Codex, Cursor, Claude Desktop or VS Code. [First USB check](MCP.md#first-cable-check-with-claude-persist-for-macos) covers the plug-in watch and [one approval for disconnected adapter setup](MCP.md#one-approval-for-a-disconnected-adapter). Codex and the other clients also offer **Copy USB request** when USB identification is selected. **Ask in app** lets you review a request and share an unsaved recording. Choose [**Remember**](MCP.md#remember-local-requests) once to launch at login and receive new requests on every launch. Approvals expire when you quit. Other clients can use the manual configuration. Share only logs you intend the client to read. See [the tool reference](MCP.md).

![Signal explorer showing synthetic responses](docs/explorer.png)

## Reference and hardware

- **Code index** searches by prefix. Coverage depends on the selected engine. Chart identifiers do not establish fault definitions or ECU availability.
- **USB devices** lists connected USB products. Scan before and after attaching the cable, enter its VID:PID and read endpoint descriptors. Save output separately after each step. Inventory can include other devices. Review files for personal data before sharing. Binary comparison takes one endpoint's concatenated payload bytes, never a complete USB PCAP.

See [technical notes and evidence](TECHNICAL.md) for VIN coverage, file formats, protocol assumptions, sources and validation gaps.

## Request a DS2 fault read through MCP

In **AI connection**, review a [heater, parking aid or body request](MCP.md#request-a-ds2-fault-read) on a verified, isolated bench. For 2007–09, select the matching year and engine and open the independent reference for that controller. The heater read covers the 3.6 TDV8 only. Check the code, identification reply, address, permitted reads and transport before starting. **Stop after request** lets the current exchange finish and prevents the remaining reads.

Review the new recording before choosing whether to share it. This shares its VIN label and controller identification. The original reference stays local under this request. A stopped read or a failed adapter close cannot fulfill the request. These checks have passed against software peers only.

## Auxiliary heater

For the **2008 3.6 TDV8**, search **Code index** for Webasto, FBH or AHCM. The private library has 45 local heater codes and 27 conditional test references. Open an independently recorded [DS2 heater exchange](docs/ahcm.md) as responses. The reader keeps candidate records separate from standard fault counts. The [guarded bench read](docs/ahcm.md#guarded-bench-read) requires an independent recording and explicit confirmation. It has only been tested on a software peer. No unlock, reset or activation is available.

For a **2010 CAN recording**, open raw CAN and use **View channels** on a matched heater exchange. The [TERRANZ comparison](docs/ahcm.md#compare-the-2010-recordings) shows why the app reports raw numbers and two conflicting status interpretations. No flame verdict is available.

## Cluster and I-bus

For a recording of a diagnostic tool, open **Session → Open raw CAN…** and review [recorded exchanges](docs/recorded-exchanges.md). Pair requests with replies, compare an immediate readback and check the timing against a marker or possible clock change. This cannot identify a clock command on its own.

For a message that may only appear when a setting changes, open a raw recording and choose **Signal explorer → Compare events…**. [Check time or driver display labels](docs/display-events.md) against visible events and a control interval. This searches the open recording only.

The [2008 instrument pack report](reports/2008%20L322%20instrument%20pack%20protocols.md) distinguishes enabling the factory Time field from adjusting the hands and showing temporary diagnostic text. All three OBD operations remain unverified.

The [OBD-only clock investigation](reports/L322%20clock%20through%20OBD%20alone.md) covers the 2008 TDV8. Raw recordings are checked for calendar values that advance with elapsed time. Two 2010 recordings contain such values. Their source and a clock-setting procedure remain unverified.

**Session → Open raw CAN** shows possible time jumps when the same source tracks elapsed time before and after the change. Inspect the frames and compare the marker time to an independent observation. The report and MCP include the before and after values. For the small display between the gauges, [compare_display](MCP.md#compare-labels-on-the-driver-display) checks whether different labels seen on the screen also appear as text in a saved recording. Both checks are read-only.

The [follow-up report](reports/L322%20gateway%20and%20clock%20evidence.md) compares the clock and driver display evidence. If you have imported SDD, search **Code index** by module or local hexadecimal prefix. Case is ignored. Always confirm the module because different modules can use the same local number.

For the **2008 3.6 TDV8**, the [wiring and service evidence](reports/L322%20I%20bus%20through%20OBD.md) shows the cluster mediating diagnostics to an internal I-bus device. **USB devices → Check pin 8 setup** requests adapter settings with the vehicle end disconnected. Save the output. Acknowledgement cannot verify the electrical route.

**Read body faults (DS2)** covers one 2007–09 body, lighting, climate, rain sensor or steering lock candidate at a time. Open a [labelled recording](docs/body-ds2.md) in **Session** to inspect raw bytes, local codes and optional exact SDD matches. An isolated bench read needs a matching independent reference and confirmation. Only software peers have been tested. The HVAC mask misses some SDD codes.

**Read parking aid (DS2)** is an isolated bench experiment for 2007–09. It requires a matching [independent reference](TECHNICAL.md#parking-aid-reference) and explicit confirmation. No parking-aid address is assumed. The software peer exercises the read sequence. The actual Mongoose and vehicle have yet to be tested.

**Session → Open responses** also accepts [I-bus recordings and paired pin 8 CSV](TECHNICAL.md#i-bus-recordings). Review the latest observations in Systems and individual packets in Signal explorer. Obtaining internal I-bus traffic requires a separate observer. No raw forwarding, clock setting or cluster display changes are available.

## Review USB recordings

Use **USB devices → Open USBPcap…** for [existing Mongoose captures](docs/usb-traces.md) in `.pcap` or `.pcapng` format. Check the recorded board and firmware, extract received CAN frames or review an eligible DS2 fault read for private reference export. This works offline and leaves the active session untouched. Original USB files can contain unrelated private traffic. Keep them out of AI chats.

## Experimental adapter tests

For manual bench tests, turn off **Automatic** in Systems and open **USB devices**. Check the ID and descriptors before proceeding. SDD V168 does not identify a USB revision. Only a single matching 18E1:0104 device can run these tests. Each operation requires confirmation. Close other diagnostic software first.

1. With the vehicle disconnected, choose **Read board identity** over **USB serial** if a matching macOS callout is listed, or **Direct USB** for the raw nusb path. The separate **USB self-check** is direct only. Save each output. A successful handshake establishes only USB communication. For a separate, local test, keep the vehicle end disconnected and choose **Check firmware startup**. Review the transport before confirming. The test stops at a running firmware reply. [Expected results and limits](docs/serial-board.md#check-firmware-startup).
2. For qualified bench testing, use an independently monitored, isolated bus. HS uses 500 kbit/s on pins 6/14 and MS uses 125 kbit/s on 3/11. The app checks board type 5, firmware 1.1.16.0 and bootloader 1.1.8.0. **Record CAN traffic** requests listen mode for four seconds on the selected bus and width. Electrical silence is unverified. **Discover UDS responders** sends VIN requests to a limited list of candidate addresses. Only a recognized L322 VIN matching the address format permits a fault request to that responder. Review every destination before confirming.
3. **Systems → Find VIN…** opens **USB devices → Identify vehicle by VIN**. Review the [ten candidate addresses](TECHNICAL.md#vin-search) before confirming. The search stops at the first positive reply. A clean L322 match selects a candidate year and engine. Compare the VIN to the vehicle before any further test. The search does not read faults. Opening [the synthetic example](tests/fixtures/identify.log) from disk leaves your selected profile unchanged.
4. **Scan both CAN buses** checks 20 candidate routes for 2007–09 or 16 for 2010–12. Select the matching year and engine first. Review the [address table and limitations](TECHNICAL.md#two-bus-survey). This checks HS first, then MS. The current request and two recent results appear during the scan. Each fault request requires a matching VIN at that address. The 2008 TDV8 quick scan continues VIN discovery even when the first two addresses are silent or busy. **Stop after request** preserves partial results. The model-year table excludes legacy and optical modules.
5. **Detailed two-bus scan** adds [indexed snapshots and part numbers](TECHNICAL.md#detailed-two-bus-scan) for modules that return a matching VIN and a valid fault list. Review the expanded request list before approval. In **Systems**, select each source to see which replies agreed and where data was missing. [AI clients](MCP.md#review-a-detailed-scan) can request this scan for local review. Open [a synthetic detailed scan](tests/fixtures/inspection.log) to check the results without USB.
6. **Scan media modules** is a separate [2010–12 bench test](TECHNICAL.md#media-module-scan). It checks the audio gateway first, then up to ten optional addresses on MS-CAN. Each fault read requires that module’s matching VIN. A missing reply leaves fitment and condition unknown. The optical ring and earlier 29-bit media addresses remain unverified. Open [the synthetic recording](tests/fixtures/media.log) in **Session → Open responses** to review a refusal, an empty reply and a fault.
7. **Read OBD identity** requests supported PIDs and VIN over 11-bit CAN. For extended CAN, **Read 29-bit OBD VIN** [checks the VIN twice](TECHNICAL.md#29-bit-obd-vin) and rechecks the list of responders before selecting a candidate year and engine. Confirm the VIN against the vehicle. [Sharing the full VIN with an MCP client](MCP.md#request-a-29-bit-obd-vin) requires separate approval. **Scan OBD responses** requests ECU names, stored, pending and permanent emissions codes, and single readings of coolant temperature, engine speed and vehicle speed. These operations transmit functional requests and enable automatic flow control. See [the exact requests and limits](TECHNICAL.md#bounded-can-sessions).
8. In **Telemetry**, choose a USB transport and **Review recording** for the [bounded OBD monitor](TECHNICAL.md#obd-monitor). After confirmation, the 11-bit recorder uses up to 37 requests including support and scale checks. It polls advertised readings for RPM, coolant, speed, engine load, manifold pressure, intake air temperature and airflow. A stop keeps partial packets. Pressure and airflow stay provisional until the recording passes its checks. [Request a fresh recording through MCP](MCP.md#request-obd-telemetry) without an SDD library. Review the per-address response counts before sharing.
9. **Save output** preserves adapter status, [connector indications](TECHNICAL.md#connector-power-indication) and request results. A low or off-scale connector reading stops the operation. Verify bench power independently. If any frames were received, choose **View and save capture** and **Save log**. Incomplete sessions may contain partial data. Check the output first. Save before quitting. An operator can also approve an unsaved snapshot through AI connection.

**Systems → Scan by address…** opens a separately approved [bench scan](TECHNICAL.md#scan-faults-by-address) for 2007–12. On the 2008 3.6 TDV8, if both opening addresses are busy or silent, the cluster and suspension routes must return the same matching VIN. Once the opening checks establish a matching VIN, the app can ask for faults at addresses that stay silent on VIN or reject the VIN read with code 11 or 31. **Systems** lists the VIN reply and fault reply separately. An empty list, a skipped request, silence and a refusal each have different meanings. [MCP access](MCP.md#scan-faults-by-address) requires separate approval to share the result.

To inspect the expected display without a cable, open [the synthetic two-bus recording](tests/survey.log) in **Session → Open responses**. Each source shows available evidence, including the last valid UDS fault reply and last negative reply. A candidate module name is an address hint. Confirm identity independently.

If an operation stops on an [unexpected reply or incomplete cleanup](TECHNICAL.md#command-numbers-and-reply-boundaries), keep the journal with the original capture. Check the adapter and isolated bench before retrying. No reply is an unknown result. A zero count applies only to the responding address and service. These tests do not establish ECU compatibility or vehicle health.

### Record both CAN buses

On a qualified, independently monitored **isolated bench**, choose **USB devices → Record both CAN buses**. Select 15, 60 or 180 seconds, review the warning, confirm and choose a private local folder. Wait for the channel setup to finish before using **Mark event**. The app attempts simultaneous listen-only capture at both identifier widths. No physical adapter test has established concurrent reception or electrical silence.

For a guided collection, use **AI connection → Ask in app → Allow until quit → Copy recording request** with a configured client. The Mac asks for approval to record and then to share. The [client can compare observations across file boundaries](MCP.md#request-a-dual-can-recording). Folder paths and the existing session stay private.

Use **Stop** to end early. Keep session.txt and every clip. Use **Open clip** or **Session → Open raw CAN** to inspect one clip. Each marker compares stable bits in the preceding and following second. A difference is a lead to test independently. See [capture formats and timing](TECHNICAL.md#simultaneous-can-recordings).

## Build and verification

On an Apple Silicon Mac with Xcode, a recent stable Rust toolchain supporting edition 2024, and Cargo on PATH, from the repository root run

```sh
./build.sh
cargo test --locked --test reader
cargo test --locked --lib mongoose::
cargo test --locked --lib sdd::
cargo test --locked --lib wire::tests
./check-ui.sh
./verify.sh
/usr/bin/python3 tests/mcp.py
./bench/test.sh
```

The build produces out/RRDiagnostics.app and out/RRDiagnostics-arm64.zip. Cargo.lock pins dependencies. The generator links the debug library for metadata and the app links the release library. The UI test exercises Swift and Rust together in AppKit hosting views at 960 and 1380 points. The package check extracts the ZIP, verifies its signature and architecture and runs the packaged executable offscreen with an empty session and external test logs. Rendered PNGs remain in out. These checks do not automate clicking on a logged-in desktop.

The separate bench exercise builds a reference **GM II** driver for arm64 and runs its Python pseudo-terminal tests. It is never linked into RR Diagnostics. Keep real equipment unplugged for this test. The vendor-specific C implementation and harness are Apache-2.0, with their own LICENSE and NOTICE. Changes to the reference port lock are documented in TECHNICAL.md.

## Automatic releases

[Release runs](https://github.com/jagajaga/rr-diagnostics/actions/workflows/release.yml) start on pushes to main. A dedicated Apple Silicon runner builds and checks the package, exercises the MCP protocol, verifies the archive and publishes the ZIP and SHA-256 checksum. A superseded build is skipped. Release versions are 0.3 followed by the workflow run number. Failed runs never promote a draft.

The runner uses a dedicated non-admin account, a 4 GiB RSS budget and a pre-job guard installed outside the checkout. The release workflow never accepts pull requests. Maintain the guard separately when changing repository, branch or workflow names. Keep the runner restricted to trusted release code.

Each run reports wall time and sampled peak memory for the build and checks. The time from GitHub creating the push workflow to publishing the release includes queueing, signing, Apple notarization and uploading. It excludes the user's download. Compare successful first attempts on the same runner. The individual check times overlap.

The serial tests use independent virtual port pairs with the original response windows. Each AppKit width runs in a fresh process. Four separate packaged processes can verify different fixtures together. The build waits for every check before requesting a signature. The CI version is compiled into both ends of the MCP connection via `RR_RELEASE_VERSION` so Cargo can reuse one package identity between releases.
