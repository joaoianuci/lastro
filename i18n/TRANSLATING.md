# Translating Lastro

`pt-BR.json` is the source. Each language has a file with the same keys (`en.json`, `zh-Hans.json`…).
After editing, run `python3 tools/i18n.py generate` and `python3 tools/i18n.py check`.
The files in `android/app/src/main/res/values*/strings.xml` and `app/Sources/Lastro/Resources/*.lproj`
are generated: do not edit them by hand. Each language also has a glossary in `i18n/glossary/`.

## Rules
- Placeholders (`%1$s`, `%1$d`, `{hash}`) stay intact; their order may change, their number may not.
- Plurals: an object with the language's CLDR categories (list in `tools/i18n.py`, PLURALS); every form contains `%1$d`.
- ALL-CAPS texts are short badges: keep them short, and in capitals where the script has them.
- `touchid_*` completes the macOS sentence "“Lastro” is trying to …": start with the verb, no final period.
- Do not translate: account, action and contract names, chain data, network names, Anchor, WharfKit, Keychain, Touch ID, AtomicAssets, `esr://`, `PVT_K1_`.

## Context for some keys
- `badge_irreversible`: shown next to an action that cannot be undone (burning an NFT, for example). It must be unambiguous.
- `badge_ledger_watch_only`: a Ledger hardware wallet account, imported as watch-only.
- `badge_threshold`: signature threshold of a multisig permission.
- `parent_of`: parent permission ("child of owner").
- `section_wallet`: title of the sidebar section with the wallet screens.
- `broadcasted`: the transaction was broadcast to the network.
- `accounts_and_keys`, `import_result`, `backup_summary`: they only join other phrases (`backup_summary` = "file.json: 3 accounts, 1 network.").
- `field_schema`, `field_template`, `field_mint`: AtomicAssets terms; keeping them in English is acceptable.
- `max`: short button that fills in the whole balance.
- `msig_*`: multisig screens (`eosio.msig` proposals). "Multisig", `eosio.msig` and `propose` are not translated.
- `msig_touchid_*`: follow the `touchid_*` rule (they complete the macOS sentence).
- `msig_biometric_as`: operation title + account, in the Android fingerprint prompt ("Approve proposal as account@active").
- `msig_*_mac` / `msig_*_phone`: the same warning in the macOS version and the (shorter) Android version.
- `msig_weight_progress`: badge with the approved weight and the threshold ("2 OF 3").

## Checking on a device
- Android tab labels shrink to fit one line; long words (German "Einstellungen") are the usual test.
- Look at Arabic for right-to-left layout: chain data (accounts, amounts, hashes) must still read left to right.
