# Find a brief clock or display event

In **Signal explorer**, choose **Compare events…**. Use `compare_events` on an approved raw CAN recording when a value might appear only once. The existing [clock and display tools](../MCP.md#compare-labels-on-the-driver-display) test for consistent observations. This separate search allows unrelated traffic on the same identifier and silence from that identifier during a control. It returns evidence about timing and byte positions. **It cannot set a clock, change a display or establish that a message is safe to send.**

## Select observations

Open a clean, timestamped candump recording or completed dual CAN recording and approve access in the app. A local helper launched with `--raw` also works. The tool takes no path, device, destination, command or permission parameter. Use times in seconds on the recording clock, synchronized with an independent record of the visible display. Avoid selecting events from matches found in the CAN file itself.

For a clock, mark the times when a chosen value was accepted. Use separate observations for the hands and the digital indication. Keep the date and format fixed. The [2008 handbook, pp. 322–323](https://www.notice-facile.com/en/manual/1411563/land%2Brover%2Brange-2008) links the 12/24-hour preference to date order. Compare a cancelled edit as a control. For display text, mark the onset of a visible label, a version and an exit indication where already observed. Record a button-only or idle control with none of the labels present. The [legacy GAP manual, pp. 7 and 14](https://www.gap-diagnostic.com/wordpress/web-ajax/download.php?f=EASControlV2.15.01-RR06.pdf#page=14) describes scrolling and a version screen. Stored trip fields and a temporary overlay require separate evidence.

For each query give 5 to 16 ordered observations with disjoint windows. Choose a radius of 50 to 2,000 milliseconds. Include an empty value for a negative control and return to one value after a different one. For `display`, supply at least three distinct labels of 3 to 32 printable ASCII characters without outer spaces. No label may be the full prefix of another. For `clock`, use 24-hour `HH:MM` values including three distinct minute numbers.

Synthetic arguments for `compare_events` from the [MCP test](../tests/mcp.py)

```json
{
  "kind": "display",
  "radius_ms": 100,
  "observations": [
    {"seconds": 1, "value": ""},
    {"seconds": 2, "value": "ONE"},
    {"seconds": 3, "value": "TWO"},
    {"seconds": 4, "value": "SIX"},
    {"seconds": 5, "value": "ONE"}
  ]
}
```

## Read the result

- A separate recurring identifier on the same bus must span all windows, including the intervals between them. The largest allowed gap is half the search radius or 50 ms, whichever is smaller. This is an analysis filter. Even a continuous witness cannot prove that the recording is lossless.
- The [reader](../src/capture/events.rs) compares raw CAN and a separate hypothesis using complete normal-address ISO-TP messages up to 64 bytes inside each window. It tests ASCII labels or the existing clock encodings, including binary or BCD hour and minute in either order and ASCII time. Source, identifier width, encoding and byte position must agree through every positive event.
- A candidate needs at least one match per positive window. A different observed value at the same offset and encoding vetoes that window. Any observed value there in a control vetoes the candidate. Unrelated messages can remain.
- The result lists up to 20 candidates and the total count. Each gives the source, independent witness, zero-based byte index, format, transport hypothesis and ordered window results. `messages` counts all messages there, `matches` counts hits and `first_seconds` is the first matching frame time or ISO-TP completion time. A silent control has zero messages. No raw payload is returned.

A periodic report may also match. Several interpretations can describe the same frames. A constant hour leaves hour encoding untested. Repeat independently and retain negative results. Missing matches can reflect a different encoding, a locally stored message, an incomplete recording or a route outside the recorded buses. Never replay a candidate. The [automated tests](../src/capture/events.rs) use synthetic traffic. Actual L322 behavior remains unverified.
