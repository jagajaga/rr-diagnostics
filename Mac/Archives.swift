import SwiftUI
import UniformTypeIdentifiers

struct ArchiveInput {
  let xml: URL?
  let digest: String
  let log: String?
  let raw: Bool
  let revision: UUID
  let summaryID: UUID

  @MainActor init(_ session: Session, summary: Bool, recording: Bool) throws {
    guard !session.busy, !session.adapterActive, summary || recording else { throw RecordIssue.changed }
    revision = session.captureRevision
    summaryID = session.configuration.id
    if summary {
      let c = session.configuration
      guard !c.synthetic, !c.loading, let url = c.url, let report = c.report,
        report.error.isEmpty, report.fingerprint.count == 64 else { throw RecordIssue.changed }
      xml = url
      digest = report.fingerprint
    } else {
      xml = nil
      digest = ""
    }
    log = recording ? session.archiveLog : nil
    guard !recording || log?.isEmpty == false else { throw RecordIssue.changed }
    raw = recording && session.raw
  }

  @MainActor func current(_ session: Session) -> Bool {
    !session.busy && !session.adapterActive && session.captureRevision == revision
      && session.configuration.id == summaryID
  }

  func prepare() throws -> RecordArchive {
    let source = try xml.map { try RecordFiles.read($0, limit: RecordArchive.fileLimit) } ?? Data()
    return try RecordArchive(summary: source, digest: digest,
      recording: log.map { Data($0.utf8) } ?? Data(), raw: raw)
  }
}

struct ArchivesView: View {
  @ObservedObject var s: Session
  @State private var includeSummary = false
  @State private var includeLog = false
  @State private var password = ""
  @State private var repeated = ""
  @State private var source: URL?
  @State private var opened: RecordArchive?
  @State private var output: URL?
  @State private var work: UUID?
  @State private var issue = ""
  private let preview: Bool

  init(s: Session, preview: RecordArchive? = nil) {
    self.s = s
    self.preview = preview != nil
    _opened = State(initialValue: preview)
  }

  private var hasSummary: Bool {
    s.configuration.url != nil && !s.configuration.synthetic && s.configuration.report?.error.isEmpty == true
  }
  private var hasLog: Bool { s.archiveLog?.isEmpty == false }
  private var creating: Bool { source == nil && opened == nil }

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 16) {
        HStack {
          Label(creating ? "Save a new archive" : "Review archive", systemImage: "lock.shield")
            .font(.headline)
          Spacer()
          if !creating { Button("Close") { reset() } }
          Button("Open archive…") { choose() }
        }
        if let opened {
          contents(opened)
        } else {
          if creating { selection }
          credentials
        }
        if work != nil {
          ProgressView("Checking files…").controlSize(.small)
        } else if !issue.isEmpty {
          Text(issue).foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
        } else if let output {
          HStack {
            Label(opened == nil ? "Encrypted archive saved" : "Originals extracted",
              systemImage: "checkmark.circle.fill").foregroundStyle(mint)
            Spacer()
            Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([output]) }
          }.card()
        }
        Text("Archives preserve files for comparison. They cannot restore ECU software or change vehicle settings.")
          .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }.frame(maxWidth: .infinity, alignment: .leading)
    }
    .disabled(work != nil)
    .onDisappear { reset() }
    .onChange(of: s.configuration.id) { _, _ in if creating { reset() } }
    .onChange(of: s.captureRevision) { _, _ in if creating { reset() } }
  }

  private var selection: some View {
    VStack(alignment: .leading, spacing: 13) {
      Text("Choose open records").font(.headline)
      item("Session log", detail: hasLog ? s.fileName : "Open a recording in Session",
        include: $includeLog, available: hasLog, page: .reader)
      Divider()
      item("SDD summary", detail: hasSummary ? s.configuration.url?.lastPathComponent ?? "" :
        "Open a summary in Configuration", include: $includeSummary, available: hasSummary, page: .configuration)
      Text("Two files must report the same full VIN. Save raw CAN and incomplete recordings separately.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }.card()
  }

  private func item(_ title: String, detail: String, include: Binding<Bool>,
    available: Bool, page: Page) -> some View {
    HStack(spacing: 12) {
      Toggle(title, isOn: include).disabled(!available).frame(width: 128, alignment: .leading)
      Text(detail).lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
      Spacer()
      if !available {
        Button("Go to " + page.rawValue) {
          if page == .configuration { s.configurationSource = .summary }
          s.page = page
        }
      }
    }
  }

  private var credentials: some View {
    VStack(alignment: .leading, spacing: 12) {
      if let source {
        Label(source.lastPathComponent, systemImage: "lock.doc").lineLimit(1).truncationMode(.middle)
      } else {
        Text("Protect the originals").font(.headline)
      }
      HStack {
        SecureField("Password", text: $password)
        if creating { SecureField("Repeat password", text: $repeated) }
      }.textFieldStyle(.roundedBorder)
      if creating {
        Text("Use at least 12 characters. Keep the password separately. It cannot be recovered.")
          .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
      }
      HStack {
        Button(creating ? "Encrypt and save…" : "Unlock and verify") { submit() }
          .buttonStyle(.borderedProminent)
          .disabled(password.isEmpty || (creating && (repeated.isEmpty || !(includeLog || includeSummary)
            || s.busy || s.adapterActive)))
        Spacer()
        Text("AES-256-GCM").tagText()
      }
    }.card()
  }

  private func contents(_ archive: RecordArchive) -> some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        Label("Archive verified", systemImage: "checkmark.shield.fill").font(.headline).foregroundStyle(mint)
        Spacer()
        if preview { Text("SYNTHETIC FILES").tagText(amber) }
        Text(archive.created.formatted(date: .abbreviated, time: .shortened)).foregroundStyle(.secondary)
      }
      if !archive.review.vehicle.isEmpty {
        Text(archive.review.vehicle).monospaced()
      }
      if !archive.review.warning.isEmpty {
        Text(archive.review.warning).foregroundStyle(amber)
      }
      if !archive.summary.isEmpty {
        entry("Summary.xml", archive.review.summaryDigest, archive.summary.count,
          "\(archive.review.settings) settings")
      }
      if !archive.recording.isEmpty {
        entry(archive.raw ? "CAN.log" : "Responses.log", archive.review.recordingDigest,
          archive.recording.count, archive.raw ? "Raw CAN" : "Diagnostic responses")
      }
      Divider()
      Text("Extracted files are unencrypted and may contain a full VIN. Choose a private local folder.")
        .foregroundStyle(amber).fixedSize(horizontal: false, vertical: true)
      Button("Extract originals…") { extract(archive) }
    }.card()
  }

  private func entry(_ name: String, _ hash: String, _ size: Int, _ description: String) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      Divider()
      HStack {
        Text(name).fontWeight(.semibold)
        Spacer()
        Text(description + " · " + size.formatted() + " bytes").foregroundStyle(.secondary)
      }
      Text("SHA-256  " + hash).font(.system(size: 11, design: .monospaced)).textSelection(.enabled)
    }
  }

  private func reset() {
    work = nil
    password = ""
    repeated = ""
    source = nil
    opened = nil
    output = nil
    issue = ""
    includeSummary = false
    includeLog = false
  }

  private func choose() {
    let panel = NSOpenPanel()
    panel.title = "Open an encrypted RR Diagnostics archive"
    panel.allowedContentTypes = [UTType(filenameExtension: "rrarchive") ?? .data]
    panel.resolvesAliases = false
    guard panel.runModal() == .OK, let url = panel.url else { return }
    reset()
    source = url
  }

  private func folder(_ title: String) -> URL? {
    let panel = NSOpenPanel()
    panel.title = title
    panel.canChooseDirectories = true
    panel.canCreateDirectories = true
    panel.canChooseFiles = false
    panel.resolvesAliases = false
    return panel.runModal() == .OK ? panel.url : nil
  }

  private func submit() {
    guard work == nil else { return }
    let token = UUID()
    let secret = password, confirmation = repeated
    output = nil
    issue = ""
    if let source {
      password = ""
      work = token
      Task {
        let result = await Task.detached {
          try RecordArchive.open(RecordFiles.read(source, limit: RecordArchive.archiveLimit), password: secret)
        }.result
        guard work == token else { return }
        work = nil
        switch result {
        case .success(let value): opened = value
        case .failure(let error): issue = error.localizedDescription
        }
      }
      return
    }
    do {
      if s.raw && includeLog && includeSummary {
        throw RecordIssue.input("Save the raw CAN log and summary in separate archives.")
      }
      try RecordArchive.checkPassword(secret, repeated: confirmation)
      let selection = try ArchiveInput(s, summary: includeSummary, recording: includeLog)
      guard let destination = folder("Save a new encrypted archive"), selection.current(s) else { return }
      password = ""
      repeated = ""
      work = token
      Task {
        defer { if work == token { work = nil } }
        do {
          let blob = try await Task.detached {
            try selection.prepare().seal(password: secret, repeated: confirmation)
          }.value
          guard work == token, selection.current(s) else { throw RecordIssue.changed }
          let saved = try await Task.detached {
            try RecordFiles.store(blob, in: destination, id: UUID())
          }.value
          if work == token { output = saved }
        } catch { if work == token { issue = error.localizedDescription } }
      }
    } catch { issue = error.localizedDescription }
  }

  private func extract(_ archive: RecordArchive) {
    guard work == nil, let destination = folder("Extract unencrypted originals into a new private folder")
    else { return }
    output = nil
    issue = ""
    let token = UUID()
    work = token
    Task {
      let result = await Task.detached { try archive.extract(in: destination) }.result
      guard work == token else { return }
      work = nil
      switch result {
      case .success(let url): output = url
      case .failure(let error): issue = error.localizedDescription
      }
    }
  }
}
