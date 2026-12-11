import AppKit
import SwiftUI

/// Um link de assinatura que chegou de um site (esr://…).
struct SigningLink: Identifiable, Hashable {
    let id = UUID()
    let uri: String

    static let schemes = ["esr", "esr-anchor", "web+esr"]
}

/// Ações de uma transação, campo a campo, como serão assinadas.
struct ActionListView: View {
    let tx: PreparedTx

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ForEach(Array(tx.actions.enumerated()), id: \.offset) { _, action in
                VStack(alignment: .leading, spacing: 8) {
                    if action.contract.isEmpty && action.action == "identity" {
                        Label(L("identity_proof"), systemImage: "person.badge.key").font(.headline)
                        Text(L("identity_proof_detail"))
                            .font(.callout).foregroundStyle(.secondary)
                    } else {
                        HStack {
                            Text(verbatim: "\(action.contract)::\(action.action)").font(.headline.monospaced())
                            Spacer()
                            if action.irreversible { Badge(text: L("badge_irreversible"), color: Cor.perigo) }
                        }
                    }
                    Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 6) {
                        ForEach(action.fields, id: \.name) { field in
                            GridRow {
                                Text(field.name).font(.callout).foregroundStyle(.secondary)
                                    .gridColumnAlignment(.leading)
                                Text(field.value.isEmpty ? "—" : field.value)
                                    .font(.callout.monospaced())
                                    .textSelection(.enabled)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }
                    }
                    Text(L("authorized_by", action.authorization))
                        .font(.caption).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .glassCard(cornerRadius: 18, padding: 14)
            }
            if !tx.expiration.hasPrefix("1970") {
                Text(L("expires_at", tx.expiration)).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// Pedido vindo de um site: mostrar exatamente o que será assinado, e só assinar com o OK da pessoa.
struct SigningRequestView: View {
    @Environment(AppModel.self) private var model
    let request: SigningLink
    let onClose: () -> Void

    @State private var info: EsrInfo?
    @State private var accountId: UUID?
    @State private var resolved: EsrResolved?
    @State private var signed: SignedTx?
    @State private var broadcastId: String?
    @State private var finished = false
    @State private var working = false
    @State private var error: String?
    @State private var invalid: String?

    /// Contas com chave, nas redes que o pedido aceita.
    private var candidates: [Account] {
        guard let info else { return [] }
        return model.accounts.filter { account in
            guard !account.watchOnly, let network = model.network(of: account) else { return false }
            return info.chainIds.isEmpty || info.chainIds.contains(network.chainId.lowercased())
        }
    }

    private var account: Account? { candidates.first { $0.id == accountId } }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            header
            if let invalid {
                ErrorBanner(text: invalid)
                Spacer()
            } else if finished {
                done
            } else {
                site
                accountPicker
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        ForEach(resolved?.warnings ?? [], id: \.self) { warning in
                            Label(warning, systemImage: "exclamationmark.octagon.fill")
                                .font(.callout.weight(.medium))
                                .foregroundStyle(Cor.perigo)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .glassCard(cornerRadius: 16, padding: 12)
                        }
                        if let resolved {
                            ActionListView(tx: resolved.prepared)
                        } else if error == nil && info != nil && !candidates.isEmpty {
                            HStack(spacing: 10) {
                                ProgressView().controlSize(.small)
                                Text(L("reading_request")).foregroundStyle(.secondary)
                            }
                            .frame(maxWidth: .infinity, minHeight: 120)
                        }
                    }
                }
                if let error { ErrorBanner(text: error) }
            }
            footer
        }
        .padding(24)
        .frame(width: 600)
        .frame(minHeight: 460)
        .interactiveDismissDisabled()
        .task { await load() }
    }

    private var header: some View {
        HStack {
            Image(systemName: info?.isIdentity == true ? "person.badge.key.fill" : "signature")
                .font(.title2).foregroundStyle(.tint)
            Text(info?.isIdentity == true ? L("sign_in_to_site") : L("signing_request"))
                .font(.title2.weight(.semibold))
            Spacer()
            if let account, let network = model.network(of: account) {
                Badge(text: network.name.uppercased(), color: network.isTestnet ? Cor.testnet : .secondary)
            }
        }
    }

    @ViewBuilder
    private var site: some View {
        if let info {
            VStack(alignment: .leading, spacing: 4) {
                if !info.app.isEmpty {
                    Text(L("site_identifies_as", info.app)).font(.callout.weight(.medium))
                }
                Text(info.callbackHost.isEmpty
                     ? L("callback_unknown")
                     : L("callback_to", info.callbackHost))
                    .font(.callout)
                Text(L("request_external_warning"))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    @ViewBuilder
    private var accountPicker: some View {
        if info != nil {
            if candidates.isEmpty {
                ErrorBanner(text: L("no_account_for_request"))
            } else {
                Picker(L("sign_as"), selection: $accountId) {
                    ForEach(candidates) { account in
                        Text(verbatim: "\(account.authority) · \(model.network(of: account)?.name ?? "?")").tag(Optional(account.id))
                    }
                }
                .disabled(working || signed != nil)
                .onChange(of: accountId) { old, _ in
                    if old != nil { Task { await resolve() } }
                }
            }
        }
    }

    private var done: some View {
        VStack(spacing: 14) {
            Image(systemName: "checkmark.circle.fill").font(.system(size: 54)).foregroundStyle(Cor.sucesso)
            Text(info?.isIdentity == true ? L("identity_confirmed") : (broadcastId == nil ? L("signature_delivered") : L("broadcasted")))
                .font(.title3.weight(.semibold))
            if let broadcastId {
                Text(broadcastId).font(.caption.monospaced()).textSelection(.enabled)
                    .multilineTextAlignment(.center).foregroundStyle(.secondary)
            }
            Text(L("back_to_site")).font(.callout).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder
    private var footer: some View {
        HStack {
            if finished || invalid != nil {
                Spacer()
                Button(L("close"), action: onClose).buttonStyle(.glassProminent).keyboardShortcut(.defaultAction)
            } else {
                Button(L("decline"), role: .cancel) { decline() }.disabled(working)
                Spacer()
                if working { ProgressView().controlSize(.small) }
                if let resolved {
                    Button(approveLabel(resolved)) { Task { await approve(resolved) } }
                        .buttonStyle(.glassProminent)
                        .disabled(working || account == nil)
                }
            }
        }
        .controlSize(.large)
    }

    private func approveLabel(_ resolved: EsrResolved) -> String {
        if signed != nil { return L("try_again") }
        if resolved.isIdentity { return L("sign_in") }
        return resolved.broadcast ? L("sign_and_broadcast") : L("sign")
    }

    private func load() async {
        let uri = request.uri
        do {
            let info = try await Core.run { try esrInspect(uri: uri) }
            self.info = info
            // Preferência: a conta que o pedido nomeia, depois a conta em uso, depois a primeira.
            let options = candidates
            let named = options.first {
                $0.name == info.actor && (info.permission.isEmpty || $0.permission == info.permission)
            }
            accountId = (named ?? options.first { $0.id == model.account?.id } ?? options.first)?.id
            await resolve()
        } catch {
            invalid = message(error)
        }
    }

    private func resolve() async {
        guard signed == nil, let account, let network = model.network(of: account) else { return }
        resolved = nil
        error = nil
        let (uri, node, chain, actor, permission) = (request.uri, network.node, network.chainId, account.name, account.permission)
        do {
            let result = try await Core.run {
                try esrResolve(uri: uri, endpoint: node, chainId: chain, actor: actor, permission: permission)
            }
            guard self.account?.id == account.id else { return }
            resolved = result
        } catch {
            guard self.account?.id == account.id else { return }
            self.error = message(error)
        }
    }

    private func approve(_ resolved: EsrResolved) async {
        guard let account, let key = account.publicKey, let network = model.network(of: account) else { return }
        working = true
        error = nil
        defer { working = false }
        do {
            if signed == nil {
                let what = resolved.isIdentity
                    ? L("touchid_confirm_identity", account.authority)
                    : L("touchid_sign_site_request", account.authority)
                guard await Core.authenticate(reason: what) else {
                    error = L("error_auth_cancelled")
                    return
                }
                let prepared = resolved.prepared
                signed = try await Core.run { try signTransaction(prepared: prepared, publicKey: key) }
            }
            guard let signed else { return }
            if resolved.broadcast && broadcastId == nil {
                let node = network.node
                broadcastId = try await Core.run { try broadcastTransaction(endpoint: node, signedTx: signed) }
            }
            let (uri, actor, permission) = (request.uri, account.name, account.permission)
            let outcome = try await Core.run {
                try esrComplete(uri: uri, signedTx: signed, actor: actor, permission: permission)
            }
            for target in [outcome.openUrl, outcome.returnPath].compactMap({ $0 }) {
                if let url = URL(string: target), ["https", "http"].contains(url.scheme?.lowercased() ?? "") {
                    NSWorkspace.shared.open(url)
                }
            }
            finished = true
            if broadcastId != nil { await model.refresh() }
        } catch {
            self.error = message(error)
        }
    }

    private func decline() {
        let uri = request.uri
        if signed == nil {
            Task.detached { esrReject(uri: uri) }
        }
        onClose()
    }
}

/// Configuração dos links de assinatura: quem abre esr:// neste Mac, e colar um link à mão.
struct SitesView: View {
    @Environment(AppModel.self) private var model
    @State private var pasted = ""
    @State private var status: String?
    @State private var tick = 0

    private static let handled = ["esr", "esr-anchor", "anchor"]

    private func handler(_ scheme: String) -> URL? {
        URL(string: "\(scheme)://x").flatMap { NSWorkspace.shared.urlForApplication(toOpen: $0) }
    }

    private var isDefault: Bool {
        Self.handled.allSatisfy { handler($0)?.standardizedFileURL == Bundle.main.bundleURL.standardizedFileURL }
    }

    /// Outro app instalado que também abre links de assinatura (a Anchor, normalmente).
    private var otherApp: URL? {
        guard let probe = URL(string: "esr://x") else { return nil }
        return NSWorkspace.shared.urlsForApplications(toOpen: probe)
            .first { $0.standardizedFileURL != Bundle.main.bundleURL.standardizedFileURL && $0.path.hasPrefix("/Applications/") }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 10) {
                    Text(L("signing_links")).font(.headline)
                    Text(L("signing_links_detail"))
                        .font(.callout).foregroundStyle(.secondary)
                    ForEach(Self.handled, id: \.self) { scheme in
                        HStack {
                            Text(verbatim: "\(scheme)://").font(.callout.monospaced())
                            Spacer()
                            Text(handler(scheme)?.deletingPathExtension().lastPathComponent ?? L("no_app"))
                                .font(.callout).foregroundStyle(.secondary)
                        }
                    }
                    .id(tick)
                    HStack {
                        Button(isDefault ? L("lastro_already_opens_links") : L("open_links_in_lastro")) {
                            setDefault(Bundle.main.bundleURL)
                        }
                        .buttonStyle(.glassProminent)
                        .disabled(isDefault)
                        if let otherApp {
                            Button(L("give_back_to", otherApp.deletingPathExtension().lastPathComponent)) { setDefault(otherApp) }
                                .buttonStyle(.glass)
                        }
                    }
                    .id(tick)
                    if let status { Text(status).font(.caption).foregroundStyle(.secondary) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .glassCard(cornerRadius: 20, padding: 16)

                VStack(alignment: .leading, spacing: 10) {
                    Text(L("paste_link")).font(.headline)
                    Text(L("paste_link_detail"))
                        .font(.callout).foregroundStyle(.secondary)
                    HStack {
                        TextField("esr://…", text: $pasted).textFieldStyle(.roundedBorder).font(.callout.monospaced())
                        Button(L("open_request")) {
                            model.receive(link: pasted)
                            pasted = ""
                        }
                        .buttonStyle(.glass)
                        .disabled(pasted.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .glassCard(cornerRadius: 20, padding: 16)
            }
            .padding(24)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(L("sites"))
    }

    private func setDefault(_ app: URL) {
        status = nil
        Task {
            var failures: [String] = []
            for scheme in Self.handled {
                do {
                    try await NSWorkspace.shared.setDefaultApplication(at: app, toOpenURLsWithScheme: scheme)
                } catch {
                    failures.append(scheme)
                }
            }
            status = failures.isEmpty
                ? L("default_changed")
                : L("default_change_failed", failures.joined(separator: ", "))
            tick += 1
        }
    }
}
