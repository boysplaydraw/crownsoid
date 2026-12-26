import SwiftUI

@main
struct CrownsoidApp: App {
    @StateObject private var appState = AppState()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(appState)
                .environmentObject(appState.settings)
                .environmentObject(appState.updater)
                .environmentObject(appState.speedTester)
                .preferredColorScheme(.dark)
        }
    }
}

@MainActor
final class AppState: ObservableObject {
    let settings = SettingsStore()
    let updater = ReleaseUpdater()
    let speedTester = SpeedTester()

    @Published var selectedTab: Int = 1
    @Published var isSignedIn: Bool = false
    @Published var profile: UserProfile = UserProfile()
    @Published var profileLoading = false

    @Published var libraries: [Int: [GameItem]] = [0: [], 1: [], 2: []]
    @Published var libraryLoading: [Int: Bool] = [0: false, 1: false, 2: false]
    @Published var libraryError: [Int: String?] = [0: nil, 1: nil, 2: nil]
    @Published var lastSync: [Int: Date] = [:]

    @Published var activeTicket: StreamTicket?
    @Published var activeGameName: String = ""
    @Published var launchStatus: String?
    @Published var launchError: String?
    @Published var resumeBookmark: ResumeBookmark?

    @Published var qrURL: URL?
    @Published var qrRemaining: Int = 0
    @Published var authError: String?
    private var qrTask: Task<Void, Never>?
    private var qrCode: String?
    private var launchTask: Task<Void, Never>?

    init() {
        isSignedIn = BoosteroidAPI.shared.isSignedIn
        resumeBookmark = KeychainVault.loadResume()
        if isSignedIn {
            selectedTab = 1
            Task {
                await refreshProfile()
                await loadLibrary(tab: 1)
            }
        } else {
            selectedTab = 4
        }
        if settings.autoUpdateCheck {
            updater.check()
        }
    }

    func startQRLogin() {
        cancelQRLogin()
        let code = UUID().uuidString.lowercased()
        qrCode = code
        qrURL = BoosteroidParser.approvalURL(code: code)
        qrRemaining = 300
        authError = nil

        qrTask = Task { [weak self] in
            let start = Date()
            while !Task.isCancelled {
                let elapsed = Int(Date().timeIntervalSince(start))
                let rem = max(0, 300 - elapsed)
                await MainActor.run { self?.qrRemaining = rem }
                if rem == 0 {
                    await MainActor.run {
                        self?.authError = "QR süresi doldu. Yeni kod oluştur."
                        self?.qrURL = nil
                        self?.qrCode = nil
                    }
                    return
                }
                do {
                    if let _ = try await BoosteroidAPI.shared.pollQR(code: code) {
                        await MainActor.run {
                            self?.qrURL = nil
                            self?.qrCode = nil
                            self?.isSignedIn = true
                            self?.selectedTab = 1
                            self?.authError = nil
                        }
                        await self?.refreshProfile()
                        await self?.loadLibrary(tab: 1)
                        return
                    }
                } catch {
                    await MainActor.run {
                        self?.authError = error.localizedDescription
                        self?.qrURL = nil
                        self?.qrCode = nil
                    }
                    return
                }
                try? await Task.sleep(nanoseconds: 3_000_000_000)
            }
        }
    }

    func cancelQRLogin() {
        qrTask?.cancel()
        qrTask = nil
        qrURL = nil
        qrCode = nil
        qrRemaining = 0
    }

    func logout() {
        cancelQRLogin()
        launchTask?.cancel()
        launchTask = nil
        BoosteroidAPI.shared.setTokens(nil)
        isSignedIn = false
        profile = UserProfile()
        libraries = [0: [], 1: [], 2: []]
        lastSync.removeAll()
        resumeBookmark = nil
        authError = nil
        selectedTab = 4
    }

    func refreshProfile() async {
        guard isSignedIn, !profileLoading else { return }
        profileLoading = true
        let fetched = await BoosteroidAPI.shared.fetchProfile()
        profile = fetched
        profileLoading = false
    }

    func loadLibrary(tab: Int, force: Bool = false) async {
        guard isSignedIn else { return }
        if libraryLoading[tab] == true { return }
        if !force, let last = lastSync[tab], Date().timeIntervalSince(last) < 20, !(libraries[tab]?.isEmpty ?? true) {
            return
        }
        libraryLoading[tab] = true
        libraryError[tab] = nil
        do {
            let items = try await BoosteroidAPI.shared.fetchLibrary(tab: tab)
            libraries[tab] = items
            lastSync[tab] = Date()
        } catch BoosteroidError.loginRequired {
            libraryError[tab] = "Oturum süresi doldu. Lütfen yeniden giriş yap."
        } catch {
            libraryError[tab] = error.localizedDescription
        }
        libraryLoading[tab] = false
    }

    func startGame(_ game: GameItem, resumeSession: String? = nil) {
        guard isSignedIn, launchTask == nil else { return }
        launchError = nil
        launchStatus = "Hazırlanıyor…"
        activeGameName = game.name
        launchTask = Task { [weak self] in
            do {
                let ticket = try await LaunchManager.launch(appId: game.id, resumeSession: resumeSession) { msg in
                    Task { @MainActor in self?.launchStatus = msg }
                }
                await MainActor.run {
                    self?.launchStatus = nil
                    self?.launchTask = nil
                    self?.resumeBookmark = ResumeBookmark(gameId: game.id, sessionId: ticket.sid)
                    self?.activeTicket = ticket
                }
            } catch is CancellationError {
                await MainActor.run {
                    self?.launchStatus = nil
                    self?.launchTask = nil
                }
            } catch {
                await MainActor.run {
                    self?.launchStatus = nil
                    self?.launchError = error.localizedDescription
                    self?.launchTask = nil
                }
            }
        }
    }

    func cancelLaunch() {
        launchTask?.cancel()
        launchTask = nil
        launchStatus = nil
    }

    func closeStream(ended: Bool) {
        activeTicket = nil
        if ended {
            resumeBookmark = nil
        } else {
            resumeBookmark = KeychainVault.loadResume()
        }
    }
}
