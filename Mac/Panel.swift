import SwiftUI

let mint = Color(red: 0.51, green: 0.88, blue: 0.76)
let amber = Color(red: 1, green: 0.76, blue: 0.43)
let base = Color(red: 0.074, green: 0.092, blue: 0.103)
let panel = Color(red: 0.115, green: 0.139, blue: 0.15)
extension View {
  func card() -> some View {
    self.padding(17).frame(maxWidth: .infinity, alignment: .leading).background(
      panel, in: RoundedRectangle(cornerRadius: 13))
  }
  func tagText(_ color: Color = mint) -> some View {
    self.font(.system(size: 11, weight: .semibold, design: .monospaced)).foregroundStyle(color)
      .padding(.horizontal, 9).padding(.vertical, 5).background(color.opacity(0.10), in: Capsule())
  }
}
struct SurveyActivity: View {
  let lines: [String]
  var body: some View {
    if !lines.isEmpty {
      VStack(alignment: .leading, spacing: 6) {
        ForEach(Array(lines.enumerated()), id: \.offset) { index, line in
          Text(line).font(.callout.monospaced())
            .foregroundStyle(index == 0 ? mint : Color.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
      }.frame(maxWidth: .infinity, alignment: .leading)
    }
  }
}

struct Trace: View {
  let samples: [Double]
  var positions: [Double]? = nil
  var discrete = false
  var body: some View {
    Canvas { c, size in
      let low = samples.min() ?? 0
      let high = samples.max() ?? 0
      let span = high > low ? high - low : 1
      let inset: CGFloat = positions == nil && !discrete ? 0 : 4
      let width = max(size.width - 2 * inset, 0)
      var curve = Path()
      for (i, v) in samples.enumerated() {
        let fraction = positions?[i] ?? Double(i) / Double(max(samples.count - 1, 1))
        let x = inset + fraction * width
        let ratio = (positions != nil || discrete) && low == high ? 0.5 : (v - low) / span
        let y = (size.height - 12) * (0.94 - 0.88 * ratio) + 6
        if positions != nil || discrete {
          c.fill(Path(ellipseIn: CGRect(x: x - 2.5, y: y - 2.5, width: 5, height: 5)), with: .color(mint))
        }
        if discrete { continue }
        if i == 0 {
          curve.move(to: CGPoint(x: x, y: y))
        } else {
          curve.addLine(to: CGPoint(x: x, y: y))
        }
      }
      if positions != nil {
        for i in 0...4 {
          let x = inset + width * Double(i) / 4
          c.fill(Path(CGRect(x: x, y: 0, width: 1, height: size.height)), with: .color(.white.opacity(0.13)))
        }
      }
      for i in 1...4 {
        let y = size.height * Double(i) / 5
        c.stroke(
          Path(CGRect(x: 0, y: y, width: size.width, height: 0)),
          with: .color(.white.opacity(0.055)))
      }
      c.stroke(curve, with: .color(mint), lineWidth: 2)
    }
  }
}
struct Desk: View {
  @ObservedObject var s: Session
  @State private var adapterConfirmation: AdapterReview?
  @State private var discardConfirmation = false
  @State var action = AdapterAction.bench
  @State var route = CanRoute.hs29
  var initialClient = Client.codex
  var initialUSB = false
  var archivePreview: RecordArchive?
  @State private var filter = ""
  @State private var device = ""
  var body: some View {
    HStack(spacing: 0) {
      sidebar
      Divider()
      VStack(alignment: .leading, spacing: 18) {
        HStack {
          Text(s.page.rawValue).font(.system(size: 27, weight: .semibold))
          Spacer()
          if let r = s.request, s.page != .assistant {
            Button {
              s.page = .assistant
            } label: {
              Text((r.shared ? "Sharing · " : "AI request · ") + r.code).tagText(
                r.shared ? mint : amber)
            }.buttonStyle(.plain)
          }
          if s.activeRead != nil {
            Button(s.stopping ? "Stopping…" : "Read · Stop") { s.stopRead() }
              .disabled(s.stopping)
          }
          if s.recordingDashboard {
            if s.page != .reader { Button("Show recording") { s.page = .reader } }
            Button(s.stopping ? "Stopping…" : "Stop recording") { s.stopSurvey() }
              .disabled(s.stopping)
          } else if s.activeSurvey != nil && s.page != .adapter
            && !(s.page == .assistant && s.request.map { s.runningRequest($0.id) } == true)
          {
            Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopSurvey() }
              .disabled(s.stopping)
          }
          if s.activeTimeline != nil && !(s.page == .adapter && action == .timeline)
            && !(s.page == .assistant && s.request.map { s.runningRequest($0.id) } == true)
          {
            Button("Recording · Stop") { s.stopTimeline() }.disabled(s.stopping)
          }
          if s.activeMonitor != nil && s.page != .signals
            && !(s.page == .assistant && s.request.map { s.runningRequest($0.id) } == true)
          {
            Button("Recording · Stop") { s.stopMonitor() }.disabled(s.stopping)
          }
          if s.page == .adapter, let recording = s.usbRecording {
            if recording.synthetic { Text("SYNTHETIC CAPTURE").tagText(amber) }
            else { Text("LOCAL FILE").tagText() }
          } else if s.page == .adapter || s.adapterActive {
            Text("EXPERIMENTAL").tagText(amber)
          } else if s.example
            && [.systems, .faults, .reader, .signals, .explore, .library].contains(s.page)
          {
            Text("SYNTHETIC CAPTURE").tagText(amber)
          } else {
            Text("READ ONLY").tagText()
          }
        }
        Group {
          switch s.page {
          case .systems:
            SystemsView(
              s: s,
              openAdapter: { operation in
                action = operation
                s.page = .adapter
              })
          case .signals: TelemetryView(s: s)
          case .faults: FaultsView(s: s)
          case .reader:
            if s.recordingDashboard { DashboardProgress(s: s) }
            else { reader }
          case .archives: ArchivesView(s: s, preview: archivePreview)
          case .explore: Explorer(s: s)
          case .library: library
          case .configuration: ConfigurationView(s: s)
          case .assistant:
            ConnectionView(s: s, initialClient: initialClient, initialUSB: initialUSB)
          case .adapter:
            if let recording = s.usbRecording {
              USBRecordingPanel(s: s, recording: recording)
            } else {
              adapter
            }
          }
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      }.padding(26).background(base)
    }.foregroundStyle(Color.white).tint(mint).preferredColorScheme(.dark)
      .frame(minWidth: 940, minHeight: 660)
      .alert(
        "RR Diagnostics",
        isPresented: Binding(get: { !s.notice.isEmpty }, set: { if !$0 { s.notice = "" } })
      ) {
        Button("OK") { s.notice = "" }
      } message: {
        Text(s.notice)
      }
  }
  var sidebar: some View {
    VStack(alignment: .leading, spacing: 7) {
      HStack(spacing: 10) {
        Image(systemName: "mountain.2.fill").font(.title).foregroundStyle(mint)
        Text("RR Diagnostics").font(.system(size: 16, weight: .bold))
      }.padding(.bottom, 19)
      Text("RANGE ROVER  /  L322").font(.caption.bold()).foregroundStyle(.secondary)
      Menu {
        ForEach(2002...2012, id: \.self) { y in
          Menu(String(y)) {
            ForEach(s.options.filter { $0.year == y }, id: \.engine) { p in
              Button(p.engine) { s.choose(p) }
            }
          }
        }
      } label: {
        Text(s.title)
      }.accessibilityLabel("Vehicle profile").disabled(s.adapterActive)
        .padding(.bottom, 17)
      ForEach(
        [Page.systems, .faults, .signals, .explore, .configuration, .library, .reader, .archives, .adapter, .assistant],
        id: \.self
      ) { p in
        if p == .reader {
          Divider().padding(.vertical, 4)
          Text("SESSION & CONNECTIONS").font(.caption.bold()).foregroundStyle(.secondary)
        }
        Button {
          s.page = p
        } label: {
          HStack(spacing: 10) {
            Image(systemName: p.icon).frame(width: 22)
            Text(p.rawValue).fontWeight(.medium)
            Spacer()
            if p == .faults, let count = s.capture?.faults.count, count > 0 {
              Text(String(count)).foregroundStyle(amber).monospacedDigit()
            }
          }.padding(10).contentShape(Rectangle()).foregroundStyle(
            s.page == p ? mint : .white.opacity(0.75)
          ).background(
            s.page == p ? mint.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 8))
        }.buttonStyle(.plain)
      }
      Spacer()
      Label(s.adapterActive ? "USB in use" :
        s.car.enabled && s.personalProfile && s.page == .systems && (s.capture == nil || s.car.revision == s.captureRevision)
          ? s.carStatus : "Adapter idle", systemImage: "cable.connector")
        .fontWeight(.medium)
      Text("Experimental · Read only").foregroundStyle(.secondary).font(.callout)
    }.padding(19).frame(width: 218).background(Color(red: 0.092, green: 0.114, blue: 0.124))
  }
  var reader: some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        if s.unsavedLog != nil {
          Button("Save log…") { s.saveLog() }
          Button("Discard…") { discardConfirmation = true }
            .alert("Discard the unsaved capture?", isPresented: $discardConfirmation) {
              Button("Cancel", role: .cancel) {}
              Button("Discard", role: .destructive) {
                s.discardCapture()
              }
            }
        } else {
          Button("Open responses…") { s.open() }.disabled(s.busy)
          Button("Open raw CAN…") { s.open(rawMode: true) }.disabled(s.busy)
          if s.personalProfile {
            Button("Record dashboard") {
              s.runAdapter(.dashboard, route: .ms29, serial: true)
            }.disabled(s.busy || s.adapterActive || s.importing)
              .help(AdapterAction.dashboard.warning(.ms29, serial: true))
          }
        }
        Spacer()
        if let folder = s.recordingDirectory, FileManager.default.fileExists(atPath: folder.path) {
          Button("Saved scans") { NSWorkspace.shared.open(folder) }
        }
        if let a = s.capture { Button("Export session") { s.exportTrace(a) } }
      }
      if let a = s.capture {
        HStack {
          Text(s.fileName).font(.headline).lineLimit(1)
          Spacer()
          Text(s.raw ? "RAW CAN" : "RESPONSES").tagText()
        }
        HStack {
          metric("Sources", s.counts.count)
          metric("Packets", a.packets.count)
          if a.isCalibrationRead {
            metric("Calibration IDs", a.calibrations.reduce(0) { $0 + $1.identifiers.count })
          } else if !a.isReadinessRead && !s.raw && !s.counts.keys.allSatisfy({ $0.hasPrefix("DS2 ") || $0.hasPrefix("I-bus ") })
          {
            metric("DTC records", a.faults.count)
          }
          if !s.raw { metric("Unknown", Int(a.skipped)) }
          metric("Malformed", Int(a.damaged))
        }
        if a.bodyMemory == nil, s.counts.keys.contains(where: { $0.hasPrefix("DS2 ") && $0.count == 6 }) {
          Text("DS2 · complete frames only. Module identity and fault meanings are unverified.")
            .foregroundStyle(amber)
        }
        if s.counts.keys.contains(where: { $0.hasPrefix("I-bus ") }) {
          Text("I-bus · a timing match alone cannot prove forwarding through the cluster.")
            .foregroundStyle(amber)
        }
        if a.sequenceGaps > 0 {
          Text("Incomplete capture · \(a.sequenceGaps) sequence gaps or resets").foregroundStyle(
            amber)
        }
        if a.truncated {
          Text(
            a.clipStatus == nil
              ? "Incomplete recording. Only the available data can be exported."
              : "Incomplete clip. Verify the session report."
          ).foregroundStyle(amber)
        }
        if let search = a.vinSearch {
          Text("VIN search · " + search.reason)
            .foregroundStyle(s.sourceIndex.identity == nil ? amber : mint)
            .fixedSize(horizontal: false, vertical: true)
        }
        if !a.vins.isEmpty {
          ForEach(a.vins.prefix(2), id: \.self) { vin in
            HStack {
              Text(vin).font(.body.monospaced()).textSelection(.enabled)
              if a.vinSearch == nil, let p = identify(vin: vin) {
                Text("Candidate · \(String(p.year)) \(p.engine)").foregroundStyle(mint)
              }
            }
          }
        }
        HStack {
          Text("Sources").font(.headline)
          Spacer()
          TextField("Interface, ID or module", text: $filter).frame(width: 210)
        }
        let diagnostics = Dictionary(uniqueKeysWithValues: a.udsSources.map { ($0.source, $0) })
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 10) {
            if let dashboard = a.dashboardEvidence {
              DashboardFindings(evidence: dashboard)
            } else if s.hasDashboardLog {
              Text("Dashboard comparison unavailable. Check for missing frames, interrupted windows or misplaced marks.")
                .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
            }
            if let coverage = s.fault29Coverage { Fault29Evidence(coverage: coverage) }
            if a.isReadinessRead { ReadinessEvidence(analysis: a, filter: filter) }
            if a.isCalibrationRead {
              CalibrationEvidence(analysis: a, filter: filter)
            }
            if let memory = a.bodyMemory { BodyEvidence(s: s, memory: memory) }
            HeaterEvidence(s: s, a: a)
            if s.raw && !a.exchanges.isEmpty {
              ExchangeEvidence(s: s, analysis: a).id(s.captureRevision)
            }
            CalendarEvidence(s: s, analysis: a)
            if let status = a.clipStatus {
              ClipEvents(analysis: a, status: status).id(s.captureRevision)
            }
            ForEach(
              s.counts.keys.sorted().filter {
                filter.isEmpty || $0.localizedCaseInsensitiveContains(filter)
                  || (a.bodyMemory?.source == $0 && a.bodyMemory?.module.localizedCaseInsensitiveContains(filter) == true)
                  || diagnostics[$0]?.moduleCandidate?.localizedCaseInsensitiveContains(filter)
                    == true
              }, id: \.self
            ) { id in
              Button {
                s.selectedSource = id
                s.page = .explore
              } label: {
                HStack {
                  VStack(alignment: .leading, spacing: 5) {
                    Text(id).font(.body.monospaced().bold())
                    if let row = diagnostics[id] {
                      Text(row.evidence).foregroundStyle(.secondary).font(.callout)
                        .multilineTextAlignment(.leading).fixedSize(
                          horizontal: false, vertical: true)
                    }
                  }
                  Spacer()
                  Text(s.counts[id] == 1 ? "1 packet" : "\(s.counts[id] ?? 0) packets")
                    .foregroundStyle(.secondary)
                  Image(systemName: "chevron.right").foregroundStyle(mint)
                }.card().contentShape(Rectangle())
              }.buttonStyle(.plain)
            }
            if s.counts.isEmpty {
              Text("No valid packets. Check the input mode and file format.").foregroundStyle(amber)
            }
            if !a.obdFrames.isEmpty {
              let frames = a.obdFrames.filter {
                filter.isEmpty || $0.source.localizedCaseInsensitiveContains(filter)
              }
              ObdRecords(s: s, frames: frames)
            }
            if !a.faults.isEmpty {
              Text("Fault records").font(.headline).padding(.top, 8)
              ForEach(a.faults.indices, id: \.self) { i in
                let f = a.faults[i]
                HStack {
                  Text(f.code).tagText(amber)
                  Text(f.source)
                  Spacer()
                  switch f.service {
                  case 0x43: Text("Stored")
                  case 0x47: Text("Pending")
                  case 0x4A: Text("Permanent")
                  default:
                    Text(f.status.map { String(format: "Status %02X", $0) } ?? "No status byte")
                  }
                  Button("Look up") {
                    s.query = f.code
                    s.libraryTab = .faults
                    s.page = .library
                  }
                }
              }
            }
          }
        }
      } else {
        Spacer()
        VStack(spacing: 18) {
          Image(systemName: "waveform.path.ecg.rectangle").font(.system(size: 44)).foregroundStyle(
            mint)
          Text("Start a session").font(.title2.bold())
          Text(
            "Open responses for ISO-TP, KWP, DS2, I-bus or paired pin 8 recordings. Choose raw CAN for candump traffic or a logger CSV (epoch,seq,ms,id,dlc,data)."
          ).multilineTextAlignment(.center).foregroundStyle(.secondary).frame(maxWidth: 430)
            .fixedSize(horizontal: false, vertical: true)
          if s.personalProfile {
            Text("Record dashboard listens to MS-CAN for three minutes while parked. Minute timing runs automatically. Close other diagnostic tools first.")
              .multilineTextAlignment(.center).foregroundStyle(.secondary).frame(maxWidth: 430)
              .fixedSize(horizontal: false, vertical: true)
          }
          Button("Inspect a USB adapter") { s.page = .adapter }
        }.frame(maxWidth: .infinity)
        Spacer()
        Text("UTF-8 · 8 MiB maximum · 100,000 lines").foregroundStyle(
          .secondary)
      }
    }
  }
  func metric(_ label: String, _ count: Int) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      Text(label).foregroundStyle(.secondary).font(.callout)
      Text(String(count)).font(.title2.bold()).monospacedDigit()
    }.card()
  }
  var library: some View {
    VStack(alignment: .leading, spacing: 15) {
      if s.sdd != nil && !breakpointNote(year: s.profile.year).isEmpty {
        Text(breakpointNote(year: s.profile.year)).foregroundStyle(amber).fixedSize(
          horizontal: false, vertical: true)
      }
      if let db = s.sdd, db.hasMeasurements() {
        HStack {
          Picker("Library", selection: $s.libraryTab) {
            Text("Fault codes").tag(Session.LibraryTab.faults)
            if db.hasWorkshop() { Text("Workshop").tag(Session.LibraryTab.workshop) }
            if db.hasGuidance() { Text("Test references").tag(Session.LibraryTab.pinpoints) }
            Text("Measurements").tag(Session.LibraryTab.measurements)
            if db.hasServices() { Text("Services").tag(Session.LibraryTab.services) }
          }.pickerStyle(.segmented).labelsHidden().fixedSize()
          if s.libraryTab == .measurements {
            Spacer()
            Toggle("L322 only", isOn: $s.specificFields)
          }
        }
        switch s.libraryTab {
        case .workshop: workshop(db)
        case .measurements: RecordedMeasurements(s: s, db: db)
        case .pinpoints: TestReferences(s: s, db: db)
        case .services: ServiceReferences(s: s, db: db)
        case .faults: faults
        }
      } else {
        faults
      }
    }
  }
  private func workshop(_ db: Sdd) -> some View {
    let tooLong = s.workshopQuery.utf8.count > 160
    let rows = db.searchWorkshop(year: s.profile.year, engine: s.profile.engine,
      query: s.workshopQuery, loggerOnly: s.loggerOnly)
    return VStack(alignment: .leading, spacing: 12) {
      HStack {
        TextField("Symptom, component, module or code", text: $s.workshopQuery)
          .textFieldStyle(.roundedBorder)
        Text(rows.count == 1 ? "1 match" : "\(rows.count) matches").tagText()
        Toggle("Data logger only", isOn: $s.loggerOnly)
          .help("Limit results to references that mention a data logger.")
      }
      Text("Search the imported English fault checks. A data logger mention does not confirm that a signal is available.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      if rows.isEmpty {
        Text(tooLong ? "Shorten the search to 160 UTF-8 bytes."
          : "No matching workshop checks for this profile and search.")
          .foregroundStyle(amber)
      } else {
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 13) {
            ForEach(rows.indices, id: \.self) { i in definition(rows[i]) }
          }.frame(maxWidth: .infinity, alignment: .leading)
        }.id(s.title + s.workshopQuery + String(s.loggerOnly))
      }
    }
  }

  var faults: some View {
    let rows = s.sdd?.search(year: s.profile.year, engine: s.profile.engine, query: s.query) ?? []
    return VStack(alignment: .leading, spacing: 15) {
      VStack(alignment: .leading, spacing: 10) {
        HStack {
          Label("SDD 169  /  L322", systemImage: "books.vertical").font(.headline)
          Spacer()
          if let db = s.sdd, (!db.hasGuidance() || !db.hasServiceRules() || !db.hasWorkshop()) && !s.importing {
            Button("Update library…") { s.selectInstaller() }
          } else if s.sdd != nil && !s.importing {
            Text("IMPORTED").tagText()
          } else if s.importing {
            ProgressView().controlSize(.small)
            Text("Verifying and importing…")
          } else {
            Link(
              "JLR downloads ↗",
              destination: URL(string: "https://topix.jaguar.jlrext.com/topix/ui/mylinks")!)
            Button("Import installer…") { s.selectInstaller() }
          }
        }
        Text(
          s.sdd == nil
            ? "Select your licensed SDD_169.00.001_FULL.exe to index English faults, workshop checks, tests, service references and measurements locally. The installer will never run."
            : (s.profile.year < 2004
              ? "No year group mapped for this profile. Check the vehicle build date and workshop documentation."
              : "Filtered by year group and engine family. Confirm the responding module and fault suffix before using a match.")
        )
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }.card()
      HStack {
        TextField(s.sdd == nil ? "Code or prefix" : "Code or module prefix", text: $s.query)
          .textFieldStyle(.roundedBorder)
        if s.sdd != nil { Text(rows.count == 1 ? "1 match" : "\(rows.count) matches").tagText() }
      }
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 13) {
          ForEach(rows.indices, id: \.self) { i in
            definition(rows[i])
          }
          references
        }.frame(maxWidth: .infinity, alignment: .leading)
      }.id(s.title + s.query)
    }
  }
  func definition(_ d: Definition) -> some View {
    VStack(alignment: .leading, spacing: 9) {
      HStack {
        Text(d.code).font(.system(.headline, design: .monospaced))
        Text(d.module).tagText()
        Spacer()
        Text(d.group + "  ·  " + (d.engine.isEmpty ? "No engine qualifier" : d.engine))
          .font(.caption.monospaced()).foregroundStyle(.secondary)
      }
      Text(d.description).fixedSize(horizontal: false, vertical: true)
      WorkshopLink(s: s, definition: d)
      if !d.possibleCauses.isEmpty {
        DisclosureGroup("Possible causes (\(d.possibleCauses.count))") {
          VStack(alignment: .leading, spacing: 6) {
            ForEach(d.possibleCauses, id: \.self) { text in
              Text("•  " + text).fixedSize(horizontal: false, vertical: true)
            }
          }.frame(maxWidth: .infinity, alignment: .leading).padding(.top, 6)
        }.tint(mint)
      }
    }.textSelection(.enabled).card()
  }
  var references: some View {
    let index = charts(year: s.profile.year, engine: s.profile.engine, query: s.query)
    let diesel = s.profile.engine == "3.6 TDV8"
    let extra = lookup(query: s.query).filter { diesel || $0.hasPrefix("C1A") }
    let matches = extra + (index?.codes.map { $0 + "   ·   LM chart reference" } ?? [])
    return VStack(alignment: .leading, spacing: 13) {
      Text("Workshop references").font(.headline)
      if let index, let url = URL(string: index.url) {
        Link("Open matching LM chart index ↗", destination: url)
      }
      Text(
        (diesel
          ? "3.6 TDV8 engine codes are L320 cross-references. "
          : (index == nil
            ? "No engine index for this profile. " : "Chart entries are identifiers only. "))
          + "Ride level bulletin LTB00269 requires a VIN applicability check."
      ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      ForEach(matches, id: \.self) { m in
        Text(m).font(.body.monospaced()).textSelection(.enabled)
        Divider()
      }
    }
  }
  var adapter: some View {
    let review = s.serialReview(action)
    let targets = action.routes(year: s.profile.year)
    return VStack(alignment: .leading, spacing: 16) {
      HStack {
        Button("Scan USB") { s.scan() }
        TextField("Vendor:product ID", text: $device).frame(width: 145)
        Button("Read descriptors") { s.usb = usbDescriptors(id: device) }.disabled(device.isEmpty)
        Spacer()
        Button("Save output…") { s.save(s.usb, "USB.txt") }
      }.disabled(s.busy)
      VStack(alignment: .leading, spacing: 12) {
        HStack {
          Text("MongoosePro JLR").font(.title3.bold())
          Spacer()
          Text("18E1:0104").tagText()
        }
        HStack {
          Picker("Operation", selection: $action) {
            ForEach(AdapterAction.allCases.filter { $0 != .dashboard }, id: \.self) { item in Text(item.label).tag(item) }
          }.labelsHidden().fixedSize()
          if action.serialDiagnostic {
            Text("USB serial").tagText()
          } else if action != .bench {
            Picker("Transport", selection: $s.transportSerial) {
              Text("Direct USB").tag(false)
              Text("USB serial").tag(true)
            }.labelsHidden().pickerStyle(.segmented).frame(width: 198)
          }
          Button("Review and run…") { adapterConfirmation = s.adapterReview(action, route: route) }
            .disabled(
              !action.supports(s.profile) || (action.replacesSession && s.unsavedLog != nil)
                || (action.scansModules && targets.isEmpty) || (action.usesDS2 && review == nil))
          if s.adapterActive { ProgressView().controlSize(.small) }
        }.disabled(s.busy)
          .alert(item: $adapterConfirmation) { approved in
            let button = approved.action == .timeline
              ? "Choose folder…"
              : approved.action == .hsWatch ? "Listen and record"
              : approved.action.replacesSession ? "Run on test bus" : "Vehicle disconnected · Run"
            return Alert(
              title: Text(approved.action.label + "?"),
              message: Text(approved.warning),
              primaryButton: .default(Text(button)) {
                guard approved == s.adapterReview(action, route: route) else {
                  s.notice = "The setup changed. Review the operation again."
                  return
                }
                s.runAdapter(approved.action, route: approved.route, serial: approved.serial)
              }, secondaryButton: .cancel())
          }
        if action.selectable {
          Picker("Network", selection: $route) {
            ForEach(CanRoute.allCases, id: \.self) { r in Text(r.label).tag(r) }
          }.pickerStyle(.segmented).disabled(s.busy)
        }
        Text(action.details(s.transportSerial)).foregroundStyle(.secondary).fixedSize(
          horizontal: false, vertical: true)
        if action == .timeline {
          TimelinePanel(s: s)
        } else if action.usesDS2 {
          DS2ReferencePanel(s: s, action: action, review: review)
        } else if action == .pin8 {
          Text("An acknowledgement cannot verify the wiring, parity or I-bus access.")
            .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        } else if action.identifiesVehicle {
          HStack {
            Text("No year or engine selection needed").font(.headline)
            Spacer()
            if s.activeSurvey != nil && s.surveyAction == action {
              Text("\(s.surveyStep) of \(action == .vin29 ? 4 : vinSearchRoutes().count)").monospacedDigit()
              Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopSurvey() }
                .disabled(s.stopping)
            } else {
              Text(action == .vin29 ? "HS · 29-bit" : "11-bit → 29-bit").tagText()
            }
          }
          Text(action == .vin29
            ? "Isolated bench only · HS on 6/14 · 500 kbit/s · Compare the VIN to the vehicle."
            : "Isolated bench only · HS on 6/14 and MS on 3/11 · Logs can contain the VIN.")
            .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        } else if action.scansModules {
          if targets.isEmpty {
            Text(action.unsupportedYear).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          } else {
            let hs = targets.filter { $0.source.hasPrefix("hs0 ") }.count
            HStack {
              Text(
                String(s.profile.year) + "   ·   " + (s.profile.year < 2010 ? "29-bit" : "11-bit")
              ).font(.headline)
              if hs > 0 { Text("HS  \(hs)").tagText() }
              Text("MS  \(targets.count - hs)").tagText()
              Spacer()
              if s.activeSurvey != nil && s.surveyAction == action {
                Text("\(s.surveyStep) of \(targets.count)").monospacedDigit()
                Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopSurvey() }.disabled(
                  s.stopping)
              } else {
                Text("Candidate addresses").foregroundStyle(.secondary)
              }
            }
            if s.activeSurvey != nil && s.surveyAction == action {
              SurveyActivity(lines: s.surveyActivity)
            }
            if action == .media {
              Text(targets.map(\.module).joined(separator: "   ")).font(.callout.monospaced())
                .fixedSize(horizontal: false, vertical: true)
              Text("Isolated bench only · MS-CAN on 3/11 · 125 kbit/s").foregroundStyle(amber)
            } else {
              Text("Isolated test buses only · HS on 6/14, then MS on 3/11").foregroundStyle(amber)
            }
          }
        } else if action.serialDiagnostic {
          Text(action == .hsWatch ? "Listen only · Park safely · Changes in traffic do not prove ignition state."
            : action.supports(s.profile)
            ? "Isolated bench only · HS on 6/14 · 500 kbit/s · Save the session before the next check."
            : "Select 2008 · 3.6 TDV8 to enable this check.")
            .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
          if s.activeSurvey != nil && s.surveyAction == action {
            SurveyActivity(lines: s.surveyActivity)
          }
        } else if action.usesExtendedObd {
          Text("Isolated bench only · HS 29-bit · 500 kbit/s on 6/14").foregroundStyle(amber)
        } else if action.usesCAN {
          Text("Isolated test bus only · " + (action.selectable ? route : .hs11).wiring)
            .foregroundStyle(amber)
        }
        if s.activeDS2 != nil {
          Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopDS2() }.disabled(
            s.stopping)
        } else if s.activeSurvey != nil && !s.recordingDashboard && (s.surveyAction != action || action.serialDiagnostic || (action.readsObd && !action.identifiesVehicle)) {
          HStack {
            Text(s.surveyAction.label)
            if s.surveyAction == .hsWatch {
              Text("Window \(s.surveyStep) of 12").monospacedDigit()
            }
            Spacer()
            Button(s.stopping ? "Stopping…" : s.surveyAction == .hsWatch ? "Stop recording" : "Stop after request") { s.stopSurvey() }
              .disabled(s.stopping)
          }
        }
        if s.unsavedLog != nil {
          Button("View and save capture") { s.page = .reader }
        }
      }.card()
      HStack {
        Text("Output").font(.headline)
        Spacer()
        Button("Open USBPcap…") { s.openUSBRecording() }.disabled(s.busy)
        Button("Compare GM II stream…") { s.compare() }.disabled(s.busy)
      }
      ScrollView {
        Text(s.usb).font(.body.monospaced()).textSelection(.enabled).frame(
          maxWidth: .infinity, alignment: .leading)
      }.card()
      Text("Review device details and VINs before sharing.")
        .foregroundStyle(amber)
    }
  }
}

struct USBRecordingPanel: View {
  @ObservedObject var s: Session
  let recording: USBRecording
  @State private var export: USBRecording.Approval?

  var body: some View {
    VStack(alignment: .leading, spacing: 15) {
      HStack {
        Label(recording.name, systemImage: "doc.text").font(.headline).lineLimit(1)
          .truncationMode(.middle)
        Spacer()
        if s.busy { ProgressView().controlSize(.small) }
        Button("Open USBPcap…") { s.openUSBRecording() }.disabled(s.busy)
        Button("Close") { s.usbRecording = nil }
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 14) {
          VStack(alignment: .leading, spacing: 10) {
            Text("USB recording").font(.headline)
            Text((recording.result ?? recording.initial).summary)
              .font(.callout.monospaced()).textSelection(.enabled)
              .fixedSize(horizontal: false, vertical: true)
          }.card()
          if recording.canExportFrames {
            VStack(alignment: .leading, spacing: 10) {
              HStack {
                Text(recording.initial.responses ? "CAN responses" : "Raw CAN").font(.headline)
                Spacer()
                Button("Save CAN log…") { s.saveUSBCAN(recording.revision) }
                  .buttonStyle(.borderedProminent).disabled(s.busy)
              }
              Text("Received frames only. The log may contain VINs.").foregroundStyle(amber)
              Text("To inspect the saved log, choose " + recording.openFrames + ".")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }.card()
          }
          if recording.initial.ds2 {
            VStack(alignment: .leading, spacing: 12) {
              Text("DS2 reference").font(.headline)
              Text("Use the module and VIN from the original diagnostic report. These labels cannot verify the vehicle or controller.")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
              HStack(spacing: 12) {
                Picker("Module", selection: Binding(
                  get: { recording.module }, set: { s.usbRecording?.module = $0 }
                )) {
                  Text("Choose…").tag("")
                  ForEach(USBRecording.modules, id: \.self) { Text($0).tag($0) }
                }.frame(width: 161)
                TextField("17-character VIN", text: Binding(
                  get: { recording.vin }, set: { s.usbRecording?.vin = $0 }
                )).textFieldStyle(.roundedBorder).font(.body.monospaced())
                  .accessibilityLabel("VIN from original report")
                Button("Check labels") { s.checkUSBLabels() }.disabled(!recording.canCheck)
              }.disabled(s.busy)
              if let review = recording.result?.review, let approval = recording.approval {
                Divider()
                Text(review).font(.callout.monospaced()).textSelection(.enabled)
                  .fixedSize(horizontal: false, vertical: true)
                HStack {
                  Text("JSONL includes the VIN and module identity.").foregroundStyle(amber)
                  Spacer()
                  Button("Save reference…") { export = approval }
                    .buttonStyle(.borderedProminent).disabled(s.busy)
                }
              }
            }.card()
          }
        }
      }
      Text("The USB file stays on this Mac, separate from the open session. No commands are sent.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
    .alert(item: $export) { approved in
      Alert(
        title: Text("Save a DS2 reference for " + approved.module + "?"),
        message: Text("Confirm an independent, successful read from this exact controller for VIN " + approved.vin + ". Never use a simulated read as a reference. A bench read needs separate approval."),
        primaryButton: .default(Text("Confirm and save…")) { s.saveUSBReference(approved) },
        secondaryButton: .cancel())
    }
  }
}

struct Explorer: View {
  @ObservedObject var s: Session
  @State private var start = "0"
  @State private var width = "8"
  @State private var scale = "1"
  @State private var bias = "0"
  @State private var prefix = ""
  @State private var little = false
  @State private var signed = false
  @State private var points = [Reading]()
  @State private var signal = ""
  @State private var custom = false
  @State private var result = ""
  var body: some View {
    if let a = s.capture, !s.counts.isEmpty {
      let packets = a.packets.filter { $0.source == s.selectedSource }
      let readings = a.samples.filter { $0.source == s.selectedSource }
      let available = Set(readings.map { $0.signal }).sorted()
      let channel = available.contains(signal) ? signal : available.first ?? ""
      let series = custom || available.isEmpty ? points : readings.filter { $0.signal == channel }
      VStack(alignment: .leading, spacing: 12) {
        HStack {
          Picker("Source", selection: $s.selectedSource) {
            ForEach(s.counts.keys.sorted(), id: \.self) { Text($0).tag($0) }
          }.frame(maxWidth: 260)
          Spacer()
          if s.raw { EventReviewButton(s: s) }
          if !available.isEmpty {
            Picker(
              "Signal",
              selection: Binding(
                get: { channel },
                set: {
                  signal = $0
                  custom = false
                })
            ) {
              ForEach(available, id: \.self) { Text($0).tag($0) }
            }.frame(maxWidth: 200)
            Button("Decoded") { custom = false }
          }
        }
        HStack {
          TextField("Hex prefix", text: $prefix).frame(maxWidth: 120)
          Text("Bit").foregroundStyle(.secondary)
          TextField("Start", text: $start).frame(width: 48)
          Text("Width").foregroundStyle(.secondary)
          TextField("Bits", text: $width).frame(width: 44)
          Toggle("Signed", isOn: $signed)
          Toggle("Little endian", isOn: $little)
        }
        HStack {
          Text("Scale")
          TextField("Scale", text: $scale).frame(width: 70)
          Text("Offset")
          TextField("Offset", text: $bias).frame(width: 70)
          Button("Plot field") {
            guard let bit = UInt32(start), let w = UInt8(width), (1...32).contains(w),
              let factor = Double(scale), let offset = Double(bias)
            else {
              s.notice = "Enter a bit offset, 1–32 bits and numeric scale and offset."
              return
            }
            let spec = Field(
              source: s.selectedSource, prefix: prefix, startBit: bit, bits: w,
              littleEndian: little, signed: signed, scale: factor, bias: offset)
            points = previewField(field: spec, packets: packets)
            custom = true
            result =
              "Hypothesis · bit \(bit) / \(w) bits · \(little ? "LE":"BE") · ×\(factor) + \(offset)"
            if points.isEmpty {
              s.notice = "No matching payload. Check the hex prefix and bit range."
            }
          }
          Spacer()
          if s.sdd?.hasMeasurements() == true {
            Button("SDD fields") {
              s.libraryTab = .measurements
              s.measureRecorded = true
              s.page = .library
            }
          }
          Button("Export CSV") {
            s.save(
              ReadingCSV.export(series, header: "time,value", state: \.state) { "\($0.time),\($0.value)" },
              "Signal.csv")
          }.disabled(series.isEmpty)
        }
        if !series.isEmpty {
          VStack(alignment: .leading, spacing: 6) {
            Text(custom ? result : channel).foregroundStyle(custom ? amber : mint)
            let history = StateHistory(series)
            if let history { StateSummary(history: history) }
            Trace(samples: series.suffix(3000).map { $0.value }, discrete: history != nil).frame(height: 88)
            Text(
              "Last \(min(series.count,3000)) of \(series.count) samples · latest \(String(format:"%.4g",series.last!.value))"
            ).font(.caption.monospaced())
          }.card()
        }
        Text("Time  /  payload  /  interpretation").font(.headline)
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 9) {
            ForEach(packets.indices, id: \.self) { i in
              let p = packets[i]
              VStack(alignment: .leading, spacing: 4) {
                Text(
                  (p.time < 0 ? "Untimed   " : String(format: "%.4f   ", p.time))
                    + p.bytes.map { String(format: "%02X", $0) }.joined(separator: " ")
                ).font(.body.monospaced()).textSelection(.enabled)
                if let d = p.description { Text(d).foregroundStyle(.secondary) }
              }
              Divider()
            }
          }
        }
      }.onChange(of: s.selectedSource) { _, _ in
        points = []
        custom = false
        signal = ""
      }
    } else {
      Button("Open a session first") { s.page = .reader }
    }
  }
}

struct TimelinePanel: View {
  @ObservedObject var s: Session
  var requested = false
  var body: some View {
    VStack(alignment: .leading, spacing: 11) {
      HStack(spacing: 12) {
        if s.activeTimeline != nil, let p = s.timelineProgress {
          Text(
            p.ready
              ? String(format: "%.1f / %d s", Double(p.elapsedMs) / 1000, Int(s.timelineSeconds))
              : "Opening…"
          ).monospacedDigit()
          Text("HS  \(p.hs)").tagText()
          Text("MS  \(p.ms)").tagText()
          Spacer()
          Button("Mark event (\(p.marks))") { s.markEvent() }.disabled(
            !p.ready || s.stopping || p.marks >= 64)
          Button(s.stopping ? "Stopping…" : "Stop") { s.stopTimeline() }.disabled(s.stopping)
        } else {
          Picker("Limit", selection: $s.timelineSeconds) {
            Text("15 s").tag(UInt16(15))
            Text("1 min").tag(UInt16(60))
            Text("3 min").tag(UInt16(180))
          }.pickerStyle(.segmented).frame(width: 250).disabled(s.busy)
          Spacer()
          if requested {
            Picker("Transport", selection: $s.transportSerial) {
              Text("Direct USB").tag(false)
              Text("USB serial").tag(true)
            }.labelsHidden().pickerStyle(.segmented).frame(width: 210).disabled(s.busy)
          } else if let url = s.timelineFolder {
            Button("Show folder") { NSWorkspace.shared.open(url) }
            Button("Open clip…") { s.openClip() }.disabled(s.busy || s.unsavedLog != nil)
          }
        }
      }
      if let p = s.timelineProgress, s.activeTimeline != nil {
        ProgressView(value: min(1, Double(p.elapsedMs) / 1000 / Double(s.timelineSeconds))).tint(
          mint)
      }
      Text("Isolated bench only · simultaneous reception and electrical silence unverified.")
        .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      Text(
        "Save up to 2 million frames in CSV clips. Mark events to compare one second on each side."
      ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
  }
}

private struct ExchangeEvidence: View {
  @ObservedObject var s: Session
  let analysis: Analysis
  @State private var index = 0

  var body: some View {
    let rows = analysis.exchanges
    if rows.indices.contains(index) {
      let row = rows[index]
      VStack(alignment: .leading, spacing: 10) {
        HStack {
          Text("Recorded exchanges").font(.headline)
          Text(row.routeLabel).tagText()
          Spacer()
          Button { index -= 1 } label: { Image(systemName: "chevron.left") }
            .disabled(index == 0).accessibilityLabel("Previous exchange")
          Menu {
            ForEach(rows.indices, id: \.self) { i in
              let item = rows[i]
              Button("\(i + 1) · " + item.operationLabel + " · " + item.routeLabel) { index = i }
            }
          } label: {
            Text("\(index + 1) of \(rows.count)")
          }.fixedSize().accessibilityLabel("Choose recorded exchange")
          Button { index += 1 } label: { Image(systemName: "chevron.right") }
            .disabled(index + 1 >= rows.count).accessibilityLabel("Next exchange")
        }
        HStack {
          Text(row.operationLabel).fontWeight(.medium)
          Spacer()
          Text(row.responseLabel)
            .foregroundStyle(row.outcome == "Positive" && row.readback != "Different" ? mint : amber)
        }
        HStack {
          Text(row.spanLabel).font(.body.monospaced()).textSelection(.enabled)
          Spacer()
          Button("Request frames") { s.inspect(row.requestSource) }
          Button("Reply frames") { s.inspect(row.replySource) }
        }
        if !row.nearby.isEmpty {
          Text(row.nearby).monospacedDigit().fixedSize(horizontal: false, vertical: true)
        }
        if analysis.exchangeCount > rows.count {
          Text("Showing \(rows.count) of \(analysis.exchangeCount) candidates. Exchanges near events take priority.").foregroundStyle(amber)
        }
        Text(ObservedExchange.caution).foregroundStyle(.secondary)
          .fixedSize(horizontal: false, vertical: true)
      }.card()
    }
  }
}

private struct CalendarEvidence: View {
  @ObservedObject var s: Session
  let analysis: Analysis

  var body: some View {
    ForEach(analysis.clockInputs, id: \.packet) { input in
      let source = analysis.packets[Int(input.packet)].source
      evidence(
        "Time input candidate", source: source, value: "Entry " + input.entry,
        detail: input.timing, note: ClockInput.caution, observation: input.displays)
    }
    if analysis.clockInputCount > analysis.clockInputs.count {
      Text("Showing the first 20 of \(analysis.clockInputCount) time inputs. Inspect frames for the rest.")
        .foregroundStyle(.secondary)
    }
    ForEach(analysis.calendarSteps.indices, id: \.self) { i in
      let step = analysis.calendarSteps[i]
      evidence(
        "Possible time jump", source: step.source, value: step.before + "  →  " + step.after,
        detail: step.frameSummary, note: CalendarStep.caution, step: step)
    }
    ForEach(analysis.calendarCandidates, id: \.source) { clock in
      evidence(
        "Calendar candidate", source: clock.source, value: clock.first + "  →  " + clock.last,
        detail: "\(clock.frames) frames · \(clock.minuteRollovers) minute rollovers · \(analysis.sequenceGaps) log gaps",
        note: "Bytes 2–7 track elapsed time. The source and clock-setting method are unknown.")
    }
  }

  private func evidence(
    _ title: String, source: String, value: String, detail: String, note: String,
    observation: String? = nil, step: CalendarStep? = nil
  ) -> some View {
    VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text(title).font(.headline)
        Text(source).tagText()
        Spacer()
        Button("Inspect frames") { s.inspect(source) }
      }
      HStack(spacing: 12) {
        Text(value).font(.body.monospaced()).textSelection(.enabled)
        if let step { Text(step.shiftLabel).tagText(amber) }
      }
      if let observation { Text(observation).monospacedDigit().fixedSize(horizontal: false, vertical: true) }
      if let step { Text(step.timing).monospacedDigit() }
      Text(detail).foregroundStyle(.secondary)
      Text(note).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }.card()
  }
}

private struct ClipEvents: View {
  let analysis: Analysis
  let status: String
  @State private var index = 0
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Text("CAN recording").font(.headline)
        Text(status.uppercased()).tagText(status == "partial" || analysis.truncated ? amber : mint)
        Spacer()
        if !analysis.markers.isEmpty {
          Picker("Event", selection: $index) {
            ForEach(analysis.markers.indices, id: \.self) { i in
              let m = analysis.markers[i]
              Text(String(format: "#%u · %.3f s", m.number, m.time)).tag(i)
            }
          }.fixedSize()
        }
      }
      if analysis.truncated || analysis.damaged > 0 || status == "partial" {
        Text("Incomplete or damaged clip. Comparisons withheld.").foregroundStyle(amber)
      } else if analysis.markers.indices.contains(index) {
        let m = analysis.markers[index]
        Text("\(m.changed) of \(m.compared) sources changed stable bits · 1 s before and after")
          .font(.callout.bold())
        Text(
          "Two or more samples per side, same length. Values show only the masked bits. Timing alone cannot establish cause."
        ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        ForEach(m.differences, id: \.self) { diff in
          Text(diff).font(.callout.monospaced()).textSelection(.enabled).fixedSize(
            horizontal: false, vertical: true)
        }
        if m.changed > 20 { Text("Showing the first 20 sources.").foregroundStyle(.secondary) }
      } else {
        Text("No markers in this clip. Times use the recorder’s elapsed clock.").foregroundStyle(
          .secondary)
      }
    }.card()
  }
}

private struct HeaterEvidence: View {
  @ObservedObject var s: Session
  let a: Analysis

  var body: some View {
    if let label = a.events.first(where: { $0.hasPrefix("AHCM candidate") }) {
      VStack(alignment: .leading, spacing: 9) {
        Text("Auxiliary heater · DS2").font(.headline)
        Text(label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        ForEach(a.heaterFaults.indices, id: \.self) { i in
          let entry = a.heaterFaults[i]
          Divider()
          HStack {
            Text(entry.code).font(.body.monospaced().bold()).textSelection(.enabled)
            Text("Possible occurrence byte · \(entry.occurrences)").foregroundStyle(.secondary)
          }
          if (2007...2009).contains(s.profile.year), s.profile.engine == "3.6 TDV8",
            let db = s.sdd
          {
            let hits = db.search(year: s.profile.year, engine: s.profile.engine, query: entry.code)
              .filter { $0.module == "AHCM" && $0.group == "MY07" && $0.code == entry.code }
            ForEach(hits.indices, id: \.self) { index in
              Text(hits[index].description).fixedSize(horizontal: false, vertical: true)
            }
            if hits.isEmpty {
              Text("No matching MY07 AHCM definition.").foregroundStyle(.secondary)
            }
          }
        }
        Text("Local code candidates only. Current fault status and heater operation are unknown.")
          .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        if let db = s.sdd, (2007...2009).contains(s.profile.year), s.profile.engine == "3.6 TDV8" {
          HStack {
            Button("Heater codes") {
              s.query = "AHCM"
              s.libraryTab = .faults
              s.page = .library
            }
            if db.hasGuidance() {
              Button("Test references") {
                s.query = "AHCM"
                s.libraryTab = .pinpoints
                s.page = .library
              }
            }
          }
        }
      }.card()
    }
    ForEach(a.heaterTraces, id: \.source) { trace in
      VStack(alignment: .leading, spacing: 8) {
        HStack {
          Text("Auxiliary heater · CAN candidate").font(.headline)
          Text(trace.source).tagText()
          Spacer()
          Button("View channels") {
            s.focusMeasurement = trace.source
            s.page = .signals
          }
        }
        Text(
          "\(trace.paired) matched pairs · \(trace.requests) requests · \(trace.replies) replies")
        if trace.statusCount > 0 {
          Text("Status bits disagree on \(trace.conflicts) of \(trace.statusCount) replies.")
            .foregroundStyle(amber)
        }
        Text(
          "2010 reference only. Only paired reads appear in Telemetry. Fan units and flame status are unverified."
        )
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }.card()
    }
  }
}

struct DS2ReferencePanel: View {
  @ObservedObject var s: Session
  let action: AdapterAction
  let review: String?

  var body: some View {
    if let review {
      ScrollView {
        Text(review).font(.callout.monospaced()).textSelection(.enabled).fixedSize(
          horizontal: false, vertical: true
        )
        .frame(maxWidth: .infinity, alignment: .leading)
      }.frame(maxHeight: 95)
    } else {
      Text(
        "Requires a labelled pin 8 JSONL from an independent read of the same module. Match the year and engine in the sidebar."
      ).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
    }
    HStack {
      Button("Open reference…") { s.open() }.disabled(s.busy || s.unsavedLog != nil)
      Link("Recording format ↗", destination: action.referenceGuide)
    }
  }
}

private struct DashboardProgress: View {
  @ObservedObject var s: Session
  private var remaining: String {
    let seconds = 2 * max(0, 91 - max(1, s.surveyStep))
    return String(format: "%d:%02d remaining", seconds / 60, seconds % 60)
  }
  private var hint: String {
    if s.stopping { return "Finishing the partial recording…" }
    if s.surveyStep == 0 { return "Checking the USB serial adapter…" }
    if s.surveyStep <= 3 { return "Leave the display unchanged for the first few seconds." }
    if s.surveyStep > 87 || s.displayMarks >= 32 { return "Leave the display unchanged until recording finishes." }
    if s.displayMarks == 0 { return "Minute timing needs no marks. To compare display changes too, mark each change you see while parked." }
    if !s.canMarkDisplay { return "Mark saved. Wait for the button before the next change." }
    if s.displayMarks >= 3 { return "Let the recording finish. You can mark more changes if needed." }
    return "Keep using the same control. Vary the pauses and try to return to the first display."
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 20) {
      HStack {
        Label("Dashboard recording", systemImage: "waveform").font(.title2.bold())
        Spacer()
        Text("MS-CAN  ·  29 BIT").tagText()
      }
      VStack(alignment: .leading, spacing: 10) {
        HStack {
          Text("Window \(s.surveyStep) of 90").monospacedDigit()
          Spacer()
          Text(remaining).foregroundStyle(.secondary).monospacedDigit()
        }
        ProgressView(value: Double(max(0, s.surveyStep - 1)), total: 90).tint(mint)
      }
      Divider()
      HStack(spacing: 12) {
        Button { s.markDisplay() } label: {
          Label("Mark display change", systemImage: "flag.fill").padding(.horizontal, 6)
        }.buttonStyle(.borderedProminent).controlSize(.large).disabled(!s.canMarkDisplay)
        Text(s.displayMarks == 0 ? "Optional" : s.displayMarks < 3 ? "\(s.displayMarks) of 3 marks" : "\(s.displayMarks) marks saved").font(.headline).monospacedDigit()
          .foregroundStyle(s.displayMarks >= 3 ? mint : .secondary)
      }
      Text(hint).font(.body).fixedSize(horizontal: false, vertical: true)
      Divider()
      Text("Recent traffic").font(.headline)
      if s.surveyActivity.isEmpty {
        Text("Waiting for the first complete window…").foregroundStyle(.secondary)
      } else {
        SurveyActivity(lines: s.surveyActivity)
      }
      Spacer(minLength: 0)
      Text("Marks stay in the local log. Stopping early saves a partial recording without a comparison.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }.card()
  }
}

private struct DashboardFindings: View {
  let evidence: DashboardEvidence
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Label("Dashboard timing", systemImage: "waveform").font(.headline)
        Spacer()
        Text("\(evidence.markers) marks").tagText()
      }
      ForEach(evidence.lines.indices, id: \.self) { i in
        Text(evidence.lines[i]).font(.callout).fixedSize(horizontal: false, vertical: true)
      }
    }.textSelection(.enabled).card()
  }
}
