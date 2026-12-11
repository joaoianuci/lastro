import Foundation

// Textos da interface: Resources/<idioma>.lproj, gerados por tools/i18n.py a partir de i18n/*.json.
// Sem tradução para o idioma do sistema, o macOS usa pt-BR (CFBundleDevelopmentRegion).

/// Texto da interface pela chave.
func L(_ key: String) -> String {
    Bundle.main.localizedString(forKey: key, value: nil, table: nil)
}

/// Texto com argumentos (`%1$@`, `%1$ld`), na ordem que cada idioma precisar.
func L(_ key: String, _ args: CVarArg...) -> String {
    String(format: L(key), locale: Locale.current, arguments: args)
}

/// Texto que muda com a quantidade (Localizable.stringsdict).
func LP(_ key: String, _ count: Int) -> String {
    String.localizedStringWithFormat(L(key), count)
}
