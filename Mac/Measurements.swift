import SwiftUI

struct RecordedMeasurements: View {
  @ObservedObject var s: Session
  let db: Sdd
  @State private var search = ""
  @State private var selected: UInt32?
  @State private var rows: [Measurement] = []
  @State private var samples: [MeasurementPoint] = []
  private var observing: Bool { s.measureRecorded && !s.counts.isEmpty }
  private var mismatch: Bool {
    guard observing, let vins = s.capture?.vins, !vins.isEmpty else { return false }
    guard vins.count == 1, let p = identify(vin: vins[0]) else { return true }
    return p.year != s.profile.year || p.engine != s.profile.engine
  }
  private var packets: [Packet] {
    s.capture?.packets.filter { $0.source == s.selectedSource } ?? []
  }
  private func refresh() {
    selected = nil
    samples = []
    if mismatch {
      rows = []
      return
    }
    if observing {
      rows = db.observedMeasurements(
        year: s.profile.year, engine: s.profile.engine, source: s.selectedSource, raw: s.raw,
        packets: packets)
    } else {
      rows = db.searchMeasurements(year: s.profile.year, engine: s.profile.engine, query: "")
    }
    select(filtered.first)
  }
  private func select(_ field: Measurement?) {
    selected = field?.key
    guard let field, observing else {
      samples = []
      return
    }
    samples = db.measurementSeries(
      year: s.profile.year, engine: s.profile.engine, key: field.key, source: s.selectedSource,
      raw: s.raw, packets: packets)
  }
  private var filtered: [Measurement] {
    let q = search.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
    let scoped = s.specificFields ? rows.filter { !$0.group.isEmpty } : rows
    if q.isEmpty { return scoped }
    return scoped.filter {
      $0.identifier.hasPrefix(q) || $0.module == q || $0.name.uppercased().contains(q)
    }
  }
  private func scope(_ m: Measurement) -> String {
    [m.module.isEmpty ? "General" : m.module, m.group, m.engine, m.subtype].filter { !$0.isEmpty }
      .joined(separator: " · ")
  }
  var body: some View {
    let visible = filtered
    return VStack(alignment: .leading, spacing: 12) {
      HStack {
        TextField("DID, module or measurement", text: $search).textFieldStyle(.roundedBorder)
        Text(visible.count == 1 ? "1 field" : "\(visible.count) fields").tagText()
        if !s.counts.isEmpty {
          Toggle("From capture", isOn: $s.measureRecorded)
          if observing {
            Picker("Source", selection: $s.selectedSource) {
              ForEach(s.counts.keys.sorted(), id: \.self) { Text($0).tag($0) }
            }.labelsHidden().frame(maxWidth: 175)
          }
        }
      }
      if mismatch {
        Text(
          "The recorded VIN is ambiguous, unknown or conflicts with this profile. Verify the vehicle before viewing matches."
        ).foregroundStyle(amber)
      } else if s.profile.year < 2005 {
        Text("This profile has no verified SDD year group.").foregroundStyle(amber)
      } else {
        if s.example && observing { Text("Synthetic recording").tagText(amber) }
        Text(
          observing
            ? "Candidate matches by identifier and length. Confirm the ECU and request. Raw CAN uses single frames only."
            : "SDD snapshot definitions include other vehicles. A listed field does not establish support on this car."
        )
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        if observing, let a = s.capture, a.sequenceGaps > 0 || a.truncated || a.damaged > 0 {
          Text("Incomplete capture · samples may be missing").foregroundStyle(amber)
        }
        if visible.isEmpty {
          Text(
            observing
              ? "No matching fields for this source and search. Check the source or browse the full library."
              : "No matching fields."
          ).foregroundStyle(.secondary)
        } else {
          HStack(alignment: .top, spacing: 16) {
            ScrollView {
              LazyVStack(alignment: .leading, spacing: 5) {
                ForEach(visible, id: \.key) { m in
                  Button {
                    select(m)
                  } label: {
                    VStack(alignment: .leading, spacing: 5) {
                      HStack {
                        Text(m.identifier).font(.body.monospaced().bold()).foregroundStyle(mint)
                        Text(m.module.isEmpty ? "General" : m.module).font(.caption)
                          .foregroundStyle(.secondary)
                      }
                      Text(m.name).multilineTextAlignment(.leading).lineLimit(3).fixedSize(
                        horizontal: false, vertical: true)
                    }.padding(10).frame(maxWidth: .infinity, alignment: .leading)
                      .background(
                        selected == m.key ? mint.opacity(0.13) : panel,
                        in: RoundedRectangle(cornerRadius: 9)
                      )
                      .contentShape(Rectangle())
                  }.buttonStyle(.plain)
                }
              }
            }.frame(minWidth: 220, idealWidth: 260, maxWidth: 310).id(search)
            if let m = visible.first(where: { $0.key == selected }) {
              ScrollView { details(m) }.frame(maxWidth: .infinity)
            }
          }
        }
      }
    }.onAppear { refresh() }
      .onChange(of: s.title) { _, _ in refresh() }
      .onChange(of: s.measureRecorded) { _, _ in refresh() }
      .onChange(of: s.selectedSource) { _, _ in refresh() }
      .onChange(of: s.captureRevision) { _, _ in refresh() }
      .onChange(of: s.specificFields) { _, _ in select(filtered.first) }
      .onChange(of: search) { _, _ in select(filtered.first) }
  }
  func details(_ m: Measurement) -> some View {
    VStack(alignment: .leading, spacing: 11) {
      HStack {
        Text("DID " + m.identifier).tagText()
        Text(scope(m)).font(.caption).foregroundStyle(.secondary)
      }
      Text(m.name).font(.headline).fixedSize(horizontal: false, vertical: true)
      if !m.warning.isEmpty {
        Text(m.warning).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      }
      if let last = samples.last {
        HStack {
          Text(
            last.value.map { String(format: "%.5g", $0) + (m.unit == "int" ? "" : " " + m.unit) }
              ?? "Raw \(last.raw)"
          )
          .font(.title2.monospacedDigit().bold())
          if let state = last.state { Text(state).foregroundStyle(mint) }
        }
        if samples.count > 1 {
          Trace(samples: samples.suffix(3000).map { $0.value ?? Double($0.raw) }).frame(height: 82)
        }
        Text("Last \(min(samples.count,3000)) of \(samples.count) samples · capture order").font(
          .caption
        ).foregroundStyle(.secondary)
        Button("Export samples…") {
          let file =
            (["time,raw,value"]
            + samples.map { p in "\(p.time),\(p.raw)," + (p.value.map { String($0) } ?? "") })
            .joined(separator: "\n")
          s.save(file, "DID-\(m.identifier)-\(m.key).csv")
        }
      }
      Divider()
      Text("Layout").font(.headline)
      Text(
        "Data length \(m.length) · bytes \(m.start)…\(m.end)\nShift \(m.shift) · mask 0x"
          + String(m.mask, radix: 16, uppercase: true)
      ).font(.callout.monospaced())
      Text(m.converter).font(.caption.monospaced()).foregroundStyle(.secondary).fixedSize(
        horizontal: false, vertical: true)
      if !m.unit.isEmpty { Text("Unit · " + m.unit) }
    }.textSelection(.enabled).card()
  }
}
