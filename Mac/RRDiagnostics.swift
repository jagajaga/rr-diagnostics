import SwiftUI

@main enum Launch {
  @MainActor static func main() throws {
    guard CommandLine.arguments.contains("--verify-package") else {
      RRDiagnostics.main()
      return
    }
    // A build account without an Aqua login cannot present a foreground window.
    _ = NSApplication.shared
    let session = Session(loadLibrary: false)
    guard Bundle.main.url(forResource: "sample", withExtension: "log") == nil,
      Bundle.main.url(forResource: "RRDiagnostics", withExtension: "icns") != nil,
      session.capture == nil, session.page == .systems
    else { exit(1) }
    if let path = ProcessInfo.processInfo.environment["RR_SDD_TEST_INDEX"] {
      let db = Sdd.open(path: path)
      guard db.hasMeasurements() else { exit(1) }
      let test = analyze(log: "(0.1) can0 701#056205040064\n(0.2) can0 701#0562050400C8")
      let fields = db.observedMeasurements(
        year: 2008, engine: "3.6 TDV8", source: "can0 701", raw: false, packets: test.packets)
      guard let m = fields.first(where: { $0.group == "MY07" && $0.module == "PCM" }),
        db.measurementSeries(
          year: 2008, engine: "3.6 TDV8", key: m.key, source: "can0 701", raw: false,
          packets: test.packets
        ).map({ $0.value }) == [36, 72]
      else { exit(1) }
      session.sdd = db
      session.adopt(test, rawMode: false, synthetic: true)
      session.libraryTab = .measurements
      session.measureRecorded = true
      session.specificFields = true
      session.page = .library
      print("SDD · packaged synthetic TDV8 conversion verified")
    }
    if let folder = ProcessInfo.processInfo.environment["RR_DS2_FIXTURES"] {
      let url = URL(fileURLWithPath: folder).appendingPathComponent("car-koeo-scan.jsonl")
      let trace = analyze(log: try String(contentsOf: url, encoding: .utf8))
      guard trace.responders == ["DS2 00", "DS2 12", "DS2 44"], trace.skipped == 12,
        trace.faults.isEmpty
      else { exit(1) }
      session.adopt(trace, rawMode: false, url: url)
      session.page = .reader
      print("DS2 · packaged external reference scan verified")
    }
    if let db = session.sdd, db.hasGuidance() {
      session.page = .library
      session.libraryTab = .pinpoints
      session.query = "P132B-22"
      let rows = db.pinpoints(year: 2008, engine: "3.6 TDV8", query: session.query)
      guard rows.count == 2, rows[0].linked, rows[0].procedure == rows[1].procedure,
        rows[0].symptom != rows[1].symptom
      else { exit(1) }
      print("SDD · packaged pinpoint references verified")
    }
    if let db = session.sdd, db.hasServices() {
      session.page = .library
      session.libraryTab = .services
      let refs = db.services(year: 2008, engine: "3.6 TDV8", query: "")
      let evidence = db.serviceEvidence(year: 2008, engine: "3.6 TDV8", query: "")
      guard refs.count == 55, refs.contains(where: { $0.procedureId == "66030" })
        && evidence.map(\.reference) == refs
        && evidence.allSatisfy({ row in
          row.branches.count == (db.hasServiceRules() ? Int(row.reference.candidateCount) : 0)
        })
      else { exit(1) }
      if db.hasServiceRules() {
        let petrol = db.serviceEvidence(year: 2008, engine: "4.2 V8 SC", query: "64310")
        guard let heater = evidence.first(where: { $0.reference.procedureId == "64310" }),
          heater.branches.contains(where: {
            !$0.checks.isEmpty && $0.conflicts.isEmpty && !$0.unresolved.isEmpty
          }),
          petrol.contains(where: { row in
            row.reference.procedureId == "64310" && row.branches.contains { !$0.conflicts.isEmpty }
          }),
          evidence.contains(where: { $0.branches.contains { !$0.links.isEmpty } })
        else { exit(1) }
        print("SDD · packaged service rules, engine conflicts and links verified")
      }
      print("SDD · packaged service references verified")
    }
    if let query = ServiceReferences.previewQuery {
      guard let db = session.sdd, db.hasServices(),
        !db.serviceEvidence(year: session.profile.year, engine: session.profile.engine, query: query).isEmpty
      else { exit(1) }
      session.discardCapture()
      session.page = .library
      session.libraryTab = .services
    }
    if let path = ProcessInfo.processInfo.environment["RR_SURVEY_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let scan = analyze(log: log)
      guard scan.udsSources.count == 4,
        scan.udsSources.contains(where: { $0.moduleCandidate == "RLM" && $0.lastRecordCount == 0 }),
        surveyRoutes(year: 2008).count == 20,
        surveyCapture(
          year: 2008, engine: "3.6 TDV8", serial: true, confirmed: false, control: SurveyControl()
        ).log.isEmpty
      else { exit(1) }
      session.adopt(scan, rawMode: false, log: log, synthetic: true)
      session.page = .reader
      print("UDS · packaged two-bus example verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_READINESS29_FIXTURE"] {
      let log = try Session.captureText(URL(fileURLWithPath: path))
      let a = inspectLog(log: log, raw: false)
      session.adopt(a, rawMode: false, url: URL(fileURLWithPath: path), synthetic: true, sourceText: log)
      let report = session.diagnosticReport
      guard readiness29Log(log: log), a.isReadinessRead, a.readiness.count == 2,
        a.vins.isEmpty, a.faults.isEmpty, !session.canShare, !session.adapterActive,
        report.contains("hs0 18DAF110 · Compression layout · MIL on · DTC count 2"),
        report.contains("hs0 18DAF118 · Spark layout · MIL off · DTC count 0"),
        report.contains("Since clear · 4 warm-ups · 123 km · 240 min"),
        report.contains("This drive cycle · Boost pressure")
      else { exit(1) }
      session.page = .reader
      print("29-bit OBD · packaged readiness report verified with synthetic data")
    }
    if let path = ProcessInfo.processInfo.environment["RR_VIN29_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = analyze(log: log)
      let before = session.profile
      session.adopt(analysis, rawMode: false, url: URL(fileURLWithPath: path), synthetic: true, sourceText: log)
      guard analysis.scanOutcome?.operation == "vin29", vin29Log(log: log),
        analysis.vins == ["SALLMAM738A123456"], analysis.vinSearch?.source == "hs0 18DAF110",
        analysis.vinSearch?.profile?.year == 2008, analysis.packets.count == 6,
        session.profile == before, session.vin.isEmpty, !session.canShare,
        session.diagnosticReport.contains("29-bit OBD VIN · Mode 09")
      else { exit(1) }
      session.page = .reader
      print("29-bit OBD · packaged VIN evidence verified without changing the selected profile")
    }
    if let path = ProcessInfo.processInfo.environment["RR_SCALE29_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = analyze(log: log)
      session.adopt(analysis, rawMode: false, url: URL(fileURLWithPath: path), synthetic: true, sourceText: log)
      let report = session.diagnosticReport
      guard session.mode01Read == .obd29, session.completeMode01Read,
        session.obdRecordingReview?.action == .telemetry29, !session.canShare,
        analysis.packets.count == 12, analysis.samples.count == 2,
        abs(analysis.samples[0].value - 127.0 * 770 / 255) < 0.000001,
        abs(analysis.samples[1].value - 58000.0 * 1000 / 65535) < 0.000001,
        report.contains("hs0 18DAF110   MAP kPa (PID 4F)"),
        report.contains("hs0 18DAF110   MAF g/s (PID 50)")
      else { exit(1) }
      session.page = .signals
      print("29-bit OBD · packaged MAP and MAF scale review verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_TELEMETRY29_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = analyze(log: log)
      let lines = SignalSeries.group(analysis.samples)
      guard analysis.scanOutcome?.operation == "telemetry29", telemetry29Log(log: log),
        analysis.packets.count == 38, analysis.samples.count == 36, lines.count == 2,
        lines.allSatisfy({ $0.values.count == 18 && $0.source == "hs0 18DAF110" }),
        lines.first(where: { $0.signal == "RPM" })?.values.last?.value == 1970,
        ReadingWindow(analysis.samples) != nil
      else { exit(1) }
      session.adopt(analysis, rawMode: false, url: URL(fileURLWithPath: path), synthetic: true, sourceText: log)
      guard session.obdRecordingReview?.action == .telemetry29,
        session.diagnosticReport.contains("36 readings · Support masks rechecked"), !session.canShare
      else { exit(1) }
      guard !session.unverifiedMode01Read else { exit(1) }
      if ProcessInfo.processInfo.environment["RR_TELEMETRY29_PARTIAL"] == "1" {
        let partial = log.split(separator: "\n").dropLast().joined(separator: "\n") + "\n"
        session.adopt(analyze(log: partial), rawMode: false, synthetic: true, sourceText: partial)
        guard session.unverifiedMode01Read, !session.canShare,
          session.diagnosticReport.contains("incomplete or unverified")
        else { exit(1) }
      }
      session.page = .signals
      print("29-bit OBD · packaged time series and report verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_SCALE11_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let partial = ProcessInfo.processInfo.environment["RR_SCALE11_PARTIAL"] == "1"
      let text = partial ? log.split(separator: "\n").dropLast().joined(separator: "\n") + "\n" : log
      let a = analyze(log: text)
      session.adopt(a, rawMode: false, synthetic: true, sourceText: text)
      guard !session.canShare, session.unverifiedMode01Read == partial,
        telemetryLog(log: text) == !partial, !telemetry29Log(log: text)
      else { exit(1) }
      if partial {
        guard a.samples.isEmpty, a.telemetrySources.isEmpty else { exit(1) }
      } else {
        guard a.samples.count == 54, a.telemetrySources.count == 2,
          abs(a.samples[0].value - 127.0 * 770 / 255) < 0.000001, a.samples[1].value == 127,
          abs(a.samples[2].value - 58000.0 * 1000 / 65535) < 0.000001, a.samples[3].value == 580,
          session.diagnosticReport.contains("MAP scale 4F · 0102034D · rechecked"),
          session.diagnosticReport.contains("MAF scale 50 · 64000000 · rechecked"),
          session.diagnosticReport.contains("27 requested · 27 answered · 0 missing")
        else { exit(1) }
      }
      session.page = .signals
      print("11-bit OBD · scale and replay checks passed")
    }
    if let path = ProcessInfo.processInfo.environment["RR_TELEMETRY_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = analyze(log: log)
      let lines = SignalSeries.group(analysis.samples)
      if analysis.scanOutcome?.operation == "monitor" {
        guard lines.count == 2, analysis.samples.count == 36,
          analysis.telemetrySources.count == 1, analysis.telemetrySources.first?.answered == 36
        else { exit(1) }
      } else {
        guard lines.count == 1, lines[0].signal == "RPM",
          lines[0].values.map(\.value) == [800, 832, 936]
        else { exit(1) }
      }
      session.adopt(analysis, rawMode: false, url: URL(fileURLWithPath: path), synthetic: true)
      if analysis.scanOutcome?.operation == "monitor",
        !session.diagnosticReport.contains("36 requested · 36 answered · 0 missing") { exit(1) }
      session.page = .signals
      print("Telemetry · packaged RPM channel verified")
    }
    if let file = ProcessInfo.processInfo.environment["RR_CLIP_FIXTURE"] {
      let clip = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: clip, raw: true)
      guard a.markers.first?.changed == 1 && a.markers.first?.compared == 2 && a.faults.isEmpty
      else { exit(1) }
      session.adopt(
        a, rawMode: true, url: URL(fileURLWithPath: file), synthetic: true, sourceText: clip)
      session.page = .reader
    }
    if let file = ProcessInfo.processInfo.environment["RR_BODY_FIXTURE"] {
      let log = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: log, raw: false)
      session.adopt(a, rawMode: false, synthetic: true, sourceText: log)
      let report = session.diagnosticReport
      guard let memory = a.bodyMemory, memory.module == "BPM", memory.origin == "synthetic",
        memory.faults.map(\.code) == ["0x0117", "0x0030"],
        a.faults.isEmpty, session.serialReview(.body) == nil,
        memory.reportLines.allSatisfy({ report.contains($0) })
      else { exit(1) }
      session.page = .reader
      print("DS2 · synthetic body module evidence and report verified")
    }
    if let file = ProcessInfo.processInfo.environment["RR_HEATER_FIXTURE"] {
      let log = try String(contentsOfFile: file, encoding: .utf8)
      let a = analyze(log: log)
      guard a.heaterFaults.count == 2, a.faults.isEmpty else { exit(1) }
      session.adopt(a, rawMode: false, synthetic: true, sourceText: log)
      session.page = .reader
      print("Synthetic DS2 heater candidates verified")
    }
    if let file = ProcessInfo.processInfo.environment["RR_CALENDAR_FIXTURE"] {
      let clip = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: clip, raw: true)
      guard a.calendarCandidates.count == 1, a.faults.isEmpty else { exit(1) }
      session.adopt(a, rawMode: true, url: URL(fileURLWithPath: file), sourceText: clip)
      session.page = .reader
      print("Calendar candidate checked against recorded elapsed time")
    }
    if let file = ProcessInfo.processInfo.environment["RR_EXCHANGES_FIXTURE"] {
      let clip = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: clip, raw: true)
      session.adopt(
        a, rawMode: true, url: URL(fileURLWithPath: file), synthetic: true, sourceText: clip)
      guard a.exchangeCount == 3, a.exchanges.count == 3, let first = a.exchanges.first,
        first.readback == "Matched", first.marker == 1, first.calendarSource == "ms0 321",
        session.diagnosticReport.contains(first.evidence),
        session.diagnosticReport.contains(ObservedExchange.caution),
        a.faults.isEmpty, !session.canShare, !session.adapterActive
      else { exit(1) }
      session.page = .reader
      print("Recorded exchanges · synthetic paired CAN traffic verified")
    }
    if let file = ProcessInfo.processInfo.environment["RR_CLOCK_STEP_FIXTURE"] {
      let clip = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: clip, raw: true)
      session.adopt(
        a, rawMode: true, url: URL(fileURLWithPath: file), synthetic: true, sourceText: clip)
      guard a.calendarSteps.count == 1, let step = a.calendarSteps.first,
        step.shiftSeconds == 60, step.marker == 1, step.markerDelta == 0.5,
        a.faults.isEmpty, session.diagnosticReport.contains("+60 s"),
        session.diagnosticReport.contains("0.500 s after marker #1")
      else { exit(1) }
      session.page = .reader
      print("Calendar · synthetic jump and marker verified")
    }
    var previewReview: MeasurementReview?
    if let ids = ProcessInfo.processInfo.environment["RR_SDD_MONITOR"] {
      session.discardCapture()
      session.useSddMonitor = true
      session.page = .signals
      if !ids.isEmpty {
        let options = session.monitorOptions
        var module: String?
        for identifier in ids.components(separatedBy: ",") {
          guard let option = options.first(where: {
            $0.identifier == identifier && (module == nil || module == $0.module)
          }) else { exit(1) }
          module = option.module
          session.monitorKeys.append(option.key)
        }
        guard let first = session.monitorKey else { exit(1) }
        if ProcessInfo.processInfo.environment["RR_MONITOR_REQUEST"] == "1" {
          session.request = RelayRequest(
            id: 1, code: "D45C2107", survey: false, board: false, adapterCheck: false, listen29: false, vinSearch: false, inspection: false, address: false,
            media: false, freeze: false, calibration: false, obd29: false, readiness29: false, fault29: false, cal29: false, vin29: false, freeze29: false, ds2: "", moduleRead: "", telemetry: false, telemetry29: false, timeline: false,
            measurement: RelayMeasurement(year: 2008, engine: "3.6 TDV8", key: first,
              additionalKeys: Array(session.monitorKeys.dropFirst())),
            shared: false)
          session.page = .assistant
        }
        guard let review = session.measurementReview(requestID: session.request?.id),
          session.stillCurrent(review), review.keys == session.monitorKeys,
          review.options.allSatisfy({ review.warning.contains($0.identifier) }),
          review.db.recordMeasurements(
            year: review.year, engine: review.engine, keys: review.keys, serial: review.serial,
            confirmed: false, control: MonitorControl()
          ).log.isEmpty
        else { exit(1) }
        if ProcessInfo.processInfo.environment["RR_MONITOR_REVIEW"] == "1" {
          previewReview = review
        }
        print("SDD · packaged monitor selection and confirmation checked")
      }
    }
    if let path = ProcessInfo.processInfo.environment["RR_MONITOR_LOG"], let db = session.sdd {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let result = db.reopenMeasurement(log: log)
      let fixture = URL(fileURLWithPath: path).lastPathComponent
      if fixture == "switches.log" {
        guard result.samples.count == 49, result.samples.compactMap(\.state).count == 42,
          result.samples.first?.state == "Inactive", result.samples[7].state == "Active"
        else { exit(1) }
      } else if fixture == "unscaled.log" {
        guard result.samples.map(\.value) == [32767, 32768, 65535],
          result.samples.allSatisfy({ $0.signal.contains("D906 · raw count") && $0.source == "hs0 18DAF119" })
        else { exit(1) }
        session.useSddMonitor = true
      } else if result.scanOutcome?.monitorDids == [0x0504, 0x0505] {
        guard result.samples.count == 30, result.samples.first?.value == 36,
          result.samples.last?.time == 9.05 else { exit(1) }
        session.useSddMonitor = true
      } else {
        guard result.samples.count == 7, result.samples.first?.value == 36,
          result.samples.last?.value == 72 else { exit(1) }
      }
      session.adopt(result, rawMode: false, synthetic: true, sourceText: log)
      session.page = .signals
      print("SDD · packaged synthetic recording reopened")
    }
    let media = ProcessInfo.processInfo.environment["RR_MEDIA_REQUEST"] == "1"
    let mediaFixture = ProcessInfo.processInfo.environment["RR_MEDIA_FIXTURE"]
    if media || mediaFixture != nil || ProcessInfo.processInfo.environment["RR_OPERATION"] == "media" {
      let early = ProcessInfo.processInfo.environment["RR_MEDIA_EARLY"] == "1"
      let year: UInt16 = early ? 2008 : 2010
      guard let profile = session.options.first(where: { $0.year == year && $0.engine == "3.6 TDV8" }),
        AdapterAction.media.routes(year: year).count == (early ? 0 : 11)
      else { exit(1) }
      session.choose(profile)
    }
    if let path = mediaFixture {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let scan = inspectLog(log: log, raw: false)
      session.adopt(scan, rawMode: false, synthetic: true, sourceText: log)
      session.page = .systems
      guard scan.scanOutcome?.operation == "media", session.recordedRoutes.count == 11,
        session.sourceIndex.title("ms0 7AC") == "Audio amplifier",
        session.diagnosticReport.contains("Optical ring status unknown")
      else { exit(1) }
      print("Media scan · synthetic MS-CAN replies and report verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_ADDRESS_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let scan = inspectLog(log: log, raw: false)
      session.adopt(scan, rawMode: false, synthetic: true, sourceText: log)
      let report = session.diagnosticReport
      guard addressLog(log: log), scan.scanOutcome?.operation == "address",
        scan.addressResults.count == 20, scan.faults.count == 3,
        scan.addressResults.allSatisfy({ report.contains($0.evidence) }),
        let target = scan.addressResults.first(where: { $0.module == "TCM" }),
        target.noLocalVIN, target.records == 1, target.vinNrc == 0x31, target.vinLabel == "VIN refused · 31",
        session.sourceIndex.title(target.source) == target.source,
        !session.cleanUDSSource(target.source)
      else { exit(1) }
      session.page = .systems
      session.focusSystem = target.source
      session.showRouteCoverage = ProcessInfo.processInfo.environment["RR_ADDRESS_TABLE"] == "1"
      print("Address scan · synthetic VIN checks, fault coverage and report verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_INSPECTION_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let scan = inspectLog(log: log, raw: false)
      session.adopt(scan, rawMode: false, synthetic: true, sourceText: log)
      session.page = .systems
      let report = session.diagnosticReport
      guard scan.scanOutcome?.operation == "inspection", scan.udsSources.count == 4,
        scan.faults.count == 3, scan.freezeFrames.count == 2, scan.moduleParts.count == 15,
        scan.snapshotCoverage.filter({ $0.verified }).count == 2,
        scan.snapshotCoverage.contains(where: { !$0.verified && $0.source == "hs0 18DAF12B" }),
        scan.snapshotCoverage.allSatisfy({ report.contains($0.reason) && report.contains($0.source) }),
        scan.moduleParts.allSatisfy({ report.contains($0.hex) })
      else { exit(1) }
      print("Detailed scan · synthetic HS and MS results, missing index and module reports verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_ARCHIVE_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
      session.page = .systems
      guard analysis.snapshotCoverage.count == 1, let row = analysis.snapshotCoverage.first,
        row.verified, row.listed == 2, row.received == 2,
        analysis.freezeFrames.count == 2, analysis.faults.count == 1,
        session.diagnosticReport.contains(row.counts), session.diagnosticReport.contains(row.reason)
      else { exit(1) }
      print("UDS · packaged synthetic fault archive and rechecks verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_PARTS_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
      session.page = .systems
      guard analysis.moduleParts.count == 4, let part = analysis.moduleParts.first,
        part.identifier == "F111", part.value == "TEST-100-AA",
        session.sourceIndex.parts[part.source]?.count == 4,
        session.diagnosticReport.contains(part.hex),
        session.diagnosticReport.contains("TEST-400-AD"),
        analysis.samples.isEmpty, analysis.faults.isEmpty
      else { exit(1) }
      print("UDS · packaged synthetic module parts and report verified")
    }
    let cal29File = ProcessInfo.processInfo.environment["RR_CAL29_FIXTURE"]
    if let path = cal29File ?? ProcessInfo.processInfo.environment["RR_CALIBRATION_FIXTURE"] {
      let extended = cal29File != nil
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
      let report = session.diagnosticReport
      guard analysis.scanOutcome?.operation == (extended ? "cal29" : "calibration"),
        extended ? cal29Log(log: log) : calibrationLog(log: log),
        analysis.factoryCandidates == ["DEMO-ENGINE-A", "DEMO-ENGINE-B", "DEMO-GEARBOX"],
        report.contains(extended ? "Mode 09 · 29-bit" : "Mode 09 · 11-bit"),
        analysis.calibrations.count == 2, analysis.samples.isEmpty, analysis.faults.isEmpty,
        analysis.calibrations.allSatisfy({ row in
          row.calibrationPairs.count == (row.source == (extended ? "hs0 18DAF110" : "hs0 7E8") ? 2 : 1)
            && row.calibrationPairs.allSatisfy { report.contains($0.id) && report.contains($0.cvn) }
        }),
        report.contains(CalibrationSource.scope)
      else { exit(1) }
      session.page = .reader
      print("OBD · packaged synthetic calibration identifiers, verification numbers and report verified")
    }
    let freeze29File = ProcessInfo.processInfo.environment["RR_FREEZE29_FIXTURE"]
    if let path = freeze29File ?? ProcessInfo.processInfo.environment["RR_OBD_FREEZE_FIXTURE"] {
      let extended = freeze29File != nil
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
      guard analysis.scanOutcome?.operation == (extended ? "freeze29" : "freeze"),
        !extended || (freeze29Log(log: log) && !freezeLog(log: log)),
        analysis.obdFrames.count == 1,
        let frame = analysis.obdFrames.first, frame.source == (extended ? "hs0 18DAF110" : "hs0 7E8"), frame.number == 0,
        frame.linkedCode == "P0234", frame.readings.count == 6,
        analysis.samples.isEmpty, analysis.freezeFrames.isEmpty, analysis.faults.isEmpty,
        session.diagnosticReport.contains("Trigger code · P0234"),
        session.diagnosticReport.contains("Stored · RPM · 1800")
      else { exit(1) }
      session.page = .faults
      print("OBD · packaged synthetic freeze frame and report verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_EXTENDED_REVIEW_FIXTURE"] {
      let url = URL(fileURLWithPath: path)
      let log = try String(contentsOf: url, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, url: url, sourceText: log)
      session.page = .faults
      guard let fault = analysis.faults.first, fault.source == "hs0 18DAF110",
        let read = session.reviewRead(.extended(fault)), session.stillCurrent(read),
        read.details.contains("19 06 13 2B 22 FF"),
        session.reviewRead(.snapshot(fault))?.details.contains("19 03") == true
      else { exit(1) }
      print("UDS · packaged fault selection and separate review paths verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_EXTENDED_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
      guard analysis.scanOutcome?.operation == "extended", analysis.extendedRecords.count == 1,
        let record = analysis.extendedRecords.first, record.matched, record.occurrences == 2,
        record.testNow == -128, record.source == "hs0 18DAF110", record.code == "P132B-22",
        let fault = analysis.faults.first, fault.source == record.source, fault.code == record.code,
        session.diagnosticReport.contains("Candidate values"),
        session.diagnosticReport.contains("Occurrences · 2"), session.diagnosticReport.contains(record.raw)
      else { exit(1) }
      session.page = .faults
      print("UDS · packaged synthetic extended record, candidate counters and report verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_SNAPSHOT_FIXTURE"] {
      let log = try String(contentsOfFile: path, encoding: .utf8)
      let analysis = inspectLog(log: log, raw: false)
      session.adopt(analysis, rawMode: false, synthetic: true, sourceText: log)
      guard analysis.freezeFrames.count == 1, let frame = analysis.freezeFrames.first,
        frame.record == 1, frame.count == 2, frame.code == "P132B-22",
        session.diagnosticReport.contains(frame.hex), analysis.samples.isEmpty
      else { exit(1) }
      if session.sdd?.hasMeasurements() == true {
        guard session.storedReadings(frame).map(\.value) == [36, 72] else { exit(1) }
      }
      session.page = .faults
      print("UDS · packaged synthetic fault snapshot and raw report verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_CCF_FIXTURE"] {
      let report = readConfiguration(path: path)
      guard report.error.isEmpty, !report.settings.isEmpty else { exit(1) }
      session.configuration = ConfigurationReview(report: report, synthetic: true, url: URL(fileURLWithPath: path))
      session.page = .configuration
      print("SDD · packaged synthetic configuration summary opened")
    }
    if ProcessInfo.processInfo.environment["RR_CCF_PAIR"] == "1" {
      let first = URL(fileURLWithPath: "tests/fixtures/ccf.xml")
      let second = URL(fileURLWithPath: "tests/fixtures/ccf-after.xml")
      let report = readConfiguration(path: first.path)
      let pair = try ConfigurationPair.load(first: first, digest: report.fingerprint, second: second)
      guard pair.comparison.sourceType == "module", pair.comparison.sessionRelation == "unknown",
        pair.comparison.unchanged == 1, pair.comparison.changes.count == 2,
        pair.comparison.changes.allSatisfy({ $0.status == "changed" }) else { exit(1) }
      session.configuration = ConfigurationReview(report: report, synthetic: true, url: first, pair: pair)
      session.page = .configuration
      print("SDD · packaged synthetic before and after comparison verified")
    }
    if let path = ProcessInfo.processInfo.environment["RR_BROADCAST_FIXTURE"] {
      let log = try Session.captureText(URL(fileURLWithPath: path))
      let a = inspectLog(log: log, raw: true)
      session.adopt(a, rawMode: true, synthetic: true, sourceText: log)
      guard session.configurationSource == .recording, a.configurationBroadcasts.count == 2,
        a.configurationBroadcasts.contains(where: { $0.repeated == 28 && $0.year == 2010 }),
        a.configurationBroadcasts.contains(where: { $0.conflicts == [2] }),
        session.diagnosticReport.contains(ConfigurationBroadcast.caution), a.vins.isEmpty
      else { exit(1) }
      if let other = ProcessInfo.processInfo.environment["RR_BROADCAST_COMPARE"] {
        let second = try Session.captureText(URL(fileURLWithPath: other))
        let result = compareBroadcasts(first: log, second: second)
        guard result.error.isEmpty, !result.blocks.isEmpty else { exit(1) }
        session.broadcastReview = BroadcastReview(result: result)
      }
      session.page = .configuration
      print("Configuration · packaged synthetic broadcast evidence verified")
    }
    var workshopPreview: WorkshopSelection?
    if ProcessInfo.processInfo.environment["RR_WORKSHOP_VIEW"] == "general" {
      guard let db = session.sdd, db.hasGeneralWorkshop(),
        let petrol = session.options.first(where: { $0.year == 2008 && $0.engine == "4.2 V8 SC" })
      else { exit(1) }
      session.discardCapture()
      session.profile = petrol
      session.page = .library
      session.libraryTab = .workshop
      session.workshopQuery = "P0154-00"
      guard let row = db.searchWorkshop(year: petrol.year, engine: petrol.engine,
        query: session.workshopQuery, loggerOnly: false).first(where: { $0.module == "PCM" }),
        let match = session.workshopSelection(row),
        match.screens.first?.link == "general fault type", match.screens.first?.screenId == "23528"
      else { exit(1) }
      workshopPreview = match
      print("SDD · packaged general fault-type page and engine selection verified")
    } else if let view = ProcessInfo.processInfo.environment["RR_WORKSHOP_VIEW"] {
      guard let db = session.sdd, db.hasWorkshop() else { exit(1) }
      session.query = "P132B-22"
      session.libraryTab = .faults
      let hits = db.search(year: session.profile.year, engine: session.profile.engine, query: session.query)
      guard let d = hits.first(where: { $0.code == session.query && $0.module == "PCM" }),
        session.workshopSelection(d)?.logger == true
      else { exit(1) }
      if view == "index" || view == "search" {
        session.discardCapture()
        if view == "search" {
          session.workshopQuery = "turbocharger actuator"
          session.loggerOnly = true
          session.libraryTab = .workshop
          let found = db.searchWorkshop(year: session.profile.year, engine: session.profile.engine,
            query: session.workshopQuery, loggerOnly: true)
          guard found.contains(d) else { exit(1) }
        }
        session.page = .library
      } else {
        guard session.example, let fault = session.capture?.faults.first,
          let match = session.workshopSelection(d, fault: fault),
          match.screens.contains(where: { $0.screenId == "34773" }) else { exit(1) }
        session.page = .faults
        if view == "1" { workshopPreview = match }
      }
      print("SDD · packaged workshop reference verified")
    }
    if let file = ProcessInfo.processInfo.environment["RR_IBUS_CLOCK_FIXTURE"] {
      let log = try String(contentsOfFile: file, encoding: .utf8)
      let a = analyze(log: log)
      session.adopt(a, rawMode: false, synthetic: true, sourceText: log)
      guard let input = a.clockInputs.first, a.clockInputCount == 1, input.packet == 2,
        input.entry == "01:26", input.timing.contains("Between pin 8 packets 2 and 4"),
        session.diagnosticReport.contains("Before 17:49 · After 01:26"),
        session.diagnosticReport.contains(ClockInput.caution), !session.canShare
      else { exit(1) }
      session.page = .reader
      print("I-bus · synthetic time input, display comparison and report verified")
    }
    if let file = ProcessInfo.processInfo.environment["RR_FAULT29_FIXTURE"] {
      let log = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: log, raw: false)
      session.adopt(a, rawMode: false, synthetic: true, sourceText: log)
      guard a.faults.count == 5, session.fault29Coverage?.contains("Permanent unavailable") == true,
        session.diagnosticReport.contains("Stored 3"), !session.canShare else { exit(1) }
      session.page = .faults
      print("Emissions · synthetic 29-bit fault coverage and report verified")
    }
    if let screen = ProcessInfo.processInfo.environment["RR_SCREEN"],
      let page = Page(rawValue: screen)
    {
      session.page = page
    }
    if ProcessInfo.processInfo.environment["RR_MCP_VIEW"] == "1" { session.page = .assistant }
    var requestHome: URL?
    defer {
      if let requestHome {
        session.allowRequests(false)
        try? FileManager.default.removeItem(at: requestHome)
      }
    }
    let moduleRead = ProcessInfo.processInfo.environment["RR_MODULE_REQUEST"] ?? ""
    let ds2 = ProcessInfo.processInfo.environment["RR_DS2_REQUEST"] ?? ""
    let freeze29 = ProcessInfo.processInfo.environment["RR_FREEZE29_REQUEST"] == "1"
    let vin29 = ProcessInfo.processInfo.environment["RR_VIN29_REQUEST"] == "1"
    let cal29 = ProcessInfo.processInfo.environment["RR_CAL29_REQUEST"] == "1"
    let fault29 = ProcessInfo.processInfo.environment["RR_FAULT29_REQUEST"] == "1"
    let readiness29 = ProcessInfo.processInfo.environment["RR_READINESS29_REQUEST"] == "1"
    let obd29 = ProcessInfo.processInfo.environment["RR_OBD29_REQUEST"] == "1"
    let calibration = ProcessInfo.processInfo.environment["RR_CALIBRATION_REQUEST"] == "1"
    let freeze = ProcessInfo.processInfo.environment["RR_FREEZE_REQUEST"] == "1"
    let telemetry = ProcessInfo.processInfo.environment["RR_TELEMETRY_REQUEST"] == "1"
    let telemetry29 = ProcessInfo.processInfo.environment["RR_TELEMETRY29_REQUEST"] == "1"
    let search = ProcessInfo.processInfo.environment["RR_IDENTIFY_REQUEST"] == "1"
    let address = ProcessInfo.processInfo.environment["RR_ADDRESS_REQUEST"] == "1"
    let inspection = ProcessInfo.processInfo.environment["RR_INSPECTION_REQUEST"] == "1"
    let timelineIdle = ProcessInfo.processInfo.environment["RR_TIMELINE_IDLE"] == "1"
    let reviewTimeline = ProcessInfo.processInfo.environment["RR_TIMELINE_REVIEW"] == "1"
    let timeline = reviewTimeline || ProcessInfo.processInfo.environment["RR_TIMELINE_REQUEST"] == "1"
    if !moduleRead.isEmpty || !ds2.isEmpty || ProcessInfo.processInfo.environment["RR_BOARD_REQUEST"] == "1" || search || inspection || address || media || freeze || calibration || obd29 || readiness29 || fault29 || cal29 || vin29 || freeze29 || telemetry || telemetry29 || timeline || timelineIdle {
      let home = URL(fileURLWithPath: "/tmp/rr-" + UUID().uuidString)
      try FileManager.default.createDirectory(
        at: home, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
      requestHome = home
      session.allowRequests(true, home: home)
      guard session.listening else { exit(1) }
      session.page = .assistant
      session.request = RelayRequest(
        id: 1, code: "D45C2107", survey: false, board: moduleRead.isEmpty && ds2.isEmpty && !search && !inspection && !address && !media && !freeze && !calibration && !obd29 && !readiness29 && !fault29 && !cal29 && !vin29 && !freeze29 && !telemetry && !telemetry29 && !timeline, adapterCheck: ProcessInfo.processInfo.environment["RR_ADAPTER_SETUP"] == "1",
        listen29: ProcessInfo.processInfo.environment["RR_LISTEN_29"] == "1", vinSearch: search,
        inspection: inspection, address: address, media: media, freeze: freeze, calibration: calibration, obd29: obd29, readiness29: readiness29, fault29: fault29, cal29: cal29, vin29: vin29, freeze29: freeze29, ds2: ds2, moduleRead: moduleRead, telemetry: telemetry, telemetry29: telemetry29, timeline: timeline, measurement: nil, shared: false)
      if !moduleRead.isEmpty {
        guard let file = ProcessInfo.processInfo.environment["RR_MODULE_REFERENCE"] else { exit(1) }
        let path = URL(fileURLWithPath: file)
        let log = try Session.captureText(path)
        session.adopt(inspectLog(log: log, raw: false), rawMode: false, url: path, sourceText: log)
        guard session.requestedRead(1) == nil else { exit(1) }
        session.focusSystem = session.moduleSources.first
        guard let review = session.requestedRead(1), session.stillCurrent(review),
              review.warning.contains(moduleRead == "parts" ? "F111" : "19 03")
        else { exit(1) }
      }
      if !ds2.isEmpty {
        guard let action = session.request?.scanAction, action.usesDS2,
          ConnectionApproval.ds2(in: session) == nil else { exit(1) }
        if let file = ProcessInfo.processInfo.environment["RR_DS2_REFERENCE"] {
          let path = URL(fileURLWithPath: file)
          let log = try Session.captureText(path)
          session.adopt(inspectLog(log: log, raw: false), rawMode: false, url: path, sourceText: log)
          guard let review = ConnectionApproval.ds2(in: session), review.scan == action,
            review.currentScan(in: session, serial: false) == action,
            review.detail.contains("Expected ID reply"), review.detail.contains("Permitted reads")
          else { exit(1) }
        }
      }
      if timelineIdle { session.request = nil }
      if timeline {
        session.timelineSeconds = 180
        if reviewTimeline {
          let start = TimelineStart(
            id: 1, code: "D45C2107", revision: session.captureRevision, seconds: 180, serial: false)
          session.timelineShare = TimelineShare(
            start: start,
            info: TimelineInfo(hs: 183245, ms: 59461, marks: 5, elapsedMs: 180041, clips: 3, status: "elapsed"),
            folder: home)
        }
      }
      guard !session.canShare, !session.adapterActive, !session.busy else { exit(1) }
      if address, session.request?.scanAction != .address { exit(1) }
      if freeze29, session.request?.scanAction != .freeze29 { exit(1) }
      if vin29, session.request?.scanAction != .vin29 { exit(1) }
      if cal29, session.request?.scanAction != .cal29 { exit(1) }
      if fault29, session.request?.scanAction != .fault29 { exit(1) }
      if obd29, session.request?.scanAction != .obd29 { exit(1) }
      if readiness29, session.request?.scanAction != .readiness29 { exit(1) }
      if calibration, session.request?.scanAction != .calibration { exit(1) }
      if freeze, session.request?.scanAction != .freeze { exit(1) }
      if telemetry29, session.request?.scanAction != .telemetry29 { exit(1) }
      if telemetry, session.request?.scanAction != .monitor { exit(1) }
      print(!moduleRead.isEmpty ? "Pending single module read · " + moduleRead : !ds2.isEmpty ? "DS2 · pending " + ds2 + " request without a capture grant"
                   : timelineIdle ? "Dual CAN · local client prompt"
                   : telemetry29 ? "OBD · pending 29-bit recording without a capture grant"
                   : telemetry ? "OBD · pending telemetry request without a capture grant"
                   : freeze29 ? "OBD · pending 29-bit freeze frame request without a capture grant"
                   : vin29 ? "OBD · pending 29-bit VIN request without a capture grant"
                   : cal29 ? "Emissions · pending 29-bit calibration inventory without a capture grant"
                   : fault29 ? "Emissions · pending fault request without a capture grant"
                   : readiness29 ? "Emissions · pending readiness read without a capture grant"
                   : obd29 ? "Emissions · pending 29-bit request without a capture grant"
                   : calibration ? "OBD · pending calibration read without a capture grant"
                   : freeze ? "OBD · pending freeze frame request without a capture grant"
                   : timeline ? "Dual CAN · recording request without a capture grant"
                   : media ? "Media scan · pending review without a capture grant"
                   : address ? "Address scan · pending review without a capture grant"
                   : inspection ? "Detailed scan · pending review without a capture grant"
                   : search ? "VIN · pending identification without a capture grant"
                   : "USB · pending board review without a capture grant")
    }
    if let path = ProcessInfo.processInfo.environment["RR_USB_TRACE"] {
      var doc = try USBRecording(url: URL(fileURLWithPath: path), synthetic: true)
      guard doc.initial.ds2, doc.initial.reference == nil, !doc.canCheck else { exit(1) }
      doc.module = "BPM"
      doc.vin = "SALLMAM738A123456"
      doc.checkLabels()
      guard let approval = doc.approval, let log = doc.reference(for: approval),
        bodyReview(log: log, year: 2008, engine: "3.6 TDV8") == doc.result?.review,
        session.capture == nil, !session.canShare, !session.adapterActive else { exit(1) }
      session.page = .adapter
      session.usbRecording = doc
      print("USBPcap · synthetic DS2 recording reviewed separately from the active session")
    }
    if let path = ProcessInfo.processInfo.environment["RR_USB_CAN"] {
      let doc = try USBRecording(url: URL(fileURLWithPath: path), synthetic: true)
      guard doc.canExportFrames, !doc.initial.responses, !doc.initial.ds2,
        !doc.canCheck, doc.approval == nil, session.capture == nil,
        !session.canShare, !session.adapterActive else { exit(1) }
      session.page = .adapter
      session.usbRecording = doc
      print("USBPcap · synthetic CAN capture ready for local export")
    }
    var eventPreview: EventReviewForm?
    if let file = ProcessInfo.processInfo.environment["RR_EVENT_FIXTURE"] {
      let log = try String(contentsOfFile: file, encoding: .utf8)
      let a = inspectLog(log: log, raw: true)
      session.adopt(a, rawMode: true, synthetic: true, sourceText: log)
      session.page = .explore
      if ProcessInfo.processInfo.environment["RR_EVENT_OPEN"] == "1" {
        var form = EventReviewForm()
        form.clock = ProcessInfo.processInfo.environment["RR_EVENT_CLOCK"] == "1"
        let values = form.clock ? ["", "19:32", "21:44", "23:55", "19:32"] : ["", "ONE", "TWO", "SIX", "ONE"]
        form.rows = values.enumerated().map { EventReviewRow(seconds: String($0.offset + 1), value: $0.element) }
        form.result = form.compare(a)
        guard form.result?.total == 1 else { exit(1) }
        eventPreview = form
        print("Raw CAN · transient event found in synthetic recording")
      }
    }
    if let screen = ProcessInfo.processInfo.environment["RR_CONFIGURATION_VIEW"] {
      session.page = .configuration
      session.configurationSource = screen == "factory" ? .factory : .heights
      if screen == "paired" {
        session.heights = HeightSheet(measured: ["491","495","480","486"], indicated: ["-3","-1","-1","2"])
        guard session.heights.result(year: 2008)?.front.residualMm == 2,
          session.heights.result(year: 2008)?.rear.belowThreeMm == false,
          session.capture == nil, !session.canShare else { exit(1) }
        print("Suspension · offline synthetic height comparison")
      }
    }
    var archivePreview: RecordArchive?
    if let view = ProcessInfo.processInfo.environment["RR_ARCHIVE"] {
      session.page = .archives
      if view != "empty" {
        let xml = URL(fileURLWithPath: "tests/fixtures/ccf.xml")
        let log = try Session.captureText(URL(fileURLWithPath: "tests/fixtures/vin29.log"))
        session.configuration = ConfigurationReview(report: readConfiguration(path: xml.path), url: xml)
        session.adopt(analyze(log: log), rawMode: false,
          url: URL(fileURLWithPath: "Synthetic VIN recording.log"), sourceText: log)
        let selection = try ArchiveInput(session, summary: true, recording: true)
        let value = try selection.prepare()
        let password = UUID().uuidString
        let encoded = try value.seal(password: password, repeated: password)
        let opened = try RecordArchive.open(encoded, password: password)
        guard opened.summary == value.summary, opened.recording == value.recording,
          opened.review.vehicle == "SALLMAM738A••••••", !session.canShare else { exit(1) }
        if view == "verified" { archivePreview = opened }
      }
      print("Archive · synthetic package check passed")
    }
    if let view = ProcessInfo.processInfo.environment["RR_VERIFY_DASHBOARD"] {
      session.page = .reader
      if view == "progress" || view == "quiet" {
        session.surveyAction = .dashboard
        session.activeSurvey = SurveyControl()
        session.busy = true
        session.adapterActive = true
        session.surveyStep = 45
        session.displayMarks = view == "quiet" ? 0 : 2
        session.surveyActivity = (42...44).reversed().map {
          "Sample · \($0)/90 · 29-bit · 487 frames · 19 IDs · 0 excluded"
        }
      } else {
        let log = try Session.captureText(URL(fileURLWithPath: view))
        let analysis = inspectLog(log: log, raw: true)
        guard let evidence = analysis.dashboardEvidence, evidence.frames == analysis.packets.count,
          !analysis.truncated, analysis.faults.isEmpty else { exit(1) }
        session.adopt(analysis, rawMode: true, url: URL(fileURLWithPath: view), synthetic: true, sourceText: log)
        guard session.diagnosticReport.contains("Dashboard ·") else { exit(1) }
      }
    }
    if let view = ProcessInfo.processInfo.environment["RR_VERIFY_AUTOMATIC"] {
      session.car = CarConnection(enabled: true)
      if view == "power" { session.car.phase = .power }
      if view == "scan" {
        session.car.phase = .reading
        session.car.volts = 12420
        session.automaticWatch = SurveyControl()
        session.activeSurvey = SurveyControl()
        session.busy = true
        session.adapterActive = true
        session.surveyStep = 12
        session.surveyActivity = ["Sample · Checking address", "Sample · VIN matched", "Sample · No reply"]
      }
    }
    if ProcessInfo.processInfo.environment["RR_VERIFY_PROTOCOL"] == "1" {
      session.page = .adapter
      session.choose(session.options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!)
    }
    if ProcessInfo.processInfo.environment["RR_VERIFY_PROGRESS"] == "1" {
      session.page = .adapter
      session.activeSurvey = SurveyControl()
      session.surveyStep = 12
      session.surveyActivity = [
        "IPC · HS 18DA60F1 · VIN matched · Reading faults · 19 02 AF",
        "OCS · HS 18DA5AF1 · VIN · No reply",
        "RCM · HS 18DA58F1 · VIN · Refused (31)"
      ]
      session.busy = true
      session.adapterActive = true
    }
    for width in [960, 1380] {
      let host = NSHostingView(
        rootView: ZStack {
          Desk(
            s: session,
            action: AdapterAction(rawValue: ProcessInfo.processInfo.environment["RR_OPERATION"] ?? "")
              ?? .bench,
            initialClient: ProcessInfo.processInfo.environment["RR_CODEX_VIEW"] == "1" ? .codex : .persist,
            initialUSB: true, archivePreview: archivePreview)
          if let eventPreview {
            Color.black.opacity(0.45)
            EventReviewSheet(s: session, form: eventPreview).clipShape(RoundedRectangle(cornerRadius: 12))
          }
          if let workshopPreview {
            Color.black.opacity(0.45)
            WorkshopSheet(s: session, selection: workshopPreview).clipShape(RoundedRectangle(cornerRadius: 12))
          }
          if let previewReview {
            Color.black.opacity(0.45)
            MeasurementConfirmation(s: session, review: previewReview).clipShape(RoundedRectangle(cornerRadius: 12))
          }
        }.frame(width: CGFloat(width), height: 720))
      let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: width, height: 720), styleMask: [.borderless],
        backing: .buffered, defer: false)
      window.appearance = NSAppearance(named: .darkAqua)
      window.contentView = host
      window.display()
      RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.2))
      host.layoutSubtreeIfNeeded()
      guard let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds),
        Int(host.bounds.width) == width
      else { exit(1) }
      host.cacheDisplay(in: host.bounds, to: bitmap)
      if let destination = ProcessInfo.processInfo.environment["RR_DIAGNOSTICS_SCREENSHOTS"] {
        try bitmap.representation(using: .png, properties: [:])?.write(
          to: URL(fileURLWithPath: destination).appendingPathComponent("RRDiagnostics-\(width).png")
        )
      }
    }
    print("RRDiagnostics · offscreen windows and package verified")
  }
}

struct RRDiagnostics: App {
  @NSApplicationDelegateAdaptor(CarQuit.self) private var quit
  private let session: Session
  private let updates: ReleaseUpdates

  init() {
    let model = Session()
    model.setupPersonalMode()
    model.restoreRequestAccess()
    model.page = .systems
    CarQuit.session = model
    session = model
    updates = ReleaseUpdates(session: model)
  }

  var body: some Scene {
    Window("RR Diagnostics  /  L322", id: "desk") {
      Desk(s: session).onDisappear {
        if session.automaticWatch != nil { session.stopSurvey() }
      }.onReceive(Timer.publish(every: 0.5, on: .main, in: .common).autoconnect()) {
        _ in
        session.tick()
        if NSApp.isActive && NSApp.keyWindow?.isVisible == true { session.pollCar() }
        updates.resumeIfReady()
      }
    }.defaultSize(width: 1120, height: 740)
      .commands { UpdateCommands(updates: updates, session: session) }
  }
}
