Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This build is ad hoc signed and has no Apple notarization.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**Keep a private copy of the original files.** Use **Archives** to encrypt an open session log, SDD summary or both. Pairing checks the full VIN. Each save creates a new file.

- Keep your password separately. Unlock the archive and test extraction into a private folder. The extracted files are unencrypted.
- The [archive guide](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/archives.md) explains verification, independent file recovery and what a 2008 L322 would need for rollback.
- Tested with synthetic inputs. These files preserve evidence for comparison. They cannot restore ECU software or vehicle settings.

For a first cable check, start the 90-second USB watch before plugging the adapter into the Mac. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
