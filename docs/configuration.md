# Review an SDD car configuration summary

Open **Configuration → SDD summary → Open summary…** and select a populated SDD `ccf_summary` XML file from a trusted diagnostic session. No connection or SDD installation is required. The summary describes what the diagnostic session recorded. It cannot restore a module.

1. Check the original VIN, date, session and vehicle outside the app. A recognized L322 VIN yields a model year and a masked identifier. The sidebar profile does not select or authenticate the source vehicle.
2. Expand **Source details**. Check the active source, source types, roles, upload and validity codes against SDD. Review warnings before comparing values. A source may be an ECU, an as-built file or another file.
3. Filter by **Differences** or **Unavailable**. Search by group, scope, parameter name, source or value. A single setting can appear under both filters. A missing mismatch does not prove agreement. An empty value is unknown.
4. Keep the original file. **Clear** discards the local view. Changing year or engine also closes it. Opening a configuration leaves the diagnostic recording separate. [MCP access](../MCP.md#review-a-configuration-summary) requires its own setup and remains independent of the view.

## Compare two session summaries

1. Open the earlier summary first. Choose **Compare…** and select the later XML. The order follows your selection. Check the original session dates independently.
2. Review **Source warnings** and the active source. Both files need one complete, recognized L322 VIN. The app compares all 17 characters locally even when the displayed prefixes match. It checks the source name, type and role and requires validity and upload codes of 1 in both files. A pair with no role in either file carries a warning.
3. Search the comparison by key, setting name, scope, status or value. A key listed in just one file establishes a difference in export coverage. Missing values and changes in data type, raw coverage or scope cannot confirm a change in the car. When raw data matches, a different displayed value is marked **Label changed**. When the file contains only text, the app cannot determine whether a difference comes from localization or a changed setting.
4. **Clear comparison** returns to the first summary. **Clear** closes both. Replacing the first file or clearing a comparison discards any pending result. The app does not open a vehicle connection, write settings or create a recovery image. To let a client inspect differences, use the [separate comparison permission](../MCP.md#compare-two-configuration-summaries).

### Check what was read

SDD 169's current and legacy `CCF_SUMMARY.xslt` distinguish `module` and `file` using the source's `type` attribute. Both summaries must identify the same known active type. A file can be compared with another file, even though neither can verify the current state of a module. A missing or unrecognized type still allows a single summary to open. Check the original session for the source before comparing. The type cannot be inferred from a name such as `IPC_SYSTEM`.

[JLR's 2008 configuration guide](https://www.jlridssddmongoose.com/index.php?attachment_id=99&dispatch=attachments.getfile#page=5) explains that resuming a session may use stored module data. Start a new diagnostic session to check changes. The app compares the two `system/session` labels from the SDD summary template locally when present. Matching labels flag possible reuse. Different labels alone cannot prove a fresh read. The app and helper omit the label values from the comparison.

The comparison follows the `//full_vin` lookup in both current and legacy `CCF_SUMMARY.xslt` files in SDD 169. It aligns rows by parameter name and compares normalized XML values. Source details preserve changes in explicit mismatches and unavailable entries. A missing mismatch does not prove that modules agree. An unchanged count excludes unavailable items. Identical files produce a warning because a duplicate export cannot verify an independent readback.

The tests use two synthetic summaries. A comparison from real, independent sessions on the same L322 remains unverified.

## What the 2008 diesel evidence establishes

In [JLR SDD 169.00.001](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe), the L322 200700 group covers the 2008 profile. Under `COMMON_JLR_MCP_VBF_FLASH/Flash/Vbf`, the headers of `L322_200700_IPC_HI_CCF.vbf` and `L322_200700_IPC_LO_CCF.vbf` identify two instrument cluster variants as possible masters. The header of `L322_200700_PCM_DIESEL_V8_CCF.vbf` describes a diesel engine controller backup. The cluster headers separate 196 configuration bytes and 502 module-code bytes. The engine header describes a combined 698-byte area.

The 201000 group instead names the BCM as master and divides the data differently. Equal lengths do not establish interchangeable layouts. The headers are templates, with no vehicle payload, readable settings or verified diagnostic protocol. They cannot establish which modules or settings a specific L322 has. The app takes roles and values exclusively from the opened session. No field or control for the clock, instrument display or any other feature is inferred from those headers.

[JLR IDS DVD114 V5, Appendix A](https://topix.landrover.jlrext.com/topix/service/procedure/117581/PDF/be19f1d2-4b30-4f0f-800f-aa87d13e9d28/en_GB?page=1&uid=be19f1d2-4b30-4f0f-800f-aa87d13e9d28#page=12) explains why one setting can change several LCS and AZCS entries on the 2005–09 full-size Range Rover. When a matching file has an explicit difference in a parameter whose name or title includes either token, the app adds a warning and keeps all rows. Review the individual setting before drawing conclusions. Dates and checksums can also differ from factory records after normal updates. The document gives 12/24-hour preference as an example of a possible customer override. It supplies no method for adjusting the clock through OBD.

The installer includes `ccf_data.xsd` and `sdd-ccf-data.xslt` under `CURRENT_JLR_MCP_XML_XML/Xml`. The schema describes optional read identifiers and parameter masks. The transform matches group and parameter names across configuration data and summaries. A populated, authorized export and a trace of a known session are still needed to verify any 2008 mapping. [Jaguar X250 read offsets](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/adr/ADR-0028-the-car-configuration-file-read-as-sdd-reads-it.md) do not establish an L322 read.

## Compare raw recordings

1. Open **Configuration → Raw CAN → Open raw CAN…**. This replaces the current recording. An existing raw session also opens this tab automatically. Check the source, observed profile and any warnings. The observed profile comes from repeated fragments and does not change the selected vehicle.
2. Select **Inspect frames** to see the underlying packets. Recordings can contain the full VIN. Keep them private.
3. Choose **Compare recording…** and select a second capture from the same vehicle. Each file can be up to 8 MiB. The comparison lists zero-based byte offsets in the assembled payload. The sequence byte is omitted. Slot numbers start at one. A missing, single or conflicting slot excludes all seven of its bytes from comparison, even when most observations agree.
4. Use **Clear comparison** to discard the result. Changing the selected vehicle or recording also clears it. The second file stays outside the session report and sharing grant. The [MCP tools](../MCP.md#compare-raw-configuration-blocks) use their own inputs.

A change only locates a difference between the two recordings. It cannot identify a setting or a defective module. Never use these blocks as backups or programming data.

### Passive identification on the 2008 3.6 TDV8

On one car, nine separate HS captures contained 60 frames at extended ID 17D1FFF0. Across them, all 28 numbered slots appeared and 20 repeated consistently. The first three slots contained the VIN at zero-based offsets 3–19 after removing the slot numbers. The VIN matched three directed diagnostic responses. A short MS capture at 13DC2080 included slots 24–28 and 1–3. All eight matched HS byte for byte. No single HS clip contained an entire cycle and no MS slot repeated within that short capture.

Five later HS recordings contained 273 frames of the same block, including five complete ordered cycles. Two additional MS recordings gave 32 frames covering 27 unique slots, with only slot 24 missing. The first visit supplied slot 24. Across visits all 196 comparable bytes agreed between HS and MS. This is a comparison over time. The short MS clips still lack an uninterrupted cycle and the data cannot serve as a restore image.

The reader checks each exact source separately. It requires the same first three slots at least twice, another repeated slot and a recognized 2008 3.6 TDV8 profile. It never uses the MS fragments to fill HS gaps. These observations cannot authenticate a vehicle, prove settings or confirm that any particular ECU is responding. They never authorize a diagnostic operation.

**USB devices → Watch HS traffic** requests 20 seconds of HS 29-bit reception between two short 11-bit windows. At the observed rate of one slot every 250 ms, a cycle takes about seven seconds. Missed frames or changed conditions may prevent identification. Check the repeat counts in **Configuration → Raw CAN**. Keep the unredacted recording private.

### What two 2010 recordings show

The [TERRANZ logger](https://github.com/TERRANZ/l322FBHMonitor/tree/61aebe29bad2ae7d113c274dc76019fa5395c731) recorded a 2010 L322 on a 125 kbit/s bus. [Jaguar CCF research](https://github.com/5555l/ccf_parser/blob/479ac82672cf85291834cc1586331590fcc2cdba/README.md) suggested looking for numbered fragments at numeric ID `401` in hex. The Jaguar companion ID is different. The observations below come from the L322 files.

| Recording | Sequence gaps | 401 frames | 400 frames | Slots repeated without conflict |
| --- | ---: | ---: | ---: | --- |
| [17:27](https://raw.githubusercontent.com/TERRANZ/l322FBHMonitor/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_172701.csv) | 9 | 407 | 422 | 28 of 28 and 36 of 36 |
| [19:50](https://raw.githubusercontent.com/TERRANZ/l322FBHMonitor/61aebe29bad2ae7d113c274dc76019fa5395c731/tools/captures/can_20261225_195036.csv) | 45 | 402 | 427 | 28 of 28 and 35 of 36 |

Each eight-byte frame contains a possible slot number followed by seven bytes. All 196 comparable bytes at 401 match, including a recognizable L322 VIN at offsets 3–19. At 400 the second recording contains two versions of slot 2. The remaining 245 bytes match. Neither recording contains a complete ordered run for either ID. The lengths resemble two areas in the 201000 BCM template, but the recordings establish neither ownership nor the meaning of individual bytes. There is no equivalent 2008 TDV8 observation.

The reader checks 401 for a repeated, recognized VIN across the first three slots and at least one more repeated slot. Only for a 2010 profile does it show 400 as a possible companion, requiring all 36 slots, at least one stable repeat and overlapping observation times on the same source bus with the same ID format. It withholds candidates on damaged or truncated inputs, invalid slot numbers, wrong lengths or non-increasing timestamps on that source. It limits analysis to 32 potential sources. A comparison requires one 401 source in each recording, matching full observed identifiers and source keys. Logger CSV padding leaves ID width unknown. The reader keeps logger epochs separate. A complete ordered cycle only counts a run from slot 1 to the last slot in the observed stream. Missing traffic and changes between frames remain unknown.

To reproduce the recording check, set `RR_2010_EARLY` and `RR_2010_CSV` to the respective local files. Run `cargo test --locked --test reader broadcast_public_2010_pair -- --ignored`. CI uses synthetic fragments and never needs these private recordings.

## XML reader evidence and limits

Both `CURRENT_JLR_MCP_XML_XML/Xml` and `LEGACY_JLR_MCP_XML_XML/Xml` contain byte-identical copies of the following files in that installer.

| Reference | What the reader uses |
| --- | --- |
| `CCF_SUMMARY_TEMPLATE.xml` | Root, session, source table, parameter table and validity sections. The empty template has no settings. |
| `CCF_SUMMARY.xslt` | Active source, VIN, source types, roles, status codes, validity messages, group and parameter titles, scope and active values. |
| `CCF_PARAMETER_MISMATCH.xslt` | Explicit differences, unavailable sources and display of numeric, raw and text values. |

An explicit mismatch identifies a source with a different value. In the absence of that mismatch, upload code 2 marks the whole source unavailable. Upload 0 alone leaves its state unknown. The reader also shows explicit per-parameter unavailability. Conflicting active sources, unknown sources, duplicated keys and contradictory row entries stop import. The app neither fetches referenced stylesheets nor executes XML instructions.

Supported input is one regular file of up to 8 MiB, UTF-8 or UTF-16 with a byte order mark for UTF-16. The reader limits the XML to 300,000 nodes, 16 sources, 4,096 settings and 32 warnings from the source checks. The model-specific advisory can add one further warning. Names and attributes are limited to 128 UTF-8 bytes, text fields to 512 and combined values to 1,024. DTDs, namespaced elements, HTML, VBF headers, as-built ZIPs and encrypted definition files are unsupported.

The [fixture](../tests/fixtures/ccf.xml) uses invented values for testing the reader, Swift interface and MCP. No original session from a physical L322 has been verified. A populated summary and the matching SDD view would allow comparison of all sources, status codes and settings. A separate verified procedure, full restorable backups, safe recovery and explicit operator approval would be required for changes. This feature has no vehicle write path.
