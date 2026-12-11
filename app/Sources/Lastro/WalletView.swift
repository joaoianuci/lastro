import SwiftUI

struct WalletView: View {
    @Environment(AppModel.self) private var model
    @State private var sending = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                if let error = model.loadError { ErrorBanner(text: error) }
                hero
                if let info = model.info {
                    SectionTitle(L("resources"))
                    GlassEffectContainer(spacing: 16) {
                        HStack(spacing: 16) {
                            ResourceGauge(title: "CPU", unit: "ms", usage: info.cpu, divisor: 1000, icon: "cpu")
                            ResourceGauge(title: "NET", unit: "KB", usage: info.net, divisor: 1024, icon: "arrow.up.arrow.down")
                            ResourceGauge(title: "RAM", unit: "KB", usage: info.ram, divisor: 1024, icon: "memorychip")
                        }
                    }
                }
                if !model.balances.isEmpty {
                    SectionTitle(L("tokens_in", model.network?.tokenContract ?? ""))
                    VStack(spacing: 0) {
                        ForEach(Array(model.balances.enumerated()), id: \.offset) { index, balance in
                            let parts = balance.split(separator: " ")
                            HStack {
                                Text(parts.last.map(String.init) ?? "").font(.headline)
                                Spacer()
                                Text(parts.first.map(String.init) ?? balance)
                                    .font(.body.monospacedDigit())
                            }
                            .padding(.vertical, 10)
                            if index < model.balances.count - 1 { Divider() }
                        }
                    }
                    .glassCard(padding: 18)
                }
            }
            .padding(28)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(L("tab_wallet"))
        .toolbar {
            ToolbarItem {
                Button(L("refresh"), systemImage: "arrow.clockwise") { Task { await model.refresh() } }
                    .disabled(model.loading)
            }
        }
        .sheet(isPresented: $sending) { SendTokenView() }
    }

    private var hero: some View {
        let core = model.balances.first { $0.hasSuffix(" \(model.network?.symbol ?? "")") }
            ?? model.info?.coreBalance
        let parts = (core ?? "").split(separator: " ")
        return VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 10) {
                Text(model.account?.name ?? "").font(.title3.weight(.semibold))
                if let account = model.account {
                    Badge(text: account.watchOnly ? L("badge_watch_only") : "@\(account.permission)",
                          color: account.watchOnly ? .secondary : .accentColor)
                }
                Spacer()
                if model.loading { ProgressView().controlSize(.small) }
            }
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(parts.first.map(String.init) ?? "—")
                    .font(.system(size: 52, weight: .semibold, design: .rounded).monospacedDigit())
                    .contentTransition(.numericText())
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                Text(parts.last.map(String.init) ?? model.network?.symbol ?? "")
                    .font(.title2.weight(.medium))
                    .foregroundStyle(Cor.destaque)
            }
            HStack(spacing: 12) {
                Button(L("send"), systemImage: "arrow.up.right") { sending = true }
                    .buttonStyle(.glassProminent)
                if let name = model.account?.name {
                    CopyButton(text: name, label: L("copy_account_name")).buttonStyle(.glass)
                }
            }
            .controlSize(.large)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassCard(cornerRadius: 30, padding: 26)
    }
}

struct ResourceGauge: View {
    let title: String
    let unit: String
    let usage: ResourceUsage
    let divisor: Double
    let icon: String

    var body: some View {
        let fraction = usage.max > 0 ? min(1, max(0, Double(usage.used) / Double(usage.max))) : 0
        VStack(alignment: .leading, spacing: 10) {
            Label(title, systemImage: icon).font(.subheadline.weight(.semibold))
            Gauge(value: fraction) { EmptyView() }
                .gaugeStyle(.accessoryLinearCapacity)
                .tint(fraction > 0.85 ? Cor.perigo : fraction > 0.6 ? Cor.aviso : Cor.primaria)
            Text(L("gauge_usage", format(usage.used), format(usage.max), unit))
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassCard(cornerRadius: 20, padding: 16)
    }

    private func format(_ value: Int64) -> String {
        (Double(value) / divisor).formatted(.number.precision(.fractionLength(0...1)))
    }
}

struct SendTokenView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var to = ""
    @State private var amount = ""
    @State private var symbol = ""
    @State private var memo = ""
    @State private var requests: [ActionRequest]?

    var body: some View {
        if let requests {
            TransactionSheet(title: L("send_tokens"), requests: requests) { dismiss() }
        } else {
            form
        }
    }

    private var symbols: [(symbol: String, precision: Int)] {
        var result: [(String, Int)] = model.balances.compactMap { balance in
            let parts = balance.split(separator: " ")
            guard parts.count == 2 else { return nil }
            let decimals = parts[0].split(separator: ".").dropFirst().first?.count ?? 0
            return (String(parts[1]), decimals)
        }
        if result.isEmpty, let net = model.network { result = [(net.symbol, net.precision)] }
        return result
    }

    private var quantity: String? {
        guard let chosen = symbols.first(where: { $0.symbol == symbol }) ?? symbols.first else { return nil }
        return formatQuantity(amount, precision: chosen.precision, symbol: chosen.symbol)
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text(L("send_tokens")).font(.title2.weight(.semibold))
            Form {
                TextField(L("to_account"), text: $to)
                    .autocorrectionDisabled()
                HStack {
                    TextField(L("amount"), text: $amount)
                    Picker("", selection: $symbol) {
                        ForEach(symbols, id: \.symbol) { Text($0.symbol).tag($0.symbol) }
                    }
                    .labelsHidden()
                    .frame(width: 110)
                }
                TextField(L("memo_optional"), text: $memo)
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            if !to.isEmpty && !isValidAccountName(name: to) {
                Text(L("invalid_account_name")).font(.callout).foregroundStyle(Cor.perigo)
            }
            HStack {
                Button(L("cancel"), role: .cancel) { dismiss() }
                Spacer()
                Button(L("review")) {
                    guard let account = model.account, let network = model.network, let quantity else { return }
                    requests = [.tokenTransfer(contract: network.tokenContract, from: account.name,
                                               to: to, quantity: quantity, memo: memo)]
                }
                .buttonStyle(.glassProminent)
                .keyboardShortcut(.defaultAction)
                .disabled(!isValidAccountName(name: to) || quantity == nil)
            }
        }
        .padding(24)
        .frame(width: 480)
        .onAppear { if symbol.isEmpty { symbol = symbols.first?.symbol ?? "" } }
    }
}
