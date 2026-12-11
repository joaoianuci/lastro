import SwiftUI
import UniformTypeIdentifiers

/// Traz contas, redes e (com a senha) chaves de um backup JSON exportado pela Anchor.
/// O arquivo é escolhido pela pessoa; a Lastro não procura dados da Anchor no disco.
struct AnchorImportView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    @State private var picking = false
    @State private var json: String?
    @State private var fileName = ""
    @State private var backup: AnchorBackup?
    @State private var chosen: Set<Int> = []
    @State private var password = ""
    @State private var working = false
    @State private var error: String?
    @State private var result: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(L("anchor_import")).font(.title2.weight(.semibold))
            if let result {
                Label(result, systemImage: "checkmark.circle.fill").foregroundStyle(Cor.sucesso)
                HStack {
                    Spacer()
                    Button(L("done")) { dismiss() }.buttonStyle(.glassProminent)
                }
            } else if let backup {
                review(backup)
            } else {
                Text(L("anchor_instructions_mac"))
                    .font(.callout).foregroundStyle(.secondary)
                Button(L("choose_backup_file_menu"), systemImage: "doc.badge.arrow.up") { picking = true }
                    .buttonStyle(.glassProminent)
                    .controlSize(.large)
            }
            if let error { ErrorBanner(text: error) }
            if result == nil {
                HStack {
                    Spacer()
                    Button(L("cancel"), role: .cancel) { dismiss() }
                }
            }
        }
        .padding(24)
        .frame(width: 560)
        .fileImporter(isPresented: $picking, allowedContentTypes: [.json]) { outcome in
            switch outcome {
            case .success(let url): read(url)
            case .failure(let failure): error = message(failure)
            }
        }
    }

    private func networkName(_ chainId: String, in backup: AnchorBackup) -> String {
        model.networks.first { $0.chainId == chainId }?.name
            ?? backup.networks.first { $0.chainId == chainId }?.name
            ?? L("unknown_network")
    }

    @ViewBuilder
    private func review(_ backup: AnchorBackup) -> some View {
        Text(L("backup_summary", fileName, LP("accounts_count", backup.wallets.count), LP("networks_count", backup.networks.count)))
            .font(.callout).foregroundStyle(.secondary)
        ScrollView {
            VStack(spacing: 0) {
                ForEach(Array(backup.wallets.enumerated()), id: \.offset) { index, wallet in
                    Toggle(isOn: Binding(
                        get: { chosen.contains(index) },
                        set: { on in if on { chosen.insert(index) } else { chosen.remove(index) } }
                    )) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: "\(wallet.account)@\(wallet.authority)").font(.body.monospaced())
                                Text(networkName(wallet.chainId, in: backup)).font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            if wallet.hasKey {
                                Badge(text: L("badge_with_key"), color: Cor.sucesso)
                            } else if wallet.mode == "ledger" {
                                Badge(text: L("badge_ledger_watch_only"), color: Cor.aviso)
                            } else {
                                Badge(text: L("badge_watch_only"))
                            }
                        }
                    }
                    .toggleStyle(.checkbox)
                    .padding(.vertical, 7)
                    if index < backup.wallets.count - 1 { Divider() }
                }
            }
            .padding(.horizontal, 4)
        }
        .frame(maxHeight: 260)
        .glassCard(cornerRadius: 18, padding: 12)

        if backup.hasEncryptedKeys {
            SecureField(L("anchor_password_for_keys"), text: $password)
                .textFieldStyle(.roundedBorder)
            Text(L("anchor_password_mac_hint"))
                .font(.caption).foregroundStyle(.secondary)
        }
        HStack {
            if working { ProgressView().controlSize(.small) }
            Spacer()
            Button(password.isEmpty ? L("import_watch_only") : L("import_with_keys")) {
                Task { await runImport(backup) }
            }
            .buttonStyle(.glassProminent)
            .disabled(chosen.isEmpty || working)
        }
    }

    private func read(_ url: URL) {
        error = nil
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            let text = try String(contentsOf: url, encoding: .utf8)
            let parsed = try anchorBackupInspect(json: text)
            json = text
            fileName = url.lastPathComponent
            backup = parsed
            chosen = Set(parsed.wallets.indices)
        } catch {
            self.error = message(error)
        }
    }

    private func runImport(_ backup: AnchorBackup) async {
        guard let json else { return }
        working = true
        error = nil
        defer { working = false }

        var imported: Set<String> = []
        if !password.isEmpty {
            let (text, secret) = (json, password)
            let wanted = chosen.map { backup.wallets[$0] }.filter(\.hasKey).map(\.publicKey)
            do {
                imported = Set(try await Core.run {
                    try anchorBackupImportKeys(json: text, password: secret, publicKeys: wanted)
                })
                imported.forEach(model.rememberKey)
            } catch {
                self.error = message(error)
                return
            }
        }
        password = ""

        var networks = model.networks
        var accounts = model.accounts
        var added = 0, withKey = 0, skipped = 0
        for index in chosen.sorted() {
            let wallet = backup.wallets[index]
            var network = networks.first { $0.chainId == wallet.chainId }
            if network == nil, let source = backup.networks.first(where: { $0.chainId == wallet.chainId }),
               source.node.hasPrefix("https://"), !source.symbol.isEmpty {
                let created = Network(name: source.name.isEmpty ? source.symbol : source.name,
                                      chainId: source.chainId, node: source.node, atomicApi: "",
                                      imageTemplate: Network.atomicResizer, tokenContract: source.tokenContract,
                                      symbol: source.symbol, precision: Int(source.precision), isTestnet: source.testnet)
                networks.append(created)
                network = created
            }
            guard let network else {
                skipped += 1
                continue
            }
            let key = imported.contains(wallet.publicKey) ? wallet.publicKey : nil
            if let existing = accounts.firstIndex(where: {
                $0.name == wallet.account && $0.permission == wallet.authority && $0.networkId == network.id
            }) {
                // Conta já existia: só ganha a chave, se agora há uma.
                if accounts[existing].publicKey == nil, let key {
                    accounts[existing].publicKey = key
                    withKey += 1
                }
                continue
            }
            accounts.append(Account(name: wallet.account, permission: wallet.authority,
                                    publicKey: key, networkId: network.id))
            added += 1
            if key != nil { withKey += 1 }
        }
        model.networks = networks
        model.accounts = accounts
        if model.selectedAccountId == nil { model.selectedAccountId = accounts.first?.id }
        await model.refresh()

        var summary = L("import_result", LP("accounts_imported", added), LP("with_key_count", withKey))
        if skipped > 0 { summary += " " + LP("import_skipped", skipped) }
        result = summary
    }
}
