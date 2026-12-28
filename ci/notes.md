Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Webasto** now recognizes labelled 2007–09 3.6 TDV8 DS2 recordings and separately analyzes later CAN heater exchanges. The DS2 checks use synthetic data. Two 2010 recordings supplied the CAN test and negative control. The status interpretations disagree on 28 of 128 readings. No flame verdict, live heater read, reset or activation. [Heater guide](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/ahcm.md)

**Clock and OBD** adds recorded calendar detection, independent time comparison through MCP, and an experimental simultaneous CAN recorder with markers. Mongoose tests used a software peer. No verified physical capture or clock correction on the 2008 car. [Socket-only evidence](https://github.com/jagajaga/rr-diagnostics/blob/main/reports/L322%20clock%20through%20OBD%20alone.md)

**Code index** adds 212 service references across four year groups. Update an older library to see Services. For a 2008 TDV8, search Webasto or AHCM for 45 local heater codes, and ABS for the VDM entries. The reference library cannot run procedures.

**Session and MCP** preserve selected scan warnings when reopening or sharing new response recordings. The helper has 18 tools including list_services and compare_clock. The installer and private index are excluded.

The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
