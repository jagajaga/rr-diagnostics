Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Systems → Faults & snapshots** collects up to 32 explicitly indexed records from a single candidate ECU on an isolated bench. Operator approval and a fresh VIN match are required. The reader repeats the fault list and index, then reports any missing records or changed replies. [How to review a collection](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/snapshots.md)

**MCP** compares recorded snapshot data and status separately when both collections pass the consistency checks and share a VIN, source and status mask. The helper cannot start a collection or clear faults.

Tested with a software adapter, synthetic ECU responses and an independent UDS parser. No physical Mongoose or L322 has been validated. Compatibility, clock setting and driver display changes remain unverified.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
