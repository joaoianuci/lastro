// Desenha opções de logotipo da Lastro lado a lado. Uso: wordmark-options <pasta de saída>
import AppKit

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let indigo = NSColor(srgbRed: 0.357, green: 0.424, blue: 1.0, alpha: 1)
let mare = NSColor(srgbRed: 0.098, green: 0.776, blue: 0.784, alpha: 1)
let abismo = NSColor(srgbRed: 0.043, green: 0.071, blue: 0.125, alpha: 1)
let nevoa = NSColor(srgbRed: 0.941, green: 0.949, blue: 0.980, alpha: 1)
let brand = NSGradient(colors: [indigo, mare])!

func bitmap(_ w: Int, _ h: Int, _ draw: (CGRect) -> Void) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    draw(CGRect(x: 0, y: 0, width: w, height: h))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

/// A marca: anel com a metade de baixo cheia.
func drawMark(in rect: CGRect, gradient: NSGradient, strokeRatio: CGFloat = 0.105) {
    let s = rect.width, stroke = s * strokeRatio
    let ring = NSBezierPath(ovalIn: rect)
    ring.append(NSBezierPath(ovalIn: rect.insetBy(dx: stroke, dy: stroke)).reversed)
    gradient.draw(in: ring, angle: -45)
    NSGraphicsContext.saveGraphicsState()
    NSBezierPath(ovalIn: rect.insetBy(dx: stroke * 1.55, dy: stroke * 1.55)).addClip()
    let x = rect.minX, top = rect.maxY
    let wave = NSBezierPath()
    wave.move(to: CGPoint(x: x, y: top - s * 0.50))
    wave.curve(to: CGPoint(x: x + s, y: top - s * 0.46),
               controlPoint1: CGPoint(x: x + s * 0.30, y: top - s * 0.38),
               controlPoint2: CGPoint(x: x + s * 0.66, y: top - s * 0.60))
    wave.line(to: CGPoint(x: x + s, y: rect.minY))
    wave.line(to: CGPoint(x: x, y: rect.minY))
    wave.close()
    gradient.draw(in: wave, angle: -45)
    NSGraphicsContext.restoreGraphicsState()
}

func text(_ string: String, font: NSFont, color: NSColor, kern: CGFloat = 0) -> NSAttributedString {
    NSAttributedString(string: string, attributes: [.font: font, .foregroundColor: color, .kern: kern])
}

/// Marca à esquerda + texto numa fonte do sistema.
func lockup(_ string: String, font: NSFont, kern: CGFloat, color: NSColor, at origin: CGPoint, markSize: CGFloat) {
    drawMark(in: CGRect(x: origin.x, y: origin.y - markSize / 2, width: markSize, height: markSize), gradient: brand)
    let t = text(string, font: font, color: color, kern: kern)
    // centraliza pela altura das minúsculas
    let y = origin.y - font.xHeight / 2 + font.descender
    t.draw(at: CGPoint(x: origin.x + markSize * 1.28, y: y - (t.size().height - font.ascender + font.descender) * 0 ))
}

/// Opção D: letras desenhadas a partir da geometria do anel. Traço único, pontas redondas,
/// e o "o" final é a própria marca.
func customWordmark(at origin: CGPoint, d: CGFloat, color: NSColor) -> CGFloat {
    let w = d * 0.135            // espessura do traço
    let r = (d - w) / 2          // raio da linha central das letras redondas
    let asc = d * 1.42           // altura das hastes altas
    let gap = d * 0.20
    let base = origin.y
    var x = origin.x
    color.setStroke()

    func path() -> NSBezierPath {
        let p = NSBezierPath()
        p.lineWidth = w
        p.lineCapStyle = .round
        p.lineJoinStyle = .round
        return p
    }

    // l : haste alta com pé curvo
    do {
        let foot = d * 0.30
        let p = path()
        p.move(to: CGPoint(x: x + w / 2, y: base + asc - w / 2))
        p.line(to: CGPoint(x: x + w / 2, y: base + w / 2 + foot))
        p.appendArc(withCenter: CGPoint(x: x + w / 2 + foot, y: base + w / 2 + foot), radius: foot,
                    startAngle: 180, endAngle: 262, clockwise: false)
        p.stroke()
        x += w + foot * 0.86 + gap
    }
    // a : anel + haste à direita
    do {
        let c = CGPoint(x: x + w / 2 + r, y: base + d / 2)
        let p = path()
        p.appendOval(in: CGRect(x: c.x - r, y: c.y - r, width: 2 * r, height: 2 * r))
        p.move(to: CGPoint(x: c.x + r, y: base + d - w / 2))
        p.line(to: CGPoint(x: c.x + r, y: base + w / 2))
        p.stroke()
        x += d + gap
    }
    // s : dois arcos empilhados
    do {
        let q = (d - w) / 4
        let stretch: CGFloat = 1.22
        let cx = x + w / 2 + q * stretch
        let p = path()
        p.appendArc(withCenter: CGPoint(x: 0, y: 3 * q), radius: q, startAngle: 28, endAngle: 270, clockwise: false)
        p.appendArc(withCenter: CGPoint(x: 0, y: q), radius: q, startAngle: 90, endAngle: -152, clockwise: true)
        var t = AffineTransform(translationByX: cx, byY: base + w / 2)
        t.scale(x: stretch, y: 1)
        p.transform(using: t)
        p.lineWidth = w
        p.stroke()
        x += w + 2 * q * stretch + gap
    }
    // t : haste com pé curvo e travessão na altura do x
    do {
        let foot = d * 0.30
        let sx = x + d * 0.20
        let p = path()
        p.move(to: CGPoint(x: sx, y: base + d * 1.26))
        p.line(to: CGPoint(x: sx, y: base + w / 2 + foot))
        p.appendArc(withCenter: CGPoint(x: sx + foot, y: base + w / 2 + foot), radius: foot,
                    startAngle: 180, endAngle: 262, clockwise: false)
        p.move(to: CGPoint(x: x + w / 2, y: base + d - w / 2))
        p.line(to: CGPoint(x: sx + d * 0.34, y: base + d - w / 2))
        p.stroke()
        x = sx + max(d * 0.34, foot * 0.86) + w / 2 + gap
    }
    // r : haste + ombro
    do {
        let sr = r * 0.82
        let p = path()
        p.move(to: CGPoint(x: x + w / 2, y: base + d - w / 2))
        p.line(to: CGPoint(x: x + w / 2, y: base + w / 2))
        p.move(to: CGPoint(x: x + w / 2, y: base + d - w / 2 - sr))
        p.appendArc(withCenter: CGPoint(x: x + w / 2 + sr, y: base + d - w / 2 - sr), radius: sr,
                    startAngle: 180, endAngle: 52, clockwise: true)
        p.stroke()
        x += w / 2 + sr * 1.62 + w / 2 + gap * 0.75
    }
    // o : a marca
    drawMark(in: CGRect(x: x, y: base, width: d, height: d), gradient: brand, strokeRatio: 0.135)
    return x + d - origin.x
}

func font(_ name: String, _ size: CGFloat) -> NSFont {
    NSFont(name: name, size: size) ?? NSFont.systemFont(ofSize: size)
}

let W = 2000, rowH = 400
let rows = 4
for (file, bg, fg, sub) in [("opcoes-logotipo-escuro", abismo, NSColor.white, NSColor(white: 1, alpha: 0.55)),
                            ("opcoes-logotipo-claro", nevoa, abismo, NSColor(white: 0, alpha: 0.5))] {
    let png = bitmap(W, rowH * rows) { r in
        bg.setFill()
        r.fill()
        let label = NSFont.systemFont(ofSize: 30, weight: .semibold)
        func row(_ i: Int) -> CGFloat { CGFloat(rowH * (rows - 1 - i)) }
        func caption(_ i: Int, _ s: String) {
            text(s, font: label, color: sub, kern: 1).draw(at: CGPoint(x: 90, y: row(i) + CGFloat(rowH) - 70))
            if i > 0 {
                sub.withAlphaComponent(0.18).setFill()
                CGRect(x: 90, y: row(i) + CGFloat(rowH) - 1, width: CGFloat(W) - 180, height: 2).fill()
            }
        }

        caption(0, "A  ·  DESENHADA À MÃO A PARTIR DO ANEL (o “o” é a marca)")
        _ = customWordmark(at: CGPoint(x: 150, y: row(0) + 95), d: 150, color: fg)

        caption(1, "B  ·  DIDOT, CAIXA BAIXA: ALTO CONTRASTE, EDITORIAL")
        lockup("lastro", font: font("Didot-Bold", 210), kern: -4, color: fg,
               at: CGPoint(x: 150, y: row(1) + 150), markSize: 170)

        caption(2, "C  ·  SF EXPANDIDA PESADA: TÉCNICA, LARGA, MODERNA")
        lockup("LASTRO", font: NSFont.systemFont(ofSize: 150, weight: .heavy, width: .expanded), kern: 10, color: fg,
               at: CGPoint(x: 150, y: row(2) + 150), markSize: 170)

        caption(3, "D  ·  BODONI ITÁLICA: CLÁSSICA, COM MOVIMENTO")
        lockup("Lastro", font: font("BodoniSvtyTwoITCTT-BookIta", 220), kern: 0, color: fg,
               at: CGPoint(x: 150, y: row(3) + 150), markSize: 170)
    }
    try png.write(to: out.appendingPathComponent("\(file).png"))
}
