use anchor_lang::prelude::*;

#[derive(Accounts)]
pub struct OnRevert<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

pub fn handler(_ctx: Context<OnRevert>, data: Vec<u8>) -> Result<()> {
    msg!("on_revert invoked with data len {}", data.len());
    Ok(())
}