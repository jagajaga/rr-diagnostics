Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Configuration** opens an [SDD configuration summary](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/configuration.md). Search active values and filter differences and missing data separately. Opening the file leaves the vehicle unchanged.

**AI connection** can share the exact file you reviewed. The new [list_configuration tool](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#review-a-configuration-summary) requires explicit setup. Clear the grant in setup and restart the client to revoke access.

The tests used synthetic settings based on SDD 169 templates. No real L322 summary, vehicle or physical adapter has been validated. Clock and driver display changes remain unavailable.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
