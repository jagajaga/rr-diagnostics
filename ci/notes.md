Apple Silicon · macOS 14 or newer. Expand the ZIP and move RRDiagnostics.app into Applications before connecting an AI client. This release is signed with Developer ID, notarized by Apple and includes the notarization ticket.

[Setup and MCP connections](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md) · [Vehicle coverage](https://github.com/jagajaga/rr-diagnostics/blob/main/COVERAGE.md)

**In-app updates** are available under RR Diagnostics → Check for Updates… Enable daily checks if desired. Installation requires confirmation. Versions through 0.3.71 need one manual upgrade. Quit the old app and open the new copy from Applications. If the helper was in a temporary location, set up your AI client again and restart it.

**Check firmware startup** is a new local operation in USB devices. Keep the vehicle unplugged. After confirmation it can start the installed firmware and check for a running reply. No firmware image is written. The startup path has been tested with software peers. [Physical board identification and limits](https://github.com/jagajaga/rr-diagnostics/blob/main/docs/serial-board.md).

**Board review** now shows the USB check, any inspection error and the confirmation inside the AI connection panel. Select **USB serial** for a matching callout, then **Review board check…**. Check the code and transport before selecting **Read and share**. Changing the transport or cancelling clears the approval. Keep the vehicle unplugged. The confirmation flow was tested with a synthetic adapter.

**Check the Mac connection before plugging in.** Restart RR Diagnostics and your AI client after installing. Enable **Allow until quit** in **AI connection**. The copied USB request now calls [check_connection](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#check-the-open-app-before-inserting-the-cable) to confirm the running helper reaches a matching app version. This check does not touch USB, open a review or read vehicle data.

For a first cable check, wait for the chat to confirm that the Mac has [saved its starting USB list](https://github.com/jagajaga/rr-diagnostics/blob/main/MCP.md#prepare-a-usb-watch). Then plug in the USB end only. The two calls share one 90-second window. MCP requires two matching observations and rechecks USB identity before forwarding one board request within 60 seconds. A new watch or release cancels the previous observation. Serial and direct USB operations check for one matching adapter and recheck its identity and configuration before starting the handshake.

**Isolated bench only.** The first check is USB identification with the vehicle end disconnected. Firmware, electrical silence, simultaneous reception and module reads still need physical validation. No ECU writes or tuning. [Bench requirements](https://github.com/jagajaga/rr-diagnostics/blob/main/TECHNICAL.md#bounded-can-sessions).
