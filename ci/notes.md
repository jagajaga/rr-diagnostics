Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Review emissions readiness by address.** The [new 29-bit OBD read](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/obd29.md#read-emissions-readiness) shows the lamp request, reported code count, supported monitors and available counters since codes were cleared. Compare the current cycle with the period since clear in Systems, Fault codes or Session.

- MCP can request this read with `readiness29`. The operator approves reading and sharing separately.
- Tested with software responses and a virtual Mac serial port. A completed monitor gives no pass or fail verdict. This operation never clears codes.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
