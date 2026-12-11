import SwiftUI

struct NFTsView: View {
    enum Operation: Identifiable {
        case send, burn
        var id: Int { self == .send ? 0 : 1 }
    }

    @Environment(AppModel.self) private var model
    @State private var assets: [NftAsset] = []
    @State private var page: UInt32 = 1
    @State private var hasMore = false
    @State private var loading = false
    @State private var error: String?
    @State private var search = ""
    @State private var selection: Set<String> = []
    @State private var focused: NftAsset?
    @State private var showInspector = false
    @State private var operation: Operation?

    private let pageSize: UInt32 = 60
    private let columns = [GridItem(.adaptive(minimum: 168, maximum: 220), spacing: 16)]

    private var selected: [NftAsset] { assets.filter { selection.contains($0.assetId) } }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let error { ErrorBanner(text: error) }
                if assets.isEmpty && !loading && error == nil {
                    EmptyState(icon: "square.grid.2x2", title: L("nfts_empty_title"),
                               detail: search.isEmpty ? L("nfts_empty_detail")
                                                      : L("nothing_found_for", search))
                        .frame(minHeight: 360)
                }
                LazyVGrid(columns: columns, spacing: 16) {
                    ForEach(assets, id: \.assetId) { asset in
                        NFTCard(asset: asset, template: model.network?.imageTemplate ?? "",
                                selected: selection.contains(asset.assetId))
                            .onTapGesture { toggle(asset) }
                            .contextMenu {
                                Button(L("details_and_history"), systemImage: "info.circle") {
                                    focused = asset
                                    showInspector = true
                                }
                                CopyButton(text: asset.assetId, label: L("copy_id"))
                            }
                    }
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
            .padding(.bottom, selection.isEmpty ? 0 : 70)
        }
        .overlay(alignment: .bottom) { selectionBar }
        .navigationTitle(L("nfts"))
        .searchable(text: $search, prompt: L("search_by_name"))
        .onSubmit(of: .search) { Task { await load(reset: true) } }
        .onChange(of: search) { _, new in if new.isEmpty { Task { await load(reset: true) } } }
        .toolbar {
            ToolbarItem {
                Button(L("details"), systemImage: "sidebar.trailing") { showInspector.toggle() }
            }
            ToolbarItem {
                Button(L("refresh"), systemImage: "arrow.clockwise") { Task { await load(reset: true) } }
                    .disabled(loading)
            }
        }
        .inspector(isPresented: $showInspector) {
            NFTInspector(asset: focused)
                .inspectorColumnWidth(min: 280, ideal: 320, max: 420)
        }
        .sheet(item: $operation) { op in
            NFTOperationSheet(operation: op, assets: selected) {
                operation = nil
                selection = []
                Task { await load(reset: true) }
            }
        }
        .task(id: model.account?.id) { await load(reset: true) }
    }

    @ViewBuilder
    private var selectionBar: some View {
        if !selection.isEmpty {
            let burnable = selected.filter(\.isBurnable).count
            let transferable = selected.filter(\.isTransferable).count
            GlassEffectContainer(spacing: 10) {
                HStack(spacing: 10) {
                    Text(LP("selected_count", selection.count))
                        .font(.callout.weight(.medium))
                        .padding(.horizontal, 6)
                    Button(L("send"), systemImage: "paperplane") { operation = .send }
                        .buttonStyle(.glassProminent)
                        .disabled(transferable != selection.count)
                    Button(L("burn"), systemImage: "flame", role: .destructive) { operation = .burn }
                        .buttonStyle(.glass)
                        .disabled(burnable != selection.count)
                    Button(L("clear"), systemImage: "xmark") { selection = [] }
                        .buttonStyle(.glass)
                }
                .padding(10)
                .glassEffect(.regular, in: .capsule)
            }
            .padding(.bottom, 18)
            .transition(.move(edge: .bottom).combined(with: .opacity))
        }
    }

    private func toggle(_ asset: NftAsset) {
        withAnimation(.snappy) {
            if selection.contains(asset.assetId) {
                selection.remove(asset.assetId)
            } else {
                selection.insert(asset.assetId)
            }
        }
        focused = asset
    }

    private func load(reset: Bool) async {
        guard let account = model.account, let network = model.network else { return }
        if reset {
            page = 1
            selection = []
        }
        loading = true
        error = nil
        defer { loading = false }
        let (api, owner, term, current, size) = (network.atomicApi, account.name, search, page, pageSize)
        do {
            let batch = try await Core.run {
                try nftAssets(api: api, owner: owner, collection: nil,
                              search: term.isEmpty ? nil : term, page: current, limit: size)
            }
            assets = reset ? batch : assets + batch
            hasMore = batch.count == Int(size)
            page = current + 1
        } catch {
            if reset { assets = [] }
            self.error = message(error)
        }
    }
}

struct NFTCard: View {
    let asset: NftAsset
    let template: String
    let selected: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            NFTImage(image: asset.image, template: template)
                .aspectRatio(1, contentMode: .fit)
                .clipShape(.rect(cornerRadius: 14))
            Text(asset.name).font(.callout.weight(.semibold)).lineLimit(1)
            HStack(spacing: 6) {
                Text(asset.collection).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                Spacer(minLength: 0)
                if !asset.mint.isEmpty && asset.mint != "0" {
                    Text("#\(asset.mint)").font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                }
            }
        }
        .padding(10)
        .glassEffect(selected ? .regular.tint(Color.accentColor.opacity(0.35)) : .regular,
                     in: .rect(cornerRadius: 22))
        .overlay(alignment: .topTrailing) {
            if selected {
                Image(systemName: "checkmark.circle.fill")
                    .font(.title3)
                    .foregroundStyle(Color.white, Color.accentColor)
                    .padding(16)
            }
        }
        .contentShape(.rect(cornerRadius: 22))
    }
}

struct NFTInspector: View {
    @Environment(AppModel.self) private var model
    let asset: NftAsset?
    @State private var history: [NftTransfer] = []
    @State private var loading = false
    @State private var error: String?

    var body: some View {
        if let asset {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    NFTImage(image: asset.image, template: model.network?.imageTemplate ?? "")
                        .aspectRatio(1, contentMode: .fit)
                        .clipShape(.rect(cornerRadius: 16))
                    Text(asset.name).font(.title3.weight(.semibold))
                    Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 6) {
                        row(L("field_id"), asset.assetId)
                        row(L("field_collection"), asset.collectionTitle.isEmpty ? asset.collection : "\(asset.collectionTitle) (\(asset.collection))")
                        row(L("field_schema"), asset.schema)
                        row(L("field_template"), asset.templateId.isEmpty ? "—" : asset.templateId)
                        row(L("field_mint"), asset.mint.isEmpty ? "—" : "#\(asset.mint)")
                        row(L("field_transferable"), asset.isTransferable ? L("yes") : L("no"))
                        row(L("field_burnable"), asset.isBurnable ? L("yes") : L("no"))
                    }
                    Divider()
                    SectionTitle(L("where_it_went"))
                    if loading { ProgressView().controlSize(.small) }
                    if let error { Text(error).font(.caption).foregroundStyle(Cor.perigo) }
                    if history.isEmpty && !loading && error == nil {
                        Text(L("never_transferred"))
                            .font(.callout).foregroundStyle(.secondary)
                    }
                    ForEach(history, id: \.transferId) { transfer in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: "\(transfer.sender) → \(transfer.recipient)").font(.callout.monospaced())
                            Text(dateText(transfer.timestampMs)).font(.caption).foregroundStyle(.secondary)
                            if !transfer.memo.isEmpty {
                                Text(transfer.memo).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                            }
                        }
                    }
                }
                .padding(16)
            }
            .task(id: asset.assetId) { await load(asset) }
        } else {
            EmptyState(icon: "hand.tap", title: L("select_nft"),
                       detail: L("select_nft_detail"))
        }
    }

    private func row(_ label: String, _ value: String) -> some View {
        GridRow {
            Text(label).font(.caption).foregroundStyle(.secondary)
            Text(value).font(.callout).textSelection(.enabled)
        }
    }

    private func load(_ asset: NftAsset) async {
        guard let api = model.network?.atomicApi else { return }
        history = []
        loading = true
        error = nil
        defer { loading = false }
        let id = asset.assetId
        do {
            history = try await Core.run { try nftTransfers(api: api, account: nil, assetId: id, page: 1, limit: 30) }
        } catch {
            self.error = message(error)
        }
    }
}

func dateText(_ milliseconds: Int64) -> String {
    Date(timeIntervalSince1970: Double(milliseconds) / 1000)
        .formatted(date: .abbreviated, time: .shortened)
}

struct NFTOperationSheet: View {
    @Environment(AppModel.self) private var model
    let operation: NFTsView.Operation
    let assets: [NftAsset]
    let onClose: () -> Void

    @State private var to = ""
    @State private var memo = ""
    @State private var requests: [ActionRequest]?

    var body: some View {
        if let requests {
            TransactionSheet(title: operation == .send ? L("send_nfts") : L("burn_nfts"),
                             requests: requests, onClose: onClose)
        } else {
            VStack(alignment: .leading, spacing: 16) {
                Text(operation == .send ? LP("send_nfts_count", assets.count) : LP("burn_nfts_count", assets.count))
                    .font(.title2.weight(.semibold))
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(assets, id: \.assetId) { asset in
                            NFTImage(image: asset.image, template: model.network?.imageTemplate ?? "")
                                .frame(width: 64, height: 64)
                                .clipShape(.rect(cornerRadius: 10))
                                .help(asset.name)
                        }
                    }
                }
                .scrollIndicators(.hidden)
                if operation == .send {
                    Form {
                        TextField(L("to_account_or_contract"), text: $to).autocorrectionDisabled()
                        TextField(L("memo_optional"), text: $memo)
                    }
                    .formStyle(.grouped)
                    .scrollContentBackground(.hidden)
                    if !to.isEmpty && !isValidAccountName(name: to) {
                        Text(L("invalid_account_name")).font(.callout).foregroundStyle(Cor.perigo)
                    }
                } else {
                    Label(L("burn_warning"),
                          systemImage: "flame.fill")
                        .foregroundStyle(Cor.perigo)
                }
                HStack {
                    Button(L("cancel"), role: .cancel, action: onClose)
                    Spacer()
                    Button(L("review")) { build() }
                        .buttonStyle(.glassProminent)
                        .keyboardShortcut(.defaultAction)
                        .disabled(operation == .send && !isValidAccountName(name: to))
                }
                .controlSize(.large)
            }
            .padding(24)
            .frame(width: 500)
        }
    }

    private func build() {
        guard let account = model.account else { return }
        let ids = assets.compactMap { UInt64($0.assetId) }
        guard ids.count == assets.count, !ids.isEmpty else { return }
        switch operation {
        case .send:
            requests = [.nftTransfer(from: account.name, to: to, assetIds: ids, memo: memo)]
        case .burn:
            requests = ids.map { .nftBurn(owner: account.name, assetId: $0) }
        }
    }
}
