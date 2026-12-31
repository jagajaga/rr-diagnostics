import SwiftUI

struct CarConnection {
  enum Phase { case cable, power, checking, listening, reading, waiting, finished, problem }
  var enabled = false
  var phase = Phase.cable
  var volts: UInt32 = 0
  var issue = ""
  var readyCount = 0
  var failures = 0
  var attempts = 0
  var revision: UUID?
  var latched = false
  var generation = UUID()
}

@MainActor final class CarQuit: NSObject, NSApplicationDelegate {
  static weak var session: Session?

  func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
    guard let s = Self.session else { return .terminateNow }
    s.closing = true
    if s.adapterActive || s.powerPending {
      s.activeSurvey?.stop()
      s.automaticWatch?.stop()
      s.activeDS2?.stop()
      s.activeRead?.stop()
      s.activeMonitor?.stop()
      s.activeTimeline?.stop()
      Task {
        while s.busy || s.adapterActive || s.powerPending {
          try? await Task.sleep(nanoseconds: 100_000_000)
        }
        let saved = s.unsavedLog == nil
        if !saved { s.closing = false; s.page = .reader }
        sender.reply(toApplicationShouldTerminate: saved)
      }
      return .terminateLater
    }
    if s.unsavedLog != nil {
      s.closing = false
      s.page = .reader
      s.notice = "The Mac could not save this recording. Save it elsewhere or discard it before quitting."
      return .terminateCancel
    }
    return .terminateNow
  }
}

extension Session {
  var personalProfile: Bool { profile.year == 2008 && profile.engine == "3.6 TDV8" }

  var mayConnect: Bool {
    car.enabled && personalProfile && page == .systems && !busy && !adapterActive &&
      !closing && !importing && unsavedLog == nil && request == nil && notice.isEmpty &&
      (capture == nil || captureRevision == car.revision)
  }

  func backToLive() {
    guard !busy, !powerPending, !adapterActive, request == nil, unsavedLog == nil else { return }
    discardCapture()
    car = CarConnection(enabled: true)
    nextPowerCheck = .distantPast
    page = .systems
  }

  func retryCar() {
    guard !busy && !powerPending else { return }
    car = CarConnection(enabled: true, revision: car.revision)
    nextPowerCheck = .distantPast
  }

  // The actual app invokes this only while the foreground Systems window
  // is visible. Tests inject synchronous hardware peers, never USB paths.
  func pollCar(now: Date = Date(),
    foreground: @escaping @MainActor () -> Bool = { NSApp.isActive && NSApp.keyWindow?.isVisible == true },
    probe: @escaping @Sendable (Bool) -> AutoPower = { automaticPower(presenceOnly: $0) },
    read: @escaping @Sendable (SurveyControl, SurveyControl) -> AutoReading = {
      automaticRead(watch: $0, scan: $1)
    }) {
    guard mayConnect, !powerPending, now >= nextPowerCheck, foreground() else { return }
    let generation = car.generation
    let revision = captureRevision
    let presence = car.latched
    powerPending = true
    nextPowerCheck = now.addingTimeInterval(1)
    Task {
      let power = await Task.detached { probe(presence) }.value
      powerPending = false
      guard mayConnect, revision == captureRevision, generation == car.generation, foreground() else { return }
      if !power.issue.isEmpty {
        car.readyCount = 0
        car.failures += 1
        car.phase = .problem
        car.issue = power.issue
        if car.failures >= 3 { car.latched = true }
        nextPowerCheck = now.addingTimeInterval(2)
        return
      }
      if !power.connected {
        if car.phase != .cable || car.latched {
          car = CarConnection(enabled: true, revision: car.revision)
        }
        return
      }
      guard !presence else { return }
      car.volts = power.millivolts
      car.failures = 0
      car.issue = ""
      guard power.ready else {
        car.readyCount = 0
        car.phase = .power
        return
      }
      car.readyCount += 1
      guard car.readyCount >= 2 else { car.phase = .checking; return }
      let watch = SurveyControl()
      let scan = SurveyControl()
      busy = true
      adapterActive = true
      surveyAction = .address
      automaticWatch = watch
      activeSurvey = scan
      stopping = false
      surveyActivity = []
      surveyStep = 0
      car.phase = .listening
      car.attempts += 1
      defer {
        activeSurvey = nil
        automaticWatch = nil
        adapterActive = false
        busy = false
        stopping = false
      }
      let result = await Task.detached { read(watch, scan) }.value
      let raw = result.log.isEmpty
      let log = raw ? result.raw : result.log
      let analysis = await Task.detached { inspectLog(log: log, raw: raw) }.value
      let report = "Automatic connection · USB serial\n" + Date().ISO8601Format() + "\n" + result.note
      usb = report
      let same = generation == car.generation && revision == captureRevision
      let valid = same && !stopping && !raw && analysis.scanOutcome?.operation == "address"
        && !analysis.addressResults.isEmpty && !analysis.truncated
      let again = result.retry && same && !stopping && car.attempts < 3
      if !log.isEmpty && revision == captureRevision {
        adopt(analysis, rawMode: raw, log: log, passive: result.raw, journal: report)
        sessionJournal = report
        car.revision = captureRevision
      }
      guard generation == car.generation else { return }
      car.latched = !again || unsavedLog != nil
      car.readyCount = 0
      car.phase = valid ? .finished : (again && !car.latched ? .waiting : .problem)
      car.issue = valid ? "" : stopping ? "Stopped. The next scan is on hold." :
        String(result.note.split(separator: "\n").first ?? "No complete reply")
      nextPowerCheck = Date().addingTimeInterval(again ? 4 : 1)
    }
  }
}

extension Session {
  var automaticHome: Bool {
    personalProfile && car.enabled && (automaticWatch != nil ||
      capture == nil || (captureRevision == car.revision && (raw || capture?.addressResults.isEmpty == true)))
  }
  var carStatus: String {
    switch car.phase {
    case .cable: return "Waiting for USB"
    case .power: return "Cable connected"
    case .checking: return "Checking power"
    case .listening: return "Reading VIN"
    case .reading: return "Reading faults"
    case .finished: return "Scan finished"
    case .problem: return "Scan on hold"
    case .waiting: return "Waiting for VIN"
    }
  }
}

struct ConnectionHome: View {
  @ObservedObject var s: Session
  private var phase: CarConnection.Phase { s.car.phase }
  private var stage: Int {
    switch phase {
    case .cable: return 0
    case .power, .checking: return 1
    case .waiting, .listening: return 2
    case .reading: return 3
    case .problem: return 0
    case .finished: return 4
    }
  }
  private var heading: String {
    if s.stopping && s.automaticWatch != nil { return "Stopping safely…" }
    if s.unsavedLog != nil { return "Recording needs attention" }
    if s.request != nil && s.automaticWatch == nil { return "AI request pending" }
    switch phase {
    case .cable: return "Connect your Mongoose cable"
    case .power: return s.car.volts >= 9000 ? "Check vehicle power" : "Connect the cable to your car"
    case .checking: return "Vehicle power detected"
    case .listening: return "Identifying your Range Rover"
    case .reading: return "Reading vehicle systems"
    case .waiting: return "Waiting for vehicle traffic"
    case .problem: return "Scan on hold"
    case .finished: return "Scan finished"
    }
  }
  private var detail: String {
    if s.unsavedLog != nil { return "Open Session to save the recording elsewhere." }
    if s.request != nil && s.automaticWatch == nil { return "Finish the request in AI connection to resume automatic scanning." }
    switch phase {
    case .cable: return "Plug USB into this Mac, then connect to the parked car. Use ignition II, engine off."
    case .power: return s.car.volts >= 9000
      ? "The connector reading is outside the automatic scan range."
      : "Use the diagnostic socket. Switch the ignition to position II with the engine off."
    case .checking: return "Checking the connector again before listening."
    case .listening: return "Listening for repeated VIN fragments on HS-CAN."
    case .reading: return "Checking the VIN and reading fault codes across both CAN buses."
    case .problem: return s.car.issue
    case .waiting: return "Check ignition position II. Listening will resume automatically."
    case .finished: return "Results are available in Session."
    }
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 16) {
      HStack(spacing: 12) {
        Image(systemName: "car.side.fill").font(.system(size: 30)).foregroundStyle(mint)
        VStack(alignment: .leading, spacing: 3) {
          Text("Range Rover L322").font(.title3.bold())
          Text(s.title).foregroundStyle(.secondary)
        }
        Spacer()
        if s.car.volts >= 9000 {
          Text(String(format: "%.2f V", Double(s.car.volts) / 1000)).monospacedDigit().tagText()
            .help("Last connector reading before the scan")
        }
        Toggle("Automatic", isOn: Binding(get: { s.car.enabled }, set: s.toggleAutomatic))
          .toggleStyle(.switch).disabled(s.automaticWatch != nil)
      }
      VStack(spacing: 20) {
        Spacer(minLength: 0)
        Image(systemName: phase == .problem ? "exclamationmark.triangle" :
          stage == 0 ? "cable.connector" : stage == 1 ? "car.side" : "waveform.path.ecg")
          .font(.system(size: 36, weight: .medium)).foregroundStyle(phase == .problem ? amber : mint)
          .frame(width: 76, height: 76).background((phase == .problem ? amber : mint).opacity(0.10), in: Circle())
        VStack(spacing: 8) {
          Text(heading).font(.system(size: 23, weight: .semibold))
          Text(detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }.multilineTextAlignment(.center)
        if s.automaticWatch != nil {
          VStack(alignment: .leading, spacing: 9) {
            let maxSteps = phase == .reading ? 20 : 16
            HStack {
              Text(s.carStatus).bold()
              Spacer()
              Text(phase == .reading ? "Address \(s.surveyStep) of 20" : "Window \(s.surveyStep) of 16")
                .monospacedDigit().foregroundStyle(.secondary)
            }
            ProgressView(value: Double(min(s.surveyStep, maxSteps)), total: Double(maxSteps))
            SurveyActivity(lines: s.surveyActivity)
          }.frame(maxWidth: 520, minHeight: 103, alignment: .top)
        } else if phase == .problem && s.car.latched {
          Button("Try again") { s.retryCar() }.disabled(s.busy || s.unsavedLog != nil)
        }
        Spacer(minLength: 0)
        HStack(spacing: 8) {
          ForEach(Array(["USB cable", "Vehicle power", "VIN match", "Fault scan"].enumerated()), id: \.offset) { i, label in
            VStack(alignment: .leading, spacing: 10) {
              Capsule().fill(i <= stage && phase != .problem ? mint : Color.white.opacity(0.13)).frame(height: 3)
              Label(label, systemImage: i < stage ? "checkmark.circle.fill" : "\(i+1).circle")
                .font(.callout.weight(.medium)).foregroundStyle(i <= stage ? mint : Color.secondary)
            }
          }
        }
      }.padding(9).frame(maxWidth: .infinity, maxHeight: .infinity).card()
      HStack(spacing: 8) {
        Image(systemName: "internaldrive")
        Text("Scans save on this Mac automatically. No clearing or coding.")
        Spacer()
        if s.car.revision != nil { Button("Session") { s.page = .reader } }
      }.font(.callout).foregroundStyle(.secondary)
    }
  }
}
