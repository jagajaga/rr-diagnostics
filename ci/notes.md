Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Restart RR Diagnostics and your AI client after updating.** The app and helper now check that you are reviewing the same USB connection that the helper saw. Older board requests are rejected. If you unplugged or switched the adapter, decline the old request and start a new watch.

- The Mac compares the USB release and configuration before board approval. The connection identifier stays on the Mac.
- The [board replay tests](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#disconnected-board-check) cover both exact 16-byte requests from a public Linux capture and responses from a separate Windows capture.
- [29-bit OBD freeze frames](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-an-obd-freeze-frame) remain available for isolated bench tests.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
