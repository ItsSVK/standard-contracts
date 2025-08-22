use anchor_lang::prelude::*;
use crate::state::config::*;

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(init, payer = payer, space = 8 + 256, seeds = [b"config"], bump)]
    pub config: Account<'info, Config>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<Initialize>, name: String, symbol: String) -> Result<()> {
    let config = &mut ctx.accounts.config;
    config.authority = ctx.accounts.payer.key();
    config.name = name;
    config.symbol = symbol;
    config.bump = ctx.bumps.config;
    config.counter = 0;
    Ok(())
}