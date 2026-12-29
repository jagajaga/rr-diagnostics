import SwiftUI
import Sparkle

@MainActor final class ReleaseUpdates: NSObject, ObservableObject, SPUUpdaterDelegate {
  private let session: Session
  private var controller: SPUStandardUpdaterController!
  private var resumeInstall: (() -> Void)?
  @Published private(set) var canCheck = false
  @Published private(set) var automatic = false

  init(session: Session) {
    self.session = session
    super.init()
    controller = SPUStandardUpdaterController(
      startingUpdater: false, updaterDelegate: self, userDriverDelegate: nil)
    controller.updater.publisher(for: \.canCheckForUpdates).assign(to: &$canCheck)
    controller.updater.publisher(for: \.automaticallyChecksForUpdates).assign(to: &$automatic)
    controller.startUpdater()
  }

  func check() { controller.checkForUpdates(nil) }
  func schedule(_ enabled: Bool) { controller.updater.automaticallyChecksForUpdates = enabled }

  private func requireIdle() throws {
    if let reason = session.updateHold {
      throw NSError(domain: "RRDiagnostics.Updates", code: 1,
                    userInfo: [NSLocalizedDescriptionKey: reason])
    }
  }

  func updater(_ updater: SPUUpdater, mayPerform updateCheck: SPUUpdateCheck) throws {
    try requireIdle()
  }

  func updater(_ updater: SPUUpdater, shouldProceedWithUpdate item: SUAppcastItem,
               updateCheck: SPUUpdateCheck) throws {
    try requireIdle()
  }

  func updater(_ updater: SPUUpdater, shouldPostponeRelaunchForUpdate item: SUAppcastItem,
               untilInvokingBlock installHandler: @escaping () -> Void) -> Bool {
    guard let reason = session.updateHold else { return false }
    resumeInstall = installHandler
    session.notice = reason + " RR Diagnostics will restart once it is safe to install."
    return true
  }

  func resumeIfReady() {
    guard let install = resumeInstall, session.updateHold == nil else { return }
    resumeInstall = nil
    install()
  }
}

struct UpdateCommands: Commands {
  @ObservedObject var updates: ReleaseUpdates
  @ObservedObject var session: Session
  var body: some Commands {
    CommandGroup(after: .appInfo) {
      Button("Check for Updates…") { updates.check() }
        .disabled(!updates.canCheck || session.updateHold != nil)
      if let reason = session.updateHold {
        Text(reason)
      }
      Toggle("Automatically Check for Updates", isOn: Binding(
        get: { updates.automatic }, set: { updates.schedule($0) }))
    }
  }
}
