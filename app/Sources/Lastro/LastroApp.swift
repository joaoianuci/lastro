import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    /// Links esr:// chegam por Apple Event. Tratar aqui evita que o SwiftUI abra uma janela nova por link.
    private func installURLHandler() {
        NSAppleEventManager.shared().setEventHandler(
            self, andSelector: #selector(handleURL(_:reply:)),
            forEventClass: AEEventClass(kInternetEventClass), andEventID: AEEventID(kAEGetURL))
    }

    @objc private func handleURL(_ event: NSAppleEventDescriptor, reply: NSAppleEventDescriptor) {
        guard let link = event.paramDescriptor(forKeyword: keyDirectObject)?.stringValue else { return }
        Task { @MainActor in AppModel.shared.receive(link: link) }
    }

    func applicationWillFinishLaunching(_ notification: Notification) {
        installURLHandler()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        installURLHandler()
        NSApp.setActivationPolicy(.regular)
        // Para conferir o visual: LASTRO_APPEARANCE=dark ou light força o tema desta execução.
        switch ProcessInfo.processInfo.environment["LASTRO_APPEARANCE"] {
        case "dark": NSApp.appearance = NSAppearance(named: .darkAqua)
        case "light": NSApp.appearance = NSAppearance(named: .aqua)
        default: break
        }
        NSApp.activate(ignoringOtherApps: true)
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main
struct LastroApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var model = AppModel.shared

    init() {
        // Os avisos de segurança do núcleo saem no idioma da interface.
        setLanguage(tag: Bundle.main.preferredLocalizations.first ?? "pt")
    }

    var body: some Scene {
        WindowGroup("Lastro") {
            RootView()
                .environment(model)
                .frame(minWidth: 940, minHeight: 620)
        }
        .defaultSize(width: 1180, height: 760)
        .commands {
            CommandGroup(after: .toolbar) {
                Button(L("refresh")) { Task { await model.refresh() } }
                    .keyboardShortcut("r")
            }
        }
    }
}

enum Pane: String, CaseIterable, Identifiable {
    case wallet, nfts, history, permissions, multisig, sites, networks
    var id: String { rawValue }
    var title: String {
        switch self {
        case .wallet: L("tab_wallet")
        case .nfts: L("nfts")
        case .history: L("nft_history")
        case .permissions: L("permissions")
        case .multisig: L("tab_multisig")
        case .sites: L("sites")
        case .networks: L("networks")
        }
    }
    var icon: String {
        switch self {
        case .wallet: "creditcard"
        case .nfts: "square.grid.2x2"
        case .history: "clock.arrow.circlepath"
        case .permissions: "key.horizontal"
        case .multisig: "person.2.circle"
        case .sites: "link"
        case .networks: "network"
        }
    }
}

struct RootView: View {
    @Environment(AppModel.self) private var model
    @State private var pane: Pane? = Pane(rawValue: ProcessInfo.processInfo.environment["LASTRO_PANE"] ?? "") ?? .wallet
    @State private var addingAccount = false
    @State private var importingAnchor = false

    var body: some View {
        NavigationSplitView {
            sidebar
                .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 300)
        } detail: {
            ZStack {
                Backdrop()
                detail
            }
        }
        .sheet(isPresented: $addingAccount) { AddAccountView() }
        .sheet(isPresented: $importingAnchor) { AnchorImportView() }
        .sheet(item: Binding(get: { model.signingRequests.first }, set: { _ in })) { request in
            SigningRequestView(request: request) { model.finish(request) }
                .id(request.id)
        }
        .task { await model.refresh() }
    }

    private var sidebar: some View {
        List(selection: $pane) {
            BrandLockup(size: 17)
                .padding(.vertical, 6)
                .listRowSeparator(.hidden)
                .selectionDisabled()
            Section(L("section_account")) {
                AccountSwitcher(addingAccount: $addingAccount, importingAnchor: $importingAnchor)
            }
            Section(L("section_wallet")) {
                ForEach(Pane.allCases) { p in
                    Label(p.title, systemImage: p.icon).tag(p)
                }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if let network = model.network {
                HStack(spacing: 8) {
                    Circle().fill(model.loadError == nil ? Cor.sucesso : Cor.aviso).frame(width: 7, height: 7)
                    Text(network.name).font(.callout.weight(.medium))
                    if network.isTestnet { Badge(text: L("badge_testnet"), color: Cor.testnet) }
                    Spacer()
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
            }
        }
    }

    @ViewBuilder
    private var detail: some View {
        if pane == .networks {
            NetworksView()
        } else if pane == .sites {
            SitesView()
        } else if model.account == nil {
            VStack(spacing: 16) {
                BrandLockup(size: 56)
                    .padding(.bottom, 6)
                Text(L("welcome"))
                    .font(.callout).foregroundStyle(.secondary)
                    .multilineTextAlignment(.center).frame(maxWidth: 340)
                HStack(spacing: 12) {
                    Button(L("add_account")) { addingAccount = true }
                        .buttonStyle(.glassProminent)
                    Button(L("anchor_import_menu")) { importingAnchor = true }
                        .buttonStyle(.glass)
                }
                .controlSize(.large)
            }
        } else {
            switch pane ?? .wallet {
            case .wallet: WalletView()
            case .nfts: NFTsView()
            case .history: NFTHistoryView()
            case .permissions: PermissionsView()
            case .multisig: MultisigView()
            case .sites: SitesView()
            case .networks: NetworksView()
            }
        }
    }
}

struct AccountSwitcher: View {
    @Environment(AppModel.self) private var model
    @Binding var addingAccount: Bool
    @Binding var importingAnchor: Bool

    var body: some View {
        Menu {
            ForEach(model.accounts) { account in
                Button {
                    model.selectedAccountId = account.id
                } label: {
                    let net = model.network(of: account)?.name ?? "?"
                    Label(account.authority + " · " + net,
                          systemImage: account.id == model.account?.id ? "checkmark" : (account.watchOnly ? "eye" : "key"))
                }
            }
            if !model.accounts.isEmpty { Divider() }
            Button(L("add_account_menu"), systemImage: "plus") { addingAccount = true }
            Button(L("anchor_import_menu"), systemImage: "square.and.arrow.down") { importingAnchor = true }
            if let current = model.account {
                Button(L("remove_from_list", current.name), systemImage: "minus.circle") {
                    model.remove(current)
                }
            }
        } label: {
            HStack(spacing: 10) {
                Image(systemName: model.account?.watchOnly == true ? "eye.circle.fill" : "person.crop.circle.fill")
                    .font(.title2)
                    .foregroundStyle(.tint)
                VStack(alignment: .leading, spacing: 1) {
                    Text(model.account?.name ?? L("no_account")).font(.headline)
                    if let account = model.account {
                        Text(account.watchOnly ? L("watch_only_lower") : "@\(account.permission)")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
    }
}
