import CoreGraphics

/// Geometria do logotipo "lastro": letras de traço único construídas a partir do anel da marca.
/// O "o" final é a própria marca, e o braço do "r" é um arco concêntrico que a abraça por cima.
///
/// Tudo em unidades onde 1 = diâmetro da marca (altura das minúsculas), com y para cima e a
/// linha de base em y = 0. Usado pelo app (SwiftUI) e pelo script que gera os PNGs da marca.
enum WordmarkGeometry {
    /// Espessura do traço das letras e do anel.
    static let stroke: CGFloat = 0.135
    /// Folga entre o anel e o braço do "r".
    static let embraceGap: CGFloat = 0.15

    struct Layout {
        /// Linhas centrais das letras l, a, s, t, r (para traçar com `stroke`, pontas redondas).
        let letters: CGPath
        /// Onde a marca (o "o") é desenhada.
        let mark: CGRect
        /// Caixa do logotipo inteiro, com origem em (0, 0).
        let size: CGSize
    }

    static let layout: Layout = build()

    private static func rad(_ degrees: CGFloat) -> CGFloat { degrees * .pi / 180 }

    private static func build() -> Layout {
        let w = stroke
        let r = (1 - w) / 2        // raio da linha central das letras redondas
        let asc: CGFloat = 1.42    // altura das hastes altas
        let gap: CGFloat = 0.20
        let foot: CGFloat = 0.30
        let p = CGMutablePath()
        var x: CGFloat = 0

        // l : haste alta com pé curvo
        p.move(to: CGPoint(x: x + w / 2, y: asc - w / 2))
        p.addLine(to: CGPoint(x: x + w / 2, y: w / 2 + foot))
        p.addArc(center: CGPoint(x: x + w / 2 + foot, y: w / 2 + foot), radius: foot,
                 startAngle: rad(180), endAngle: rad(262), clockwise: false)
        x += w + foot * 0.86 + gap

        // a : anel + haste à direita
        let ac = CGPoint(x: x + w / 2 + r, y: 0.5)
        p.addEllipse(in: CGRect(x: ac.x - r, y: ac.y - r, width: 2 * r, height: 2 * r))
        p.move(to: CGPoint(x: ac.x + r, y: 1 - w / 2))
        p.addLine(to: CGPoint(x: ac.x + r, y: w / 2))
        x += 1 + gap

        // s : dois arcos empilhados, um pouco alargados
        let q = (1 - w) / 4
        let stretch: CGFloat = 1.22
        let s = CGMutablePath()
        s.addArc(center: CGPoint(x: 0, y: 3 * q), radius: q, startAngle: rad(28), endAngle: rad(270), clockwise: false)
        s.addArc(center: CGPoint(x: 0, y: q), radius: q, startAngle: rad(90), endAngle: rad(-152), clockwise: true)
        p.addPath(s, transform: CGAffineTransform(translationX: x + w / 2 + q * stretch, y: w / 2).scaledBy(x: stretch, y: 1))
        x += w + 2 * q * stretch + gap

        // t : haste com pé curvo e travessão na altura das minúsculas
        let tx = x + 0.20
        p.move(to: CGPoint(x: tx, y: 1.26))
        p.addLine(to: CGPoint(x: tx, y: w / 2 + foot))
        p.addArc(center: CGPoint(x: tx + foot, y: w / 2 + foot), radius: foot,
                 startAngle: rad(180), endAngle: rad(262), clockwise: false)
        p.move(to: CGPoint(x: x + w / 2, y: 1 - w / 2))
        p.addLine(to: CGPoint(x: tx + 0.34, y: 1 - w / 2))
        x = tx + 0.34 + w / 2 + gap

        // r + o : a haste sobe até o meio do anel e o braço segue num arco concêntrico à marca
        let embrace = 0.5 + embraceGap + w / 2
        let stem = x + w / 2
        let center = CGPoint(x: stem + embrace, y: 0.5)
        p.move(to: CGPoint(x: stem, y: w / 2))
        p.addLine(to: CGPoint(x: stem, y: 0.5))
        p.addArc(center: center, radius: embrace, startAngle: rad(180), endAngle: rad(42), clockwise: true)

        let mark = CGRect(x: center.x - 0.5, y: 0, width: 1, height: 1)
        let right = max(mark.maxX, center.x + embrace * cos(rad(42)) + w / 2)
        return Layout(letters: p, mark: mark, size: CGSize(width: right, height: asc))
    }
}
