import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var app: AppState
    @EnvironmentObject private var settings: SettingsStore
    @EnvironmentObject private var updater: ReleaseUpdater
    @EnvironmentObject private var speedTester: SpeedTester

    @State private var tab = 0
    @State private var resetConfirm = false
    @State private var copiedToast = false

    var body: some View {
        NavigationView {
            VStack(spacing: 0) {
                Picker("Sekme", selection: $tab) {
                    Text("Yayın").tag(0)
                    Text("Arayüz").tag(1)
                    Text("Hata Bildir").tag(2)
                    Text("Hakkında").tag(3)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)

                ScrollView {
                    VStack(spacing: 14) {
                        switch tab {
                        case 0: streamSettings
                        case 1: uiSettings
                        case 2: bugReportSection
                        default: aboutSection
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.bottom, 24)
                }
            }
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle("Ayarlar")
            .navigationBarTitleDisplayMode(.large)
        }
        .navigationViewStyle(.stack)
    }

    private var streamSettings: some View {
        VStack(spacing: 14) {
            VStack(spacing: 12) {
                pickerRow("Çözünürlük", selection: $settings.resolutionIndex, options: SettingsStore.resolutions.map(\.label))
                Divider().background(Theme.edge)
                pickerRow("Kare hızı", selection: $settings.fpsIndex, options: SettingsStore.fpsOptions.map { "\($0) FPS" })
                Divider().background(Theme.edge)
                pickerRow("Codec", selection: $settings.codecIndex, options: SettingsStore.codecOptions)
                Divider().background(Theme.edge)
                pickerRow("Klavye dili", selection: $settings.keyboardLangIndex, options: SettingsStore.keyboardLanguages.map(\.label))
                Divider().background(Theme.edge)
                Toggle("HDR 10-bit", isOn: $settings.hdrEnabled).tint(Theme.mint)
                Divider().background(Theme.edge)
                Toggle("Ekranı doldur (zoom)", isOn: $settings.fillScale).tint(Theme.mint)
                Divider().background(Theme.edge)
                Toggle("TURN röle zorla", isOn: $settings.forceRelay).tint(Theme.mint)
            }
            .foregroundColor(Theme.white)
            .padding(16)
            .crownCard()

            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text("Bağlantı hızı (bitrate)")
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(Theme.white)
                    Spacer()
                    Text("\(settings.bitrateMbps) Mbps")
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(Theme.mint)
                }
                Slider(
                    value: Binding(
                        get: { Double(settings.bitrateMbps) },
                        set: { settings.bitrateMbps = Int($0.rounded()) }
                    ),
                    in: 1...100,
                    step: 1
                )
                .tint(Theme.mint)
            }
            .padding(16)
            .crownCard()

            VStack(alignment: .leading, spacing: 10) {
                Text("Boosteroid Sunucu MS Testi")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundColor(Theme.white)
                Text(speedTester.summary)
                    .font(.system(size: 13))
                    .foregroundColor(speedTester.results.isEmpty ? Theme.sub : Theme.mint)
                ForEach(speedTester.results.prefix(5)) { r in
                    HStack {
                        Text(r.host)
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundColor(Theme.dim)
                        Spacer()
                        Text("\(r.ms) ms")
                            .font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundColor(Theme.mint)
                    }
                }
                Button(speedTester.running ? "Test ediliyor…" : "Testi başlat") {
                    speedTester.start()
                }
                .buttonStyle(SecondaryCardButtonStyle())
                .disabled(speedTester.running)
            }
            .padding(16)
            .crownCard()
        }
    }

    private var uiSettings: some View {
        VStack(spacing: 14) {
            VStack(spacing: 12) {
                pickerRow("Performans göstergesi", selection: $settings.hudMode, options: SettingsStore.hudModes)
                Divider().background(Theme.edge)
                pickerRow("Gösterge konumu", selection: $settings.hudPosition, options: SettingsStore.hudPositions)
                Divider().background(Theme.edge)
                pickerRow("Analog ölü bölge", selection: $settings.deadzoneIndex, options: SettingsStore.deadzoneLabels)
                Divider().background(Theme.edge)
                Toggle("Sanal gamepad (varsayılan)", isOn: $settings.showVirtualPadByDefault).tint(Theme.mint)
                Divider().background(Theme.edge)
                Toggle("Titreşim / haptik", isOn: $settings.hapticsEnabled).tint(Theme.mint)
                Divider().background(Theme.edge)
                Toggle("Otomatik güncelleme kontrolü", isOn: $settings.autoUpdateCheck).tint(Theme.mint)
            }
            .foregroundColor(Theme.white)
            .padding(16)
            .crownCard()

            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text("Dokunmatik fare hassasiyeti")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(Theme.white)
                    Spacer()
                    Text(String(format: "%.1fx", settings.touchSensitivity))
                        .foregroundColor(Theme.mint)
                }
                Slider(value: $settings.touchSensitivity, in: 0.5...2.5, step: 0.1).tint(Theme.mint)

                HStack {
                    Text("Sanal gamepad opaklığı")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(Theme.white)
                    Spacer()
                    Text("\(Int(settings.virtualPadOpacity * 100))%")
                        .foregroundColor(Theme.mint)
                }
                Slider(value: $settings.virtualPadOpacity, in: 0.25...0.85, step: 0.05).tint(Theme.mint)
            }
            .padding(16)
            .crownCard()

            Button(resetConfirm ? "Sıfırlamayı onayla" : "Ayarları sıfırla") {
                if resetConfirm {
                    settings.resetDefaults()
                    resetConfirm = false
                } else {
                    resetConfirm = true
                }
            }
            .buttonStyle(SecondaryCardButtonStyle(destructive: true))
        }
    }

    private var bugReportSection: some View {
        let report = settings.diagnosticReport(
            lastError: app.launchError ?? app.authError,
            pingSummary: speedTester.results.first.map { "\($0.host) \($0.ms) ms" }
        )
        return VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 8) {
                Text("Tanı bilgileri")
                    .font(.system(size: 16, weight: .bold))
                    .foregroundColor(Theme.mint)
                Text("Hesap bilgilerin, şifren ve oturum anahtarların dahil edilmez.")
                    .font(.system(size: 13))
                    .foregroundColor(Theme.muted)
                Text(report)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundColor(Theme.sub)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Theme.side)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }
            .padding(16)
            .crownCard()

            Button(copiedToast ? "Kopyalandı ✓" : "Tanı bilgilerini kopyala") {
                UIPasteboard.general.string = report
                copiedToast = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 2) { copiedToast = false }
            }
            .buttonStyle(SecondaryCardButtonStyle())

            Button("GitHub’da hata bildir") {
                let title = "iOS: Hata bildirimi".addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? "iOS"
                let body = report.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ""
                if let url = URL(string: "https://github.com/boysplaydraw/crownsoid/issues/new?title=\(title)&body=\(body)") {
                    UIApplication.shared.open(url)
                }
            }
            .buttonStyle(PrimaryMintButtonStyle())
        }
    }

    private var aboutSection: some View {
        VStack(spacing: 14) {
            HStack(spacing: 14) {
                CrownLogoView(size: 48, showBadge: true)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Crownsoid iOS")
                        .font(.system(size: 20, weight: .bold))
                        .foregroundColor(Theme.white)
                    Text("v\(SettingsStore.appVersion) • MIT Lisansı • WebRTC M159")
                        .font(.system(size: 12))
                        .foregroundColor(Theme.mint)
                    Text("SwiftUI + Metal + VideoToolbox")
                        .font(.system(size: 12))
                        .foregroundColor(Theme.dim)
                }
                Spacer()
            }
            .padding(16)
            .crownCard()

            VStack(alignment: .leading, spacing: 10) {
                Text("Güncelleme Kontrolü (GitHub)")
                    .font(.system(size: 16, weight: .bold))
                    .foregroundColor(Theme.white)
                Text(updater.status)
                    .font(.system(size: 14))
                    .foregroundColor(updater.available != nil ? Theme.mint : Theme.sub)

                if let rel = updater.available {
                    Button("Sürüm sayfasını aç (\(rel.tag))") {
                        UIApplication.shared.open(rel.ipaURL ?? rel.htmlURL)
                    }
                    .buttonStyle(PrimaryMintButtonStyle())
                }

                Button(updater.checking ? "Denetleniyor…" : "Güncellemeleri denetle") {
                    updater.check()
                }
                .buttonStyle(SecondaryCardButtonStyle())
                .disabled(updater.checking)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
            .crownCard()

            if let entry = updater.available ?? updater.changelog.first {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Değişiklik Günlüğü (\(entry.tag))")
                        .font(.system(size: 14, weight: .bold))
                        .foregroundColor(updater.available != nil ? Theme.mint : Theme.white)
                    ForEach(entry.notes.prefix(5), id: \.self) { line in
                        Text(line)
                            .font(.system(size: 13))
                            .foregroundColor(Theme.sub)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
                .crownCard()
            }

            HStack(spacing: 10) {
                Button("GitHub Deposu") {
                    UIApplication.shared.open(ReleaseUpdater.repoURL)
                }
                .buttonStyle(SecondaryCardButtonStyle())

                Button("Sürümler") {
                    if let url = URL(string: "https://github.com/boysplaydraw/crownsoid/releases") {
                        UIApplication.shared.open(url)
                    }
                }
                .buttonStyle(SecondaryCardButtonStyle())
            }
        }
    }

    private func pickerRow(_ label: String, selection: Binding<Int>, options: [String]) -> some View {
        HStack {
            Text(label)
                .font(.system(size: 15))
                .foregroundColor(Theme.white)
            Spacer()
            Picker(label, selection: selection) {
                ForEach(0..<options.count, id: \.self) { idx in
                    Text(options[idx]).tag(idx)
                }
            }
            .pickerStyle(.menu)
            .tint(Theme.mint)
        }
    }
}
