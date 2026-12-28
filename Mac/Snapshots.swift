import SwiftUI

struct SnapshotApproval {
  let fault: Fault
  let revision: UUID
  let year: UInt16
  let engine: String
  let serial: Bool
  let details: String
  var warning: String {
    (serial ? "USB serial" : "Direct USB") + " · \(year) · \(engine)\n\n"
      + details + "\n\nClose other adapter tools first. The new recording replaces the open session."
  }
}

extension FreezeFrame {
  var hex: String { data.map { String(format: "%02X", $0) }.joined(separator: " ") }
  var header: String {
    String(format: "Record %02X · Status %02X", record, status)
      + " · \(count) " + (count == 1 ? "identifier" : "identifiers")
  }
}

extension Session {
  // A stored fault record is independent of the current telemetry stream.
  func cleanSnapshotSource(_ source: String) -> Bool {
    guard !raw, let capture, vehicleMatches, capture.vins.count == 1,
      sourceIndex.uds[source]?.vinReply == true,
      sourceIndex.uds[source]?.moduleCandidate != nil, sourceIndex.warnings.isEmpty,
      captureWarning == nil, !capture.truncated, capture.damaged == 0,
      capture.skipped == 0, capture.sequenceGaps == 0,
      capture.scanOutcome?.cleanupUncertain != true, capture.scanOutcome?.incomplete != true
    else { return false }
    return true
  }

  func storedReadings(_ frame: FreezeFrame) -> [Reading] {
    guard let sdd, cleanSnapshotSource(frame.source), let vin = capture?.vins.first
    else { return [] }
    return sdd.freezeValues(vin: vin, frame: frame)
  }

  func snapshotLines(_ frames: [FreezeFrame]) -> [String] {
    guard !frames.isEmpty else { return [] }
    var lines = ["", "Stored fault snapshots · 59 04 · Response times in the log"]
    for (i, frame) in frames.enumerated() {
      lines.append(
        frame.source + " · " + frame.code + " · " + frame.header
          + String(format: " · %.6f s", frame.time))
      lines.append(frame.hex)
      if i < 20 {
        let readings = storedReadings(frame)
        if readings.isEmpty { lines.append("Stored values unknown") }
        lines += readings.map { "SDD candidate · \($0.signal) · \($0.value)" }
      }
    }
    if frames.count > 20 { lines.append("Conversions limited to the first 20 records.") }
    return lines
  }
}

struct SnapshotRecords: View {
  @ObservedObject var s: Session
  let source: String
  var code: String?
  var body: some View {
    let frames = (s.capture?.freezeFrames ?? []).filter {
      $0.source == source && (code == nil || $0.code == code)
    }
    ForEach(frames.prefix(20).indices, id: \.self) { i in
      let frame = frames[i]
      let readings = s.storedReadings(frame)
      VStack(alignment: .leading, spacing: 8) {
        HStack {
          Text("Stored snapshot").font(.headline)
          Spacer()
          Text(frame.code).tagText()
        }
        Text(frame.header).font(.callout.monospaced()).foregroundStyle(.secondary)
        if readings.isEmpty {
          Text(
            s.sdd?.hasMeasurements() != true
              ? "Values unknown. Import SDD 169 to check for matching fields."
              : "Values unknown. Check the log, VIN, source and field layout."
          ).fixedSize(horizontal: false, vertical: true).foregroundStyle(.secondary)
        } else {
          Text("SDD candidates · verify units and module").foregroundStyle(amber)
          ForEach(readings.indices, id: \.self) { j in
            HStack(alignment: .firstTextBaseline, spacing: 12) {
              Text(readings[j].signal).fixedSize(horizontal: false, vertical: true)
              Spacer()
              Text(readings[j].value, format: .number.precision(.significantDigits(1...7)))
                .font(.headline.monospacedDigit()).foregroundStyle(mint).fixedSize()
            }
          }
        }
        DisclosureGroup("Stored bytes · \(frame.data.count)") {
          Text(frame.hex).font(.callout.monospaced())
            .frame(maxWidth: .infinity, alignment: .leading).fixedSize(horizontal: false, vertical: true)
        }
      }.textSelection(.enabled).card()
    }
    if frames.count > 20 {
      Text("Showing 20 of \(frames.count) snapshots. The report includes all bytes.")
        .foregroundStyle(.secondary)
    }
  }
}

struct SnapshotRequest: View {
  @ObservedObject var s: Session
  let fault: Fault
  @State private var review: SnapshotApproval?
  @State private var confirm = false

  var body: some View {
    if !s.example && s.cleanSnapshotSource(fault.source) {
      VStack(alignment: .leading, spacing: 10) {
        Text("Read stored conditions").font(.headline)
        if s.unsavedLog != nil {
          Text("Save the current log first.").foregroundStyle(.secondary)
        } else {
          Picker("Transport", selection: $s.transportSerial) {
            Text("Direct USB").tag(false)
            Text("USB serial").tag(true)
          }.labelsHidden().pickerStyle(.segmented).fixedSize()
          Button("Review snapshot read…") {
            guard let checked = s.reviewSnapshot(fault) else {
              s.notice = "No eligible snapshot request. Check the VIN, source and fault response."
              return
            }
            review = checked
            confirm = true
          }.alert("Read \(fault.code) on the test bus?", isPresented: $confirm, presenting: review) {
            checked in
            Button("Cancel", role: .cancel) {}
            Button("Read snapshot") { s.readSnapshot(checked) }
          } message: { checked in
            Text(checked.warning)
          }
        }
        Text("Isolated bench only · hardware unverified").foregroundStyle(amber)
      }.card().disabled(s.busy)
    }
  }
}
