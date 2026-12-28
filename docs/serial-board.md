# First board read over USB serial

The [first cable check](../MCP.md#first-cable-check-with-claude-persist-for-macos) starts with USB inventory. If you choose USB serial and approve the optional check, the Mac sends one board request over the serial port. Leave the vehicle end disconnected.

## Independent recording

The [JLR Scanner transport report](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/F1_MONGOOSE_TRANSPORT.md#physical-acceptance) describes a Windows USB-only session with one 16-byte request and a 184-byte reply. The report treats the reply body as opaque. Using [a separate field layout](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/PROTOCOL.md#L366-L395), RR Diagnostics reads board type 5, status 2, firmware 1.1.16.0 and bootloader 1.1.8.0 from that reply. The disconnected check stops there, including when status is 2.

The [serial tests](../src/mongoose/serial.rs) passed on an Apple Silicon Mac using a pseudo-terminal. The two driver functions used for local identification and approved board reads each sent the exact published request once, with sequence 1 and no echo. Both decoded the split reply. A timed read at the peer checks for extra bytes because a queue length check immediately after a write missed an injected byte on macOS. Synthetic replies exercise a bad verifier, both routing words, opcode, response flag, each sequence byte and failure status. Each failed without a retry.

This verifies serial framing and parsing only. A pseudo-terminal bypasses USB enumeration, accessory approval, physical port configuration and cable firmware. The target V168 adapter and L322 remain unverified.

## Repeat the offline test

Save the original [hex file](https://raw.githubusercontent.com/Oleg-mk/jlr-scanner/a8148bd628215323a26d48229b248b5a73d80881/crates/mongoose-jlr/tests/fixtures/board_info_response.hex) outside the repository. Treat board replies as potentially identifying. The optional test checks the source file's SHA-256 before decoding it. The app and test suite include no copy of that file.

```sh
RR_SERIAL_BOARD_HEX=/path/to/board_info_response.hex \
  cargo test --locked --lib mongoose::serial::tests -- --include-ignored
```
