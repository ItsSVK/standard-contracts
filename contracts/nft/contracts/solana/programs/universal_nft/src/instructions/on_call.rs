use anchor_lang::prelude::*;
use crate::state::config::Config;

#[derive(Accounts)]
pub struct OnCall<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    /// CHECK: Sysvar for instruction validation
    pub instruction_sysvar: UncheckedAccount<'info>,
}

pub fn handler(ctx: Context<OnCall>, data: Vec<u8>) -> Result<()> {
    // TODO: Validate caller == gateway
    // TODO: Decode message struct
    // TODO: Mint NFT with metadata
    msg!("on_call invoked with data len {}", data.len());
    Ok(())
}