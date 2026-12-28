Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Fault codes** shows [stored UDS conditions](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/snapshots.md) and raw bytes alongside the matching fault. The app can review a targeted snapshot read on an isolated bench. It checks the full VIN, code and available record numbers before requesting individual records.

**Reports and MCP** keep stored conditions separate from current measurements. With a matching private SDD 169 library they can show candidate readings.

The tests used synthetic ECU replies and a software adapter. No physical Mongoose or L322 has been validated. Clock and driver display changes remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
