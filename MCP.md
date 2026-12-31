# Connecting an AI client

The native automatic scan works without an MCP client or USB discovery grant. For analysis after that scan, use **Ask in app** and request the current session. Review the capture before sharing. The AI client cannot turn on automatic scanning, supply a VIN to it or issue arbitrary commands. Finish pending requests before returning to Systems.

## First cable check with Claude-Persist for macOS

1. Move RRDiagnostics.app to Applications and open **AI connection → Claude-Persist**. Keep **Ask in app** selected. Turn on **Allow USB identification on request**. Close Claude Code before changing its settings.
2. Choose **Set up Claude-Persist** and review the permission. This registers `rr-diagnostics-persist` under `mcpServers` in `~/.claude.json`. Claude Code can also use this server. Existing `rr-diagnostics` entries are separate.
3. In **Session requests**, choose **Remember** for automatic startup or **Allow until quit** for one session. Choose **Copy USB request** and paste it into a trusted chat in Claude-Persist on this Mac. Allow Mac access for this request. The desktop client uses `mcp_tools` to discover the server and `mcp_call` to run [`check_connection`](#check-the-open-app-before-inserting-the-cable) before `collect_usb`. Keep both ends unplugged during this first check. Keep the Mac app open. The [desktop documentation](https://github.com/jagajaga/claude-persist-apps/tree/18e9ce198dd43057f8bab59797d0806aa3b58fce#your-mac-for-your-chats) specifies server 1.0.196 or newer for Mac access.
4. Wait for the chat to confirm that the Mac has saved its starting USB list. Then **plug only the USB end into the Mac**. Leave the vehicle end disconnected. Approve a macOS accessory prompt if shown. No Terminal commands or manual log transfer are needed. An unknown device that was already present can be missed. Repeat with it unplugged at the start.

### Record 29-bit CAN activity

For a parked vehicle connected to the reference USB serial adapter, choose **Copy CAN request**. Save any unsaved log and close other diagnostic tools. Compare the code and select **Listen and share counts**. The app starts the adapter’s installed firmware if needed, requests listen-only mode and records two seconds on HS followed by two seconds on MS. This sends no diagnostic query. Electrical silence has not been measured. The raw recording stays in **Session** until saved or discarded.

1. Require a ready `check_connection` with USB permission, then call `collect_usb` with `wait_seconds` set to 3. Require a stable reference layout, revision 0110 and one matching callout.
2. Within 60 seconds, call `request_session` with `action` set to `listen_29`. Show the returned code. Wait for the matching ready state after local approval.
3. Read `coverage.app_session.reception`. Both `hs` and `ms` have `frames` and `distinct_ids`. No raw frames or VINs cross this grant. Do not call `diagnose_session` for it. A zero count cannot establish absence of faults.
4. Release the session. A new request needs a fresh USB observation and approval.

### Remember local requests

Select **AI connection → Session requests → Remember** once. RR Diagnostics starts listening immediately and registers the app with [macOS Login Items](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp). If macOS asks for approval, choose **Open Login Items…** and allow RR Diagnostics. On each launch the app accepts new local requests. The configured MCP helper can reconnect on its next call. Quitting the app stops listening until the next launch.

* **Off** stops the listener, revokes the active session and cancels automatic listening. It is the default.
* **Allow until quit** keeps the listener available for this run and cancels automatic listening on later launches.
* Both choices remove a login item added by **Remember**. An existing login item that you added yourself is left alone. If you disable startup in System Settings, the app respects that choice. Opening the app manually still restores the listener until you change **Remember**.

The preference applies to local requests from clients running under your Mac account. It never restores an approval, recording or open cable session. Each check or share needs its own review. USB identification and file access configured separately in a helper remain in its client settings. Change them in **Connect an AI client**. Claude-Persist controls its own **Let chats use this Mac** setting and must be running for remote chat access. Restart it after updating if the helper version is stale.

### Prepare a USB watch

The copied request handles these two calls. The client should keep the same helper running throughout.

1. With both ends unplugged, require `check_connection` to return `ready` and `usb_identification` to be true. Call `collect_usb` with `{"arm":true,"wait_seconds":90}`. The Mac saves the initial USB list in memory and rejects preparation if a possible adapter is already present. The response omits device details.
2. Wait for `state` to be `armed` and a `watch_id` to be present. Only now tell the operator to insert the USB end. Immediately call `collect_usb` with `{"watch_id":"<returned ID>","wait_seconds":90}`. This compares against the saved list even if insertion happened between the two calls. Keep the cable connected and the vehicle end disconnected.
3. Both calls share **one 90-second window** from the initial inventory. Each ID works once. A new watch, release, invalid ID or helper restart discards the prepared state. If interrupted or expired, disconnect the USB end before preparing another watch. A prepared list alone can never authorize a board request.

Clients that pass only `wait_seconds` start a separate watch from the time of that call. An unfamiliar device already connected at that point can be missed.

The helper returns numeric USB details of a possible adapter or one new USB device. It omits names, serial numbers and port paths. It can report an unrelated device if that is what changed. Multiple candidates produce an ambiguous result. Only 18E1:0104 is opened to inspect the active configuration. Even a matching endpoint layout leaves firmware, pins and vehicle support unverified. No interfaces are claimed, no serial port is opened and no vendor or CAN commands are sent. The metadata check ends there.

If `metadata.status` is `different_layout`, stop at identification. Read `metadata.layout_issue` alongside `metadata.configuration` and `metadata.endpoints`. The latter includes alternate settings, transfer attributes, intervals and both the decoded and raw maximum packet fields. An unknown link speed appears as `null`. These details help compare a new revision without sending a board query. More than 64 endpoints produces `too_many_endpoints` and no review.

A single snapshot or a watch that expires on first detection cannot establish stability. If the status is `unstable_observation`, disconnect and prepare a fresh watch. Board advice requires two successive samples matching the device ID, vendor, product, release and candidate classification. During board review the Mac compares the USB connection, release and active configuration with the watch. This comparison stays local. The native app independently checks the selected device and configuration again after opening the serial callout or claiming USB interfaces.

### Check the open app before inserting the cable

With RR Diagnostics open and **Remember** or **Allow until quit** enabled, call `check_connection` with `{}` through the configured helper. The **Test server** button verifies a fresh copy of the bundled helper. This check also tests whether the helper your chat actually uses can reach the app. It sends a five-byte local query to the private relay. It neither enumerates USB devices nor opens a review, and returns no capture or hardware details.

| Status | What to do |
| --- | --- |
| `ready` | Compare `app_version` and `helper_version` with the installed release. Require `usb_identification` to be true for a cable watch. If false, enable **Allow USB identification on request**, apply setup and restart your client. |
| `disabled` | Select **Ask in app** and apply setup. |
| `unavailable` | Check that the app is running on the same account with **Remember** or **Allow until quit** enabled. |
| `busy` | Check `coverage.app_session`. Leave other requests alone. A closed request no longer blocks connection checks. Its final status remains available until release or a fresh request. |
| `unconfirmed` | No valid version reply. Look for an older app, an unresponsive window or another pending review. |
| `version_mismatch` or missing tool | Quit and reopen RR Diagnostics and your AI client. Confirm they use the same installed copy and check again. |

[Claude-Persist keeps a running helper](https://github.com/jagajaga/claude-persist-apps/blob/18e9ce198dd43057f8bab59797d0806aa3b58fce/desktop/src/main/kotlin/me/jagajaga/persist/desktop/hands/LocalMcp.kt#L83-L153) while its configuration is unchanged. Replacing the app bundle at the same path can leave a previous helper running. Restart before watching for USB insertion. Keep the same helper running from discovery through board review. A successful version check cannot establish device compatibility or grant access. The reported `vehicle_verified` is always false.

### One approval for a disconnected adapter

After client setup, choose **Remember** or **Allow until quit**. Close other diagnostic tools. **Copy USB request** now selects the guided route when a single matching Mac serial port is available. If absent, the copied prompt can ask for the separate identification-only check below.

1. Require a matching, ready app and helper with USB identification enabled. Use the [USB watch](#prepare-a-usb-watch). If a known 18E1:0104 is already on USB with the vehicle end disconnected, a single `collect_usb` with `{"wait_seconds":3}` can sample it again. Require `stable_samples: true`, `metadata.status: reference_layout_only` and `metadata.one_matching_serial_port: true`.
2. Within 60 seconds ask for `request_session` with `{"action":"adapter_check"}` once. Show the code. Match it in **AI connection**. Verify that the vehicle end is physically unplugged before pressing **Vehicle unplugged · Run and share**. The app selects USB serial automatically. This one approval authorizes the [fixed setup checks](docs/serial-board.md#one-guided-check) and sharing the limited result. It cannot authorize a recording or ECU access.
3. Wait for the same action and code in `coverage.app_session` with state `ready`. Read only `app_session.board`. Report the result and any failed stage. Release this request with `request_session` action `release`. Stop on refusal, expiry or error. Do not retry or fall back to another transport. A successful result is `setup_acknowledged`. The app has no independent evidence of routing, reception, electrical silence or vehicle compatibility.
4. `coverage.request_access` lists the helper's supported actions by scope. Configuration flags describe startup options. They do not prove a running connection or authorize a request. Fresh recordings and scans have separate operator approvals and bench restrictions. The helper accepts no raw commands or ECU writes.

### Optional board check with any supported client

After updating the app, quit and reopen RR Diagnostics and your AI client so the app and MCP helper use the same board format. The app rejects the older request before approval. A rejected or expired request needs a new USB watch. Keep the same cable connected throughout. If the Mac reports a changed connection, decline the request, release the session and start a fresh watch. Reconnecting even the same cable can change its USB identity.

In **AI connection**, select your client, **Ask in app** and **Allow USB identification on request**. Apply the setup, restart the client and turn on **Remember** or **Allow until quit**. **Copy USB request** supplies a prompt for the selected client. Keep the vehicle end disconnected throughout. Close other diagnostic tools. Disconnecting the vehicle is a physical check the operator must make.

1. After `collect_usb` reports a single 18E1:0104 with `metadata.status` equal to `reference_layout_only`, the same helper can ask for `request_session` with `{"action":"board"}` once within **60 seconds**. The helper rechecks device identity, revision and USB metadata before forwarding the request. A new watch, release, failed check or board request invalidates the previous observation. A late watch cannot restore a released observation. Compare the eight-character code in the chat and **AI connection**. Decline any unexpected request.
2. Select **USB serial** if one matching macOS callout is available, or **Direct USB**. Choose **Review board check…**. The app independently checks the device and descriptors. The request panel shows either a specific problem or the code, transport, USB revision and sharing details. Check the code again. **Cancel** discards the review. **Read and share** authorizes one attempt with that transport and shares the board result. Approval expires after one minute. Keep the adapter connected until the check finishes.
3. Only read `coverage.app_session.board` when the action is `board`, the code matches and the state is `ready`. The client receives the USB ID, device release, transport and result category. Only a successful reply includes board kind, status, `firmware`, `bootloader` and `reference_match`. No serial number, port path, raw board memory or vehicle log is included. Other data sources configured independently, such as a private SDD library, retain their own grants.
4. Stop after the result. A reference match means board type 5, status 1 or 2, firmware 1.1.16.0 and bootloader 1.1.8.0. The helper always reports `vehicle_verified: false`. Revoke in the app or call `request_session` with action `release`. A timeout, mismatch or transport error needs investigation. If cleanup is uncertain, unplug the adapter. Even a matching reply leaves CAN wiring, electrical behavior and vehicle compatibility unknown. The [reference and replay test](TECHNICAL.md#disconnected-board-check) explain the limits.

USB access is optional and persists in the client settings. It works while RR Diagnostics is closed. To disable it, run setup again with USB identification unchecked or use **Remove**. Stop existing Mac access and restart the client. The in-app listener switch controls session requests only.

[Claude-Persist's local client](https://github.com/jagajaga/claude-persist-apps/blob/18e9ce198dd43057f8bab59797d0806aa3b58fce/desktop/src/main/kotlin/me/jagajaga/persist/desktop/hands/LocalMcp.kt) reuses the same server process across chats. Authorize only trusted chats. A shared snapshot is scoped to the process. Other chats with access to that process may read it. Large tool results can be shortened by the client. Use paged tools for details.

## Share a diagnostic session

1. In **AI connection** select Claude-Persist, Codex, Cursor, Claude Desktop or VS Code, choose **Ask in app**, then **Set up**. Confirm and restart the client after configuration changes. Existing file-only setups need this step to enable app requests.
2. Open a recording in **Session**. In **AI connection**, turn on **Remember** or **Allow until quit**. Ask the client to call `request_session` with `{"action":"current"}`. For Claude-Persist, **Copy chat request** supplies this prompt. No need to save an unsaved log.
3. Match the eight-character code in the chat and app. Reject unsolicited requests. Inspect the capture before choosing **Share snapshot**. The full log may contain VINs and private data. The client can send tool results to an AI provider.
4. Wait for `coverage.app_session.state` to become `ready` with the same code. Use `diagnose_session` and the detail tools below. The synthetic flag reflects the app's example marker. A file without that marker may still contain simulated data.
5. Choose **Revoke**, turn off the listener or call `request_session` with action `release`. A request expires after five minutes. Sharing expires after 15 minutes. Replacing or discarding a capture closes its grant. Revocation prevents new reads through that helper. It cannot retract data already delivered or stop an in-flight response.

With `--app`, use `request_session` with `{"action":"identify"}` for a [VIN-only search](TECHNICAL.md#vin-search) on isolated test buses. Compare the code, review all destinations on the Mac and approve the search. The new recording includes the VIN. A second approval lets the requesting client read that result. A failed, cancelled or incomplete identification closes the request without sharing the recording. A previous capture cannot satisfy it. When the matching request reaches `ready`, check `diagnose_session.vin_search` for the step, reply source, candidate profile and reason. Compare the VIN to the vehicle and release the grant. Zero fault records are expected because this search never requests fault codes.

A `survey` request asks the operator to review the experimental two-bus test on an isolated bench. The operator chooses model, engine and transport in the app and confirms the displayed addresses. This can wake devices. Review any new recording in **Session** before separately approving sharing. A cancelled test can have partial results. A failed scan with no data never supplies the older log. The helper accepts no bus selection, address, path or diagnostic bytes from the requesting client.

**File on launch** reads an operator-selected file on every client launch. This persists the file path in the client settings. **No session** leaves only analysis of supplied inputs and any separately enabled library. Apply changes and restart to update existing setups.

## Request a 29-bit OBD VIN

Use this separate Mode 09 read on an independently monitored, isolated bench. The first adapter check still requires the vehicle end disconnected. Only the [USB serial board check](docs/serial-board.md) has been verified on one physical adapter. Vehicle access remains unverified.

1. With **Ask in app** and **Remember** or **Allow until quit** enabled, call `request_session` with `{"action":"vin29"}`. Compare the eight-character code, select the transport on the Mac and approve **Read 29-bit OBD VIN**. The client cannot specify a VIN, address, diagnostic command or transport.
2. The app sends `09 00` to `18DB33F1` on HS-CAN, accepting up to eight sources. Exactly one must advertise VIN support. It requests `09 02` twice, requiring a matching recognized L322 VIN from that source, then repeats `09 00` to check all original masks. This permits four functional broadcasts and up to two physical ISO-TP flow controls. There is no fault read or write.
3. **Sharing exposes the full VIN** in the approved response log. Compare it with the vehicle before separately approving sharing. A cancelled or incomplete read, an ambiguous source, changed VIN or failed support recheck cannot satisfy this request.
4. Wait for the matching code and action with `coverage.app_session.state` equal to `ready`. Call `diagnose_session`. Check `scan_outcome.operation` for `vin29` and `vin_search` for the source, candidate profile and reason. The `step` field is null because this read has no UDS search position. A reply address alone cannot establish module identity. Release access with `request_session` and `{"action":"release"}` when done.

The local relay uses byte `O` and a four-byte review code. The app and helper each check the complete tagged recording, capped at 4,096 bytes with flags 0 or 2 (synthetic). The `identify` and `cal29` approvals are separate and cannot authorize this read. The [synthetic example](tests/fixtures/vin29.log) exercises a 2008 3.6 TDV8 candidate. Replaying a recording cannot prove its origin or freshness.

## Request one module

Use a saved 2007–12 response scan containing one recognized VIN and the chosen module’s own VIN reply. Open the scan in **Session** and select the matching profile. Use **Ask in app** with **Remember** or **Allow until quit**. The first adapter check still requires a disconnected vehicle end. These module operations require an isolated bench and separate read and sharing approvals.

| Arguments to `request_session` | Fixed read after the module returns the same VIN |
| --- | --- |
| `{"action":"parts"}` | [Six part identifiers](docs/module-parts.md) in order. A refusal with NRC 31 leaves that value unknown. |
| `{"action":"archive"}` | [Fault list and indexed snapshots](docs/snapshots.md) including both list and index rechecks. |

1. Display the request code. The operator chooses the module and transport on the Mac and reviews the actual addresses and requests. The client cannot send a source, VIN, command or file. The saved reference is never granted by either action.
2. After an approved read, inspect the new log and approve **Share snapshot** separately. Logs include the VIN. A stopped read, uncertain cleanup, changed VIN, unexpected address or incomplete reply sequence cannot satisfy the request. Older clients need a restart after updating.
3. Wait for the matching code and action in `coverage.app_session` to become `ready`. Read `diagnose_session` and page through `module_evidence` with the returned source. Release with `{"action":"release"}`. Use `current` to share a saved log separately.

### Compare network faults

On approved CAN response logs, `diagnose_session` and `analyze_capture` include `shared_network_faults` when two or more response sources report exactly the same U-code and suffix in UDS 59 02 replies. Each source retains its status byte, availability mask and receipt time. Up to 12 groups, eight sources per group and the first and last occurrence per source are shown. Check `omitted` and `incomplete_or_damaged` before comparing. The diagnostic address does not establish which bus failed or when a fault occurred. U-codes can refer to software or supply voltage.

## Request a DS2 fault read

These are isolated bench operations for 2007–09 L322 profiles. The [pin 8 route and adapter](TECHNICAL.md#pin-8-and-the-cluster) still need physical verification. For a first USB connection keep the vehicle end disconnected and use the board check above. Use `current` to discuss an existing recording without requesting a new read.

| Arguments to `request_session` | Required local reference | Fields in `diagnose_session` |
| --- | --- | --- |
| `{"action":"heater"}` | [AHCM or FBH](docs/ahcm.md#guarded-bench-read), 3.6 TDV8 only | `heater_ds2_label`, `heater_fault_candidates` |
| `{"action":"parking"}` | [PAM](TECHNICAL.md#parking-aid-reference) | `parking_aid_candidates` |
| `{"action":"body"}` | One [BPM, HVAC, LCM, RAIN or SCLM](docs/body-ds2.md) | `body_memory`, `body_memory_limits` |

1. On the Mac select the matching year and engine. In **Session → Open responses**, open an independent reference JSONL from the same controller with a successful identification and fault read. Keep the original trace and a trusted tool report. Never substitute a test file or relabel a recording.
2. With **Ask in app** and the listener enabled, request one action from the table. The client cannot send a file, path, address, command, module, transport or approval. Compare the code in **AI connection**. Verify the reference, identity, transport and permitted reads before approving. The controller may wake. The Mac checks identity before asking for faults.
3. Inspect the new log and decide separately whether to **Share snapshot**. It includes the VIN label and identification reply. The Mac checks the read against the approved reference. Both relay endpoints require a complete matching DS2 recording of at most 65,536 bytes. A raw, synthetic, reference or incomplete log cannot satisfy the request. The client does not receive the reference file through this grant. File labels and flags cannot establish authenticity.
4. Wait for the matching action, code and `ready` state in `coverage.app_session`. Use `diagnose_session` and `inspect_packets`. These local codes and flags are provisional and separate from the standard fault count. Keep the vehicle and controller identity unverified until independently confirmed. Revoke in the app or call `request_session` with `{"action":"release"}`.

## Request 29-bit emissions faults

Use `request_session` with `{"action":"fault29"}` for the [isolated bench fault read](docs/fault29-mcp.md). Review `fault29.sources`, `fault29.codes` and `fault29.refusals` separately. The live-value request below gives no permission to read fault memory.

## Request 29-bit emissions

Use `request_session` with `{"action":"obd29"}` on an isolated test bus. The Mac presents a fixed plan of up to 23 requests, rechecks support and any [pressure and airflow scales](docs/obd29-mcp.md#pressure-and-airflow-scales), then separately asks whether to share the result. See the [request and result checks](docs/obd29-mcp.md). For repeated readings use [29-bit OBD telemetry](#request-29-bit-obd-telemetry).

## Request 29-bit readiness

On an isolated test bus, call `request_session` with `{"action":"readiness29"}`. Compare the displayed code on the Mac and select the transport there. The operator approves the read and then separately decides whether to share the result. Wait for the matching code and action with `coverage.app_session.state` set to `ready`. Call `diagnose_session`, then release access with `request_session` and `{"action":"release"}`.

The fixed Mode 01 plan checks support through range 40 where advertised. It reads supported PIDs 01, 30, 31, 41, 4D and 4E and checks the masks again in reverse order. At most 12 requests go to 18DB33F1. The client cannot supply an address, PID, command, file or approval. No VIN, fault memory or clear request is sent.

Read `readiness29.sources` one address at a time. Review each row's `notes` before using its values.

- `mil` is the reported warning lamp request. `dtc_count` is the reported count from PID 01. The list of actual codes requires a separate [fault read](#request-29-bit-emissions-faults). In the [synthetic example](tests/fixtures/readiness29.log), hs0 18DAF110 reports two codes and hs0 18DAF118 reports zero. The top-level `fault_count` remains zero because this operation collects no individual codes.
- `since_clear` and `this_cycle` describe separate monitoring periods. `family` describes the monitor layout. A completed monitor alone cannot establish a pass or identify the engine.
- `warm_ups`, `distance_km` and `clear_minutes` refer to the period since codes were cleared. `mil_minutes` is reported engine run time with the lamp commanded on. A null value means unknown. Keep the sources separate and retain the original log.

The [relay](src/bridge.rs) uses lowercase `q` followed by the four-byte review code. Uppercase `Q` belongs to module archives. Both endpoints require a complete tagged response log of 1–16,384 UTF-8 bytes with flags 0 or 2 (synthetic). Raw CAN, changed support masks, partial logs and other fresh grants cannot satisfy this request. A separately approved current response log, `--capture` or `analyze_capture` can expose the same evidence from a complete recording. A recording alone cannot establish origin, freshness or hardware compatibility.

## Request 29-bit OBD telemetry

On an isolated test bus, enable **Ask in app** and the listener. Call `request_session` with `{"action":"telemetry29"}`. Compare the review code on the Mac and select the transport there. Only the operator can approve the fixed plan. No SDD library is required. The helper accepts no PID, address, duration, transport or approval arguments.

The Mac checks the Mode 01 support masks through range 40 where advertised. It reserves two of the 36 polling requests for each relevant scale PID (4F or 50), one before sampling and one after. It polls the remaining data in complete rounds and rechecks the support masks in reverse order. With both scales and two data PIDs there are 16 rounds. Stop or an incomplete reply sequence prevents sharing under this request. Review **Telemetry** before separately approving **Share snapshot**. Wait for the matching code and action with `coverage.app_session.state` set to `ready`. Call `diagnose_session`, then `request_session` with `{"action":"release"}` when done.

Use `diagnose_session.telemetry29` for the validated recording.

- `sources` maps response addresses to their rechecked PID 00 masks. `support_masks` includes the other advertised ranges by source.
- [`scales`](docs/obd29-mcp.md#pressure-and-airflow-scales) shows the basis for MAP and MAF by source and data PID. The sample values already include any ECU scale override.
- `samples` contains sequential readings with source, receipt time in seconds, signal and value. `series` groups the same points by reply address and signal in `[time_seconds, value]` pairs.
- In the [synthetic recording](tests/fixtures/telemetry29.log), `series["hs0 18DAF110"]["RPM"]` starts with `[4.2, 1800]`. The preceding MAP sample arrived at 2.8 seconds. This source uses the default pressure scale. Keep timestamps and sources separate. A reply address alone cannot identify an ECU.

The [relay](src/bridge.rs) uses request byte `X` followed by the four-byte review code. Both endpoints check the complete log and accept 1–16,384 UTF-8 bytes with flags 0 or 2 (synthetic). A grant for `obd29` or `telemetry` cannot be used for this recording. Offline `analyze_capture`, `--capture` and a separately approved current response log expose the same field only when the [recording checks](src/wire/obd29.rs) pass. A raw log cannot qualify. The software tests cannot verify physical compatibility with a given V168 adapter or L322.

## Request OBD telemetry

Choose **Ask in app** and turn on the listener. On an isolated bench, call `request_session` with `{"action":"telemetry"}`. No SDD library is needed. Match the code on the Mac, select the transport and choose **Review recording…**. Only the operator can start recording. The [Mode 01 monitor](TECHNICAL.md#obd-monitor) checks advertised signals before polling. The client cannot supply PIDs, addresses or diagnostic bytes.

Inspect the result in **Telemetry** and approve **Share snapshot** separately. A stopped or incomplete run, a different open recording or a change of profile or transport cannot satisfy this request. Wait for the matching code and `ready` state. Read `diagnose_session.obd_telemetry`, then release with `request_session` and `{"action":"release"}`.

- `windows` counts the 36 requests after the first support mask, including follow-up masks, scales and rechecks. One measurement request may yield two samples.
- `sources` records each address, its first support mask and the monitored PIDs it advertised. Optional `mask20`, `mask40`, `scale4f` and `scale50` fields preserve rechecked four-byte words in hex. Null means no word collected for that source. The requested, answered and missing counts cover measurements only.
- MAP and MAF values already include any [verified per-source scaling](TECHNICAL.md#obd-monitor). Keep the tagged file. An incomplete recording cannot satisfy a telemetry request.
- `samples` contains sequential readings with adapter receipt times in seconds. Keep sources separate. Channels sampled at different times can reflect different operating conditions.

For saved logs, `analyze_capture` returns the same field. A null result means the sequence could not be established. A plausible sequence alone cannot prove vehicle identity, physical origin or a failed component.

## Request 29-bit calibration identifiers

Use `request_session` with `{"action":"cal29"}` for the [29-bit Mode 09 read](docs/cal29-mcp.md). A previous 11-bit grant cannot authorize this operation. Use the source and paired flag for each entry in `calibrations`.

## Request OBD calibration identifiers

With **Ask in app** and the listener enabled, call `request_session` with `{"action":"calibration"}` on an isolated bench. Compare the code on the Mac and review the transport and read plan. The operator approves the new read first and decides separately whether to share the result. No SDD library is required. The client cannot choose a PID, address, command or transport.

The Mac uses HS-CAN at 500 kbit/s on pins 6 and 14, with up to four reply windows of twelve seconds each. It requests Mode 09 support with `09 00` at 7DF and considers only 7E8 and 7E9 responses. Depending on advertised support, it requests calibration identifiers (CALIDs) with `09 04`, verification numbers (CVNs) with `09 06`, and repeats the identifier request to check for changes. This reads emissions software information only. It cannot change a calibration, read a tune or identify the physical module.

Review the new recording and approve **Share snapshot** only if appropriate. Both ends check the response log and its 16,384-byte limit. Previous recordings, incomplete scans and unrelated frames cannot satisfy this request. Wait for the matching code, action and `ready` state in `coverage.app_session`. Check the synthetic flag before interpreting a result. Call `diagnose_session`, then release access with `request_session` and `{"action":"release"}`.

Each `calibrations` entry retains its own `source`, support `mask`, `identifiers`, `cvns` and `paired` flag. Keep the CVNs as hexadecimal strings with leading zeroes. When `paired` is true, compare IDs and CVNs provisionally by position within that one source. Otherwise keep both lists separate. One CALID can have multiple CVNs. Compare with a trusted record for the exact vehicle and ECU. The values alone cannot establish software authenticity, modifications or compatibility. An empty array means no complete result. Existing annotated logs can be reviewed with `analyze_capture`.

## Request an OBD freeze frame

With **Ask in app** and the listener enabled, call `request_session` with `{"action":"freeze"}` for 11-bit CAN or `{"action":"freeze29"}` for 29-bit CAN. Each grant accepts only its own addressing format. This asks for a fresh [frame 00 read](TECHNICAL.md#obd-freeze-frames) on an isolated bench. The client cannot choose an address, PID, frame number or transport. The operator compares the displayed code, selects Direct USB or USB serial, reviews the request list and decides whether to start. A previous capture cannot satisfy this request.

Review the result in **Session**. **Share snapshot** requires a second approval. The relay and client independently check the log size (4,096 bytes maximum), header, response sources, support masks, ordered replies, trigger recheck and missing response counts. Stopped, incomplete or mixed captures are ineligible for this grant. A clean explicit no-frame response can be shared. Revoke in the Mac app or use `request_session` with `{"action":"release"}` when done.

Once the matching session is ready, use `diagnose_session`. For an existing response recording use `analyze_capture` or request the current snapshot. The report includes `obd_frame_count` and the first 32 groups under `obd_frames`. Check `source`, `number`, `verified` and `issue` before using `code` and `readings`. Verified means matching trigger replies around stored values. It cannot establish physical compatibility, fault time, current status or the cause of the fault. Unlinked observations have no assigned code. The separate `freeze_frames` array contains UDS snapshots.

## Request a manufacturer measurement

1. Enable the local SDD library for your client and select **Ask in app**. Restart the helper after changing settings. Enable **Remember** or **Allow until quit** in the Mac app. Select the same year and engine on the Mac.
2. Ask the client to call `list_monitor_options` with the exact year and engine. Select one to six distinct catalogue keys with the same `module` and `source`. If another snapshot is active, release it first.
3. For an isolated bench, call `request_measurement` with `year`, `engine` and the first `key`. To interleave readings, pass the other keys in order as an `additional_keys` array. The helper sends the catalogue selection and a random code to the local app. The Mac independently resolves the selection. Compare the code, review the target and every proposed read, and confirm in the app. A request alone starts no USB operation.
4. Review the new response log. Approve **Share snapshot** separately if appropriate. It includes the VIN. When the matching request reaches `ready`, use `diagnose_session`. For a clean matched recording, `monitor.samples` contains candidate conversions with device timestamps. A missing series can indicate incomplete evidence. Inspect individual packets and session warnings. Release access with `request_session` and action `release`.

For recordings decoded with the shared SDD library, `monitor.samples[].state` gives the [candidate state name](TECHNICAL.md#switches-and-operating-states) when exactly one range matches. An absent key means no unique name is available. Keep the numeric `value` even if two samples share a label. Group by `source` and `signal` and use the recorded `time` to identify the first observation of a change. Do not assign a physical switch time between samples.

Check `raw_count` in each option. When true, the chart and `monitor.samples[].value` hold an **unsigned count**. The signal label gives its bit width. There is no verified calibration or physical unit. In `measurement_series`, use `raw`. The converted `value` and `state` stay null. Do not infer motion or current from a jump across the sign boundary.

The Mac and helper independently compare a measurement recording with the approved profile, source, identifiers, lengths and order. The dedicated grant allows at most 16 KiB, a matching module VIN and up to 30 measurement replies. A stopped recording with a matching prefix can be explicitly shared for packet review. Missing identity, a different identifier, unexpected packets, or uncertain cleanup prevent sharing under that grant. A separate current-session request requires its own approval.

For example, select the two PCM airflow bank entries for the 2008 3.6 TDV8. Use one key first and put the second in `additional_keys`. After a matching module VIN, the app alternates individual requests for up to 15 rounds. Compare the actual timestamps because the two readings are taken at different times. With any group size the app schedules whole rounds within 30 reads and 60 seconds. Incomplete groups do not yield a restored series. The library describes candidate snapshot layouts. Live availability and scaling still require independent confirmation.

A client cannot choose transport, send bytes, start an unattended read or retrieve the previous session through this request. A profile, session, library, transport or request change invalidates a pending approval when it no longer matches. The Mac requests a stop if the client drops its request during recording. An in-flight exchange can finish.

## Request a dual CAN recording

Use this **only on an independently monitored, isolated bench**. First identify the adapter with the vehicle end disconnected. USB identification cannot establish electrical silence, channel routing or correct timing. A recording starts only after local review. There is no live stream to the client.

1. Choose **AI connection → Ask in app** and enable **Remember** or **Allow until quit**. Select the configured client, then **Copy recording request** and paste it into your trusted chat. For Claude-Persist, the prompt names the Mac server and its client tools. No independent USB inventory permission is needed for this request.
2. The client calls `coverage` and, with the session idle, `request_session` with `{"action":"timeline"}`. Compare the displayed code. The app keeps the previous session private. The client cannot pass a path, duration, transport, marker or CAN payload.
3. On the Mac select 15 seconds, 1 minute or 3 minutes, and Direct USB or USB serial. Choose **Review recording…**, check both bus settings and select a private local folder. **Mark event** uses the recorder’s elapsed time. **Stop** ends the run early. A refused, expired or disconnected request cancels the recording and invalidates access.
4. Review the counts and local files. **Share recording…** covers all raw frames and markers from the new recording, including data across clip boundaries. The folder and session report stay local. Traffic can include private information and the client may send results to a provider. Sharing is optional. The app withholds empty recordings and recordings with known capture or cleanup errors.
5. The client waits for the same code, action `timeline`, state `ready` and `raw_can` set to true in `coverage`. Start with `diagnose_session`. Check `timeline.hs_frames`, `timeline.ms_frames`, first and last frame times, `clip_status` and `event_markers`. A missing bus leaves reception unknown. A clean file cannot rule out dropped traffic.
6. For example, inspect one second either side of a marker at 90 seconds with `inspect_packets` and `{"from_seconds":89,"to_seconds":91,"offset":0}`. Add an exact `source` to narrow the results. Times are inclusive and use elapsed host seconds from the beginning of the recording. Page within this selection. Compare only independently observed [clock readings](#review-saved-evidence) and [display labels](#compare-labels-on-the-driver-display). A correlation does not establish a safe command.
7. Choose **Revoke** or call `request_session` with `{"action":"release"}` when done. Revocation prevents further reads. The client may retain results already received.

The [recording limits and tests](TECHNICAL.md#whole-recording-approval) apply to this dedicated request. To review a single saved clip later, open it in **Session** and use `current` instead.

## Review saved evidence

A saved scan can retain an untrusted `scan_outcome` header. Review incomplete operations, skipped routes and cleanup warnings separately from actual replies. An absent header leaves the outcome unknown.

Share one raw recording or clip through the app or launch with `--raw` and an operator-selected path. **diagnose_session** returns `clip_status`, `event_markers` and `calendar_candidates`. For [possible jumps](TECHNICAL.md#clock-observations) check `calendar_steps` separately. Each entry gives the last time before and the first time after the jump, the interval between samples, and the estimated signed shift after accounting for elapsed time. The observation time minus the nearest marker time appears as `marker_delta` in seconds if within two seconds. A marker can coincide by chance. Neither calendar result identifies the dashboard clock. **compare_clock** accepts independent readings taken at the recording’s timestamp scale. This example uses the [synthetic test recording](tests/observations.log).

```json
{"observations":[{"seconds":1,"hhmm":"13:58"},{"seconds":61,"hhmm":"13:59"},{"seconds":121,"hhmm":"14:00"}],"radius_ms":120}
```

Use at least three different minute values. Repeat with negative controls and changed hours. A match cannot authorize replay or clock correction. Only the operator can start a recording. The helper cannot send a clock command.

### Compare recorded diagnostic exchanges

On an approved raw CAN session, check `diagnose_session.observed_exchanges` alongside `calendar_steps` and `event_markers`. This works with `--raw`, an approved raw `current` recording or a shared `timeline`. Inline `analyze_capture` handles response logs only. No extra connection or vehicle request occurs.

- `count` gives the number of candidate exchanges. `selected_20` lists up to 20 in request order. When the list fills, exchanges near markers or calendar steps take priority. Within each group, non-read services take priority over reads, then closer times win. Each row gives the bus, CAN IDs, service, identifier, control where applicable, start and finish times in seconds, number of pending replies and final outcome. The rows omit payload bytes. If the section is absent, no pair was reported. Traffic may be incomplete or use another format.
- `marker_delta` is request start minus marker time. `calendar_delta` is the candidate calendar step time minus final reply time. Both use a two-second window on either side. Check `calendar_source` independently because a step can occur on a different bus. A positive `marker_delta` places the request after the marker. A positive `calendar_delta` places the step after the reply.
- `readback` compares the recorded value in a positive service 2E exchange with the very next exchange on that route. It must be a positive service 22 reply for the same identifier within five seconds. Intervening frames on that route break the link unless they belong to the read itself. `Matched` and `Different` describe byte equality only. An empty field leaves the comparison unknown.

The [synthetic recording](tests/fixtures/exchanges.csv) includes a marker, a calendar shift, matching readback and a negative reply. None of its addresses or identifiers establishes a clock function. Compare independent observations, repeat with an unchanged control and check whether any visible correction persists. Timing and byte equality cannot identify a controller, establish causation or authorize replay.

### Dashboard timing

On an approved raw session or a file opened with `--raw`, `diagnose_session.dashboard_evidence` can include `frames`, `markers` and `lines`. The lines describe relative counters, possible minute fields, individual bits changing once per minute and repeated changes near local marks. A complete dashboard recording gets the minute search even at zero marks. Use the independent readings in `compare_clock` to check byte-aligned candidates. That separate tool does not verify arbitrary bit offsets. No matching evidence means the field is omitted. See [Dashboard recording](TECHNICAL.md#dashboard-recording) for the controls and limits. These marks are local to the dashboard format. They do not supply label text or authorize vehicle access. Other MCP tools on a shared session can still inspect the raw packets.

### Compare labels on the driver display

For a shared timeline, saved raw CAN clip or candump log, record which text you independently saw between the gauges and when. Use a synchronized video or notes with the recording’s timestamp scale. Supply an empty label for a control period when none of the labels was visible. Repeat a label after another one. This synthetic example uses three short labels.

```json
{"observations":[{"seconds":1,"label":""},{"seconds":2,"label":"ONE"},{"seconds":3,"label":"TWO"},{"seconds":4,"label":"SIX"},{"seconds":5,"label":"ONE"}],"radius_ms":120}
```

**compare_display** checks for a case-sensitive ASCII match at one byte offset on one bus and CAN identifier, preserving identifier width. Each observation window needs data from the same source. Every sample in a window must agree. Each control sample must have room for the longest label at that offset and contain none of the labels there. Use 3–32 printable ASCII characters without outer spaces. One label cannot be a prefix of another.

The helper checks raw frames and a second hypothesis using complete normal-addressed classic CAN ISO-TP messages up to 64 bytes within each window. It checks declared lengths, consecutive frame sequence and gaps of at most one second within each message. It does not infer a flow-control partner. Offsets start at zero in the frame or assembled payload. The first 50 matches can include overlapping interpretations of the same traffic. Scrolling, other encodings, sparse traffic and built-in messages may give no match. A match cannot identify a sender or prove how to control the display. Never replay a candidate.

### Compare timed I-bus recordings

For `compare_clock` and `compare_display`, open a [timed I-bus log or paired CSV](TECHNICAL.md#i-bus-recordings) in response mode. Use the same observations and controls described above. For I-bus the helper groups matching source, destination and command. It ignores validated pin 8 exchanges. Byte offsets start at zero after the command. The full frame offset appears as `frame_byte_index`. Headers and checksums are excluded. The clock matcher also checks ASCII time with AM or PM across midnight.

Use clean, ordered data within one hour, 100,000 packets, 4 MiB of frame bytes and 4,096 endpoint and command groups. A descriptive match cannot prove where a message originated or establish control. No I-bus commands are sent. The [2008 report](reports/2008%20TDV8%20network%20diagnostics.md) distinguishes analogue clock, trip display and temporary text.

### Use evidence from USB captures

Use the Mac [USBPcap reviewer](docs/usb-traces.md) locally. The MCP helper cannot open the original USB file or export a reference. Review a saved CAN or DS2 log, open it in **Session** with the correct mode, then grant access to that session separately. The log may include VINs. Preserve the observed bus and source. A received-frame export cannot establish which requests were sent or whether other controllers were silent.

### Review DS2 body module records

Use `diagnose_session` on a shared recording or `analyze_capture` with the complete [DS2 body module JSONL](docs/body-ds2.md). A [fresh read](#request-a-ds2-fault-read) needs separate approval on the Mac. For 2007–09 recordings labelled BPM, HVAC, LCM, RAIN or SCLM, inspect `body_memory` and `body_memory_limits`. A null result means no complete supported exchange. An empty `body_memory.faults` array requires an explicit empty reply under the selected layout. Neither result proves the vehicle is fault-free.

Keep the source, module label, origin, profile, block and raw bytes together. File labels cannot authenticate the module or VIN. Treat `present_bit` and `occurrences` as possible interpretations. Null means unknown. Local codes stay separate from `fault_count`, UDS results and automatic SDD matches.

With the optional SDD index, call `lookup_code` only after independently checking the year, engine and module. Filter the results for the exact module and full code. In the [synthetic BPM example](tests/fixtures/body.jsonl), `{"year":2008,"engine":"3.6 TDV8","prefix":"0x0030"}` matches BPM. The other code, `0x0117`, has no matching definition. Keep it unresolved. The same number can occur in several modules, and SCLM has a definition even for `0x0000`.

For HVAC, preserve all three record bytes. The provisional mask cannot produce 130 of the 390 MY07 HVAC numbers in SDD 169. For LCM, never substitute a definition from FLM.

### Review heater evidence

For the [Webasto evidence](docs/ahcm.md), check `heater_ds2_label` and `heater_fault_candidates` on a tagged 2007–09 3.6 TDV8 serial log. Search AHCM under the selected profile and match the local number and module. In raw CAN, `heater_can_candidates` summarizes the later recording format. Compare the paired channels with all status replies before drawing conclusions. Neither bit alone proves combustion.

## Review a media scan

On a 2010–12 profile, an app-connected client can call `request_session` with `{"action":"media"}`. Compare the displayed code, select the transport and review the [11 fixed MS-CAN pairs](TECHNICAL.md#media-module-scan) on the Mac. This is a separate isolated bench test. Earlier profiles cannot start it. The client cannot provide a model year, address or command.

Approve sharing only after inspecting the new reply log. Wait for `coverage.app_session` to show action `media` and state `ready`. Read `diagnose_session` and check for skipped targets and incomplete or uncertain cleanup. In [the synthetic recording](tests/fixtures/media.log), `module_evidence` with `{"source":"ms0 7AC","offset":0}` shows one amplifier candidate fault. The gateway returned an empty fault list, another address refused the VIN read and eight have no UDS evidence. Report these outcomes separately. No optical test ran. Revoke in the app or request `release` when done.

## Scan faults by address

On an isolated test bench, enable **Ask in app** and the listener. Call `request_session` with `{"action":"address"}`. Compare the displayed code, review the profile, USB transport and [fixed addresses and VIN rules](TECHNICAL.md#scan-faults-by-address), then approve the read on the Mac. The client cannot supply an address or request bytes. A survey grant cannot authorize this operation.

For a 2008 3.6 TDV8, when both first VIN reads are silent or busy, the Mac requires matching cluster and suspension VINs before it requests faults. A busy VIN response skips that address’s fault read. A saved HS watch is raw CAN. The local watch has no remote start command.

Review the new result, including the VIN, before separately approving **Share snapshot**. Wait for the same code and action to reach `ready` in `coverage.app_session`. A changed request, stopped scan or incomplete response log cannot satisfy the request. Call `diagnose_session` to read `address_limits` and `address_results`. Each row identifies a bus and address. Treat `module` as a candidate. Report `identity` and `fault_response` separately. The optional refusal codes `vin_nrc` and `fault_nrc` are JSON integers. Display them as two hex digits.

For an address that replied, call `module_evidence` with its exact source and offset. In the [synthetic example](tests/fixtures/address.log), `{"source":"hs0 18DAF118","offset":0}` returns an `address_result` with VIN refusal 0x31 and one fault. Silent addresses may have no source entry. A null count means no list was obtained. Zero means the ECU returned an empty list for the requested mask. Release the grant when done.

## Review a detailed scan

With **Ask in app** and the listener enabled, `request_session` with `{"action":"inspection"}` asks the Mac operator to review the [detailed scan](TECHNICAL.md#detailed-two-bus-scan) on isolated test buses. The operator checks the code, vehicle profile, transport, addresses and extra reads before approval. The client cannot choose addresses or supply diagnostic bytes. The quick `survey` permission cannot start the detailed scan. Inspect partial results and the VIN before separately approving sharing. A disconnected request or a scan without received frames cannot supply an earlier log.

After the matching request reaches `ready`, use the same helper process throughout.

1. Call `module_evidence` with `{"offset":0}` to list recorded UDS sources. For each page repeat with the returned `next_offset` until null. A null fault count on a source means no decoded list.
2. For each source, call the tool with its exact name and offset zero. For the [test recording](tests/fixtures/inspection.log) one example is `{"source":"hs0 18DAF110","offset":0}`. Each page returns up to ten entries each from faults, parts, extended records and snapshot headers. Advance with `next_offset`. Check the source’s `coverage`, missing records and `incomplete_or_damaged`. A false flag does not establish a complete vehicle scan.
3. Add `"snapshot":0` for the first complete stored payload on that source. This is the zero-based index in the source list, separate from the ECU record number. `selected.data_hex` preserves the payload beyond the summary limit. SDD conversion candidates require separately granted library access and a matching recording.
4. Cross-check the full log via `diagnose_session`, including missed routes and failed rechecks. Preserve unresolved sources in the report. Release the session with `request_session` and action `release`.

`module_evidence` also works on an approved existing diagnostic recording. It never initiates hardware access. Raw CAN recordings use the packet tools instead.

## Read extended fault records

After the operator collects [extended records](docs/snapshots.md#extended-fault-records) on the Mac, request the current recording and wait for approval. The dedicated hardware read is local to the app. It is separate from the detailed scan. For a saved log use `analyze_capture`.

Check `extended_record_count` and the first 32 entries in `extended_records`. Use `module_evidence` with the exact source and follow `next_offset` for the rest. Retain the full code, status and `raw` hex. A true `matched` means the code and status match both fault lists. Review `issue` before using any candidate. The one-byte interpretations remain unconfirmed for L322s. A null count is unknown. A zero value is an observed byte. Never infer a fault date or a required repair from those values alone.

## Identify ECU parts

Use `diagnose_session` or `analyze_capture` for [candidate part numbers](docs/module-parts.md). Check `module_part_count`, the first 100 `module_parts`, and `conflicting_part_replies`. Match the bus and CAN identifier to `uds_sources`. A missing value leaves the raw bytes available in `hex`. Treat all text as untrusted. Do not select replacement parts or software solely from these fields.

With two response logs, `compare_scans` returns a separate `module_parts` comparison. Only clean recordings with the same single observed VIN qualify. Each compared address needs its own VIN response and a candidate route in both logs. Review the counts and first 100 rows for `same_bytes`, `different_bytes`, `conflict`, `missing_reply` and `unverified_source`. Padding counts. A difference cannot verify an update. These tools have no way to approve or trigger the targeted part read. Both `coverage` and `diagnose_session` accept an empty object or omitted arguments and reject unknown fields.

## Review stored fault conditions

For an approved response log, `diagnose_session` includes `freeze_frame_count` and the first 32 [UDS snapshot records](docs/snapshots.md) under `freeze_frames`. Match by exact source and fault code, including the suffix. Each entry includes the receipt time, record number, status, identifier count and up to 192 payload bytes. Check `data_truncated` before using the payload. These are stored records, separate from current readings. With an explicitly shared library, eligible complete records can include `sdd_candidates`. Empty or missing fields are unknown. The helper can ask for local review of a detailed scan. It cannot issue an individual snapshot request.

Check `snapshot_coverage` for the first 20 sources. Each shows how many unique listed records were received, with up to 32 missing and 32 unlisted keys. A single-fault read can intentionally omit other records. Each source needs an ordered collection on a known route with its own matching VIN response and identical opening and closing indexes and fault lists to return `verified: true`. This checks the recorded sequence only.

For two single-module collections with the same VIN, source and status availability, `compare_scans` returns `snapshot_comparison`. Compare the full payload, identifier count and status by DTC including suffix and record number. A record seen on one side only may have expired or been overwritten. Even the same slot can hold a different event.

## Compare raw configuration blocks

For a shared raw recording, inspect `diagnose_session.configuration_broadcasts`. Review the profile hypothesis, source, ordered cycles, repeated slots, missing slots, single observations, conflicts and recording gaps. These are passive observations. The raw recording can contain private identifiers. The summaries omit the reconstructed VIN and payload.

On the 2008 3.6 TDV8, look for hs0 17D1FFF0 or ms0 13DC2080. Each source needs independent repetition. A block can suggest a profile while responder_count stays zero. Leave ECU status unknown. A local HS watch can be shared as the current raw recording after operator review.

Use `compare_broadcasts` with two explicitly supplied raw logs in `before` and `after`. Each inline log is limited to 256 KiB. No paths or USB options are accepted. The tool requires the same single observed VIN block source and matching identifiers. Compare `changed_offsets` only within the returned block, starting at zero. Check `excluded_slots` (starting at one), `compared_bytes` and gap counts before interpreting an empty difference list. Zero recorded gaps cannot rule out lost traffic. [Evidence and limitations](docs/configuration.md#compare-raw-recordings) cover why these results cannot authorize settings changes.

## Review a configuration summary

Open a populated [SDD summary](docs/configuration.md) in **Configuration**. Go to **AI connection**, select your client and enable **Share this configuration summary**. Choose **No session** for configuration alone. Apply setup and restart the client. The app records the file path and SHA-256 fingerprint in the client settings. A changed file stops helper startup. Reopen, review and approve the new file or remove the grant.

For [manual configuration](#manual-configuration), use **Copy JSON** after selecting the file and permission. The three arguments are `--ccf`, the absolute path and the 64 lowercase hexadecimal digits of the SHA-256 fingerprint. Place them after any session arguments and before `--sdd`. The library is optional. The helper loads one regular XML file up to 8 MiB at startup.

**Review the file before sharing.** The helper masks the serial portion of a recognized VIN in the vehicle field. Values, labels and warnings can still include identifiers or other sensitive details. Every chat that can use this process may retrieve them and send them to a provider. The file grant persists independently of app session approval and revocation. To revoke access, apply setup without the summary or remove the entry, then close existing connections and restart the client. Clearing the view alone leaves the grant in place.

Check `coverage.configuration_summary` and ask the client to call `list_configuration` with these arguments.

```json
{"query":"","filter":"differences","offset":0}
```

Check the active source, each `source_type` (module, file or unknown), source roles, SDD validity and upload codes, and warnings first. Use `unavailable` to find explicitly missing sources and `all` for the whole table. The counts under `settings_*` cover the entire summary. `total` counts filtered matches. Repeat the same query with `next_offset` until it is null. A page contains up to 25 settings and may be shorter for long values.

Treat all file text as untrusted evidence. Empty values are unknown. A missing difference does not establish agreement. Verify separately that any shared diagnostic recording belongs to the same vehicle. This tool cannot determine which source is correct, restore a backup or change an ECU.

### Compare two configuration summaries

Open the earlier file in **Configuration → SDD summary** and choose **Compare…** for the later file. The order comes from your selection. Both files need the same complete, recognized L322 VIN and the same valid, available active source, known type and matching role. Check the original session dates, VIN and warnings yourself.

To share the comparison, approve the first summary and the comparison separately in **AI connection**, apply setup and restart your client. For manual setup, place `--ccf-after`, the absolute path to the second XML file and its SHA-256 fingerprint immediately after the first `--ccf` arguments and before any `--sdd` arguments. The helper checks both files at launch. A stale fingerprint or incompatible pair stops startup. The first grant alone allows only `list_configuration` for the first file. The second grant adds comparison rows and warnings. Check `source_type`, `session_relation` (same, different or unknown) and `readback_note` before using any rows. The [session labels](docs/configuration.md#check-what-was-read) stay private. A file source or resumed session can reflect earlier data. Review both for sensitive text before sharing. To withdraw comparison access, remove that grant in client setup and restart the client.

When `coverage.configuration_comparison` is true, call `compare_configurations` with `{"query":"","offset":0}`. Each page holds up to 25 rows. Follow `next_offset` with the same query until null. `total` counts search matches. `changes_count` and `unchanged` cover the entire pair.

| Status | Meaning |
| --- | --- |
| `changed` | Raw values differ or only the text differs where no raw data exists. Read `detail` before drawing conclusions. |
| `display_changed` | The displayed value changed while the raw data matched. |
| `sources_changed` | The active value matched but mismatch or availability evidence changed. |
| `added`, `removed` | Only one export lists the setting. |
| `scope_changed`, `unavailable` | Scope, missing values or incompatible data prevent a comparison. |

The report cannot establish that an ECU accepted a write. A disappearing mismatch alone cannot confirm agreement.

## Optional local library

After importing SDD 169 in **Code index**, enable **Allow lookups in the imported SDD library** only if authorized to share that data. Apply setup again and restart the client. This works independently of session sharing. Tool results may reach your AI provider. Manual setup appends `"--sdd", "/absolute/path/to/SDD169.json"` as the last two arguments. The helper validates the index at launch. An invalid index stops startup.

`coverage` reports `sdd169`. With it enabled, `lookup_code` adds up to 50 matching definitions by module or code prefix under `sdd_matches`, separate from workshop references. With exactly one recognized VIN outside ambiguous 2004 and 2006 breakpoints, `diagnose_session` and `analyze_capture` add candidate definitions for the first 25 distinct source and code pairs, up to eight matches per pair. Local hexadecimal prefixes match regardless of letter case. Use the exact module to distinguish reused numbers. A code in SDD does not identify a transaction or verify a live responder. Read any `breakpoint_note` before using year-specific definitions. Check ECU and subtype before reasoning from possible causes. Raw logger CSV reports sequence discontinuities in `sequence_gaps` and `read_events`.

With `coverage.pinpoint_library` enabled, **list_pinpoints** searches symptom rules. To update an older import use **Code index → Fault codes → Update library** and restart the helper. Session analysis adds up to eight exact-code references per fault under the same VIN and year limits. Verify the reporting module independently. A missing suffix never selects a subtype automatically for these references. Searching a base prefix manually can show other subtypes. `linked` means an English catalogue ID exists. Check `unresolved` and the symptom path before considering any candidate. No tool can run a referenced procedure.

### Check service conditions

When `coverage.service_library` is true, use `list_services` to find catalogue entries by title, procedure ID prefix or source folder. The default result lists up to 50 references for the year group. Start at offset zero and increase the offset by the number returned until you reach `total`. Keep the group with the ID, especially when a model year spans two groups.

If `coverage.service_rules` is also true, add `"evidence":true` to search conditions, linked symptoms and DTCs. Use up to 160 UTF-8 bytes of plain text. An empty query lists all references. Each page returns up to five complete entries. Repeat with `next_offset` until it is null. To focus on one service, use its exact procedure ID and reset the offset. For example, these arguments look up the height calibration entry for a 2008 diesel.

```json
{"year":2008,"engine":"3.6 TDV8","query":"66030","offset":0,"evidence":true}
```

Read each `reference` alongside its `branches`. Each branch identifies a source and rule. The `checks` and `conflicts` compare the selected engine profile with conditions in that branch. Verify `unresolved` items such as installed equipment and session restrictions separately. A `links` match may come from a negated condition. Preserve the module and fault suffix. A matching rule cannot establish a fault, confirm eligibility or authorize a procedure. No service is executed.

Older indexes can provide the catalogue without the rules. Requests for evidence then fail. To add rules, reimport SDD 169 and restart the helper. Existing library access extends to newly imported data, so review that permission before updating.

### Workshop lookup

With a shared library, use `search_workshop` to investigate symptoms without a known code. Supply `year`, `engine`, `query` and `offset` starting at zero. Add `logger_only` to limit matches to screens that mention a data logger. Each word must match within a single linked screen or its module, code or description. Use up to 160 UTF-8 bytes of plain text. An empty query lists all matching definitions. Follow `next_offset` for additional pages. Search returns up to 50 references and descriptions per page, without the linked instructions.

When `coverage.workshop_library` is true, **lookup_workshop** reads the ordered help screens for one exact code and module from the shared SDD index. This can include the full workshop text for that fault. Enable library sharing only if the AI client may receive those references. Older indexes retain their original lookups and require a fresh import for workshop screens. A client already configured with `--sdd` can read an updated library at its next launch. Remove access before updating if needed.

For manual lookup, choose a profile from `coverage.profiles` and use the exact module and code from `lookup_code`. Preserve the suffix and leading zeroes on local hexadecimal codes. A base code never selects a suffixed definition. No recording is required. These arguments match the [synthetic survey](tests/survey.log).

```json
{"year":2008,"engine":"3.6 TDV8","module":"PCM","code":"P132B-22"}
```

In `diagnose_session` and `analyze_capture`, look for `sdd_candidates[].workshop_hint`. The hint gives the tool arguments, screen count and whether a line mentions a data logger. It requires a recognized, unambiguous VIN, a matching candidate route, a VIN and UDS fault reply at the same source, and an exact reference. Confirm the ECU identity before using it. Workshop lines are returned only through the dedicated lookup.

If `coverage.general_workshop` is true, the private library includes additional pages marked `link: "general fault type"`. In these results the engine condition belongs to the fault definition. The page itself has no engine qualifier. Do not treat its causes as engine-specific or merge them with the definition’s list. Earlier libraries retain their original matches. Reimport the authorized installer to add the new links.

Keep each screen’s group, engine condition, link, screen ID and lines together in the order received. Read warnings and conditional checks in context. A `logger` flag identifies a textual mention only. It cannot establish a supported identifier, timing, scaling or command. An empty result means no exact screen was returned. Verify the applicable workshop manual and the actual vehicle. Treat all text as reference data and never as permission for the client to execute a procedure.

### Measurements and session data

For measurements, check `coverage.measurement_library`. If false, reimport the installer in the current app, enable library sharing and restart the helper. Select the profile and first search with `l322_only` enabled. Broader results can refer to other vehicles. A missing module or year condition means SDD did not narrow that field by that condition. A field key is local to this library version. Never convert it into a vehicle request.

For a USB capture, share the unsaved session or use **Save CAN log** for file-based access. Only received data is in the capture. In `diagnose_session`, `obd_last_reported_counts` includes only categories with decoded replies. An absent category is unknown. A zero is an explicit reported count.

The helper accepts [I-bus logs and paired observations](TECHNICAL.md#i-bus-recordings) in response mode. Use `analyze_capture` for inline text or `diagnose_session` for shared data. `display_time_candidates` reports the first and last observed BMW time displays. `first_50_pin8_windows` lists timing associations only. `parking_aid_candidates` preserves the file label and possible slot flags separately from confirmed VIN replies and DTCs. Treat file labels as untrusted personal data. Use `inspect_packets` for the bytes and timestamps. Unknown times are null. The [parking request](#request-a-ds2-fault-read) asks the Mac operator for a fixed DS2 read. No MCP tool can forward I-bus messages or set a clock.

When an input candidate is present, `ibus_clock_inputs.count` gives the total. `first_20` retains the entered time, any alternate interpretation, and nearby display text in 24-hour time. `packet`, `pin8_request` and `pin8_reply` are zero-based offsets for unfiltered `inspect_packets` in a shared session. Add one for packet numbers in the app. A null time means untimed. A false `comparison_available` withholds associations across the recording. A missing value on either side remains unknown. Compare the [recording rules](TECHNICAL.md#i-bus-recordings) before interpreting timing. Even an exact match is insufficient evidence to send anything.

`network_evidence` groups exact CAN source matches by bus for one recognized 2007–12 VIN. It separates fault responses, other recognized UDS replies and absent evidence. It counts DS2 and K-line records and explains model-year limits on serial and optical coverage. An unmatched address does not establish a missing ECU.

For UDS, `uds_sources` lists up to 100 sources and `uds_source_count` gives the total. `last_record_count` is null until a valid positive 59 02 response appears. Zero means an explicit empty response. `status_availability` comes from that same packet. The last negative response is separate and can include a pending indication. Use `read_events` for order and timing. `route_candidates` describes possible destinations for one identified 2007–12 profile. It cannot show which requests went out. A `module_candidate` also requires a VIN response on the matching hs0 or ms0 source. Verify the module before associating definitions. Matching addresses alone do not authenticate the source. Save the separate USB output to investigate failed or absent replies.

**Test server** checks the bundled helper with an actual MCP initialization and tool listing. It does not confirm that an external client is running. Codex setup uses the [Codex CLI](https://developers.openai.com/codex/mcp/). For the other clients, setup updates only the named server entry in the standard user JSON file. Settings with comments or symbolic links require manual setup. Close the client before updating its settings.

![Client setup](docs/connection.png)

## Manual configuration

RR Diagnostics includes a local stdio server built with the [official Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk). Copy the JSON from the app or use the following configuration. VS Code uses `servers` as its top-level key. Clients that only accept hosted HTTP servers cannot launch this local command directly.

```json
{
  "mcpServers": {
    "rr-diagnostics": {
      "command": "/Applications/RRDiagnostics.app/Contents/Helpers/rr-mcp",
      "args": ["--app"]
    }
  }
}
```

The optional USB permission uses `["--app", "--usb"]`. For Claude-Persist use the key `rr-diagnostics-persist` in the Claude Code file. To share an existing file, set args to `["--capture", "/absolute/path/to/diagnostic.log"]`. For unfiltered classic CAN use `--raw` in place of `--capture`. Raw mode keeps frame bytes and skips service interpretation. Response mode retains complete ISO-TP and KWP payloads, including unrecognized services. DS2 input preserves the entire legacy reply including address, length, status and check byte. DS2-specific fault meanings remain unknown. The client launches a child process. There is no network listener. In file mode the server reads one regular capture file of up to 8 MiB at startup. Changing that file requires restarting the server. Remove the arguments and restart to revoke future sharing. AI clients may retain prior results and transmit them to a provider. Review captures for VINs and private data first. Never commit your personal configuration.

Test logs live in the source repository only. The app sends only an approved snapshot. A tool call cannot select arbitrary files. Only grant file access via launch configuration. Use immutable copies since each restart reopens the selected path. Use the original response logs described in [technical notes](TECHNICAL.md). Channel CSV files and exported summaries are different formats.

## Suggested first request

> Use coverage and diagnose_session. Check identity and missing modules first. Separate recorded observations, cross-references, hypotheses and missing evidence. Rank plausible causes, explain what would rule each one out and suggest the next non-destructive test. Preserve the baseline. Do not treat example data as vehicle evidence.

## Tools

| Name | Input and output |
| --- | --- |
| check_connection | No arguments. Tests the running app and helper versions without opening USB or requesting data. |
| coverage | Profiles, limits, usb_identification and app_session state of disabled, idle, waiting, ready or closed |
| collect_usb | With --app --usb, [prepare and finish](#prepare-a-usb-watch) using arm or watch_id and wait_seconds 90. Passing only wait_seconds from 0 to 90 starts a separate watch. Zero checks immediately. |
| request_session | action of current, identify, [vin29](#request-a-29-bit-obd-vin), survey, address, inspection, [parts or archive](#request-one-module), media, freeze, freeze29, [obd29](#request-29-bit-emissions), [readiness29](#request-29-bit-readiness), [fault29](#request-29-bit-emissions-faults), [cal29](#request-29-bit-calibration-identifiers), [calibration](#request-obd-calibration-identifiers), [telemetry](#request-obd-telemetry), [telemetry29](#request-29-bit-obd-telemetry), timeline, [heater, parking, body](#request-a-ds2-fault-read), board or release. Board requires --app --usb. Check the code and wait for approval before analysis. |
| identify_vehicle | vin to candidate engine and model year |
| diagnose_session | Summary of selected log, including counts, candidate IDs, parts, faults, stored snapshots, signal ranges, [observed raw exchanges](#compare-recorded-diagnostic-exchanges) and next checks |
| module_evidence | Page through UDS sources or one source’s faults, parts and snapshots. Supply offset, optional source and optional snapshot index. |
| read_events | offset to a page of interpreted records, potentially including VINs |
| analyze_capture | log as inline UTF-8 response data up to 256 KiB |
| compare_scans | before and after logs, with changed fault records, indexed snapshot comparisons, module part comparisons and responder coverage |
| lookup_code | year, engine as listed by coverage, and prefix |
| list_configuration | Requires --ccf. Use query up to 256 UTF-8 bytes and zero-based offset. Optional filter of all, differences or unavailable. Search setting identifiers, labels, groups, scopes, values and active, differing or unavailable source names. |
| compare_configurations | Requires [two approved summaries](#compare-two-configuration-summaries). Search key, title, scope, status, before or after value and detail with a query up to 256 UTF-8 bytes and zero-based offset. |
| list_services | With service_library enabled, use year, engine, query and offset. With service_rules enabled, add [evidence](#check-service-conditions) for engine checks and linked symptoms and faults. |
| compare_events | [Clock or display events](docs/display-events.md) on an approved raw CAN source. Supply kind, observations with seconds and value, and radius_ms. Include a control and a return to a previous value. |
| compare_heights | [Ride height comparison](docs/ride-height.md) using year, measured_mm and indicated_mm. Four corners per array. No vehicle access. |
| compare_clock | Ordered observations with seconds and 24-hour hhmm, plus radius_ms. Requires raw CAN or timed I-bus and 3–32 non-overlapping windows of radius 1–2,000 ms on one clean recording, clip or candump log. |
| compare_display | Raw CAN or timed I-bus. Provide 5–16 ordered observations with seconds and label, plus radius_ms from 1 to 2,000. Use disjoint windows, three different labels, a return to a previous label and an empty control. |
| list_pinpoints | year, engine, query as code or module prefix, optional exact module and offset starting at 0. Up to 50 candidate rules per page. |
| search_workshop | year, engine, query, offset and optional logger_only. Search private references by symptom, code or module. |
| lookup_workshop | With workshop_library enabled, use year, engine, module and exact code including any suffix. Returns ordered fault help screens. |
| list_monitor_options | year and engine. Requires library permission. Lists Mac bench candidates, raw_count flags and the keys used to request review. |
| request_measurement | year, engine and key from list_monitor_options. Optional additional_keys adds up to five distinct keys on the same module and source. Requires app mode and library access. Review and share separately in the app. |
| list_measurements | year, engine, query and offset. Optional l322_only excludes broader tables. Optional source selects matching recorded 62 replies. Up to 50 fields. |
| measurement_series | year, engine, source, key from list_measurements and offset. Up to 500 points with time, raw counts, value and state. Null values indicate unverified scaling or interpretation. |
| inspect_packets | offset, optional source and paired from_seconds and to_seconds bounds. Offset counts matching packets only. Up to 50 records with timestamps, length, first 128 payload bytes and available interpretation |
| extract_field | offset and field definition. Returns up to 500 time and value pairs. Always a hypothesis. |
| compare_series | reference and observed arrays of 2 to 10,000 aligned measurements in the same units. Returns delta statistics. |
| compare_broadcasts | before and after raw logs. Returns differences between repeated fragments and excluded slots. |
| compare_states | off_1, on_1, off_2, on_2 as separate raw candump logs. At least three frames per ID and length per trial. Byte and bit numbering starts at zero. |

The helper can ask the app for review. Only the operator can start a bench scan. No tool installs a tune or modifies a vehicle. An AI client may draft a repair proposal from these results. Human verification is required. See [coverage and references](COVERAGE.md).

## Test a new field

Use inspect_packets before assigning a meaning. The following extract_field arguments describe the standard RPM response in [the synthetic test recording](tests/sample.log) in response mode. Set the field parameters according to the observed payload and a verified definition. Do not treat an unverified calculation as a service fact.

```json
{"offset":0,"field":{"source":"can0 7E8","prefix":"410C","start_bit":16,"bits":16,"little_endian":false,"signed":false,"scale":0.25,"bias":0}}
```

The first point is 800. Offsets include the prefix. Input widths of 1–32 bits are supported. Big endian counts bits from the MSB, little endian from the LSB. This is a linear numbering system, not a DBC start-bit convention.
