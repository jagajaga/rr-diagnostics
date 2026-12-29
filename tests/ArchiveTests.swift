import Foundation

@MainActor func testArchives() throws {
  let fm = FileManager.default
  let root = fm.temporaryDirectory.appendingPathComponent("rr-archive-" + UUID().uuidString)
  try fm.createDirectory(at: root, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: root) }
  func reject<T>(_ operation: () throws -> T) {
    do { _ = try operation() } catch { return }
    preconditionFailure("An invalid archive operation succeeded")
  }
  let xml = try Data(contentsOf: URL(fileURLWithPath: "tests/fixtures/ccf.xml"))
  let log = try String(contentsOfFile: "tests/fixtures/vin29.log", encoding: .utf8)
  let independent = try Data(contentsOf: URL(fileURLWithPath: "tests/fixtures/rrarchive.b64"))
  let reference = try RecordArchive.open(Data(base64Encoded: independent, options: .ignoreUnknownCharacters)!,
    password: "synthetic-cafe\u{301}-archive")
  precondition(reference.summary == xml && reference.recording == Data(log.utf8))
  precondition(reference.created.timeIntervalSince1970 == 1700000000)
  let url = root.appendingPathComponent("source.xml")
  let password = "Private test passphrase " + UUID().uuidString
  try xml.write(to: url)
  let s = Session(loadLibrary: false)
  reject { try ArchiveInput(s, summary: false, recording: false) }
  reject { try ArchiveInput(s, summary: false, recording: true) }
  let report = readConfiguration(path: url.path)
  s.configuration = ConfigurationReview(report: report, synthetic: true, url: url)
  s.adopt(analyze(log: log), rawMode: false, log: log, synthetic: true)
  reject { try ArchiveInput(s, summary: true, recording: false) }
  reject { try ArchiveInput(s, summary: false, recording: true) }
  s.configuration = ConfigurationReview(report: report, url: url)
  s.adopt(analyze(log: log), rawMode: false, log: log)
  let input = try ArchiveInput(s, summary: true, recording: true)
  precondition(input.current(s) && !s.canShare)
  s.busy = true
  precondition(!input.current(s))
  reject { try ArchiveInput(s, summary: true, recording: true) }
  s.busy = false
  let before = try input.prepare()
  precondition(before.review.vehicle == "SALLMAM738A••••••" && before.review.settings == 3)
  precondition(before.review.summaryDigest == report.fingerprint && before.review.recordingDigest.count == 64)
  precondition(before.review.warning.isEmpty)
  reject { try before.seal(password: "short", repeated: "short") }
  reject { try before.seal(password: password, repeated: password + " ") }
  reject { try before.seal(password: String(repeating: " ", count: 40), repeated: String(repeating: " ", count: 40)) }
  let encrypted = try before.seal(password: password, repeated: password)
  precondition(encrypted.range(of: Data("SALLMAM738A".utf8)) == nil)
  precondition(encrypted.range(of: Data(password.utf8)) == nil)
  let other = try before.seal(password: password, repeated: password)
  precondition(encrypted != other)
  let stored = try RecordFiles.store(encrypted, in: root, id: UUID())
  let reopened = try RecordArchive.open(RecordFiles.read(stored, limit: RecordArchive.archiveLimit), password: password)
  precondition(reopened.summary == xml && reopened.recording == Data(log.utf8) && !reopened.raw)
  precondition(reopened.review.recordingDigest == before.review.recordingDigest)
  let extracted = try reopened.extract(in: root)
  let later = try Data(contentsOf: extracted.appendingPathComponent("Summary.xml"))
  let laterLog = try Data(contentsOf: extracted.appendingPathComponent("Responses.log"))
  precondition(later == xml && laterLog == Data(log.utf8))
  let comparison = try ConfigurationPair.load(first: url, digest: report.fingerprint,
    second: extracted.appendingPathComponent("Summary.xml"))
  precondition(comparison.comparison.error.isEmpty && comparison.comparison.changes.isEmpty)
  precondition(input.current(s) && !s.canShare && s.unsavedLog == log)
  precondition(s.configuration.sharingArguments(approved: nil).isEmpty)
  reject { try RecordArchive.open(encrypted, password: password + "!") }
  for index in [0, 10, 25, 45, encrypted.count - 1] {
    var bad = encrypted
    bad[index] ^= 1
    reject { try RecordArchive.open(bad, password: password) }
  }
  reject { try RecordArchive.open(encrypted.dropLast(), password: password) }
  reject { try RecordArchive.open(encrypted + Data([0]), password: password) }
  reject { try RecordArchive.open(Data(count: RecordArchive.archiveLimit + 1), password: password) }
  try (xml + Data([10])).write(to: url)
  reject { try input.prepare() }
  try xml.write(to: url)
  s.configuration = ConfigurationReview(report: report, url: url)
  precondition(!input.current(s))
  let summary = try ArchiveInput(s, summary: true, recording: false)
  let onlyXML = try summary.prepare()
  precondition(onlyXML.recording.isEmpty && !onlyXML.raw && onlyXML.summary == xml)
  let raw = "(0.25) hs0 123#0011\r\n"
  s.adopt(inspectLog(log: raw, raw: true), rawMode: true, log: raw)
  precondition(!summary.current(s))
  reject { try ArchiveInput(s, summary: true, recording: true).prepare() }
  let onlyRaw = try ArchiveInput(s, summary: false, recording: true).prepare()
  let restored = try RecordArchive.open(onlyRaw.seal(password: password, repeated: password), password: password)
  precondition(restored.raw && !restored.review.warning.isEmpty && restored.summary.isEmpty)
  let rawFolder = try restored.extract(in: root)
  let originalRaw = try Data(contentsOf: rawFolder.appendingPathComponent("CAN.log"))
  precondition(originalRaw == Data(raw.utf8))
  print("Archives · independent format, authenticated round trip, rejection, privacy and SDD comparison passed")
}
