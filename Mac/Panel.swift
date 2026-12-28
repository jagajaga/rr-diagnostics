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
struct Trace: View {
  let samples: [Double]
  var body: some View {
    Canvas { c, size in
      let low = samples.min() ?? 0
      let span = max((samples.max() ?? 0) - low, 0.001)
      var curve = Path()
      for (i, v) in samples.enumerated() {
        let x = Double(i) * size.width / Double(max(samples.count - 1, 1))
        let y = (size.height - 12) * (0.94 - 0.88 * (v - low) / span) + 6
        if i == 0 {
          curve.move(to: CGPoint(x: x, y: y))
        } else {
          curve.addLine(to: CGPoint(x: x, y: y))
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
  @State private var adapterConfirmation = false
  @State private var discardConfirmation = false
  @State var action = AdapterAction.bench
  @State var route = CanRoute.hs29
  @State var serial = false
  var initialClient = Client.codex
  var initialUSB = false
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
          if [.modules, .signals, .workshop].contains(s.page) {
            Text("SIMULATION ONLY").tagText(amber)
          } else if s.page == .adapter {
            Text("EXPERIMENTAL").tagText(amber)
          } else {
            Text("READ ONLY").tagText()
          }
        }
        Group {
          switch s.page {
          case .modules: modules
          case .signals: signals
          case .workshop: workshop
          case .reader: reader
          case .explore: Explorer(s: s)
          case .library: library
          case .assistant:
            ConnectionView(s: s, initialClient: initialClient, initialUSB: initialUSB)
          case .adapter: adapter
          }
        }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
      }.padding(26).background(base)
    }.foregroundStyle(Color.white).tint(mint).preferredColorScheme(.dark)
      .frame(minWidth: 940, minHeight: 660)
      .alert(item: $s.pending) { c in
        Alert(
          title: Text("Confirm simulation change"), message: Text(c.label),
          primaryButton: .destructive(Text("Confirm")) { s.confirm(c) }, secondaryButton: .cancel())
      }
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
      ForEach(Page.allCases, id: \.self) { p in
        if p == .modules {
          Divider().padding(.vertical, 4)
          Text("SIMULATOR").font(.caption.bold()).foregroundStyle(amber)
        }
        Button {
          s.page = p
        } label: {
          HStack(spacing: 10) {
            Image(systemName: p.icon).frame(width: 22)
            Text(p.rawValue).fontWeight(.medium)
            Spacer()
          }.padding(10).contentShape(Rectangle()).foregroundStyle(
            s.page == p ? mint : .white.opacity(0.75)
          ).background(
            s.page == p ? mint.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 8))
        }.buttonStyle(.plain)
      }
      Spacer()
      if s.recording {
        Button("Stop recording · \(s.count)") { s.recording = false }.foregroundStyle(amber)
      }
      Label(s.adapterActive ? "USB in use" : "Adapter idle", systemImage: "cable.connector")
        .fontWeight(.medium)
      Text("Hardware unverified").foregroundStyle(.secondary).font(.callout)
    }.padding(19).frame(width: 218).background(Color(red: 0.092, green: 0.114, blue: 0.124))
  }
  var modules: some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Text("Six simulated modules").font(.headline)
        Spacer()
        Button("Save report") { s.save(s.report, "Simulation.txt") }
      }
      Text(s.profile.network).foregroundStyle(.secondary)
      ScrollView {
        LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
          ForEach(s.live.modules.indices, id: \.self) { i in
            let m = s.live.modules[i]
            VStack(alignment: .leading, spacing: 10) {
              HStack {
                Text(m.name).font(.system(size: 16, weight: .semibold))
                Spacer()
                Text(m.bus).font(.caption.monospaced()).foregroundStyle(.secondary)
              }
              Text(m.detail).font(.callout).foregroundStyle(.secondary).fixedSize(
                horizontal: false, vertical: true)
              HStack {
                if let code = m.codes.first {
                  Button {
                    s.query = code
                    s.libraryTab = .faults
                    s.page = .library
                  } label: {
                    Text(code).tagText(amber)
                  }.buttonStyle(.plain)
                  Spacer()
                  Button("Clear…") {
                    s.pending = Change(
                      key: "clear",
                      label:
                        "Clear \(code) from \(m.name)? Save a report first to preserve the simulated evidence.",
                      index: i)
                  }
                } else {
                  Text("No stored codes").tagText()
                }
              }
            }.card()
          }
        }
        VStack(alignment: .leading, spacing: 10) {
          Text("Identify by VIN").font(.headline)
          HStack {
            TextField("Enter 17 characters", text: $s.vin).font(.body.monospaced())
            if let p = identify(vin: s.vin) {
              Button("Use \(String(p.year)) \(p.engine)\(p.dpf ? " · DPF":"")") { s.choose(p) }
            } else if !s.vin.isEmpty {
              Text("Unrecognized VIN").foregroundStyle(amber)
            }
          }
        }.card().padding(.top, 6)
      }
    }
  }
  var signals: some View {
    let i = s.selected
    let values = s.points.map { $0[i] }
    return VStack(alignment: .leading, spacing: 18) {
      HStack {
        Picker("Channel", selection: $s.selected) {
          ForEach(channels.indices, id: \.self) { j in Text(channels[j]).tag(j) }
        }.frame(width: 240)
        Spacer()
        Button(s.recording ? "Stop" : "Record") { s.recording.toggle() }
        Button("CSV · \(s.count)") { s.exportCSV() }.disabled(s.count == 0)
      }
      VStack(alignment: .leading, spacing: 16) {
        Text(String(format: "%.2f %@", s.live.values[i], units[i])).font(
          .system(size: 36, weight: .medium, design: .rounded)
        ).monospacedDigit()
        Trace(samples: values).frame(minHeight: 135)
        Text(
          String(
            format: "Low %.2f   /   High %.2f   ·   %d samples", values.min() ?? 0,
            values.max() ?? 0, values.count)
        ).font(.callout.monospaced()).foregroundStyle(.secondary)
      }.card()
      HStack {
        ForEach(channels.indices, id: \.self) { j in
          VStack(alignment: .leading, spacing: 8) {
            Text(channels[j]).font(.caption).foregroundStyle(.secondary)
            Text(String(format: "%.1f %@", s.live.values[j], units[j])).monospacedDigit()
          }.card()
        }
      }
      Text("Simulated at 2 Hz. CSV includes all five channels. Save before closing.")
        .foregroundStyle(.secondary)
    }
  }
  var workshop: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 12) {
        VStack(alignment: .leading, spacing: 14) {
          Text("Ride level offsets").font(.title3.bold())
          Text(
            "Model offsets in mm. Values and limits are fictional. Never use as calibration specifications."
          ).foregroundStyle(.secondary)
          LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 14) {
            ForEach(0..<4, id: \.self) { i in
              Stepper(value: $s.offsets[i], in: -20...20) {
                Text(
                  ["Front left", "Front right", "Rear left", "Rear right"][i]
                    + "   \(s.offsets[i]) mm"
                ).monospacedDigit()
              }.padding(.horizontal, 8)
            }
          }
          HStack {
            Button("Apply offsets…") {
              s.pending = Change(
                key: "calibrate", label: "Set simulated offsets to \(s.offsets) mm?",
                offsets: s.offsets)
            }.disabled(s.live.pump > 0)
            Spacer()
            Text(String(format: "%.1f bar", s.live.values[4])).monospacedDigit()
            Button(s.live.pump > 0 ? "Running…" : "Test compressor…") {
              s.pending = Change(
                key: "pump", label: "Simulate compressor operation for ten samples?")
            }.disabled(s.live.pump > 0)
          }
        }.card()
        HStack {
          VStack(alignment: .leading, spacing: 12) {
            Text("Service · \(s.live.service) days elapsed").font(.headline)
            Button("Reset counter…") {
              s.pending = Change(key: "service", label: "Reset simulated service history?")
            }
          }.card()
          VStack(alignment: .leading, spacing: 12) {
            Text("Courtesy lighting · \(s.live.lights ? "On":"Off")").font(.headline)
            Button("Toggle setting…") {
              s.pending = Change(key: "lights", label: "Toggle simulated courtesy lighting?")
            }
          }.card()
        }
        Text("Session log").font(.headline).padding(.top, 8)
        ForEach(s.live.history.indices.reversed(), id: \.self) { i in
          Text(s.live.history[i]).font(.callout.monospaced()).foregroundStyle(.secondary)
        }
      }
    }
  }
  var reader: some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        if s.unsavedLog != nil {
          Button("Save CAN log…") { s.saveLog() }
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
        }
        Spacer()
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
          if !s.raw && !s.counts.keys.allSatisfy({ $0.hasPrefix("DS2 ") && $0.count == 6 }) {
            metric("DTC records", a.faults.count)
          }
          if !s.raw { metric("Unknown", Int(a.skipped)) }
          metric("Malformed", Int(a.damaged))
        }
        if s.counts.keys.contains(where: { $0.hasPrefix("DS2 ") && $0.count == 6 }) {
          Text("DS2 · complete frames only. Module identity and fault meanings are unverified.")
            .foregroundStyle(amber)
        }
        if a.sequenceGaps > 0 {
          Text("Incomplete capture · \(a.sequenceGaps) sequence gaps or resets").foregroundStyle(
            amber)
        }
        if a.truncated {
          Text("Stopped at 100,000 lines. Export is partial.").foregroundStyle(amber)
        }
        if !a.vins.isEmpty {
          ForEach(a.vins.prefix(2), id: \.self) { vin in
            HStack {
              Text(vin).font(.body.monospaced()).textSelection(.enabled)
              if let p = identify(vin: vin) {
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
            ForEach(
              s.counts.keys.sorted().filter {
                filter.isEmpty || $0.localizedCaseInsensitiveContains(filter)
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
            "Use responses for ISO-TP, KWP or DS2 recordings. Choose raw CAN for candump traffic or a logger CSV (epoch,seq,ms,id,dlc,data)."
          ).multilineTextAlignment(.center).foregroundStyle(.secondary).frame(maxWidth: 430)
            .fixedSize(horizontal: false, vertical: true)
          Button("Inspect a USB adapter") { s.page = .adapter }
          Button("Explore a synthetic session") {
            if let url = Bundle.main.url(forResource: "sample", withExtension: "log") {
              s.read(url, synthetic: true)
            }
          }.disabled(s.busy)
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
            if db.hasGuidance() { Text("Test references").tag(Session.LibraryTab.pinpoints) }
            Text("Measurements").tag(Session.LibraryTab.measurements)
          }.pickerStyle(.segmented).labelsHidden().frame(maxWidth: 408)
          if s.libraryTab == .measurements {
            Spacer()
            Toggle("L322 only", isOn: $s.specificFields)
          }
        }
        switch s.libraryTab {
        case .measurements: RecordedMeasurements(s: s, db: db)
        case .pinpoints: TestReferences(s: s, db: db)
        case .faults: faults
        }
      } else {
        faults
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
          if let db = s.sdd, !db.hasGuidance() && !s.importing {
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
            ? "Select your licensed SDD_169.00.001_FULL.exe to index English faults, test references and measurements locally. The installer will never run."
            : (s.profile.year < 2004
              ? "No year group mapped for this profile. Check the vehicle build date and workshop documentation."
              : "Filtered by year group and engine family. Confirm the responding module and fault suffix before using a match.")
        )
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }.card()
      HStack {
        TextField(s.sdd == nil ? "Code or prefix" : "Code or module prefix", text: $s.query)
          .textFieldStyle(.roundedBorder)
        if s.sdd != nil { Text("\(rows.count) matches").tagText() }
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
    let targets = action == .survey ? surveyRoutes(year: s.profile.year) : []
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
            ForEach(AdapterAction.allCases, id: \.self) { item in Text(item.label).tag(item) }
          }.labelsHidden().fixedSize()
          if action != .bench {
            Picker("Transport", selection: $serial) {
              Text("Direct USB").tag(false)
              Text("USB serial").tag(true)
            }.labelsHidden().pickerStyle(.segmented).frame(width: 198)
          }
          Button("Review and run…") { adapterConfirmation = true }
            .disabled(
              (action.usesCAN && s.unsavedLog != nil) || (action == .survey && targets.isEmpty))
          if s.adapterActive { ProgressView().controlSize(.small) }
        }.disabled(s.busy)
          .alert(action.label + "?", isPresented: $adapterConfirmation) {
            Button("Cancel", role: .cancel) {}
            Button(action.usesCAN ? "Run on test bus" : "Vehicle disconnected · Run") {
              s.runAdapter(action, route: route, serial: action != .bench && serial)
            }
          } message: {
            Text(
              (action == .survey ? s.profile.engine + " · " : "")
                + action.warning(route, serial: serial, year: s.profile.year))
          }
        if action.selectable {
          Picker("Network", selection: $route) {
            ForEach(CanRoute.allCases, id: \.self) { r in Text(r.label).tag(r) }
          }.pickerStyle(.segmented).disabled(s.busy)
        }
        Text(action.details(serial)).foregroundStyle(.secondary).fixedSize(
          horizontal: false, vertical: true)
        if action == .survey {
          if targets.isEmpty {
            Text("Two-bus scan available for 2007–12 only.").foregroundStyle(amber)
          } else {
            let hs = targets.filter { $0.source.hasPrefix("hs0 ") }.count
            HStack {
              Text(
                String(s.profile.year) + "   ·   " + (s.profile.year < 2010 ? "29-bit" : "11-bit")
              ).font(.headline)
              Text("HS  \(hs)").tagText()
              Text("MS  \(targets.count - hs)").tagText()
              Spacer()
              if s.activeSurvey != nil {
                Text("\(s.surveyStep) of \(targets.count)").monospacedDigit()
                Button(s.stopping ? "Stopping…" : "Stop after request") { s.stopSurvey() }.disabled(
                  s.stopping)
              } else {
                Text("Candidate addresses").foregroundStyle(.secondary)
              }
            }
            Text("Isolated test buses only · HS on 6/14, then MS on 3/11").foregroundStyle(amber)
          }
        } else if action.usesCAN {
          Text("Isolated test bus only · " + (action.selectable ? route : .hs11).wiring)
            .foregroundStyle(amber)
        }
        if s.unsavedLog != nil {
          Button("View and save capture") { s.page = .reader }
        }
      }.card()
      HStack {
        Text("Output").font(.headline)
        Spacer()
        Button("Compare GM II stream…") { s.compare() }.disabled(s.busy)
      }
      ScrollView {
        Text(s.usb).font(.body.monospaced()).textSelection(.enabled).frame(
          maxWidth: .infinity, alignment: .leading)
      }.card()
      Text("Review device details and VINs before sharing. Save captures before quitting.")
        .foregroundStyle(amber)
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
              (["time,value"] + series.map { "\($0.time),\($0.value)" }).joined(separator: "\n"),
              "Signal.csv")
          }.disabled(series.isEmpty)
        }
        if !series.isEmpty {
          VStack(alignment: .leading, spacing: 6) {
            Text(custom ? result : channel).foregroundStyle(custom ? amber : mint)
            Trace(samples: series.suffix(3000).map { $0.value }).frame(height: 88)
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
                  String(format: "%.4f   ", p.time)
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
