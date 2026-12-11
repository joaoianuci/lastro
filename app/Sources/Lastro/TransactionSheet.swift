import SwiftUI

/// Revisar → assinar → transmitir, em três passos separados.
/// A pessoa vê cada ação decodificada antes de assinar, e pode assinar sem transmitir.
struct TransactionSheet: View {
    enum Step {
        case preparing
        case review(PreparedTx)
        case signed(SignedTx)
        case done(String)
    }

    @Environment(AppModel.self) private var model
    let title: String
    let requests: [ActionRequest]
    let onClose: () -> Void

    @State private var step: Step = .preparing
    @State private var prepared: PreparedTx?
    @State private var working = false
    @State private var error: String?
    @State private var proposing = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text(title).font(.title2.weight(.semibold))
                Spacer()
                if let network = model.network {
                    Badge(text: network.name.uppercased(), color: network.isTestnet ? Cor.testnet : .secondary)
                }
            }
            content
            if let error { ErrorBanner(text: error) }
            footer
        }
        .padding(24)
        .frame(width: 560)
        .frame(minHeight: 380)
        .task { await prepare() }
        .sheet(isPresented: $proposing) { NewProposalView(initial: requests) }
    }

    @ViewBuilder
    private var content: some View {
        switch step {
        case .preparing:
            HStack(spacing: 10) {
                ProgressView().controlSize(.small)
                Text(L("building_tx")).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        case .review(let tx):
            ScrollView { actionList(tx) }
        case .signed(let signed):
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Label(L("signed_not_broadcast"), systemImage: "signature")
                        .font(.headline)
                    if let prepared { actionList(prepared) }
                    detailRow(L("tx_id"), signed.txId)
                    detailRow(L("signature"), signed.signatures.first ?? "")
                }
            }
        case .done(let txId):
            VStack(spacing: 14) {
                Image(systemName: "checkmark.circle.fill")
                    .font(.system(size: 54))
                    .foregroundStyle(Cor.sucesso)
                Text(L("broadcasted")).font(.title3.weight(.semibold))
                Text(txId).font(.caption.monospaced()).textSelection(.enabled)
                    .multilineTextAlignment(.center).foregroundStyle(.secondary)
                CopyButton(text: txId, label: L("copy_id")).buttonStyle(.glass)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func actionList(_ tx: PreparedTx) -> some View {
        ActionListView(tx: tx)
    }

    private func detailRow(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label).font(.caption).foregroundStyle(.secondary)
            Text(value).font(.caption.monospaced()).textSelection(.enabled)
        }
    }

    @ViewBuilder
    private var footer: some View {
        HStack {
            switch step {
            case .preparing:
                Button(L("cancel"), role: .cancel, action: onClose)
                Spacer()
            case .review(let tx):
                Button(L("cancel"), role: .cancel, action: onClose)
                Button(L("msig_propose_instead")) { proposing = true }
                    .help(L("msig_propose_instead_help"))
                Spacer()
                if model.account?.watchOnly == true {
                    Text(L("watch_only_cannot_sign"))
                        .font(.callout).foregroundStyle(.secondary)
                } else {
                    Button(L("sign")) { Task { await sign(tx) } }
                        .buttonStyle(.glassProminent)
                        .disabled(working)
                }
            case .signed(let signed):
                Button(L("close_without_broadcast"), role: .cancel, action: onClose)
                CopyButton(text: signedJSON(signed), label: L("copy_signed_tx"))
                Spacer()
                Button(L("broadcast")) { Task { await broadcast(signed) } }
                    .buttonStyle(.glassProminent)
                    .disabled(working)
            case .done:
                Spacer()
                Button(L("done"), action: onClose)
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
            }
        }
        .controlSize(.large)
    }

    private func prepare() async {
        guard let account = model.account, let network = model.network else { return }
        let (node, chain, actor, permission, actions) =
            (network.node, network.chainId, account.name, account.permission, requests)
        do {
            let tx = try await Core.run {
                try prepareTransaction(endpoint: node, chainId: chain, actor: actor,
                                       permission: permission, actions: actions, expireSeconds: 120)
            }
            prepared = tx
            step = .review(tx)
        } catch {
            self.error = message(error)
        }
    }

    private func sign(_ tx: PreparedTx) async {
        guard let key = model.account?.publicKey else { return }
        working = true
        error = nil
        defer { working = false }
        guard await Core.authenticate(reason: L("touchid_sign_tx", model.account?.authority ?? "")) else {
            error = L("error_auth_cancelled")
            return
        }
        do {
            step = .signed(try await Core.run { try signTransaction(prepared: tx, publicKey: key) })
        } catch {
            self.error = message(error)
        }
    }

    private func broadcast(_ signed: SignedTx) async {
        guard let node = model.network?.node else { return }
        working = true
        error = nil
        defer { working = false }
        do {
            let txId = try await Core.run { try broadcastTransaction(endpoint: node, signedTx: signed) }
            step = .done(txId)
            await model.refresh()
        } catch {
            self.error = message(error)
        }
    }

    private func signedJSON(_ signed: SignedTx) -> String {
        let object: [String: Any] = [
            "signatures": signed.signatures,
            "compression": 0,
            "packed_context_free_data": "",
            "packed_trx": signed.packedHex,
        ]
        let data = try? JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys])
        return data.flatMap { String(data: $0, encoding: .utf8) } ?? ""
    }
}
