# Compare L322 suspension measurements

**Configuration → Ride height** compares workshop observations for 2006–09 L322 profiles. It has no connection to the suspension controller. GAP has retired the manual calculation in favour of guided calibration. Use the applicable guided service for actual adjustments. A low residual cannot certify a safe or correctly calibrated vehicle.

## Enter a set of paired readings

Use existing records from a qualified workshop. Verify the readings were taken at settled standard height on level ground with correctly inflated tyres, wheels straight and no extra load or occupant weight. Each physical measurement must be paired with the current ECU reading for that same corner and time. Measurements from different suspension states can give a false discrepancy.

- **Wheel centre to arch** is the vertical distance from the wheel centre to the lower arch edge in whole millimetres. Use the left and right sides of the car as viewed facing forward.
- **ECU height** is the controller's current indicated height in whole millimetres, which can be negative. Do not enter a raw voltage, sensor count, calibration constant or the nominal height in this column.
- **From baseline** compares the physical measurement with 493 mm at the front or 483 mm at the rear. These are the [GAP dimensions, p. 102](https://device.report/m/ab94c030a45ae6cf673e845e3e89e7f89b375ce4b96aeddddc838e3406321b73.pdf#page=102). Confirm the applicable vehicle specification.

The comparison uses the [2006–09 L322 worksheet, pp. 20–24](https://www.fullfatrr.com/gallery/albums/userpics/10672/IIDToolV2.18.05-RR06.pdf#page=20) and [GAP manual v40, pp. 103–106](https://device.report/m/ab94c030a45ae6cf673e845e3e89e7f89b375ce4b96aeddddc838e3406321b73.pdf#page=103). For each axle it subtracts the measured left-minus-right difference from the ECU left-minus-right difference. This signed residual is the change term in the historical left-side calculation. The manual's comparison uses magnitude strictly below 3 mm. Exactly 3 mm is outside it. A common error on both sides cancels, so inspect the absolute offsets as well.

Use **Save report…** to keep the inputs and results. Compare a repeat set and any independently recorded post-service measurements. Switching profiles clears the form. It never writes a setting, computes a new sensor constant, selects a calibration mode or shares the form through the session relay.

## MCP

The read-only tool `compare_heights` accepts four values per array in front left, front right, rear left, rear right order. It runs the [same calculation](../src/suspension.rs) as the Mac. The numbers below are synthetic test values.

```json
{"year":2008,"measured_mm":[491,495,480,486],"indicated_mm":[-3,-1,-1,2]}
```

The front residual is +2 mm. The rear residual is +3 mm. Only the front satisfies the historical comparison. No vehicle conclusion follows from this example.
