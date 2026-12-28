Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**USB devices → Detailed two-bus scan** collects fault codes, indexed snapshots and ECU part numbers in one approved session on isolated test buses. Review [which modules qualify](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#detailed-two-bus-scan). The original quick scan remains available.

AI clients can ask for a detailed scan with `request_session` and action `inspection`. Approve the read and sharing separately. Use [module_evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#review-a-detailed-scan) to page through each source and retrieve complete stored payloads. Tested with simulated CAN responses and a virtual Mac serial port. Clock setting and driver display changes remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
