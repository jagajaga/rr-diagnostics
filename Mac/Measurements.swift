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
      } else if s.profile.year < 2004 {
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
          Trace(samples: samples.suffix(3000).map { $0.value ?? Double($0.raw) },
            discrete: samples.contains { $0.state != nil }).frame(height: 82)
        }
        Text("Last \(min(samples.count,3000)) of \(samples.count) samples · capture order").font(
          .caption
        ).foregroundStyle(.secondary)
        Button("Export samples…") {
          let file = ReadingCSV.export(samples, header: "time,raw,value", state: \.state) { p in
            "\(p.time),\(p.raw)," + (p.value.map { String($0) } ?? "")
          }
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

struct TestReferences: View {
  @ObservedObject var s: Session
  let db: Sdd
  @State private var results: [Pinpoint] = []
  private func refresh() {
    results = db.pinpoints(year: s.profile.year, engine: s.profile.engine, query: s.query)
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      Text(
        "Match the reporting module, fault suffix and observed symptom. Each rule points to a possible test. This library contains no test instructions."
      )
      .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      HStack {
        TextField("Code or module prefix", text: $s.query).textFieldStyle(.roundedBorder)
        Text(results.count == 1 ? "1 rule" : "\(results.count) rules").tagText()
      }
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 13) {
          if results.isEmpty {
            Text(
              s.profile.year < 2004
                ? "No SDD group for this year."
                : "No rule found. Try the base code to see other subtypes."
            )
            .foregroundStyle(.secondary)
          }
          ForEach(results.indices, id: \.self) { i in
            row(results[i])
          }
        }.frame(maxWidth: .infinity, alignment: .leading)
      }.id(s.title + s.query)
    }
    .onAppear { refresh() }
    .onChange(of: s.query) { _, _ in refresh() }
    .onChange(of: s.title) { _, _ in refresh() }
  }
  private func conditionName(_ term: String) -> String {
    switch term {
    case "CM_QUAL_NOT_RESTRICTED = FALSE": return "SDD session permissions"
    case "CM_QUAL_AUDIO_SYS = VAL_HI_LINE_AUDIO_SYS": return "High-line audio fitted"
    case "CM_RHD = RHD": return "Right-hand drive"
    case "CM_RHD = LHD": return "Left-hand drive"
    case "EXP_TCM_A_6_QUAL_COMMON", "EXP_TCM_A_9_QUAL_COMMON": return "Transmission variant"
    default: return term
    }
  }
  func row(_ r: Pinpoint) -> some View {
    VStack(alignment: .leading, spacing: 9) {
      HStack {
        Text(r.code).font(.system(.headline, design: .monospaced))
        Text(r.module).tagText()
        Spacer()
        Text(r.group + "  ·  " + r.rule).font(.caption.monospaced()).foregroundStyle(.secondary)
      }
      if let type = r.subtype { Text(type).foregroundStyle(.secondary) }
      Text(r.symptom ?? ("Unresolved symptom " + r.symptomPath)).fontWeight(.medium)
      Text(r.title + "  ·  " + r.procedure).font(.callout).foregroundStyle(mint)
      if !r.linked { Text("No matching English catalogue entry").foregroundStyle(amber) }
      if !r.unresolved.isEmpty {
        Text("Still to verify   ·   " + r.unresolved.map(conditionName).joined(separator: "  ·  "))
          .foregroundStyle(amber)
      }
      DisclosureGroup("SDD conditions") {
        VStack(alignment: .leading, spacing: 5) {
          ForEach(r.profileChecks.indices, id: \.self) { i in
            Text("Profile match   " + r.profileChecks[i])
          }
          ForEach(r.unresolved.indices, id: \.self) { i in
            Text("Unverified   " + r.unresolved[i])
          }
          Text("Symptom path   " + r.symptomPath)
        }.font(.caption.monospaced()).frame(maxWidth: .infinity, alignment: .leading).padding(
          .top, 5)
      }.tint(mint)
    }.fixedSize(horizontal: false, vertical: true).textSelection(.enabled).card()
  }
}

struct ServiceReferences: View {
  @ObservedObject var s: Session
  let db: Sdd
  static var previewQuery: String? {
    guard CommandLine.arguments.contains("--verify-package") else { return nil }
    return ProcessInfo.processInfo.environment["RR_SERVICE_QUERY"]
  }
  @State private var query = ServiceReferences.previewQuery ?? ""

  var body: some View {
    let rules = db.hasServiceRules()
    let results = db.serviceEvidence(year: s.profile.year, engine: s.profile.engine, query: query)
    VStack(alignment: .leading, spacing: 12) {
      Text(rules
        ? "Only engine conditions are checked against the selected profile. Verify equipment and session rules separately. These references cannot run a procedure."
        : "This library lists services by year group only. Reimport SDD 169 to see conditions, symptoms and fault links.")
        .foregroundStyle(rules ? Color.secondary : amber).fixedSize(horizontal: false, vertical: true)
      HStack {
        TextField(rules ? "Service, ID, condition, symptom or fault code" : "Service title or procedure ID",
          text: $query).textFieldStyle(.roundedBorder)
        Text(results.count == 1 ? "1 reference" : "\(results.count) references").tagText()
      }
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 13) {
          if results.isEmpty {
            Text(
              s.profile.year < 2004
                ? "No SDD group for this year." : "No matching reference. Try a shorter search."
            )
            .foregroundStyle(.secondary)
          }
          ForEach(results.indices, id: \.self) { i in
            ServiceCard(result: results[i], query: query, expanded: i == 0 && Self.previewQuery != nil)
          }
        }.frame(maxWidth: .infinity, alignment: .leading)
      }.id(s.title + query)
    }
  }
}

private struct ServiceCard: View {
  let result: ServiceEvidence
  let query: String
  @State var expanded: Bool

  private var matchingLink: String? {
    let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !term.isEmpty else { return nil }
    return result.branches.lazy.flatMap(\.links).first { $0.localizedCaseInsensitiveContains(term) }
  }

  var body: some View {
    let ref = result.reference
    let branches = result.branches
    let conflicts = branches.filter { !$0.conflicts.isEmpty }.count
    VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text(ref.procedureId).font(.system(.headline, design: .monospaced))
        Text(ref.group).tagText()
        Spacer()
        if branches.isEmpty {
          Text(ref.candidateCount == 1 ? "1 mention" : "\(ref.candidateCount) mentions")
            .font(.callout).foregroundStyle(.secondary)
        } else if conflicts == branches.count {
          Text(branches.count == 1 ? "Engine conflict" : "Engine conflict in all rules").tagText(amber)
        } else if conflicts > 0 {
          Text("Engine conflict in \(conflicts) of \(branches.count) rules").tagText(amber)
        }
      }
      Text(ref.title).fontWeight(.medium)
      if let link = matchingLink {
        Text("Linked entry   ·   " + link).font(.callout).foregroundStyle(.secondary)
      }
      if branches.isEmpty {
        Text(ref.sources.joined(separator: "  ·  ")).font(.caption.monospaced())
          .foregroundStyle(.secondary)
      } else {
        DisclosureGroup(branches.count == 1 ? "1 SDD rule" : "\(branches.count) SDD rules",
          isExpanded: $expanded) {
          VStack(alignment: .leading, spacing: 10) {
            ForEach(branches.indices, id: \.self) { i in
              Divider()
              rule(branches[i])
            }
          }.padding(.top, 6)
        }.tint(mint)
      }
    }.fixedSize(horizontal: false, vertical: true).textSelection(.enabled).card()
  }

  private func rule(_ branch: ServiceBranch) -> some View {
    VStack(alignment: .leading, spacing: 7) {
      Text(branch.source + "  ·  " + branch.rule).font(.callout.monospaced().bold())
      terms("Engine match", branch.checks, mint)
      terms("Engine conflict", branch.conflicts, amber)
      terms("Unverified", branch.unresolved, .secondary)
      if !branch.links.isEmpty {
        DisclosureGroup("Symptom and fault links (\(branch.links.count))") {
          VStack(alignment: .leading, spacing: 6) {
            ForEach(branch.links.indices, id: \.self) { i in
              Text(branch.links[i])
            }
          }.font(.callout).frame(maxWidth: .infinity, alignment: .leading).padding(.top, 6)
        }.tint(mint)
      }
    }.frame(maxWidth: .infinity, alignment: .leading)
  }

  @ViewBuilder private func terms(_ title: String, _ values: [String], _ color: Color) -> some View {
    if !values.isEmpty {
      HStack(alignment: .firstTextBaseline, spacing: 10) {
        Text(title).font(.callout.weight(.medium)).foregroundStyle(color)
          .frame(width: 105, alignment: .leading)
        VStack(alignment: .leading, spacing: 5) {
          ForEach(values.indices, id: \.self) { i in
            let parts = values[i].components(separatedBy: " · ")
            if parts.count == 2 {
              ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                  Text(parts[0]).font(.callout)
                  Text(parts[1]).font(.caption.monospaced()).foregroundStyle(.secondary)
                }.fixedSize()
                VStack(alignment: .leading, spacing: 2) {
                  Text(parts[0]).font(.callout)
                  Text(parts[1]).font(.caption.monospaced()).foregroundStyle(.secondary)
                }
              }
            } else {
              Text(values[i]).font(.callout.monospaced())
            }
          }
        }
      }
    }
  }
}
