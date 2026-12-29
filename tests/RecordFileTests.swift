import Darwin
import Foundation

func testRecordFiles() throws {
  let fm = FileManager.default
  let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
  try fm.createDirectory(at: root, withIntermediateDirectories: false)
  defer { try? fm.removeItem(at: root) }
  func reject<T>(_ operation: () throws -> T) {
    do { _ = try operation() } catch { return }
    preconditionFailure("Unsafe archive file operation was accepted")
  }
  func check(_ url: URL, _ bytes: Data) throws {
    let attributes = try fm.attributesOfItem(atPath: url.path)
    precondition((attributes[.posixPermissions] as? NSNumber)?.intValue == 0o600)
    let contents = try RecordFiles.read(url, limit: bytes.count)
    precondition(contents == bytes)
  }
  func names(_ url: URL) throws -> Set<String> {
    Set(try fm.contentsOfDirectory(atPath: url.path))
  }

  let id = UUID()
  let first = Data([0, 0xff, 0x80, 0, 1, 2])
  let second = Data("line\r\n".utf8)
  let blob = try RecordFiles.store(first, in: root, id: id)
  precondition(blob.lastPathComponent == "RR-" + id.uuidString + ".rrarchive")
  try check(blob, first)
  reject { try RecordFiles.read(blob, limit: first.count - 1) }
  reject { try RecordFiles.read(blob, limit: 0) }
  reject { try RecordFiles.read(root, limit: 100) }
  reject { try RecordFiles.store(second, in: root, id: id) }
  try check(blob, first)

  let pair = try RecordFiles.extract(summary: first, recording: second, raw: false, in: root, id: id)
  let permissions = try fm.attributesOfItem(atPath: pair.path)[.posixPermissions] as? NSNumber
  precondition(permissions?.intValue == 0o700)
  let files = try names(pair)
  precondition(files == ["Summary.xml", "Responses.log"])
  let summary = pair.appendingPathComponent("Summary.xml")
  let responses = pair.appendingPathComponent("Responses.log")
  let before = try names(root)
  reject { try RecordFiles.extract(summary: second, recording: first, raw: false, in: root, id: id) }
  let after = try names(root)
  precondition(before == after && after.count == 2)
  try check(summary, first)
  try check(responses, second)
  let solo = try RecordFiles.extract(summary: first, recording: Data(), raw: false, in: root, id: UUID())
  let soloFiles = try names(solo)
  precondition(soloFiles == ["Summary.xml"])
  try check(solo.appendingPathComponent("Summary.xml"), first)

  let linkID = UUID()
  let fileLink = root.appendingPathComponent("RR-" + linkID.uuidString + ".rrarchive")
  let directoryLink = root.appendingPathComponent("RR-" + linkID.uuidString)
  try fm.createSymbolicLink(at: fileLink, withDestinationURL: summary)
  try fm.createSymbolicLink(at: directoryLink, withDestinationURL: pair)
  reject { try RecordFiles.read(fileLink, limit: 1024) }
  reject { try RecordFiles.store(second, in: root, id: linkID) }
  reject { try RecordFiles.extract(summary: second, recording: first, raw: true, in: root, id: linkID) }
  reject { try RecordFiles.store(second, in: directoryLink, id: UUID()) }
  reject { try RecordFiles.extract(summary: second, recording: first, raw: true, in: directoryLink, id: UUID()) }
  _ = try fm.destinationOfSymbolicLink(atPath: fileLink.path)
  _ = try fm.destinationOfSymbolicLink(atPath: directoryLink.path)
  try check(summary, first)
  try check(responses, second)
  let stillPresent = try names(pair)
  precondition(stillPresent == files)

  let fifo = root.appendingPathComponent("pipe")
  precondition(mkfifo(fifo.path, 0o600) == 0)
  reject { try RecordFiles.read(fifo, limit: 1024) }
  let empty = root.appendingPathComponent("Empty")
  try Data().write(to: empty)
  reject { try RecordFiles.read(empty, limit: 1) }
  let stable = try names(root)
  let limit = 8 * 1024 * 1024
  let large = Data(repeating: 0xda, count: limit + 1)
  reject { try RecordFiles.extract(summary: Data(), recording: Data(), raw: false, in: root, id: UUID()) }
  reject { try RecordFiles.extract(summary: large, recording: first, raw: false, in: root, id: UUID()) }
  reject { try RecordFiles.extract(summary: first, recording: large, raw: false, in: root, id: UUID()) }
  reject { try RecordFiles.store(Data(), in: root, id: UUID()) }
  reject { try RecordFiles.store(Data(count: 17 * 1024 * 1024 + 1), in: root, id: UUID()) }
  let now = try names(root)
  precondition(stable == now)

  let maximum = Data(large.prefix(limit))
  let raw = try RecordFiles.extract(summary: Data(), recording: maximum, raw: true, in: root, id: UUID())
  let rawFiles = try names(raw)
  precondition(rawFiles == ["CAN.log"])
  try check(raw.appendingPathComponent("CAN.log"), maximum)
  print("Private records · limits, modes, exact bytes, file and directory collisions, symlinks and FIFO passed")
}
