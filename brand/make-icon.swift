// Desenha o ícone e o logotipo da Lastro.
// Uso: swiftc brand/make-icon.swift app/Sources/Lastro/WordmarkGeometry.swift -o /tmp/make-icon && /tmp/make-icon brand
import AppKit

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let indigo = NSColor(srgbRed: 0.357, green: 0.424, blue: 1.0, alpha: 1)
let mare = NSColor(srgbRed: 0.098, green: 0.776, blue: 0.784, alpha: 1)
let abismo = NSColor(srgbRed: 0.043, green: 0.071, blue: 0.125, alpha: 1)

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

/// Anel com a metade de baixo cheia, dentro de `rect` (origem embaixo, como no AppKit).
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

// Ícone do app: placa escura com brilho, marca clara.
let icon = bitmap(1024, 1024) { r in
    let plate = r.insetBy(dx: 100, dy: 100)
    let shape = NSBezierPath(roundedRect: plate, xRadius: 185, yRadius: 185)
    NSGradient(colors: [NSColor(srgbRed: 0.10, green: 0.13, blue: 0.26, alpha: 1), abismo])!.draw(in: shape, angle: -90)
    NSGraphicsContext.saveGraphicsState()
    shape.addClip()
    NSGradient(colors: [indigo.withAlphaComponent(0.55), .clear])!
        .draw(fromCenter: CGPoint(x: 300, y: 820), radius: 0, toCenter: CGPoint(x: 300, y: 820), radius: 560, options: [])
    NSGradient(colors: [mare.withAlphaComponent(0.40), .clear])!
        .draw(fromCenter: CGPoint(x: 800, y: 220), radius: 0, toCenter: CGPoint(x: 800, y: 220), radius: 520, options: [])
    NSGraphicsContext.restoreGraphicsState()
    NSColor.white.withAlphaComponent(0.14).setStroke()
    let edge = NSBezierPath(roundedRect: plate.insetBy(dx: 3, dy: 3), xRadius: 182, yRadius: 182)
    edge.lineWidth = 6
    edge.stroke()
    drawMark(in: r.insetBy(dx: 292, dy: 292),
             gradient: NSGradient(colors: [.white, NSColor(srgbRed: 0.78, green: 0.93, blue: 1.0, alpha: 1)])!)
}
try icon.write(to: out.appendingPathComponent("icon-1024.png"))

// Logotipo sobre fundo claro e escuro, com a geometria compartilhada com o app.
// Compilar junto com ../app/Sources/Lastro/WordmarkGeometry.swift.
let layout = WordmarkGeometry.layout
for (name, bg, fg) in [("logo-claro", NSColor(srgbRed: 0.941, green: 0.949, blue: 0.980, alpha: 1), abismo),
                       ("logo-escuro", abismo, NSColor.white)] {
    let d: CGFloat = 300, margin: CGFloat = 170
    let width = Int(layout.size.width * d + margin * 2), height = Int(layout.size.height * d + margin * 2)
    let logo = bitmap(width, height) { r in
        bg.setFill()
        r.fill()
        let ctx = NSGraphicsContext.current!.cgContext
        ctx.saveGState()
        ctx.translateBy(x: margin, y: margin)
        ctx.scaleBy(x: d, y: d)
        ctx.addPath(layout.letters)
        ctx.setStrokeColor(fg.cgColor)
        ctx.setLineWidth(WordmarkGeometry.stroke)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        ctx.strokePath()
        ctx.restoreGState()
        let m = layout.mark
        drawMark(in: CGRect(x: margin + m.minX * d, y: margin + m.minY * d, width: m.width * d, height: m.height * d),
                 gradient: NSGradient(colors: [indigo, mare])!, strokeRatio: WordmarkGeometry.stroke)
    }
    try logo.write(to: out.appendingPathComponent("\(name).png"))
}
