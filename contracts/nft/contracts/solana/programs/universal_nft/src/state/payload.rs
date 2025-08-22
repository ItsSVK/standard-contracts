use anchor_lang::prelude::*;

/// Cross-chain NFT payload structure (ABI-compatible with Solidity)
/// This struct must be compatible with the EVM UniversalNFTPayload for Gateway messaging
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq)]
pub struct UniversalNFTPayload {
    /// Chain where NFT was originally minted (fits from uint256 safely)
    pub origin_chain_id: u64,
    /// Solana mint pubkey or padded EVM address (32 bytes)
    pub origin_mint: [u8; 32],
    /// Unique token ID (deterministic across chains)
    pub token_id: u64,
    /// NFT metadata URI (fixed 200 bytes)
    pub uri: [u8; 200],
    /// Destination recipient (20 or 32 bytes depending on chain)
    pub recipient: Vec<u8>,
}

impl UniversalNFTPayload {
    /// Create payload for Solana-to-EVM transfer
    pub fn new_solana_to_evm(
        origin_chain_id: u64,
        origin_mint: [u8; 32],
        token_id: u64,
        uri: [u8; 200],
        evm_recipient: [u8; 20],
    ) -> Self {
        Self {
            origin_chain_id,
            origin_mint,
            token_id,
            uri,
            recipient: evm_recipient.to_vec(),
        }
    }

    /// Create payload for EVM-to-Solana transfer
    pub fn new_evm_to_solana(
        origin_chain_id: u64,
        origin_mint: [u8; 32],
        token_id: u64,
        uri: [u8; 200],
        solana_recipient: Pubkey,
    ) -> Self {
        Self {
            origin_chain_id,
            origin_mint,
            token_id,
            uri,
            recipient: solana_recipient.to_bytes().to_vec(),
        }
    }

    /// Extract Solana recipient pubkey (if recipient is 32 bytes)
    pub fn get_solana_recipient(&self) -> Result<Pubkey> {
        if self.recipient.len() != 32 {
            return Err(error!(ErrorCode::InvalidRecipientLength));
        }
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(&self.recipient);
        Ok(Pubkey::from(bytes))
    }

    /// Extract EVM recipient address (if recipient is 20 bytes)
    pub fn get_evm_recipient(&self) -> Result<[u8; 20]> {
        if self.recipient.len() != 20 {
            return Err(error!(ErrorCode::InvalidRecipientLength));
        }
        let mut bytes = [0u8; 20];
        bytes.copy_from_slice(&self.recipient);
        Ok(bytes)
    }
}

#[error_code]
pub enum ErrorCode {
    #[msg("Invalid recipient length")]
    InvalidRecipientLength,
}