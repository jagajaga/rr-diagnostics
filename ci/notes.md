Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Code index → Workshop** adds 1,440 links to fault-type pages with no engine qualifier. The app marks these pages and keeps the engine filter on the fault definition. The [XML comparison](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#linked-workshop-checks) checked all 9,890 links. The 2008 3.6 TDV8 profile retains its original 1,079 links.

Use **Code index → Fault codes → Update library…** with your authorized SDD 169 installer. Existing libraries still open. Check [MCP library sharing](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#workshop-lookup) before updating. Restart the client to load the new references.

[DS2 requests](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-ds2-fault-read) for the auxiliary heater, parking aid and body controllers still require a matching independent reference and two approvals on the Mac.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
