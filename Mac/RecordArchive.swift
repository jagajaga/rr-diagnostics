import CommonCrypto
import CryptoKit
import Foundation

// Only the Mac sees the password or destination. No relay or vehicle operation
// accepts this format. Filenames, paths and executable restoration instructions
// are deliberately absent.
enum RecordIssue: LocalizedError {
  case invalid, password, unlock, mismatch, changed, input(String)
  var errorDescription: String? {
    switch self {
    case .invalid: return "Choose a complete RR Diagnostics archive in a supported format."
    case .password: return "Use at least 12 characters and no more than 1,024 UTF-8 bytes."
    case .unlock: return "Check the password and the archive. Authentication failed."
    case .mismatch: return "The passwords do not match."
    case .changed: return "The selection changed. Review the files again."
    case .input(let detail): return detail
    }
  }
}

struct RecordArchive {
  let summary: Data
  let recording: Data
  let raw: Bool
  let created: Date
  let review: BaselineReview
  static let fileLimit = 8 * 1024 * 1024
  static let archiveLimit = 17 * 1024 * 1024
  private static let magic = Data("RRARCH01".utf8)
  private static let saltSize = 16

  init(summary: Data, digest: String, recording: Data, raw: Bool, created: Date = Date()) throws {
    guard !summary.isEmpty || !recording.isEmpty, !raw || !recording.isEmpty,
      summary.count <= Self.fileLimit, recording.count <= Self.fileLimit else { throw RecordIssue.invalid }
    let review = baselineReview(summary: summary, digest: digest, recording: recording, raw: raw)
    guard review.error.isEmpty else { throw RecordIssue.input(review.error) }
    self.summary = summary
    self.recording = recording
    self.raw = raw
    self.created = created
    self.review = review
  }

  private static func passwordBytes(_ value: String) throws -> Data {
    let normalized = value.precomposedStringWithCanonicalMapping
    guard normalized.trimmingCharacters(in: .whitespacesAndNewlines).count >= 12,
      normalized.utf8.count <= 1024 else { throw RecordIssue.password }
    return Data(normalized.utf8)
  }

  static func checkPassword(_ password: String, repeated: String) throws {
    _ = try passwordBytes(password)
    guard password == repeated else { throw RecordIssue.mismatch }
  }

  private static func key(_ bytes: Data, _ salt: Data) throws -> SymmetricKey {
    var output = [UInt8](repeating: 0, count: 32)
    let status = bytes.withUnsafeBytes { pass in
      salt.withUnsafeBytes { s in
        CCKeyDerivationPBKDF(CCPBKDFAlgorithm(kCCPBKDF2), pass.bindMemory(to: Int8.self).baseAddress,
          bytes.count, s.bindMemory(to: UInt8.self).baseAddress, salt.count,
          CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA256), 600_000, &output, 32)
      }
    }
    guard status == kCCSuccess else { throw RecordIssue.unlock }
    return SymmetricKey(data: output)
  }

  func seal(password: String, repeated: String) throws -> Data {
    try Self.checkPassword(password, repeated: repeated)
    let bytes = try Self.passwordBytes(password)
    let salt = SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) }
    let header = Self.magic + salt
    let key = try Self.key(bytes, salt)
    var plain = Data([raw ? 1 : 0])
    guard (0..<253402300800).contains(created.timeIntervalSince1970) else { throw RecordIssue.invalid }
    let seconds = UInt64(created.timeIntervalSince1970)
    withUnsafeBytes(of: seconds.bigEndian) { plain.append(contentsOf: $0) }
    withUnsafeBytes(of: UInt32(summary.count).bigEndian) { plain.append(contentsOf: $0) }
    plain.append(summary)
    plain.append(recording)
    let box = try AES.GCM.seal(plain, using: key, authenticating: header)
    guard let combined = box.combined else { throw RecordIssue.invalid }
    let result = header + combined
    // Exercise the same recovery path before committing a new archive.
    let verified = try Self.open(result, password: repeated)
    guard verified.raw == raw, verified.summary == summary, verified.recording == recording
    else { throw RecordIssue.invalid }
    return result
  }

  static func open(_ input: Data, password: String) throws -> RecordArchive {
    let start = magic.count + saltSize
    guard input.count > start + 28 + 13, input.count <= archiveLimit, input.starts(with: magic)
    else { throw RecordIssue.invalid }
    let header = input.prefix(start)
    let key = try key(passwordBytes(password), Data(header.suffix(saltSize)))
    let plain: Data
    do {
      let box = try AES.GCM.SealedBox(combined: input.dropFirst(start))
      plain = try AES.GCM.open(box, using: key, authenticating: header)
    } catch { throw RecordIssue.unlock }
    guard plain.count > 13, let flag = plain.first, flag <= 1 else { throw RecordIssue.invalid }
    let seconds = plain.dropFirst().prefix(8).reduce(UInt64(0)) { ($0 << 8) | UInt64($1) }
    let length = plain.dropFirst(9).prefix(4).reduce(0) { ($0 << 8) | Int($1) }
    guard seconds < 253402300800, length <= plain.count - 13 else { throw RecordIssue.invalid }
    let body = plain.dropFirst(13)
    let summary = Data(body.prefix(length))
    let digest = summary.isEmpty ? "" : SHA256.hash(data: summary).map { String(format: "%02x", $0) }.joined()
    return try Self(summary: summary, digest: digest, recording: Data(body.dropFirst(length)),
      raw: flag == 1, created: Date(timeIntervalSince1970: Double(seconds)))
  }

  func extract(in directory: URL) throws -> URL {
    try RecordFiles.extract(summary: summary, recording: recording, raw: raw, in: directory, id: UUID())
  }
}
