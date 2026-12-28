# Connecting an AI client

1. Move RRDiagnostics.app into Applications. Open **AI connection** and select Codex, Cursor, Claude Desktop or VS Code.
2. To include a vehicle file, first open it in **Session**, then enable **Share this session on launch** in AI connection. Sharing defaults to off. This stores a file path in the client configuration. Each launch reopens the path even after you switch sessions in the app.
3. Choose **Set up** and confirm. Restart the client. Ask it to call `coverage`, then `diagnose_session` if you shared a file.
4. To stop sharing, run setup again with sharing off or choose **Remove**. Restart the client. The toggle controls the next setup, not existing installations.

After importing SDD 169 in **Code index**, enable **Allow lookups in the imported SDD library** only if authorized to share that data. Apply setup again and restart the client. This works independently of session sharing. Tool results may reach your AI provider. Manual setup appends `"--sdd", "/absolute/path/to/SDD169.json"` as the last two arguments. The helper validates the index at launch. An invalid index stops startup.

`coverage` reports `sdd169`. With it enabled, `lookup_code` adds up to 50 matching definitions by module or code prefix under `sdd_matches`, separate from workshop references. With exactly one recognized VIN outside ambiguous 2004 and 2006 breakpoints, `diagnose_session` and `analyze_capture` add candidate definitions for the first 25 distinct source and code pairs, up to eight matches per pair. Read any `breakpoint_note` before using year-specific definitions. Check ECU and subtype before reasoning from possible causes. Raw logger CSV reports sequence discontinuities in `sequence_gaps` and `read_events`.

With `coverage.pinpoint_library` enabled, **list_pinpoints** searches symptom rules. To update an older import use **Code index → Fault codes → Update library** and restart the helper. Session analysis adds up to eight exact-code references per fault under the same VIN and year limits. Verify the reporting module independently. A missing suffix never selects a subtype automatically for these references. Searching a base prefix manually can show other subtypes. `linked` means an English catalogue ID exists. Check `unresolved` and the symptom path before considering any candidate. No tool can run a referenced procedure.

For measurements, check `coverage.measurement_library`. If false, reimport the installer in the current app, enable library sharing and restart the helper. Select the profile and first search with `l322_only` enabled. Broader results can refer to other vehicles. A missing module or year condition means SDD did not narrow that field by that condition. A field key is local to this library version. Never convert it into a vehicle request.

For a USB capture, first select **View and save capture** and **Save CAN log**. The server sees received data only. It cannot initiate a USB operation. In `diagnose_session`, `obd_last_reported_counts` includes only categories with decoded replies. An absent category is unknown. A zero is an explicit reported count.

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
      "args": []
    }
  }
}
```

To share an existing file, set args to `["--capture", "/absolute/path/to/diagnostic.log"]`. For unfiltered classic CAN use `--raw` in place of `--capture`. Raw mode keeps frame bytes and skips service interpretation. Response mode retains complete ISO-TP and KWP payloads, including unrecognized services. DS2 input preserves the entire legacy reply including address, length, status and check byte. DS2-specific fault meanings remain unknown. The client launches a child process. There is no network listener. The server reads one regular capture file of up to 8 MiB at startup. Changing that file requires restarting the server. Remove the arguments and restart to revoke future sharing. AI clients may retain prior results and transmit them to a provider. Review captures for VINs and private data first. Never commit your personal configuration.

A bundled synthetic example is at `/Applications/RRDiagnostics.app/Contents/Resources/sample.log`. The server cannot see the running app's memory. A tool call cannot select arbitrary files. Only grant file access via launch configuration. Use immutable copies since each restart reopens the selected path. Use the original response logs described in [technical notes](TECHNICAL.md). CSV recordings of simulated signals and exported summaries are different formats.

## Suggested first request

> Use coverage and diagnose_session. Check identity and missing modules first. Separate recorded observations, cross-references, hypotheses and missing evidence. Rank plausible causes, explain what would rule each one out and suggest the next non-destructive test. Preserve the baseline. Do not treat example data as vehicle evidence.

## Tools

| Name | Input and output |
| --- | --- |
| coverage | Profiles, limits and whether a capture was selected |
| identify_vehicle | vin to candidate engine and model year |
| diagnose_session | Summary of selected log, including counts, candidate IDs, faults, signal ranges and next checks |
| read_events | offset to a page of interpreted records, potentially including VINs |
| analyze_capture | log as inline UTF-8 response data up to 256 KiB |
| compare_scans | before and after logs, with changed fault records and responder coverage |
| lookup_code | year, engine as listed by coverage, and prefix |
| list_pinpoints | year, engine, query as code or module prefix, optional exact module and offset starting at 0. Up to 50 candidate rules per page. |
| list_measurements | year, engine, query and offset. Optional l322_only excludes broader tables. Optional source selects matching recorded 62 replies. Up to 50 fields. |
| measurement_series | year, engine, source, key from list_measurements and offset. Up to 500 points with time, raw counts, value and state. Null values indicate unverified scaling or interpretation. |
| inspect_packets | offset, optional source. Up to 50 records with timestamps, length, first 128 payload bytes and available interpretation |
| extract_field | offset and field definition. Returns up to 500 time and value pairs. Always a hypothesis. |
| compare_series | reference and observed arrays of 2 to 10,000 aligned measurements in the same units. Returns delta statistics. |
| compare_states | off_1, on_1, off_2, on_2 as separate raw candump logs. At least three frames per ID and length per trial. Byte and bit numbering starts at zero. |
| simulate_change | action of pump, service, lights, calibrate or clear. For calibrate include offsets_mm in FL, FR, RL, RR order. For clear include module 0 or 1. Each call creates and discards a separate synthetic model. |

All tools are non-persistent. No tool sends CAN, changes the live app, installs a tune or modifies a vehicle. An AI client may draft a repair proposal from these results. Human verification is required. See [coverage and references](COVERAGE.md).

## Test a new field

Use inspect_packets before assigning a meaning. The following extract_field arguments describe the standard RPM response in the bundled synthetic example in response mode. Set the field parameters according to the observed payload and a verified definition. Do not treat an unverified calculation as a service fact.

```json
{"offset":0,"field":{"source":"can0 7E8","prefix":"410C","start_bit":16,"bits":16,"little_endian":false,"signed":false,"scale":0.25,"bias":0}}
```

The first point is 800. Offsets include the prefix. Input widths of 1–32 bits are supported. Big endian counts bits from the MSB, little endian from the LSB. This is a linear numbering system, not a DBC start-bit convention.
