import AppKit
import Foundation
import LocalAuthentication
import Observation

struct Network: Codable, Identifiable, Hashable {
    var id = UUID()
    var name: String
    var chainId: String
    var node: String
    var atomicApi: String
    var imageTemplate: String
    var tokenContract = "eosio.token"
    var symbol: String
    var precision: Int
    var isTestnet = false

    static let atomicResizer = "https://resizer.atomichub.io/images/v1/preview?ipfs={hash}&size=370"

    static let defaults: [Network] = [
        Network(name: "WAX", chainId: "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4",
                node: "https://wax.greymass.com", atomicApi: "https://wax.api.atomicassets.io",
                imageTemplate: atomicResizer, symbol: "WAX", precision: 8),
        Network(name: "WAX Testnet", chainId: "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12",
                node: "https://waxtestnet.greymass.com", atomicApi: "https://test.wax.api.atomicassets.io",
                imageTemplate: atomicResizer, symbol: "WAX", precision: 8, isTestnet: true),
        Network(name: "EOS", chainId: "aca376f206b8fc25a6ed44dbdc66547c36c6c33e3a119ffbeaef943642f0e906",
                node: "https://eos.greymass.com", atomicApi: "https://eos.api.atomicassets.io",
                imageTemplate: atomicResizer, symbol: "EOS", precision: 4),
        Network(name: "Telos", chainId: "4667b205c6838ef70ff7988f6e8257e8be0e1284a2f59699054a018f743b1d11",
                node: "https://telos.greymass.com", atomicApi: "https://telos.api.atomicassets.io",
                imageTemplate: atomicResizer, symbol: "TLOS", precision: 4),
    ]
}

struct Account: Codable, Identifiable, Hashable {
    var id = UUID()
    var name: String
    var permission: String
    /// Chave pública cuja chave privada está no Keychain. `nil` = conta somente leitura.
    var publicKey: String?
    var networkId: UUID

    var watchOnly: Bool { publicKey == nil }
    var authority: String { "\(name)@\(permission)" }
}

private struct Persisted: Codable {
    var networks: [Network]
    var accounts: [Account]
    var selectedAccountId: UUID?
    var vaultKeys: [String]?
}

/// Chamadas ao núcleo Rust são bloqueantes; rodam fora da thread principal.
enum Core {
    static func run<T: Sendable>(_ work: @escaping @Sendable () throws -> T) async throws -> T {
        try await Task.detached(priority: .userInitiated, operation: work).value
    }

    /// Pede Touch ID ou a senha do Mac antes de usar uma chave.
    static func authenticate(reason: String) async -> Bool {
        let context = LAContext()
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else { return false }
        return (try? await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)) ?? false
    }
}

func message(_ error: Error) -> String {
    // Erros do núcleo carregam a mensagem pronta para a pessoa; sem isto aparece o nome interno do erro.
    if let core = error as? CoreError, let payload = Mirror(reflecting: core).children.first?.value {
        if let text = payload as? String { return text }
        if let text = Mirror(reflecting: payload).children.first(where: { $0.label == "message" })?.value as? String {
            return text
        }
    }
    return (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
}

@MainActor
@Observable
final class AppModel {
    static let shared = AppModel()

    /// Pedidos de assinatura vindos de sites, na ordem de chegada. Não são gravados em disco.
    var signingRequests: [SigningLink] = []

    func receive(link: String) {
        NSApp.activate(ignoringOtherApps: true)
        let uri = link.trimmingCharacters(in: .whitespacesAndNewlines)
        // anchor:// não carrega pedido: só traz o app para a frente.
        guard uri.utf8.count <= 65_536,
              let scheme = uri.split(separator: ":", maxSplits: 1).first?.lowercased(),
              SigningLink.schemes.contains(scheme),
              signingRequests.count < 8,
              !signingRequests.contains(where: { $0.uri == uri }) else { return }
        signingRequests.append(SigningLink(uri: uri))
    }

    func finish(_ request: SigningLink) {
        signingRequests.removeAll { $0.id == request.id }
    }

    var networks: [Network] = Network.defaults { didSet { save() } }
    var accounts: [Account] = [] { didSet { save() } }
    /// Chaves públicas cujas chaves privadas estão no Keychain (para não perder nenhuma de vista).
    var vaultKeys: [String] = [] { didSet { save() } }
    var selectedAccountId: UUID? { didSet { save(); Task { await refresh() } } }

    var info: AccountInfo?
    var balances: [String] = []
    var loading = false
    var loadError: String?

    private var loaded = false

    init() {
        load()
        loaded = true
    }

    var account: Account? {
        accounts.first { $0.id == selectedAccountId } ?? accounts.first
    }

    var network: Network? {
        guard let account else { return networks.first }
        return networks.first { $0.id == account.networkId }
    }

    func network(of account: Account) -> Network? {
        networks.first { $0.id == account.networkId }
    }

    func add(_ account: Account) {
        if let existing = accounts.first(where: {
            $0.name == account.name && $0.permission == account.permission && $0.networkId == account.networkId
        }) {
            selectedAccountId = existing.id
            return
        }
        accounts.append(account)
        selectedAccountId = account.id
    }

    func remove(_ account: Account) {
        // A chave continua no Keychain: apagar chave é uma ação separada, com confirmação.
        accounts.removeAll { $0.id == account.id }
        if selectedAccountId == account.id { selectedAccountId = accounts.first?.id }
    }

    func rememberKey(_ publicKey: String) {
        if !vaultKeys.contains(publicKey) { vaultKeys.append(publicKey) }
    }

    /// Apaga a chave privada do Keychain. As contas que a usavam viram somente leitura.
    func deleteKey(_ publicKey: String) throws {
        try vaultDeleteKey(publicKey: publicKey)
        vaultKeys.removeAll { $0 == publicKey }
        for index in accounts.indices where accounts[index].publicKey == publicKey {
            accounts[index].publicKey = nil
        }
    }

    func refresh() async {
        guard let account, let network else {
            info = nil
            balances = []
            return
        }
        loading = true
        loadError = nil
        defer { loading = false }
        let (node, name, contract) = (network.node, account.name, network.tokenContract)
        do {
            async let i = Core.run { try accountInfo(endpoint: node, name: name) }
            async let b = Core.run { try tokenBalances(endpoint: node, contract: contract, account: name) }
            let (newInfo, newBalances) = try await (i, b)
            guard self.account?.id == account.id else { return }
            info = newInfo
            balances = newBalances
        } catch {
            guard self.account?.id == account.id else { return }
            info = nil
            balances = []
            loadError = message(error)
        }
    }

    // MARK: persistência (nenhum segredo: só redes e nomes de conta)

    private static var stateURL: URL {
        let base: URL
        if let override = ProcessInfo.processInfo.environment["LASTRO_STATE_DIR"] {
            base = URL(fileURLWithPath: override)
        } else {
            base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
                .appendingPathComponent("Lastro")
        }
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return base.appendingPathComponent("state.json")
    }

    private func load() {
        guard let data = try? Data(contentsOf: Self.stateURL),
              let state = try? JSONDecoder().decode(Persisted.self, from: data) else { return }
        networks = state.networks.isEmpty ? Network.defaults : state.networks
        accounts = state.accounts
        var keys = state.vaultKeys ?? []
        for key in state.accounts.compactMap(\.publicKey) where !keys.contains(key) { keys.append(key) }
        vaultKeys = keys
        selectedAccountId = state.selectedAccountId ?? state.accounts.first?.id
    }

    private func save() {
        guard loaded else { return }
        let state = Persisted(networks: networks, accounts: accounts, selectedAccountId: selectedAccountId, vaultKeys: vaultKeys)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        if let data = try? encoder.encode(state) {
            try? data.write(to: Self.stateURL, options: [.atomic])
        }
    }
}

/// Converte o que a pessoa digitou ("1,5") na quantia exata que a rede espera ("1.50000000 WAX").
/// Só texto e inteiros: nenhum arredondamento de ponto flutuante.
func formatQuantity(_ input: String, precision: Int, symbol: String) -> String? {
    let cleaned = input.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".")
    let parts = cleaned.split(separator: ".", omittingEmptySubsequences: false)
    guard parts.count <= 2, let whole = parts.first, !whole.isEmpty,
          whole.allSatisfy(\.isASCIIDigit) else { return nil }
    let fraction = parts.count == 2 ? String(parts[1]) : ""
    guard fraction.allSatisfy(\.isASCIIDigit), fraction.count <= precision else { return nil }
    let padded = fraction + String(repeating: "0", count: precision - fraction.count)
    guard (whole + padded).contains(where: { $0 != "0" }) else { return nil }
    let number = precision == 0 ? String(whole) : "\(whole).\(padded)"
    return "\(number) \(symbol)"
}

private extension Character {
    var isASCIIDigit: Bool { isASCII && isNumber }
}
