Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**USB devices → Read OBD calibration IDs** reads advertised emissions software identifiers and verification numbers by response address. Session and Report show the results. The app checks identifiers twice and keeps unequal lists separate. [MCP clients](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-obd-calibration-identifiers) can ask for this read. You approve the read and sharing separately.

The [driver checks](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#obd-calibration-identifiers) used published examples and software peers. Values alone cannot establish factory software or tuning history.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
