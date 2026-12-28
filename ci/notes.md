Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Mongoose startup** now waits for a matching running board after starting installed firmware. Stop can interrupt startup in cancellable sessions. Unexpected replies abort the attempt. The disconnected identification check never starts firmware. [Timing evidence and test limits](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#firmware-startup).

**Telemetry → SDD** now includes three additional candidate readings for the 2008 TDV8. The two transfer-case fields and parking-brake current field show [unsigned raw counts](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#unscaled-monitor-readings). Physical units and live support remain unverified. Both the Mac app and MCP helper check that a returned measurement matches the approved vehicle profile, source and read order.

**Restart RR Diagnostics and your AI client after updating.** The approved board check now reports the firmware and bootloader versions from one reply. Older helpers cannot start that check. The [USB recording reader](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/usb-traces.md) checks both versions before export and can compare recorded version queries and connector readings offline.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Session** compares [recorded I-bus time inputs and display readings](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#i-bus-recordings). These are BMW reference layouts. Clock control on the L322 remains unverified.

[DS2 requests](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#request-a-ds2-fault-read) for the auxiliary heater, parking aid and body controllers still require a matching independent reference and two approvals on the Mac.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
