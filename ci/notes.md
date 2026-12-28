Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**AI connection → Copy recording request** lets a configured client request an isolated bench recording of both CAN buses. Choose Ask in app and enable Allow until quit. The Mac operator chooses the duration, transport and local folder. Recording and [sharing the new data](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-dual-can-recording) require separate approvals.

The client can compare clock observations, display labels and event markers across file boundaries and request packets by time range. Tested with simulated CAN traffic. The [2008 instrument pack report](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/2008%20L322%20instrument%20pack%20protocols.md) explains the separate factory time field. Clock adjustment and display changes through OBD remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
