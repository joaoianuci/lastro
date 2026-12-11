# Multisig in Lastro

How Lastro handles `eosio.msig` proposals, the rules it follows and what it leaves out.

| macOS | Android |
|---|---|
| ![Proposal on macOS](../docs/img/mac/7-multisig-proposal.png) | <img src="../docs/img/android/11-multisig-approvals.png" width="260" alt="Approvals on Android"> |

## The situation

An account such as `vault.game` can have its `active` permission controlled by other accounts, for
example "2 of 3 among `ana@active`, `bia@active` and `caio@active`". None of the three signs alone. On
chain, the standard way out is `eosio.msig`:

1. someone **proposes** a transaction (say, sending 100 WAX from `vault.game`);
2. the requested accounts **approve**, each with its own signature;
3. once the threshold is reached, any account **executes** it.

What matters to an approver is the **inner transaction** (the 100 WAX transfer), not the `approve`
action. That is why the review screen always shows the inner transaction decoded action by action.

## Flows

| Flow | Who signs | Action | Before signing, Lastro checks |
|---|---|---|---|
| Propose | a wallet account that signs alone (picked; by default one other than the current account) | `propose` | the proposer signs alone with one key, inner actions decoded, threshold reachable, name free, expiration |
| Approve | the requested permission held in the wallet | `approve` with `proposal_hash` | the permission is on the requested list; the hash of the bytes shown is the hash approved |
| Withdraw approval | the same permission | `unapprove` | the permission approved before |
| Execute | any wallet account | `exec` | hash read again equals the one reviewed; not expired. If the preview says approvals are missing, it only warns: the chain decides |
| Cancel | the proposer (or anyone after expiration) | `cancel` | the rule on who may cancel |

All of them take the same path as the rest of the app: review → Touch ID / fingerprint → sign →
broadcast. Signing and broadcasting stay separate.

## What is read, and from where

Everything through `get_table_rows` on `eosio.msig`, `json: true`. The scope is sent as the **decimal
number of the name** (names made only of digits, such as `112112112112`, are read by the node as a
number and would come back empty).

| Table | Scope | Use |
|---|---|---|
| `proposal` | proposer | name, `packed_transaction` (bytes of the inner transaction), `earliest_exec_time` |
| `approvals2` | proposer | requested and given approvals, with the time of each |
| `approvals` (legacy) | proposer | only when `approvals2` has no row (old proposals) |
| `invals` | `eosio.msig` | `invalidate`: approvals given up to the invalidation time stop counting |

Also: `get_account` (authorities with weights, for the threshold), `get_abi` for each contract in the
inner actions, and `get_info` (right chain, chain time and TAPoS).

### Discovery

There is no global index of "proposals where I am an approver". Without a history API or an indexer:

- **can list**: proposals where a wallet account is the **proposer** (scope = that account), and every
  proposal of any proposer the person types in;
- **can open**: one proposal by "proposer + name" (which usually arrives in a message);
- **cannot**: find on its own other people's proposals that request your approval. Scanning every scope
  with `get_table_by_scope` is possible, but WAX has thousands of proposers (mostly junk), so it is not
  done. An indexer (Hyperion `get_actions` filtering `eosio.msig::propose`) would solve this; it is a
  next step.

## Building a proposal

- The inner transaction is built by the same code as ordinary transactions (token transfer, NFT send
  and burn) or as a raw action (contract, action, hex data). Every raw action must decode completely
  with the contract's ABI, otherwise it is refused.
- Authorization of the inner actions: `target-account@target-permission`.
- Inner header: `expiration` = chain time + chosen validity (default **7 days**, from 1 hour to 30
  days); TAPoS from the last irreversible block, like `cleos multisig propose`; `delay_sec = 0`; no
  context-free actions and no extensions. In the two source versions read (AntelopeIO reference and
  the WAX repository), the contract does not check the inner transaction's TAPoS and checks
  `expiration >= now` on `propose` and on `exec`. **Which code runs on WAX is not confirmed**: the
  published ABI has `earliest_exec_time`, which the WAX repository source does not use, so the
  deployed contract is a different one (probably close to the reference). So Lastro does not claim
  whether `exec` sends the actions inline or as a deferred transaction.
- The outer transaction (the one carrying `propose`) is an ordinary transaction: TAPoS and a 2-minute
  expiration.
- Proposal name: chosen by the person, validated as a `name`; the default is generated (`lastro` + 6
  random characters). The contract refuses a repeated name.
- **Requested approvals**, from the authority of the target permission:
  - each account in the authority goes on the list with the permission given;
  - if that permission has no key at all (accounts only), Lastro goes down **one level** and asks its
    accounts;
  - it does not go deeper: Lastro warns and the proposal uses level 1;
  - `eosio.code` never goes in (it is a contract permission and does not approve);
  - **keys** and **waits** of the target authority do not count: in `eosio.msig` only accounts approve
    and the proposal has no delay. If accounts alone cannot reach the threshold, Lastro does not let
    you propose (the way out would be exchanging partial signatures off chain, out of scope).

## Threshold evaluation

For each authorization of the inner actions, Lastro reads the authority and adds up the weights of the
accounts that approved:

- an `account@perm` entry counts if `account@perm` approved, or one of its parent permissions (`owner`
  satisfies `active`), or if its own authority is satisfied by the approvals (one level of recursion);
- approvals invalidated by `invalidate` do not count;
- keys, waits and `eosio.code` appear on the list but weigh zero.

It is a preview: the chain decides at `exec`. If the preview says something is missing and the chain
accepts it (for example, an authority three levels deep), `exec` still works.

## Threats and answers

| Threat | Answer |
|---|---|
| Proposer hides a dangerous action in the inner transaction | Every inner action is decoded with the contract's ABI; if one does not decode, the proposal can be neither approved nor executed. `updateauth`, `deleteauth`, `linkauth`, `unlinkauth`, `setcode` and `setabi` get the usual warning. Actions on `eosio.msig` or `eosio.wrap` inside the proposal get their own warning (they act on something not on screen). Context-free actions or extensions: refused. Non-zero `delay_sec`: warning. |
| Proposal swapped after partial approvals (cancel and propose again under the same name) | `approve` carries `proposal_hash` = sha256 of the inner transaction bytes. Lastro reads the proposal again while preparing, checks that the hash is the one on the screen the person saw and shows the hash in the review; the chain refuses if it changed before block inclusion. Cancelling erases the old approvals. |
| Approving an action that spends from the approver's own account | Specific warning: approving is the same as signing that action yourself. |
| Screens showing a hash that is not the hash of the bytes | The app (Swift and Kotlin) recomputes sha256 of the inner bytes shown and checks that it is the hash opened and that it is inside the bytes to sign (the 32 bytes of `approve`, or the whole transaction inside `propose`). Without that, the Sign button stays off. |
| `exec` has no hash | Lastro reads the proposal again right before building `exec` and refuses if the hash changed. A small window remains between building and broadcasting; documented here. |
| Expiration | The proposal shows the inner expiration apart from the outer transaction's. Expired: cannot be approved or executed; any account can cancel. |
| Approver whose permission changed | Approval is by `account@permission`, not by key: it keeps counting. The evaluation uses each account's current authority. `invalidate` is honored. |
| Contract ABI changes before `exec` (`setcode`/`setabi`) | The protocol has no defense. The review uses today's ABI; the detail screen says so. |
| Lying node | The chain is checked by `chain_id` before building; the hash is recomputed in the core from the bytes. A malicious node can hide proposals, not forge another approver's signature. |

## Decisions taken (with the safest default)

- **Proposing is not the default** for accounts with a threshold above 1. Normal sending stays the
  same; the send sheet gained a "Propose instead of sending" button (Mac) / "Propose" (Android) that
  opens the proposal form with the same actions. The Multisig tab warns when the current account's
  permission cannot sign alone (comparing the threshold with the weight of the heaviest key, not the
  sum of the keys).
- A review sheet of its own (`MsigSheet` on the Mac, `MsigReviewSheet` on Android) in a new file, which
  reuses `ActionListView`/`ActionList`, `signTransaction` and `broadcastTransaction` instead of changing
  `TransactionSheet`.
- Proposal validity between 1 hour and 30 days, 7 days by default.
- Screens follow the interface language (10 languages). Warnings and threshold notes produced by the
  Rust core come in Portuguese for Portuguese and in English for every other language; the core's
  error messages are still in Portuguese only.

## Out of scope

- Exchanging a partially signed transaction off chain (a file for someone else to sign).
- Discovering other people's proposals without an indexer.
- Authority recursion beyond one level; waits; delay (`delay_sec`) in the proposals created.
- `invalidate` (the action). Raw actions as JSON (hex only for now).

## Proof on WAX Testnet (2026-12-11)

`core/tests/msig_testnet.rs` (ignored; broadcasts on the testnet). Accounts `lastromsig1a` (from the
faucet, keys replaced by keys generated into the development Keychain), `lastromsig1b` and
`lastromsig1v`, with `lastromsig1v@active` = 2 of (`lastromsig1a@active`, `lastromsig1b@active`).
Result:

- the plan requested exactly A and B; `propose` accepted, and the hash read back from the chain is the
  one reviewed;
- `approve` by A and by B with `proposal_hash`; the preview moved to 2 of 2;
- `approve` built by hand with a wrong hash: refused by the chain (`hash mismatch`);
- `exec` by B: V's balance went from 10 to 9 WAX and the proposal left the table;
- a new proposal and `cancel` by the proposer: removed.

A second ignored test (`open_proposal_for_screenshots`) leaves a proposal open at 1 of 2; the
screenshots above show it on both apps, in English.

### Through the Android buttons, with a fingerprint (2026-12-11)

A key generated inside the test app (Lastro Dev) on a Galaxy A55 was added to `lastromsig1b@active`
(`add_phone_key_to_b`), next to the Mac key. Then, on the phone, only through the screens:

- opened `lastromsig1a/lastrov4aivt` by proposer and name; the review showed the inner transfer and
  "the approved hash is the hash of these bytes";
- **Approve** → Sign → fingerprint → Broadcast: the chain recorded `lastromsig1b` as approved (2 of 2);
- **Execute** → Sign → fingerprint → Broadcast: `lastromsig1v` went from 9 to 8 WAX and the proposal
  left the table.

Seen along the way: the transaction is built when the review opens and is valid for 2 minutes. A first
attempt waited longer than that between opening the review and tapping Broadcast, and the chain refused
it as `expired transaction`; closing the sheet and approving again worked. Rebuilding the transaction
when it has expired is a possible improvement.

Not exercised yet: Touch ID on the Mac for multisig operations.
