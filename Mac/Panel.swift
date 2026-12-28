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
  @State private var stream = ""
  @State private var device = ""
  var body: some View {
    HStack(spacing: 0) {
      sidebar
      Divider()
      VStack(alignment: .leading, spacing: 18) {
        HStack {
          Text(s.page.rawValue).font(.system(size: 27, weight: .semibold))
          Spacer()
          if [.modules, .signals, .workshop].contains(s.page) {
            Text("SIMULATION ONLY").tagText(amber)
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
          case .library: library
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
        "Fell", isPresented: Binding(get: { !s.notice.isEmpty }, set: { if !$0 { s.notice = "" } })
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
        Text("FELL").tracking(4).font(.title2.bold())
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
      }.accessibilityLabel("Vehicle profile")
        .padding(.bottom, 17)
      ForEach(Page.allCases, id: \.self) { p in
        if p == .reader { Divider().padding(.vertical, 9) }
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
      Label("Vehicle offline", systemImage: "circle.slash").fontWeight(.medium)
      Text("No adapter driver verified").foregroundStyle(.secondary).font(.callout)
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
        Button("Open capture…") { s.open() }.disabled(s.busy)
        Button("Load example") {
          if let u = Bundle.main.url(forResource: "sample", withExtension: "log") { s.read(u) }
        }.disabled(s.busy)
        Spacer()
        if let a = s.capture { Button("Export decoded log") { s.exportTrace(a) } }
      }
      Text(
        "Use response-only 11/29-bit candump or formatted K-line logs up to 8 MiB. Interpretations assume normal ISO-TP addressing and SAE-style fault codes."
      ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      if let a = s.capture {
        Text(
          s.fileName
            + "   ·   \(a.responders.count) candidate IDs   ·   \(a.damaged) malformed   ·   \(a.skipped) unsupported"
        ).font(.callout).lineLimit(2)
        ForEach(a.vins.prefix(3), id: \.self) { vin in
          HStack {
            Text(vin).font(.body.monospaced()).textSelection(.enabled)
            if let p = identify(vin: vin) {
              Button("Simulate \(String(p.year)) \(p.engine)") { s.choose(p) }
            }
          }
        }
        if !a.samples.isEmpty {
          let streams = Set(a.samples.map { $0.source + " " + $0.signal }).sorted()
          let name = streams.contains(stream) ? stream : streams[0]
          Picker("Plot", selection: Binding(get: { name }, set: { stream = $0 })) {
            ForEach(streams, id: \.self) { Text($0).tag($0) }
          }
          Trace(samples: a.samples.filter { $0.source + " " + $0.signal == name }.map { $0.value })
            .frame(height: 90).card()
        }
        if a.events.isEmpty {
          Text("No matching responses. Verify the log format.").foregroundStyle(amber)
        }
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 8) {
            ForEach(a.events.indices, id: \.self) { i in
              Text(a.events[i]).font(.callout.monospaced()).textSelection(.enabled)
            }
          }
        }.frame(maxWidth: .infinity, alignment: .leading)
      } else {
        VStack(alignment: .leading, spacing: 12) {
          Text("Classic CAN and K-line · captured responses").font(.headline)
          Text("(0.050) can0 7E8#04410C0C80").font(.body.monospaced()).foregroundStyle(mint)
          Text("Keep each bus on a separate interface. The example contains synthetic frames only.")
            .foregroundStyle(.secondary)
        }.card()
      }
    }
  }
  var library: some View {
    let index = charts(year: s.profile.year, engine: s.profile.engine, query: s.query)
    let diesel = s.profile.engine == "3.6 TDV8"
    let extra = lookup(query: s.query).filter { diesel || $0.hasPrefix("C1A") }
    let matches = extra + (index?.codes.map { $0 + "   ·   LM chart reference" } ?? [])
    return VStack(alignment: .leading, spacing: 13) {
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
      HStack {
        TextField("Code or prefix", text: $s.query)
        Text("\(matches.count) results").tagText()
      }
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 10) {
          ForEach(matches, id: \.self) { m in
            Text(m).font(.body.monospaced()).textSelection(.enabled)
            Divider()
          }
        }
      }
    }
  }
  var adapter: some View {
    VStack(alignment: .leading, spacing: 16) {
      Text("Mongoose JLR  /  revision unknown").font(.title3.bold())
      Text(
        "Compare scans with the cable unplugged and plugged in. This reads USB inventory only. A matching name or vendor ID cannot establish compatibility."
      ).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      HStack {
        Button("Scan USB") { s.scan() }.disabled(s.busy)
        Button("Compare binary stream…") { s.compare() }.disabled(s.busy)
        Button("Save output") { s.save(s.usb, "USB.txt") }
      }
      HStack {
        TextField("Vendor:product ID", text: $device).frame(width: 180)
        Button("Read endpoint descriptors") { s.usb = usbDescriptors(id: device) }.disabled(
          s.busy || device.isEmpty)
      }
      Text("Compare a single captured endpoint payload with GM II framing. No bytes are replayed.")
        .foregroundStyle(.secondary)
      ScrollView {
        Text(s.usb).font(.body.monospaced()).textSelection(.enabled).frame(
          maxWidth: .infinity, alignment: .leading)
      }.card()
      Text("Inventory includes other USB devices. Review before sharing.").foregroundStyle(amber)
    }
  }
}
