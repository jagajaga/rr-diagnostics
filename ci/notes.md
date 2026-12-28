Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

The USB watch now waits for two matching observations before suggesting a board check. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Session** compares [recorded I-bus time inputs and display readings](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#i-bus-recordings). These are BMW reference layouts. Clock control on the L322 remains unverified.

[DS2 requests](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-ds2-fault-read) for the auxiliary heater, parking aid and body controllers still require a matching independent reference and two approvals on the Mac.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
