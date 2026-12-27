import Foundation
import GameController
import CoreHaptics
import UIKit
import Combine

@MainActor
final class InputController: ObservableObject {
    @Published var hasPhysicalGamepad = false
    @Published var gamepadMouseMode = false
    @Published var cursorX: Float = 0.5
    @Published var cursorY: Float = 0.5

    private weak var stream: StreamManager?
    private weak var settings: SettingsStore?
    private var controller: GCController?
    private var hapticEngine: CHHapticEngine?
    private var axes = Array(repeating: Int.min, count: 6)
    private var hat = 0
    private var padRegistered = false
    private var l3Held = false
    private var r3Held = false
    private var menuHeld = false
    private var l2MouseDown = false
    private var r2MouseDown = false
    private var mouseTimer: Timer?
    private var stickMouseX: Float = 0
    private var stickMouseY: Float = 0
    private var keyQueue: [(Int, Bool)] = []
    private var keyBusy = false
    private var observers: [NSObjectProtocol] = []

    deinit {
        mouseTimer?.invalidate()
    }

    nonisolated static func mouseStickDelta(_ axis: Float) -> Float {
        guard axis != 0 else { return 0 }
        let mag = min(1.0, abs(axis))
        let curved = mag * 0.35 + mag * mag * 0.65
        return axis < 0 ? -curved : curved
    }

    nonisolated static func mapPoint(px: CGFloat, py: CGFloat, viewW: CGFloat, viewH: CGFloat, videoW: CGFloat, videoH: CGFloat, fill: Bool) -> (Float, Float, CGFloat, CGFloat) {
        var cw = max(1, viewW)
        var ch = max(1, viewH)
        var left: CGFloat = 0
        var top: CGFloat = 0
        if videoW > 0 && videoH > 0 && viewW > 0 && viewH > 0 {
            let va = viewW / viewH
            let vida = videoW / videoH
            let fitHeight = fill ? (va < vida) : (va > vida)
            if fitHeight {
                ch = viewH
                cw = ch * vida
                left = (viewW - cw) / 2
            } else {
                cw = viewW
                ch = cw / vida
                top = (viewH - ch) / 2
            }
        }
        let nx = max(0, min(1, Float((px - left) / cw)))
        let ny = max(0, min(1, Float((py - top) / ch)))
        return (nx, ny, cw, ch)
    }

    nonisolated static func charToVk(_ raw: Character) -> (Int, Bool)? {
        var ch = raw
        switch raw {
        case "ç": ch = "c"
        case "Ç": ch = "C"
        case "ğ": ch = "g"
        case "Ğ": ch = "G"
        case "ı": ch = "i"
        case "İ": ch = "I"
        case "ö": ch = "o"
        case "Ö": ch = "O"
        case "ş": ch = "s"
        case "Ş": ch = "S"
        case "ü": ch = "u"
        case "Ü": ch = "U"
        default: break
        }
        guard let ascii = ch.asciiValue else { return nil }
        if ascii >= 97 && ascii <= 122 { return (Int(ascii - 97) + 65, false) }
        if ascii >= 65 && ascii <= 90 { return (Int(ascii), true) }
        if ascii >= 48 && ascii <= 57 { return (Int(ascii), false) }
        switch ch {
        case " ": return (32, false)
        case "\n", "\r": return (13, false)
        case "\t": return (9, false)
        case ".": return (190, false)
        case ",": return (188, false)
        case "-": return (189, false)
        case "_": return (189, true)
        case "=": return (187, false)
        case "+": return (187, true)
        case "/": return (191, false)
        case "?": return (191, true)
        case ";": return (186, false)
        case ":": return (186, true)
        case "'": return (222, false)
        case "\"": return (222, true)
        case "[": return (219, false)
        case "{": return (219, true)
        case "]": return (221, false)
        case "}": return (221, true)
        case "\\": return (220, false)
        case "|": return (220, true)
        case "`": return (192, false)
        case "~": return (192, true)
        case "!": return (49, true)
        case "@": return (50, true)
        case "#": return (51, true)
        case "$": return (52, true)
        case "%": return (53, true)
        case "^": return (54, true)
        case "&": return (55, true)
        case "*": return (56, true)
        case "(": return (57, true)
        case ")": return (48, true)
        case "<": return (188, true)
        case ">": return (190, true)
        default: return nil
        }
    }

    func attach(stream: StreamManager, settings: SettingsStore) {
        self.stream = stream
        self.settings = settings
        stream.onPadReady = { [weak self] in
            self?.ensurePadConnected()
        }
        stream.onRumble = { [weak self] large, small in
            self?.playRumble(large: large, small: small)
        }
        let nc = NotificationCenter.default
        observers.append(nc.addObserver(forName: .GCControllerDidConnect, object: nil, queue: .main) { [weak self] _ in
            self?.scanControllers()
        })
        observers.append(nc.addObserver(forName: .GCControllerDidDisconnect, object: nil, queue: .main) { [weak self] _ in
            self?.scanControllers()
        })
        observers.append(nc.addObserver(forName: .GCKeyboardDidConnect, object: nil, queue: .main) { [weak self] _ in
            self?.bindPhysicalKeyboard()
        })
        bindPhysicalKeyboard()
        scanControllers()
        ensurePadConnected()
    }

    private func bindPhysicalKeyboard() {
        guard let keyboard = GCKeyboard.coalesced?.keyboardInput else { return }
        keyboard.keyChangedHandler = { [weak self] _, _, keyCode, pressed in
            guard let vk = Self.hidToVk(keyCode) else { return }
            Task { @MainActor in
                self?.sendVirtualKey(vk, down: pressed)
            }
        }
    }

    nonisolated static func hidToVk(_ code: GCKeyCode) -> Int? {
        switch code {
        case .keyA: return 65; case .keyB: return 66; case .keyC: return 67; case .keyD: return 68
        case .keyE: return 69; case .keyF: return 70; case .keyG: return 71; case .keyH: return 72
        case .keyI: return 73; case .keyJ: return 74; case .keyK: return 75; case .keyL: return 76
        case .keyM: return 77; case .keyN: return 78; case .keyO: return 79; case .keyP: return 80
        case .keyQ: return 81; case .keyR: return 82; case .keyS: return 83; case .keyT: return 84
        case .keyU: return 85; case .keyV: return 86; case .keyW: return 87; case .keyX: return 88
        case .keyY: return 89; case .keyZ: return 90
        case .one: return 49; case .two: return 50; case .three: return 51; case .four: return 52
        case .five: return 53; case .six: return 54; case .seven: return 55; case .eight: return 56
        case .nine: return 57; case .zero: return 48
        case .returnOrEnter: return 13; case .escape: return 27; case .deleteOrBackspace: return 8
        case .tab: return 9; case .spacebar: return 32
        case .upArrow: return 38; case .downArrow: return 40; case .leftArrow: return 37; case .rightArrow: return 39
        case .leftShift: return 160; case .rightShift: return 161
        case .leftControl: return 162; case .rightControl: return 163
        case .leftAlt: return 164; case .rightAlt: return 165
        default: return nil
        }
    }

    func detach() {
        mouseTimer?.invalidate()
        mouseTimer = nil
        keyQueue.removeAll()
        for o in observers { NotificationCenter.default.removeObserver(o) }
        observers.removeAll()
        if let pad = stream?.padIndex, pad >= 0 {
            stream?.sendInput(["type": "controller", "action": "disconnected", "id": pad])
        }
        hapticEngine?.stop()
        hapticEngine = nil
        controller = nil
        padRegistered = false
        stream = nil
    }

    func ensurePadConnected() {
        guard let stream, stream.connected, !padRegistered else { return }
        padRegistered = true
        axes = Array(repeating: Int.min, count: 6)
        hat = 0
        stream.sendInput(["type": "controller", "action": "connected", "name": "Crownsoid0"])
    }

    func toggleGamepadMouseMode() {
        gamepadMouseMode.toggle()
        if gamepadMouseMode {
            neutralGamepad()
            sendMouseMove(x: cursorX, y: cursorY, dx: 0, dy: 0, visible: true)
            startMouseTick()
        } else {
            mouseTimer?.invalidate()
            mouseTimer = nil
            if l2MouseDown { l2MouseDown = false; mouseButton(2, down: false) }
            if r2MouseDown { r2MouseDown = false; mouseButton(0, down: false) }
        }
    }

    private func startMouseTick() {
        mouseTimer?.invalidate()
        mouseTimer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.gamepadMouseMode else { return }
                let sens = Float(self.settings?.touchSensitivity ?? 1.0)
                let mx = Self.mouseStickDelta(self.stickMouseX)
                let my = Self.mouseStickDelta(self.stickMouseY)
                if mx != 0 || my != 0 {
                    self.cursorX = max(0, min(1, self.cursorX + mx * 0.014 * sens))
                    self.cursorY = max(0, min(1, self.cursorY + my * 0.014 * sens))
                    self.sendMouseMove(x: self.cursorX, y: self.cursorY, dx: Int(mx * 18 * sens), dy: Int(my * 18 * sens), visible: true)
                }
            }
        }
    }

    private func scanControllers() {
        if let pad = GCController.controllers().first(where: { $0.extendedGamepad != nil }) {
            hasPhysicalGamepad = true
            if controller !== pad {
                controller = pad
                bind(pad)
                prepareHaptics(pad)
            }
            ensurePadConnected()
        } else {
            hasPhysicalGamepad = false
            controller = nil
        }
    }

    private func prepareHaptics(_ pad: GCController) {
        hapticEngine?.stop()
        hapticEngine = pad.haptics?.createEngine(withLocality: .default)
        try? hapticEngine?.start()
    }

    private func playRumble(large: Int, small: Int) {
        guard settings?.hapticsEnabled == true else { return }
        let intensity = Float(max(large, small)) / 255.0
        guard intensity > 0.02 else { return }
        if let engine = hapticEngine {
            let sharpness = Float(small) / 255.0
            let event = CHHapticEvent(
                eventType: .hapticContinuous,
                parameters: [
                    CHHapticEventParameter(parameterID: .hapticIntensity, value: intensity),
                    CHHapticEventParameter(parameterID: .hapticSharpness, value: max(0.1, sharpness))
                ],
                relativeTime: 0,
                duration: 0.14
            )
            if let pattern = try? CHHapticPattern(events: [event], parameters: []),
               let player = try? engine.makePlayer(with: pattern) {
                try? player.start(atTime: 0)
            }
        } else if !hasPhysicalGamepad {
            UIImpactFeedbackGenerator(style: intensity > 0.6 ? .heavy : .light).impactOccurred(intensity: CGFloat(intensity))
        }
    }

    private func bind(_ pad: GCController) {
        guard let gp = pad.extendedGamepad else { return }
        let dz = settings?.deadzone ?? 0.10

        func mapBtn(_ btn: GCControllerButtonInput?, code: Int) {
            btn?.pressedChangedHandler = { [weak self] _, _, pressed in
                Task { @MainActor in
                    guard let self else { return }
                    if self.gamepadMouseMode {
                        if code == 1 || code == 6 { self.mouseButton(0, down: pressed); return }
                        if code == 2 || code == 5 { self.mouseButton(2, down: pressed); return }
                        return
                    }
                    self.sendButton(code, down: pressed)
                }
            }
        }
        mapBtn(gp.buttonA, code: 1)
        mapBtn(gp.buttonB, code: 2)
        mapBtn(gp.buttonX, code: 3)
        mapBtn(gp.buttonY, code: 4)
        mapBtn(gp.leftShoulder, code: 5)
        mapBtn(gp.rightShoulder, code: 6)
        mapBtn(gp.buttonOptions, code: 7)

        gp.buttonMenu.pressedChangedHandler = { [weak self] _, _, pressed in
            Task { @MainActor in
                guard let self else { return }
                self.menuHeld = pressed
                if pressed && self.r3Held {
                    self.toggleGamepadMouseMode()
                    return
                }
                if !self.gamepadMouseMode { self.sendButton(8, down: pressed) }
            }
        }
        gp.leftThumbstickButton?.pressedChangedHandler = { [weak self] _, _, pressed in
            Task { @MainActor in
                guard let self else { return }
                self.l3Held = pressed
                if pressed && self.r3Held { self.toggleGamepadMouseMode(); return }
                if !self.gamepadMouseMode { self.sendButton(9, down: pressed) }
            }
        }
        gp.rightThumbstickButton?.pressedChangedHandler = { [weak self] _, _, pressed in
            Task { @MainActor in
                guard let self else { return }
                self.r3Held = pressed
                if pressed && (self.l3Held || self.menuHeld) { self.toggleGamepadMouseMode(); return }
                if !self.gamepadMouseMode { self.sendButton(10, down: pressed) }
            }
        }

        gp.leftTrigger.valueChangedHandler = { [weak self] _, value, pressed in
            Task { @MainActor in
                guard let self else { return }
                if self.gamepadMouseMode {
                    if pressed != self.l2MouseDown {
                        self.l2MouseDown = pressed
                        self.mouseButton(2, down: pressed)
                    }
                    return
                }
                self.sendAxis(2, value: value * 2 - 1)
            }
        }
        gp.rightTrigger.valueChangedHandler = { [weak self] _, value, pressed in
            Task { @MainActor in
                guard let self else { return }
                if self.gamepadMouseMode {
                    if pressed != self.r2MouseDown {
                        self.r2MouseDown = pressed
                        self.mouseButton(0, down: pressed)
                    }
                    return
                }
                self.sendAxis(5, value: value * 2 - 1)
            }
        }
        gp.leftThumbstick.valueChangedHandler = { [weak self] _, x, y in
            Task { @MainActor in
                guard let self else { return }
                let cx = abs(x) < dz ? 0 : x
                let cy = abs(y) < dz ? 0 : -y
                if self.gamepadMouseMode {
                    self.stickMouseX = cx
                    self.stickMouseY = cy
                    return
                }
                self.sendAxis(0, value: cx)
                self.sendAxis(1, value: cy)
            }
        }
        gp.rightThumbstick.valueChangedHandler = { [weak self] _, x, y in
            Task { @MainActor in
                guard let self else { return }
                let cx = abs(x) < dz ? 0 : x
                let cy = abs(y) < dz ? 0 : -y
                if self.gamepadMouseMode {
                    if abs(cy) > 0.45 {
                        self.sendWheel(cy > 0 ? 1 : -1)
                    }
                    return
                }
                self.sendAxis(3, value: cx)
                self.sendAxis(4, value: cy)
            }
        }
        gp.dpad.valueChangedHandler = { [weak self] _, x, y in
            Task { @MainActor in
                guard let self else { return }
                let mask = (y > 0.5 ? 1 : 0) | (x > 0.5 ? 2 : 0) | (y < -0.5 ? 4 : 0) | (x < -0.5 ? 8 : 0)
                if self.gamepadMouseMode {
                    if y > 0.5 { self.sendWheel(-1) }
                    else if y < -0.5 { self.sendWheel(1) }
                    return
                }
                self.sendHat(mask)
            }
        }
    }

    func sendButton(_ button: Int, down: Bool) {
        ensurePadConnected()
        guard let pad = stream?.padIndex, pad >= 0 else { return }
        if button <= 10 {
            stream?.sendInput(["type": "controller", "action": "button", "id": pad, "button": button - 1, "value": down ? 1 : 0])
        } else if button == 11 {
            sendAxis(2, value: down ? 1 : -1)
        } else if button == 12 {
            sendAxis(5, value: down ? 1 : -1)
        } else if button >= 13 && button <= 16 {
            let bit = 1 << (button - 13)
            sendHat(down ? (hat | bit) : (hat & ~bit))
        }
    }

    func sendAxis(_ index: Int, value: Float) {
        guard let pad = stream?.padIndex, pad >= 0, (0..<6).contains(index) else { return }
        let clamped = max(-1, min(1, value))
        let scaled = Int((clamped * 32767.0).rounded())
        if abs(axes[index] - scaled) > 250 || (scaled == 0 && axes[index] != 0) {
            axes[index] = scaled
            stream?.sendInput(["type": "controller", "action": "axes", "id": pad, "axes": index, "value": scaled])
        }
    }

    func sendHat(_ value: Int) {
        guard let pad = stream?.padIndex, pad >= 0, value != hat else { return }
        hat = value
        stream?.sendInput(["type": "controller", "action": "pad", "id": pad, "hat": hat])
    }

    func neutralGamepad() {
        for i in 1...10 { sendButton(i, down: false) }
        for i in 0..<6 { sendAxis(i, value: (i == 2 || i == 5) ? -1 : 0) }
        sendHat(0)
    }

    func sendMouseMove(x: Float, y: Float, dx: Int, dy: Int, visible: Bool) {
        cursorX = x
        cursorY = y
        stream?.sendInput([
            "type": "mouse", "action": "move",
            "X": x, "Y": y, "offsetX": dx, "offsetY": dy, "isVisible": visible
        ])
    }

    func mouseButton(_ button: Int, down: Bool) {
        stream?.sendInput(["type": "mouse", "action": "button", "btn": button, "isPressed": down])
    }

    func sendWheel(_ deltaY: Int) {
        stream?.sendInput(["type": "mouse", "action": "wheel", "deltaY": deltaY])
    }

    func sendVirtualKey(_ vk: Int, down: Bool) {
        stream?.sendInput(["type": "keyboard", "action": "button", "isPressed": down, "code": vk])
    }

    func enqueueKey(_ vk: Int, shift: Bool = false) {
        guard keyQueue.count < 256 else { return }
        keyQueue.append((vk, shift))
        pumpKeys()
    }

    func typeText(_ text: String) {
        for ch in text.prefix(128) {
            if let mapped = Self.charToVk(ch) {
                enqueueKey(mapped.0, shift: mapped.1)
            }
        }
    }

    private func pumpKeys() {
        guard !keyBusy, !keyQueue.isEmpty else { return }
        keyBusy = true
        let (vk, shift) = keyQueue.removeFirst()
        if shift { sendVirtualKey(160, down: true) }
        sendVirtualKey(vk, down: true)
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(40)) { [weak self] in
            guard let self else { return }
            self.sendVirtualKey(vk, down: false)
            if shift { self.sendVirtualKey(160, down: false) }
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(20)) { [weak self] in
                self?.keyBusy = false
                self?.pumpKeys()
            }
        }
    }
}
