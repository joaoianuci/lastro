# Lastro

A native wallet for Antelope chains (WAX, EOS, Telos and any other you add), focused on AtomicAssets NFTs. Built to replace Anchor day to day: it imports Anchor's backup, opens the same site links, and shows you, field by field, what you are about to sign.

| macOS | Android |
|---|---|
| ![Wallet on macOS](docs/img/mac/1-wallet.png) | <img src="docs/img/android/1-wallet.png" width="260" alt="Wallet on Android"> |

- `core/`: Rust core. Keys, signing, serialization, ABI-driven decoder, site links (ESR), node client and AtomicAssets client.
- `app/`: SwiftUI interface for macOS 26+, with Liquid Glass. Talks to the core through UniFFI.
- `android/`: Kotlin interface with Jetpack Compose (Android 11+, arm64). Same core.
- `i18n/`: interface text in 10 languages (Portuguese, English, Spanish, Simplified Chinese, Hindi, Arabic, French, Russian, Japanese, German).
- `brand/` and `design/`: logo, icon, the color system ([design/colors.md](design/colors.md)) and how multisig works ([design/multisig.md](design/multisig.md)).

The screenshots in this guide use a WAX Testnet account.

## User guide

### 1. Bring your accounts from Anchor

In Anchor on your computer, open the menu, choose **Backup** and save the JSON file.

- **macOS:** in the account menu, choose "Import from Anchor…" and pick the file.
- **Android:** move the file to your phone, open **Settings → Import from Anchor** and pick the file.

<img src="docs/img/android/5-import-anchor.png" width="260" alt="Import from Anchor">

Select the accounts and type your Anchor password. Without the password the accounts come in as **watch-only**: you see balances and NFTs but cannot sign. Ledger accounts are always watch-only.

You can also add an account by hand, with or without its private key:

<img src="docs/img/android/6-add-account.png" width="260" alt="Add account">

### 2. Wallet

Balance, CPU, NET and RAM usage, and the account's tokens. The bars turn yellow above 60% and red above 85%.

To switch accounts, tap the account name at the top. With many accounts a search field appears.

<img src="docs/img/android/7-switch-account.png" width="260" alt="Switch account">

### 3. Send

Tap **Send**, fill in the recipient, amount and memo, then tap **Review**. The review screen shows each action exactly as it goes to the network. Only then come the fingerprint (or Touch ID) and the broadcast: review, sign and broadcast are three separate steps.

### 4. NFTs

A grid of the account's AtomicAssets NFTs, with search by name. Select one or several to send; with a single one selected you also get **History** and **Burn**.

| macOS | Android |
|---|---|
| ![NFTs on macOS](docs/img/mac/2-nfts.png) | <img src="docs/img/android/2-nfts.png" width="260" alt="NFTs on Android"> |

Burning destroys the NFT for good. Every action that cannot be undone carries a red **IRREVERSIBLE** badge and asks for one more confirmation.

### 5. NFT history

Everything that came in and went out of the account, with sender, recipient, memo and date.

| macOS | Android |
|---|---|
| ![History on macOS](docs/img/mac/3-history.png) | <img src="docs/img/android/3-history.png" width="260" alt="History on Android"> |

### 6. Sign in to sites and sign requests

Sites that use Anchor Link or WharfKit open the wallet with an `esr://` link. Lastro answers `esr://`, `esr-anchor://` and `anchor://`.

- **macOS:** in **Sites**, click "Open these links in Lastro" so it takes over from Anchor. The same screen gives the links back to Anchor.
- **Android:** the first time, the system asks which app opens the link; choose **Lastro**.

A sign-in shows which site is asking and which account you will sign in with. It moves no funds and changes no permissions.

<img src="docs/img/android/8-site-login.png" width="260" alt="Site sign-in">

A signing request shows every action and every field. If the request touches the account's keys or contract (`updateauth`, `linkauth`, `setcode` and the like), a red warning appears: whoever controls the permissions controls the account.

<img src="docs/img/android/9-dangerous-request.png" width="260" alt="Dangerous request">

Lastro refuses anything it cannot fully decode, requests for another chain, delayed transactions, and callbacks to anything that is not `https`.

### 7. Multisig

Accounts whose permission needs more than one signature (for example, 2 of 3 accounts) work through `eosio.msig` proposals. The **Multisig** tab lists the proposals made by the current account and opens anyone's proposal by proposer and name.

- **Propose:** when the account cannot sign alone, the send sheet offers **Propose instead of sending**. Lastro works out which accounts must approve and refuses a proposal whose threshold cannot be reached.
- **Approve:** the proposal screen shows the inner transaction decoded action by action, the proposal hash, and how far each permission is from its threshold. Your approval carries that hash, so the chain refuses it if the proposal was swapped after you looked.
- **Execute** once the threshold is reached, **withdraw** your approval, or **cancel** a proposal you made.

| macOS | Android |
|---|---|
| ![Multisig on macOS](docs/img/mac/6-multisig.png) | <img src="docs/img/android/10-multisig-proposal.png" width="260" alt="Proposal on Android"> |

Without an indexer Lastro cannot find, on its own, other people's proposals that ask for your approval: open them with the proposer and the name you were sent. Rules, threats and what is left out: [design/multisig.md](design/multisig.md).

### 8. Permissions, networks and settings

The **Permissions** screen shows each permission with its threshold, keys and linked accounts.

![Permissions on macOS](docs/img/mac/4-permissions.png)

WAX, WAX Testnet, EOS and Telos come preconfigured. On Android, **Settings** holds accounts, stored keys and networks.

| macOS | Android |
|---|---|
| ![Networks on macOS](docs/img/mac/5-networks.png) | <img src="docs/img/android/4-settings.png" width="260" alt="Settings on Android"> |

### 9. Languages

The interface follows the system language: Portuguese, English, Spanish, Simplified Chinese, Hindi, Arabic (right to left), French, Russian, Japanese and German. On Android you can also pick a language for Lastro alone in the system's app settings. Account names, actions and amounts always read left to right.

<img src="docs/img/android/12-languages.png" width="600" alt="Russian, Japanese and Arabic">

To help translate, see [i18n/TRANSLATING.md](i18n/TRANSLATING.md).

## How security works

- **macOS:** the private key lives in the Keychain and only the Rust core reads it. Before each signature the Mac asks for Touch ID or your password.
- **Android:** the system cannot keep Antelope's key type in hardware. Each key is encrypted by a hardware-backed key of the device, released by your fingerprint for every signature. This is somewhat weaker than on the Mac: while signing, the key passes through the app's memory for a moment. If you add or remove a fingerprint, Android invalidates the stored keys and you import the backup again. The app blocks screenshots and stays out of cloud backups.
- The review screen is built from the same bytes that get signed.
- Every transaction is bound to the chain ID of the chosen network; a node from another chain is refused.
- `https://` endpoints only. No telemetry.
- NFT images: IPFS content only, through the configured gateway. NFTs that point to a direct URL show no image, so a server chosen by the NFT's creator never sees your IP.
- Removing an account from the list does not delete its key. Deleting keys is a separate action with its own confirmation.

## Build

### macOS

```bash
./build.sh
```

```bash
open build/Lastro.app
```

The build is ad-hoc signed: after each `./build.sh` macOS may ask for your Keychain password again before the app can read its keys.

### Android

Needs Rust with the `aarch64-linux-android` target (via rustup), NDK 27 and JDK 17.

```bash
./android-core.sh
```

```bash
cd android && gradle :app:assembleDebug :app:assembleRelease
```

The debug build installs as **Lastro Dev** (`app.lastro.wallet.dev`), separate from the real app (`app.lastro.wallet`). Sign every version with the same key: changing the signature forces an uninstall, and uninstalling deletes the keys stored on the device.

## Tests

```bash
cd core && cargo test
```

Tests against WAX (read-only, nothing is broadcast). They compare the bytes produced here with real transactions and check the decoder against the node:

```bash
cd core && cargo test --test live -- --ignored --nocapture
```

Multisig end to end on WAX Testnet (this one **broadcasts** on the testnet; see the header of `core/tests/msig_testnet.rs` for the accounts and keys it needs):

```bash
cd core && cargo test --test msig_testnet -- --ignored --nocapture
```

Checked by hand on a Galaxy A55 with the test app (Lastro Dev), WAX Testnet, 2026-12-11, only through the screens and the fingerprint: sign in to a site from an `esr://` link; sign and broadcast a site request (a token transfer); approve and execute a multisig proposal. The links come from `cargo test --test devlinks print_phone_links -- --ignored --nocapture`.

Translations (every key present in all 10 languages, with matching placeholders):

```bash
python3 tools/i18n.py check
```

## Identity

- Name: **Lastro**, Portuguese for the ballast that steadies a ship and the reserve that backs a currency.
- Mark: a ring with its lower half filled. It is also the app icon.
- Wordmark: "lastro" in custom single-stroke letters. The "o" is the mark and the arm of the "r" wraps around it.
- Colors: water (abyss, indigo, tide) for background and action, copper for value, and signals (green, yellow, red, violet) for state only. Each color has one fixed role, described in [design/colors.md](design/colors.md).

## Not there yet

- Multisig: discovering other people's proposals (needs an indexer), off-chain partial signatures, and authorities more than one level deep.
- Generic actions for any contract from its ABI (today: token transfer, NFT send and burn, and whatever a site requests).
- Text produced by the Rust core: security warnings and multisig notes come in Portuguese or English (English for the other eight languages); error messages are in Portuguese only.
- macOS in Arabic: the text is translated, but the window is not yet mirrored right to left (Android is).
- R1 / Secure Enclave keys and Ledger.
- CPU/NET staking, RAM purchase, permission editing.
- iOS version.

## License

[MIT](LICENSE).
