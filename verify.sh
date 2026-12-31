#!/bin/bash
set -eu
dest=$(mktemp -d)
trap 'rm -rf "$dest"' EXIT
ditto -x -k out/RRDiagnostics-arm64.zip "$dest"
app="$dest/RRDiagnostics.app"
codesign --verify --strict "$app"
lipo -verify_arch arm64 "$app/Contents/MacOS/RRDiagnostics"
# Every fixture gets a separate process and its own environment. macOS ships
# Bash 3, so track each PID explicitly rather than relying on wait -n.
workers=${RR_PACKAGE_WORKERS:-1}
case "$workers" in 1|2|3|4) ;; *) exit 2 ;; esac
pending=0
failed=0
drain_checks() {
  local pid
  local index
  for ((index=0; index<pending; index++)); do
    pid=${pids[$index]}
    if ! wait "$pid"; then
      echo "Package check failed on verify.sh line ${lines[$index]} (process $pid)" >&2
      failed=1
    fi
  done
  pending=0
}
check_package() {
  "$app/Contents/MacOS/RRDiagnostics" --verify-package &
  pids[$pending]=$!
  lines[$pending]=${BASH_LINENO[0]}
  pending=$((pending + 1))
  if (( pending == workers )); then
    drain_checks
    test "$failed" = 0
  fi
}
RR_DIAGNOSTICS_SCREENSHOTS="$PWD/out" check_package
RR_VERIFY_DASHBOARD=progress check_package
RR_IBUS_CLOCK_FIXTURE="$PWD/tests/fixtures/ibus-clock.csv" check_package
for screen in Systems "Fault codes"; do
  RR_SCREEN="$screen" RR_SURVEY_FIXTURE="$PWD/tests/survey.log" check_package
done
RR_TIMELINE_IDLE=1 check_package
RR_TIMELINE_REQUEST=1 check_package
RR_TIMELINE_REVIEW=1 check_package
RR_MEDIA_FIXTURE="$PWD/tests/fixtures/media.log" check_package
RR_MEDIA_REQUEST=1 check_package
RR_MEDIA_EARLY=1 RR_SCREEN="USB devices" RR_OPERATION=media check_package
RR_INSPECTION_FIXTURE="$PWD/tests/fixtures/inspection.log" check_package
RR_ADDRESS_FIXTURE="$PWD/tests/fixtures/address.log" check_package
RR_ADDRESS_TABLE=1 RR_ADDRESS_FIXTURE="$PWD/tests/fixtures/address.log" check_package
RR_ADDRESS_REQUEST=1 check_package
for action in parts archive; do
  RR_MODULE_REQUEST="$action" RR_MODULE_REFERENCE="$PWD/tests/fixtures/parts.log" check_package
done
RR_INSPECTION_REQUEST=1 check_package
RR_IDENTIFY_REQUEST=1 check_package
RR_BOARD_REQUEST=1 check_package
RR_CODEX_VIEW=1 RR_BOARD_REQUEST=1 check_package
RR_ADAPTER_SETUP=1 RR_BOARD_REQUEST=1 check_package
RR_ARCHIVE_FIXTURE="$PWD/tests/fixtures/archive.log" check_package
RR_PARTS_FIXTURE="$PWD/tests/fixtures/parts.log" check_package
RR_FREEZE29_FIXTURE="$PWD/tests/fixtures/freeze29.log" check_package
RR_CAL29_FIXTURE="$PWD/tests/fixtures/cal29.log" check_package
RR_VIN29_FIXTURE="$PWD/tests/fixtures/vin29.log" check_package
RR_FREEZE29_REQUEST=1 check_package
RR_CAL29_FIXTURE="$PWD/tests/fixtures/cal29.log" RR_CONFIGURATION_VIEW=factory check_package
RR_CALIBRATION_FIXTURE="$PWD/tests/fixtures/obd-calibration.log" check_package
RR_DS2_REQUEST=heater check_package
RR_DS2_REQUEST=parking check_package
# Only in the non-interactive package check. No adapter is opened.
sed 's/"synthetic"/"reference"/' tests/fixtures/body.jsonl > "$dest/test-only.jsonl"
RR_DS2_REQUEST=body RR_DS2_REFERENCE="$dest/test-only.jsonl" check_package
RR_FAULT29_REQUEST=1 check_package
for screen in Session "Fault codes"; do
  RR_SCREEN="$screen" RR_FAULT29_FIXTURE="$PWD/tests/fixtures/fault29.log" check_package
done
RR_OBD29_REQUEST=1 check_package
RR_CAL29_REQUEST=1 check_package
RR_READINESS29_REQUEST=1 check_package
RR_READINESS29_FIXTURE="$PWD/tests/fixtures/readiness29.log" check_package
RR_VIN29_REQUEST=1 check_package
for view in empty current verified; do
  RR_ARCHIVE="$view" check_package
done
RR_CALIBRATION_REQUEST=1 check_package
RR_OBD_FREEZE_FIXTURE="$PWD/tests/fixtures/obd-freeze.log" check_package
RR_TELEMETRY29_FIXTURE="$PWD/tests/fixtures/telemetry29.log" check_package
RR_TELEMETRY29_PARTIAL=1 RR_TELEMETRY29_FIXTURE="$PWD/tests/fixtures/telemetry29.log" check_package
RR_SCALE11_FIXTURE="$PWD/tests/fixtures/scale11.log" check_package
RR_SCALE11_PARTIAL=1 RR_SCALE11_FIXTURE="$PWD/tests/fixtures/scale11.log" check_package
RR_SCALE29_FIXTURE="$PWD/tests/fixtures/scale29.log" check_package
RR_TELEMETRY29_REQUEST=1 check_package
RR_TELEMETRY_REQUEST=1 check_package
RR_FREEZE_REQUEST=1 check_package
RR_EXTENDED_REVIEW_FIXTURE="$PWD/tests/survey.log" check_package
RR_EXTENDED_FIXTURE="$PWD/tests/fixtures/extended.log" check_package
RR_SNAPSHOT_FIXTURE="$PWD/tests/fixtures/snapshot.log" check_package
sed 's/401#0415/401#04FF/g' tests/fixtures/configuration-can.log > "$dest/changed.log"
RR_BROADCAST_FIXTURE="$PWD/tests/fixtures/configuration-can.log" RR_BROADCAST_COMPARE="$dest/changed.log" check_package
for view in factory heights paired; do
  RR_CONFIGURATION_VIEW="$view" check_package
done
RR_EVENT_FIXTURE="$PWD/tests/fixtures/events.log" RR_EVENT_OPEN=1 check_package
RR_EVENT_FIXTURE="$PWD/tests/fixtures/events.log" RR_EVENT_OPEN=1 RR_EVENT_CLOCK=1 check_package
RR_CCF_PAIR=1 check_package
RR_MCP_VIEW=1 check_package
RR_CCF_PAIR=1 RR_MCP_VIEW=1 check_package
RR_CCF_FIXTURE="$PWD/tests/fixtures/ccf.xml" check_package
for screen in Session Systems "Fault codes"; do
  RR_SCREEN="$screen" RR_BODY_FIXTURE="$PWD/tests/fixtures/body.jsonl" check_package
done
for ext in pcap pcapng; do
  RR_USB_CAN="$PWD/tests/fixtures/can-usb.$ext" check_package
  RR_USB_TRACE="$PWD/tests/fixtures/body-usb.$ext" check_package
done
RR_HEATER_FIXTURE="$PWD/tests/fixtures/ahcm.jsonl" check_package
RR_CLIP_FIXTURE="$PWD/tests/timeline.csv" check_package
RR_EXCHANGES_FIXTURE="$PWD/tests/fixtures/exchanges.csv" check_package
RR_CLOCK_STEP_FIXTURE="$PWD/tests/fixtures/clockstep.csv" check_package
for operation in readiness29 freeze29 vin29 cal29 fault29 obd29 calibration media address inspection identify startup pin8 parking heater body timeline; do
  RR_SCREEN="USB devices" RR_OPERATION="$operation" check_package
done
RR_SDD_MONITOR="" check_package
RR_TELEMETRY_FIXTURE="$PWD/tests/fixtures/obd-telemetry.log" check_package
RR_TELEMETRY_FIXTURE="$PWD/tests/sample.log" check_package

# This optional check needs a private verified SDD cache on the build Mac.
if [[ -n "${RR_SWITCH_TEST_INDEX:-}" ]]; then
  for single in 0 1; do
    mkdir -p "$dest/switches-$single"
    RR_SDD_TEST_INDEX="$RR_SWITCH_TEST_INDEX" RR_MONITOR_SINGLE="$single" RR_MONITOR_LOG="$PWD/tests/fixtures/switches.log" \
      RR_DIAGNOSTICS_SCREENSHOTS="$dest/switches-$single" check_package
  done
fi
drain_checks
test "$failed" = 0
shasum -a 256 out/RRDiagnostics-arm64.zip
