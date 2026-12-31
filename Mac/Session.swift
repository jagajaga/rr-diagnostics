import SwiftUI
import Darwin
import ServiceManagement
import UniformTypeIdentifiers

enum CanRoute: String, CaseIterable {
  case hs29, ms29, hs11, ms11
  var medium: Bool { self == .ms29 || self == .ms11 }
  var width: Int { self == .ms29 || self == .hs29 ? 29 : 11 }
  var label: String { (medium ? "MS" : "HS") + " · \(width)-bit" }
  var wiring: String { medium ? "125 kbit/s · pins 3 and 11" : "500 kbit/s · pins 6 and 14" }
}

enum MonitorMode: String, CaseIterable {
  case obd11 = "OBD 11-bit"
  case obd29 = "OBD 29-bit"
  case sdd = "SDD"

  var action: AdapterAction? {
    switch self {
    case .obd11: return .monitor
    case .obd29: return .telemetry29
    case .sdd: return nil
    }
  }
}

enum AdapterAction: String, CaseIterable {
  case bench, board, startup, pin8, hsWatch, dashboard, protocolCheck, hsIds, listen, timeline, identify, vin29, uds, survey, address, inspection, media, obd, obd29, readiness29, fault29, cal29, freeze29, scan, freeze, calibration, monitor, telemetry29, parking, heater, body
  var label: String {
    switch self {
    case .dashboard: return "Record dashboard"
    case .hsWatch: return "Watch HS traffic"
    case .protocolCheck: return "Check OBD protocol"
    case .hsIds: return "Read HS software IDs"
    case .pin8: return "Check pin 8 setup"
    case .body: return "Read body faults (DS2)"
    case .heater: return "Read heater faults (DS2)"
    case .parking: return "Read parking aid (DS2)"
    case .bench: return "USB self-check"
    case .board: return "Read board identity"
    case .startup: return "Check firmware startup"
    case .timeline: return "Record both CAN buses"
    case .listen: return "Record CAN traffic"
    case .uds: return "Discover UDS responders"
    case .identify: return "Identify vehicle by VIN"
    case .vin29: return "Read 29-bit OBD VIN"
    case .survey: return "Scan both CAN buses"
    case .address: return "Scan faults by address"
    case .inspection: return "Detailed two-bus scan"
    case .media: return "Scan media modules"
    case .obd: return "Read OBD identity"
    case .obd29: return "Read 29-bit emissions"
    case .readiness29: return "Read 29-bit OBD readiness"
    case .fault29: return "Read 29-bit OBD faults"
    case .freeze29: return "Read 29-bit freeze frame"
    case .cal29: return "Read 29-bit calibration IDs"
    case .scan: return "Scan OBD responses"
    case .freeze: return "Read OBD freeze frame"
    case .calibration: return "Read OBD calibration IDs"
    case .monitor: return "Record 11-bit OBD telemetry"
    case .telemetry29: return "Record 29-bit OBD telemetry"
    }
  }
  var scansModules: Bool { self == .survey || self == .address || self == .inspection || self == .media }
  func routes(year: UInt16) -> [CandidateRoute] {
    switch self {
    case .media: return mediaRoutes(year: year)
    case .address, .inspection, .survey: return surveyRoutes(year: year)
    default: return []
    }
  }
  var unsupportedYear: String {
    self == .media
      ? "Media scan requires a 2010–12 L322. Earlier gateway addresses are unverified."
      : "Two-bus scan available for 2007–12 only."
  }
  var recordsObd: Bool { self == .monitor || self == .telemetry29 }
  var identifiesVehicle: Bool { self == .identify || self == .vin29 }
  var usesExtendedObd: Bool { self == .vin29 || self == .telemetry29 || self == .obd29 || self == .readiness29 || self == .fault29 || self == .cal29 || self == .freeze29 }
  var readsObd: Bool { self == .freeze || self == .calibration || (usesExtendedObd && !recordsObd) }
  var serialDiagnostic: Bool { self == .protocolCheck || self == .hsIds || self == .hsWatch || self == .dashboard }
  func supports(_ profile: Profile) -> Bool {
    (self != .hsIds && self != .dashboard) || (profile.year == 2008 && profile.engine == "3.6 TDV8")
  }
  var usesSurveyControl: Bool { serialDiagnostic || self == .identify || readsObd || scansModules }
  var selectable: Bool { self == .listen || self == .uds }
  var usesDS2: Bool { self == .parking || self == .heater || self == .body }
  var referenceGuide: URL {
    let path: String
    switch self {
    case .heater: path = "docs/ahcm.md"
    case .body: path = "docs/body-ds2.md"
    default: path = "TECHNICAL.md#parking-aid-reference"
    }
    return URL(string: "https://github.com/jagajaga/rr-diagnostics/blob/main/" + path)!
  }
  var replacesSession: Bool { usesCAN || usesDS2 }
  var usesCAN: Bool {
    selectable || usesSurveyControl || self == .obd || self == .scan || recordsObd
  }
  func operation(_ route: CanRoute) -> String {
    if self == .listen && route == .hs11 { return "listen" }
    return selectable ? rawValue + "-" + route.rawValue : rawValue
  }
  var detail: String {
    switch self {
    case .dashboard:
      return "Listen to 29-bit MS-CAN for up to three minutes or 50,000 frames. Mark each time the display changes. No diagnostic requests."
    case .hsWatch:
      return "Listen on HS for 24 seconds. Compare 11-bit traffic before and after a 20-second 29-bit recording. Each row compares two seconds with the first window of that format. No diagnostic requests."
    case .protocolCheck:
      return "Send 01 00 to 7DF. Try 18DB33F1 only after confirmed transmission and no OBD reply. Record all HS traffic in each window. Retry busy replies up to five times."
    case .hsIds:
      return "2008 3.6 TDV8 only. Check the cluster VIN (22 F190) first. If the profile matches, request software IDs (22 F188) from the engine, gearbox and ABS candidates."
    case .pin8:
      return
        "Disconnect the vehicle end. Request pin 8 at 9600 baud with even parity, then close the channel. No diagnostic message is sent."
    case .body:
      return
        "Isolated bench only · 2007–09. Check one BPM, HVAC, LCM, RAIN or SCLM on pin 8. Read fault memory only after an exact match to the recorded identity. No clearing or coding."
    case .heater:
      return
        "Isolated bench only · 2007–09 3.6 TDV8. Read identification on pin 8, then fault count and up to eight records. Requires an exact identity match. No reset or activation."
    case .parking:
      return
        "Isolated bench only · 2007–09. Request identification on pin 8. Read two fault blocks only if the reply matches the reference exactly."
    case .bench:
      return
        "Disconnect from the vehicle. Open the USB interface, check for an interrupt and close."
    case .startup:
      return "Disconnect the vehicle end. Start the installed adapter firmware if needed and check that it is running. No firmware is written and no vehicle channel opens."
    case .board:
      return "Disconnect from the vehicle. Request an echo and board information over USB."
    case .timeline:
      return
        "Listen on HS and MS together for 11-bit and 29-bit traffic. No diagnostic messages. Capture starts after both channels are configured."
    case .listen:
      return
        "Request listen-only mode for four seconds. No diagnostic requests. Electrical silence is unverified."
    case .vin29:
      return "Send 09 00 to 18DB33F1. If just one 18DAF1xx source offers a VIN, read 09 02 twice and recheck 09 00. Up to two physical flow controls on 18DAxxF1. Matching replies can select an L322 profile. The log includes the full VIN. No fault queries or writes."
    case .identify:
      return
        "Search both CAN buses for a VIN (22 F1 90) with ISO-TP flow control. Stop at the first VIN and select the profile on a clean L322 match. No fault queries."
    case .media:
      return
        "Check the audio gateway (ACM) first. Each module must return a matching VIN (22 F1 90) before a fault read (19 02 AF). This scan cannot test the optical ring."
    case .address:
      return
        "Check VIN (22 F1 90) at PBM and PCM first. If both are silent or busy, the 2008 3.6 TDV8 can use matching VINs from both the cluster and suspension. Require a profile match and agreement across VINs. Check each remaining address and read faults (19 02 AF) even after VIN silence or refusal 11 or 31. Other refusals skip the read. Includes ISO-TP flow control. No writes. New requests stop after 120 seconds. Logs can contain the VIN."
    case .inspection:
      return
        "Each module must return a matching VIN before we read faults, stored snapshots and part numbers. Up to 32 snapshots per module and 64 in total. New requests stop after 180 seconds."
    case .survey:
      return
        "Check VIN (22 F1 90) at each candidate address. Read faults (19 02 AF) only after a matching VIN from that address. The 2008 TDV8 search continues if both opening addresses are silent or busy. Includes ISO-TP flow control."
    case .uds:
      return
        "Read VIN (22 F1 90) at fixed JLR addresses. Request faults (19 02 AF) only after an L322 VIN matches the address width. Includes ISO-TP flow control."
    case .readiness29:
      return
        "Send up to 12 Mode 01 requests to 18DB33F1. Check support masks 00, 20 and 40, read advertised PIDs 01, 30, 31, 41, 4D and 4E for emissions readiness, lamp status and counters, then recheck masks in reverse. Up to eight 18DAF1xx responders. No VIN query, clearing or writes."
    case .telemetry29, .obd29:
      let plan = self == .telemetry29
        ? "Poll supported PIDs 04, 05, 0B, 0C, 0D, 0F, 10, 23, 33, 42 and 59 in complete rounds. Up to 36 requests including scale checks, plus up to six mask reads. Allow 1.3 s per window and 60 s for polling. Setup and cleanup add time."
        : "Read supported PIDs 04, 05, 0B, 0C, 0D, 0F, 10, 1C, 21, 23, 33, 42 and 59 once. Up to 23 single-frame requests."
      return "Send Mode 01 to 18DB33F1. Check advertised masks 00, 20 and 40. Read advertised scales for MAP (4F) and MAF (50) where applicable. "
        + plan + " Recheck scales and masks in reverse. Up to eight 18DAF1xx responders. No VIN query or writes."
    case .monitor:
      return
        "Send up to 37 Mode 01 requests to 7DF. Poll supported PIDs 0C, 05, 0D, 04, 0B, 0F and 10. Check masks 00, 20 and 40 as needed. Recheck advertised MAP (4F) and MAF (50) scales and their masks. Flow control on 7E0 and 7E1 for 7E8 and 7E9. No writes."
    case .cal29:
      return
        "Send up to five requests to 18DB33F1, up to 12 seconds each. Check 09 00 before and after advertised IDs (09 04) and verification numbers (09 06). Repeat 09 04 when used. Up to eight 18DAF1xx responders and 24 ISO-TP flow controls on 18DAxxF1. No VIN query or writes."
    case .calibration:
      return
        "Check support on 7DF (09 00). Read advertised calibration IDs (09 04) and verification numbers (09 06), then recheck supported IDs. Up to four response windows of 12 seconds each. ISO-TP flow control on 7E0 and 7E1 for 7E8 and 7E9. No writes."
    case .freeze29:
      return
        "Send up to nine requests to 18DB33F1. Check frame 00 support (02 00 00), then read the trigger (02 02 00). For stored frames, read advertised PIDs 04, 05, 0B, 0C, 0D and 10 and recheck the trigger. No VIN query or writes."
    case .freeze:
      return
        "Check frame 00 support on 7DF (02 00 00). Read the trigger code (02 02 00) before and after supported readings (02 PIDs 04, 05, 0B, 0C, 0D, 10). Flow control on 7E0 and 7E1 for 7E8 and 7E9."
    case .scan:
      return
        "Request ECU names, stored, pending and permanent codes, coolant, RPM and speed. Send 09 0A, 03, 07, 0A, 01 05, 01 0C and 01 0D to 7DF. Flow control on 7E0 and 7E1 for 7E8 and 7E9."
    case .fault29:
      return
        "Send five requests to 18DB33F1. Check 01 00 before and after stored (03), pending (07) and permanent (0A) codes. Up to eight 18DAF1xx responders and 24 ISO-TP flow controls on 18DAxxF1. No clearing or VIN query. Missing replies leave coverage unknown."
    case .obd:
      return
        "Send 01 00 and 09 02 to 7DF for supported PIDs and VIN. The adapter can send flow control on 7E0 for replies on 7E8."
    }
  }
  func details(_ serial: Bool) -> String {
    if serial && self == .board {
      return
        "Disconnect from the vehicle. Request board information once over the macOS serial port."
    }
    return detail
  }
  func warning(_ route: CanRoute, serial: Bool = false, year: UInt16 = 0) -> String {
    if self == .dashboard {
      return "USB serial · MS-CAN at 125 kbit/s on pins 3/11. " + detail
        + "\n\nPark safely and close other tools. This can start the adapter firmware. Listen-only mode is requested. Electrical silence is unverified. The new recording replaces the open view and may include private data."
    }
    if self == .hsWatch {
      return "USB serial · " + detail
        + "\n\nHS-CAN at 500 kbit/s on pins 6/14. Park safely. Close other tools. This may start the installed adapter firmware and replace the open session. Listen-only mode is requested. Electrical silence is unverified. Logs may contain private data. Traffic cannot establish ignition or module health."
    }
    if serialDiagnostic {
      return "USB serial · " + detail
        + "\n\nIsolated bench only. HS-CAN at 500 kbit/s on pins 6/14. Close other tools. This may start the adapter firmware, wake modules and replace the open session. Logs can contain private vehicle data. Hardware unverified. No fault reads or writes."
    }
    if self == .timeline {
      return (serial ? "USB serial · " : "Direct USB · ") + detail
        + " Isolated bench only. HS 500 kbit/s on pins 6/14, MS 125 kbit/s on pins 3/11. This may start the firmware. Simultaneous reception and electrical silence are unverified. Close other tools. Logs can contain private vehicle data."
    }
    if self == .identify {
      let steps = vinSearchRoutes().map { r in
        (r.source.hasPrefix("ms0 ") ? "MS " : "HS ") + r.requestId
      }
      let order = [steps.prefix(5), steps.dropFirst(5)].map { $0.joined(separator: "  ·  ") }
      return (serial ? "USB serial" : "Direct USB") + " · " + detail
        + "\n\n11-bit   " + order[0] + "\n29-bit   " + order[1]
        + "\n\nIsolated bench only. HS 500 kbit/s on 6/14 and MS 125 kbit/s on 3/11. This may start the firmware, wake modules and replace the open session. Logs can contain the VIN. Close other tools. Hardware and routes are unverified."
    }
    if scansModules {
      let candidates = routes(year: year)
      guard !candidates.isEmpty else { return unsupportedYear }
      if self == .media {
        let pairs = candidates.map { r in
          r.module + " " + r.requestId + "→" + String(r.source.suffix(3))
        }
        let rows = stride(from: 0, to: pairs.count, by: 2).map {
          pairs.dropFirst($0).prefix(2).joined(separator: "   ·   ")
        }.joined(separator: "\n")
        return (serial ? "USB serial" : "Direct USB") + " · \(year) L322. " + detail
          + "\n\nMS-CAN · 11-bit · 125 kbit/s on 3/11\nRequest → response · ISO-TP flow control\n" + rows
          + "\n\nIsolated bench only. This may start the firmware, wake modules and replace the open session. Logs can contain the VIN. Close other tools. Hardware and routes are unverified."
      }
      let addresses = ["hs0", "ms0"].map { bus in
        let ids = candidates.filter { $0.source.hasPrefix(bus + " ") }.map(\.requestId)
        return bus.uppercased() + "  " + ids.joined(separator: "  ")
      }.joined(separator: "\n")
      let reads = self == .inspection
        ? "Match VIN (22 F1 90) at each address. Read faults (19 02 AF), index (19 03) and listed snapshots (19 04), including codes outside the filter. Recheck index and faults. Read part numbers (22 F111 F191 F112 F113 F188 F124). Includes ISO-TP flow control. Limit 32 snapshots per module, 64 total. New requests stop after 180 seconds. Logs contain VINs. No clearing."
        : detail
      return (serial ? "USB serial" : "Direct USB") + " · \(year) L322. " + reads
        + "\n\n" + addresses
        + "\n\nIsolated test buses only. HS 500 kbit/s on 6/14, then MS 125 kbit/s on 3/11. This may start the firmware, wake modules and replace the open session. Close other tools. Hardware and routes are unverified."
    }
    let path = usesExtendedObd ? .hs29 : selectable ? route : .hs11
    let addresses = self == .uds ? " " + jlrTargets(operation: operation(route)) + "." : ""
    return (serial && self != .bench ? "USB serial · " : "Direct USB · ") + details(serial)
      + addresses
      + (usesDS2
        ? " Check the file against the bench module. The VIN label cannot confirm its identity. This may start the firmware, wake modules and replace the session."
        : "")
      + (usesCAN
        ? " Isolated test bus only · \(path.label) · \(path.wiring). This may start the adapter firmware and affect the bus. The capture will replace the open session."
        : "") + " Close other adapter tools first. Hardware support is unverified."
  }
}

extension RelayRequest {
  var usesSharedTransport: Bool { !moduleRead.isEmpty || telemetry || telemetry29 || address || calibration || obd29 || readiness29 || fault29 || cal29 || vin29 || freeze29 || !ds2.isEmpty }
  var scanAction: AdapterAction? {
    if !ds2.isEmpty {
      guard let action = AdapterAction(rawValue: ds2), action.usesDS2 else { return nil }
      return action
    }
    if vinSearch { return .identify }
    if vin29 { return .vin29 }
    if address { return .address }
    if survey { return .survey }
    if inspection { return .inspection }
    if media { return .media }
    if freeze { return .freeze }
    if calibration { return .calibration }
    if obd29 { return .obd29 }
    if readiness29 { return .readiness29 }
    if fault29 { return .fault29 }
    if freeze29 { return .freeze29 }
    if cal29 { return .cal29 }
    if telemetry { return .monitor }
    if telemetry29 { return .telemetry29 }
    return nil
  }
}

// Freeze the direct USB review before showing the confirmation sheet.
struct AdapterReview: Identifiable, Equatable {
  let action: AdapterAction
  let route: CanRoute
  let serial: Bool
  let revision: UUID
  let warning: String
  var id: String { action.rawValue }
}

// USB recordings stay separate from the open diagnostic session and its MCP grants.
struct USBRecording {
  static let contentTypes = ["pcap", "pcapng"].map { UTType(filenameExtension: $0) ?? .data }
  static let modules = ["BPM", "HVAC", "LCM", "RAIN", "SCLM", "PAM", "AHCM"]
  static let limit = 32 * 1024 * 1024

  private struct InvalidFile: LocalizedError {
    var errorDescription: String? { "Choose a regular USBPcap file up to 32 MiB." }
  }

  let name: String
  let synthetic: Bool
  private let bytes: Data
  let initial: UsbTraceReview
  private(set) var result: UsbTraceReview?
  private(set) var revision = UUID()
  var module = "" { didSet { invalidate() } }
  var vin = "" { didSet { invalidate() } }

  init(url: URL, synthetic: Bool = false) throws {
    self.synthetic = synthetic
    let values = try url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey])
    guard values.isRegularFile == true, let size = values.fileSize, (1...Self.limit).contains(size)
    else { throw InvalidFile() }
    let file = try FileHandle(forReadingFrom: url)
    defer { try? file.close() }
    var data = Data()
    while let chunk = try file.read(upToCount: min(1_048_576, size + 1 - data.count)),
          !chunk.isEmpty {
      data.append(chunk)
      guard data.count <= size else { throw InvalidFile() }
    }
    guard data.count == size else { throw InvalidFile() }
    name = url.lastPathComponent
    bytes = data
    initial = inspectUsbTrace(bytes: data, module: "", vin: "")
  }

  private mutating func invalidate() {
    revision = UUID()
    result = nil
  }

  var canCheck: Bool {
    initial.ds2 && Self.modules.contains(module) && vin.utf8.count == 17
      && vin.utf8.allSatisfy { $0 < 128 }
  }

  mutating func checkLabels() {
    invalidate()
    guard canCheck else { return }
    result = inspectUsbTrace(bytes: bytes, module: module, vin: vin.uppercased())
  }

  struct Approval: Identifiable {
    let id: UUID
    let module: String
    let vin: String
  }

  var approval: Approval? {
    guard let result, result.ds2, result.reference?.isEmpty == false, result.review?.isEmpty == false
    else { return nil }
    return Approval(id: revision, module: module, vin: vin.uppercased())
  }

  func reference(for accepted: Approval) -> String? {
    guard approval?.id == accepted.id else { return nil }
    return result?.reference
  }

  var canExportFrames: Bool {
    !initial.ds2 && initial.canLog?.isEmpty == false
  }

  var openFrames: String {
    initial.responses ? "Session → Open responses" : "Session → Open raw CAN"
  }

  func writeFrames(to url: URL, accepted: UUID) throws {
    guard revision == accepted, canExportFrames, let log = initial.canLog else {
      throw CocoaError(.fileReadCorruptFile)
    }
    try Self.writePrivate(log, to: url, suffix: "log")
  }

  static func write(_ reference: String, to url: URL) throws {
    try writePrivate(reference, to: url, suffix: "jsonl")
  }

  // Never replace the original recording or an existing export. Files can
  // contain full VINs, so restrict them to their owner from creation.
  private static func writePrivate(_ text: String, to url: URL, suffix: String) throws {
    guard url.pathExtension.lowercased() == suffix else {
      throw CocoaError(.fileWriteInvalidFileName)
    }
    let descriptor = Darwin.open(url.path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
    guard descriptor >= 0 else {
      throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
    }
    let file = FileHandle(fileDescriptor: descriptor, closeOnDealloc: true)
    do {
      try file.write(contentsOf: Data(text.utf8))
      try file.close()
    } catch {
      try? FileManager.default.removeItem(at: url)
      throw error
    }
  }
}

enum Page: String, CaseIterable {
  case reader = "Session"
  case archives = "Archives"
  case explore = "Signal explorer"
  case library = "Code index"
  case adapter = "USB devices"
  case assistant = "AI connection"
  case systems = "Systems"
  case faults = "Fault codes"
  case signals = "Telemetry"
  case configuration = "Configuration"

  var icon: String {
    switch self {
    case .systems: return "square.grid.2x2"
    case .faults: return "exclamationmark.triangle"
    case .signals: return "waveform.path.ecg"
    case .configuration: return "slider.horizontal.3"

    case .explore: return "chart.xyaxis.line"
    case .reader: return "doc.text.magnifyingglass"
    case .archives: return "archivebox"
    case .library: return "books.vertical"
    case .assistant: return "point.3.connected.trianglepath.dotted"
    case .adapter: return "cable.connector"
    }
  }
}
// Everything approved in the recording prompt must still describe the current session.
struct MeasurementReview: Identifiable {
  let id = UUID()
  let db: Sdd
  let options: [MonitorOption]
  let detail: String
  let year: UInt16
  let engine: String
  let serial: Bool
  let revision: UUID
  let requestID: UInt64?
  let code: String?
  var option: MonitorOption { options[0] }
  var keys: [UInt32] { options.map(\.key) }
  var label: String { option.module + " · " + options.map(\.identifier).joined(separator: ", ") }
  var warning: String {
    let transport = serial ? "USB serial" : "Direct USB"
    return "\(transport) · \(year) · \(engine) · \(label)\n\n"
      + detail + "\n\nClose other adapter tools first."
  }
}

enum BoardReviewState {
  case idle, preparing, blocked(String), confirm(BoardReview)
}

struct BoardReview {
  let id: UInt64
  let code: String
  let serial: Bool
  let check: BoardCheckProtocol
  let deadline = ContinuousClock.now.advanced(by: .seconds(60))
}

// Only the Mac chooses the duration, transport and destination. The capture
// revision protects an unrelated open recording while a review is in progress.
struct TimelineStart: Identifiable, Equatable {
  let id: UInt64
  let code: String
  let revision: UUID
  let seconds: UInt16
  let serial: Bool
  var warning: String {
    "\(seconds) seconds · " + AdapterAction.timeline.warning(.hs29, serial: serial)
      + "\n\nCompare the code with your chat. Sharing these new frames and markers requires a second approval."
  }
}

// An alert holds only metadata. Revoking the request releases the private bytes
// immediately, even if a confirmation sheet is still open.
struct TimelineShare: Identifiable {
  let id = UUID()
  let start: TimelineStart
  let info: TimelineInfo
  let folder: URL
  var duration: String { String(format: "%.1f s", Double(info.elapsedMs) / 1000) }
  var summary: String {
    "\(duration) · HS \(info.hs) · MS \(info.ms) · \(info.marks) markers · \(info.clips) clips"
  }
  var warning: String {
    summary + "\n\nShare all raw CAN frames and markers from this recording with this client? "
      + "This can include VINs and private vehicle data. Your client may send results to a provider. "
      + "Folder paths, the session report and the open session stay private. Check the code before approving."
  }
}

struct RequestLoginItem {
  let status: () -> SMAppService.Status
  let register: () throws -> Void
  let unregister: () throws -> Void

  static let system = RequestLoginItem(
    status: { SMAppService.mainApp.status },
    register: { try SMAppService.mainApp.register() },
    unregister: { try SMAppService.mainApp.unregister() })
}

enum RequestAccess: String, CaseIterable {
  case off = "Off"
  case temporary = "Allow until quit"
  case remember = "Remember"
}

@MainActor final class Session: ObservableObject {
  let options = profiles()
  @Published var car = CarConnection()
  var recordingDirectory: URL?
  var powerPending = false
  var nextPowerCheck = Date.distantPast
  var automaticWatch: SurveyControl?
  var closing = false
  var savedAutomatically: Bool {
    guard let folder = recordingDirectory, let url = captureURL else { return false }
    return url.deletingLastPathComponent().deletingLastPathComponent().path == folder.path
  }
  func setupPersonalMode(folder: URL? = nil) {
    recordingDirectory = folder ?? libraryURL.deletingLastPathComponent()
      .appendingPathComponent("Recordings", isDirectory: true)
    car.enabled = !requestDefaults.bool(forKey: "DisableAutomaticTDV8")
    transportSerial = true
  }
  func toggleAutomatic(_ enabled: Bool) {
    requestDefaults.set(!enabled, forKey: "DisableAutomaticTDV8")
    if automaticWatch != nil { stopSurvey() }
    car = CarConnection(enabled: enabled)
    nextPowerCheck = .distantPast
  }
  @Published var configuration = ConfigurationReview()
  @Published var heights = HeightSheet()
  @Published var configurationSource = ConfigurationTab.summary
  @Published var broadcastReview = BroadcastReview()
  @Published var profile: Profile {
    didSet {
      if oldValue.year != profile.year || oldValue.engine != profile.engine {
        invalidateScanApproval()
        heights = HeightSheet()
        configuration = ConfigurationReview()
        broadcastReview = BroadcastReview()
      }
    }
  }
  @Published var page = Page.systems {
    didSet { if page != .adapter { usbRecording = nil } }
  }
  @Published var usbRecording: USBRecording?
  @Published var raw = false
  @Published var selectedSource = ""
  @Published var counts = [String: Int]()
  @Published var example = false
  @Published var vin = ""
  @Published var notice = ""
  @Published var focusFaultSource: String?
  @Published var focusSnapshotCode: String?
  @Published var activeRead: SurveyControl?
  @Published var focusSystem: String?
  @Published var showRouteCoverage = false
  @Published var focusMeasurement: String?
  @Published var activeTimeline: TimelineControl?
  @Published var timelineSeconds: UInt16 = 60
  @Published var timelineProgress: TimelineProgress?
  @Published var timelineFolder: URL?
  @Published var timelineShare: TimelineShare?
  private var sendTimeline: ((AppRelay, UInt64) -> Bool)?
  @Published var activeMonitor: MonitorControl?
  @Published var activeMeasurement: MeasurementReview?
  @Published var monitorMode = MonitorMode.obd11
  var useSddMonitor: Bool {
    get { monitorMode == .sdd }
    set { monitorMode = newValue ? .sdd : .obd11 }
  }
  var obdRecordingReview: AdapterReview? {
    guard !busy, !adapterActive, unsavedLog == nil, let action = monitorMode.action else { return nil }
    return adapterReview(action, route: action.usesExtendedObd ? .hs29 : .hs11)
  }
  @Published var monitorKeys = [UInt32]()
  var monitorKey: UInt32? {
    get { monitorKeys.first }
    set { monitorKeys = newValue.map { [$0] } ?? [] }
  }
  var monitorOptions: [MonitorOption] {
    sdd?.monitorOptions(year: profile.year, engine: profile.engine) ?? []
  }
  var monitorMismatch: Bool {
    capture?.vins.isEmpty == false && !vehicleMatches
  }
  func measurementReview(requestID: UInt64? = nil) -> MeasurementReview? {
    guard let sdd, !busy, !importing, unsavedLog == nil, !monitorMismatch else { return nil }
    let keys: [UInt32]
    let code: String?
    if let requestID {
      guard let request, request.id == requestID, !request.shared, request.scanAction == nil,
        !request.board, !request.timeline, requestedCapture == nil, let m = request.measurement,
        m.year == profile.year, m.engine == profile.engine
      else { return nil }
      keys = [m.key] + m.additionalKeys
      code = request.code
    } else {
      guard useSddMonitor else { return nil }
      keys = monitorKeys
      code = nil
    }
    guard !keys.isEmpty,
      let detail = sdd.monitorReview(year: profile.year, engine: profile.engine, keys: keys)
    else { return nil }
    let choices = monitorOptions
    let selected = keys.compactMap { key in choices.first { $0.key == key } }
    guard selected.count == keys.count else { return nil }
    return MeasurementReview(
      db: sdd, options: selected, detail: detail, year: profile.year, engine: profile.engine,
      serial: transportSerial, revision: captureRevision, requestID: requestID, code: code)
  }
  func stillCurrent(_ review: MeasurementReview) -> Bool {
    guard let current = measurementReview(requestID: review.requestID) else { return false }
    return current.db === review.db && current.options == review.options
      && current.detail == review.detail && current.code == review.code
      && current.year == review.year && current.engine == review.engine
      && current.serial == review.serial && current.revision == review.revision
  }
  @Published var pendingReadings = [Reading]()
  @Published var transportSerial = false {
    didSet {
      if oldValue != transportSerial {
        boardReview = .idle
        invalidateScanApproval()
      }
    }
  }
  private func invalidateScanApproval() {
    guard let request, request.usesSharedTransport, scanningFor == request.id || requestedCapture != nil
    else { return }
    decline(request.id)
  }
  @Published var sourceIndex = SourceIndex()
  @Published var sessionJournal = ""
  var captureWarning: String? { Self.warning(in: sessionJournal) }
  private static func warning(in sessionJournal: String) -> String? {
    if sessionJournal.contains("Cleanup incomplete") || sessionJournal.contains("USB close failed")
      || sessionJournal.contains("Cleanup uncertain")
    {
      return "Adapter cleanup failed. Stop testing and review the report."
    }
    if sessionJournal.contains("Incomplete session") || sessionJournal.contains("Incomplete protocol check") {
      return "Partial capture. Check the report before interpreting results."
    }
    return nil
  }
  func stopMonitor() {
    activeMonitor?.stop()
    stopping = true
  }
  @Published var captureURL: URL?
  @Published var capture: Analysis?
  @Published var usb = "Scan to list USB hardware on this Mac."
  @Published var adapterActive = false
  @Published var activeDS2: SurveyControl?
  func stopDS2() {
    activeDS2?.stop()
    stopping = true
  }
  var surveyAction = AdapterAction.survey
  @Published var activeSurvey: SurveyControl?
  @Published var surveyStep = 0
  @Published var displayMarks: UInt32 = 0
  var lastMarkStep: Int?
  var canMarkDisplay: Bool {
    recordingDashboard && !stopping && (4...87).contains(surveyStep) && displayMarks < 32
      && surveyStep - (lastMarkStep ?? 0) >= 4
  }
  var recordingDashboard: Bool { activeSurvey != nil && surveyAction == .dashboard }
  func markDisplay() {
    guard canMarkDisplay, let activeSurvey else { return }
    let count = activeSurvey.markDisplay()
    if count > 0 { displayMarks = count; lastMarkStep = surveyStep }
  }
  @Published var surveyActivity: [String] = []
  @Published var stopping = false
  func stopSurvey() {
    automaticWatch?.stop()
    activeSurvey?.stop()
    stopping = true
  }
  @Published var unsavedLog: String?
  enum LibraryTab { case faults, workshop, pinpoints, measurements, services }
  @Published var workshopQuery = ""
  @Published var loggerOnly = false
  @Published var libraryTab = LibraryTab.faults
  @Published var measureRecorded = false
  @Published var specificFields = false
  private let relay = AppRelay()
  @Published private(set) var listening = false
  @Published private(set) var remembersRequests = false
  @Published private(set) var listenerProblem = ""
  private let loginItem: RequestLoginItem
  private static let registeredKey = "RegisteredForLocalRequests"
  @Published private(set) var loginProblem = ""
  @Published private(set) var canRetryLogin = false

  func refreshLoginItem() {
    guard remembersRequests || requestDefaults.bool(forKey: Self.registeredKey) else { return }
    canRetryLogin = false
    let status = loginItem.status()
    if !remembersRequests {
      if status == .notRegistered {
        requestDefaults.removeObject(forKey: Self.registeredKey)
        loginProblem = ""
      } else {
        loginProblem = "Requests won’t resume. Remove RR Diagnostics from Login Items to stop automatic launch."
        canRetryLogin = true
      }
      return
    }
    switch status {
    case .enabled: loginProblem = ""
    case .requiresApproval:
      loginProblem = "Allow RR Diagnostics in Login Items to open it at login."
    case .notRegistered:
      loginProblem = "Automatic launch is off. Requests resume when you open RR Diagnostics."
      canRetryLogin = true
    default:
      loginProblem = "macOS can’t find this login item. Open RR Diagnostics from Applications."
    }
  }

  // Register only on a user action. A change in System Settings must stick.
  // Never remove a login item that was already present when we opted in.
  func updateLoginItem() {
    loginProblem = ""
    canRetryLogin = false
    do {
      if remembersRequests {
        if loginItem.status() == .notRegistered {
          try loginItem.register()
          requestDefaults.set(true, forKey: Self.registeredKey)
        }
      } else if requestDefaults.bool(forKey: Self.registeredKey) {
        if loginItem.status() != .notRegistered { try loginItem.unregister() }
        requestDefaults.removeObject(forKey: Self.registeredKey)
      }
      refreshLoginItem()
    } catch {
      loginProblem = (remembersRequests
        ? "Requests resume on launch. Couldn’t add the login item. "
        : "Requests won’t resume on launch. Couldn’t remove the login item. ") + error.localizedDescription
      canRetryLogin = true
    }
  }

  func retryListener() {
    guard remembersRequests, !listening else { return }
    allowRequests(true, home: requestHome)
  }

  private let requestDefaults: UserDefaults
  private let requestHome: URL
  private static let rememberKey = "RememberLocalRequests"
  var requestAccess: RequestAccess {
    if remembersRequests { return .remember }
    return listening ? .temporary : .off
  }

  // Restore willingness to receive requests only. A new process has no
  // pending request, approval, device observation or capture to share.
  func restoreRequestAccess() {
    guard requestDefaults.bool(forKey: Self.rememberKey) else {
      refreshLoginItem()
      return
    }
    remembersRequests = true
    allowRequests(true, home: requestHome)
    refreshLoginItem()
    if !listening || !loginProblem.isEmpty { page = .assistant }
  }

  func setRequestAccess(_ choice: RequestAccess) {
    if choice == .off {
      allowRequests(false)
    } else if !listening {
      allowRequests(true, home: requestHome)
      // A failed bind must never enroll a new user at the next login.
      if !listening && choice == .remember { return }
    }
    remembersRequests = choice == .remember
    requestDefaults.set(remembersRequests, forKey: Self.rememberKey)
    updateLoginItem()
  }

  @Published var request: RelayRequest?
  @Published private(set) var requestedCapture: UUID?
  @Published private(set) var sharedBoardSummary: String?
  @Published private(set) var boardReview = BoardReviewState.idle
  private var originalLog: String?
  var hasDashboardLog: Bool { raw && originalLog?.hasPrefix("# rr-dashboard-v1") == true }
  var archiveLog: String? { example ? nil : originalLog }
  var mode01Read: AdapterAction? {
    guard !raw, let operation = capture?.scanOutcome?.operation,
      let action = AdapterAction(rawValue: operation), action == .obd29 || action == .telemetry29
    else { return nil }
    return action
  }
  var unverifiedMode01Read: Bool {
    if !raw, let capture, capture.scanOutcome?.operation == "monitor" {
      return capture.telemetrySources.isEmpty
    }
    return mode01Read != nil && !completeMode01Read
  }
  var completeMode01Read: Bool {
    guard let action = mode01Read, let originalLog, originalLog.utf8.count <= 16_384 else { return false }
    return action == .obd29 ? emissionsLog(log: originalLog) : telemetry29Log(log: originalLog)
  }
  private(set) var fault29Coverage: String?
  static let fault29Incomplete = "Incomplete or invalid response sequence. Check the original log."
  static let fault29Scope = "29-bit OBD emissions · Vehicle and ECU identities unverified"
  var broadcastInput: String? {
    guard raw, capture?.configurationBroadcasts.isEmpty == false else { return nil }
    return originalLog
  }
  var gatewayReviewText: String? { serialReview(.parking) }
  func serialReview(_ action: AdapterAction) -> String? {
    guard action.usesDS2 else { return nil }
    guard !raw, !example, captureURL != nil, unsavedLog == nil,
      let originalLog, originalLog.utf8.count <= 65536
    else { return nil }
    if action == .body {
      return bodyReview(log: originalLog, year: profile.year, engine: profile.engine)
    }
    if action == .heater {
      return heaterReview(log: originalLog, year: profile.year, engine: profile.engine)
    }
    return gatewayReview(log: originalLog, year: profile.year, engine: profile.engine)
  }
  private var scanningFor: UInt64?
  func runningRequest(_ id: UInt64) -> Bool { scanningFor == id && adapterActive }
  func allowRequests(_ enabled: Bool, home: URL = FileManager.default.homeDirectoryForCurrentUser) {
    if enabled {
      let problem = relay.start(home: home.path)
      listening = problem.isEmpty
      listenerProblem = problem
    } else {
      listenerProblem = ""
      relay.stop()
      listening = false
      refreshRequest()
    }
  }
  func refreshRequest() {
    let next = listening ? relay.poll() : nil
    if next?.id != request?.id {
      if let scanningFor, scanningFor == request?.id {
        if activeTimeline != nil { stopTimeline() }
        else if activeMonitor != nil { stopMonitor() }
        else if activeDS2 != nil { stopDS2() }
        else if activeRead != nil { stopRead() }
        else { stopSurvey() }
      }
      clearTimelineShare()
      sharedBoardSummary = nil
      boardReview = .idle
      if (next?.adapterCheck == true || next?.listen29 == true) && !busy && !adapterActive && !importing {
        page = .assistant
      }
      requestedCapture =
        next?.board == false && next?.timeline == false && next?.scanAction == nil
          && next?.measurement == nil && next?.ds2.isEmpty == true && next?.moduleRead.isEmpty == true && originalLog != nil
        ? captureRevision : nil
    }
    if next != request { request = next }
  }
  func decline(_ id: UInt64) {
    if listeningFor == id { listeningFor = nil }
    relay.dismiss(id: id)
    refreshRequest()
  }
  var canShare: Bool {
    request?.board == false && request?.timeline == false && requestedCapture == captureRevision && capture != nil
      && originalLog?.isEmpty == false
  }
  // The client can request a review. Only the Mac chooses the transport and
  // holds the checked device until the operator approves this one read.
  func boardRequestCurrent(_ id: UInt64, serial: Bool) -> Bool {
    refreshRequest()
    guard let r = request else { return false }
    return r.id == id && r.board && !r.listen29 && !r.shared && r.scanAction == nil && r.measurement == nil
      && requestedCapture == nil && serial == (r.adapterCheck || transportSerial)
      && !busy && !adapterActive && !importing
  }
  func cancelBoardReview() { boardReview = .idle }

  @Published private(set) var listeningFor: UInt64?
  func recordCAN(_ id: UInt64, code: String) {
    refreshRequest()
    guard let r = request, r.id == id, r.code == code, r.listen29, !r.shared,
      !busy, !adapterActive, !importing, unsavedLog == nil else { return }
    let previous = captureRevision
    busy = true
    adapterActive = true
    listeningFor = id
    let recording = Task.detached { [relay] in
      let result = relay.listen29(id: id, confirmed: true)
      let analysis = result.log.isEmpty ? nil : inspectLog(log: result.log, raw: true)
      return (result, analysis)
    }
    Task {
      defer {
        listeningFor = nil
        adapterActive = false
        busy = false
      }
      let (result, analysis) = await recording.value
      refreshRequest()
      guard result.error.isEmpty else {
        if listeningFor == id { notice = result.error }
        return
      }
      guard captureRevision == previous, unsavedLog == nil else {
        notice = "The open session changed. The new recording was discarded."
        return
      }
      let summary: String
      if let analysis {
        adopt(analysis, rawMode: true, log: result.log)
        let perSource = counts
        func frames(_ bus: String) -> Int {
          perSource.filter { $0.key.hasPrefix(bus + " ") }.values.reduce(0, +)
        }
        summary = "HS \(frames("hs0")) · MS \(frames("ms0")) frames. Save the raw log in Session."
      } else {
        summary = "No 29-bit frames received. The open session is unchanged."
      }
      if result.shared && request?.id == id {
        sharedBoardSummary = summary
      } else {
        notice = summary
      }
    }
  }

  func prepareBoard(_ id: UInt64, approvedSetupCode: String? = nil) async {
    guard let r = request, r.id == id, r.board, !r.listen29,
      approvedSetupCode == (r.adapterCheck ? r.code : nil)
    else { return }
    let serial = r.adapterCheck || transportSerial
    guard boardRequestCurrent(id, serial: serial) else {
      if request?.id == id && !busy {
        boardReview = .blocked("The board request is unavailable. Check the code and adapter activity.")
      }
      return
    }
    boardReview = .preparing
    busy = true
    let check = await Task.detached { [relay] in relay.reviewBoard(id: id, serial: serial) }.value
    busy = false
    finishBoardReview(id, serial: serial, check: check)
    if let code = approvedSetupCode, case .confirm(let pending) = boardReview,
      pending.id == id, pending.code == code, request?.adapterCheck == true {
      readAndShareBoard(pending)
    }
  }

  func finishBoardReview(_ id: UInt64, serial: Bool, check: BoardCheckProtocol?) {
    let current = boardRequestCurrent(id, serial: serial)
    guard let r = request, r.id == id, r.board, !r.listen29, !r.shared else { return }
    guard current, let check else {
      boardReview = .blocked("The request or transport changed. Check the code and review again.")
      return
    }
    guard !check.warning().isEmpty else {
      let issue = check.issue()
      boardReview = .blocked(issue.isEmpty ? "USB inspection failed. Check the connection and try again." : issue)
      return
    }
    boardReview = .confirm(BoardReview(id: id, code: r.code, serial: serial, check: check))
  }

  func expireBoardReview(_ review: BoardReview) {
    guard case .confirm(let pending) = boardReview, pending.check === review.check else { return }
    boardReview = .blocked("The one-minute approval expired. Review the board check again.")
  }

  func readAndShareBoard(_ review: BoardReview) {
    guard case .confirm(let pending) = boardReview, pending.check === review.check else { return }
    guard ContinuousClock.now < review.deadline else { expireBoardReview(review); return }
    guard boardRequestCurrent(review.id, serial: review.serial), request?.code == review.code,
      !review.check.warning().isEmpty
    else {
      if request?.id == review.id {
        boardReview = .blocked("The request or transport changed. Review the board check again.")
      }
      return
    }
    boardReview = .idle
    busy = true
    adapterActive = true
    let read = Task.detached { review.check.run(confirmed: true) }
    Task {
      defer {
        adapterActive = false
        busy = false
      }
      let report = await read.value
      usb = report.summary()
      refreshRequest()
      guard let r = request, r.id == review.id, r.board, !r.listen29, !r.shared,
        relay.shareBoard(id: r.id, confirmed: true, report: report)
      else {
        notice = "Board result kept on this Mac. Review USB devices for details."
        return
      }
      sharedBoardSummary = usb
      refreshRequest()
    }
  }
  func share(_ id: UInt64, revision: UUID) {
    refreshRequest()
    guard request?.id == id, revision == captureRevision, canShare, !busy,
      let originalLog,
      relay.share(id: id, confirmed: true, raw: raw, synthetic: example, log: originalLog)
    else {
      notice = "The request or capture changed, expired or cannot be shared."
      return
    }
    refreshRequest()
  }
  private func clearSearchVIN() {
    if let capture, capture.vinSearch != nil, capture.vins.contains(vin) { vin = "" }
  }
  func discardCapture() {
    clearSearchVIN()
    if let request, requestedCapture != nil || request.timeline { decline(request.id) }
    originalLog = nil
    fault29Coverage = nil
    example = false
    raw = false
    captureURL = nil
    input = ""
    captureRevision = UUID()
    unsavedLog = nil
    capture = nil
    selectedSource = ""
    counts = [:]
    sourceIndex = SourceIndex()
    sessionJournal = ""
    pendingReadings = []
    focusFaultSource = nil
    focusSnapshotCode = nil
    focusSystem = nil
    focusMeasurement = nil
  }
  @Published var captureRevision = UUID() {
    didSet {
      showRouteCoverage = false
      broadcastReview = BroadcastReview()
      configurationSource = raw ? .recording : .summary
    }
  }
  @Published var query = ""
  @Published var sdd: Sdd? {
    didSet { monitorKey = nil }
  }
  @Published var importing = false
  let libraryURL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[
    0
  ]
  .appendingPathComponent("RRDiagnostics/SDD169.json")
  var updateHold: String? {
    if busy || adapterActive || importing { return "Finish the current operation before updating." }
    if unsavedLog != nil { return "Save or discard the recording before updating." }
    if request != nil { return "End the AI request before updating." }
    return nil
  }
  @Published var busy = false
  private var input = ""
  var title: String { "\(profile.year)  ·  \(profile.engine)" }
  init(loadLibrary: Bool = true, requestDefaults: UserDefaults = .standard,
       requestHome: URL = FileManager.default.homeDirectoryForCurrentUser,
       loginItem: RequestLoginItem = .system) {
    self.requestDefaults = requestDefaults
    self.requestHome = requestHome
    self.loginItem = loginItem
    let p = options.first { $0.year == 2008 && $0.engine == "3.6 TDV8" }!
    profile = p
    if loadLibrary && FileManager.default.fileExists(atPath: libraryURL.path) {
      let db = Sdd.open(path: libraryURL.path)
      if db.problem().isEmpty { sdd = db } else { notice = db.problem() }
    }
  }
  func selectInstaller() {
    guard !importing else { return }
    let panel = NSOpenPanel()
    panel.title = "Choose your licensed copy of SDD_169.00.001_FULL.exe"
    panel.prompt = "Import SDD data"
    guard panel.runModal() == .OK, let url = panel.url else { return }
    importing = true
    let dest = libraryURL
    Task {
      defer { importing = false }
      do {
        let db = try await Task.detached(priority: .userInitiated) {
          let result = Sdd.importInstaller(path: url.path)
          guard result.problem().isEmpty else { return result }
          try Session.cache(result, at: dest)
          return result
        }.value
        if db.problem().isEmpty { sdd = db } else { notice = db.problem() }
      } catch { notice = error.localizedDescription }
    }
  }
  nonisolated static func cache(_ db: Sdd, at dest: URL) throws {
    let dir = dest.deletingLastPathComponent()
    let fm = FileManager.default
    try fm.createDirectory(
      at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    let tmp = dir.appendingPathComponent(UUID().uuidString)
    guard fm.createFile(atPath: tmp.path, contents: nil, attributes: [.posixPermissions: 0o600])
    else {
      throw CocoaError(.fileWriteUnknown)
    }
    defer { try? fm.removeItem(at: tmp) }
    let handle = try FileHandle(forWritingTo: tmp)
    try handle.write(contentsOf: db.exportIndex())
    try handle.close()
    guard Sdd.open(path: tmp.path).problem().isEmpty else { throw CocoaError(.fileReadCorruptFile) }
    if fm.fileExists(atPath: dest.path) {
      _ = try fm.replaceItemAt(dest, withItemAt: tmp, options: .usingNewMetadataOnly)
    } else {
      try fm.moveItem(at: tmp, to: dest)
    }
  }
  func choose(_ p: Profile) {
    guard !adapterActive else { return }
    monitorKey = nil
    profile = p
    focusSystem = nil
  }
  func tick() {
    if listening { refreshRequest() }
    if let control = activeTimeline { timelineProgress = control.progress() }
    if let watch = automaticWatch, watch.progress() < 17 {
      surveyStep = Int(watch.progress())
      surveyActivity = watch.recentRoutes()
    } else if let control = activeSurvey {
      if automaticWatch != nil { car.phase = .reading }
      surveyStep = Int(control.progress())
      let routes = control.recentRoutes()
      if routes != surveyActivity { surveyActivity = routes }
    }
    if let control = activeMonitor {
      let fresh = control.drain()
      if !fresh.isEmpty { pendingReadings.append(contentsOf: fresh) }
    }
  }
  @discardableResult func save(_ value: String, _ file: String) -> URL? {
    let panel = NSSavePanel()
    panel.nameFieldStringValue = file
    if panel.runModal() == .OK, let url = panel.url {
      do {
        try value.write(to: url, atomically: true, encoding: .utf8)
        return url
      } catch {
        notice = error.localizedDescription
      }
    }
    return nil
  }
  func saveLog() {
    guard let log = unsavedLog, let url = save(log, raw ? "CAN.log" : "Responses.log") else {
      return
    }
    input = url.lastPathComponent
    captureURL = url
    unsavedLog = nil
  }
  func openUSBRecording() {
    guard !busy, page == .adapter else { return }
    let panel = NSOpenPanel()
    panel.title = "Open a USBPcap recording"
    panel.message = "Select a .pcap or .pcapng file up to 32 MiB. Analysis stays on this Mac."
    panel.allowedContentTypes = USBRecording.contentTypes
    guard panel.runModal() == .OK, let url = panel.url else { return }
    usbRecording = nil
    busy = true
    Task {
      defer { busy = false }
      do {
        let doc = try await Task.detached(priority: .userInitiated) { try USBRecording(url: url) }.value
        if page == .adapter { usbRecording = doc }
      } catch { notice = error.localizedDescription }
    }
  }

  func checkUSBLabels() {
    guard !busy, let current = usbRecording, current.canCheck else { return }
    busy = true
    Task {
      defer { busy = false }
      let checked = await Task.detached(priority: .userInitiated) {
        var doc = current
        doc.checkLabels()
        return doc
      }.value
      guard usbRecording?.revision == current.revision else { return }
      usbRecording = checked
    }
  }

  func saveUSBCAN(_ revision: UUID) {
    guard !busy, let current = usbRecording, current.revision == revision,
      current.canExportFrames else { return }
    let panel = NSSavePanel()
    panel.nameFieldStringValue = current.initial.responses ? "CAN-responses.log" : "CAN-received.log"
    panel.message = "Choose a new private .log file. Received frames can include VINs."
    guard panel.runModal() == .OK, let url = panel.url else { return }
    guard !busy, usbRecording?.revision == revision else {
      notice = "The recording changed. Review it again."
      return
    }
    busy = true
    Task {
      defer { busy = false }
      do {
        try await Task.detached(priority: .userInitiated) {
          try current.writeFrames(to: url, accepted: revision)
        }.value
        if usbRecording?.revision == revision { usbRecording = nil }
        notice = "CAN log saved. To inspect it, choose " + current.openFrames + "."
      } catch { notice = error.localizedDescription }
    }
  }

  func saveUSBReference(_ approval: USBRecording.Approval) {
    guard !busy, usbRecording?.reference(for: approval) != nil else { return }
    let panel = NSSavePanel()
    panel.nameFieldStringValue = approval.module + "-reference.jsonl"
    panel.message = "Choose a new private JSONL file. The reference contains the VIN and module identity."
    guard panel.runModal() == .OK, let url = panel.url else { return }
    guard !busy, let reference = usbRecording?.reference(for: approval) else {
      notice = "The recording or labels changed. Check them again."
      return
    }
    do {
      try USBRecording.write(reference, to: url)
      usbRecording = nil
      notice = "Reference saved. Use Open reference… in the matching DS2 operation to review it separately."
    } catch { notice = error.localizedDescription }
  }

  func compare() {
    let p = NSOpenPanel()
    if p.runModal() == .OK, let url = p.url {
      do {
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        let data = try file.read(upToCount: 4_194_305) ?? Data()
        guard data.count <= 4_194_304 else {
          notice = "Maximum stream size is 4 MiB."
          return
        }
        usb = inspectStream(bytes: data)
      } catch { notice = error.localizedDescription }
    }
  }
  func adapterReview(_ action: AdapterAction, route: CanRoute) -> AdapterReview {
    let serial = action.serialDiagnostic || (action != .bench && transportSerial)
    let header = action == .timeline
      ? String(timelineSeconds) + " seconds · "
      : action.identifiesVehicle ? ""
      : action.readsObd || action.recordsObd || action.usesDS2 ? title + " · "
      : action.scansModules ? profile.engine + " · " : ""
    let warning = header + action.warning(route, serial: serial, year: profile.year)
      + (serialReview(action).map { "\n\n" + $0 } ?? "")
    return AdapterReview(
      action: action, route: route, serial: serial, revision: captureRevision, warning: warning)
  }
  typealias DS2Runner = @Sendable (String, UInt16, String, Bool, SurveyControl) -> VehicleCapture
  typealias SurveyRunner = @Sendable (UInt16, String, Bool, SurveyControl) -> VehicleCapture
  func runAdapter(
    _ action: AdapterAction, route: CanRoute, serial: Bool, requestID: UInt64? = nil,
    measurement: MeasurementReview? = nil, ds2Approval: ConnectionApproval? = nil,
    describeAdapter: @escaping @Sendable () -> String = { usbDescriptors(id: "18E1:0104") },
    runMeasurement: @escaping @Sendable (MeasurementReview, MonitorControl) -> VehicleCapture = {
      m, c in
      m.db.recordMeasurements(
        year: m.year, engine: m.engine, keys: m.keys, serial: m.serial, confirmed: true,
        control: c)
    },
    runTelemetry: @escaping @Sendable (Bool, MonitorControl) -> VehicleCapture = { serial, control in
      monitorCapture(serial: serial, confirmed: true, control: control)
    },
    runTelemetry29: @escaping @Sendable (Bool, MonitorControl) -> VehicleCapture = { serial, control in
      telemetry29Capture(serial: serial, confirmed: true, control: control)
    },
    runParking: @escaping DS2Runner = { log, year, engine, serial, control in
      gatewayCapture(log: log, year: year, engine: engine, serial: serial, confirmed: true, control: control)
    },
    runHeater: @escaping DS2Runner = { log, year, engine, serial, control in
      heaterCapture(log: log, year: year, engine: engine, serial: serial, confirmed: true, control: control)
    },
    runBody: @escaping DS2Runner = {
      log, year, engine, serial, control in
      bodyCapture(log: log, year: year, engine: engine, serial: serial, confirmed: true, control: control)
    },
    runFreeze: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      freezeCapture(serial: serial, confirmed: true, control: control)
    },
    runCalibration: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      calibrationCapture(serial: serial, confirmed: true, control: control)
    },
    runEmissions: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      emissionsCapture(serial: serial, confirmed: true, control: control)
    },
    runReadiness29: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      readiness29Capture(serial: serial, confirmed: true, control: control)
    },
    runFault29: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      fault29Capture(serial: serial, confirmed: true, control: control)
    },
    runCal29: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      cal29Capture(serial: serial, confirmed: true, control: control)
    },
    runFreeze29: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      freeze29Capture(serial: serial, confirmed: true, control: control)
    },
    runVin29: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      vin29Capture(serial: serial, confirmed: true, control: control)
    },
    runIdentification: @escaping @Sendable (Bool, SurveyControl) -> VehicleCapture = {
      serial, control in
      vehicleSearch(serial: serial, confirmed: true, control: control)
    },
    runAddress: @escaping SurveyRunner = { year, engine, serial, control in
      addressCapture(year: year, engine: engine, serial: serial, confirmed: true, control: control)
    },
    runInspection: @escaping SurveyRunner = { year, engine, serial, control in
      inspectionCapture(year: year, engine: engine, serial: serial, confirmed: true, control: control)
    },
    runMedia: @escaping SurveyRunner = { year, engine, serial, control in
      mediaCapture(year: year, engine: engine, serial: serial, confirmed: true, control: control)
    },
    runDashboard: @escaping @Sendable (SurveyControl) -> VehicleCapture = {
      dashboardCapture(confirmed: true, control: $0)
    },
    runWatch: @escaping @Sendable (SurveyControl) -> VehicleCapture = {
      activityCapture(confirmed: true, control: $0)
    },
    runProtocol: @escaping @Sendable (SurveyControl) -> VehicleCapture = {
      protocolCapture(confirmed: true, control: $0)
    },
    runStrategy: @escaping @Sendable (UInt16, String, SurveyControl) -> VehicleCapture = {
      strategyCapture(year: $0, engine: $1, confirmed: true, control: $2)
    },
    runSurvey: @escaping SurveyRunner = { year, engine, serial, control in
      surveyCapture(year: year, engine: engine, serial: serial, confirmed: true, control: control)
    }
  ) {
    guard !busy && !adapterActive && (!action.replacesSession || unsavedLog == nil) else { return }
    if action == .dashboard && (powerPending || importing || closing || route != .ms29 || measurement != nil) {
      notice = "Wait for the current operation to finish before recording the dashboard."
      return
    }
    if action.serialDiagnostic && (!serial || requestID != nil || !action.supports(profile)) {
      notice = "Review the selected profile and USB serial operation in USB devices."
      return
    }
    if action.scansModules && action.routes(year: profile.year).isEmpty {
      notice = action.unsupportedYear
      return
    }
    if let measurement {
      guard action == .monitor, requestID == measurement.requestID, serial == measurement.serial,
        stillCurrent(measurement)
      else {
        notice = "The measurement or session changed. Review the recording again."
        return
      }
    }
    if action == .timeline {
      if requestID == nil { recordBoth(serial: serial) }
      return
    }
    let reference = action.usesDS2 ? originalLog : nil
    guard !action.usesDS2 || serialReview(action) != nil else {
      notice = "Open a matching independent pin 8 recording with identification and fault memory first."
      return
    }
    if let requestID {
      refreshRequest()
      guard let request, request.id == requestID, !request.shared, requestedCapture == nil,
        !request.usesSharedTransport || (measurement == nil && serial == transportSerial),
        !action.usesDS2 || ds2Approval?.currentScan(in: self, serial: serial) == action,
        request.scanAction == action
          || (request.measurement != nil && action == .monitor
            && measurement.map(stillCurrent) == true)
      else {
        notice = "This request is no longer available."
        return
      }
      scanningFor = requestID
    }
    busy = true
    let year = profile.year
    let engine = profile.engine
    let survey = action.usesSurveyControl ? SurveyControl() : nil
    let recording = action.recordsObd ? MonitorControl() : nil
    let obdMonitor = action.recordsObd && measurement == nil
    let initialRevision = captureRevision
    activeMeasurement = measurement
    activeMonitor = recording
    if recording != nil {
      if obdMonitor { monitorMode = action.usesExtendedObd ? .obd29 : .obd11 }
      pendingReadings = []
      focusMeasurement = nil
      page = .signals
    }
    let serialControl = action.usesDS2 ? SurveyControl() : nil
    activeDS2 = serialControl
    if action == .dashboard {
      page = .reader
      displayMarks = 0
      lastMarkStep = nil
    }
    if survey != nil { surveyAction = action }
    activeSurvey = survey
    surveyActivity = []
    surveyStep = 0
    stopping = false
    adapterActive = true
    let label =
      measurement.map { "Record SDD · " + $0.label }
      ?? action.label
    usb = label + "…"
    Task {
      defer {
        busy = false
        adapterActive = false
        activeMonitor = nil
        activeMeasurement = nil
        activeDS2 = nil
        activeSurvey = nil
        scanningFor = nil
      }
      let (report, log) = await Task.detached {
        let header = [label, Date().ISO8601Format(), describeAdapter()]
        func responses(_ result: VehicleCapture) -> (String, String) {
          let saved = annotateScan(
            log: result.log, note: result.note, operation: action.rawValue, year: year)
          return ((header + [result.note]).joined(separator: "\n"), saved)
        }
        if let reference, let serialControl {
          let read = action == .body ? runBody : action == .heater ? runHeater : runParking
          let result = read(reference, year, engine, serial, serialControl)
          return ((header + [result.note]).joined(separator: "\n"), result.log)
        }
        if action == .bench {
          return ((header + [mongooseBench(confirmed: true)]).joined(separator: "\n"), "")
        }
        if let recording {
          if let measurement {
            let result = runMeasurement(measurement, recording)
            return ((header + [result.note]).joined(separator: "\n"), result.log)
          }
          let read = action == .telemetry29 ? runTelemetry29 : runTelemetry
          return responses(read(serial, recording))
        }
        if let survey {
          if action.serialDiagnostic {
            let value = action == .dashboard ? runDashboard(survey)
              : action == .hsWatch ? runWatch(survey)
              : action == .hsIds ? runStrategy(year, engine, survey) : runProtocol(survey)
            return ((header + [value.note]).joined(separator: "\n"), value.log)
          }
          if action == .freeze { return responses(runFreeze(serial, survey)) }
          if action == .calibration { return responses(runCalibration(serial, survey)) }
          if action == .obd29 { return responses(runEmissions(serial, survey)) }
          if action == .readiness29 { return responses(runReadiness29(serial, survey)) }
          if action == .fault29 { return responses(runFault29(serial, survey)) }
          if action == .freeze29 { return responses(runFreeze29(serial, survey)) }
          if action == .cal29 { return responses(runCal29(serial, survey)) }
          if action == .vin29 { return responses(runVin29(serial, survey)) }
          if action == .identify { return responses(runIdentification(serial, survey)) }
          if action == .address { return responses(runAddress(year, engine, serial, survey)) }
          let run = action == .inspection ? runInspection : action == .media ? runMedia : runSurvey
          return responses(run(year, engine, serial, survey))
        }
        let result = jlrCapture(
          operation: (serial ? "cdc-" : "") + action.operation(route), confirmed: true)
        return responses(result)
      }.value
      usb = report
      if !log.isEmpty {
        let rawLog = action == .listen || action == .protocolCheck || action == .hsWatch || action == .dashboard
        var result = await Task.detached { inspectLog(log: log, raw: rawLog) }.value
        let boundRequest = measurement != nil || action.usesDS2 || obdMonitor || action == .address || action == .calibration || action.usesExtendedObd
        if boundRequest, requestID != nil { refreshRequest() }
        var savedLog = log
        if action == .dashboard {
          if result.packets.isEmpty {
            notice = "No dashboard frames received. The previous session is unchanged. See USB devices for details."
            return
          }
          if stopping && !result.truncated {
            savedLog += "\n# result Incomplete session · Stopped by operator\n"
            result = await Task.detached { [savedLog] in inspectLog(log: savedLog, raw: true) }.value
            usb = "Incomplete session · Stopped by operator\n" + report
          }
        }
        if action.usesDS2 && (stopping || Self.warning(in: report) != nil) {
          // A stop can race the final USB cleanup or the detached decoder.
          if stopping && !usb.contains("Incomplete session") {
            usb = "Incomplete session · Stopped by operator\n" + report
          }
          if let end = log.firstIndex(of: "\n") {
            let header = log[..<end].replacingOccurrences(of: #""origin":"recording""#, with: #""origin":"incomplete""#)
            savedLog = header + String(log[end...])
            result = inspectLog(log: savedLog, raw: false)
          }
        }
        if (action.usesSurveyControl || obdMonitor) && stopping && result.scanOutcome?.operatorStop != true,
          log.hasPrefix("# rr-scan-v1 "),
          let frames = log.split(separator: "\n", maxSplits: 1).last, frames.first == "("
        {
          // Stop may arrive after USB cleanup while the reply is being decoded.
          usb = "Incomplete session · Stopped by operator\n" + report
          savedLog = annotateScan(log: String(frames), note: usb, operation: action.rawValue, year: year)
          result = await Task.detached { [savedLog] in inspectLog(log: savedLog, raw: false) }.value
        }
        if initialRevision != captureRevision && (action == .vin29 || (boundRequest && requestID != nil)) {
          if let requestID { decline(requestID) }
          notice = "The open session changed. The recording was discarded."
          return
        }
        // An OBD recording only confirms MAP and MAF after the final scale
        // and mask checks. Keep the replay result even if the live queue is fuller.
        if let recording, !obdMonitor {
          pendingReadings.append(contentsOf: recording.drain())
          result.samples = pendingReadings
        }
        if action == .hsWatch, !stopping, !result.truncated,
          let block = result.configurationBroadcasts.first(where: { $0.source == "hs0 17D1FFF0" }) {
          usb = "Repeated VIN fragments · \(block.vehicle) candidate · \(block.coverage)\n"
            + "See Configuration for details. Selected profile unchanged.\n" + usb
        }
        adopt(result, rawMode: rawLog, log: savedLog, journal: usb)
        sessionJournal = usb
        if action.identifiesVehicle {
          // A log opened from disk must never change the selected profile.
          let validVIN = action != .vin29 || (vin29Log(log: savedLog)
            && (requestID == nil || (request?.id == requestID && request?.vin29 == true && transportSerial == serial)))
          if let matched = result.vinSearch?.profile, !stopping, validVIN,
            result.scanOutcome?.operation == action.rawValue, let number = result.vins.first, result.vins.count == 1
          {
            // Finish the read before changing the profile. A deliberate profile
            // change after this result must still revoke the pending share.
            if action == .vin29 { scanningFor = nil }
            monitorKey = nil
            profile = matched
            vin = number
          } else {
            vin = ""
            if sourceIndex.identity != nil {
              sourceIndex.identity = nil
              sourceIndex.warnings.append("VIN search unconfirmed")
            }
            if let requestID { decline(requestID) }
            notice = "VIN search unconfirmed. The selected profile is unchanged. Check the adapter output."
          }
          page = .reader
        } else if recording != nil {
          page = .signals
        } else if action == .fault29 {
          page = .faults
        } else if action == .obd29 {
          page = result.samples.isEmpty ? .reader : .signals
        } else if action == .readiness29 {
          page = .reader
          if result.readiness.isEmpty { notice = ReadinessSource.incomplete }
        } else if action == .calibration || action == .cal29 {
          page = .reader
          if result.calibrations.isEmpty {
            notice = CalibrationSource.incomplete
          }
        } else if action == .freeze || action == .freeze29 {
          page = result.obdFrames.isEmpty ? .systems : .faults
          if result.obdFrames.isEmpty {
            notice = "No OBD freeze frame decoded. Check the packets and adapter output."
          }
        } else if action == .body {
          page = .reader
          if result.bodyMemory == nil {
            notice = "No complete body fault read. Check the packets and adapter output."
          }
        } else if action.scansModules || action == .uds || action == .scan || action.usesDS2 {
          page = .systems
        }
        if let requestID, request?.id == requestID {
          if action.usesDS2 {
            refreshRequest()
            guard request?.id == requestID, request?.scanAction == action, !stopping,
              captureWarning == nil, year == profile.year, engine == profile.engine,
              serial == transportSerial, let reference,
              ds2ResultMatches(reference: reference, log: savedLog, action: action.rawValue, year: year, engine: engine)
            else {
              if request?.id == requestID { decline(requestID) }
              notice = "DS2 result incomplete or different from the approved read. The log stays on this Mac."
              return
            }
          } else if action == .address {
            refreshRequest()
            guard request?.id == requestID, request?.address == true, !stopping,
              year == profile.year, engine == profile.engine, serial == transportSerial,
              vehicleMatches, result.scanOutcome?.operation == "address",
              !result.addressResults.isEmpty, addressLog(log: savedLog)
            else {
              if request?.id == requestID { decline(requestID) }
              notice = "Address scan incomplete or request changed. Results stay on this Mac."
              return
            }
          } else if let measurement {
            refreshRequest()
            guard request?.id == requestID, request?.measurement != nil,
              year == profile.year, engine == profile.engine, sdd === measurement.db,
              measurement.db.matchesMeasurement(year: year, engine: engine, keys: measurement.keys, log: savedLog)
            else {
              if request?.id == requestID { decline(requestID) }
              notice = "The recording could not be matched to the approved measurements. It stays on this Mac."
              return
            }
          } else if action == .vin29 {
            guard request?.vin29 == true, !stopping, vehicleMatches, serial == transportSerial,
              result.vins == [vin], vin29Log(log: savedLog)
            else {
              decline(requestID)
              return
            }
          } else if action.readsObd || obdMonitor {
            refreshRequest()
            let valid: Bool
            if action == .cal29 {
              valid = serial == transportSerial && !result.calibrations.isEmpty
                && cal29Log(log: savedLog)
            } else if action == .freeze29 {
              valid = serial == transportSerial && freeze29Log(log: savedLog)
            } else if action == .fault29 {
              valid = serial == transportSerial && fault29Log(log: savedLog)
            } else if action == .obd29 {
              valid = serial == transportSerial && emissionsLog(log: savedLog)
            } else if action == .readiness29 {
              valid = serial == transportSerial && !result.readiness.isEmpty
                && readiness29Log(log: savedLog)
            } else if action == .calibration {
              valid = serial == transportSerial && !result.calibrations.isEmpty
                && calibrationLog(log: savedLog)
            } else if action == .telemetry29 {
              valid = serial == transportSerial && telemetry29Log(log: savedLog)
            } else if obdMonitor {
              valid = serial == transportSerial && telemetryLog(log: savedLog)
            } else {
              valid = freezeLog(log: savedLog)
            }
            guard request?.id == requestID, request?.scanAction == action, !stopping,
              year == profile.year, engine == profile.engine, valid
            else {
              if request?.id == requestID { decline(requestID) }
              notice = "The OBD read or request changed or was incomplete. Results stay on this Mac."
              return
            }
          }
          requestedCapture = captureRevision
          if !action.usesExtendedObd {
            page = action == .address ? .systems : obdMonitor ? .signals : .reader
          }
        }
      } else if action.replacesSession {
        if let requestID {
          decline(requestID)
          notice = "No new data to share. Review USB devices for details."
        }
        if action.identifiesVehicle {
          vin = ""
          notice = "No VIN data. The previous session and selected profile are unchanged. Check USB devices."
          page = .adapter
        }
        if action == .dashboard {
          notice = "No dashboard recording. The previous session is unchanged. See USB devices for details."
        }
        if recording != nil { page = .adapter }
        usb += "\nNo data captured. The open session is unchanged."
      }
    }
  }
  func adopt(
    _ result: Analysis, rawMode: Bool, url: URL? = nil, log: String? = nil, synthetic: Bool = false,
    sourceText: String? = nil, passive: String = "", journal: String = ""
  ) {
    if let request, requestedCapture != nil || request.timeline { decline(request.id) }
    clearSearchVIN()
    originalLog = log ?? sourceText
    if !rawMode, let operation = result.scanOutcome?.operation,
      operation == "telemetry29" || operation == "obd29" { monitorMode = .obd29 }
    if !rawMode, result.scanOutcome?.operation == "monitor" { monitorMode = .obd11 }
    if !rawMode, result.scanOutcome?.operation == "measurement", sdd != nil, !result.samples.isEmpty {
      monitorMode = .sdd
    }
    fault29Coverage = nil
    if !rawMode, result.scanOutcome?.operation == "fault29" {
      let text = originalLog.flatMap { $0.utf8.count <= 131_072 ? fault29Summary(log: $0) : nil }
      fault29Coverage = text.flatMap { $0.isEmpty ? nil : $0 } ?? Self.fault29Incomplete
    }
    sourceIndex = SourceIndex(result)
    sessionJournal = result.scanOutcome == nil ? "" : result.events.first ?? ""
    focusFaultSource = nil
    focusSnapshotCode = nil
    focusSystem = nil
    focusMeasurement = nil
    pendingReadings = []
    raw = rawMode
    example = synthetic
    counts = result.packets.reduce(into: [:]) { $0[$1.source, default: 0] += 1 }
    selectedSource = counts.keys.sorted().first ?? ""
    captureURL = url
    unsavedLog = log
    if let folder = recordingDirectory, let log, !log.isEmpty, !synthetic, url == nil {
      do {
        let saved = try RecordFiles.session(in: folder, raw: rawMode ? log : passive,
          responses: rawMode ? "" : log, journal: journal)
        captureURL = saved.appendingPathComponent(rawMode ? "CAN.log" : "Responses.log")
        unsavedLog = nil
      } catch {
        notice = "Could not save this session automatically. The open recording is still in memory. " + error.localizedDescription
      }
    }
    input = captureURL?.lastPathComponent ?? (rawMode ? "Raw CAN · unsaved" : "Responses · unsaved")
    capture = result
    captureRevision = UUID()
  }
  func scan() {
    busy = true
    Task {
      usb = await Task.detached { usbInventory() }.value
      busy = false
    }
  }
  nonisolated static func captureText(_ url: URL) throws -> String {
    let file = try FileHandle(forReadingFrom: url)
    defer { try? file.close() }
    let bytes = try file.read(upToCount: 8_388_609) ?? Data()
    guard bytes.count <= 8_388_608, let text = String(data: bytes, encoding: .utf8) else {
      throw CaptureFileError()
    }
    return text
  }
  private struct CaptureFileError: LocalizedError {
    var errorDescription: String? { "Select a UTF-8 capture up to 8 MiB." }
  }
  func read(_ url: URL, rawMode: Bool = false) {
    guard !busy && unsavedLog == nil else { return }
    busy = true
    Task {
      defer { busy = false }
      do {
        let str = try Self.captureText(url)
        // The discovery filter also admits normal broadcast traffic.
        let rawMode = rawMode || str.hasPrefix("# rr-obd-probe-v1\n") || str.hasPrefix("# rr-hs-watch-v1\n")
          || str.hasPrefix("# rr-dashboard-v1\n")
        let db = sdd
        let result = await Task.detached {
          if !rawMode, str.hasPrefix("# rr-scan-v1 "), let db {
            return db.reopenMeasurement(log: str)
          }
          return inspectLog(log: str, raw: rawMode)
        }.value
        adopt(result, rawMode: rawMode, url: url, sourceText: str)
      } catch { notice = error.localizedDescription }
    }
  }
  func open(rawMode: Bool = false) {
    let p = NSOpenPanel()
    p.canChooseDirectories = false
    if p.runModal() == .OK, let url = p.url { read(url, rawMode: rawMode) }
  }
  var fileName: String { example ? "Synthetic example" : input }
  func exportTrace(_ a: Analysis) {
    let readings = a.calendarLines + a.readinessLines + a.calibrationLines
    save(
      ([
        "RR DIAGNOSTICS / \(fileName) · \(raw ? "Raw CAN":"Diagnostic responses")",
        "Verify addressing and DTC format before interpreting.", "VINs \(a.vins)",
        "Malformed \(a.damaged) · unsupported \(a.skipped) · sequence gaps \(a.sequenceGaps)",
      ]
        + readings + a.partLines + a.coverageLines + (a.bodyMemory?.reportLines ?? [])
        + a.events.filter { $0.contains("Marker ") || $0.contains("Clip end") }
        + a.markers.flatMap { m in m.differences.map { "Marker \(m.number) · " + $0 } }
        + a.udsSources.map { $0.source + "  " + $0.evidence }
        + a.packets.map { packet in
          let hex = packet.bytes.map { String(format: "%02X", $0) }.joined()
          let stamp = packet.time < 0 ? "Untimed" : String(packet.time)
          return
            "\(stamp)  \(packet.source)  \(hex)  \(packet.description ?? "Uninterpreted")"
        }).joined(separator: "\n"), "Decoded.txt")
  }
}

extension UdsSource {
  var evidence: String {
    var parts = [String]()
    if let moduleCandidate { parts.append(moduleCandidate + " candidate") }
    if vinReply { parts.append("VIN reply") }
    if let count = lastRecordCount, let mask = statusAvailability {
      parts.append(
        "Last fault reply · \(count) " + (count == 1 ? "record" : "records")
          + String(format: " · status mask %02X", mask))
    } else {
      parts.append("No decoded fault reply")
    }
    if let lastNegative { parts.append("Last negative · " + lastNegative) }
    return parts.joined(separator: "   /   ")
  }
}

extension Session {
  func stopTimeline() {
    activeTimeline?.stop()
    stopping = true
  }
  func markEvent() {
    guard let activeTimeline else { return }
    if activeTimeline.mark() { timelineProgress = activeTimeline.progress() }
  }
  func timelineStart(_ id: UInt64) -> TimelineStart? {
    refreshRequest()
    guard let r = request, r.timeline, r.id == id, !r.shared, requestedCapture == nil,
      timelineShare == nil, !busy, !adapterActive, [15, 60, 180].contains(timelineSeconds)
    else { return nil }
    return TimelineStart(
      id: id, code: r.code, revision: captureRevision, seconds: timelineSeconds, serial: transportSerial)
  }
  private func clearTimelineShare() {
    sendTimeline = nil
    timelineShare = nil
  }
  func shareTimeline(_ review: TimelineShare) {
    refreshRequest()
    guard let r = request, r.timeline, !r.shared,
      r.id == review.start.id, r.code == review.start.code, review.start.revision == captureRevision,
      timelineShare?.id == review.id, !busy, !adapterActive, let sendTimeline,
      sendTimeline(relay, r.id)
    else {
      notice = "This recording or request changed. Nothing was shared."
      return
    }
    clearTimelineShare()
    refreshRequest()
  }
  static func recordingFolder() -> URL? {
    let picker = NSOpenPanel()
    picker.canChooseFiles = false
    picker.canChooseDirectories = true
    picker.canCreateDirectories = true
    picker.message =
      "Choose a local folder. RR Diagnostics creates a new private subfolder for the clips and session report."
    picker.prompt = "Start recording"
    return picker.runModal() == .OK ? picker.url : nil
  }
  typealias TimelineRunner = @Sendable (String, UInt16, Bool, TimelineControl) -> String
  typealias TimelineDelivery = (TimelineInfo, (AppRelay, UInt64) -> Bool)
  func recordBoth(
    serial: Bool, approved: TimelineStart? = nil,
    chooseFolder: @MainActor () -> URL? = { Session.recordingFolder() },
    run: @escaping TimelineRunner = { path, seconds, serial, control in
      recordNetworks(folder: path, seconds: seconds, serial: serial, confirmed: true, control: control)
    },
    delivery: @escaping (TimelineControl) -> TimelineDelivery? = { control in
      guard let review = control.takeReview() else { return nil }
      return (review.info(), { relay, id in
        relay.shareTimeline(id: id, confirmed: true, review: review)
      })
    }
  ) {
    let seconds = timelineSeconds
    let revision = captureRevision
    func current() -> Bool {
      guard !busy, !adapterActive, transportSerial == serial, timelineSeconds == seconds,
        revision == captureRevision
      else { return false }
      guard let approved else { return true }
      return timelineStart(approved.id) == approved
    }
    guard current() else {
      notice = "The setup or request changed. Review the recording again."
      return
    }
    guard let base = chooseFolder() else { return }
    // NSOpenPanel runs a nested event loop. Recheck the request and all local choices.
    guard current() else {
      notice = "The setup or request changed. Review the recording again."
      return
    }
    let url = base.appendingPathComponent("RR-" + UUID().uuidString, isDirectory: true)
    let control = TimelineControl()
    if let approved {
      guard control.enableReview(id: approved.id) else {
        notice = "Cannot prepare this recording for review."
        return
      }
      scanningFor = approved.id
    } else if let timelineShare {
      decline(timelineShare.start.id)
    }
    timelineFolder = nil
    timelineProgress = control.progress()
    activeTimeline = control
    stopping = false
    busy = true
    adapterActive = true
    usb = "Opening HS and MS channels…"
    Task {
      let result = await Task.detached {
        run(url.path, seconds, serial, control)
      }.value
      timelineProgress = control.progress()
      activeTimeline = nil
      scanningFor = nil
      if FileManager.default.fileExists(atPath: url.path) { timelineFolder = url }
      usb = result
      busy = false
      adapterActive = false
      stopping = false
      guard let approved else { return }
      refreshRequest()
      guard let r = request, r.id == approved.id, r.code == approved.code, r.timeline,
        !r.shared, approved.revision == captureRevision
      else { return }
      guard let (info, send) = delivery(control) else {
        decline(r.id)
        notice = "No recording is available to share. Review the output in USB devices."
        return
      }
      sendTimeline = send
      timelineShare = TimelineShare(start: approved, info: info, folder: url)
    }
  }
  func openClip() {
    guard let timelineFolder, !busy, unsavedLog == nil else { return }
    let picker = NSOpenPanel()
    picker.directoryURL = timelineFolder
    picker.canChooseDirectories = false
    picker.prompt = "Open raw clip"
    guard picker.runModal() == .OK, let url = picker.url else { return }
    page = .reader
    read(url, rawMode: true)
  }
}

extension Session {
  var moduleSources: [String] {
    guard !example, captureURL != nil, unsavedLog == nil else { return [] }
    return sourceIndex.uds.keys.filter { cleanUDSSource($0) }.sorted()
  }

  func requestedRead(_ id: UInt64) -> ReadApproval? {
    guard let r = request, r.id == id, !r.shared, let source = focusSystem,
      requestedCapture == nil, ["parts", "archive"].contains(r.moduleRead)
    else { return nil }
    return reviewRead(r.moduleRead == "parts" ? .parts(source) : .archive(source), requestID: id)
  }

  func reviewRead(_ target: ModuleRead, requestID: UInt64? = nil) -> ReadApproval? {
    guard !busy, !adapterActive, !example, captureURL != nil, unsavedLog == nil,
      let originalLog, cleanUDSSource(target.source)
    else { return nil }
    let details: String
    switch target {
    case .archive(let source), .parts(let source):
      if let requestID {
        guard page == .assistant, let r = request, r.id == requestID, !r.shared,
          requestedCapture == nil else { return nil }
        if case .parts = target {
          guard r.moduleRead == "parts" else { return nil }
        } else if r.moduleRead != "archive" { return nil }
      } else if page != .systems { return nil }
      guard focusSystem == source,
        sourceIndex.parts[source]?.contains(where: { $0.conflict }) != true
      else { return nil }
      if case .archive = target {
        details = archiveReview(log: originalLog, source: source)
      } else {
        details = moduleReview(log: originalLog, source: source)
      }
    case .snapshot(let fault), .extended(let fault):
      guard requestID == nil, page == .faults, fault.service == 0x59, capture?.faults.contains(fault) == true,
        focusFaultSource == nil || focusFaultSource == fault.source
      else { return nil }
      if case .extended = target {
        details = extendedReview(log: originalLog, source: fault.source, code: fault.code)
      } else {
        details = snapshotReview(log: originalLog, source: fault.source, code: fault.code)
      }
    }
    guard !details.isEmpty else { return nil }
    return ReadApproval(
      target: target, revision: captureRevision, year: profile.year, engine: profile.engine,
      serial: transportSerial, details: details, requestID: requestID, referenceURL: captureURL)
  }

  func stopRead() {
    activeRead?.stop()
    stopping = true
  }

  func stillCurrent(_ approved: ReadApproval) -> Bool {
    approved.revision == captureRevision && approved.year == profile.year
      && approved.engine == profile.engine && approved.serial == transportSerial
      && approved.referenceURL == captureURL
      && reviewRead(approved.target, requestID: approved.requestID)?.details == approved.details
  }

  typealias ModuleRunner = @Sendable (String, String, String, Bool, SurveyControl) -> VehicleCapture

  func readModule(_ approved: ReadApproval, run: ModuleRunner? = nil) {
    if approved.requestID != nil { refreshRequest() }
    guard stillCurrent(approved), let originalLog, let vin = capture?.vins.first else {
      notice = "The target or session changed. Review the request again."
      return
    }
    let control = SurveyControl()
    let source = approved.target.source
    let label = approved.target.label
    let action = request?.moduleRead ?? ""
    scanningFor = approved.requestID
    activeRead = control
    stopping = false
    busy = true
    adapterActive = true
    usb = label + " · reading " + source + "…"
    Task {
      defer {
        scanningFor = nil
        if let id = approved.requestID, request?.id == id, requestedCapture == nil {
          decline(id)
        }
        activeRead = nil
        adapterActive = false
        busy = false
        stopping = false
      }
      let (report, log) = await Task.detached {
        if let run {
          let result = run(originalLog, source, action, approved.serial, control)
          return (result.note, result.log)
        }
        let header = [
          label + " · " + source, Date().ISO8601Format(), usbDescriptors(id: "18E1:0104"),
        ]
        let result: VehicleCapture
        switch approved.target {
        case .archive:
          result = archiveCapture(
            log: originalLog, source: source, serial: approved.serial, confirmed: true, control: control)
        case .parts:
          result = moduleCapture(
            log: originalLog, source: source, serial: approved.serial, confirmed: true, control: control)
        case .extended(let fault):
          result = extendedCapture(
            log: originalLog, source: source, code: fault.code, serial: approved.serial,
            confirmed: true, control: control)
        case .snapshot(let fault):
          result = snapshotCapture(
            log: originalLog, source: source, code: fault.code, serial: approved.serial,
            confirmed: true, control: control)
        }
        return ((header + [result.note]).joined(separator: "\n"), result.log)
      }.value
      usb = report
      guard !log.isEmpty else {
        notice = "No response log. The current session is unchanged. Check USB devices for details."
        return
      }
      let linked = approved.requestID != nil
      let (result, matches) = await Task.detached {
        (inspectLog(log: log, raw: false), linked && matchesModuleRead(
          log: log, action: action, source: source, vin: vin))
      }.value
      if linked { refreshRequest() }
      let allow = matches && !stopping && request?.id == approved.requestID
        && request?.moduleRead == action && request?.shared == false
        && profile.year == approved.year && profile.engine == approved.engine
        && captureURL == approved.referenceURL && captureRevision == approved.revision
        && approved.serial == transportSerial && focusSystem == source
      adopt(result, rawMode: false, log: log)
      sessionJournal = report
      page = .systems
      switch approved.target {
      case .archive:
        focusSystem = source
        if result.snapshotCoverage.first(where: { $0.source == source })?.verified != true {
          notice = "Fault collection unconfirmed. Review the recorded replies and adapter output."
        }
      case .parts:
        focusSystem = source
        if result.moduleParts.isEmpty {
          notice = "No part numbers decoded. Check the session report for the ECU response."
        }
      case .snapshot(let fault), .extended(let fault):
        focusSystem = source
        if result.faults.contains(where: {
          $0.service == 0x59 && $0.source == source && $0.code == fault.code
        }) {
          focusFaultSource = source
          focusSnapshotCode = fault.code
          page = .faults
        }
        if case .extended = approved.target {
          let records = result.extendedHistory(source: source, code: fault.code)
          if records.count != 1 || records.first?.matched != true {
            notice = "Extended record unconfirmed. Review the replies and adapter output."
          }
        } else if result.freezeFrames.isEmpty {
          notice = "No stored conditions decoded. See the session report for the ECU response."
        }
      }
      if allow {
        requestedCapture = captureRevision
        page = .assistant
      } else if linked {
        notice = "This read stopped or could not be matched to the approval. The log stays on this Mac."
      }
    }
  }
}
