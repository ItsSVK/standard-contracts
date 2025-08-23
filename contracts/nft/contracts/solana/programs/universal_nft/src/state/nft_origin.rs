use anchor_lang::prelude::*;

/// PDA to track NFT origins for cross-chain transfers
/// Seeds: ["nft_origin", token_id.to_le_bytes()]
#[account]
pub struct NftOrigin {
    /// Deterministic token ID (unique across all chains)
    pub token_id: u64,
    /// Canonical origin token ID (bytes32, matches EVM)
    pub origin_token_id: [u8; 32],
    /// Original mint pubkey (32 bytes: Solana pubkey or padded EVM address)
    pub origin_mint: [u8; 32],
    /// Current mint on this chain (Solana)
    pub current_mint: Pubkey,
    /// Original metadata URI (dynamic string)
    pub uri: String,
    /// Bump seed for PDA
    pub bump: u8,
}