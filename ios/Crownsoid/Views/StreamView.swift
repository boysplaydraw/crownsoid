import SwiftUI
import WebRTC

struct StreamView: View {
    @EnvironmentObject private var settings: SettingsStore
    @StateObject private var stream: StreamManager
    @StateObject private var input = InputController()

    let gameName: String
    let onExit: (Bool) -> Void

    @State private var showPad: Bool = true
    @State private var showMenu = false
    @State private var showKeyboard = false
    @State private var keyboardText = ""
    @State private var lastDrag: CGPoint?

    init(ticket: StreamTicket, gameName: String, settings: SettingsStore, onExit: @escaping (Bool) -> Void) {
        self.gameName = gameName
        self.onExit = onExit
        _stream = StateObject(wrappedValue: StreamManager(ticket: ticket, settings: settings))
    }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()

            MetalVideoView(stream: stream, fill: settings.fillScale)
                .ignoresSafeArea()
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { value in
                            guard !showPad || input.gamepadMouseMode else { return }
                            let cur = value.location
                            let sz = UIScreen.main.bounds.size
                            let mapped = InputController.mapPoint(
                                px: cur.x, py: cur.y,
                                viewW: sz.width, viewH: sz.height,
                                videoW: CGFloat(stream.videoWidth), videoH: CGFloat(stream.videoHeight),
                                fill: settings.fillScale
                            )
                            let dx = lastDrag.map { Int((cur.x - $0.x) * CGFloat(settings.touchSensitivity) * 2.0) } ?? 0
                            let dy = lastDrag.map { Int((cur.y - $0.y) * CGFloat(settings.touchSensitivity) * 2.0) } ?? 0
                            lastDrag = cur
                            input.sendMouseMove(x: mapped.0, y: mapped.1, dx: dx, dy: dy, visible: true)
                        }
                        .onEnded { value in
                            let moved = hypot(value.translation.width, value.translation.height)
                            if moved < 8 && (!showPad || input.gamepadMouseMode) {
                                input.mouseButton(0, down: true)
                                input.mouseButton(0, down: false)
                            }
                            lastDrag = nil
                        }
                )

            if showPad && !input.gamepadMouseMode {
                TouchControlsView(input: input, opacity: settings.virtualPadOpacity)
                    .ignoresSafeArea()
            }

            if settings.hudMode != 0 && !stream.hudSingleLine.isEmpty {
                hudOverlay
            }

            VStack {
                HStack {
                    Button {
                        settings.cycleHudMode()
                    } label: {
                        Text(settings.hudMode == 0 ? "FPS" : (settings.hudMode == 1 ? "HUD: Ayrıntı" : "HUD: Tek"))
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(Theme.mint)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(Theme.card.opacity(0.75))
                            .clipShape(Capsule())
                    }
                    Spacer()
                    Button {
                        showKeyboard.toggle()
                    } label: {
                        Image(systemName: "keyboard")
                            .foregroundColor(showKeyboard ? Theme.mint : Theme.white)
                            .padding(8)
                            .background(Theme.card.opacity(0.75))
                            .clipShape(Circle())
                    }
                    Button {
                        showMenu = true
                    } label: {
                        Image(systemName: "line.3.horizontal")
                            .foregroundColor(Theme.white)
                            .padding(8)
                            .background(Theme.card.opacity(0.75))
                            .clipShape(Circle())
                    }
                }
                .padding(.horizontal, 14)
                .padding(.top, 8)
                Spacer()
            }

            if !stream.rendered && stream.errorMessage == nil {
                VStack(spacing: 14) {
                    ProgressView()
                        .progressViewStyle(CircularProgressViewStyle(tint: Theme.mint))
                        .scaleEffect(1.3)
                    Text(gameName)
                        .font(.system(size: 18, weight: .bold))
                        .foregroundColor(Theme.white)
                    Text(stream.statusText)
                        .font(.system(size: 14))
                        .foregroundColor(Theme.sub)
                        .multilineTextAlignment(.center)
                }
                .padding(24)
                .crownCard(radius: 16)
            }

            if let err = stream.errorMessage {
                VStack(spacing: 14) {
                    Text("BOOSTEROID")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(Theme.mint)
                    Text(err)
                        .font(.system(size: 16, weight: .bold))
                        .foregroundColor(Theme.white)
                        .multilineTextAlignment(.center)
                    Button("Kütüphaneye dön") {
                        stream.disconnect()
                        onExit(false)
                    }
                    .buttonStyle(PrimaryMintButtonStyle())
                }
                .padding(24)
                .crownCard(highlighted: true, radius: 16)
                .padding(28)
            }
        }
        .statusBar(hidden: true)
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = true
            showPad = settings.showVirtualPadByDefault && !input.hasPhysicalGamepad
            input.attach(stream: stream, settings: settings)
            stream.onEnded = { onExit(true) }
            stream.start()
        }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            input.detach()
            stream.disconnect()
        }
        .sheet(isPresented: $showMenu) {
            sessionMenuSheet
        }
        .sheet(isPresented: $showKeyboard) {
            keyboardSheet
        }
    }

    private var hudOverlay: some View {
        VStack {
            if settings.hudPosition >= 2 { Spacer() }
            HStack {
                if settings.hudPosition == 1 || settings.hudPosition == 3 { Spacer() }
                Text(settings.hudMode == 1 ? stream.hudDetailed : stream.hudSingleLine)
                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                    .foregroundColor(Theme.white)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(Color.black.opacity(0.68))
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).stroke(Theme.border, lineWidth: 1))
                if settings.hudPosition == 0 || settings.hudPosition == 2 { Spacer() }
            }
            .padding(.horizontal, 12)
            .padding(settings.hudPosition < 2 ? .top : .bottom, settings.hudPosition < 2 ? 44 : 12)
            if settings.hudPosition < 2 { Spacer() }
        }
        .allowsHitTesting(false)
    }

    private var sessionMenuSheet: some View {
        NavigationView {
            List {
                Section("Kontroller") {
                    Toggle("Sanal Gamepad", isOn: $showPad)
                    Toggle("Gamepad Fare Modu (L3+R3)", isOn: Binding(
                        get: { input.gamepadMouseMode },
                        set: { _ in input.toggleGamepadMouseMode() }
                    ))
                    Button("Sanal Klavye Gönder") {
                        showMenu = false
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { showKeyboard = true }
                    }
                    Button("Performans Paneli: \(SettingsStore.hudModes[settings.hudMode])") {
                        settings.cycleHudMode()
                    }
                }
                .listRowBackground(Theme.card)

                Section("Oturum") {
                    Button("Menüye dön (oturum açık kalsın)") {
                        showMenu = false
                        stream.disconnect()
                        onExit(false)
                    }
                    .foregroundColor(Theme.sub)

                    Button("Oturumu sonlandır") {
                        showMenu = false
                        stream.terminateSession()
                    }
                    .foregroundColor(Theme.dangerFg)
                }
                .listRowBackground(Theme.card)
            }
            .navigationTitle(gameName)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Devam") { showMenu = false }.foregroundColor(Theme.mint)
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private var keyboardSheet: some View {
        NavigationView {
            VStack(spacing: 16) {
                TextField("Oyuna yazılacak metin", text: $keyboardText)
                    .textFieldStyle(.roundedBorder)
                    .autocapitalization(.none)
                    .disableAutocorrection(true)

                HStack(spacing: 10) {
                    Button("Esc") { input.enqueueKey(27) }.buttonStyle(SecondaryCardButtonStyle())
                    Button("Tab") { input.enqueueKey(9) }.buttonStyle(SecondaryCardButtonStyle())
                    Button("Sil") { input.enqueueKey(8) }.buttonStyle(SecondaryCardButtonStyle())
                    Button("Enter") { input.enqueueKey(13) }.buttonStyle(SecondaryCardButtonStyle())
                }

                Button("Metni gönder") {
                    input.typeText(keyboardText)
                    keyboardText = ""
                    showKeyboard = false
                }
                .buttonStyle(PrimaryMintButtonStyle())
                Spacer()
            }
            .padding(20)
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle("Klavye Girişi")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Kapat") { showKeyboard = false }.foregroundColor(Theme.mint)
                }
            }
        }
        .preferredColorScheme(.dark)
    }
}

private struct MetalVideoView: UIViewRepresentable {
    let stream: StreamManager
    let fill: Bool

    func makeUIView(context: Context) -> RTCMTLVideoView {
        let view = RTCMTLVideoView(frame: .zero)
        view.videoContentMode = fill ? .scaleAspectFill : .scaleAspectFit
        view.backgroundColor = .black
        stream.attach(metalView: view)
        return view
    }

    func updateUIView(_ uiView: RTCMTLVideoView, context: Context) {
        uiView.videoContentMode = fill ? .scaleAspectFill : .scaleAspectFit
    }
}
