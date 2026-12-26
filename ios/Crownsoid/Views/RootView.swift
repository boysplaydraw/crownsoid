import SwiftUI

struct RootView: View {
    @EnvironmentObject private var app: AppState

    var body: some View {
        ZStack {
            TabView(selection: $app.selectedTab) {
                LibraryView(tab: 0, title: "Library")
                    .tabItem { Label("Library", systemImage: "square.grid.2x2") }
                    .tag(0)

                LibraryView(tab: 1, title: "My Library")
                    .tabItem { Label("My Library", systemImage: "books.vertical") }
                    .tag(1)

                LibraryView(tab: 2, title: "Install")
                    .tabItem { Label("Install", systemImage: "arrow.down.circle") }
                    .tag(2)

                SettingsView()
                    .tabItem { Label("Ayarlar", systemImage: "slider.horizontal.3") }
                    .tag(3)

                AccountView()
                    .tabItem { Label("Hesap", systemImage: "person.crop.circle") }
                    .tag(4)
            }
            .accentColor(Theme.mint)

            if let status = app.launchStatus {
                Color.black.opacity(0.75).ignoresSafeArea()
                VStack(spacing: 16) {
                    ProgressView()
                        .progressViewStyle(CircularProgressViewStyle(tint: Theme.mint))
                        .scaleEffect(1.3)
                    Text(app.activeGameName)
                        .font(.system(size: 18, weight: .bold))
                        .foregroundColor(Theme.white)
                    Text(status)
                        .font(.system(size: 14))
                        .foregroundColor(Theme.sub)
                        .multilineTextAlignment(.center)
                    Button("İptal et") {
                        app.cancelLaunch()
                    }
                    .buttonStyle(SecondaryCardButtonStyle())
                    .frame(width: 160)
                }
                .padding(24)
                .crownCard(highlighted: true, radius: 18)
                .padding(32)
            }
        }
        .background(Theme.bg.ignoresSafeArea())
        .alert("Oturum Başlatılamadı", isPresented: Binding(
            get: { app.launchError != nil },
            set: { if !$0 { app.launchError = nil } }
        )) {
            Button("Tamam", role: .cancel) { app.launchError = nil }
        } message: {
            Text(app.launchError ?? "")
        }
        .fullScreenCover(isPresented: Binding(
            get: { app.activeTicket != nil },
            set: { if !$0 { app.closeStream(ended: false) } }
        )) {
            if let ticket = app.activeTicket {
                StreamView(ticket: ticket, gameName: app.activeGameName, settings: app.settings) { ended in
                    app.closeStream(ended: ended)
                }
            }
        }
    }
}
