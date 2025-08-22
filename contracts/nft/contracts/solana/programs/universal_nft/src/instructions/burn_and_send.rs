use anchor_lang::prelude::*;
use crate::state::config::Config;

#[derive(Accounts)]
pub struct BurnAndSend<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub payer: Signer<'info>,
    /// CHECK: Gateway program account
    pub gateway_program: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
    // TODO: Add mint/token accounts
}

pub fn handler(ctx: Context<BurnAndSend>, dest_chain: u64, recipient: [u8; 32]) -> Result<()> {
    let config = &mut ctx.accounts.config;

    // TODO: Burn NFT, derive tokenId, build message struct
    msg!("Burn NFT and send message to chain {} recipient {:?}", dest_chain, recipient);

    // TODO: CPI to Gateway with payload

    Ok(())
}