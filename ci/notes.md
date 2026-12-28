Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Telemetry → SDD** adds operator-reviewed manufacturer recordings for isolated bench tests on 2007–12 profiles. The 2008 3.6 TDV8 has 27 candidate readings across 11 modules. Requires a private SDD 169 import. [Selection rules](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#manufacturer-monitor)

**MCP** adds list_monitor_options and request_measurement. The operator must approve recording and sharing separately. [Connection guide](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-manufacturer-measurement)

The software peer used synthetic VINs and replies. No L322 or physical adapter has been validated. The clock and driver display still have no verified OBD setter.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
