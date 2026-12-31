import SwiftUI

@main struct Check {
  @MainActor static func main() throws {
    _ = NSApplication.shared
    // Keep each width in a fresh AppKit process on the headless runner.
    let allChecks = CommandLine.arguments.count == 1 || CommandLine.arguments.contains("--checks")
    if CommandLine.arguments.contains("--width-960") { return try render([960]) }
    if CommandLine.arguments.contains("--width-1380") { return try render([1380]) }
    if allChecks || CommandLine.arguments.contains("--dashboard") {
      try testDashboard()
      if CommandLine.arguments.contains("--dashboard") { return }
    }
    if allChecks || CommandLine.arguments.contains("--auto") {
      try testAutomatic()
      if CommandLine.arguments.contains("--auto") { return }
    }
    if allChecks || CommandLine.arguments.contains("--states") {
      try testStateHistory()
      if CommandLine.arguments.contains("--states") { return }
    }
    if allChecks || CommandLine.arguments.contains("--board") {
      try testRelay(linkOnly: true)
      if CommandLine.arguments.contains("--board") {
        try testRelay(boardOnly: true)
        return
      }
    }
    if allChecks || CommandLine.arguments.contains("--exchanges") {
      try testRecordedExchanges()
      if CommandLine.arguments.contains("--exchanges") { return }
    }
    if allChecks || CommandLine.arguments.contains("--archives") {
      try testRecordFiles()
      try testArchives()
      if CommandLine.arguments.contains("--archives") { return }
    }
    if allChecks || CommandLine.arguments.contains("--readiness29") {
      try testReadiness29()
      try testRelay(readiness29Only: true)
      if CommandLine.arguments.contains("--readiness29") { return }
    }
    if CommandLine.arguments.contains("--vin29") {
      try testRelay(vin29Only: true)
      return
    }
    try testMode01Scales()
    if CommandLine.arguments.contains("--scale29") { return }
    try testConfigurationPair()
    if CommandLine.arguments.contains("--ccf-pair") { return }
    try testRelay(moduleOnly: true)
    if CommandLine.arguments.contains("--module") { return }
    testHeightSheet()
    testEventReview()
    testExtendedObdReview()
    if CommandLine.arguments.contains("--freeze29") {
      try testRelay(freeze29Only: true)
      return
    }
    if CommandLine.arguments.contains("--cal29") {
      try testCalibration(extended: true)
      try testRelay(cal29Only: true)
      return
    }
    if CommandLine.arguments.contains("--fault29") {
      try testRelay(fault29Only: true)
      return
    }
    if CommandLine.arguments.contains("--obd29") {
      try testRelay(emissionsOnly: true)
      return
    }
    if CommandLine.arguments.contains("--workshop") {
      let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"]!
      try testWorkshop(Sdd.open(path: path))
      return
    }
    if CommandLine.arguments.contains("--measurements") {
      let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"]!
      testGroupedMeasurements(Sdd.open(path: path))
      try testRelay(measurementsOnly: true)
      return
    }
    if CommandLine.arguments.contains("--timeline") {
      try testRelay(timelineOnly: true)
      return
    }
    if CommandLine.arguments.contains("--media") {
      try testRelay(mediaOnly: true)
      return
    }
    if CommandLine.arguments.contains("--address") {
      try testRelay(addressOnly: true)
      return
    }
    if CommandLine.arguments.contains("--inspection") {
      try testRelay(inspectionOnly: true)
      return
    }
    if CommandLine.arguments.contains("--identify") {
      try testRelay(identifyOnly: true)
      return
    }
    if CommandLine.arguments.contains("--broadcast") {
      try testBroadcast()
      return
    }
    if CommandLine.arguments.contains("--telemetry29") {
      try testRelay(telemetry29Only: true)
      return
    }
    if CommandLine.arguments.contains("--obd-telemetry") {
      try testRelay(telemetryOnly: true)
      return
    }
    if CommandLine.arguments.contains("--ds2-consent") {
      try testBodyMemory()
      try testRelay(ds2Only: true)
      return
    }
    if CommandLine.arguments.contains("--calibration") {
      try testCalibration()
      try testRelay(calibrationOnly: true)
      return
    }
    for ext in ["pcap", "pcapng"] {
      precondition(USBRecording.contentTypes.contains { $0.preferredFilenameExtension == ext })
      try testUSBCAN(ext)
    }
    if CommandLine.arguments.contains("--usb-can") { return }
    for ext in ["pcap", "pcapng"] { try testUSBRecording(ext) }
    if CommandLine.arguments.contains("--usb-trace") { return }
    try testBodyMemory()
    if CommandLine.arguments.contains("--body") { return }
    try testExtendedRecords()
    if CommandLine.arguments.contains("--extended") { return }
    try testObdFrame()
    try testRelay(freezeOnly: true)
    if CommandLine.arguments.contains("--obd-freeze") { return }
    let archiveLog = try String(contentsOfFile: "tests/fixtures/archive.log", encoding: .utf8)
    try testArchive(archiveLog)
    let partLog = try String(contentsOfFile: "tests/fixtures/parts.log", encoding: .utf8)
    try testParts(partLog)
    if CommandLine.arguments.contains("--parts") || CommandLine.arguments.contains("--archive") {
      try testSnapshots()
      return
    }
    let clockClip = try String(contentsOfFile: "tests/fixtures/clockstep.csv", encoding: .utf8)
    testClockStep(clockClip)
    if CommandLine.arguments.contains("--clockstep") { return }
    try testSnapshots()
    try testConnection()
    try testRelay(boardOnly: true)
    try testRelay(identifyOnly: true)
    try testRelay(vin29Only: true)
    try testRelay(inspectionOnly: true)
    try testRelay(addressOnly: true)
    try testRelay(ds2Only: true)
    try testCalibration()
    try testRelay(calibrationOnly: true)
    try testCalibration(extended: true)
    try testRelay(cal29Only: true)
    try testRelay(freeze29Only: true)
    try testRelay(fault29Only: true)
    try testRelay(emissionsOnly: true)
    try testRelay(mediaOnly: true)
    try testRelay(timelineOnly: true)
    try testRelay(telemetryOnly: true)
    try testRelay(telemetry29Only: true)
    try testRelay()
    if CommandLine.arguments.contains("--checks") { return }
    try render([960, 1380])
  }

  @MainActor static func render(_ widths: [Int]) throws {
    let archiveLog = try String(contentsOfFile: "tests/fixtures/archive.log", encoding: .utf8)
    let partLog = try String(contentsOfFile: "tests/fixtures/parts.log", encoding: .utf8)
    let clockClip = try String(contentsOfFile: "tests/fixtures/clockstep.csv", encoding: .utf8)
    try testBroadcast()
    let ccf = readConfiguration(path: "tests/fixtures/ccf.xml")
    precondition(ccf.error.isEmpty && ccf.year == 2008 && ccf.active == "IPC_SYSTEM")
    precondition(ccf.sources.count == 3 && !ccf.warnings.isEmpty)
    let review = Session(loadLibrary: false)
    let file = URL(fileURLWithPath: "tests/fixtures/ccf.xml")
    review.configuration = ConfigurationReview(report: ccf, synthetic: true, url: file)
    let approval = review.configuration.id
    precondition(review.configuration.sharingArguments(approved: nil).isEmpty)
    let args = review.configuration.sharingArguments(approved: approval)
    precondition(args == ["--ccf", file.path, ccf.fingerprint])
    let another = ConfigurationReview(report: ccf, synthetic: true, url: file)
    precondition(another.sharingArguments(approved: approval).isEmpty)
    let helper = ProcessInfo.processInfo.environment["RR_HELPER"]
      ?? "out/RRDiagnostics.app/Contents/Helpers/rr-mcp"
    let config = Connection(client: .persist, helper: helper, args: args)
    let toolCount = try config.check()
    precondition(toolCount >= 21 && config.persistPrompt.contains("list_configuration"))
    precondition(review.configuration.visible.count == 3)
    precondition(!review.configuration.yearMismatch(2008) && review.configuration.yearMismatch(2010))
    review.page = .configuration
    review.configuration.filter = .differences
    let differences = review.configuration.visible
    precondition(differences.count == 1 && differences[0].key == "TEST_AUDIO")
    precondition(differences[0].unavailable == ["AS_BUILT"])
    review.configuration.query = "test_count"
    precondition(review.configuration.visible.isEmpty)
    review.configuration.filter = .missing
    precondition(review.configuration.visible.map(\.key) == ["TEST_COUNT"])
    review.configuration.query = "AS_BUILT"
    precondition(review.configuration.visible.count == 3)
    review.configuration.filter = .all
    review.configuration.query = "test_count"
    precondition(review.configuration.visible.map(\.key) == ["TEST_COUNT"])
    for query in ["  conCert ", "pcm_system", "Studio", "listening"] {
      review.configuration.query = query
      precondition(review.configuration.visible.map(\.key) == ["TEST_AUDIO"])
    }
    review.page = .systems
    review.page = .configuration
    precondition(review.configuration.query == "listening" && review.capture == nil)
    review.choose(review.options.first { $0.year == 2008 && $0.engine != "3.6 TDV8" }!)
    precondition(review.configuration.report == nil && review.configuration.query.isEmpty)
    print("SDD · summary comparison, missing source, filters and profile change verified")
    let s = Session(loadLibrary: false)
    let monitor = Session(loadLibrary: false)
    monitor.useSddMonitor = true
    precondition(monitor.monitorOptions.isEmpty && monitor.measurementReview() == nil)
    let names = [
      Reading(state: nil, time: 1, source: "hs0 701", signal: "Channel, \"left\"", value: 12),
      Reading(state: nil, time: 1, source: "hs0 701", signal: "Channel, right", value: 15),
    ]
    let channels = SignalSeries.group(names)
    precondition(channels.count == 2 && channels[0].csv.contains("\"Channel, \"\"left\"\"\""))
    if let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] {
      let db = Sdd.open(path: path)
      precondition(db.problem().isEmpty)
      let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
      defer { try? FileManager.default.removeItem(at: dir) }
      let file = dir.appendingPathComponent("private.json")
      try Session.cache(db, at: file)
      try Session.cache(db, at: file)
      let attrs = try FileManager.default.attributesOfItem(atPath: file.path)
      precondition(attrs[.posixPermissions] as? Int == 0o600)
      s.sdd = Sdd.open(path: file.path)
      precondition(s.sdd?.search(year: 2008, engine: "3.6 TDV8", query: "").count == 2337)
      if db.hasWorkshop() { try testWorkshop(db) }
      if db.hasMeasurements() {
        testGroupedMeasurements(db)
        monitor.sdd = db
        let choices = monitor.monitorOptions
        guard let first = choices.first(where: { $0.module == "PCM" && $0.identifier == "0504" })
        else { preconditionFailure("Missing TDV8 monitor option") }
        precondition(Set(choices.map(\.key)).count == choices.count)
        precondition(monitor.measurementReview() == nil)
        monitor.monitorKey = first.key
        let review = monitor.measurementReview()!
        precondition(monitor.stillCurrent(review) && review.warning.contains(first.review))
        precondition(review.warning.contains("Direct USB") && review.warning.contains("3.6 TDV8"))
        monitor.runAdapter(.monitor, route: .hs11, serial: false, requestID: 1, measurement: review)
        precondition(!monitor.busy && monitor.activeMonitor == nil && !monitor.notice.isEmpty)
        monitor.busy = true
        precondition(!monitor.stillCurrent(review))
        monitor.busy = false
        monitor.importing = true
        precondition(!monitor.stillCurrent(review))
        monitor.importing = false
        monitor.unsavedLog = "unsaved"
        precondition(!monitor.stillCurrent(review))
        monitor.unsavedLog = nil
        monitor.transportSerial = true
        precondition(!monitor.stillCurrent(review))
        precondition(monitor.measurementReview()!.warning.contains("USB serial"))
        monitor.transportSerial = false
        monitor.monitorKey = nil
        precondition(!monitor.stillCurrent(review))
        monitor.monitorKey = first.key
        monitor.useSddMonitor = false
        precondition(!monitor.stillCurrent(review))
        monitor.useSddMonitor = true
        monitor.discardCapture()
        precondition(!monitor.stillCurrent(review))
        let updated = monitor.measurementReview()!
        monitor.sdd = s.sdd
        precondition(monitor.monitorKey == nil)
        monitor.monitorKey = first.key
        precondition(!monitor.stillCurrent(updated))
        let other = monitor.options.first { $0.year == 2006 }!
        monitor.choose(other)
        precondition(monitor.monitorKey == nil && monitor.monitorOptions.isEmpty)
        let conflictingVIN =
          "(0.1) hs0 7E8#101462F19053414C\n(0.2) hs0 7E8#214D463145343041\n(0.3) hs0 7E8#2241313233343536"
        monitor.choose(s.profile)
        monitor.monitorKey = first.key
        monitor.adopt(analyze(log: conflictingVIN), rawMode: false, synthetic: true)
        precondition(monitor.monitorMismatch && monitor.measurementReview() == nil)
      }
    }
    print(usbInventory())
    precondition(s.profile.engine == "3.6 TDV8" && s.page == .systems && s.capture == nil)
    try testDiagnostics()
    let clip = try String(contentsOfFile: "tests/timeline.csv", encoding: .utf8)
    let observation = inspectLog(log: clip, raw: true)
    precondition(
      observation.markers.count == 1 && observation.markers[0].changed == 1
        && observation.markers[0].compared == 2)
    precondition(observation.markers[0].differences[0].contains("0080000000000000"))
    let alert = AdapterAction.timeline.warning(.hs29, serial: true)
    precondition(alert.contains("6/14") && alert.contains("3/11") && alert.contains("USB serial"))
    precondition(!TimelineControl().mark())
    precondition(
      recordNetworks(
        folder: "", seconds: 15, serial: false, confirmed: false, control: TimelineControl()
      ).contains("confirmation"))
    let fixture = try String(contentsOfFile: "tests/sample.log", encoding: .utf8)
    s.adopt(inspectLog(log: fixture, raw: true), rawMode: true, log: fixture)
    precondition(s.raw && s.unsavedLog == fixture && s.captureURL == nil)
    precondition(s.counts["can0 7E8"] == 7 && s.capture?.faults.isEmpty == true)
    precondition(jlrCapture(operation: "obd", confirmed: false).log.isEmpty)
    precondition(AdapterAction.obd.warning(.hs29).contains("7DF"))
    for route in CanRoute.allCases {
      let key = AdapterAction.uds.operation(route)
      let addresses = jlrTargets(operation: key)
      precondition(!addresses.isEmpty && AdapterAction.uds.warning(route).contains(addresses))
      precondition(AdapterAction.uds.warning(route).contains(route.wiring))
      precondition(jlrCapture(operation: key, confirmed: false).note.contains("confirmation"))
    }
    precondition(AdapterAction.uds.warning(.hs29).contains("18DA10F1 → 18DAF110"))
    precondition(AdapterAction.uds.warning(.ms11).contains("726 → 72E"))
    precondition(AdapterAction.board.warning(.hs29, serial: true).contains("USB serial"))
    precondition(!AdapterAction.board.warning(.hs29, serial: true).contains("echo"))
    precondition(
      AdapterAction.heater.usesDS2 && AdapterAction.heater.replacesSession
        && !AdapterAction.heater.usesCAN)
    let artificial = try String(contentsOfFile: "tests/fixtures/ahcm.jsonl", encoding: .utf8)
    precondition(heaterReview(log: artificial, year: 2008, engine: "3.6 TDV8") == nil)
    precondition(
      heaterCapture(
        log: artificial, year: 2008, engine: "3.6 TDV8", serial: false, confirmed: false,
        control: SurveyControl()
      ).note.contains("confirmation"))
    let heaterState = Session(loadLibrary: false)
    let stop = SurveyControl()
    heaterState.activeDS2 = stop
    heaterState.stopDS2()
    precondition(heaterState.activeSurvey == nil && heaterState.stopping)
    precondition(
      heaterCapture(
        log: artificial, year: 2008, engine: "3.6 TDV8", serial: false, confirmed: true,
        control: stop
      ).note.contains("Stopped by operator"))
    let startup = AdapterAction.startup
    precondition(!startup.replacesSession && !startup.usesCAN && !startup.selectable)
    precondition(startup.operation(.ms29) == "startup")
    for serial in [false, true] {
      let warning = startup.warning(.hs11, serial: serial)
      precondition(warning.contains(serial ? "USB serial" : "Direct USB"))
      precondition(warning.contains("Disconnect the vehicle end") && warning.contains("No firmware is written"))
      let operation = (serial ? "cdc-" : "") + startup.operation(.hs11)
      precondition(jlrCapture(operation: operation, confirmed: false).note.contains("confirmation"))
    }
    precondition(!AdapterAction.pin8.replacesSession && AdapterAction.parking.replacesSession)
    precondition(
      !AdapterAction.parking.usesCAN
        && AdapterAction.parking.warning(.hs11).contains("Isolated bench"))
    precondition(AdapterAction.pin8.warning(.ms29).contains("Disconnect the vehicle"))
    precondition(jlrCapture(operation: "pin8", confirmed: false).note.contains("confirmation"))
    precondition(
      gatewayCapture(log: "", year: 2008, engine: s.profile.engine, serial: false, confirmed: false, control: SurveyControl())
        .note.contains("confirmation"))
    s.runAdapter(.parking, route: .ms11, serial: false)
    precondition(!s.busy && s.unsavedLog == fixture)
    precondition(!AdapterAction.board.usesCAN && AdapterAction.listen.usesCAN)
    s.adopt(
      analyze(log: fixture), rawMode: false, url: URL(fileURLWithPath: "tests/sample.log"),
      synthetic: true)
    precondition(!s.raw && s.unsavedLog == nil && s.captureURL != nil)
    precondition(s.capture?.responders.count == 3)
    s.selectedSource = "can0 7E8"
    s.usb = usbInventory()
    s.vin = "SALLMAM738A123456"
    let survey = try String(contentsOfFile: "tests/survey.log", encoding: .utf8)
    for year: UInt16 in [2008, 2012] {
      let warning = AdapterAction.survey.warning(.hs11, serial: true, year: year)
      precondition(
        warning.contains("6/14") && warning.contains("3/11") && warning.contains("USB serial"))
      for t in surveyRoutes(year: year) { precondition(warning.contains(t.requestId)) }
    }
    precondition(surveyRoutes(year: 2006).isEmpty)
    precondition(AdapterAction.survey.usesCAN && !AdapterAction.survey.selectable)
    let stored = try String(contentsOfFile: "tests/fixtures/snapshot.log", encoding: .utf8)
    let home = URL(fileURLWithPath: "/tmp/rr-" + UUID().uuidString)
    try FileManager.default.createDirectory(at: home, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: home) }
    // Keep the numeric fixture indices stable when adding pages.
    let standardPages: [Page] = [
      .reader, .explore, .library, .adapter, .assistant, .systems, .faults, .signals,
    ]
    precondition(Set(standardPages + [.configuration, .archives]) == Set(Page.allCases))
    for w in widths {
      for (idx, p)
        in (standardPages + [
          .adapter, .reader, .adapter, .adapter, .reader, .library, .library, .reader, .library,
          .adapter, .reader, .adapter, .assistant, .systems, .faults, .signals, .adapter, .adapter,
          .systems, .adapter, .adapter, .reader, .signals, .configuration, .configuration, .faults,
          .reader, .systems, .systems, .archives,
        ])
        .enumerated()
      {
        let demo = idx >= standardPages.count
        if demo {
          s.adopt(analyze(log: fixture), rawMode: false, log: fixture, synthetic: true)
          s.usb = "Synthetic scan · 7DF [03] · 7E8 no decoded reply · 7E9 answered"
        } else if idx == 0 {
          s.adopt(
            analyze(log: fixture), rawMode: false, url: URL(fileURLWithPath: "tests/sample.log"),
            synthetic: true)
          s.usb = usbInventory()
        }
        s.page = p
        if p == .configuration {
          s.configuration = idx == 31
            ? ConfigurationReview() : ConfigurationReview(report: ccf, synthetic: true)
        }
        if idx >= 10 {
          s.unsavedLog = nil
          s.usb = "No USB devices reported."
        }
        s.libraryTab = idx >= 13 ? .measurements : .faults
        if idx == 16, let db = s.sdd, db.hasGuidance() {
          s.libraryTab = .pinpoints
          s.query = "P132B-22"
          precondition(
            db.pinpoints(year: s.profile.year, engine: s.profile.engine, query: s.query).count == 2)
        }
        s.measureRecorded = idx == 13
        s.specificFields = idx == 14
        if idx == 15 {
          let frame = "(1.0) ds2 4304A0E7"
          s.adopt(analyze(log: frame), rawMode: false, log: frame, synthetic: true)
          precondition(s.counts["DS2 43"] == 1 && s.capture?.faults.isEmpty == true)
        }
        if idx >= 12 && idx < 15 {
          let path = ProcessInfo.processInfo.environment["RR_2010_CSV"]
          let raw =
            try path.map { try String(contentsOfFile: $0, encoding: .utf8) }
            ?? "epoch,seq,ms,id,dlc,data\n0,1,1,00000100,1,00\n0,3,20,00000200,1,01"
          s.adopt(
            inspectLog(log: raw, raw: true), rawMode: true,
            url: URL(fileURLWithPath: path ?? "synthetic.csv"), synthetic: path == nil)
          precondition(s.capture?.sequenceGaps == (path == nil ? 1 : 45))
          if idx == 13, path != nil, let db = s.sdd {
            s.profile = s.options.first { $0.year == 2010 && $0.engine == "3.6 TDV8" }!
            s.selectedSource = "csv0 0000073B"
            let frames = s.capture!.packets.filter { $0.source == s.selectedSource }
            let found = db.observedMeasurements(
              year: 2010, engine: s.profile.engine, source: s.selectedSource, raw: true,
              packets: frames)
            precondition(found.count == 12 && found.filter { !$0.warning.isEmpty }.count == 1)
            precondition(
              db.measurementSeries(
                year: 2010, engine: s.profile.engine, key: found[0].key, source: s.selectedSource,
                raw: true, packets: frames
              ).count == 128)
          } else {
            s.profile = s.options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!
          }
        }
        if p == .reader { s.query = "P132B" }
        if idx == 18 || idx == 5 || idx == 6 {
          s.adopt(analyze(log: survey), rawMode: false, log: survey, synthetic: true)
          let rows = s.capture!.udsSources
          precondition(rows.count == 4 && rows.contains { $0.evidence.contains("0 records") })
          precondition(
            rows.contains {
              $0.evidence.contains("No decoded fault reply") && $0.evidence.contains("NRC 31")
            })
        }
        if idx == 7 {
          s.adopt(
            analyze(log: fixture), rawMode: false, url: URL(fileURLWithPath: "tests/sample.log"),
            synthetic: true)
          precondition(s.capture?.samples.count == 3)
        }
        if idx >= 21 {
          s.discardCapture()
          s.vin = ""
        }
        if idx == 36 {
          s.adopt(analyze(log: archiveLog), rawMode: false, synthetic: true, sourceText: archiveLog)
        }
        if idx == 35 {
          s.adopt(analyze(log: partLog), rawMode: false, synthetic: true, sourceText: partLog)
        }
        if idx == 34 {
          s.adopt(
            inspectLog(log: clockClip, raw: true), rawMode: true, synthetic: true,
            sourceText: clockClip)
        }
        if idx == 33 {
          s.adopt(analyze(log: stored), rawMode: false, synthetic: true, sourceText: stored)
        }
        if idx == 25 {
          s.runAdapter(.parking, route: .ms11, serial: false)
          precondition(!s.busy && s.gatewayReviewText == nil)
        }
        if idx == 26 {
          let clock = "(?) ibus 800CE724010031373A343920207F"
          s.adopt(analyze(log: clock), rawMode: false, log: clock, synthetic: true)
          precondition(s.diagnosticReport.contains("17:49") && s.sourceIndex.replyCounts.isEmpty)
        }
        if idx == 28 {
          s.activeTimeline = TimelineControl()
          s.timelineProgress = TimelineProgress(
            hs: 15400, ms: 5800, elapsedMs: 16324, marks: 1, ready: true)
          s.adapterActive = true
          s.busy = true
          s.usb = "Synthetic capture · interface check only"
        }
        if idx == 29 {
          s.adopt(
            observation, rawMode: true, url: URL(fileURLWithPath: "tests/timeline.csv"),
            synthetic: true, sourceText: clip)
          precondition(
            s.sourceIndex.replyCounts.isEmpty && s.diagnosticReport.contains("0080000000000000"))
        }
        if idx == 30 {
          s.useSddMonitor = true
          s.monitorKey = s.monitorOptions.first(where: { $0.identifier == "0504" })?.key
          precondition(s.measurementReview() == nil || s.sdd != nil)
        }
        if idx == 19 {
          s.activeSurvey = SurveyControl()
          s.surveyStep = 9
          s.adapterActive = true
          s.busy = true
        }
        if idx == 20 {
          s.allowRequests(true, home: home)
          precondition(s.listening)
          s.request = RelayRequest(
            id: 1, code: "41C59032", survey: true, board: false, adapterCheck: false, listen29: false, vinSearch: false, inspection: false, address: false,
            media: false, freeze: false, calibration: false, obd29: false, readiness29: false, fault29: false, cal29: false, vin29: false, freeze29: false, ds2: "", moduleRead: "", telemetry: false, telemetry29: false, timeline: false, measurement: nil, shared: false)
        }
        s.transportSerial = idx == 11
        let standard: AdapterAction =
          idx == 24
          ? .pin8
          : idx == 25
            ? .parking : idx == 17 || idx == 19 ? .survey : idx >= 10 ? .uds : demo ? .scan : .bench
        try autoreleasepool {
          let host = NSHostingView(
            rootView: Desk(
              s: s,
              action: (idx == 27 || idx == 28) ? .timeline : standard,
              route: idx == 11 ? .ms11 : .hs29,
              initialClient: idx == 20 ? .persist : .codex, initialUSB: idx == 20
            ).frame(width: CGFloat(w), height: 720)
              .environment(
                \.colorScheme, .dark))
          let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: w, height: 720), styleMask: [.borderless],
            backing: .buffered, defer: false)
          window.appearance = NSAppearance(named: .darkAqua)
          window.contentView = host
          defer { window.contentView = nil }
          window.display()
          RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.14))
          host.layoutSubtreeIfNeeded()
          let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds)!
          host.cacheDisplay(in: host.bounds, to: rep)
          if idx == 28 {
            s.activeTimeline = nil
            s.timelineProgress = nil
            s.adapterActive = false
            s.busy = false
          }
          if idx == 30 {
            s.useSddMonitor = true
            s.monitorKey = s.monitorOptions.first(where: { $0.identifier == "0504" })?.key
            precondition(s.measurementReview() == nil || s.sdd != nil)
          }
          if idx == 19 {
            s.activeSurvey = nil
            s.adapterActive = false
            s.busy = false
          }
          if idx == 20 { s.allowRequests(false) }
          if idx == 30 {
            s.useSddMonitor = false
            s.monitorKey = nil
          }
          print(w, idx, host.bounds, rep.pixelsWide)
          precondition(Int(host.bounds.width) == w && Int(host.bounds.height) == 720)
          try rep.representation(using: .png, properties: [:])!.write(
            to: URL(fileURLWithPath: "out/\(w)-\(idx).png"))
        }
      }
    }
  }
}

@MainActor private func testConfigurationPair() throws {
  let first = URL(fileURLWithPath: "tests/fixtures/ccf.xml")
  let second = URL(fileURLWithPath: "tests/fixtures/ccf-after.xml")
  let report = readConfiguration(path: first.path)
  let pair = try ConfigurationPair.load(first: first, digest: report.fingerprint, second: second)
  precondition(report.sources.map(\.sourceType) == ["module", "module", "file"])
  precondition(pair.comparison.sourceType == "module" && pair.comparison.sessionRelation == "unknown")
  precondition(pair.comparison.readbackNote.contains("fresh vehicle read"))
  let other = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: other) }
  let xml = try String(contentsOf: second, encoding: .utf8)
  try xml.replacingOccurrences(of: "type=\"module\"", with: "type=\"file\"")
    .write(to: other, atomically: true, encoding: .utf8)
  let mixed = try? ConfigurationPair.load(first: first, digest: report.fingerprint, second: other)
  precondition(mixed == nil)
  let s = Session(loadLibrary: false)
  s.configuration = ConfigurationReview(report: report, url: first, pair: pair)
  let original = s.configuration.id
  let before = ["--ccf", first.path, report.fingerprint]
  let both = before + ["--ccf-after", second.path, pair.fingerprint]
  let args = { (a: UUID?, b: UUID?) in s.configuration.sharingArguments(approved: a, approvedAfter: b) }
  precondition(args(nil, pair.id).isEmpty)
  precondition(args(original, nil) == before && args(original, pair.id) == both)
  let prompt = Connection(client: .persist, helper: "", args: both).persistPrompt
  precondition(prompt.contains("compare_configurations") && prompt.contains("list_configuration"))
  precondition(prompt.contains("readback_note"))
  precondition(pair.comparison.unchanged == 1 && s.configuration.visibleChanges.count == 2)
  for query in [" studio ", "conCERT", "test_audio", "personalisation"] {
    s.configuration.comparisonSearch = query
    precondition(s.configuration.visibleChanges.map(\.key) == ["TEST_AUDIO"])
  }
  s.configuration.comparisonSearch = "raw 06"
  precondition(s.configuration.visibleChanges.map(\.key) == ["TEST_COUNT"])
  s.configuration.clearComparison()
  precondition(args(original, pair.id) == before && s.configuration.comparisonSearch.isEmpty)
  s.compareConfiguration(with: second)
  let deadline = Date().addingTimeInterval(5)
  while s.configuration.pendingComparison != nil && Date() < deadline {
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
  guard let reloaded = s.configuration.pair else { fatalError("Missing summary comparison") }
  precondition(reloaded.id != pair.id && args(original, pair.id) == before)
  precondition(args(original, reloaded.id) == both)
  s.compareConfiguration(with: second)
  s.configuration = ConfigurationReview(report: report, url: first)
  RunLoop.main.run(until: Date().addingTimeInterval(0.1))
  precondition(s.configuration.pair == nil && args(original, reloaded.id).isEmpty)
  precondition(s.capture == nil && s.notice.isEmpty && !s.canShare)
  print("SDD · comparison, search, separate sharing and stale results verified")
}

@MainActor private func testWorkshop(_ db: Sdd) throws {
  let s = Session(loadLibrary: false)
  let d = db.search(year: 2008, engine: "3.6 TDV8", query: "P132B-22").first!
  precondition(s.workshopSelection(d) == nil)
  s.sdd = db
  let petrol = db.workshop(year: 2008, engine: "4.2 V8 SC", module: "PCM", code: "P0154-00")
  let shared = petrol.filter { $0.link == "general fault type" }
  precondition(shared.map(\.screenId) == (db.hasGeneralWorkshop() ? ["23528"] : []))
  precondition(petrol.last?.link == "base" && petrol.last?.screenId == "23363")
  precondition(db.workshop(year: 2008, engine: "3.6 TDV8", module: "PCM", code: "P0154-00")
    .allSatisfy { $0.screenId != "23528" })
  let manual = s.workshopSelection(d)!
  let all = db.searchWorkshop(year: 2008, engine: "3.6 TDV8", query: "", loggerOnly: false)
  let logged = db.searchWorkshop(year: 2008, engine: "3.6 TDV8", query: "", loggerOnly: true)
  precondition(all.count == 1077 && logged.count == 105)
  precondition(db.searchWorkshop(year: 2008, engine: "3.6 TDV8", query: "PCM turbo actuator",
    loggerOnly: true).contains(d))
  precondition(db.searchWorkshop(year: 2008, engine: "3.6 TDV8", query: "P132B-21",
    loggerOnly: true).contains(d) == false)
  precondition(manual.source == nil && manual.current(in: s) && manual.logger)
  let lines = manual.screens.first { $0.screenId == "34773" && $0.link == "fault type" }!.lines
  precondition(lines.firstIndex(where: { $0.reference == "H_ACTION_280" })!
    < lines.firstIndex(where: { $0.reference == "H_ACTION_286" && $0.logger })!)
  precondition(lines.last?.reference == "H_ACTION_5")
  let log = try String(contentsOfFile: "tests/survey.log", encoding: .utf8)
  let recorded = analyze(log: log)
  let fault = recorded.faults.first!
  s.adopt(recorded, rawMode: false, synthetic: true)
  let automatic = s.workshopSelection(d, fault: fault)!
  precondition(!manual.current(in: s) && automatic.current(in: s))
  precondition(automatic.source == fault.source && automatic.screens == manual.screens)
  let different = db.search(year: 2008, engine: "3.6 TDV8", query: "P132B-21").first!
  precondition(s.workshopSelection(different, fault: fault) == nil)
  var wrong = d
  wrong.module = "TCM"
  precondition(s.workshopSelection(wrong, fault: fault) == nil)
  wrong = d
  wrong.group = "MY10"
  precondition(s.workshopSelection(wrong, fault: fault) == nil)
  wrong = d
  wrong.engine = "V8SC"
  precondition(s.workshopSelection(wrong, fault: fault) == nil)
  s.choose(s.options.first { $0.year == 2008 && $0.engine == "4.2 V8 SC" }!)
  precondition(!automatic.current(in: s) && s.workshopSelection(d, fault: fault) == nil)
  s.choose(s.options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!)
  s.sdd = nil
  precondition(!automatic.current(in: s) && s.workshopSelection(d) == nil)
  s.sdd = db
  // Other modules still report a matching VIN. The PCM no longer does.
  let noPcmVIN = log.split(separator: "\n").dropFirst(3).joined(separator: "\n")
  s.adopt(analyze(log: noPcmVIN), rawMode: false, synthetic: true)
  precondition(s.eligibleReferences && s.workshopSelection(d, fault: fault) == nil)
  precondition(s.workshopSelection(d) != nil)
  s.discardCapture()
  precondition(!automatic.current(in: s) && s.workshopSelection(d, fault: fault) == nil)
  print("SDD · workshop ordering, logger, suffix, module, group, engine, VIN and stale checks passed")
}

@MainActor private func testGroupedMeasurements(_ db: Sdd) {
  let s = Session(loadLibrary: false)
  s.sdd = db
  s.useSddMonitor = true
  let choices = s.monitorOptions
  precondition(choices.count == 30 && Set(choices.map(\.key)).count == 30)
  precondition(choices.allSatisfy { $0.rawCount == $0.title.hasPrefix("raw count") })
  let raw = choices.filter { $0.rawCount }
  precondition(raw.count == 3)
  func countOption(_ module: String, _ id: String, _ source: String) -> MonitorOption {
    let option = raw.first { $0.module == module && $0.identifier == id }!
    precondition(option.source == source && option.review.contains("raw count"))
    s.monitorKey = option.key
    let review = s.measurementReview()!
    precondition(s.stillCurrent(review) && review.warning.contains(option.review))
    return option
  }
  let first = countOption("TCCM", "D902", "hs0 18DAF119")
  let second = countOption("TCCM", "D906", "hs0 18DAF119")
  let brake = countOption("PBM", "D118", "hs0 18DAF12A")
  s.monitorKeys = [first.key, second.key]
  let grouped = s.measurementReview()!
  precondition(grouped.options == [first, second])
  for label in ["raw count", "22 D9 02", "22 D9 06"] {
    precondition(grouped.warning.contains(label))
  }
  s.monitorKeys = [first.key, brake.key]
  precondition(!s.stillCurrent(grouped) && s.measurementReview() == nil)
  let log = try! String(contentsOfFile: "tests/fixtures/unscaled.log", encoding: .utf8)
  let counts = db.reopenMeasurement(log: log).samples
  precondition(counts.map(\.value) == [32767, 32768, 65535])
  precondition(counts.allSatisfy {
    $0.source == second.source && $0.signal.contains("D906") && $0.signal.contains("raw count")
  })
  precondition(SignalSeries.group(counts).first?.label.contains("raw count") == true)
  let csv = SignalSeries.csv(counts).split(separator: "\n")
  precondition(csv.count == 4 && csv.dropFirst().allSatisfy { $0.contains("raw count") })
  print("SDD · raw count options, module grouping, unsigned values and CSV passed")
  let pcm = choices.filter { $0.module == "PCM" }
  let bank1 = pcm.first { $0.identifier == "0504" }!
  let bank2 = pcm.first { $0.identifier == "0505" }!
  let other = choices.first { $0.module != "PCM" }!
  let pair = [bank1.key, bank2.key]
  let fixture = try! String(contentsOfFile: "tests/fixtures/interleaved.log", encoding: .utf8)
  let readings = db.reopenMeasurement(log: fixture).samples
  let lines = SignalSeries.group(readings)
  let window = ReadingWindow(readings)!
  precondition(lines.count == 2 && abs(window.duration - 8.7) < 1e-8)
  precondition(window.positions(lines[0]).first == 0 && window.positions(lines[1]).last == 1)
  precondition(abs(window.positions(lines[1])[0] - 0.3 / 8.7) < 1e-8)
  precondition(window.positions(lines[0]).last! < 1)
  precondition(ReadingWindow(Array(readings.reversed())) == nil)
  var uneven = readings
  uneven[1].time = 0.4
  let adjusted = SignalSeries.group(uneven)
  precondition(abs(ReadingWindow(uneven)!.positions(adjusted[1])[0] - 0.05 / 8.7) < 1e-8)
  uneven[1].source = "different"
  precondition(ReadingWindow(uneven) == nil)
  let export = SignalSeries.csv(readings).split(separator: "\n")
  precondition(export.count == 31 && export[1].contains("0504") && export[2].contains("0505"))
  precondition(export[30].hasPrefix("9.05,"))
  s.monitorKey = bank1.key
  let single = s.measurementReview()!
  precondition(single.keys == [bank1.key] && single.detail == bank1.review)
  s.monitorKeys.append(bank2.key)
  precondition(!s.stillCurrent(single))
  let review = s.measurementReview()!
  precondition(s.stillCurrent(review) && review.keys == pair && review.code == nil)
  for text in [bank1.title, bank2.title, "22 05 04", "22 05 05", "22 F1 90"] {
    precondition(review.warning.contains(text))
  }
  s.monitorKeys.reverse()
  let reversed = s.measurementReview()!
  precondition(!s.stillCurrent(review) && reversed.options == [bank2, bank1])
  s.runAdapter(.monitor, route: .hs11, serial: false, measurement: review,
    runMeasurement: { _, _ in fatalError("Stale grouped review ran") })
  precondition(!s.busy && !s.adapterActive && !s.notice.isEmpty)
  for invalid in [[], [bank1.key, bank1.key], [bank1.key, other.key], [bank1.key, UInt32.max]] {
    s.monitorKeys = invalid
    precondition(s.measurementReview() == nil)
  }
  s.monitorKeys = pcm.prefix(6).map(\.key)
  precondition(s.measurementReview()?.keys == s.monitorKeys)
  if pcm.count > 6 {
    s.monitorKeys.append(pcm[6].key)
    precondition(s.measurementReview() == nil)
  }
  s.monitorKey = bank2.key
  precondition(s.monitorKeys == [bank2.key])
  s.monitorKeys = pair
  s.choose(s.options.first { $0.year == 2006 }!)
  precondition(s.monitorKeys.isEmpty && !s.stillCurrent(review))
  s.monitorKeys = pair
  s.sdd = nil
  precondition(s.monitorKeys.isEmpty && s.measurementReview() == nil)
  print("SDD · grouped selection, ordered consent, stale and mixed-module recording checks passed")
}

@MainActor private func testRecordedExchanges() throws {
  let s = Session(loadLibrary: false)
  let clip = try String(contentsOfFile: "tests/fixtures/exchanges.csv", encoding: .utf8)
  let a = inspectLog(log: clip, raw: true)
  s.adopt(a, rawMode: true, synthetic: true, sourceText: clip)
  precondition(a.exchangeCount == 3 && a.exchanges.count == 3)
  let first = a.exchanges[0]
  precondition(first.routeLabel == "ms0 18DA60F1 → 18DAF160")
  precondition(first.operationLabel == "Data write · 2E / A123")
  precondition(first.responseLabel == "Positive · 1 pending · Readback · Matched")
  precondition(first.nearby.contains("Request 0.010 s after marker #1"))
  precondition(first.nearby.contains("Time jump on ms0 321 0.350 s after final reply"))
  precondition(a.exchanges[1].operationLabel == "Data read · 22 / A123")
  let last = a.exchanges[2]
  precondition(last.routeLabel == "hs0 720 → 728")
  precondition(last.operationLabel == "Routine · 31 / B987 · Control 01")
  precondition(last.responseLabel == "Negative 31")
  let report = s.diagnosticReport
  for phrase in [ObservedExchange.caution, "Recorded exchanges · 3 of 3 candidates",
    first.evidence, a.exchanges[1].evidence, last.evidence, "Possible time jump"] {
    precondition(report.contains(phrase))
    precondition(a.calendarLines.contains { $0.contains(phrase) })
  }
  for source in [first.requestSource, first.replySource, last.requestSource, last.replySource] {
    precondition(s.counts[source] != nil)
    s.inspect(source)
    precondition(s.page == .explore && s.selectedSource == source)
  }
  let earlier = clip.replacingOccurrences(of: "13500000,,mark,1,,\n", with: "")
    .replacingOccurrences(of: "14000000,14000000", with: "13900000,,mark,1,,\n14000000,14000000")
  let reversed = inspectLog(log: earlier, raw: true)
  precondition(reversed.exchanges.first?.nearby.contains("0.390 s before marker #1") == true)
  let broken = clip.replacingOccurrences(of: ",end,elapsed,", with: ",end,partial,")
  let partial = inspectLog(log: broken, raw: true)
  s.adopt(partial, rawMode: true, synthetic: true, sourceText: broken)
  precondition(partial.exchanges.isEmpty && !s.diagnosticReport.contains("Recorded exchanges"))
  precondition(!s.canShare && s.unsavedLog == nil)
  print("Recorded exchanges · timing, routes, readback, export and partial capture isolation passed")
}

@MainActor private func testClockStep(_ clip: String) {
  let s = Session(loadLibrary: false)
  let a = inspectLog(log: clip, raw: true)
  s.adopt(a, rawMode: true, synthetic: true, sourceText: clip)
  guard a.calendarSteps.count == 1, let step = a.calendarSteps.first else {
    preconditionFailure("Missing calendar step")
  }
  precondition(a.calendarCandidates.isEmpty && a.faults.isEmpty && a.samples.isEmpty)
  precondition(step.source == "ms0 321" && step.shiftLabel == "+60 s")
  precondition(step.framesBefore == 14 && step.framesAfter == 14 && step.gapSeconds == 1)
  precondition(step.timing.contains("0.500 s after marker #1"))
  let report = s.diagnosticReport
  for phrase in [step.before, step.after, step.shiftLabel, step.timing, step.frameSummary,
                 CalendarStep.caution] {
    precondition(report.contains(phrase))
  }
  s.inspect(step.source)
  precondition(s.page == .explore && s.selectedSource == step.source)
  let unmarked = clip.split(separator: "\n").filter { !$0.contains(",mark,") }
    .joined(separator: "\n")
  let clean = inspectLog(log: unmarked, raw: true)
  precondition(clean.calendarSteps.count == 1 && clean.calendarSteps.first?.marker == nil)
  s.adopt(clean, rawMode: true, synthetic: true, sourceText: unmarked)
  precondition(!s.diagnosticReport.contains("marker #1"))
  print("Calendar · synthetic jump, marker, report and source isolation verified")
}

@MainActor private func testExtendedRecords() throws {
  let s = Session(loadLibrary: false)
  let url = URL(fileURLWithPath: "tests/survey.log")
  let survey = try String(contentsOf: url, encoding: .utf8)
  let scan = analyze(log: survey)
  let fault = scan.faults.first!
  s.page = .faults
  s.adopt(scan, rawMode: false, url: url, sourceText: survey)
  let target = ModuleRead.extended(fault)
  guard let approved = s.reviewRead(target) else { preconditionFailure("Missing extended review") }
  precondition(s.stillCurrent(approved) && approved.warning.contains("Extended records"))
  precondition(approved.warning.contains(fault.code) && approved.details.contains("19 06"))
  precondition(s.reviewRead(.snapshot(fault))?.details != approved.details)
  let rejected = extendedCapture(
    log: survey, source: fault.source, code: fault.code, serial: false, confirmed: false,
    control: SurveyControl())
  precondition(rejected.log.isEmpty)
  s.page = .systems
  precondition(!s.stillCurrent(approved))
  s.page = .faults
  s.focusFaultSource = "hs0 18DAF12B"
  precondition(!s.stillCurrent(approved))
  s.focusFaultSource = fault.source
  s.transportSerial = true
  precondition(!s.stillCurrent(approved))
  precondition(s.reviewRead(target)?.warning.contains("USB serial") == true)
  s.transportSerial = false
  s.busy = true
  precondition(!s.stillCurrent(approved))
  s.busy = false
  s.example = true
  precondition(!s.stillCurrent(approved))
  s.example = false
  s.unsavedLog = survey
  precondition(!s.stillCurrent(approved))
  s.unsavedLog = nil
  s.sessionJournal = "Cleanup incomplete"
  precondition(!s.stillCurrent(approved))
  s.sessionJournal = ""
  precondition(s.stillCurrent(approved))
  s.adopt(scan, rawMode: false, url: url, sourceText: survey)
  precondition(!s.stillCurrent(approved))

  let log = try String(contentsOfFile: "tests/fixtures/extended.log", encoding: .utf8)
  let analysis = analyze(log: log)
  for path in ["tests/fixtures/extended.log", "tests/fixtures/inspection.log", "tests/fixtures/archive.log"] {
    let source = URL(fileURLWithPath: path)
    let data = try String(contentsOf: source, encoding: .utf8)
    let saved = analyze(log: data)
    s.adopt(saved, rawMode: false, url: source, sourceText: data)
    let chosen = saved.faults.first { $0.source == fault.source && $0.code == fault.code }!
    precondition(s.reviewRead(.extended(chosen))?.details.contains("19 06 13 2B 22 FF") == true, path)
    precondition(s.reviewRead(.snapshot(chosen))?.details.contains("19 03") == true, path)
  }
  s.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
  let history = analysis.extendedHistory(source: fault.source, code: fault.code)
  precondition(history.count == 1 && history[0].matched && history[0].statusLabel == "Status 09")
  precondition(history[0].raw == "010C020B03C804021080")
  precondition(history[0].counters.map { $0.value } == [2, 200, 12, 11, -128])
  precondition(analysis.extendedHistory(source: "hs0 18DAF12B", code: fault.code).isEmpty)
  precondition(analysis.extendedHistory(source: fault.source, code: "P132B-23").isEmpty)
  let report = s.diagnosticReport
  precondition(report.contains(history[0].raw) && report.contains(history[0].caution))
  for row in history[0].counters {
    precondition(report.contains("\(row.label) · \(row.value)"))
  }
  let unknown = log.replacingOccurrences(of: "22021080", with: "22027E80")
  let unsupported = analyze(log: unknown)
  s.adopt(unsupported, rawMode: false, synthetic: true, sourceText: unknown)
  let raw = unsupported.extendedRecords.first!
  precondition(raw.counters.isEmpty && !raw.issue.isEmpty)
  precondition(s.diagnosticReport.contains(raw.raw) && s.diagnosticReport.contains(raw.issue))
  precondition(!s.diagnosticReport.contains("Occurrences · 2"))
  print("UDS · extended record approval, candidate values, unknown layout and source isolation verified")
}

@MainActor private func testSnapshots() throws {
  let s = Session(loadLibrary: false)
  let url = URL(fileURLWithPath: "tests/survey.log")
  let survey = try String(contentsOf: url, encoding: .utf8)
  let analysis = analyze(log: survey)
  let fault = analysis.faults.first!
  s.page = .faults
  s.adopt(analysis, rawMode: false, url: url, sourceText: survey)
  guard let approved = s.reviewRead(.snapshot(fault)) else { preconditionFailure("Missing review") }
  precondition(s.stillCurrent(approved) && approved.warning.contains("Direct USB"))
  precondition(
    snapshotCapture(
      log: survey, source: fault.source, code: fault.code, serial: false, confirmed: false,
      control: SurveyControl()
    ).log.isEmpty)
  s.transportSerial = true
  precondition(!s.stillCurrent(approved))
  s.transportSerial = false
  s.busy = true
  precondition(!s.stillCurrent(approved))
  s.busy = false
  s.example = true
  precondition(!s.stillCurrent(approved))
  s.example = false
  s.raw = true
  precondition(!s.stillCurrent(approved))
  s.raw = false
  s.unsavedLog = survey
  precondition(!s.stillCurrent(approved))
  s.unsavedLog = nil
  s.sessionJournal = "Cleanup incomplete"
  precondition(!s.stillCurrent(approved))
  s.sessionJournal = ""
  s.adopt(analysis, rawMode: false, url: url, sourceText: survey)
  precondition(!s.stillCurrent(approved))

  let log = try String(contentsOfFile: "tests/fixtures/snapshot.log", encoding: .utf8)
  let stored = analyze(log: log)
  s.adopt(stored, rawMode: false, synthetic: true, sourceText: log)
  let frame = stored.freezeFrames.first!
  precondition(stored.freezeFrames.count == 1 && stored.samples.isEmpty)
  precondition(frame.source == fault.source && frame.code == fault.code && frame.count == 2)
  precondition(s.diagnosticReport.contains("05 04 00 64 05 05 00 C8"))
  precondition(s.diagnosticReport.contains("Stored values unknown"))
  if let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] {
    s.sdd = Sdd.open(path: path)
    if s.sdd?.hasMeasurements() == true {
      precondition(s.storedReadings(frame).map(\.value) == [36, 72])
      precondition(s.diagnosticReport.contains("SDD candidate"))
    }
  }
  let orphan = log.split(separator: "\n").filter { !$0.contains("075902") }.joined(separator: "\n")
  s.adopt(analyze(log: orphan), rawMode: false, synthetic: true, sourceText: orphan)
  precondition(s.capture?.faults.isEmpty == true && s.diagnosticReport.contains(frame.hex))
  let unknown = log.split(separator: "\n").dropFirst(3).joined(separator: "\n")
  s.adopt(analyze(log: unknown), rawMode: false, synthetic: true, sourceText: unknown)
  precondition(!s.cleanUDSSource(frame.source) && s.storedReadings(frame).isEmpty)
  s.adopt(stored, rawMode: false, synthetic: true, sourceText: log)
  s.choose(s.options.first { $0.year == 2010 }!)
  precondition(!s.cleanUDSSource(frame.source) && s.storedReadings(frame).isEmpty)
  s.activeRead = SurveyControl()
  s.stopRead()
  precondition(s.stopping && s.activeSurvey == nil)
  print("UDS · snapshot review, stored readings, report and source isolation verified")
}

@MainActor private func testParts(_ log: String) throws {
  let s = Session(loadLibrary: false)
  let a = analyze(log: log)
  let source = "hs0 18DAF110"
  let target = ModuleRead.parts(source)
  let url = URL(fileURLWithPath: "tests/survey.log")
  let survey = try String(contentsOf: url, encoding: .utf8)
  let input = analyze(log: survey)
  s.adopt(input, rawMode: false, url: url, sourceText: survey)
  s.focusSystem = source
  guard let approved = s.reviewRead(target) else { preconditionFailure("Missing parts review") }
  precondition(s.stillCurrent(approved) && approved.warning.contains("Direct USB"))
  precondition(
    moduleCapture(
      log: survey, source: source, serial: false, confirmed: false, control: SurveyControl()
    ).log.isEmpty)
  s.focusSystem = "hs0 18DAF12B"
  precondition(!s.stillCurrent(approved))
  s.focusSystem = source
  s.page = .faults
  precondition(!s.stillCurrent(approved))
  s.page = .systems
  s.transportSerial = true
  precondition(!s.stillCurrent(approved))
  s.transportSerial = false
  s.raw = true
  precondition(!s.stillCurrent(approved))
  s.raw = false
  s.example = true
  precondition(!s.stillCurrent(approved))
  s.example = false
  s.unsavedLog = survey
  precondition(!s.stillCurrent(approved))
  s.unsavedLog = nil
  s.sessionJournal = "Incomplete session"
  precondition(!s.stillCurrent(approved))
  s.sessionJournal = ""
  s.captureURL = nil
  precondition(!s.stillCurrent(approved))
  s.adopt(input, rawMode: false, url: url, sourceText: survey)
  s.focusSystem = source
  precondition(!s.stillCurrent(approved))
  s.choose(s.options.first { $0.year == 2010 }!)
  s.focusSystem = source
  precondition(s.reviewRead(target) == nil)

  s.adopt(a, rawMode: false, synthetic: true, sourceText: log)
  precondition(s.sourceIndex.parts[source]?.count == 4 && s.sourceIndex.result(source) == "Parts")
  precondition(s.sourceIndex.parts["hs0 18DAF12B"] == nil)
  let report = s.diagnosticReport
  for part in a.moduleParts {
    precondition(!part.conflict && report.contains(part.value!))
    precondition(report.contains(part.identifier) && report.contains(part.hex))
  }
  let conflicting = log + "\n(0.150) hs0 18DAF110#0662F111414231"
  s.adopt(analyze(log: conflicting), rawMode: false, synthetic: true)
  precondition(s.sourceIndex.result(source) == "Conflict")
  precondition(s.diagnosticReport.contains("Conflicting responses"))
  print("UDS · parts, conflicts, report and approval isolation verified")
}

@MainActor private func testArchive(_ log: String) throws {
  let s = Session(loadLibrary: false)
  let source = "hs0 18DAF110"
  let target = ModuleRead.archive(source)
  let url = URL(fileURLWithPath: "tests/survey.log")
  let survey = try String(contentsOf: url, encoding: .utf8)
  let scan = analyze(log: survey)
  s.adopt(scan, rawMode: false, url: url, sourceText: survey)
  s.focusSystem = source
  guard let approved = s.reviewRead(target) else { preconditionFailure("Missing archive review") }
  precondition(approved.warning.contains(target.label) && s.stillCurrent(approved))
  precondition(s.reviewRead(.parts(source))?.details != approved.details)
  precondition(
    archiveCapture(
      log: survey, source: source, serial: false, confirmed: false, control: SurveyControl()
    ).log.isEmpty)
  s.focusSystem = "hs0 18DAF118"
  precondition(!s.stillCurrent(approved) && s.reviewRead(.archive("hs0 18DAF118")) == nil)
  s.focusSystem = source
  s.page = .faults
  precondition(!s.stillCurrent(approved))
  s.page = .systems
  s.transportSerial = true
  precondition(!s.stillCurrent(approved))
  s.transportSerial = false
  s.example = true
  precondition(!s.stillCurrent(approved))
  s.example = false
  s.raw = true
  precondition(!s.stillCurrent(approved))
  s.raw = false
  s.unsavedLog = survey
  precondition(!s.stillCurrent(approved))
  s.unsavedLog = nil
  s.sessionJournal = "Incomplete session"
  precondition(!s.stillCurrent(approved))
  s.sessionJournal = ""
  s.captureURL = nil
  precondition(!s.stillCurrent(approved))
  s.adopt(scan, rawMode: false, url: url, sourceText: survey)
  s.focusSystem = source
  precondition(!s.stillCurrent(approved))

  let archive = analyze(log: log)
  s.adopt(archive, rawMode: false, synthetic: true, sourceText: log)
  guard let row = archive.snapshotCoverage.first else { preconditionFailure("No coverage") }
  precondition(row.verified && row.listed == 2 && row.received == 2 && row.source == source)
  precondition(row.details.isEmpty && archive.faults.count == 1 && archive.freezeFrames.count == 2)
  let report = s.diagnosticReport
  for line in archive.coverageLines where !line.isEmpty { precondition(report.contains(line)) }
  for frame in archive.freezeFrames {
    precondition(report.contains(frame.code) && report.contains(frame.hex))
  }

  let partial = log.split(separator: "\n").prefix(6).joined(separator: "\n")
  let incomplete = analyze(log: partial)
  s.adopt(incomplete, rawMode: false, synthetic: true, sourceText: partial)
  guard let gap = incomplete.snapshotCoverage.first else { preconditionFailure("No partial index") }
  precondition(!gap.verified && gap.received == 0 && gap.listed == 2 && gap.missing.count == 2)
  precondition(s.diagnosticReport.contains(gap.reason))
  for record in gap.missing {
    precondition(s.diagnosticReport.contains("Missing · " + record))
  }
  let unexpected = log.replacingOccurrences(of: "#21020105040078", with: "#21030105040078")
  let other = analyze(log: unexpected)
  s.adopt(other, rawMode: false, synthetic: true, sourceText: unexpected)
  guard let mismatch = other.snapshotCoverage.first else { preconditionFailure("Missing index") }
  precondition(!mismatch.verified && mismatch.unlisted.count == 1 && mismatch.missing.count == 1)
  precondition(s.diagnosticReport.contains("Unlisted · " + mismatch.unlisted[0]))
  print("UDS · archive, missing and unlisted snapshots, reports and approval isolation verified")
}

@MainActor private func testCalibration(extended: Bool = false) throws {
  let s = Session(loadLibrary: false)
  let filename = extended ? "cal29.log" : "obd-calibration.log"
  let log = try String(contentsOfFile: "tests/fixtures/\(filename)", encoding: .utf8)
  let srcA = extended ? "hs0 18DAF110" : "hs0 7E8"
  let srcB = extended ? "hs0 18DAF118" : "hs0 7E9"
  let operation = extended ? "cal29" : "calibration"
  let analysis = inspectLog(log: log, raw: false)
  s.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
  precondition(cal29Log(log: log) == extended && calibrationLog(log: log) != extended)
  precondition(analysis.isCalibrationRead && analysis.scanOutcome?.operation == operation)
  precondition(analysis.factoryCandidates == ["DEMO-ENGINE-A", "DEMO-ENGINE-B", "DEMO-GEARBOX"])
  precondition(analysis.calibrations.count == 2 && analysis.obdFrames.isEmpty && analysis.faults.isEmpty)
  let sources = Dictionary(uniqueKeysWithValues: analysis.calibrations.map { ($0.source, $0) })
  let first = sources[srcA]!
  precondition(first.mask == "14000000" && first.calibrationPairs.count == 2)
  precondition(first.calibrationPairs.map { $0.id } == ["DEMO-ENGINE-A", "DEMO-ENGINE-B"])
  precondition(first.calibrationPairs.map { $0.cvn } == ["12345678", "ABCDEF01"])
  precondition(sources[srcB]?.calibrationPairs.first?.cvn == "00001234")
  let report = s.diagnosticReport
  precondition(report.contains(extended ? "Mode 09 · 29-bit" : "Mode 09 · 11-bit"))
  precondition(report.contains(srcA) && report.contains(srcB))
  precondition(report.contains("CALID  DEMO-ENGINE-B · CVN  ABCDEF01"))
  precondition(report.contains("CALID  DEMO-GEARBOX · CVN  00001234"))
  precondition(report.contains(CalibrationSource.scope) && !report.contains("No confirmed pairing"))
  let multiple = log.replacingOccurrences(
    of: "0749060100001234", with: "100B490602000012\n(5.016000) \(srcB)#21340000CAFE0000")
  let unpaired = analyze(log: multiple)
  s.adopt(unpaired, rawMode: false, synthetic: true, sourceText: multiple)
  let second = unpaired.calibrations.first { $0.source == srcB }!
  precondition(second.calibrationPairs.isEmpty && second.unpairedLines.count == 4)
  precondition(second.unpairedLines.last == "CVN  0000CAFE")
  precondition(s.diagnosticReport.contains("No confirmed pairing"))
  precondition(!s.diagnosticReport.contains("CALID  DEMO-GEARBOX · CVN"))
  let action: AdapterAction = extended ? .cal29 : .calibration
  precondition(action.usesSurveyControl && action.replacesSession && !action.selectable)
  precondition(!action.scansModules && action.readsObd && action.usesExtendedObd == extended)
  let addresses = extended
    ? ["18DB33F1", "18DAF1xx", "18DAxxF1", "HS · 29-bit", "Repeat 09 04", "No VIN query or writes"]
    : ["7DF", "7E8", "7E9", "HS · 11-bit", "No writes"]
  for route in CanRoute.allCases {
    precondition(action.operation(route) == operation)
    s.transportSerial = false
    let direct = s.adapterReview(action, route: route)
    s.transportSerial = true
    let serial = s.adapterReview(action, route: route)
    precondition(direct != serial && !direct.serial && serial.serial)
    for info in [direct, serial] {
      for token in addresses + ["09 00", "09 04", "09 06", "500 kbit/s", "6 and 14", "Isolated"] {
        precondition(info.warning.contains(token), token)
      }
      precondition(!info.warning.contains(extended ? "7DF" : "18DB33F1"))
    }
  }
  let partial = log.split(separator: "\n").dropLast().joined(separator: "\n") + "\n"
  s.adopt(analyze(log: partial), rawMode: false, synthetic: true, sourceText: partial)
  precondition(s.capture?.calibrations.isEmpty == true && s.diagnosticReport.contains(CalibrationSource.incomplete))
  precondition(s.capture?.factoryCandidates.isEmpty == true)
  precondition(!s.diagnosticReport.contains("CALID  DEMO-ENGINE-B · CVN  ABCDEF01"))
  s.discardCapture()
  precondition(s.diagnosticReport.isEmpty)
  print("\(operation) · calibration pairs, independent lists, reports and adapter review verified")
}

@MainActor private func testObdFrame() throws {
  let s = Session(loadLibrary: false)
  let log = try String(contentsOfFile: "tests/fixtures/obd-freeze.log", encoding: .utf8)
  let analysis = inspectLog(log: log, raw: false)
  s.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
  precondition(analysis.obdFrames.count == 1 && analysis.scanOutcome?.operation == "freeze")
  precondition(analysis.samples.isEmpty && analysis.freezeFrames.isEmpty && analysis.faults.isEmpty)
  let frame = analysis.obdFrames[0]
  precondition(frame.linkedCode == "P0234" && frame.readings.count == 6)
  precondition(s.sourceIndex.obdFrames[frame.source]?.count == 1 && s.sourceIndex.signals.isEmpty)
  let report = s.diagnosticReport
  precondition(report.contains(frame.title) && report.contains(frame.stamp))
  precondition(report.contains("Trigger code · P0234") && report.contains(frame.association))
  precondition(report.contains("Stored · RPM · 1800") && report.contains("Stored · MAP kPa · 165"))
  let action = AdapterAction.freeze
  precondition(action.replacesSession && !action.selectable && action.operation(.ms29) == "freeze")
  let review = s.adapterReview(action, route: .ms29)
  precondition(review.warning.contains("7DF") && review.warning.contains("02 02 00"))
  precondition(review.warning.contains("HS · 11-bit") && review.warning.contains("6 and 14"))
  s.transportSerial.toggle()
  precondition(review != s.adapterReview(action, route: .ms29))
  let partial = log.split(separator: "\n").dropLast().joined(separator: "\n")
  s.adopt(analyze(log: partial), rawMode: false, synthetic: true, sourceText: partial)
  precondition(!s.diagnosticReport.contains("Trigger code · P0234"))
  precondition(s.capture?.obdFrames.allSatisfy { $0.linkedCode == nil } == true)
  let live = "(1.000) hs0 7E8#04410C1C20\n"
  s.adopt(analyze(log: live), rawMode: false, synthetic: true, sourceText: live)
  precondition(s.sourceIndex.obdFrames.isEmpty && !s.diagnosticReport.contains("OBD freeze frame"))
  precondition(s.capture?.samples.first?.value == 1800)
  print("OBD · stored conditions, report isolation and adapter review verified")
}

@MainActor private func testBroadcast() throws {
  let s = Session(loadLibrary: false)
  let summary = readConfiguration(path: "tests/fixtures/ccf.xml")
  s.configuration = ConfigurationReview(report: summary)
  let summaryID = s.configuration.id
  let recording = URL(fileURLWithPath: "tests/fixtures/configuration-can.log")
  let log = try Session.captureText(recording)
  let a = inspectLog(log: log, raw: true)
  guard let primary = a.configurationBroadcasts.first(where: { $0.source == "ms0 401" }),
    let companion = a.configurationBroadcasts.first(where: { $0.source == "ms0 400" })
  else { preconditionFailure("Missing synthetic configuration candidates") }
  precondition(primary.year == 2010 && primary.engine == "5.0 V8 SC" && primary.repeated == 28)
  precondition(companion.conflicts == [2] && companion.repeated == 35)
  s.adopt(a, rawMode: true, url: recording, synthetic: true, sourceText: log)
  precondition(s.configurationSource == .recording && s.configuration.id == summaryID)
  precondition(s.broadcastInput == log && !primary.matches(s.profile))
  precondition(s.sourceIndex.identity == nil && a.vins.isEmpty)
  let report = s.diagnosticReport
  for phrase in [primary.coverage, primary.detail, primary.vehicle, "Conflicting slots · 2",
                 ConfigurationBroadcast.caution] {
    precondition(report.contains(phrase))
  }
  precondition(!report.contains("SALLM"))
  let other = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  defer { try? FileManager.default.removeItem(at: other) }
  let changed = log.replacingOccurrences(of: "401#0415", with: "401#04FF")
  try changed.write(to: other, atomically: true, encoding: .utf8)
  func compare() {
    s.compareRecording(other)
    precondition(s.broadcastReview.loading)
    let until = Date().addingTimeInterval(5)
    while s.broadcastReview.loading && until > Date() {
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    precondition(!s.broadcastReview.loading)
  }
  compare()
  guard let comparison = s.broadcastReview.result, comparison.error.isEmpty,
    let first = comparison.blocks.first(where: { $0.source == primary.source }),
    let second = comparison.blocks.first(where: { $0.source == companion.source })
  else { preconditionFailure("Missing synthetic comparison") }
  precondition(first.changedOffsets == [21] && second.excludedSlots == [2])
  precondition(first.differenceLines.contains("Changed byte offsets (from 0) · 21"))
  precondition(second.differenceLines.contains("Excluded slots · 2"))
  precondition(s.broadcastInput == log && s.configuration.id == summaryID)
  s.inspect(primary.source)
  precondition(s.page == .explore && s.selectedSource == primary.source)
  s.choose(s.options.first { primary.matches($0) }!)
  precondition(s.broadcastReview.result == nil && primary.matches(s.profile))
  try Data([0xff]).write(to: other)
  compare()
  precondition(s.broadcastReview.result == nil && s.broadcastReview.failure != nil)
  try changed.write(to: other, atomically: true, encoding: .utf8)
  s.compareRecording(other)
  precondition(s.broadcastReview.loading)
  let pending = s.broadcastReview.id
  s.discardCapture()
  let cleared = s.broadcastReview.id
  RunLoop.main.run(until: Date().addingTimeInterval(0.1))
  precondition(cleared != pending && s.broadcastReview.id == cleared)
  precondition(s.broadcastInput == nil && s.broadcastReview.result == nil)
  s.adopt(analyze(log: log), rawMode: false, synthetic: true, sourceText: log)
  precondition(s.configurationSource == .summary && s.broadcastInput == nil)
  print("Configuration · block coverage, comparison, reporting and capture isolation verified")
}

@MainActor private func testBodyMemory() throws {
  let s = Session(loadLibrary: false)
  let action = AdapterAction.body
  let path = URL(fileURLWithPath: "tests/fixtures/body.jsonl")
  let fixture = try String(contentsOf: path, encoding: .utf8)
  let sample = inspectLog(log: fixture, raw: false)
  precondition(action.usesDS2 && !action.usesCAN && action.replacesSession)
  precondition(action.warning(.ms11).contains("Isolated bench"))
  precondition(action.referenceGuide.lastPathComponent == "body-ds2.md")
  precondition(sample.bodyMemory?.faults.map(\.code) == ["0x0117", "0x0030"])
  precondition(sample.faults.isEmpty && sample.heaterFaults.isEmpty)
  s.adopt(sample, rawMode: false, url: path, sourceText: fixture)
  precondition(s.serialReview(action) == nil)
  let report = s.diagnosticReport
  for term in ["BPM candidate", "synthetic", "0x0117", "0x0030", "Possible count 3",
               "Possible present flag clear", "Possible present flag set", BodyMemory.caution] {
    precondition(report.contains(term), term)
  }
  precondition(!report.contains("Fault records 0") && !report.contains("HVAC code mask"))
  var climate = sample.bodyMemory!
  climate.module = "HVAC"
  precondition(climate.reportLines.contains { $0.contains("130 of 390") })
  if let index = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] {
    let db = Sdd.open(path: index)
    let memory = sample.bodyMemory!
    precondition(memory.definitions(in: db, code: "0x0117").isEmpty)
    precondition(!memory.definitions(in: db, code: "0x0030").isEmpty)
  }

  let empty = fixture.split(separator: "\n").prefix(7).joined(separator: "\n")
    .replacingOccurrences(of: "ED05A0024A", with: "ED05A00048")
  let zero = analyze(log: empty)
  precondition(zero.bodyMemory?.faults.isEmpty == true)
  precondition(zero.bodyMemory!.summary.contains("Vehicle condition unknown"))
  precondition(analyze(log: String(fixture.dropLast(30))).bodyMemory == nil)

  // Change the file label inside this test only. All adapter work below is injected.
  let reference = fixture.replacingOccurrences(of: "synthetic", with: "reference")
  let analysis = analyze(log: reference)
  s.adopt(analysis, rawMode: false, url: path, synthetic: true, sourceText: reference)
  precondition(s.serialReview(action) == nil)
  s.adopt(analysis, rawMode: false, url: path, sourceText: reference)
  precondition(s.serialReview(.heater) == nil && s.serialReview(.parking) == nil)
  let review = s.adapterReview(action, route: .hs11)
  for term in ["BPM", "2008", "3.6 TDV8", "ED0400E9", "ED050400EC", "ED050401ED"] {
    precondition(review.warning.contains(term), term)
  }
  let original = s.profile
  s.profile = s.options.first { $0.year == 2010 }!
  precondition(s.serialReview(action) == nil && s.adapterReview(action, route: .hs11) != review)
  s.profile = original
  s.transportSerial = true
  precondition(s.adapterReview(action, route: .hs11) != review)
  let next = s.adapterReview(action, route: .hs11)
  s.adopt(analysis, rawMode: false, url: path, sourceText: reference)
  precondition(s.adapterReview(action, route: .hs11) != next)
  let saved = reference.replacingOccurrences(of: "reference", with: "recording")
  s.runAdapter(
    action, route: .hs11, serial: true, describeAdapter: { "Software peer" },
    runBody: { log, year, engine, serial, _ in
      precondition(log == reference && year == 2008 && engine == "3.6 TDV8" && serial)
      return VehicleCapture(note: "Software peer", log: saved)
    })
  precondition(s.activeDS2 != nil && s.activeSurvey == nil && s.adapterActive)
  let deadline = Date().addingTimeInterval(5)
  while s.busy && Date() < deadline {
    RunLoop.main.run(until: Date().addingTimeInterval(0.01))
  }
  precondition(!s.busy && !s.adapterActive && s.activeDS2 == nil && s.page == .reader)
  precondition(s.unsavedLog == saved && s.capture?.bodyMemory?.origin == "recording")
  precondition(s.serialReview(action) == nil)
  print("DS2 · body module approval, capture, labels, empty reply and report passed")
}

@MainActor private func testUSBRecording(_ ext: String) throws {
  let path = URL(fileURLWithPath: "tests/fixtures/body-usb.\(ext)")
  let s = Session(loadLibrary: false)
  let original = s.captureRevision
  let vin = "SALLMAM738A123456"
  s.page = .adapter
  s.usbRecording = try USBRecording(url: path)
  precondition(s.usbRecording!.initial.ds2 && !s.usbRecording!.canCheck)
  precondition(!s.usbRecording!.canExportFrames)
  precondition(s.usbRecording!.initial.reference == nil && s.usbRecording!.approval == nil)
  s.usbRecording?.vin = vin
  precondition(!s.usbRecording!.canCheck)
  s.usbRecording?.module = "BPM"
  precondition(s.usbRecording!.canCheck)
  func finish() {
    let deadline = Date().addingTimeInterval(5)
    while s.busy && Date() < deadline {
      RunLoop.main.run(until: Date().addingTimeInterval(0.01))
    }
    precondition(!s.busy)
  }
  s.checkUSBLabels()
  s.usbRecording?.module = "RAIN"
  finish()
  precondition(s.usbRecording!.result == nil)
  s.usbRecording?.module = "BPM"
  s.checkUSBLabels()
  finish()
  let approved = s.usbRecording!.approval!
  let log = s.usbRecording!.reference(for: approved)!
  precondition(bodyReview(log: log, year: 2008, engine: "3.6 TDV8") == s.usbRecording!.result!.review)
  precondition(s.captureRevision == original && s.capture == nil && s.captureURL == nil && s.unsavedLog == nil)
  precondition(!s.canShare && s.serialReview(.body) == nil && !s.adapterActive)
  s.usbRecording?.vin = "SALLMAM738A123457"
  precondition(s.usbRecording!.approval == nil && s.usbRecording!.reference(for: approved) == nil)
  s.usbRecording?.vin = vin
  s.usbRecording?.checkLabels()
  precondition(s.usbRecording!.approval != nil && s.usbRecording!.reference(for: approved) == nil)
  s.usbRecording?.module = "HVAC"
  s.usbRecording?.checkLabels()
  precondition(s.usbRecording!.approval == nil)
  s.usbRecording?.module = "BPM"
  s.usbRecording?.vin = "INVALID"
  precondition(!s.usbRecording!.canCheck)
  s.page = .reader
  precondition(s.usbRecording == nil)

  let fm = FileManager.default
  let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try fm.createDirectory(at: dir, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: dir) }
  let output = dir.appendingPathComponent("reference.jsonl")
  try USBRecording.write(log, to: output)
  let mode = try fm.attributesOfItem(atPath: output.path)[.posixPermissions] as? NSNumber
  precondition(mode?.intValue == 0o600)
  do {
    try USBRecording.write("overwrite", to: output)
    preconditionFailure("Replaced an existing reference")
  } catch {}
  let copy = try String(contentsOf: output, encoding: .utf8)
  precondition(copy == log)
  let oversized = dir.appendingPathComponent("oversized.pcap")
  precondition(fm.createFile(atPath: oversized.path, contents: nil))
  let file = try FileHandle(forWritingTo: oversized)
  try file.truncate(atOffset: UInt64(USBRecording.limit + 1))
  try file.close()
  do {
    _ = try USBRecording(url: oversized)
    preconditionFailure("Accepted an oversized USB recording")
  } catch {}
  print("USBPcap · labels, stale approvals, bounded import and private reference export passed")
}

@MainActor private func testUSBCAN(_ ext: String) throws {
  let path = URL(fileURLWithPath: "tests/fixtures/can-usb.\(ext)")
  let s = Session(loadLibrary: false)
  let original = s.captureRevision
  s.page = .adapter
  let doc = try USBRecording(url: path)
  s.usbRecording = doc
  precondition(doc.canExportFrames && !doc.initial.responses && !doc.initial.ds2)
  precondition(doc.openFrames == "Session → Open raw CAN")
  precondition(!doc.canCheck && doc.approval == nil && doc.initial.reference == nil)
  let fm = FileManager.default
  let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
  try fm.createDirectory(at: dir, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: dir) }
  let output = dir.appendingPathComponent("received.log")
  let wrong = dir.appendingPathComponent("wrong.jsonl")
  for (url, revision) in [(wrong, doc.revision), (output, UUID())] {
    do {
      try doc.writeFrames(to: url, accepted: revision)
      preconditionFailure("Accepted a wrong extension or stale USB review")
    } catch {}
    precondition(!fm.fileExists(atPath: url.path))
  }
  try doc.writeFrames(to: output, accepted: doc.revision)
  let mode = try fm.attributesOfItem(atPath: output.path)[.posixPermissions] as? NSNumber
  precondition(mode?.intValue == 0o600)
  do {
    try doc.writeFrames(to: output, accepted: doc.revision)
    preconditionFailure("Replaced a CAN export")
  } catch {}
  let copy = try Session.captureText(output)
  precondition(copy == doc.initial.canLog)
  let raw = inspectLog(log: copy, raw: true)
  precondition(!raw.packets.isEmpty && raw.damaged == 0)
  precondition(s.captureRevision == original && s.capture == nil && s.captureURL == nil)
  precondition(!s.canShare && s.unsavedLog == nil && !s.adapterActive)
  print("USBPcap · private CAN export, raw import and session isolation passed")
}

@MainActor private func testMode01Scales() throws {
  let snapshot = try String(contentsOfFile: "tests/fixtures/scale29.log", encoding: .utf8)
  let session = Session(loadLibrary: false)
  let lines = snapshot.split(separator: "\n")
  precondition(lines.count == 13)
  // Two scale reads plus their rechecks leave 32 windows for two data PIDs.
  let pair = Array(lines[6...7])
  let rows = Array(lines[1...5]) + Array(repeating: pair, count: 16).flatMap { $0 } + Array(lines[8...12])
  var recording = lines[0].replacingOccurrences(of: "obd29", with: "telemetry29") + "\n"
  for (i, row) in rows.enumerated() {
    let ticks = 1_400_000 * (i + 1)
    recording += String(format: "(%d.%06d)", ticks / 1_000_000, ticks % 1_000_000)
    recording += String(row.drop { $0 != ")" }.dropFirst()) + "\n"
  }
  for log in [snapshot, recording] {
    let isSnapshot = log == snapshot
    let a = analyze(log: log)
    session.adopt(a, rawMode: false, synthetic: true, sourceText: log)
    precondition(session.mode01Read == (isSnapshot ? .obd29 : .telemetry29))
    precondition(session.completeMode01Read && session.monitorMode == .obd29)
    let report = session.diagnosticReport
    let csv = SignalSeries.csv(a.samples)
    precondition(report.contains("rechecked scales per source") && !session.canShare)
    let cases: [(String, Double)] = [
      ("MAP kPa (PID 4F)", 127.0 * 770 / 255), ("MAF g/s (PID 50)", 58000.0 * 1000 / 65535)
    ]
    precondition(a.samples.count == (isSnapshot ? 2 : 32))
    for (signal, expected) in cases {
      let channel = a.samples.filter { $0.signal == signal }
      precondition(channel.count == (isSnapshot ? 1 : 16))
      precondition(channel.allSatisfy { abs($0.value - expected) < 0.000001 })
      precondition(report.contains("hs0 18DAF110   " + signal) && csv.contains(signal))
    }
    let zero = log
      .replacingOccurrences(of: "414F0000004D", with: "414F00000000")
      .replacingOccurrences(of: "415064000000", with: "415000000000")
    let defaults = analyze(log: zero)
    session.adopt(defaults, rawMode: false, synthetic: true, sourceText: zero)
    precondition(session.completeMode01Read && defaults.samples.count == a.samples.count)
    precondition(defaults.samples[0].value == 127 && defaults.samples[1].value == 580)
    precondition(defaults.samples.allSatisfy { $0.signal.hasSuffix("(default scale)") })
    let last = log.range(of: "414F0000004D", options: .backwards)!
    let changed = log.replacingCharacters(in: last, with: "414F0000004C")
    let unverified = analyze(log: changed)
    session.adopt(unverified, rawMode: false, synthetic: true, sourceText: changed)
    precondition(session.unverifiedMode01Read && unverified.samples.isEmpty)
    precondition(session.diagnosticReport.contains("incomplete or unverified"))
    precondition(!session.diagnosticReport.contains("Support masks rechecked"))
  }
  print("Emissions · 29-bit scale overrides, defaults, exports and changed rechecks passed")
}

@MainActor private func testExtendedObdReview() {
  let s = Session(loadLibrary: false)
  for route in CanRoute.allCases {
    let a = AdapterAction.fault29
    precondition(a.operation(route) == "fault29" && a.usesSurveyControl && a.usesCAN && !a.selectable)
    for serial in [false, true] {
      s.transportSerial = serial
      let freeze = s.adapterReview(.freeze29, route: route)
      precondition(freeze.serial == serial && AdapterAction.freeze29.operation(route) == "freeze29")
      for term in ["18DB33F1", "02 00 00", "02 02 00", "29-bit", "500 kbit/s", "pins 6 and 14", "Isolated"] {
        precondition(freeze.warning.contains(term), term)
      }
      let info = s.adapterReview(a, route: route)
      precondition(info.serial == serial)
      for term in ["18DB33F1", "18DAF1xx", "18DAxxF1", "29-bit", "500 kbit/s", "pins 6 and 14",
        "Isolated", "stored (03)", "pending (07)", "permanent (0A)", "No clearing"] {
        precondition(info.warning.contains(term), term)
      }
    }
  }
  let a = AdapterAction.obd29
  precondition(a.replacesSession && a.usesCAN && !a.selectable)
  for route in CanRoute.allCases {
    precondition(a.operation(route) == "obd29")
    for serial in [false, true] {
      s.transportSerial = serial
      let review = s.adapterReview(a, route: route)
      precondition(review.serial == serial && review.warning.contains(serial ? "USB serial" : "Direct USB"))
      for term in ["18DB33F1", "18DAF1xx", "29-bit", "500 kbit/s", "pins 6 and 14", "Isolated",
        "MAP (4F)", "MAF (50)", "Recheck scales and masks", "23 single-frame requests"] {
        precondition(review.warning.contains(term))
      }
      precondition(!review.warning.contains("7DF") && !review.warning.contains("pins 3 and 11"))
      let op = (serial ? "cdc-" : "") + a.operation(route)
      precondition(jlrCapture(operation: op, confirmed: false).note.contains("confirmation"))
    }
  }
  let log = """
    (1.001) hs0 18DAF110#06410000100000AA
    (1.100) hs0 18DAF110#04410C0FA0FFFFFF
    (1.300) hs0 18DAF110#06410000100000AA
    """
  let saved = annotateScan(log: log, note: "3 received frames", operation: "obd29", year: 2008)
  let r = inspectLog(log: saved, raw: false)
  precondition(r.scanOutcome?.operation == "obd29" && r.damaged == 0)
  precondition(r.samples.count == 1 && r.samples.first?.source == "hs0 18DAF110")
  precondition(r.samples.first?.value == 1000 && r.vins.isEmpty && r.faults.isEmpty)
  print("Emissions · 29-bit review, source and recorded sample passed")
}

@MainActor private func testHeightSheet() {
  let s = Session(loadLibrary: false)
  let year: UInt16 = 2008
  precondition(s.heights.report(year: year) == nil)
  s.heights.measured = ["491", "495", "480", "486"]
  s.heights.indicated = ["-3", "-1", "-1", "2"]
  let a = s.heights.result(year: year)!
  precondition(a.front.residualMm == 2 && a.front.belowThreeMm)
  precondition(a.rear.residualMm == 3 && !a.rear.belowThreeMm)
  let text = s.heights.report(year: year)!
  precondition(text.contains("Rear,483,-3,3,-6,-3,3") && text.contains("Front left,491,-3"))
  precondition(s.heights.report(year: 2010) == nil && !s.canShare)
  s.heights.indicated[2] = "1.5"
  precondition(s.heights.result(year: year) == nil)
  s.profile = s.options.first { $0.year == 2010 }!
  precondition(s.heights.measured.allSatisfy { $0.isEmpty })
  let missing = factoryPackages(path: "/nonexistent", vin: "", part: "ABC-123")
  precondition(!missing.error.isEmpty && missing.software.isEmpty && missing.asBuilt.isEmpty)
  if let path = ProcessInfo.processInfo.environment["SDD_FILE"] {
    let hit = factoryPackages(path: path, vin: "", part: "BH42-12K532-NCK")
    precondition(hit.error.isEmpty && hit.software == "BH42-12K532-NCK.zip")
    precondition(hit.current && hit.legacy && hit.sizeBytes == 148155)
    print("Software · exact private package lookup passed")
  }
  print("Ride height · offsets, boundary, year reset and report passed")
}

@MainActor private func testReadiness29() throws {
  let s = Session(loadLibrary: false)
  let action = AdapterAction.readiness29
  precondition(action.usesCAN && action.usesSurveyControl && action.readsObd && action.replacesSession)
  precondition(!action.selectable && !action.identifiesVehicle && !action.recordsObd)
  for route in CanRoute.allCases {
    precondition(action.operation(route) == "readiness29")
    for serial in [false, true] {
      s.transportSerial = serial
      let review = s.adapterReview(action, route: route)
      precondition(review.serial == serial && review.warning.contains(serial ? "USB serial" : "Direct USB"))
      for term in ["18DB33F1", "18DAF1xx", "29-bit", "500 kbit/s", "pins 6 and 14", "Isolated",
        "12 Mode 01", "00, 20 and 40", "01, 30, 31, 41, 4D and 4E", "No VIN query, clearing or writes"] {
        precondition(review.warning.contains(term), term)
      }
      precondition(!review.warning.contains("7DF") && !review.warning.contains("pins 3 and 11"))
    }
  }

  let log = try Session.captureText(URL(fileURLWithPath: "tests/fixtures/readiness29.log"))
  let a = inspectLog(log: log, raw: false)
  s.adopt(a, rawMode: false, synthetic: true, sourceText: log)
  precondition(a.isReadinessRead && a.readiness.count == 2 && s.mode01Read == nil && !s.canShare)
  precondition(a.faults.isEmpty && a.vins.isEmpty && !a.isCalibrationRead)
  let report = s.diagnosticReport
  for line in [
    "hs0 18DAF110 · Compression layout · MIL on · DTC count 2",
    "hs0 18DAF118 · Spark layout · MIL off · DTC count 0",
    "Since clear · 4 warm-ups · 123 km · 240 min",
    "Run time with MIL on · 7 min", "Since clear · Boost pressure · complete",
    "Since clear · Particulate filter · incomplete", "This drive cycle · Boost pressure · enabled · incomplete",
    "This drive cycle · Particulate filter · disabled · incomplete", ReadinessSource.scope
  ] {
    precondition(report.contains(line) && a.readinessLines.contains(line), line)
  }
  precondition(!report.contains("Fault records 0") && !report.contains(ReadinessSource.incomplete))
  let second = a.readiness.first { $0.source == "hs0 18DAF118" }!
  precondition(second.counters.isEmpty && second.thisCycle.isEmpty)

  let partial = log.split(separator: "\n").dropLast().joined(separator: "\n") + "\n"
  s.adopt(inspectLog(log: partial, raw: false), rawMode: false, synthetic: true, sourceText: partial)
  precondition(s.capture?.readiness.isEmpty == true && !readiness29Log(log: partial))
  precondition(s.diagnosticReport.contains(ReadinessSource.incomplete))
  precondition(!s.diagnosticReport.contains("MIL on") && !s.diagnosticReport.contains("warm-ups"))
  print("Readiness · approval, per-source monitors, counters and incomplete report checks passed")
}

@MainActor private func testStateHistory() throws {
  let label = "OK, \"on\""
  func row(_ time: Double, _ value: Double, _ state: String?) -> Reading {
    Reading(state: state, time: time, source: "hs0 701", signal: "Switch", value: value)
  }
  let values = [row(0, 3, label), row(1, 3, label), row(2, 6, label), row(3, 6, nil)]
  let history = StateHistory(values)!
  precondition(history.latest == "Unlabelled" && history.changes == 2)
  precondition(history.observations.map(\.time) == [0, 2, 3])
  precondition(history.report.last == "3.000000 s · 6 · Unlabelled")
  let csv = SignalSeries.csv(values)
  precondition(csv.hasPrefix("time_seconds,source,signal,value,state\n"))
  precondition(csv.contains("3.0,\"OK, \"\"on\"\"\"") && csv.hasSuffix("6.0,\"\""))
  let numeric = [values[3]]
  precondition(StateHistory(numeric) == nil)
  precondition(SignalSeries.csv(numeric) == "time_seconds,source,signal,value\n3.0,\"hs0 701\",\"Switch\",6.0")
  print("Switch transitions, unknown states and CSV checked")
  guard let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] else { return }
  let db = Sdd.open(path: path)
  let log = try String(contentsOfFile: "tests/fixtures/switches.log", encoding: .utf8)
  let result = db.reopenMeasurement(log: log)
  precondition(result.samples.count == 49 && result.samples.compactMap(\.state).count == 42)
  let series = SignalSeries.group(result.samples)
  precondition(series.count == 7)
  func field(_ index: Int) -> [Reading] {
    series.first { $0.signal == result.samples[index].signal }!.values
  }
  let brake = field(0)
  precondition(brake.map(\.value) == [0, 1, 1, 0, 0, 1, 1])
  precondition(field(6).map(\.value) == [0, 0, 0, 1, 1, 1, 0])
  precondition(field(1).map(\.value) == [0, 0, 1, 0, 0, 0, 0] && StateHistory(field(1)) == nil)
  precondition(StateHistory(brake)!.observations.map(\.time) == [0.35, 0.65, 1.25, 1.85])
  let s = Session(loadLibrary: false)
  s.sdd = db
  s.adopt(result, rawMode: false, synthetic: true, sourceText: log)
  precondition(s.useSddMonitor && s.diagnosticReport.contains("SDD states · 3 changes"))
  precondition(s.diagnosticReport.contains("0.650000 s · 1 · Active"))
  print("TDV8 switch replay, report and timestamps checked")
}

// The synthetic peer supplies a real pending relay request. No USB device is opened.
private final class BoardPreviewCheck: BoardCheckProtocol {
  let problem: String
  init(_ problem: String = "") { self.problem = problem }
  func issue() -> String { problem }
  func warning() -> String {
    if !problem.isEmpty { return "" }
    return """
      18E1:0104 · USB revision 0110
      USB serial · request board information once.

      Disconnect the vehicle end and close other diagnostic tools. No vehicle channel will be opened.

      Share the transport, USB revision, result, board type, status, firmware and bootloader versions with this client. It may send them to a provider. No serial number, port path or vehicle log. Approval expires in one minute.
      """
  }
  func run(confirmed: Bool) -> BoardReport { fatalError("A preview must never run a board command") }
}

@MainActor func testBoardReview(_ s: Session, id: UInt64) throws {
  let page = s.page
  defer { s.page = page }
  s.page = .assistant
  func preview(_ label: String, _ width: Int) throws {
    let host = NSHostingView(rootView: Desk(s: s, initialClient: .persist, initialUSB: true)
      .frame(width: CGFloat(width), height: 740).environment(\.colorScheme, .dark))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: width, height: 740),
      styleMask: [.borderless], backing: .buffered, defer: false)
    window.appearance = NSAppearance(named: .darkAqua)
    window.contentView = host
    defer { window.contentView = nil }
    window.display()
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.18))
    host.layoutSubtreeIfNeeded()
    let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds)!
    host.cacheDisplay(in: host.bounds, to: rep)
    precondition(Int(host.bounds.width) == width && Int(host.bounds.height) == 740)
    try rep.representation(using: .png, properties: [:])!.write(
      to: URL(fileURLWithPath: "out/board-\(label)-\(width).png"))
  }
  if s.request?.listen29 == true {
    let label = s.unsavedLog == nil ? "listen" : "listen-unsaved"
    for w in [960, 1380] { try preview(label, w) }
    return
  }
  s.finishBoardReview(id, serial: true, check: nil)
  guard case .blocked(let reason) = s.boardReview, !reason.isEmpty else { fatalError("Missing reason") }
  s.finishBoardReview(id, serial: true, check: BoardPreviewCheck("Cannot inspect this USB adapter."))
  guard case .blocked(let issue) = s.boardReview, issue == "Cannot inspect this USB adapter."
  else { fatalError("Lost USB failure") }
  for w in [960, 1380] { try preview("blocked", w) }
  s.finishBoardReview(id, serial: true, check: BoardPreviewCheck())
  guard case .confirm(let first) = s.boardReview, first.code == s.request?.code,
    first.serial, first.id == id else { fatalError("Missing confirmation") }
  for w in [960, 1380] { try preview("confirm", w) }
  s.cancelBoardReview()
  s.readAndShareBoard(first)
  guard case .idle = s.boardReview, !s.busy else { fatalError("Cancel failed") }
  s.finishBoardReview(id, serial: true, check: BoardPreviewCheck())
  s.expireBoardReview(first)
  guard case .confirm(let second) = s.boardReview else { fatalError("Stale timer expired a new check") }
  s.expireBoardReview(second)
  s.readAndShareBoard(second)
  guard case .blocked = s.boardReview, !s.busy else { fatalError("Expired review accepted") }
  s.finishBoardReview(id, serial: true, check: BoardPreviewCheck())
  guard case .confirm(let third) = s.boardReview else { fatalError("Retry failed") }
  s.transportSerial = false
  s.readAndShareBoard(third)
  guard case .idle = s.boardReview, !s.busy else { fatalError("Transport change kept approval") }
  s.transportSerial = true
}
