import SwiftUI

struct TouchControlsView: View {
    @ObservedObject var input: InputController
    var opacity: Double = 0.55

    var body: some View {
        ZStack {
            VStack {
                HStack(spacing: 12) {
                    triggerButton(label: "L2", code: 11)
                    shoulderButton(label: "L1", code: 5)
                    Spacer()
                    shoulderButton(label: "R1", code: 6)
                    triggerButton(label: "R2", code: 12)
                }
                .padding(.horizontal, 18)
                .padding(.top, 52)
                Spacer()
                HStack(alignment: .bottom) {
                    VStack(spacing: 12) {
                        HStack(spacing: 12) {
                            smallPill(label: "SEL", code: 7)
                            VirtualStickView { x, y in
                                input.sendAxis(0, value: x)
                                input.sendAxis(1, value: y)
                            }
                        }
                        DPadView(input: input)
                    }
                    Spacer()
                    VStack(spacing: 12) {
                        ABXYView(input: input)
                        HStack(spacing: 12) {
                            VirtualStickView { x, y in
                                input.sendAxis(3, value: x)
                                input.sendAxis(4, value: y)
                            }
                            smallPill(label: "STA", code: 8)
                        }
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 16)
            }
        }
        .opacity(opacity)
    }

    private func triggerButton(label: String, code: Int) -> some View {
        HoldButton(label: label, width: 62, height: 34) { down in
            input.sendButton(code, down: down)
        }
    }

    private func shoulderButton(label: String, code: Int) -> some View {
        HoldButton(label: label, width: 62, height: 34) { down in
            input.sendButton(code, down: down)
        }
    }

    private func smallPill(label: String, code: Int) -> some View {
        HoldButton(label: label, width: 46, height: 28) { down in
            input.sendButton(code, down: down)
        }
    }
}

private struct HoldButton: View {
    let label: String
    let width: CGFloat
    let height: CGFloat
    let onChange: (Bool) -> Void
    @State private var pressed = false

    var body: some View {
        Text(label)
            .font(.system(size: 12, weight: .bold))
            .foregroundColor(pressed ? Color(hex: 0x081420) : Theme.white)
            .frame(width: width, height: height)
            .background(pressed ? Theme.mint : Theme.card.opacity(0.85))
            .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .stroke(pressed ? Theme.mint : Theme.border, lineWidth: 1.2)
            )
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { _ in
                        if !pressed {
                            pressed = true
                            onChange(true)
                        }
                    }
                    .onEnded { _ in
                        pressed = false
                        onChange(false)
                    }
            )
    }
}

private struct DPadView: View {
    let input: InputController
    private let btnSize: CGFloat = 38

    var body: some View {
        VStack(spacing: 4) {
            dpadBtn("▲", code: 13)
            HStack(spacing: 4) {
                dpadBtn("◀", code: 16)
                Circle()
                    .fill(Theme.card.opacity(0.5))
                    .frame(width: btnSize - 8, height: btnSize - 8)
                dpadBtn("▶", code: 14)
            }
            dpadBtn("▼", code: 15)
        }
    }

    private func dpadBtn(_ icon: String, code: Int) -> some View {
        HoldButton(label: icon, width: btnSize, height: btnSize) { down in
            input.sendButton(code, down: down)
        }
    }
}

private struct ABXYView: View {
    let input: InputController

    var body: some View {
        VStack(spacing: 6) {
            faceBtn("Y", code: 4)
            HStack(spacing: 34) {
                faceBtn("X", code: 3)
                faceBtn("B", code: 2)
            }
            faceBtn("A", code: 1)
        }
    }

    private func faceBtn(_ label: String, code: Int) -> some View {
        HoldButton(label: label, width: 42, height: 42) { down in
            input.sendButton(code, down: down)
        }
    }
}

private struct VirtualStickView: View {
    let onMove: (Float, Float) -> Void
    @State private var offset: CGSize = .zero
    private let radius: CGFloat = 42

    var body: some View {
        ZStack {
            Circle()
                .fill(Theme.card.opacity(0.7))
                .overlay(Circle().stroke(Theme.border, lineWidth: 1.5))
                .frame(width: radius * 2, height: radius * 2)
            Circle()
                .fill(Theme.mint.opacity(0.85))
                .frame(width: 34, height: 34)
                .offset(offset)
        }
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { value in
                    let dx = value.translation.width
                    let dy = value.translation.height
                    let dist = sqrt(dx * dx + dy * dy)
                    let clamped = min(dist, radius - 14)
                    let angle = atan2(dy, dx)
                    let cx = cos(angle) * clamped
                    let cy = sin(angle) * clamped
                    offset = CGSize(width: cx, height: cy)
                    let norm = max(1, radius - 14)
                    onMove(Float(cx / norm), Float(cy / norm))
                }
                .onEnded { _ in
                    offset = .zero
                    onMove(0, 0)
                }
        )
    }
}
