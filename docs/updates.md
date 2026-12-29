# Updates for RR Diagnostics

Install the [release ZIP](https://github.com/jagajaga/rr-diagnostics/releases/latest/download/RRDiagnostics-arm64.zip) in Applications once. Quit the old app first. An active helper can keep a temporary copy in use. Close the AI client before replacing that copy. If the app moved, run **AI connection → Set up** for that client from Applications. Restart the client to load the updated helper.

Choose **RR Diagnostics → Check for Updates…**. Sparkle checks the signed [release feed](https://github.com/jagajaga/rr-diagnostics/releases/latest/download/appcast.xml). Optional daily checks use GitHub over HTTPS. The updater does not send captures or vehicle identifiers. It verifies the feed, bundle identifier and archive signature before extraction. It asks before installing. A check or relaunch waits for active operations, unsaved recordings and AI requests to finish. A restart ends **Allow until quit**.

For an error opening the old copy, quit RR Diagnostics and its AI client. Open only the verified Applications copy. Leave the USB adapter disconnected throughout an update. After restarting, use [the connection check](../MCP.md#check-the-open-app-before-inserting-the-cable).

## Release workflow

A push to main runs the dedicated Apple Silicon builder. The regular build uses a pinned [Sparkle](https://sparkle-project.org/documentation/) distribution. Local builds use ad hoc signing. Release automation uses a separate signing process on the build Mac. Only the runner can submit the three build outputs. The signer checks the active main workflow and uses its own app template and pinned Sparkle copy. It never runs uploaded executables. The app, rr-mcp helper, framework and nested tools receive timestamped Developer ID signatures and hardened runtime. Apple's accepted ticket is stapled before signing the final ZIP and feed.

The runner requires successful signature, notarization, Gatekeeper, version and package checks. It also checks that changing either the feed or archive fails verification. The ZIP, checksum and signed appcast ship together in the same GitHub release. Any failed check stops publication. Retry the failed workflow after resolving a signing or service error.

## Builder maintenance

The signing keychain and Apple notary profile belong to the deployment account. Configure the keychain, unlock file and notary profile in the private builder environment referenced in [the signer](../ci/sign_release.py). Keep the app's Ed25519 secret in the signing account's private directory, backed up securely outside the checkout. Its public half must match SUPublicEDKey. Keep the same signing identity and update key across releases. Follow [Sparkle's key rotation guidance](https://sparkle-project.org/documentation/) before changing trust settings.

After reviewing any template, certificate or Sparkle version changes, an administrator on hq-mac reinstalls the fixed [signing service](../ci/install-signer.sh) outside the runner checkout. The service runs on inbox changes and exits after returning the signed artifacts. The CI account has no signing credentials. The signing log is local to the deployment account under /Library/RRDiagnostics/Signing. The operator can stop the service with `sudo launchctl bootout system/io.github.jagajaga.rr-sign`. Releases will then wait for the service and fail closed.

Use a separate macOS security session for the launch daemon. The deployment account's search list must include its signing keychain. The system keychain needs the public [Apple Developer ID G2 intermediate](https://www.apple.com/certificateauthority/) for background signing. Verify its chain to Apple's existing root before importing it. Leave macOS trust settings unchanged. Test a timestamped signature from the launch daemon context after any keychain change. An SSH-only signing test can miss failures in the background security session.
