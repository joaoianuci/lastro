//! Núcleo da wallet Lastro. Tudo que toca chave privada, assinatura ou rede mora aqui;
//! a interface SwiftUI só chama as funções exportadas abaixo.

pub mod abi;
pub mod anchor;
pub mod atomic;
pub mod chain;
pub mod error;
pub mod esr;
pub mod http;
pub mod keys;
pub mod msig;
pub mod ser;
pub mod tx;
pub mod vault;

pub use anchor::{AnchorBackup, AnchorNetwork, AnchorWallet};
pub use atomic::{NftAsset, NftTransfer};
pub use chain::{AccountInfo, ChainInfo, KeyAccount, PermissionInfo, PreparedTx, ResourceUsage, SignedTx};
pub use error::CoreError;
pub use msig::{MsigApproval, MsigAuthStatus, MsigEntry, MsigInnerAction, MsigOp, MsigPlan, MsigPrepared, MsigProposal, MsigProposalRow};
pub use tx::{ActionRequest, ActionSummary, SummaryField};

use error::Result;
use zeroize::Zeroizing;

uniffi::setup_scaffolding!();

// ---------- chaves ----------

/// Gera uma chave nova, guarda no Keychain e devolve só a chave pública.
#[uniffi::export]
pub fn vault_generate_key() -> Result<String> {
    Ok(vault::save(&keys::PrivateKey::generate())?.to_legacy())
}

/// Importa uma chave privada (WIF ou PVT_K1), guarda no Keychain e devolve a chave pública.
#[uniffi::export]
pub fn vault_import_key(private_key: String) -> Result<String> {
    let secret = Zeroizing::new(private_key);
    let key = keys::PrivateKey::parse(&secret)?;
    Ok(vault::save(&key)?.to_legacy())
}

#[uniffi::export]
pub fn vault_has_key(public_key: String) -> bool {
    vault::contains(&public_key)
}

#[uniffi::export]
pub fn vault_delete_key(public_key: String) -> Result<()> {
    vault::delete(&public_key)
}

/// Normaliza uma chave pública para o formato antigo (EOS...), validando o checksum.
#[uniffi::export]
pub fn normalize_public_key(public_key: String) -> Result<String> {
    Ok(keys::PublicKey::parse(&public_key)?.to_legacy())
}

static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Idioma das mensagens de segurança que o núcleo devolve à interface.
/// Português quando a etiqueta começa com "pt"; inglês para qualquer outro idioma.
#[uniffi::export]
pub fn set_language(tag: String) {
    let english = !tag.to_lowercase().starts_with("pt");
    ENGLISH.store(english, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn english() -> bool {
    ENGLISH.load(std::sync::atomic::Ordering::Relaxed)
}

#[uniffi::export]
pub fn is_valid_account_name(name: String) -> bool {
    ser::account_name(&name).is_ok()
}

// ---------- rede ----------

#[uniffi::export]
pub fn chain_info(endpoint: String) -> Result<ChainInfo> {
    chain::get_info(&endpoint)
}

#[uniffi::export]
pub fn account_info(endpoint: String, name: String) -> Result<AccountInfo> {
    chain::get_account(&endpoint, &name)
}

#[uniffi::export]
pub fn token_balances(endpoint: String, contract: String, account: String) -> Result<Vec<String>> {
    chain::get_balances(&endpoint, &contract, &account)
}

#[uniffi::export]
pub fn accounts_for_key(endpoint: String, public_key: String) -> Result<Vec<KeyAccount>> {
    chain::accounts_for_key(&endpoint, &public_key)
}

// ---------- transações: preparar, assinar e transmitir são três passos ----------

#[uniffi::export]
pub fn prepare_transaction(
    endpoint: String,
    chain_id: String,
    actor: String,
    permission: String,
    actions: Vec<ActionRequest>,
    expire_seconds: u32,
) -> Result<PreparedTx> {
    chain::prepare(&endpoint, &chain_id, &actor, &permission, &actions, expire_seconds)
}

/// Assina com a chave do Keychain. O digest é recalculado aqui a partir dos bytes.
#[uniffi::export]
pub fn sign_transaction(prepared: PreparedTx, public_key: String) -> Result<SignedTx> {
    let key = vault::load(&public_key)?;
    sign_with(&prepared, &key)
}

pub fn sign_with(prepared: &PreparedTx, key: &keys::PrivateKey) -> Result<SignedTx> {
    let chain_id = tx::parse_chain_id(&prepared.chain_id)?;
    let packed = hex::decode(&prepared.packed_hex)
        .map_err(|_| CoreError::InvalidTransaction("transação não é hexadecimal".into()))?;
    let digest = tx::signing_digest(&chain_id, &packed);
    let sig = key.sign_digest(&digest)?;
    Ok(SignedTx {
        chain_id: prepared.chain_id.clone(),
        packed_hex: prepared.packed_hex.clone(),
        tx_id: tx::transaction_id(&packed),
        signatures: vec![keys::signature_to_string(&sig)],
    })
}

#[uniffi::export]
pub fn broadcast_transaction(endpoint: String, signed_tx: SignedTx) -> Result<String> {
    chain::broadcast(&endpoint, &signed_tx)
}

// ---------- NFTs ----------

#[uniffi::export]
pub fn nft_assets(
    api: String,
    owner: String,
    collection: Option<String>,
    search: Option<String>,
    page: u32,
    limit: u32,
) -> Result<Vec<NftAsset>> {
    atomic::assets(&api, &owner, collection, search, page, limit)
}

#[uniffi::export]
pub fn nft_transfers(
    api: String,
    account: Option<String>,
    asset_id: Option<String>,
    page: u32,
    limit: u32,
) -> Result<Vec<NftTransfer>> {
    atomic::transfers(&api, account, asset_id, page, limit)
}

#[uniffi::export]
pub fn nft_image_url(image: String, ipfs_gateway: String) -> Option<String> {
    atomic::image_url(&image, &ipfs_gateway)
}

// ---------- importação da Anchor ----------

/// Lê um backup JSON da Anchor e lista contas e redes. Não precisa de senha.
#[uniffi::export]
pub fn anchor_backup_inspect(json: String) -> Result<AnchorBackup> {
    anchor::inspect(&json)
}

/// Decifra as chaves do backup com a senha da Anchor e guarda no Keychain.
/// Devolve só as chaves públicas importadas. `public_keys` limita quais chaves entram.
#[uniffi::export]
pub fn anchor_backup_import_keys(
    json: String,
    password: String,
    public_keys: Vec<String>,
) -> Result<Vec<String>> {
    let password = Zeroizing::new(password);
    let wanted: Vec<String> = public_keys
        .iter()
        .filter_map(|k| keys::PublicKey::parse(k).ok())
        .map(|k| k.to_legacy())
        .collect();
    // Só entram no Keychain as chaves das contas que a pessoa escolheu.
    anchor::decrypt_keys(&json, &password)?
        .iter()
        .filter(|k| wanted.contains(&k.public().to_legacy()))
        .map(|k| Ok(vault::save(k)?.to_legacy()))
        .collect()
}

// ---------- pedidos de assinatura vindos de sites (links esr://) ----------

/// Lê um link de assinatura sem acessar a rede: que tipo de pedido é e para quais redes.
#[uniffi::export]
pub fn esr_inspect(uri: String) -> Result<esr::EsrInfo> {
    esr::inspect(&uri)
}

/// Monta a transação final do pedido para a conta escolhida e a revisão a mostrar.
#[uniffi::export]
pub fn esr_resolve(
    uri: String,
    endpoint: String,
    chain_id: String,
    actor: String,
    permission: String,
) -> Result<esr::EsrResolved> {
    esr::resolve(&uri, &endpoint, &chain_id, &actor, &permission)
}

/// Entrega a assinatura ao site (depois de transmitir, se o pedido mandar transmitir).
#[uniffi::export]
pub fn esr_complete(uri: String, signed_tx: SignedTx, actor: String, permission: String) -> Result<esr::EsrOutcome> {
    esr::complete(&uri, &signed_tx, &actor, &permission)
}

/// Avisa o site de que o pedido foi recusado.
#[uniffi::export]
pub fn esr_reject(uri: String) {
    esr::reject(&uri)
}

// ---------- multisig (eosio.msig) ----------

/// Propostas abertas de um proponente (escopo das tabelas do eosio.msig).
#[uniffi::export]
pub fn msig_proposals(endpoint: String, proposer: String) -> Result<Vec<MsigProposalRow>> {
    msig::list(&endpoint, &proposer)
}

/// Uma proposta: transação interna decodificada, aprovações e prévia do limiar.
#[uniffi::export]
pub fn msig_proposal(endpoint: String, chain_id: String, proposer: String, proposal_name: String) -> Result<MsigProposal> {
    msig::proposal(&endpoint, &chain_id, &proposer, &proposal_name)
}

/// Quem precisaria aprovar uma proposta que age como `actor@permission`.
#[uniffi::export]
pub fn msig_plan(endpoint: String, actor: String, permission: String) -> Result<MsigPlan> {
    msig::plan_for(&endpoint, &actor, &permission)
}

/// Monta approve/unapprove/exec/cancel assinado por `actor@permission`, relendo a proposta.
#[uniffi::export]
pub fn msig_prepare(endpoint: String, chain_id: String, actor: String, permission: String, op: MsigOp) -> Result<MsigPrepared> {
    msig::prepare(&endpoint, &chain_id, &actor, &permission, &op)
}

/// Monta um `propose` com a transação interna e as aprovações pedidas tiradas da autoridade-alvo.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn msig_prepare_propose(
    endpoint: String,
    chain_id: String,
    proposer: String,
    proposer_permission: String,
    target_actor: String,
    target_permission: String,
    actions: Vec<MsigInnerAction>,
    proposal_name: String,
    expire_seconds: u32,
) -> Result<MsigPrepared> {
    msig::prepare_propose(
        &endpoint, &chain_id, &proposer, &proposer_permission, &target_actor, &target_permission,
        &actions, &proposal_name, expire_seconds,
    )
}

#[uniffi::export]
pub fn msig_random_proposal_name() -> String {
    msig::random_name()
}

// ---------- Android: chaves embrulhadas pelo Keystore do aparelho ----------
//
// O Keystore do Android não tem a curva secp256k1, então lá a chave privada não pode morar no
// hardware como no Keychain do Mac. Ela fica cifrada por uma chave RSA do hardware (liberada só
// com a digital) e passa por este núcleo apenas durante a importação e a assinatura.
// Estas funções só existem na biblioteca compilada para Android.

/// Chave privada crua (32 bytes) com a chave pública correspondente.
#[cfg(target_os = "android")]
#[derive(uniffi::Record)]
pub struct RawKey {
    pub public_key: String,
    pub private_key: Vec<u8>,
}

#[cfg(target_os = "android")]
fn raw(key: &keys::PrivateKey) -> RawKey {
    RawKey { public_key: key.public().to_legacy(), private_key: key.to_bytes().to_vec() }
}

#[cfg(target_os = "android")]
#[uniffi::export]
pub fn key_generate() -> RawKey {
    raw(&keys::PrivateKey::generate())
}

#[cfg(target_os = "android")]
#[uniffi::export]
pub fn key_from_text(private_key: String) -> Result<RawKey> {
    let secret = Zeroizing::new(private_key);
    Ok(raw(&keys::PrivateKey::parse(&secret)?))
}

/// Decifra o backup da Anchor e devolve só as chaves das contas escolhidas.
#[cfg(target_os = "android")]
#[uniffi::export]
pub fn anchor_backup_keys(json: String, password: String, public_keys: Vec<String>) -> Result<Vec<RawKey>> {
    let password = Zeroizing::new(password);
    let wanted: Vec<String> = public_keys
        .iter()
        .filter_map(|k| keys::PublicKey::parse(k).ok())
        .map(|k| k.to_legacy())
        .collect();
    Ok(anchor::decrypt_keys(&json, &password)?
        .iter()
        .filter(|k| wanted.contains(&k.public().to_legacy()))
        .map(raw)
        .collect())
}

/// Assina com uma chave recém-desembrulhada. Confere que ela é a chave pública esperada.
#[cfg(target_os = "android")]
#[uniffi::export]
pub fn sign_transaction_with_key(prepared: PreparedTx, private_key: Vec<u8>, public_key: String) -> Result<SignedTx> {
    let bytes = Zeroizing::new(private_key);
    let key = keys::PrivateKey::from_bytes(&bytes)?;
    if key.public() != keys::PublicKey::parse(&public_key)? {
        return Err(CoreError::Keychain("a chave guardada não corresponde à chave pública".into()));
    }
    sign_with(&prepared, &key)
}
