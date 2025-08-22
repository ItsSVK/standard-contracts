use anchor_lang::prelude::*;

#[account]
pub struct Config {
    pub authority: Pubkey,
    pub collection_mint: Option<Pubkey>,  // Optional collection mint
    pub name: [u8; 32],        // Fixed 32 bytes for name
    pub symbol: [u8; 10],      // Fixed 10 bytes for symbol
    pub bump: u8,
    pub counter: u64,
    pub gateway_program: Pubkey,  // Gateway program for cross-chain calls
    pub chain_id: u64,           // This chain's ID (Solana devnet/mainnet)
}