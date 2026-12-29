Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**See which diagnostic requests got replies.** Open a complete two-way CAN recording in **Session → Open raw CAN…**. [Recorded exchanges](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/recorded-exchanges.md) links the request and reply frames, identifies matching readbacks and compares their timing with event markers and possible clock changes.

- The Mac app and approved MCP reports give priority to exchanges near events in long recordings.
- The clock example uses synthetic traffic. A separate 2010 heater recording excerpt yielded 72 read pairs. There is no verified 2008 clock-setting command. The reader sends nothing and provides no replay action.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
