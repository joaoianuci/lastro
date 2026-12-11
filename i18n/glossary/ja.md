# Lastro 用語集：日本語（ja）

1つの概念に1つの訳語を固定し、全体で統一する。

| 概念 | pt-BR | ja | 備考 |
|---|---|---|---|
| wallet | carteira / wallet | ウォレット | |
| account | conta | アカウント | Antelope のアカウント名は訳さない |
| private key | chave privada | 秘密鍵 | |
| public key | chave pública | 公開鍵 | |
| key | chave | 鍵 | 「鍵を保存」「鍵を削除」 |
| watch-only (read-only account) | somente leitura / leitura | 閲覧専用 | バッジも「閲覧専用」系で統一 |
| sign | assinar | 署名 | 「署名する」 |
| broadcast | transmitir | ブロードキャスト | 署名済みトランザクションをネットワークへ送信 |
| burn | queimar | バーン | NFT を完全に破棄すること。説明文では「完全に破棄」と明記 |
| testnet | testnet | テストネット | |
| permission | permissão | 権限 | owner / active などの権限名は訳さない |
| backup | backup | バックアップ | |
| transaction | transação | トランザクション | 「トランザクション ID」 |
| network | rede | ネットワーク | ネットワーク名は訳さない |
| node | nó | ノード | |
| site / website | site | サイト | |
| signing request | pedido de assinatura | 署名リクエスト | |
| threshold | limiar | しきい値 | |
| Keychain | Keychain | Keychain | 訳さない |
| proposal | proposta | 提案 | Multisig (eosio.msig) |
| propose | propor | 提案する | Multisig (eosio.msig) |
| proposer | proponente | 提案者 | Multisig (eosio.msig) |
| approve / approval | aprovar / aprovação | 承認 | Multisig (eosio.msig) |
| withdraw approval | retirar aprovação | 承認を取り消す | Multisig (eosio.msig) |
| execute | executar | 実行 | Multisig (eosio.msig) |
| weight | peso | 重み | Multisig (eosio.msig) |
| inner transaction | transação interna | 内部トランザクション | Multisig (eosio.msig) |
| action | ação | アクション | Multisig (eosio.msig) |

## 訳さないもの
Lastro、Anchor、Anchor Link、WharfKit、Keychain、Touch ID、AtomicAssets、macOS、Android、Mac、JSON、NFT、WAX、`esr://`、`PVT_K1_`、`5…`、アカウント名・コントラクト名・アクション名・ネットワーク名。

## その他の決まり
- 全角句読点（、。：？「」（））を使う。
- バッジはできるだけ 2〜6 文字。
- `touchid_*` は macOS の文「“Lastro”が〈断片〉しようとしています。」に入る断片。「しようとしています」の前に入る名詞句で、句点なし。例：「%1$sとしてトランザクションに署名」。
- AtomicAssets の Schema / Template / Mint は英語のまま。
