# Review an existing Mongoose USB capture

Use **USB devices → Open USBPcap…** to inspect a local recording from a known diagnostic session. Select an uncompressed `.pcap` or `.pcapng` file. [Wireshark](https://www.wireshark.org/docs/wsug_html_chunked/ChIOSaveSection.html) saves pcapng by default. Keep the original file and its capture statistics. This works without an attached adapter or a Windows installation. Opening the file sends no commands, leaves the current session alone and gives MCP no access to the USB capture. For a first connection without an existing trace use the [USB inventory check](../MCP.md#first-cable-check-with-claude-persist-for-macos) with the vehicle end disconnected.

USB captures may contain unrelated device traffic, VINs and serial numbers. Keep the original private. The app reads one regular file of up to 32 MiB. It writes exports to new owner-only files and refuses to replace an existing file. Inspect each export before sharing it.

## Interpret the result

Check the USB bus and device numbers, board type, status, firmware, bootloader and number of request/reply pairs. USB bus and device numbers belong to that recording. They cannot establish a product ID, physical adapter identity or revision. The same board reply can come from different hardware. A capture matching the reference type 5, firmware 1.1.16.0 and bootloader 1.1.8.0 does not establish that the user's cable, USB driver or vehicle works.

A single board query with a complete reply can be inspected with or without a preceding echo. **Board query only** means the file contains just those pairs on the selected endpoints. The file may stop before a longer session begins. It cannot establish whether the adapter was disconnected from the vehicle. Neither CAN nor DS2 export is available for this result. See the [serial comparison](serial-board.md).

The importer checks a narrow recording format. A rejection can mean that a capture is incomplete, a command or setting is outside the supported subset, or the adapter returned an error. Preserve the original and the diagnostic report. Do not repair bytes, reorder messages or join incomplete sessions to obtain an export.

### CAN traffic

Choose **Save CAN log…** for eligible single-channel captures. Open the saved file according to the hint in the app.

* For a raw channel use **Session → Open raw CAN**. Review IDs, payloads and recording times in the signal explorer.
* For an ISO 15765 channel use **Session → Open responses**. The reader can reassemble recorded response frames, including a multi-frame VIN reply. Addresses and contents still need independent verification.

The log holds only adapter receive messages. It excludes host requests, transmit confirmations, filter setup and flow-control indications. A filter may have selected a small subset of the bus. Missing traffic cannot establish silence. The channel name is `usbHS` or `usbMS` according to the recorded pin selection. This keeps imported responses separate from native scan routes. Device timestamps are interpreted in microseconds, without adjustment or gap filling. The importer refuses a decreasing counter, including a wrap. It accepts up to 50,000 classic frames of one width on a supported channel. It verifies pins 6/14 at 500 kbit/s or pins 3/11 at 125 kbit/s against the requested adapter settings. These are configuration observations, without electrical validation.

### DS2 fault reads

1. Use a single successful read observed independently on the exact controller. Compare the original diagnostic report and trace. The first request must be identification. The remaining requests must match one supported fault memory read.
2. Select the module and enter the full vehicle VIN **from that report**. Choose **Check labels**. Both labels are supplied by the operator. They cannot be recovered or authenticated from a matching DS2 layout. Several controllers can have similar records.
3. Compare the observed address, expected identification and permitted requests before choosing **Save reference…**. Confirm that the source was a successful independent read. Changing a label or opening another file invalidates the review. Never use a generated test recording as a reference.
4. Save the private JSONL. Use **Session → Open responses** to review it offline. The header records the supplied labels. Subsequent lines contain the original request and received serial chunks, including a possible echo. Time is relative to the first read, using host USB timestamps. It does not measure electrical timing.
5. The file cannot start a scan. A subsequent isolated bench read requires its own reference check and approval in the appropriate [body](body-ds2.md), [heater](ahcm.md) or [parking aid](../TECHNICAL.md#parking-aid-reference) operation. Neither raw USB messages nor arbitrary commands can be replayed.

The **2007–09** methods are BPM, HVAC, LCM, RAIN, SCLM and PAM. The AHCM read is restricted to the 3.6 TDV8. A single supported read can contain up to 18 serial requests. The importer requires a successful channel open, 9600 baud, the pin 8 and even parity requests, matching transmit completions, accepted DS2 replies and clean channel and device closes. A hardware acknowledgement does not verify the actual pin or parity. No real L322 DS2 USB capture was available for validation.

## File and protocol checks

The [container reader](../src/mongoose/trace/records.rs) supports little-endian [pcap 2.4](https://www.ietf.org/archive/id/draft-ietf-opsawg-pcap-08.html) and [pcapng 1.0](https://www.ietf.org/archive/id/draft-ietf-opsawg-pcapng-05.html#section-4) with microsecond or nanosecond timestamps and [USBPcap link type 249](https://desowin.org/usbpcap/captureformat.html). Pcapng needs one section, one interface and Enhanced Packet Blocks. Interface Statistics Blocks are optional. Reported packet drops, link errors, a second interface, truncated packets, invalid block lengths or unsupported blocks prevent export. Missing drop counts cannot prove a lossless capture. The parser compares packet times at their original precision. The constant interface offset cancels for relative times. Names and comments are excluded from exports.

The [USB decoder](../src/mongoose/trace.rs) rejects mixed bulk devices on the target endpoints, partial packets, unmatched USB requests and timestamp reversals. It caps the input at 500,000 records including statistics blocks and 1,024 concurrent USB requests. Only bulk endpoints 01 and 82 supply data. A cancelled empty IN transfer with status C0010000 after successful device close is allowed at the end, as observed in the public recordings.

The decoder pairs submissions and completions, uses outbound submissions and inbound completions, joins split envelopes and separates bundled messages. It checks the [Mongoose framing](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/blob/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/PROTOCOL.md), sequence, opcode, endpoints, status and board consistency across device open. Export requires a single device session from echo and board query through close. Both board replies must match the reference type and both version words. The initial state can be 1 or 2 and the final state must be 1. Other valid adapter sequences can be rejected. This is a consistency check on untrusted input.

The DS2 importer and native serial path share the same ordering check. Before a matching transmit completion, received bytes can only be part of a single exact request echo. The entire echo must eventually match. A stale identification or fault reply that begins early invalidates the read. The capture reader then verifies DS2 length, address, checksum, acceptance and the selected module's request sequence using the existing reference reader.

## Independent comparison

All 21 unmodified Windows [MongoosePro JLR recordings](https://github.com/dgcarr/Mongoose-USB-2-OBDII-Linux-Driver/tree/d146b1ee52cb4dbd1c53301b9a4817f7364f2050/analysis/captures/windows) were checked on the build Mac. A separate packet walk found 44 board replies across 20 files, all with type 5, firmware 1.1.16.0 and bootloader 1.1.8.0. The earlier B1 file at 16:04:35 contained no such reply. The Swift importer accepted 13 sessions and rejected eight, including a 250 kbit/s recording, multi-channel activity and incomplete transfers. Three sessions yielded CAN logs. None qualified as a DS2 reference. Repeated reads of one board do not establish coverage of different adapter revisions.

The B2 recording independently returns firmware for selector 43 and bootloader for selector 42, in that order. The values agree with the little-endian 32-bit words at offsets 36 and 32 of the 180-byte board message, excluding its four-byte envelope. The importer checks the complete B2 sequence and omits the serial from its result. The first cable check sends none of the B2 queries. F1 contains two selector 3 readings, 14,073 and 13,966 mV. Those are adapter indications without an independent voltage measurement.

Six originals have repeatable digest checks.

| Recording | Command pairs | Received CAN frames |
| --- | ---: | ---: |
| B1 open and close, 16:06:45 | 8 | 0 |
| B2 version | 11 | 0 |
| F1 supply | 10 | 0 |
| D1 wildcard pass | 13 | 9,869 |
| E1 OBD supported PIDs | 14 | 1 |
| E2 OBD VIN | 14 | 3 |

The [optional tests](../src/mongoose/trace_tests.rs) verify the six original file digests, the three output digests computed separately from the transfer payloads, and re-import into the session reader. Set `RR_USBPCAP_ROOT` to the external `analysis/captures/windows` directory and run `cargo test --locked --lib mongoose::trace_tests::trace_original_ -- --ignored`. No original USB recording is shipped. CI exercises synthetic files with `cargo test --locked --lib mongoose::trace_tests`, the native driver tests and `out/render --usb-trace`.

### Verify Wireshark imports

On the build Mac the original B1, D1, E1 and E2 files and their Wireshark 4.2.2 conversions gave identical summaries and CAN exports. To repeat, use [editcap](https://www.wireshark.org/docs/man-pages/editcap.html) with `-F pcapng wire.pcap wire.pcapng` in each of the four capture directories. Add `RR_CHECK_PCAPNG=1` to the optional test above. The sources cover board and CAN exchanges on other hardware. The two converted fixtures under `tests/fixtures` are synthetic. CI checks the DS2 reference and CAN log from each format, including Swift file handling and the packaged application.
