import AppKit
import SwiftUI

/// Identidade da Lastro.
/// Lastro é o peso que mantém o barco estável e, em finanças, o que dá garantia ao valor.
/// A marca é um anel com a metade de baixo cheia: um casco com lastro, uma moeda com reserva.
enum Brand {
    static let abismo = Color(red: 0.043, green: 0.071, blue: 0.125)   // #0B1220 fundo escuro
    static let indigo = Color(red: 0.357, green: 0.424, blue: 1.0)     // #5B6CFF cor principal
    static let mare = Color(red: 0.098, green: 0.776, blue: 0.784)     // #19C6C8 apoio
    static let cobre = Color(red: 0.949, green: 0.651, blue: 0.353)    // #F2A65A valor (o metal do lastro)
    static let nevoa = Color(red: 0.941, green: 0.949, blue: 0.980)    // #F0F2FA fundo claro

    static let gradient = LinearGradient(colors: [indigo, mare], startPoint: .topLeading, endPoint: .bottomTrailing)
}

/// Linha d'água levemente ondulada que fecha a metade de baixo do anel.
struct BallastFill: Shape {
    func path(in rect: CGRect) -> Path {
        let w = rect.width, h = rect.height
        var path = Path()
        path.move(to: CGPoint(x: 0, y: h * 0.50))
        path.addCurve(to: CGPoint(x: w, y: h * 0.46),
                      control1: CGPoint(x: w * 0.30, y: h * 0.38),
                      control2: CGPoint(x: w * 0.66, y: h * 0.60))
        path.addLine(to: CGPoint(x: w, y: h))
        path.addLine(to: CGPoint(x: 0, y: h))
        path.closeSubpath()
        return path
    }
}

struct BrandMark: View {
    var size: CGFloat = 28
    var strokeRatio: CGFloat = 0.105

    var body: some View {
        let stroke = size * strokeRatio
        ZStack {
            Circle().strokeBorder(Brand.gradient, lineWidth: stroke)
            BallastFill()
                .fill(Brand.gradient)
                .clipShape(Circle().inset(by: stroke * 1.55))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Logotipo "lastro": letras desenhadas a partir do anel, com o "r" abraçando a marca.
/// `size` é o diâmetro da marca, que é também a altura das minúsculas.
struct BrandLockup: View {
    var size: CGFloat = 22

    var body: some View {
        let layout = WordmarkGeometry.layout
        // A geometria tem y para cima; o SwiftUI, para baixo.
        let flip = CGAffineTransform(translationX: 0, y: layout.size.height * size).scaledBy(x: size, y: -size)
        ZStack(alignment: .topLeading) {
            Path(layout.letters)
                .applying(flip)
                .stroke(Color.primary, style: StrokeStyle(lineWidth: WordmarkGeometry.stroke * size,
                                                          lineCap: .round, lineJoin: .round))
            BrandMark(size: size, strokeRatio: WordmarkGeometry.stroke)
                .offset(x: layout.mark.minX * size, y: (layout.size.height - layout.mark.maxY) * size)
        }
        .frame(width: layout.size.width * size, height: layout.size.height * size, alignment: .topLeading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Lastro")
    }
}

/// Cores com significado (ver design/colors.md). Água é fundo e ação, cobre é valor, sinais só avisam estado.
/// As telas usam estes papéis, nunca uma cor solta.
enum Cor {
    private static func par(_ escuro: UInt32, _ claro: UInt32) -> Color {
        func ns(_ hex: UInt32) -> NSColor {
            NSColor(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                    blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
        }
        return Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .vibrantDark]) != nil ? ns(escuro) : ns(claro)
        })
    }
    /// A ação da tela, links e o que está selecionado.
    /// No Mac segue a cor de destaque do sistema, para os botões nativos de vidro continuarem legíveis.
    static let primaria = Color.accentColor
    /// Valor: símbolo do token, destaque de saldo. No máximo um por tela.
    static let destaque = par(0xF2A65A, 0x86510E)
    static let sucesso = par(0x59D68A, 0x166A39)
    /// Pede atenção, mas dá para seguir.
    static let aviso = par(0xF2D25C, 0x7A5800)
    /// Erro ou ação sem volta.
    static let perigo = par(0xFF8588, 0xAD2328)
    /// Só a marca de rede de teste.
    static let testnet = par(0xC3A2FF, 0x6638CC)
}
