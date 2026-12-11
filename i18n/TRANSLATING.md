# Traduzindo o Lastro

`pt-BR.json` é a fonte. Cada idioma tem um arquivo com as mesmas chaves (`en.json`, `zh-Hans.json`…).
Depois de editar, rode `python3 tools/i18n.py generate` e `python3 tools/i18n.py check`.
Os arquivos de `android/app/src/main/res/values*/strings.xml` e `app/Sources/Lastro/Resources/*.lproj`
são gerados: não edite à mão.

## Regras
- Placeholders (`%1$s`, `%1$d`, `{hash}`) ficam intactos; a ordem pode mudar, o número não.
- Plurais: um objeto com as categorias CLDR do idioma (lista em `tools/i18n.py`, PLURALS); toda forma contém `%1$d`.
- Textos em CAIXA ALTA são selos (badges) curtos: mantenha curtos e em caixa alta quando a escrita tiver.
- `touchid_*` completa a frase do macOS "“Lastro” está tentando …": comece com o verbo, sem ponto final.
- Não traduza: nomes de conta, ações e contratos, dados da rede, nomes de rede, Anchor, WharfKit, Keychain, Touch ID, AtomicAssets, `esr://`, `PVT_K1_`.

## Contexto de algumas chaves
- `badge_irreversible`: aparece ao lado de uma ação que não pode ser desfeita (queimar NFT, por exemplo). Precisa ser inequívoco.
- `badge_ledger_watch_only`: conta de carteira de hardware Ledger, importada só para leitura.
- `badge_threshold`: limiar de assinaturas de uma permissão multisig.
- `parent_of`: permissão pai ("filha de owner").
- `section_wallet`: título da seção da barra lateral com as telas da wallet.
- `broadcasted`: a transação foi transmitida à rede.
- `accounts_and_keys`, `import_result`, `backup_summary`: só juntam outras frases (`backup_summary` = "arquivo.json: 3 contas, 1 rede.").
- `field_schema`, `field_template`, `field_mint`: termos do padrão AtomicAssets; manter em inglês é aceitável.
- `max`: botão curto que preenche o saldo inteiro.
