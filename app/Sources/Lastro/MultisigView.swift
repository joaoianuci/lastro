import CryptoKit
import SwiftUI

/// Propostas do eosio.msig (ver design/multisig.md).
/// O que se revisa é sempre a transação interna, decodificada dos mesmos bytes cujo hash vai no `approve`.
struct MultisigView: View {
    @Environment(AppModel.self) private var model
    @State private var proposer = ""
    @State private var openName = ""
    @State private var rows: [MsigProposalRow] = []
    @State private var plan: MsigPlan?
    @State private var loading = false
    @State private var error: String?
    @State private var opened: ProposalRef?
    @State private var creating = false

    var body: some View {
        Group {
            if let opened {
                MsigDetailView(ref: opened) { self.opened = nil }
            } else {
                list
            }
        }
        .navigationTitle("Multisig")
        .sheet(isPresented: $creating) { NewProposalView() }
        .task(id: model.account?.id) {
            proposer = model.account?.name ?? ""
            opened = ProcessInfo.processInfo.environment["LASTRO_MSIG_OPEN"].flatMap(ProposalRef.init(text:))
            await loadPlan()
            await loadList()
        }
    }

    private var list: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                if let plan, plan.threshold > 0, plan.keyWeight < plan.threshold {
                    Label {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(L("msig_not_alone", plan.authority)).font(.headline)
                            Text(plan.canPropose
                                 ? L("msig_plan_hint_mac", Int(plan.threshold), Int(plan.keyWeight), plan.requested.joined(separator: ", "))
                                 : plan.notes.joined(separator: " "))
                                .font(.callout).foregroundStyle(.secondary)
                        }
                    } icon: {
                        Image(systemName: "person.3.fill").foregroundStyle(Cor.aviso)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .glassCard(cornerRadius: 18, padding: 14)
                }

                HStack(alignment: .bottom, spacing: 10) {
                    field(L("msig_proposer"), text: $proposer, width: 170)
                    field(L("msig_proposal_name_optional"), text: $openName, width: 200)
                    Button(openName.isEmpty ? L("msig_list") : L("msig_open")) {
                        if openName.isEmpty {
                            Task { await loadList() }
                        } else {
                            opened = ProposalRef(proposer: proposer, name: openName)
                        }
                    }
                    .buttonStyle(.glass)
                    .disabled(proposer.isEmpty || loading)
                    Spacer()
                    Button(L("msig_new_proposal"), systemImage: "plus") { creating = true }
                        .buttonStyle(.glassProminent)
                        .disabled(model.account == nil || model.account?.watchOnly == true)
                }
                .controlSize(.large)

                Text(L("msig_no_indexer_hint"))
                    .font(.caption).foregroundStyle(.secondary)

                if let error { ErrorBanner(text: error) }

                SectionTitle(L("msig_proposals_of", proposer))
                if loading {
                    ProgressView().controlSize(.small).frame(maxWidth: .infinity)
                } else if rows.isEmpty {
                    Text(L("msig_none_open")).font(.callout).foregroundStyle(.secondary)
                } else {
                    VStack(spacing: 0) {
                        ForEach(Array(rows.enumerated()), id: \.element.proposalName) { index, row in
                            Button { opened = ProposalRef(proposer: row.proposer, name: row.proposalName) } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: "doc.text.magnifyingglass").foregroundStyle(Cor.primaria)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(row.proposalName).font(.headline.monospaced())
                                        Text(L("msig_row_status", row.expiration, Int(row.provided), Int(row.requested)))
                                            .font(.caption).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    if row.expired { Badge(text: L("msig_badge_expired"), color: Cor.perigo) }
                                    Image(systemName: "chevron.right").foregroundStyle(.tertiary)
                                }
                                .contentShape(Rectangle())
                                .padding(.vertical, 10)
                            }
                            .buttonStyle(.plain)
                            if index < rows.count - 1 { Divider() }
                        }
                    }
                    .glassCard(padding: 16)
                }
            }
            .padding(28)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
    }

    private func field(_ label: String, text: Binding<String>, width: CGFloat) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.caption).foregroundStyle(.secondary)
            TextField(label, text: text).textFieldStyle(.roundedBorder).labelsHidden()
                .font(.body.monospaced()).frame(width: width)
        }
    }

    private func loadPlan() async {
        guard let account = model.account, let node = model.network?.node else { plan = nil; return }
        let (name, perm) = (account.name, account.permission)
        plan = try? await Core.run { try msigPlan(endpoint: node, actor: name, permission: perm) }
    }

    private func loadList() async {
        guard let node = model.network?.node, !proposer.isEmpty else { return }
        let who = proposer.trimmingCharacters(in: .whitespaces).lowercased()
        loading = true
        error = nil
        defer { loading = false }
        do {
            rows = try await Core.run { try msigProposals(endpoint: node, proposer: who) }
        } catch {
            rows = []
            self.error = message(error)
        }
    }
}

struct ProposalRef: Hashable {
    let proposer: String
    let name: String

    init(proposer: String, name: String) {
        self.proposer = proposer.trimmingCharacters(in: .whitespaces).lowercased()
        self.name = name.trimmingCharacters(in: .whitespaces).lowercased()
    }

    /// "proponente/nome"
    init?(text: String) {
        let parts = text.split(separator: "/")
        guard parts.count == 2 else { return nil }
        self.init(proposer: String(parts[0]), name: String(parts[1]))
    }
}

// MARK: detalhe

struct MsigDetailView: View {
    @Environment(AppModel.self) private var model
    let ref: ProposalRef
    let onBack: () -> Void

    @State private var proposal: MsigProposal?
    @State private var error: String?
    @State private var action: MsigSheetRequest?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    Button(L("msig_proposals"), systemImage: "chevron.left", action: onBack).buttonStyle(.glass)
                    Spacer()
                    Button(L("refresh"), systemImage: "arrow.clockwise") { Task { await load() } }
                        .buttonStyle(.glass)
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text("\(ref.proposer) / \(ref.name)").font(.title2.weight(.semibold).monospaced())
                    if let p = proposal {
                        Text("Hash \(p.proposalHash)").font(.caption.monospaced()).foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }
                }
                if let error { ErrorBanner(text: error) }
                if let p = proposal {
                    content(p)
                } else if error == nil {
                    ProgressView().controlSize(.small).frame(maxWidth: .infinity)
                }
            }
            .padding(28)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .task(id: ref) { await load() }
        .sheet(item: $action) { request in
            MsigSheet(request: request) {
                action = nil
                Task { await load() }
            }
        }
    }

    @ViewBuilder
    private func content(_ p: MsigProposal) -> some View {
        WarningList(warnings: p.warnings)
        HStack(spacing: 8) {
            if p.expired { Badge(text: L("msig_badge_expired"), color: Cor.perigo) }
            else if p.executable { Badge(text: L("msig_badge_ready"), color: Cor.sucesso) }
            else { Badge(text: L("msig_badge_waiting"), color: Cor.aviso) }
            Text(L("msig_valid_until", p.inner.expiration)).font(.caption).foregroundStyle(.secondary)
            if p.delaySec > 0 { Badge(text: L("msig_badge_delay", Int(p.delaySec)), color: Cor.aviso) }
        }

        SectionTitle(L("msig_what_it_does"))
        if p.decoded {
            ActionListView(tx: p.inner)
            Text(L("msig_abi_note"))
                .font(.caption).foregroundStyle(.secondary)
        } else {
            Text(L("msig_unreadable")).font(.callout).foregroundStyle(Cor.perigo)
        }

        SectionTitle(L("msig_approvals"))
        ForEach(p.auth, id: \.authority) { status in
            ThresholdCard(status: status)
        }
        approvalsList(p)

        footer(p)
    }

    private func approvalsList(_ p: MsigProposal) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(p.provided, id: \.level) { a in
                HStack {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Cor.sucesso)
                    Text(a.level).font(.callout.monospaced())
                    if p.invalidated.contains(a.level) { Badge(text: L("msig_badge_invalidated"), color: Cor.perigo) }
                    Spacer()
                    Text(a.time).font(.caption).foregroundStyle(.secondary)
                }
            }
            ForEach(p.requested, id: \.level) { a in
                HStack {
                    Image(systemName: "circle").foregroundStyle(.secondary)
                    Text(a.level).font(.callout.monospaced())
                    if a.level == mine { Badge(text: L("msig_badge_you"), color: Cor.primaria) }
                    Spacer()
                    Text(L("msig_pending")).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .glassCard(cornerRadius: 18, padding: 14)
    }

    private var mine: String { model.account?.authority ?? "" }

    @ViewBuilder
    private func footer(_ p: MsigProposal) -> some View {
        let canSign = model.account?.watchOnly == false
        let requested = p.requested.contains { $0.level == mine }
        let provided = p.provided.contains { $0.level == mine }
        let isProposer = model.account?.name == p.proposer
        HStack {
            if !canSign {
                Text(L("watch_only_cannot_sign")).font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
            if canSign && provided {
                Button(L("msig_unapprove")) {
                    action = MsigSheetRequest(title: L("msig_unapprove"),
                                              op: .unapprove(proposer: p.proposer, proposalName: p.proposalName), expectedHash: p.proposalHash)
                }
                .buttonStyle(.glass)
            }
            if canSign && (isProposer || p.expired) {
                Button(L("msig_cancel_proposal"), role: .destructive) {
                    action = MsigSheetRequest(title: L("msig_cancel_proposal"),
                                              op: .cancel(proposer: p.proposer, proposalName: p.proposalName), expectedHash: p.proposalHash)
                }
                .buttonStyle(.glass)
            }
            if canSign && p.decoded && !p.expired {
                let exec = Button(L("msig_execute")) {
                    action = MsigSheetRequest(title: L("msig_execute_title"),
                                              op: .exec(proposer: p.proposer, proposalName: p.proposalName, proposalHash: p.proposalHash),
                                              expectedHash: p.proposalHash)
                }
                if p.executable { exec.buttonStyle(.glassProminent) } else { exec.buttonStyle(.glass) }
                if requested {
                    Button(L("msig_approve")) {
                        action = MsigSheetRequest(title: L("msig_approve_title"),
                                                  op: .approve(proposer: p.proposer, proposalName: p.proposalName, proposalHash: p.proposalHash),
                                                  expectedHash: p.proposalHash)
                    }
                    .buttonStyle(.glassProminent)
                }
            }
        }
        .controlSize(.large)
    }

    private func load() async {
        guard let network = model.network else { return }
        let (node, chain, proposer, name) = (network.node, network.chainId, ref.proposer, ref.name)
        error = nil
        do {
            proposal = try await Core.run {
                try msigProposal(endpoint: node, chainId: chain, proposer: proposer, proposalName: name)
            }
        } catch {
            proposal = nil
            self.error = message(error)
        }
    }
}

struct WarningList: View {
    let warnings: [String]
    var body: some View {
        if !warnings.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                ForEach(warnings, id: \.self) { warning in
                    Label(warning, systemImage: "exclamationmark.octagon.fill")
                        .font(.callout)
                        .foregroundStyle((warning.contains("Quem controla isso") || warning.contains("Whoever controls this")) ? Cor.perigo : Cor.aviso)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassCard(cornerRadius: 16, padding: 12)
        }
    }
}

struct ThresholdCard: View {
    let status: MsigAuthStatus
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(status.authority).font(.headline.monospaced())
                Spacer()
                Badge(text: L("msig_weight_progress", Int(status.approvedWeight), Int(status.threshold)),
                      color: status.satisfied ? Cor.sucesso : Cor.aviso)
            }
            ProgressView(value: Double(min(status.approvedWeight, status.threshold)),
                         total: Double(max(status.threshold, 1)))
                .tint(status.satisfied ? Cor.sucesso : Cor.primaria)
            ForEach(Array(status.entries.enumerated()), id: \.offset) { _, entry in
                HStack(spacing: 8) {
                    Image(systemName: entry.approved ? "checkmark.circle.fill" : "circle")
                        .foregroundStyle(entry.approved ? Cor.sucesso : .secondary)
                    Text(entry.label).font(.caption.monospaced()).lineLimit(1).truncationMode(.middle)
                    Text(L("msig_weight", Int(entry.weight))).font(.caption).foregroundStyle(.secondary)
                    if !entry.note.isEmpty { Text(entry.note).font(.caption).foregroundStyle(.secondary) }
                    Spacer()
                }
            }
        }
        .glassCard(cornerRadius: 18, padding: 14)
    }
}

// MARK: revisar → assinar → transmitir

struct MsigSheetRequest: Identifiable {
    let id = UUID()
    let title: String
    var op: MsigOp?
    /// Para `propose`: monta a partir do formulário.
    var propose: (@Sendable (String, String, String, String) throws -> MsigPrepared)?
    /// Hash que a pessoa viu na tela. O núcleo recusa se a proposta mudou.
    var expectedHash: String?
    /// Conta da wallet que assina (o proponente, no propose). `nil` = a conta atual.
    var signer: Account?

    init(title: String, op: MsigOp, expectedHash: String) {
        self.title = title
        self.op = op
        self.expectedHash = expectedHash
    }

    init(title: String, signer: Account, propose: @escaping @Sendable (String, String, String, String) throws -> MsigPrepared) {
        self.title = title
        self.signer = signer
        self.propose = propose
    }
}

/// Mesmo caminho da `TransactionSheet`, com a transação interna e os avisos em destaque.
struct MsigSheet: View {
    @Environment(AppModel.self) private var model
    let request: MsigSheetRequest
    let onClose: () -> Void

    @State private var prepared: MsigPrepared?
    @State private var signed: SignedTx?
    @State private var doneId: String?
    @State private var working = false
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text(request.title).font(.title2.weight(.semibold))
                Spacer()
                if let network = model.network {
                    Badge(text: network.name.uppercased(), color: network.isTestnet ? Cor.testnet : .secondary)
                }
            }
            if let signer { Text(L("msig_signs", signer.authority)).font(.callout).foregroundStyle(.secondary) }
            content
            if let error { ErrorBanner(text: error) }
            footer
        }
        .padding(24)
        .frame(width: 600)
        .frame(minHeight: 460)
        .task { await prepare() }
    }

    private var signer: Account? { request.signer ?? model.account }

    /// Conferido aqui, fora do núcleo: sha256 dos bytes internos mostrados é o hash da proposta, é o que
    /// a pessoa abriu, e está dentro dos bytes que serão assinados (no approve, o hash; no propose, os bytes).
    private var hashMatches: Bool {
        guard let prepared, let inner = Data(hexString: prepared.inner.packedHex) else { return false }
        let computed = SHA256.hash(data: inner).map { String(format: "%02x", $0) }.joined()
        let outer = prepared.prepared.packedHex.lowercased()
        let bound: Bool
        switch prepared.prepared.actions.first?.action {
        case "approve": bound = outer.contains(computed)
        case "propose": bound = outer.contains(prepared.inner.packedHex.lowercased())
        default: bound = true
        }
        return computed == prepared.proposalHash.lowercased()
            && (request.expectedHash.map { $0.lowercased() == computed } ?? true)
            && bound
    }

    @ViewBuilder
    private var content: some View {
        if let doneId {
            VStack(spacing: 14) {
                Image(systemName: "checkmark.circle.fill").font(.system(size: 54)).foregroundStyle(Cor.sucesso)
                Text(L("broadcasted")).font(.title3.weight(.semibold))
                Text(doneId).font(.caption.monospaced()).textSelection(.enabled).foregroundStyle(.secondary)
                CopyButton(text: doneId, label: L("copy_id")).buttonStyle(.glass)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let prepared {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if signed != nil {
                        Label(L("signed_not_broadcast"), systemImage: "signature").font(.headline)
                    }
                    WarningList(warnings: prepared.warnings)
                    SectionTitle(L("msig_inner_tx"))
                    if prepared.inner.actions.isEmpty {
                        Text(L("msig_not_decoded")).font(.callout).foregroundStyle(.secondary)
                    } else {
                        ActionListView(tx: prepared.inner)
                    }
                    Label(hashMatches ? L("msig_hash_ok", prepared.proposalHash)
                                      : L("msig_hash_mismatch"),
                          systemImage: hashMatches ? "checkmark.seal.fill" : "xmark.octagon.fill")
                        .font(.caption.monospaced())
                        .foregroundStyle(hashMatches ? Cor.sucesso : Cor.perigo)
                        .textSelection(.enabled)
                    SectionTitle(L("msig_you_sign"))
                    ActionListView(tx: prepared.prepared)
                }
            }
        } else if error == nil {
            HStack(spacing: 10) {
                ProgressView().controlSize(.small)
                Text(L("msig_rereading")).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            Spacer()
        }
    }

    @ViewBuilder
    private var footer: some View {
        HStack {
            if doneId != nil {
                Spacer()
                Button(L("done"), action: onClose).buttonStyle(.glassProminent).keyboardShortcut(.defaultAction)
            } else if let signed {
                Button(L("close_without_broadcast"), role: .cancel, action: onClose)
                Spacer()
                Button(L("broadcast")) { Task { await broadcast(signed) } }
                    .buttonStyle(.glassProminent).disabled(working)
            } else {
                Button(L("cancel"), role: .cancel, action: onClose)
                Spacer()
                if let prepared {
                    if signer?.watchOnly != false {
                        Text(L("error_watch_only")).font(.callout).foregroundStyle(.secondary)
                    } else {
                        Button(L("sign")) { Task { await sign(prepared.prepared) } }
                            .buttonStyle(.glassProminent)
                            .disabled(working || !hashMatches)
                    }
                }
            }
        }
        .controlSize(.large)
    }

    private func prepare() async {
        guard let account = signer, let network = model.network else { return }
        let (node, chain, actor, perm) = (network.node, network.chainId, account.name, account.permission)
        do {
            if let op = request.op {
                prepared = try await Core.run {
                    try msigPrepare(endpoint: node, chainId: chain, actor: actor, permission: perm, op: op)
                }
            } else if let propose = request.propose {
                prepared = try await Core.run { try propose(node, chain, actor, perm) }
            }
        } catch {
            self.error = message(error)
        }
    }

    private func sign(_ tx: PreparedTx) async {
        guard let key = signer?.publicKey else { return }
        working = true
        error = nil
        defer { working = false }
        guard await Core.authenticate(reason: touchIdReason(signer?.authority ?? "")) else {
            error = L("error_auth_cancelled")
            return
        }
        do {
            signed = try await Core.run { try signTransaction(prepared: tx, publicKey: key) }
        } catch {
            self.error = message(error)
        }
    }

    /// Completa a frase do macOS "“Lastro” está tentando …", conforme a operação.
    private func touchIdReason(_ authority: String) -> String {
        switch request.op {
        case .approve: return L("msig_touchid_approve", authority)
        case .unapprove: return L("msig_touchid_unapprove", authority)
        case .exec: return L("msig_touchid_exec", authority)
        case .cancel: return L("msig_touchid_cancel", authority)
        case nil: return L("msig_touchid_propose", authority)
        }
    }

    private func broadcast(_ tx: SignedTx) async {
        guard let node = model.network?.node else { return }
        working = true
        error = nil
        defer { working = false }
        do {
            doneId = try await Core.run { try broadcastTransaction(endpoint: node, signedTx: tx) }
        } catch {
            self.error = message(error)
        }
    }
}

// MARK: nova proposta

struct NewProposalView: View {
    enum Kind: String, CaseIterable, Identifiable {
        case token, nft, burn, raw
        var id: String { rawValue }
        var label: String {
            switch self {
            case .token: return L("msig_kind_token")
            case .nft: return L("msig_kind_send_nft")
            case .burn: return L("burn_nft")
            case .raw: return L("msig_kind_raw")
            }
        }
    }

    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    /// Ações vindas da folha de envio ("propor em vez de enviar"). Vazio = a pessoa escolhe abaixo.
    var initial: [ActionRequest] = []
    @State private var proposerId: UUID?
    @State private var targetActor = ""
    @State private var targetPermission = "active"
    @State private var plan: MsigPlan?
    @State private var planError: String?
    @State private var kind = Kind.token
    @State private var to = ""
    @State private var amount = ""
    @State private var memo = ""
    @State private var assetIds = ""
    @State private var contract = ""
    @State private var actionName = ""
    @State private var dataHex = ""
    @State private var proposalName = msigRandomProposalName()
    @State private var days = 7
    @State private var review: MsigSheetRequest?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(L("msig_new_proposal")).font(.title2.weight(.semibold))
            Text(L("msig_new_subtitle_mac"))
                .font(.callout).foregroundStyle(.secondary)
            Form {
                Section(L("msig_who_acts")) {
                    TextField(L("section_account"), text: $targetActor)
                    TextField(L("permission"), text: $targetPermission)
                    if let plan {
                        LabeledContent(L("msig_request_approval_from"), value: plan.requested.joined(separator: ", "))
                        LabeledContent(L("msig_threshold"), value: L("msig_threshold_reach", Int(plan.threshold), Int(plan.reachableWeight)))
                        ForEach(plan.notes, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary) }
                    } else if let planError {
                        Text(planError).font(.caption).foregroundStyle(Cor.perigo)
                    }
                }
                Section(L("msig_who_proposes")) {
                    Picker(L("msig_proposer"), selection: $proposerId) {
                        ForEach(proposers) { Text($0.authority).tag(Optional($0.id)) }
                    }
                    if proposers.isEmpty {
                        Text(L("msig_no_proposer")).font(.caption).foregroundStyle(Cor.perigo)
                    }
                }
                if !initial.isEmpty {
                    Section(L("msig_what_to_do")) {
                        Text(LP("msig_initial_actions", initial.count))
                            .font(.callout).foregroundStyle(.secondary)
                    }
                } else { Section(L("msig_what_to_do")) {
                    Picker(L("msig_kind"), selection: $kind) {
                        ForEach(Kind.allCases) { Text($0.label).tag($0) }
                    }
                    switch kind {
                    case .token:
                        TextField(L("msig_to"), text: $to)
                        TextField(L("msig_amount_symbol", model.network?.symbol ?? ""), text: $amount)
                        TextField(L("msig_memo"), text: $memo)
                    case .nft:
                        TextField(L("msig_to"), text: $to)
                        TextField(L("msig_nft_ids_mac"), text: $assetIds)
                        TextField(L("msig_memo"), text: $memo)
                    case .burn:
                        TextField(L("msig_nft_id"), text: $assetIds)
                    case .raw:
                        TextField(L("msig_contract"), text: $contract)
                        TextField(L("msig_action"), text: $actionName)
                        TextField(L("msig_data_hex"), text: $dataHex)
                    }
                } }
                Section(L("msig_proposal")) {
                    TextField(L("name"), text: $proposalName)
                    Stepper(LP("msig_valid_days", days), value: $days, in: 1...30)
                }
            }
            .formStyle(.grouped)
            .font(.body.monospaced())
            if let error { ErrorBanner(text: error) }
            HStack {
                Button(L("cancel"), role: .cancel) { dismiss() }
                Spacer()
                Button(L("review")) { startReview() }
                    .buttonStyle(.glassProminent)
                    .disabled(plan?.canPropose != true || proposer == nil)
            }
            .controlSize(.large)
        }
        .padding(24)
        .frame(width: 560, height: 680)
        .task(id: "\(targetActor)@\(targetPermission)") { await loadPlan() }
        .onAppear {
            if targetActor.isEmpty { targetActor = model.account?.name ?? "" }
            if let current = model.account, current.permission != "active" { targetPermission = current.permission }
            // O proponente padrão é outra conta com chave: a atual muitas vezes é a que não assina sozinha.
            proposerId = (proposers.first { $0.id != model.account?.id } ?? proposers.first)?.id
        }
        .sheet(item: $review) { request in
            MsigSheet(request: request) {
                review = nil
                dismiss()
            }
        }
    }

    private func loadPlan() async {
        guard let node = model.network?.node, isValidAccountName(name: targetActor),
              isValidAccountName(name: targetPermission) else { plan = nil; return }
        let (actor, perm) = (targetActor, targetPermission)
        try? await Task.sleep(for: .milliseconds(300))
        guard !Task.isCancelled else { return }
        do {
            let result = try await Core.run { try msigPlan(endpoint: node, actor: actor, permission: perm) }
            guard !Task.isCancelled else { return }
            plan = result
            planError = nil
        } catch {
            guard !Task.isCancelled else { return }
            plan = nil
            planError = message(error)
        }
    }

    private func innerAction() -> MsigInnerAction? {
        guard let network = model.network else { return nil }
        let from = targetActor
        switch kind {
        case .token:
            guard let quantity = formatQuantity(amount, precision: network.precision, symbol: network.symbol) else { return nil }
            return .typed(request: .tokenTransfer(contract: network.tokenContract, from: from, to: to, quantity: quantity, memo: memo))
        case .nft:
            let ids = assetIds.split(separator: ",").compactMap { UInt64($0.trimmingCharacters(in: .whitespaces)) }
            guard !ids.isEmpty else { return nil }
            return .typed(request: .nftTransfer(from: from, to: to, assetIds: ids, memo: memo))
        case .burn:
            guard let id = UInt64(assetIds.trimmingCharacters(in: .whitespaces)) else { return nil }
            return .typed(request: .nftBurn(owner: from, assetId: id))
        case .raw:
            return .raw(contract: contract, action: actionName, dataHex: dataHex)
        }
    }

    private var proposers: [Account] {
        model.accounts.filter { !$0.watchOnly && $0.networkId == model.account?.networkId }
    }

    private var proposer: Account? { proposers.first { $0.id == proposerId } }

    private func startReview() {
        let actions: [MsigInnerAction]
        if initial.isEmpty {
            guard let action = innerAction() else {
                error = L("msig_fill_action")
                return
            }
            actions = [action]
        } else {
            actions = initial.map { .typed(request: $0) }
        }
        guard let proposer else { error = L("msig_choose_proposer"); return }
        error = nil
        let (actor, perm, name, seconds) = (targetActor, targetPermission, proposalName, UInt32(days * 86_400))
        review = MsigSheetRequest(title: L("msig_propose"), signer: proposer) { node, chain, proposer, proposerPerm in
            try msigPreparePropose(endpoint: node, chainId: chain, proposer: proposer, proposerPermission: proposerPerm,
                                   targetActor: actor, targetPermission: perm, actions: actions,
                                   proposalName: name, expireSeconds: seconds)
        }
    }
}

extension Data {
    init?(hexString: String) {
        guard hexString.count.isMultiple(of: 2) else { return nil }
        var bytes = [UInt8]()
        bytes.reserveCapacity(hexString.count / 2)
        var index = hexString.startIndex
        while index < hexString.endIndex {
            let next = hexString.index(index, offsetBy: 2)
            guard let byte = UInt8(hexString[index..<next], radix: 16) else { return nil }
            bytes.append(byte)
            index = next
        }
        self.init(bytes)
    }
}
