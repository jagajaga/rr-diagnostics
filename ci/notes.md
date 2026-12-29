Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Record 29-bit OBD telemetry on an isolated bench.** Choose **Telemetry → OBD 29-bit** and review the plan on the Mac. The recorder asks for advertised signals in repeated rounds, plots each source separately and rechecks the support masks.

- [Read plan and limits](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/obd29.md#record-repeated-readings) cover up to 36 data requests, export, incomplete recordings and pressure units.
- [MCP clients](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-29-bit-obd-telemetry) can request this recording with `telemetry29`. Review the results before approving sharing. Restart the app and client after updating.
- Tested with synthetic responses and a virtual Mac serial port. Addressing, timing, scales and supported signals on the 2008 TDV8 remain unverified.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
