import SwiftUI

enum ModuleRead {
  case archive(String)
  case parts(String)
  case snapshot(Fault)
  case extended(Fault)

  var source: String {
    switch self {
    case .archive(let id), .parts(let id): return id
    case .snapshot(let fault), .extended(let fault): return fault.source
    }
  }
  var label: String {
    switch self {
    case .archive: return "Faults & snapshots"
    case .parts: return "Part numbers"
    case .snapshot(let fault): return "Stored conditions · " + fault.code
    case .extended(let fault): return "Extended records · " + fault.code
    }
  }
}

struct ReadApproval {
  let target: ModuleRead
  let revision: UUID
  let year: UInt16
  let engine: String
  let serial: Bool
  let details: String
  var requestID: UInt64? = nil
  var referenceURL: URL? = nil
  var warning: String {
    target.label + " · " + (serial ? "USB serial" : "Direct USB") + " · \(year) · \(engine)\n\n"
      + details + "\n\nClose other adapter tools first. The new recording replaces the open session."
  }
}

extension SnapshotCoverage {
  var counts: String { "\(listed) listed · \(received) received" }
  var status: String { verified ? "Consistent" : "Check log" }
  var details: [String] {
    missing.map { "Missing · " + $0 } + unlisted.map { "Unlisted · " + $0 }
  }
}

extension Analysis {
  var coverageLines: [String] {
    guard !snapshotCoverage.isEmpty else { return [] }
    var lines = ["", "Snapshot coverage · Consistency applies only to recorded replies."]
    for row in snapshotCoverage {
      lines.append("\(row.source) · \(row.counts) · \(row.status)")
      lines.append(row.reason)
      lines += row.details
    }
    return lines
  }
}

private struct SnapshotCoverageCard: View {
  let row: SnapshotCoverage

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text("Snapshot coverage").font(.headline)
        Spacer()
        Text(row.status).tagText(row.verified ? mint : amber)
      }
      Text(row.counts).monospacedDigit()
      Text(row.reason).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      let details = row.details
      ForEach(details.prefix(6).indices, id: \.self) { i in
        Text(details[i]).font(.callout.monospaced()).foregroundStyle(amber)
          .fixedSize(horizontal: false, vertical: true)
      }
      if details.count > 6 {
        Text("See the report for \(details.count - 6) more entries.").foregroundStyle(.secondary)
      }
    }.textSelection(.enabled).card()
  }
}

extension ExtendedRecord {
  var statusLabel: String { String(format: "Status %02X", status) }

  var counters: [(label: String, value: Int)] {
    guard matched, issue.isEmpty else { return [] }
    var rows = [(String, Int)]()
    if let occurrences { rows.append(("Occurrences", Int(occurrences))) }
    if let cyclesSinceFirst { rows.append(("Cycles since first fault", Int(cyclesSinceFirst))) }
    if let cyclesSinceLast { rows.append(("Cycles since last fault", Int(cyclesSinceLast))) }
    if let passedSinceLast { rows.append(("Passed cycles since last fault", Int(passedSinceLast))) }
    if let testNow { rows.append(("Test counter", Int(testNow))) }
    return rows
  }

  var caution: String {
    if !issue.isEmpty { return issue }
    return counters.isEmpty
      ? "No confirmed counter layout."
      : "Candidate values · Counter layout unverified for this ECU."
  }
}

extension Analysis {
  func extendedHistory(source: String, code: String? = nil) -> [ExtendedRecord] {
    extendedRecords.filter { $0.source == source && (code == nil || code == $0.code) }
  }

  var extendedLines: [String] {
    guard !extendedRecords.isEmpty else { return [] }
    var lines = ["", "Extended fault records · 59 06"]
    for row in extendedRecords {
      lines += [
        "\(row.source) · \(row.code) · \(row.statusLabel)",
        row.matched ? "Fault list rechecked unchanged" : "Fault match unconfirmed",
        row.caution,
      ]
      lines += row.counters.map { "\($0.label) · \($0.value)" }
      if !row.raw.isEmpty { lines.append("Data · " + row.raw) }
    }
    return lines
  }
}

struct ExtendedRecords: View {
  let records: [ExtendedRecord]
  var body: some View {
    ForEach(records.prefix(20).indices, id: \.self) { i in
      let record = records[i]
      let counters = record.counters
      VStack(alignment: .leading, spacing: 7) {
        HStack {
          Text("Extended records").font(.headline)
          Spacer()
          Text(record.statusLabel).font(.callout.monospaced()).foregroundStyle(.secondary)
          Text(record.code).tagText(record.matched ? mint : amber)
        }
        Text(record.caution).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        ForEach(counters.indices, id: \.self) { j in
          HStack {
            Text(counters[j].label)
            Spacer()
            Text(String(counters[j].value)).font(.headline.monospacedDigit())
          }
        }
        if !record.raw.isEmpty {
          Divider()
          Text("Data · " + record.raw).font(.callout.monospaced()).foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
      }.textSelection(.enabled).card()
    }
    if records.count > 20 {
      Text("Showing 20 of \(records.count) records. See the report for the rest.")
        .foregroundStyle(.secondary)
    }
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
  func cleanUDSSource(_ source: String) -> Bool {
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
    guard let sdd, cleanUDSSource(frame.source), let vin = capture?.vins.first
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
        lines += readings.map { r in
          "SDD candidate · \(r.signal) · \(r.value)" + (r.state.map { " · " + $0 } ?? "")
        }
      }
    }
    if frames.count > 20 { lines.append("Conversions limited to the first 20 records.") }
    return lines
  }
}

private struct StoredReadings: View {
  let readings: [Reading]
  var body: some View {
    ForEach(readings.indices, id: \.self) { i in
      HStack(alignment: .firstTextBaseline, spacing: 12) {
        VStack(alignment: .leading, spacing: 3) {
          Text(readings[i].signal).fixedSize(horizontal: false, vertical: true)
          if let state = readings[i].state {
            Text(state).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
          }
        }
        Spacer()
        Text(readings[i].value, format: .number.precision(.significantDigits(1...7)))
          .font(.headline.monospacedDigit()).foregroundStyle(mint).fixedSize()
      }
    }
  }
}

extension ObdFrame {
  var title: String { String(format: "OBD freeze frame %02X", number) }
  var stamp: String { source + String(format: " · Reply at %.6f s", time) }
  var association: String {
    if !issue.isEmpty { return issue }
    if verified, code != nil { return "The trigger code matched before and after the readings." }
    return "No confirmed link between these readings and a fault code."
  }
  var linkedCode: String? { verified ? code : nil }
}

extension Analysis {
  var obdFrameLines: [String] {
    guard !obdFrames.isEmpty else { return [] }
    var lines = ["", "OBD Mode 02 · Stored conditions · Reply times in the log"]
    for frame in obdFrames {
      lines.append(frame.title + " · " + frame.stamp)
      if let code = frame.linkedCode { lines.append("Trigger code · " + code) }
      lines.append(frame.association)
      lines += frame.readings.map { "Stored · \($0.signal) · \($0.value)" }
    }
    return lines
  }
}

struct ObdRecords: View {
  @ObservedObject var s: Session
  let frames: [ObdFrame]
  var showPackets = true
  var body: some View {
    ForEach(frames.indices, id: \.self) { i in
      let frame = frames[i]
      VStack(alignment: .leading, spacing: showPackets ? 10 : 6) {
        HStack {
          Text(frame.title).font(.headline)
          Spacer()
          if let code = frame.linkedCode { Text(code).tagText(amber) }
        }
        Text(frame.stamp).font(.callout.monospaced()).foregroundStyle(.secondary)
        Text(frame.association)
          .foregroundStyle(frame.linkedCode == nil ? amber : Color.secondary)
          .fixedSize(horizontal: false, vertical: true)
        if !frame.readings.isEmpty {
          Divider()
          StoredReadings(readings: frame.readings)
        }
        if showPackets || frame.linkedCode != nil {
          Divider()
          HStack {
            if showPackets { Button("Packets") { s.inspect(frame.source) } }
            if let code = frame.linkedCode {
              Button("Code index") {
                s.query = code
                s.libraryTab = .faults
                s.page = .library
              }
            }
          }
        }
      }.textSelection(.enabled).card()
    }
  }
}

struct SnapshotRecords: View {
  @ObservedObject var s: Session
  let source: String
  var code: String?
  var body: some View {
    if code == nil, let row = s.capture?.snapshotCoverage.first(where: { $0.source == source }) {
      SnapshotCoverageCard(row: row)
    }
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
          StoredReadings(readings: readings)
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

struct ModuleReadRequest: View {
  @ObservedObject var s: Session
  let target: ModuleRead
  @State private var showAlternate = false
  @State private var review: ReadApproval?
  @State private var confirm = false

  var body: some View {
    if !s.example && s.cleanUDSSource(target.source) {
      VStack(alignment: .leading, spacing: 10) {
        if case .archive(let source) = target {
          Picker("Module read", selection: $showAlternate) {
            Text(target.label).tag(false)
            Text(ModuleRead.parts(source).label).tag(true)
          }.labelsHidden().pickerStyle(.segmented)
        } else if case .snapshot = target {
          Picker("Fault read", selection: $showAlternate) {
            Text("Stored conditions").tag(false)
            Text("Extended records").tag(true)
          }.labelsHidden().pickerStyle(.segmented)
        } else {
          Text(target.label).font(.headline)
        }
        if s.unsavedLog != nil || s.captureURL == nil {
          Text("Save the current log first.").foregroundStyle(.secondary)
        } else {
          Picker("Transport", selection: $s.transportSerial) {
            Text("Direct USB").tag(false)
            Text("USB serial").tag(true)
          }.labelsHidden().pickerStyle(.segmented).fixedSize()
          Button("Review read…") {
            var selection = target
            if case .archive(let source) = target {
              s.focusSystem = source
              if showAlternate { selection = .parts(source) }
            } else if showAlternate, case .snapshot(let fault) = target {
              selection = .extended(fault)
            }
            guard let checked = s.reviewRead(selection) else {
              s.notice = "No eligible request. Check the VIN, source and recorded responses."
              return
            }
            review = checked
            confirm = true
          }.alert("Read from the test bus?", isPresented: $confirm, presenting: review) {
            checked in
            Button("Cancel", role: .cancel) {}
            Button("Read") { s.readModule(checked) }
          } message: { checked in
            Text(checked.warning)
          }
        }
        Text("Isolated bench only · hardware unverified").foregroundStyle(amber)
      }.card().disabled(s.busy)
    }
  }
}
