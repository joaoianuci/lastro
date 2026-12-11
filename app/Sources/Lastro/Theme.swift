import AppKit
import SwiftUI

/// Fundo com manchas de cor suaves: dá ao vidro algo para refratar.
struct Backdrop: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ZStack {
            (scheme == .dark ? Brand.abismo : Brand.nevoa)
            GeometryReader { geo in
                let w = geo.size.width, h = geo.size.height
                blob(Brand.indigo, size: w * 0.6).position(x: w * 0.15, y: h * 0.1)
                blob(Brand.mare, size: w * 0.5).position(x: w * 0.9, y: h * 0.35)
                blob(Brand.cobre, size: w * 0.38).position(x: w * 0.45, y: h * 1.0)
            }
        }
        .ignoresSafeArea()
    }

    private func blob(_ color: Color, size: CGFloat) -> some View {
        Circle()
            .fill(color.opacity(scheme == .dark ? 0.34 : 0.28))
            .frame(width: size, height: size)
            .blur(radius: size * 0.28)
    }
}

extension View {
    /// Cartão de vidro (Liquid Glass) com cantos contínuos.
    func glassCard(cornerRadius: CGFloat = 24, padding: CGFloat = 20) -> some View {
        self.padding(padding)
            .glassEffect(.regular, in: .rect(cornerRadius: cornerRadius))
    }
}

struct SectionTitle: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text.localizedUppercase)
            .font(.caption.weight(.semibold))
            .kerning(0.8)
            .foregroundStyle(.secondary)
    }
}

struct Badge: View {
    let text: String
    var color: Color = .secondary
    var body: some View {
        Text(text)
            .font(.caption2.weight(.semibold))
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(color.opacity(0.18), in: Capsule())
            .foregroundStyle(color)
    }
}

struct ErrorBanner: View {
    let text: String
    var body: some View {
        Label(text, systemImage: "exclamationmark.triangle.fill")
            .font(.callout)
            .foregroundStyle(Cor.perigo)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassCard(cornerRadius: 16, padding: 12)
    }
}

struct EmptyState: View {
    let icon: String
    let title: String
    let detail: String
    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: icon).font(.system(size: 40, weight: .light)).foregroundStyle(.secondary)
            Text(title).font(.title3.weight(.semibold))
            Text(detail).font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
        }
        .frame(maxWidth: 360)
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

func copyToPasteboard(_ text: String) {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
}

struct CopyButton: View {
    let text: String
    var label = L("copy")
    @State private var copied = false
    var body: some View {
        Button {
            copyToPasteboard(text)
            copied = true
            Task {
                try? await Task.sleep(for: .seconds(1.2))
                copied = false
            }
        } label: {
            Label(copied ? L("copied") : label, systemImage: copied ? "checkmark" : "doc.on.doc")
        }
    }
}

/// Imagem de NFT. Só decodificadores de imagem do sistema: nada de webview nem de código remoto.
struct NFTImage: View {
    let image: String
    let template: String

    var body: some View {
        let url = nftImageUrl(image: image, ipfsGateway: template).flatMap(URL.init(string:))
        ZStack {
            Rectangle().fill(Color.primary.opacity(0.06))
            if let url {
                AsyncImage(url: url) { phase in
                    switch phase {
                    case .success(let img): img.resizable().scaledToFit()
                    case .failure: Image(systemName: "photo").font(.title2).foregroundStyle(.tertiary)
                    default: ProgressView().controlSize(.small)
                    }
                }
            } else {
                Image(systemName: "photo").font(.title2).foregroundStyle(.tertiary)
            }
        }
    }
}
