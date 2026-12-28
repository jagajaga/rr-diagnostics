Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Session** highlights possible time jumps in a saved raw CAN recording. Inspect the source, compare the nearest marker, and keep the readings in the exported report. The clock analysis was checked against synthetic changes and two 2010 recordings with ordinary time progression.

**MCP** adds [compare_display](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#compare-labels-on-the-driver-display) for comparing labels independently seen between the gauges with recorded traffic. Only synthetic display matches have been tested.

The 2008 clock signal remains unidentified. The app cannot set the clock or change the driver display. No physical Mongoose or L322 has been validated.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
