use anchor_lang::prelude::*;

#[account]
pub struct NftOrigin {
    pub token_id: [u8; 32], // deterministic id
    pub origin_chain: u64,
    pub origin_mint: Pubkey,
}