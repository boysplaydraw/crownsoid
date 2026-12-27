import SwiftUI

struct LibraryView: View {
    @EnvironmentObject private var app: AppState
    @EnvironmentObject private var settings: SettingsStore

    let tab: Int
    let title: String

    @State private var searchText = ""
    @State private var sortMode = 0 // 0=Varsayılan, 1=A->Z, 2=Z->A
    @State private var selectedStores: Set<String> = []
    @State private var favOnly = false
    @State private var showFilterSheet = false
    @State private var selectedGame: GameItem?

    private let sortLabels = ["Varsayılan", "A → Z", "Z → A"]

    var body: some View {
        NavigationView {
            Group {
                if !app.isSignedIn {
                    signedOutPrompt
                } else {
                    content
                }
            }
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.large)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    if app.isSignedIn {
                        Button {
                            Task { await app.loadLibrary(tab: tab, force: true) }
                        } label: {
                            Image(systemName: "arrow.clockwise")
                                .foregroundColor(Theme.mint)
                        }
                    }
                }
            }
        }
        .navigationViewStyle(.stack)
        .onAppear {
            if app.isSignedIn {
                Task { await app.loadLibrary(tab: tab) }
            }
        }
        .sheet(isPresented: $showFilterSheet) {
            storeFilterSheet
        }
        .sheet(item: $selectedGame) { game in
            GameDetailSheet(game: game)
        }
    }

    private var signedOutPrompt: some View {
        VStack(spacing: 16) {
            CrownLogoView(size: 56, showBadge: true)
            Text("Oyunlarını görmek için giriş yap")
                .font(.system(size: 20, weight: .bold))
                .foregroundColor(Theme.white)
            Text("Boosteroid hesabınla oturum açarak kütüphaneni eşitleyebilirsin.")
                .font(.system(size: 14))
                .foregroundColor(Theme.sub)
                .multilineTextAlignment(.center)
            Button("Hesap ekranına git") {
                app.selectedTab = 4
            }
            .buttonStyle(PrimaryMintButtonStyle())
            .frame(maxWidth: 240)
        }
        .padding(32)
    }

    private var rawGames: [GameItem] {
        app.libraries[tab] ?? []
    }

    private var availableStores: [String] {
        var set = Set<String>()
        for g in rawGames { for s in g.stores { set.insert(s) } }
        return set.sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }
    }

    private var filteredGames: [GameItem] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var list = rawGames.filter { game in
            let matchesQuery = query.isEmpty || game.name.lowercased().contains(query)
            let matchesStore = selectedStores.isEmpty || game.stores.contains(where: { selectedStores.contains($0) })
            let matchesFav = !favOnly || settings.favorites.contains(game.id)
            return matchesQuery && matchesStore && matchesFav
        }
        if sortMode == 1 {
            list.sort { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
        } else if sortMode == 2 {
            list.sort { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedDescending }
        }
        return list
    }

    private var content: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Menu {
                    ForEach(0..<sortLabels.count, id: \.self) { idx in
                        Button {
                            sortMode = idx
                        } label: {
                            Label(sortLabels[idx], systemImage: sortMode == idx ? "checkmark" : "")
                        }
                    }
                } label: {
                    chipLabel("Sırala: \(sortLabels[sortMode])", active: sortMode != 0)
                }

                Button {
                    showFilterSheet = true
                } label: {
                    let lbl = selectedStores.isEmpty ? "Mağaza: Tümü" : (selectedStores.count == 1 ? selectedStores.first! : "\(selectedStores.count) mağaza")
                    chipLabel(lbl, active: !selectedStores.isEmpty)
                }

                Button {
                    favOnly.toggle()
                } label: {
                    chipLabel("★ Favori", active: favOnly)
                }

                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)

            if app.libraryLoading[tab] == true && rawGames.isEmpty {
                Spacer()
                ProgressView("Oyunlar yükleniyor…")
                    .progressViewStyle(CircularProgressViewStyle(tint: Theme.mint))
                    .foregroundColor(Theme.sub)
                Spacer()
            } else if let err = app.libraryError[tab] ?? nil, rawGames.isEmpty {
                Spacer()
                VStack(spacing: 12) {
                    Text(err)
                        .foregroundColor(Theme.warn)
                        .multilineTextAlignment(.center)
                    Button("Tekrar dene") {
                        Task { await app.loadLibrary(tab: tab, force: true) }
                    }
                    .buttonStyle(SecondaryCardButtonStyle())
                    .frame(width: 160)
                }
                .padding()
                Spacer()
            } else if filteredGames.isEmpty {
                Spacer()
                Text(favOnly ? "Henüz favori oyun yok." : "Eşleşen oyun bulunamadı.")
                    .foregroundColor(Theme.dim)
                Spacer()
            } else {
                ScrollView {
                    LazyVStack(spacing: 10) {
                        ForEach(filteredGames) { game in
                            GameRowCard(
                                game: game,
                                isFavorite: settings.favorites.contains(game.id),
                                isResumable: app.resumeBookmark?.gameId == game.id
                            )
                            .onTapGesture {
                                selectedGame = game
                            }
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 8)
                }
                .refreshable {
                    await app.loadLibrary(tab: tab, force: true)
                }
            }
        }
        .searchable(text: $searchText, prompt: "Oyun ara")
    }

    private func chipLabel(_ text: String, active: Bool) -> some View {
        Text(text)
            .font(.system(size: 13, weight: .semibold))
            .foregroundColor(active ? Theme.mint : Theme.sub)
            .padding(.horizontal, 11)
            .padding(.vertical, 7)
            .background(active ? Theme.accentBg : Theme.card)
            .clipShape(RoundedRectangle(cornerRadius: 9))
            .overlay(RoundedRectangle(cornerRadius: 9).stroke(active ? Theme.mint : Theme.border, lineWidth: 1))
    }

    private var storeFilterSheet: some View {
        NavigationView {
            List {
                Button {
                    selectedStores.removeAll()
                } label: {
                    HStack {
                        Text("Tümü").foregroundColor(Theme.white)
                        Spacer()
                        Text("\(rawGames.count)").foregroundColor(Theme.dim)
                        if selectedStores.isEmpty {
                            Image(systemName: "checkmark").foregroundColor(Theme.mint)
                        }
                    }
                }
                .listRowBackground(Theme.card)

                ForEach(availableStores, id: \.self) { store in
                    let count = rawGames.filter { $0.stores.contains(store) }.count
                    let active = selectedStores.contains(store)
                    Button {
                        if active { selectedStores.remove(store) } else { selectedStores.insert(store) }
                    } label: {
                        HStack {
                            Image(systemName: active ? "checkmark.square.fill" : "square")
                                .foregroundColor(active ? Theme.mint : Theme.muted)
                            Text(store).foregroundColor(Theme.white)
                            Spacer()
                            Text("\(count)").foregroundColor(Theme.dim)
                        }
                    }
                    .listRowBackground(Theme.card)
                }
            }
            .navigationTitle("Mağaza filtresi")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Uygula") { showFilterSheet = false }
                        .foregroundColor(Theme.mint)
                }
            }
        }
        .preferredColorScheme(.dark)
    }
}

private struct GameRowCard: View {
    let game: GameItem
    let isFavorite: Bool
    let isResumable: Bool

    var body: some View {
        HStack(spacing: 12) {
            CoverThumb(url: game.coverURL, initials: game.initials)
                .frame(width: 78, height: 56)
                .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).stroke(Theme.border, lineWidth: 1))

            VStack(alignment: .leading, spacing: 5) {
                Text(game.name)
                    .font(.system(size: 16, weight: .bold))
                    .foregroundColor(Theme.white)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    Text(game.primaryStore)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(Theme.dim)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color(hex: 0x192536))
                        .clipShape(RoundedRectangle(cornerRadius: 5))
                    if isResumable {
                        Text("DEVAM")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundColor(Theme.mint)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 3)
                            .background(Theme.accentBg)
                            .clipShape(RoundedRectangle(cornerRadius: 5))
                    }
                }
            }
            Spacer()
            if isFavorite {
                Image(systemName: "star.fill")
                    .font(.system(size: 14))
                    .foregroundColor(Theme.mint)
            }
            Image(systemName: "chevron.right")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(Theme.muted)
        }
        .padding(10)
        .crownCard(radius: 13)
    }
}

struct CoverThumb: View {
    let url: URL?
    let initials: String
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            Theme.accentBg
            if let image {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFill()
            } else {
                Text(initials)
                    .font(.system(size: 18, weight: .bold))
                    .foregroundColor(Theme.mint)
            }
        }
        .task(id: url) {
            guard let url else { return }
            image = await CoverImageLoader.shared.image(for: url)
        }
    }
}

struct GameDetailSheet: View {
    @EnvironmentObject private var app: AppState
    @EnvironmentObject private var settings: SettingsStore
    @Environment(\.dismiss) private var dismiss

    @State var game: GameItem
    @State private var loadingDetail = false

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    CoverThumb(url: game.coverURL, initials: game.initials)
                        .frame(maxWidth: .infinity)
                        .frame(height: 190)
                        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(Theme.border, lineWidth: 1))

                    Text(game.name)
                        .font(.system(size: 24, weight: .bold))
                        .foregroundColor(Theme.white)

                    HStack(spacing: 8) {
                        ForEach(game.stores.isEmpty ? ["Boosteroid"] : game.stores, id: \.self) { store in
                            Text(store)
                                .font(.system(size: 12, weight: .bold))
                                .foregroundColor(Theme.mint)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(Theme.accentBg)
                                .clipShape(RoundedRectangle(cornerRadius: 7))
                        }
                        if !game.genre.isEmpty {
                            Text(game.genre)
                                .font(.system(size: 12))
                                .foregroundColor(Theme.sub)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(Color(hex: 0x182435))
                                .clipShape(RoundedRectangle(cornerRadius: 7))
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        Text("Oyun hakkında")
                            .font(.system(size: 16, weight: .bold))
                            .foregroundColor(Theme.white)
                        Text(game.description.isEmpty ? (loadingDetail ? "Bilgiler alınıyor…" : "Bu oyun için açıklama bulunamadı.") : game.description)
                            .font(.system(size: 14))
                            .foregroundColor(Theme.sub)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
                    .crownCard(radius: 14)

                    Text("WebRTC • \(settings.resolution.label) @ \(settings.fps) FPS • \(settings.bitrateMbps) Mbps • \(settings.codecLabel)")
                        .font(.system(size: 12))
                        .foregroundColor(Theme.dim)

                    let isResumable = app.resumeBookmark?.gameId == game.id
                    Button(isResumable ? "Devam et / Başlat" : "Yayını başlat") {
                        dismiss()
                        app.startGame(game, resumeSession: isResumable ? app.resumeBookmark?.sessionId : nil)
                    }
                    .buttonStyle(PrimaryMintButtonStyle())

                    Button(settings.favorites.contains(game.id) ? "★ Favorilerden çıkar" : "☆ Favorilere ekle") {
                        settings.toggleFavorite(game.id)
                    }
                    .buttonStyle(SecondaryCardButtonStyle(active: settings.favorites.contains(game.id)))
                }
                .padding(18)
            }
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle("Oyun bilgileri")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Kapat") { dismiss() }
                        .foregroundColor(Theme.mint)
                }
            }
        }
        .preferredColorScheme(.dark)
        .task {
            loadingDetail = true
            if let detail = try? await BoosteroidAPI.shared.fetchGameDetails(id: game.id) {
                game.merge(with: detail)
            }
            loadingDetail = false
        }
    }
}
