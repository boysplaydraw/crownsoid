import Foundation
import Combine

struct ResolutionPreset: Identifiable, Hashable {
    let id: Int
    let label: String
    let width: Int
    let height: Int
}

struct KeyboardLanguagePreset: Identifiable, Hashable {
    let id: Int
    let label: String
    let langCode: String
    let lcid: Int
}

@MainActor
final class SettingsStore: ObservableObject {
    static let resolutions: [ResolutionPreset] = [
        ResolutionPreset(id: 0, label: "1920 × 1080", width: 1920, height: 1080),
        ResolutionPreset(id: 1, label: "2560 × 1440", width: 2560, height: 1440),
        ResolutionPreset(id: 2, label: "3840 × 2160", width: 3840, height: 2160),
        ResolutionPreset(id: 3, label: "1280 × 720", width: 1280, height: 720),
    ]
    static let fpsOptions: [Int] = [30, 60, 90, 120]
    static let codecOptions: [String] = ["Otomatik", "H.264", "H.265", "AV1"]
    static let hudModes: [String] = ["Kapalı", "Ayrıntılı", "Tek satır"]
    static let hudPositions: [String] = ["Sol üst", "Sağ üst", "Sol alt", "Sağ alt"]
    static let deadzoneLabels: [String] = ["Dar", "Normal", "Geniş"]
    static let deadzoneValues: [Float] = [0.06, 0.10, 0.16]
    static let keyboardLanguages: [KeyboardLanguagePreset] = [
        KeyboardLanguagePreset(id: 0, label: "EN-US", langCode: "en", lcid: 1033),
        KeyboardLanguagePreset(id: 1, label: "TR-Q", langCode: "tr", lcid: 1055),
        KeyboardLanguagePreset(id: 2, label: "DE", langCode: "de", lcid: 1031),
    ]

    static let appVersion: String = {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.1.21"
    }()

    private let defaults: UserDefaults

    @Published var resolutionIndex: Int { didSet { defaults.set(resolutionIndex, forKey: "resolutionIndex") } }
    @Published var fpsIndex: Int { didSet { defaults.set(fpsIndex, forKey: "fpsIndex") } }
    @Published var bitrateMbps: Int { didSet { defaults.set(max(1, min(100, bitrateMbps)), forKey: "bitrateMbps") } }
    @Published var codecIndex: Int { didSet { defaults.set(codecIndex, forKey: "codecIndex") } }
    @Published var hdrEnabled: Bool { didSet { defaults.set(hdrEnabled, forKey: "hdrEnabled") } }
    @Published var fillScale: Bool { didSet { defaults.set(fillScale, forKey: "fillScale") } }
    @Published var keyboardLangIndex: Int { didSet { defaults.set(keyboardLangIndex, forKey: "keyboardLangIndex") } }
    @Published var forceRelay: Bool { didSet { defaults.set(forceRelay, forKey: "forceRelay") } }

    @Published var hudMode: Int { didSet { defaults.set(hudMode, forKey: "hudMode") } }
    @Published var hudPosition: Int { didSet { defaults.set(hudPosition, forKey: "hudPosition") } }
    @Published var deadzoneIndex: Int { didSet { defaults.set(deadzoneIndex, forKey: "deadzoneIndex") } }
    @Published var showVirtualPadByDefault: Bool { didSet { defaults.set(showVirtualPadByDefault, forKey: "showVirtualPadByDefault") } }
    @Published var virtualPadOpacity: Double { didSet { defaults.set(virtualPadOpacity, forKey: "virtualPadOpacity") } }
    @Published var touchSensitivity: Double { didSet { defaults.set(touchSensitivity, forKey: "touchSensitivity") } }
    @Published var hapticsEnabled: Bool { didSet { defaults.set(hapticsEnabled, forKey: "hapticsEnabled") } }
    @Published var autoUpdateCheck: Bool { didSet { defaults.set(autoUpdateCheck, forKey: "autoUpdateCheck") } }
    @Published var favorites: Set<Int64> {
        didSet { defaults.set(Array(favorites).sorted(), forKey: "favorites") }
    }

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        let res = defaults.object(forKey: "resolutionIndex") as? Int ?? 0
        self.resolutionIndex = max(0, min(Self.resolutions.count - 1, res))
        let fps = defaults.object(forKey: "fpsIndex") as? Int ?? 1
        self.fpsIndex = max(0, min(Self.fpsOptions.count - 1, fps))
        let mbps = defaults.object(forKey: "bitrateMbps") as? Int ?? 25
        self.bitrateMbps = max(1, min(100, mbps))
        let codec = defaults.object(forKey: "codecIndex") as? Int ?? 0
        self.codecIndex = max(0, min(Self.codecOptions.count - 1, codec))
        self.hdrEnabled = defaults.bool(forKey: "hdrEnabled")
        self.fillScale = defaults.bool(forKey: "fillScale")
        let kb = defaults.object(forKey: "keyboardLangIndex") as? Int ?? 0
        self.keyboardLangIndex = max(0, min(Self.keyboardLanguages.count - 1, kb))
        self.forceRelay = defaults.bool(forKey: "forceRelay")

        let hud = defaults.object(forKey: "hudMode") as? Int ?? 1
        self.hudMode = max(0, min(Self.hudModes.count - 1, hud))
        let hudPos = defaults.object(forKey: "hudPosition") as? Int ?? 0
        self.hudPosition = max(0, min(Self.hudPositions.count - 1, hudPos))
        let dz = defaults.object(forKey: "deadzoneIndex") as? Int ?? 1
        self.deadzoneIndex = max(0, min(Self.deadzoneValues.count - 1, dz))
        self.showVirtualPadByDefault = defaults.object(forKey: "showVirtualPadByDefault") as? Bool ?? true
        let op = defaults.object(forKey: "virtualPadOpacity") as? Double ?? 0.55
        self.virtualPadOpacity = max(0.25, min(0.85, op))
        let sens = defaults.object(forKey: "touchSensitivity") as? Double ?? 1.0
        self.touchSensitivity = max(0.5, min(2.5, sens))
        self.hapticsEnabled = defaults.object(forKey: "hapticsEnabled") as? Bool ?? true
        self.autoUpdateCheck = defaults.object(forKey: "autoUpdateCheck") as? Bool ?? true
        let savedFavs = defaults.array(forKey: "favorites") as? [Int64] ?? []
        self.favorites = Set(savedFavs)
    }

    var resolution: ResolutionPreset {
        Self.resolutions[max(0, min(Self.resolutions.count - 1, resolutionIndex))]
    }

    var fps: Int {
        Self.fpsOptions[max(0, min(Self.fpsOptions.count - 1, fpsIndex))]
    }

    var codecLabel: String {
        Self.codecOptions[max(0, min(Self.codecOptions.count - 1, codecIndex))]
    }

    var codecWireName: String {
        switch codecIndex {
        case 2: return "H265"
        case 3: return "AV1"
        default: return "H264"
        }
    }

    var keyboardLanguage: KeyboardLanguagePreset {
        Self.keyboardLanguages[max(0, min(Self.keyboardLanguages.count - 1, keyboardLangIndex))]
    }

    var deadzone: Float {
        Self.deadzoneValues[max(0, min(Self.deadzoneValues.count - 1, deadzoneIndex))]
    }

    func toggleFavorite(_ id: Int64) {
        if favorites.contains(id) {
            favorites.remove(id)
        } else {
            favorites.insert(id)
        }
    }

    func cycleHudMode() {
        hudMode = (hudMode + 1) % Self.hudModes.count
    }

    func resetDefaults() {
        resolutionIndex = 0
        fpsIndex = 1
        bitrateMbps = 25
        codecIndex = 0
        hdrEnabled = false
        fillScale = false
        keyboardLangIndex = 0
        forceRelay = false
        hudMode = 1
        hudPosition = 0
        deadzoneIndex = 1
        showVirtualPadByDefault = true
        virtualPadOpacity = 0.55
        touchSensitivity = 1.0
        hapticsEnabled = true
        autoUpdateCheck = true
    }

    func diagnosticReport(lastError: String? = nil, pingSummary: String? = nil) -> String {
        let osVersion = ProcessInfo.processInfo.operatingSystemVersionString
        var lines = [
            "### Crownsoid iOS Tanı Bilgileri",
            "- Sürüm: v\(Self.appVersion)",
            "- Sistem: iOS \(osVersion) (arm64)",
            "- Yayın: \(resolution.label) @ \(fps) FPS, \(bitrateMbps) Mbps, HDR=\(hdrEnabled ? "Açık" : "Kapalı"), Klavye=\(keyboardLanguage.label)",
            "- Video: Codec=\(codecLabel), Ölçekleme=\(fillScale ? "Doldur" : "Sığdır"), TURN=\(forceRelay ? "Zorunlu" : "Otomatik")",
            "- Arayüz: HUD=\(Self.hudModes[hudMode]), Konum=\(Self.hudPositions[hudPosition]), Ölü bölge=\(Self.deadzoneLabels[deadzoneIndex]), Titreşim=\(hapticsEnabled ? "Açık" : "Kapalı")",
            "- WebRTC: Native WebRTC.xcframework (Metal + VideoToolbox)"
        ]
        if let err = lastError, !err.isEmpty {
            lines.append("- Son hata: \(err)")
        }
        if let ping = pingSummary, !ping.isEmpty {
            lines.append("- Sunucu MS: \(ping)")
        }
        return lines.joined(separator: "\n")
    }
}
