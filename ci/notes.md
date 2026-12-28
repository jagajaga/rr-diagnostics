Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Long scans** now cycle adapter command numbers from 255 back to 1. The previous driver sent 256. The fix matched four rollovers in [1,041 recorded reference exchanges](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#command-numbers-and-reply-boundaries). A simulated 2008 inspection exercised 512 commands over a Mac virtual serial port.

**Quick scans and discovery** stop on ambiguous module replies. The driver also rejects stale transmission confirmations and reports uncertain filter removal. Save the original recording and adapter journal if a scan stops.

**Configuration** can compare [raw recordings](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/configuration.md#compare-raw-recordings) in the app or MCP. Two real 2010 recordings support this comparison. Individual settings and applicability to a 2008 diesel remain unverified.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
