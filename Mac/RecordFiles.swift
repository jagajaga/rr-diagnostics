import Darwin
import Foundation

// Only fixed filenames leave this boundary. Archive contents never supply paths.
enum RecordFiles {
  private static let memberLimit = 8 * 1024 * 1024
  private static let archiveLimit = 17 * 1024 * 1024
  private static let openFlags = O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK

  static func read(_ url: URL, limit: Int) throws -> Data {
    guard limit > 0 else { throw CocoaError(.fileReadTooLarge) }
    let file = try openURL(url, directory: false)
    defer { try? file.close() }
    return try contents(file, limit: min(limit, archiveLimit))
  }

  static func store(_ bytes: Data, in directory: URL, id: UUID) throws -> URL {
    guard !bytes.isEmpty, bytes.count <= archiveLimit else { throw CocoaError(.fileWriteInvalidFileName) }
    return try publish([("Archive", bytes)], in: directory, id: id, archive: true)
  }

  static func extract(summary: Data, recording: Data, raw: Bool, in directory: URL, id: UUID) throws -> URL {
    guard summary.count <= memberLimit, recording.count <= memberLimit,
      !summary.isEmpty || !recording.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
    var files: [(String, Data)] = []
    if !summary.isEmpty { files.append(("Summary.xml", summary)) }
    if !recording.isEmpty { files.append((raw ? "CAN.log" : "Responses.log", recording)) }
    return try publish(files, in: directory, id: id, archive: false)
  }

  // Publish only after every byte has been verified. A single directory
  // keeps the passive and diagnostic portions of a connection together.
  static func session(in directory: URL, raw: String, responses: String, journal: String) throws -> URL {
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
      attributes: [.posixPermissions: 0o700])
    let files = [("CAN.log", raw), ("Responses.log", responses), ("Journal.txt", journal)]
      .filter { !$0.1.isEmpty }.map { ($0.0, Data($0.1.utf8)) }
    guard !raw.isEmpty || !responses.isEmpty, files.allSatisfy({ $0.1.count <= memberLimit })
    else { throw CocoaError(.fileWriteInvalidFileName) }
    return try publish(files, in: directory, id: UUID(), archive: false)
  }

  private static func failure() -> POSIXError {
    POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
  }

  private static func openURL(_ url: URL, directory: Bool) throws -> FileHandle {
    guard url.isFileURL, url.path.hasPrefix("/"), !url.path.utf8.contains(0)
    else { throw CocoaError(.fileReadInvalidFileName) }
    let fd = Darwin.open(url.path, O_RDONLY | openFlags | (directory ? O_DIRECTORY : 0))
    guard fd >= 0 else { throw failure() }
    return FileHandle(fileDescriptor: fd, closeOnDealloc: true)
  }

  private static func attributes(_ fd: Int32) throws -> stat {
    var info = stat()
    guard fstat(fd, &info) == 0 else { throw failure() }
    return info
  }

  private static func contents(_ file: FileHandle, limit: Int) throws -> Data {
    let before = try attributes(file.fileDescriptor)
    guard before.st_mode & mode_t(S_IFMT) == mode_t(S_IFREG), before.st_size > 0
    else { throw CocoaError(.fileReadCorruptFile) }
    guard before.st_size <= limit else { throw CocoaError(.fileReadTooLarge) }
    var result = Data()
    while result.count < before.st_size {
      guard let chunk = try file.read(upToCount: Int(before.st_size) - result.count), !chunk.isEmpty
      else { throw CocoaError(.fileReadCorruptFile) }
      result.append(chunk)
    }
    let after = try attributes(file.fileDescriptor)
    guard before.st_size == after.st_size,
      before.st_mtimespec.tv_sec == after.st_mtimespec.tv_sec,
      before.st_mtimespec.tv_nsec == after.st_mtimespec.tv_nsec
    else { throw CocoaError(.fileReadCorruptFile) }
    return result
  }

  private static func matches(_ info: stat, in parent: Int32, name: String) -> Bool {
    var current = stat()
    return fstatat(parent, name, &current, AT_SYMLINK_NOFOLLOW) == 0
      && current.st_dev == info.st_dev && current.st_ino == info.st_ino
  }

  // Verify every file in a fresh private directory before publishing anything.
  // Exclusive rename keeps existing files, folders and symlinks untouched.
  private static func publish(_ files: [(String, Data)], in directory: URL, id: UUID, archive: Bool) throws -> URL {
    let parent = try openURL(directory, directory: true)
    defer { try? parent.close() }
    let base = parent.fileDescriptor
    let final = "RR-" + id.uuidString + (archive ? ".rrarchive" : "")
    let temporary = ".RR-" + UUID().uuidString
    guard mkdirat(base, temporary, 0o700) == 0 else { throw failure() }
    let stage = Darwin.openat(base, temporary, O_RDONLY | O_DIRECTORY | openFlags)
    guard stage >= 0 else { throw failure() }
    defer { Darwin.close(stage) }
    let folder = try attributes(stage)
    var created: [(String, stat)] = []
    var published = false
    defer {
      // Never recursively remove a path or clean a previous export on failure.
      if !published {
        for (name, info) in created where matches(info, in: stage, name: name) {
          unlinkat(stage, name, 0)
        }
      }
      if (!published || archive) && matches(folder, in: base, name: temporary) {
        unlinkat(base, temporary, AT_REMOVEDIR)
      }
    }
    guard folder.st_uid == geteuid(), folder.st_mode & 0o777 == 0o700
    else { throw CocoaError(.fileWriteNoPermission) }
    for (name, data) in files {
      let fd = Darwin.openat(stage, name, O_RDWR | O_CREAT | O_EXCL | openFlags, 0o600)
      guard fd >= 0 else { throw failure() }
      let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
      let info = try attributes(fd)
      created.append((name, info))
      guard info.st_uid == geteuid(), info.st_mode & 0o777 == 0o600
      else { throw CocoaError(.fileWriteNoPermission) }
      try file.write(contentsOf: data)
      try file.synchronize()
      try file.seek(toOffset: 0)
      guard try contents(file, limit: data.count) == data else { throw CocoaError(.fileReadCorruptFile) }
      try file.close()
    }
    guard matches(folder, in: base, name: temporary),
      created.allSatisfy({ matches($0.1, in: stage, name: $0.0) })
    else { throw CocoaError(.fileWriteUnknown) }
    guard renameatx_np(archive ? stage : base, archive ? "Archive" : temporary,
      base, final, UInt32(RENAME_EXCL)) == 0 else { throw failure() }
    published = true
    return directory.appendingPathComponent(final, isDirectory: !archive)
  }
}
