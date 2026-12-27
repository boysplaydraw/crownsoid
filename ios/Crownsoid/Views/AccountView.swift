import SwiftUI
import CoreImage.CIFilterBuiltins
import SafariServices

struct AccountView: View {
    @EnvironmentObject private var app: AppState
    @State private var showSafari = false

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(spacing: 18) {
                    HStack(spacing: 12) {
                        CrownLogoView(size: 38, showBadge: true)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Crownsoid")
                                .font(.system(size: 24, weight: .bold))
                                .foregroundColor(Theme.white)
                            Text("BOOSTEROID HESABI")
                                .font(.system(size: 11, weight: .bold))
                                .foregroundColor(Theme.mint)
                        }
                        Spacer()
                        Text("v\(SettingsStore.appVersion)")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(Theme.muted)
                    }
                    .padding(.top, 8)

                    if app.isSignedIn {
                        profileCard
                        VStack(spacing: 10) {
                            Button("My Library’ye git") {
                                app.selectedTab = 1
                            }
                            .buttonStyle(PrimaryMintButtonStyle())

                            Button("Profili yenile") {
                                Task { await app.refreshProfile() }
                            }
                            .buttonStyle(SecondaryCardButtonStyle())

                            Button("Oturumu kapat") {
                                app.logout()
                            }
                            .buttonStyle(SecondaryCardButtonStyle(destructive: true))
                        }
                    } else if let url = app.qrURL {
                        qrCard(url: url)
                    } else {
                        signedOutCard
                    }

                    if let err = app.authError {
                        Text(err)
                            .font(.system(size: 14))
                            .foregroundColor(Theme.warn)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(14)
                            .crownCard(radius: 12)
                    }
                }
                .padding(18)
            }
            .background(Theme.bg.ignoresSafeArea())
            .navigationBarHidden(true)
        }
        .navigationViewStyle(.stack)
        .sheet(isPresented: $showSafari) {
            if let url = app.qrURL {
                SafariSheet(url: url)
            }
        }
    }

    private var signedOutCard: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Boosteroid’e giriş yap")
                .font(.system(size: 28, weight: .bold))
                .foregroundColor(Theme.white)
            Text("Oyun kütüphaneni eşitlemek, abonelik durumunu görmek ve iPhone/iPad üzerinden yerel WebRTC yayını başlatmak için giriş yap.")
                .font(.system(size: 15))
                .foregroundColor(Theme.sub)
            Button("QR koduyla giriş yap") {
                app.startQRLogin()
            }
            .buttonStyle(PrimaryMintButtonStyle())
            Button("Safari ile giriş yap") {
                app.startQRLogin()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                    if app.qrURL != nil { showSafari = true }
                }
            }
            .buttonStyle(SecondaryCardButtonStyle())
            HStack(spacing: 8) {
                Image(systemName: "lock.shield")
                    .foregroundColor(Theme.dim)
                Text("Oturum anahtarların iOS Keychain içinde güvenle saklanır.")
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
            }
            .padding(.top, 4)
        }
        .padding(20)
        .crownCard(radius: 16)
    }

    private func qrCard(url: URL) -> some View {
        VStack(spacing: 14) {
            Text("Girişi onayla")
                .font(.system(size: 22, weight: .bold))
                .foregroundColor(Theme.white)
            Text("Safari’de girişi tamamla veya bu QR kodu başka bir cihazdan tara.")
                .font(.system(size: 14))
                .foregroundColor(Theme.sub)
                .multilineTextAlignment(.center)
            if let img = generateQR(from: url.absoluteString) {
                Image(uiImage: img)
                    .interpolation(.none)
                    .resizable()
                    .scaledToFit()
                    .frame(width: 210, height: 210)
                    .padding(14)
                    .background(Color.white)
                    .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
            }
            Text(String(format: "Onay bekleniyor  %02d:%02d", app.qrRemaining / 60, app.qrRemaining % 60))
                .font(.system(size: 15, weight: .bold))
                .foregroundColor(Theme.mint)
            Button("Safari’de aç") {
                showSafari = true
            }
            .buttonStyle(PrimaryMintButtonStyle())
            Button("İptal et") {
                app.cancelQRLogin()
            }
            .buttonStyle(SecondaryCardButtonStyle(destructive: true))
        }
        .padding(20)
        .crownCard(radius: 16)
    }

    private var profileCard: some View {
        let p = app.profile
        return VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 14) {
                ZStack {
                    Circle()
                        .fill(Theme.accentBg)
                        .overlay(Circle().stroke(Theme.accentBorder, lineWidth: 1.5))
                        .frame(width: 56, height: 56)
                    Text(p.initials)
                        .font(.system(size: 20, weight: .bold))
                        .foregroundColor(Theme.mint)
                    if !p.avatarURL.isEmpty, let url = URL(string: p.avatarURL) {
                        AsyncImage(url: url) { phase in
                            if case .success(let image) = phase {
                                image
                                    .resizable()
                                    .scaledToFill()
                                    .frame(width: 56, height: 56)
                                    .clipShape(Circle())
                                    .overlay(Circle().stroke(Theme.accentBorder, lineWidth: 1.5))
                            }
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text(p.displayTitle)
                        .font(.system(size: 20, weight: .bold))
                        .foregroundColor(Theme.white)
                    Text(p.email.isEmpty ? (app.profileLoading ? "Profil yükleniyor…" : "Boosteroid oturumu aktif") : p.email)
                        .font(.system(size: 14))
                        .foregroundColor(Theme.dim)
                }
                Spacer()
            }

            Divider().background(Theme.edge)

            Text("ABONELİK DURUMU")
                .font(.system(size: 12, weight: .bold))
                .foregroundColor(Theme.mint)

            let badge = subscriptionBadge(p)
            HStack(spacing: 8) {
                Circle().fill(badge.fg).frame(width: 8, height: 8)
                Text(badge.label)
                    .font(.system(size: 15, weight: .bold))
                    .foregroundColor(badge.fg)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .background(badge.bg)
            .clipShape(RoundedRectangle(cornerRadius: 9))
            .overlay(RoundedRectangle(cornerRadius: 9).stroke(badge.border, lineWidth: 1.2))

            HStack {
                Text("Plan")
                    .font(.system(size: 14))
                    .foregroundColor(Theme.muted)
                Spacer()
                Text(p.subscriptionPlan.isEmpty ? (p.subscriptionActive == true ? "Boosteroid" : "—") : p.subscriptionPlan)
                    .font(.system(size: 15, weight: .bold))
                    .foregroundColor(Theme.white)
            }

            HStack {
                Text("Bitiş / Yenileme")
                    .font(.system(size: 14))
                    .foregroundColor(Theme.muted)
                Spacer()
                Text(p.subscriptionUntil.isEmpty ? "—" : p.subscriptionUntil)
                    .font(.system(size: 15, weight: .bold))
                    .foregroundColor(p.subscriptionUntil.isEmpty ? Theme.dim : Theme.sub)
            }
        }
        .padding(20)
        .crownCard(radius: 16)
    }

    private func subscriptionBadge(_ p: UserProfile) -> (label: String, fg: Color, bg: Color, border: Color) {
        if app.profileLoading {
            return ("Kontrol ediliyor…", Theme.dim, Color(hex: 0x182435), Theme.border)
        }
        switch p.subscriptionActive {
        case true:
            return (p.subscriptionStatus.isEmpty ? "Aktif" : p.subscriptionStatus, Theme.mint, Theme.accentBg, Theme.accentBorder)
        case false:
            return (p.subscriptionStatus.isEmpty ? "Abonelik Yok" : p.subscriptionStatus, Theme.dangerFg, Theme.dangerBg, Theme.dangerBorder)
        default:
            return ("Bilgi alınamadı", Theme.warn, Theme.warnBg, Theme.warnBorder)
        }
    }

    private func generateQR(from string: String) -> UIImage? {
        let context = CIContext()
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(string.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        let scaled = output.transformed(by: CGAffineTransform(scaleX: 10, y: 10))
        guard let cg = context.createCGImage(scaled, from: scaled.extent) else { return nil }
        return UIImage(cgImage: cg)
    }
}

private struct SafariSheet: UIViewControllerRepresentable {
    let url: URL
    func makeUIViewController(context: Context) -> SFSafariViewController {
        let vc = SFSafariViewController(url: url)
        vc.preferredBarTintColor = UIColor(red: 0.03, green: 0.05, blue: 0.08, alpha: 1.0)
        vc.preferredControlTintColor = UIColor(red: 0.40, green: 0.94, blue: 0.82, alpha: 1.0)
        return vc
    }
    func updateUIViewController(_ uiViewController: SFSafariViewController, context: Context) {}
}
