Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**USB devices → Open USBPcap…** inspects [existing Mongoose recordings](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/usb-traces.md) on your Mac. Review board information, save received CAN frames or extract a supported DS2 read after checking the original report. The USB capture stays separate from the current session and MCP.

The native driver now rejects serial replies that begin before transmission confirmation. The importer was checked against four public Mongoose recordings. DS2 extraction was tested with software peers only.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
