# First board read over USB serial

The [first cable check](../MCP.md#first-cable-check-with-claude-persist-for-macos) starts with USB inventory. If you choose USB serial and approve the optional check, the Mac sends one board request over the serial port. Leave the vehicle end disconnected.

## Physical adapter observation

RR Diagnostics 0.3.73 on macOS identified one physical JLR adapter over USB serial. The initial USB watch found one matching serial port. A separate local approval returned the following board information with no vehicle recording attached.

| Field | Observed value |
| --- | --- |
| USB ID and device release | 18E1:0104 · 0110 |
| Board type | 5 |
| State | 2 (bootloader) |
| Installed firmware | 1.1.16.0 |
| Bootloader | 1.1.8.0 |

In a separate operator-reported check with RR Diagnostics 0.3.75, Direct USB could not claim interface 0 exclusively (0xe00002c5). No control request was sent. USB serial started the installed firmware and returned state 1 with a nonzero tick after 102 ms. The reported board type and both versions matched the table. The separate pin 8 check acknowledged selection and the 9600 8E1 request. No diagnostic payload was sent. The operator reported the app output. There is no independent electrical trace of these steps.

Check each adapter independently. The SDD version on a listing does not identify a board revision. Neither this observation nor an accepted serial setting verifies parity, pin routing or any vehicle module.

## One guided check

The [guided MCP request](../MCP.md#one-approval-for-a-disconnected-adapter) uses USB serial. Leave the vehicle end disconnected throughout. The combined sequence has been tested on virtual Mac serial ports. Only the individual observations above have been reported on a physical adapter.

The app checks the board, starts its installed firmware if needed and requires a running tick. It then requests pin 8 setup, HS listen mode at 500 kbit/s on pins 6/14 and MS listen mode at 125 kbit/s on pins 3/11, one channel at a time. Each CAN channel gets separate 11-bit and 29-bit pass filters. The app removes the filters in reverse order and closes each channel. It stops on a failed stage, unsolicited traffic during a command or uncertain cleanup. Keep the vehicle unplugged after any result. No diagnostic transmit command is allowed.

The [independent filter experiments](https://github.com/Oleg-mk/jlr-scanner/blob/11f3ad31ce0527a4ea74596f9aa6a931046c83fe/docs/adr/ADR-0043-one-pass-filter-on-every-can-channel-before-it-listens.md) are evidence about adapter commands. Acknowledgements and a zero frame count cannot establish reception or electrical silence.

### Before connecting to a vehicle

On an isolated, powered test bus, a qualified operator needs a known source and independent instrumentation. Record the adapter revision, channel, pin pair, rate and reference trace. Use **USB devices → Record CAN traffic** to compare known 11-bit and 29-bit traffic on each route. Verify actual frame IDs, data, timing, separation between buses and behavior on disconnection. Independently check for transmitted frames, ACKs and error signaling throughout startup, operation and close. A receive log alone cannot prove silence. Stop on any mismatch. Pin 8 needs a separate electrical check and a matching independent controller recording. Follow the [hardware evidence requirements](../TECHNICAL.md#hardware-evidence-needed) before planning a vehicle read.

## Check firmware startup

Keep the vehicle end disconnected. In **USB devices**, choose **Check firmware startup**, select **USB serial**, then **Review and run…**. Confirm only after checking that the adapter is isolated. The ordinary board read and the MCP board request never trigger startup.

The test checks the board and both version fields. For a matching bootloader with zero tick, it asks the adapter to start the firmware already installed. No image is written. A successful response must identify the same board in state 1 with a nonzero tick. The result reports the time from the first board reply. A warm adapter skips the start request. The test ends before the device-open command, voltage query, or channel selection. A missing reply or identity change ends the attempt without another start command. Save the result and investigate any incomplete session before continuing.

The [underlying sequence](../TECHNICAL.md#firmware-startup) follows independent captures. Automated tests use software peers and a macOS virtual serial port. Electrical silence requires independent measurement.

## Independent recording

The [JLR Scanner transport report](https://github.com/Oleg-mk/jlr-scanner/blob/a8148bd628215323a26d48229b248b5a73d80881/docs/F1_MONGOOSE_TRANSPORT.md#physical-acceptance) describes a Windows USB-only session with one 16-byte request and a 184-byte reply. The report treats the reply body as opaque. Using [a separate field layout](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/PROTOCOL.md#L366-L395), RR Diagnostics reads board type 5, status 2, firmware 1.1.16.0 and bootloader 1.1.8.0 from that reply. The disconnected check stops there, including when status is 2.

The [serial tests](../src/mongoose/serial.rs) passed on an Apple Silicon Mac using a pseudo-terminal. The two driver functions used for local identification and approved board reads each sent the exact published request once, with sequence 1 and no echo. Both decoded the split reply. A timed read at the peer checks for extra bytes because a queue length check immediately after a write missed an injected byte on macOS. Synthetic replies exercise a bad verifier, both routing words, opcode, response flag, each sequence byte and failure status. Each failed without a retry.

This verifies serial framing and parsing only. A pseudo-terminal bypasses USB enumeration, accessory approval, physical port configuration and cable firmware. The physical board observation above is separate from these tests.

## Repeat the offline test

Save the original [hex file](https://raw.githubusercontent.com/Oleg-mk/jlr-scanner/a8148bd628215323a26d48229b248b5a73d80881/crates/mongoose-jlr/tests/fixtures/board_info_response.hex) outside the repository. Treat board replies as potentially identifying. The optional test checks the source file's SHA-256 before decoding it. The app and test suite include no copy of that file.

```sh
RR_SERIAL_BOARD_HEX=/path/to/board_info_response.hex \
  cargo test --locked --lib mongoose::serial::tests -- --include-ignored
```
