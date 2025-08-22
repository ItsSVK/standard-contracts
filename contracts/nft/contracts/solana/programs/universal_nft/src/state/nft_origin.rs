use anchor_lang::prelude::*;

/// PDA to track NFT origins for cross-chain transfers
/// Seeds: ["nft_origin", token_id.to_le_bytes()]
#[account]
pub struct NftOrigin {
    /// Deterministic token ID (unique across all chains)
    pub token_id: u64,
    /// Chain where this NFT was originally minted
    pub origin_chain_id: u64,
    /// Original mint pubkey (32 bytes: Solana pubkey or padded EVM address)
    pub origin_mint: [u8; 32],
    /// Current mint on this chain (Solana)
    pub current_mint: Pubkey,
    /// Original metadata URI (fixed 200 bytes)
    pub uri: [u8; 200],
    /// Bump seed for PDA
    pub bump: u8,
}