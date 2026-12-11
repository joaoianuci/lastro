//! Montagem de transações a partir de ações tipadas.
//! O resumo mostrado à pessoa sai do mesmo valor que é serializado: não há assinatura às cegas.

use crate::error::{CoreError, Result};
use crate::ser::{account_name, Asset, Writer};
use sha2::{Digest, Sha256};

pub const MAX_MEMO_BYTES: usize = 256;

#[derive(Debug, Clone, uniffi::Enum)]
pub enum ActionRequest {
    /// `transfer` de um contrato de token (eosio.token e compatíveis).
    TokenTransfer { contract: String, from: String, to: String, quantity: String, memo: String },
    /// `atomicassets::transfer`: envia NFTs para outra conta ou contrato.
    NftTransfer { from: String, to: String, asset_ids: Vec<u64>, memo: String },
    /// `atomicassets::burnasset`: destrói um NFT. Não tem volta.
    NftBurn { owner: String, asset_id: u64 },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SummaryField {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ActionSummary {
    pub contract: String,
    pub action: String,
    pub authorization: String,
    pub fields: Vec<SummaryField>,
    pub irreversible: bool,
}

pub struct Action {
    pub account: String,
    pub name: String,
    pub data: Vec<u8>,
    pub summary: ActionSummary,
}

fn field(name: &str, value: impl Into<String>) -> SummaryField {
    SummaryField { name: name.into(), value: value.into() }
}

fn check_memo(memo: &str) -> Result<()> {
    if memo.len() > MAX_MEMO_BYTES {
        return Err(CoreError::InvalidTransaction("memo com mais de 256 bytes".into()));
    }
    Ok(())
}

impl ActionRequest {
    /// Conta que precisa autorizar a ação.
    pub fn signer(&self) -> &str {
        match self {
            ActionRequest::TokenTransfer { from, .. } => from,
            ActionRequest::NftTransfer { from, .. } => from,
            ActionRequest::NftBurn { owner, .. } => owner,
        }
    }

    pub fn build(&self, actor: &str, permission: &str) -> Result<Action> {
        if self.signer() != actor {
            return Err(CoreError::InvalidTransaction(format!(
                "a ação sai de {} mas quem assina é {}",
                self.signer(),
                actor
            )));
        }
        let authorization = format!("{actor}@{permission}");
        let mut w = Writer::new();
        match self {
            ActionRequest::TokenTransfer { contract, from, to, quantity, memo } => {
                account_name(contract)?;
                let asset = Asset::parse(quantity)?;
                if asset.amount <= 0 {
                    return Err(CoreError::InvalidAsset("a quantia precisa ser positiva".into()));
                }
                check_memo(memo)?;
                w.u64(account_name(from)?);
                w.u64(account_name(to)?);
                w.asset(&asset);
                w.string(memo);
                Ok(Action {
                    account: contract.clone(),
                    name: "transfer".into(),
                    data: w.buf,
                    summary: ActionSummary {
                        contract: contract.clone(),
                        action: "transfer".into(),
                        authorization,
                        fields: vec![
                            field("from", from),
                            field("to", to),
                            field("quantity", asset.to_string()),
                            field("memo", memo),
                        ],
                        irreversible: false,
                    },
                })
            }
            ActionRequest::NftTransfer { from, to, asset_ids, memo } => {
                if asset_ids.is_empty() {
                    return Err(CoreError::InvalidTransaction("nenhum NFT escolhido".into()));
                }
                check_memo(memo)?;
                w.u64(account_name(from)?);
                w.u64(account_name(to)?);
                w.varuint(asset_ids.len() as u32);
                for id in asset_ids {
                    w.u64(*id);
                }
                w.string(memo);
                let ids = asset_ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
                Ok(Action {
                    account: "atomicassets".into(),
                    name: "transfer".into(),
                    data: w.buf,
                    summary: ActionSummary {
                        contract: "atomicassets".into(),
                        action: "transfer".into(),
                        authorization,
                        fields: vec![
                            field("from", from),
                            field("to", to),
                            field("asset_ids", ids),
                            field("memo", memo),
                        ],
                        irreversible: false,
                    },
                })
            }
            ActionRequest::NftBurn { owner, asset_id } => {
                w.u64(account_name(owner)?);
                w.u64(*asset_id);
                Ok(Action {
                    account: "atomicassets".into(),
                    name: "burnasset".into(),
                    data: w.buf,
                    summary: ActionSummary {
                        contract: "atomicassets".into(),
                        action: "burnasset".into(),
                        authorization,
                        fields: vec![
                            field("asset_owner", owner),
                            field("asset_id", asset_id.to_string()),
                        ],
                        irreversible: true,
                    },
                })
            }
        }
    }
}

pub struct TxHeader {
    pub expiration: u32,
    pub ref_block_num: u16,
    pub ref_block_prefix: u32,
}

pub fn pack_transaction(
    header: &TxHeader,
    actions: &[Action],
    actor: &str,
    permission: &str,
) -> Result<Vec<u8>> {
    if actions.is_empty() {
        return Err(CoreError::InvalidTransaction("transação sem ações".into()));
    }
    let actor_n = account_name(actor)?;
    let perm_n = account_name(permission)?;
    let mut w = Writer::new();
    w.u32(header.expiration);
    w.u16(header.ref_block_num);
    w.u32(header.ref_block_prefix);
    w.varuint(0); // max_net_usage_words
    w.u8(0); // max_cpu_usage_ms
    w.varuint(0); // delay_sec
    w.varuint(0); // context_free_actions
    w.varuint(actions.len() as u32);
    for a in actions {
        w.name(&a.account)?;
        w.name(&a.name)?;
        w.varuint(1);
        w.u64(actor_n);
        w.u64(perm_n);
        w.bytes(&a.data);
    }
    w.varuint(0); // transaction_extensions
    Ok(w.buf)
}

/// Digest que a chave assina: sha256(chain_id ++ transação ++ 32 zeros).
pub fn signing_digest(chain_id: &[u8; 32], packed: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(chain_id);
    h.update(packed);
    h.update([0u8; 32]);
    h.finalize().into()
}

pub fn transaction_id(packed: &[u8]) -> String {
    hex::encode(Sha256::digest(packed))
}

pub fn parse_chain_id(s: &str) -> Result<[u8; 32]> {
    let v = hex::decode(s).map_err(|_| CoreError::Decode("chain id não é hexadecimal".into()))?;
    v.try_into().map_err(|_| CoreError::Decode("chain id com tamanho errado".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_transfer_bytes() {
        let a = ActionRequest::TokenTransfer {
            contract: "eosio.token".into(),
            from: "alice".into(),
            to: "bob".into(),
            quantity: "1.0000 EOS".into(),
            memo: "hi".into(),
        }
        .build("alice", "active")
        .unwrap();
        // Vetor clássico de eosio.token::transfer (alice -> bob, 1.0000 EOS, "hi").
        assert_eq!(
            hex::encode(&a.data),
            "0000000000855c340000000000000e3d102700000000000004454f53000000000268 69".replace(' ', "")
        );
    }

    #[test]
    fn refuses_wrong_signer_and_bad_input() {
        let t = ActionRequest::NftTransfer {
            from: "alice".into(),
            to: "bob".into(),
            asset_ids: vec![1],
            memo: String::new(),
        };
        assert!(t.build("mallory", "active").is_err());
        let empty = ActionRequest::NftTransfer {
            from: "alice".into(),
            to: "bob".into(),
            asset_ids: vec![],
            memo: String::new(),
        };
        assert!(empty.build("alice", "active").is_err());
        let zero = ActionRequest::TokenTransfer {
            contract: "eosio.token".into(),
            from: "alice".into(),
            to: "bob".into(),
            quantity: "0.0000 EOS".into(),
            memo: String::new(),
        };
        assert!(zero.build("alice", "active").is_err());
    }

    #[test]
    fn packs_header_and_action() {
        let a = ActionRequest::NftBurn { owner: "alice".into(), asset_id: 7 }
            .build("alice", "active")
            .unwrap();
        assert!(a.summary.irreversible);
        let packed = pack_transaction(
            &TxHeader { expiration: 0x01020304, ref_block_num: 0x0506, ref_block_prefix: 0x0708090a },
            &[a],
            "alice",
            "active",
        )
        .unwrap();
        assert_eq!(&packed[..10], &[4, 3, 2, 1, 6, 5, 0x0a, 9, 8, 7]);
        assert_eq!(&packed[10..15], &[0, 0, 0, 0, 1]);
        assert_eq!(*packed.last().unwrap(), 0);
        // 10 cabeçalho + 4 + 1 nº ações + 16 nomes + 1 + 16 auth + 1 + 16 dados + 1 extensões
        assert_eq!(packed.len(), 66);
    }
}
