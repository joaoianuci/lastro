import SwiftUI

// MARK: histórico de NFTs

struct NFTHistoryView: View {
    enum Filter: String, CaseIterable, Identifiable {
        case all, sent, received
        var id: String { rawValue }
        var title: String {
            switch self {
            case .all: L("filter_all")
            case .sent: L("filter_sent")
            case .received: L("filter_received")
            }
        }
    }

    @Environment(AppModel.self) private var model
    @State private var transfers: [NftTransfer] = []
    @State private var page: UInt32 = 1
    @State private var hasMore = false
    @State private var loading = false
    @State private var error: String?
    @State private var filter: Filter = .all

    private var visible: [NftTransfer] {
        guard let me = model.account?.name else { return [] }
        switch filter {
        case .all: return transfers
        case .sent: return transfers.filter { $0.sender == me }
        case .received: return transfers.filter { $0.recipient == me }
        }
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 12) {
                Picker(L("filter"), selection: $filter) {
                    ForEach(Filter.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(maxWidth: 320)
                if let error { ErrorBanner(text: error) }
                if visible.isEmpty && !loading && error == nil {
                    EmptyState(icon: "clock.arrow.circlepath", title: L("no_activity"),
                               detail: L("history_empty_detail"))
                        .frame(minHeight: 320)
                }
                ForEach(visible, id: \.transferId) { transfer in
                    HistoryRow(transfer: transfer, me: model.account?.name ?? "",
                               template: model.network?.imageTemplate ?? "")
                }
                if hasMore {
                    Button(L("load_more")) { Task { await load(reset: false) } }
                        .buttonStyle(.glass)
                        .frame(maxWidth: .infinity)
                        .disabled(loading)
                }
                if loading { ProgressView().frame(maxWidth: .infinity).padding() }
            }
            .padding(24)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(L("nft_history"))
        .toolbar {
            ToolbarItem {
                Button(L("refresh"), systemImage: "arrow.clockwise") { Task { await load(reset: true) } }
                    .disabled(loading)
            }
        }
        .task(id: model.account?.id) { await load(reset: true) }
    }

    private func load(reset: Bool) async {
        guard let account = model.account, let api = model.network?.atomicApi else { return }
        if reset { page = 1 }
        loading = true
        error = nil
        defer { loading = false }
        let (name, current) = (account.name, page)
        do {
            let batch = try await Core.run {
                try nftTransfers(api: api, account: name, assetId: nil, page: current, limit: 40)
            }
            transfers = reset ? batch : transfers + batch
            hasMore = batch.count == 40
            page = current + 1
        } catch {
            if reset { transfers = [] }
            self.error = message(error)
        }
    }
}

struct HistoryRow: View {
    let transfer: NftTransfer
    let me: String
    let template: String

    var body: some View {
        let sent = transfer.sender == me
        HStack(alignment: .top, spacing: 14) {
            Image(systemName: sent ? "arrow.up.right.circle.fill" : "arrow.down.left.circle.fill")
                .font(.title)
                .foregroundStyle(sent ? Color.secondary : Cor.sucesso)
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(sent ? L("sent_to") : L("received_from")).foregroundStyle(.secondary)
                    Text(sent ? transfer.recipient : transfer.sender).font(.body.monospaced().weight(.medium))
                    Spacer()
                    Text(dateText(transfer.timestampMs)).font(.caption).foregroundStyle(.secondary)
                }
                if !transfer.memo.isEmpty {
                    Text(transfer.memo).font(.callout).foregroundStyle(.secondary).lineLimit(2)
                }
                HStack(spacing: 6) {
                    ForEach(transfer.assets.prefix(6), id: \.assetId) { asset in
                        NFTImage(image: asset.image, template: template)
                            .frame(width: 44, height: 44)
                            .clipShape(.rect(cornerRadius: 8))
                            .help("\(asset.name) · \(asset.assetId)")
                    }
                    if transfer.assets.count > 6 {
                        Text("+\(transfer.assets.count - 6)").font(.caption).foregroundStyle(.secondary)
                    }
                    if transfer.assets.count == 1, let only = transfer.assets.first {
                        Text(only.name).font(.callout)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassCard(cornerRadius: 20, padding: 14)
        .contextMenu {
            CopyButton(text: transfer.txid, label: L("copy_tx_id"))
        }
    }
}

// MARK: permissões

struct PermissionsView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if let error = model.loadError { ErrorBanner(text: error) }
                ForEach(model.info?.permissions ?? [], id: \.name) { permission in
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Text(permission.name).font(.headline.monospaced())
                            if !permission.parent.isEmpty {
                                Text(L("parent_of", permission.parent)).font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Badge(text: L("badge_threshold", Int(permission.threshold)))
                        }
                        ForEach(permission.keys, id: \.self) { key in
                            HStack {
                                Image(systemName: "key.fill").foregroundStyle(.secondary)
                                Text(key).font(.caption.monospaced()).textSelection(.enabled).lineLimit(1)
                                    .truncationMode(.middle)
                                if inWallet(key) { Badge(text: L("badge_in_this_wallet"), color: Cor.sucesso) }
                            }
                        }
                        ForEach(permission.accounts, id: \.self) { account in
                            Label(account, systemImage: "person.fill").font(.caption.monospaced())
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .glassCard(cornerRadius: 20, padding: 16)
                }
            }
            .padding(24)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(L("permissions"))
    }

    private func inWallet(_ key: String) -> Bool {
        guard let normalized = try? normalizePublicKey(publicKey: key) else { return false }
        return model.accounts.contains { $0.publicKey == normalized }
    }
}

// MARK: redes

struct NetworksView: View {
    @Environment(AppModel.self) private var model
    @State private var editing: Network?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                ForEach(model.networks) { network in
                    HStack(alignment: .top) {
                        VStack(alignment: .leading, spacing: 5) {
                            HStack {
                                Text(network.name).font(.headline)
                                if network.isTestnet { Badge(text: L("badge_testnet"), color: Cor.testnet) }
                                if network.id == model.network?.id { Badge(text: L("badge_in_use"), color: Cor.primaria) }
                            }
                            Text(network.node).font(.callout.monospaced())
                            Text(network.atomicApi).font(.caption.monospaced()).foregroundStyle(.secondary)
                            Text(network.chainId).font(.caption2.monospaced()).foregroundStyle(.tertiary)
                                .lineLimit(1).truncationMode(.middle)
                        }
                        Spacer()
                        Button(L("edit")) { editing = network }.buttonStyle(.glass)
                    }
                    .glassCard(cornerRadius: 20, padding: 16)
                }
            }
            .padding(24)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(L("networks"))
        .toolbar {
            ToolbarItem {
                Button(L("new_network"), systemImage: "plus") {
                    editing = Network(name: "", chainId: "", node: "https://", atomicApi: "https://",
                                      imageTemplate: Network.atomicResizer, symbol: "", precision: 4)
                }
            }
        }
        .sheet(item: $editing) { NetworkEditor(network: $0) }
    }
}

struct NetworkEditor: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State var network: Network
    @State private var status: String?
    @State private var statusOK = false
    @State private var testing = false

    private var isNew: Bool { !model.networks.contains { $0.id == network.id } }
    private var inUse: Bool { model.accounts.contains { $0.networkId == network.id } }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(isNew ? L("new_network") : L("edit_network")).font(.title2.weight(.semibold))
            Form {
                TextField(L("name"), text: $network.name)
                TextField(L("node_api"), text: $network.node).autocorrectionDisabled()
                TextField(L("chain_id"), text: $network.chainId).autocorrectionDisabled()
                TextField(L("atomic_api"), text: $network.atomicApi).autocorrectionDisabled()
                TextField(L("images_template"), text: $network.imageTemplate).autocorrectionDisabled()
                TextField(L("token_contract"), text: $network.tokenContract).autocorrectionDisabled()
                TextField(L("symbol"), text: $network.symbol)
                Stepper(L("decimals_stepper", network.precision), value: $network.precision, in: 0...18)
                Toggle(L("is_testnet"), isOn: $network.isTestnet)
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            if let status {
                Label(status, systemImage: statusOK ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .font(.callout)
                    .foregroundStyle(statusOK ? Cor.sucesso : Cor.aviso)
            }
            HStack {
                if !isNew {
                    Button(L("delete"), role: .destructive) {
                        model.networks.removeAll { $0.id == network.id }
                        dismiss()
                    }
                    .disabled(inUse || model.networks.count <= 1)
                    .help(inUse ? L("network_in_use") : "")
                }
                Button(L("test_node")) { Task { await test() } }.disabled(testing)
                Spacer()
                Button(L("cancel"), role: .cancel) { dismiss() }
                Button(L("save")) { save() }
                    .buttonStyle(.glassProminent)
                    .disabled(network.name.isEmpty || network.chainId.count != 64 || network.symbol.isEmpty)
            }
        }
        .padding(24)
        .frame(width: 560)
    }

    /// Consulta o nó e confere (ou preenche) o chain ID: troca de nó nunca troca de rede sem aviso.
    private func test() async {
        testing = true
        defer { testing = false }
        let node = network.node
        do {
            let info = try await Core.run { try chainInfo(endpoint: node) }
            if network.chainId.isEmpty {
                network.chainId = info.chainId
                status = L("node_ok_filled", info.serverVersion)
                statusOK = true
            } else if info.chainId.lowercased() == network.chainId.lowercased() {
                status = L("node_ok_match", info.serverVersion)
                statusOK = true
            } else {
                status = L("node_other_chain", info.chainId)
                statusOK = false
            }
        } catch {
            status = message(error)
            statusOK = false
        }
    }

    private func save() {
        network.chainId = network.chainId.lowercased()
        if let index = model.networks.firstIndex(where: { $0.id == network.id }) {
            model.networks[index] = network
        } else {
            model.networks.append(network)
        }
        Task { await model.refresh() }
        dismiss()
    }
}

// MARK: adicionar conta

struct AddAccountView: View {
    enum Mode: String, CaseIterable, Identifiable {
        case importKey, generate, watch
        var id: String { rawValue }
        var title: String {
            switch self {
            case .importKey: L("import_key")
            case .generate: L("generate_key")
            case .watch: L("watch_only_mode")
            }
        }
    }

    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var mode: Mode = .importKey
    @State private var networkId: UUID?
    @State private var secret = ""
    @State private var publicKey: String?
    @State private var found: [KeyAccount] = []
    @State private var watchName = ""
    @State private var working = false
    @State private var error: String?
    @State private var deleting: String?

    private var network: Network? {
        model.networks.first { $0.id == networkId } ?? model.networks.first
    }

    /// Chaves já guardadas no Keychain: dá para ligar a uma conta depois, ou apagar de propósito.
    @ViewBuilder
    private var storedKeys: some View {
        if !model.vaultKeys.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                SectionTitle(L("keys_in_keychain"))
                ForEach(model.vaultKeys, id: \.self) { key in
                    HStack {
                        Text(key).font(.caption.monospaced()).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        Button(L("find_accounts")) {
                            publicKey = key
                            Task { await lookup(key) }
                        }
                        Button(L("delete_key"), systemImage: "trash", role: .destructive) { deleting = key }
                            .labelStyle(.iconOnly)
                    }
                    .controlSize(.small)
                }
            }
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(L("add_account")).font(.title2.weight(.semibold))
            Picker(L("network"), selection: $networkId) {
                ForEach(model.networks) { Text($0.name).tag(Optional($0.id)) }
            }
            Picker(L("mode"), selection: $mode) {
                ForEach(Mode.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()

            switch mode {
            case .importKey:
                SecureField(L("private_key_placeholder"), text: $secret)
                    .textFieldStyle(.roundedBorder)
                Text(L("key_to_keychain_hint"))
                    .font(.caption).foregroundStyle(.secondary)
                Button(L("import_and_find_accounts")) { Task { await importKey() } }
                    .buttonStyle(.glassProminent)
                    .disabled(secret.isEmpty || working)
            case .generate:
                Text(L("generate_key_hint"))
                    .font(.caption).foregroundStyle(.secondary)
                Button(L("generate_key")) { Task { await generate() } }
                    .buttonStyle(.glassProminent)
                    .disabled(working)
            case .watch:
                TextField(L("account_name"), text: $watchName)
                    .textFieldStyle(.roundedBorder)
                    .autocorrectionDisabled()
                Button(L("watch_account")) { Task { await watch() } }
                    .buttonStyle(.glassProminent)
                    .disabled(!isValidAccountName(name: watchName) || working)
            }

            if mode != .watch { storedKeys }
            if mode != .watch, let publicKey {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(publicKey).font(.caption.monospaced()).textSelection(.enabled)
                            .lineLimit(1).truncationMode(.middle)
                        CopyButton(text: publicKey)
                    }
                    if found.isEmpty {
                        Text(L("no_account_uses_key", network?.name ?? ""))
                            .font(.callout).foregroundStyle(.secondary)
                    }
                    ForEach(found, id: \.self) { item in
                        Button {
                            add(name: item.account, permission: item.permission, key: publicKey)
                        } label: {
                            Label(item.account + "@" + item.permission, systemImage: "plus.circle")
                        }
                        .buttonStyle(.glass)
                    }
                    Button(L("search_again")) { Task { await lookup(publicKey) } }.disabled(working)
                }
                .glassCard(cornerRadius: 16, padding: 14)
            }
            if working { ProgressView().controlSize(.small) }
            if let error { ErrorBanner(text: error) }
            HStack {
                Spacer()
                Button(L("close"), role: .cancel) { dismiss() }
            }
        }
        .padding(24)
        .frame(width: 520)
        .onAppear { networkId = model.network?.id ?? model.networks.first?.id }
        .confirmationDialog(L("delete_key_question"), item: $deleting) { key in
            Button(L("delete_key_forever"), role: .destructive) {
                do {
                    try model.deleteKey(key)
                    if publicKey == key { publicKey = nil }
                } catch {
                    self.error = message(error)
                }
            }
        } message: { key in
            Text(L("delete_key_detail", key))
        }
        .onChange(of: mode) { _, _ in
            publicKey = nil
            found = []
            error = nil
        }
    }

    private func add(name: String, permission: String, key: String?) {
        guard let network else { return }
        model.add(Account(name: name, permission: permission, publicKey: key, networkId: network.id))
        dismiss()
    }

    private func importKey() async {
        working = true
        error = nil
        defer { working = false }
        let value = secret
        secret = ""
        do {
            let key = try await Core.run { try vaultImportKey(privateKey: value) }
            model.rememberKey(key)
            publicKey = key
            await lookup(key)
        } catch {
            self.error = message(error)
        }
    }

    private func generate() async {
        working = true
        error = nil
        defer { working = false }
        do {
            let key = try await Core.run { try vaultGenerateKey() }
            model.rememberKey(key)
            publicKey = key
            found = []
        } catch {
            self.error = message(error)
        }
    }

    private func lookup(_ key: String) async {
        guard let node = network?.node else { return }
        do {
            found = try await Core.run { try accountsForKey(endpoint: node, publicKey: key) }
        } catch {
            self.error = message(error)
        }
    }

    private func watch() async {
        guard let node = network?.node else { return }
        working = true
        error = nil
        defer { working = false }
        let name = watchName
        do {
            _ = try await Core.run { try accountInfo(endpoint: node, name: name) }
            add(name: name, permission: "active", key: nil)
        } catch {
            self.error = message(error)
        }
    }
}
