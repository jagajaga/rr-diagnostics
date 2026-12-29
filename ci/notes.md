Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Check pressure and airflow scales for each ECU.** On an isolated bench, use **USB devices → Read 29-bit emissions** or **Telemetry → OBD 29-bit**. Both operations now read and recheck applicable scaling settings before accepting a result.

- [How the conversion works](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/obd29.md#pressure-and-airflow) explains the units and how to interpret incomplete recordings. A previous capture may lack the scale checks needed to recover pressure and airflow.
- [MCP results](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/obd29-mcp.md#pressure-and-airflow-scales) distinguish default and ECU-specified scales. Graphs, CSV exports and MCP values include the conversion.
- Tested with synthetic responses and a virtual Mac serial port. No actual scale settings or supported PIDs have been established for the target 2008 TDV8.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
