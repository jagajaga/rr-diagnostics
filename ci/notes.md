Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Compare two SDD summaries.** Open the earlier XML in **Configuration → SDD summary** and choose **Compare…** for the later file. The app checks the complete VIN and active source before comparing values. Review the [source warnings and limits](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/configuration.md#compare-two-session-summaries) before drawing conclusions.

- The comparison distinguishes raw differences, display changes, unavailable values and source mismatches. Tested with synthetic summaries.
- The [MCP comparison tool](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#compare-two-configuration-summaries) requires separate approval for the second file. Restart RR Diagnostics and your AI client after updating.
- This is an offline review. A file difference cannot confirm that a vehicle accepted a write.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
