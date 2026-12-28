Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Systems** now shows [ECU part numbers](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/module-parts.md) from recorded responses. Search by part or module, inspect the original bytes and review conflicting replies. A targeted bench read requires operator approval and a fresh VIN match.

Recording analysis also recognizes F122, F125 and F126 from a published L322 report. These three identifiers add no USB requests.

**MCP** compares part bytes between eligible scans and separates conflicts from missing replies. The two tools with no arguments reject unknown fields.

Tested with a software adapter, synthetic ECU responses and an independent UDS parser. No physical Mongoose or L322 has been validated. Compatibility, clock setting and driver display changes remain unverified.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
