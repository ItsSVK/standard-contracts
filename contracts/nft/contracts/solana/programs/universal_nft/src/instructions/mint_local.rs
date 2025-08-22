use anchor_lang::prelude::*;
use crate::state::config::Config;

#[derive(Accounts)]
pub struct MintLocal<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub payer: Signer<'info>,
    pub system_program: Program<'info, System>,
    // TODO: Add token + metadata accounts
}

pub fn handler(ctx: Context<MintLocal>, uri: String) -> Result<()> {
    let config = &mut ctx.accounts.config;
    config.counter += 1;

    // TODO: Create mint, token account, metadata (Metaplex CPI)
    msg!("Minted local NFT with URI {}", uri);

    Ok(())
}