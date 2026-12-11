# Lastro — glossary: Arabic (ar, Modern Standard Arabic)

One term per concept; use it everywhere in `ar.json`.

| Concept (pt-BR) | Arabic | Notes |
|---|---|---|
| wallet (carteira / wallet) | محفظة | "المحفظة" in titles and tabs. |
| account (conta) | حساب | Plural: حسابات. With numbers 11–99: حسابًا. |
| private key (chave privada) | مفتاح خاص | Never "مفتاح سري" (ambiguous with password). |
| watch-only / read-only (somente leitura) | للقراءة فقط | Badge: "للقراءة فقط". Verb "track an account": متابعة حساب. |
| sign (assinar) | توقيع (noun/masdar), وقّع (imperative) | Buttons use the masdar: "توقيع". "Sign as X": "التوقيع بصفتك X". |
| signature (assinatura) | توقيع | |
| broadcast (transmitir) | بث | "بث المعاملة"; past: "تم البث"; not broadcast: "لم تُبث". |
| burn (queimar) | حرق | Destroy an NFT permanently. "حرق NFT". |
| testnet | شبكة اختبار | Badge: "شبكة اختبار". |
| permission (permissão) | صلاحية | Antelope permission (owner/active); plural: صلاحيات. Names owner/active stay in Latin. |
| backup | نسخة احتياطية | "ملف النسخة الاحتياطية". |
| transaction (transação) | معاملة | |
| key (chave) | مفتاح | Plural: مفاتيح. Public key: مفتاح عام. |
| network (rede) | شبكة | Plural: شبكات. |
| node (nó) | عقدة | "عقدة (API)". |
| site / website (site) | موقع | Plural: مواقع. |
| token | توكن (pl. توكنات) | Not "رمز", which is reserved for symbol (símbolo). |
| request (pedido) | طلب | Signing request: طلب توقيع. |
| irreversible | لا يمكن التراجع عنه | Badge: "لا رجعة فيه". |
| proposal (proposta) | مقترح | Multisig (eosio.msig) |
| propose (propor) | اقتراح | Multisig (eosio.msig) |
| proposer (proponente) | مقدّم المقترح | Multisig (eosio.msig) |
| approve / approval (aprovar / aprovação) | موافقة | Multisig (eosio.msig) |
| withdraw approval (retirar aprovação) | سحب الموافقة | Multisig (eosio.msig) |
| execute (executar) | تنفيذ | Multisig (eosio.msig) |
| threshold (limiar) | الحد | Multisig (eosio.msig) |
| weight (peso) | وزن | Multisig (eosio.msig) |
| inner transaction (transação interna) | المعاملة الداخلية | Multisig (eosio.msig) |
| action (ação) | إجراء | Multisig (eosio.msig) |

## Not translated
Lastro, Anchor, Anchor Link, WharfKit, Keychain, Touch ID, AtomicAssets, macOS, Android, Mac, Ledger, JSON, NFT, WAX, API, ID, Chain ID, `esr://`, `PVT_K1_`, `5…`; account, action, contract and network names.

## Style
- Placeholders stay ASCII (`%1$s`, `%1$d`, `{hash}`); Western digits only inside placeholders.
- No bidi control characters. In `badge_ledger_watch_only` the arrow is "←" (reading direction).
- Plurals use all six CLDR forms (zero, one, two, few, many, other) and every form contains `%1$d`.
- `touchid_*`: masdar verb phrase fitting "يحاول ”Lastro“ …", no final period.
- Quoted names use guillemets: «…».
