Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Read a VIN over 29-bit OBD.** On an isolated bench, open **USB devices → Read 29-bit OBD VIN**. The app checks that exactly one source advertises a VIN, reads it twice and rechecks the responders before selecting a candidate profile.

- Review the [address and checks](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#29-bit-obd-vin) and compare the result against the vehicle. The [MCP request](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-29-bit-obd-vin) requires separate approval to share the full VIN.
- Fixed interrupted 29-bit telemetry recordings that could retain provisional pressure and airflow values after a failed final check. Reopen the original response log before relying on an earlier export.
- Tested with synthetic replies and a virtual Mac serial port. No actual 2008 TDV8 response has been verified.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
