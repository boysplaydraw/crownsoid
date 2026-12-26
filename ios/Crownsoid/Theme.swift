import SwiftUI

enum Theme {
    static let bg = Color(hex: 0x080D14)
    static let side = Color(hex: 0x0C131C)
    static let card = Color(hex: 0x111924)
    static let cardHi = Color(hex: 0x172436)
    static let border = Color(hex: 0x223044)
    static let edge = Color(hex: 0x1B2636)
    static let mint = Color(hex: 0x65EFD1)
    static let accentBg = Color(hex: 0x12332E)
    static let accentBorder = Color(hex: 0x1F5950)
    static let white = Color(hex: 0xF2F6FF)
    static let sub = Color(hex: 0xB8C7DC)
    static let dim = Color(hex: 0x9AB0C9)
    static let muted = Color(hex: 0x647892)
    static let dangerBg = Color(hex: 0x381A1E)
    static let dangerBorder = Color(hex: 0x5C2A30)
    static let dangerFg = Color(hex: 0xFF9B93)
    static let warn = Color(hex: 0xFFCE6C)
    static let warnBg = Color(hex: 0x2A2417)
    static let warnBorder = Color(hex: 0x544524)
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }
}

struct CrownLogoShape: Shape {
    func path(in rect: CGRect) -> Path {
        let sx = rect.width / 256.0
        let sy = rect.height / 256.0
        var p = Path()
        p.move(to: CGPoint(x: 56 * sx, y: 86 * sy))
        p.addLine(to: CGPoint(x: 100 * sx, y: 116 * sy))
        p.addLine(to: CGPoint(x: 128 * sx, y: 66 * sy))
        p.addLine(to: CGPoint(x: 156 * sx, y: 116 * sy))
        p.addLine(to: CGPoint(x: 200 * sx, y: 86 * sy))
        p.addLine(to: CGPoint(x: 182 * sx, y: 158 * sy))
        p.addLine(to: CGPoint(x: 74 * sx, y: 158 * sy))
        p.closeSubpath()
        p.addRoundedRect(
            in: CGRect(x: 75 * sx, y: 169 * sy, width: 106 * sx, height: 14 * sy),
            cornerSize: CGSize(width: 7 * sx, height: 7 * sy)
        )
        return p
    }
}

struct CrownLogoView: View {
    var size: CGFloat = 32
    var showBadge: Bool = false

    var body: some View {
        ZStack {
            if showBadge {
                RoundedRectangle(cornerRadius: size * 0.22, style: .continuous)
                    .fill(Theme.bg)
                    .overlay(
                        RoundedRectangle(cornerRadius: size * 0.22, style: .continuous)
                            .stroke(Theme.border, lineWidth: max(1, size * 0.03))
                    )
            }
            CrownLogoShape()
                .fill(Theme.mint)
                .padding(showBadge ? size * 0.06 : 0)
        }
        .frame(width: size, height: size)
    }
}

struct CrownCardModifier: ViewModifier {
    var highlighted: Bool = false
    var radius: CGFloat = 14

    func body(content: Content) -> some View {
        content
            .background(highlighted ? Theme.cardHi : Theme.card)
            .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .stroke(highlighted ? Theme.mint : Theme.border, lineWidth: highlighted ? 1.5 : 1)
            )
    }
}

extension View {
    func crownCard(highlighted: Bool = false, radius: CGFloat = 14) -> some View {
        modifier(CrownCardModifier(highlighted: highlighted, radius: radius))
    }
}

struct PrimaryMintButtonStyle: ButtonStyle {
    var enabled: Bool = true
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 16, weight: .bold))
            .foregroundColor(Color(hex: 0x081420))
            .frame(maxWidth: .infinity)
            .padding(.vertical, 13)
            .padding(.horizontal, 16)
            .background(
                enabled
                    ? Theme.mint.opacity(configuration.isPressed ? 0.8 : 1.0)
                    : Theme.muted.opacity(0.4)
            )
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

struct SecondaryCardButtonStyle: ButtonStyle {
    var destructive: Bool = false
    var active: Bool = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 15, weight: .semibold))
            .foregroundColor(destructive ? Theme.dangerFg : (active ? Theme.mint : Theme.white))
            .frame(maxWidth: .infinity)
            .padding(.vertical, 12)
            .padding(.horizontal, 14)
            .background(
                (destructive ? Theme.dangerBg : (active ? Theme.accentBg : Theme.card))
                    .opacity(configuration.isPressed ? 0.75 : 1.0)
            )
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .stroke(
                        destructive ? Theme.dangerBorder : (active ? Theme.mint : Theme.border),
                        lineWidth: active ? 1.5 : 1
                    )
            )
    }
}
