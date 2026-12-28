Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Telemetry → SDD → Add reading** lets you record up to six identifiers from one ECU on an isolated bench. Each reply retains its own timestamp. Use **Together** for a shared time axis and **Export all** for one CSV. Tested with a simulated adapter and the SDD 169 catalogue, including the two 3.6 TDV8 airflow readings.

An [MCP client can request a group](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-manufacturer-measurement) with the optional `additional_keys` list. Check the Mac review for the exact order. Recording and sharing require separate approvals. Existing single-reading requests and recordings remain supported.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
