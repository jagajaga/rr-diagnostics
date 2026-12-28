Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Code index → Services** now searches conditions, symptoms and fault subtypes. Expand a service to check engine conflicts and see which equipment or session conditions still need verification. The [original XML comparison](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#service-references) covered 573 rules and 1,539 links.

Use **Code index → Fault codes → Update library…** with your original SDD 169 installer. Review [MCP library sharing](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#check-service-conditions) before updating and restart the client afterwards. Service lookup is read-only. This release adds no calibration or actuator commands.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
