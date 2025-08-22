use anchor_lang::prelude::*;
use crate::state::config::*;

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(
        init,
        payer = payer,
        space = 8 + 32 + 33 + 32 + 10 + 1 + 8 + 32 + 8, // Optimized space calculation
        seeds = [b"config"],
        bump
    )]
    pub config: Account<'info, Config>,
    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<Initialize>,
    name: String,
    symbol: String,
    gateway_program: Pubkey,
    chain_id: u64
) -> Result<()> {
    let config = &mut ctx.accounts.config;
    config.authority = ctx.accounts.payer.key();
    config.collection_mint = None; // Initialize as None, can be set later

    // Convert strings to fixed-size byte arrays
    let name_bytes = name.as_bytes();
    let symbol_bytes = symbol.as_bytes();

    // Copy with bounds checking
    config.name[..name_bytes.len().min(32)].copy_from_slice(&name_bytes[..name_bytes.len().min(32)]);
    // Fill remaining bytes with zeros
    config.name[name_bytes.len().min(32)..].fill(0);

    config.symbol[..symbol_bytes.len().min(10)].copy_from_slice(&symbol_bytes[..symbol_bytes.len().min(10)]);
    config.symbol[symbol_bytes.len().min(10)..].fill(0);

    config.bump = ctx.bumps.config;
    config.counter = 0;
    config.gateway_program = gateway_program;
    config.chain_id = chain_id;

    msg!(
        "Universal NFT program initialized - Name: {}, Symbol: {}, Chain ID: {}, Gateway: {}",
        name, symbol, config.chain_id, config.gateway_program
    );

    Ok(())
}