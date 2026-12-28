Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Systems → Find VIN…** opens an experimental identification search on isolated test buses. The app can select a candidate L322 year and engine from a matching VIN before a separate fault survey. Review [the ten addresses and limits](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#vin-search). The search was tested with simulated replies.

Connected AI clients can request identification with `request_session` and action `identify`. Approve the search and sharing separately. Stopped or incomplete results stay on the Mac. Clock setting and driver display changes remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
