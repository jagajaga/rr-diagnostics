Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**USB devices → Scan media modules** adds a separate 2010–12 L322 bench test. Review [the audio gateway and ten optional MS-CAN addresses](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#media-module-scan) before confirming. Each fault read requires that module’s matching VIN. Open Systems to distinguish an empty list, a refusal and a missing reply.

AI clients can request [a media scan](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#review-a-media-scan) with `request_session` and action `media`. Running the scan and sharing its log require separate approvals.

Tested with simulated replies and a virtual Mac serial port. The 2008 TDV8 uses different addresses. Earlier media scans, optical ring tests, clock setting and driver display changes remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
