Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**AI connection → Copy USB request** now supports Codex, Claude-Persist, Cursor, Claude Desktop and VS Code. Use the USB watch with the vehicle end disconnected. For a matching adapter the client can ask for a one-time firmware check. Compare the code, choose the transport and approve the read on the Mac. [First connection guide](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#optional-board-check-with-any-supported-client)

The board request never shares a vehicle log or the adapter serial number. The firmware reader was checked against recorded Mongoose USB replies and a software peer. No physical V168 adapter or L322 has been validated. Clock setting and driver display changes remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
