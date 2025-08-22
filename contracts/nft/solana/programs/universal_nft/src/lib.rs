use anchor_lang::prelude::*;

declare_id!("GTC22TGi2sabvNV7ZooPpHVdFL2iFLbGK9SwFaS8i8Rd");

#[program]
pub mod universal_nft {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        msg!("Greetings from: {:?}", ctx.program_id);
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Initialize {}
