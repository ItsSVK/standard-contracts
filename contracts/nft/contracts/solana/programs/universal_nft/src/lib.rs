use anchor_lang::prelude::*;

pub mod instructions;
pub mod state;

// Inline instruction contexts to avoid Anchor macro issues
#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(init, payer = payer, space = 8 + 256, seeds = [b"config"], bump)]
    pub config: Account<'info, state::Config>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct MintLocal<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, state::Config>,
    #[account(mut)]
    pub payer: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct BurnAndSend<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, state::Config>,
    #[account(mut)]
    pub payer: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct OnCall<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, state::Config>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct OnRevert<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

declare_id!("GTC22TGi2sabvNV7ZooPpHVdFL2iFLbGK9SwFaS8i8Rd");

#[program]
pub mod universal_nft {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>, name: String, symbol: String) -> Result<()> {
        let config = &mut ctx.accounts.config;
        config.authority = ctx.accounts.payer.key();
        config.name = name;
        config.symbol = symbol;
        config.bump = ctx.bumps.config;
        config.counter = 0;
        Ok(())
    }

    pub fn mint_local(ctx: Context<MintLocal>, uri: String) -> Result<()> {
        let config = &mut ctx.accounts.config;
        config.counter += 1;
        msg!("Minted local NFT with URI {}", uri);
        Ok(())
    }

    pub fn burn_and_send(ctx: Context<BurnAndSend>, dest_chain: u64, recipient: [u8; 32]) -> Result<()> {
        msg!("Burn NFT and send message to chain {} recipient {:?}", dest_chain, recipient);
        Ok(())
    }

    pub fn on_call(ctx: Context<OnCall>, data: Vec<u8>) -> Result<()> {
        msg!("on_call invoked with data len {}", data.len());
        Ok(())
    }

    pub fn on_revert(ctx: Context<OnRevert>, data: Vec<u8>) -> Result<()> {
        msg!("on_revert invoked with data len {}", data.len());
        Ok(())
    }
}


