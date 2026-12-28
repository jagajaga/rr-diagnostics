Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**OBD telemetry through MCP** works without the SDD library. A client can [ask for a fresh recording](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-obd-telemetry). Check the code, review the recording request on the Mac, then decide separately whether to share the result.

**Recording quality** appears in the report for each responding address. It counts only the monitored signals that address advertised. Stopped, incomplete or inconsistent recordings cannot satisfy the new request. The Mac serial test used two simulated responders and 36 data requests.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
