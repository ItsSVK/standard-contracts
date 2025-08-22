use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{burn, Burn, Mint, Token, TokenAccount},
};
use anchor_lang::solana_program::program::invoke;

use crate::state::{Config, NftOrigin, UniversalNFTPayload};

#[derive(Accounts)]
pub struct BurnAndSend<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    
    #[account(mut)]
    pub owner: Signer<'info>,
    
    // NFT to burn
    #[account(mut)]
    pub mint: Account<'info, Mint>,
    
    // Owner's token account (must contain 1 token)
    #[account(
        mut,
        associated_token::mint = mint,
        associated_token::authority = owner,
        constraint = token_account.amount == 1 @ ErrorCode::InvalidTokenAmount
    )]
    pub token_account: Account<'info, TokenAccount>,
    
    // NFT origin tracking PDA to find token_id
    #[account(
        mut,
        constraint = nft_origin.current_mint == mint.key() @ ErrorCode::MintMismatch
    )]
    pub nft_origin: Account<'info, NftOrigin>,
    
    /// CHECK: Gateway program for cross-chain calls
    #[account(constraint = gateway_program.key() == config.gateway_program @ ErrorCode::InvalidGateway)]
    pub gateway_program: UncheckedAccount<'info>,
    
    // Programs
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<BurnAndSend>, dest_chain_id: u64, recipient: Vec<u8>) -> Result<()> {
    let _config = &ctx.accounts.config;
    let nft_origin = &ctx.accounts.nft_origin;
    
    // Burn the NFT
    burn(
        CpiContext::new(
            ctx.accounts.token_program.to_account_info(),
            Burn {
                mint: ctx.accounts.mint.to_account_info(),
                from: ctx.accounts.token_account.to_account_info(),
                authority: ctx.accounts.owner.to_account_info(),
            },
        ),
        1,
    )?;

    // Create cross-chain payload
    let payload = UniversalNFTPayload {
        origin_chain_id: nft_origin.origin_chain_id,
        origin_mint: nft_origin.origin_mint,
        token_id: nft_origin.token_id,
        uri: nft_origin.uri,
        recipient,
    };

    // Serialize payload for Gateway call
    let mut payload_data = Vec::new();
    payload.serialize(&mut payload_data).map_err(|_| ErrorCode::SerializationError)?;

    // Prepare Gateway instruction data
    // Note: This is a placeholder for the actual Gateway instruction format
    // In practice, you'd need to match the Gateway program's instruction format
    let gateway_instruction_data = prepare_gateway_call_data(dest_chain_id, payload_data)?;

    // CPI to Gateway program
    let gateway_accounts = vec![
        ctx.accounts.gateway_program.to_account_info(),
        ctx.accounts.owner.to_account_info(),
        ctx.accounts.system_program.to_account_info(),
    ];

    let gateway_instruction = anchor_lang::solana_program::instruction::Instruction {
        program_id: ctx.accounts.gateway_program.key(),
        accounts: gateway_accounts.iter()
            .map(|acc| anchor_lang::solana_program::instruction::AccountMeta {
                pubkey: acc.key(),
                is_signer: acc.is_signer,
                is_writable: acc.is_writable,
            })
            .collect(),
        data: gateway_instruction_data,
    };

    invoke(&gateway_instruction, &gateway_accounts)?;

    msg!(
        "Burned NFT and sent to chain {} - Token ID: {}, Mint: {}", 
        dest_chain_id, nft_origin.token_id, ctx.accounts.mint.key()
    );

    Ok(())
}

// Helper function to prepare Gateway call data
// This would need to match the actual Gateway program's instruction format
fn prepare_gateway_call_data(dest_chain_id: u64, payload: Vec<u8>) -> Result<Vec<u8>> {
    // Placeholder implementation - would need actual Gateway instruction encoding
    let mut instruction_data = Vec::new();
    
    // Gateway instruction discriminator (placeholder)
    instruction_data.extend_from_slice(&[0, 1, 2, 3, 4, 5, 6, 7]); // 8 bytes discriminator
    
    // Destination chain ID
    instruction_data.extend_from_slice(&dest_chain_id.to_le_bytes());
    
    // Payload length + payload
    instruction_data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    instruction_data.extend_from_slice(&payload);
    
    Ok(instruction_data)
}

#[error_code]
pub enum ErrorCode {
    #[msg("Invalid token amount - must own exactly 1 NFT")]
    InvalidTokenAmount,
    #[msg("Mint mismatch")]
    MintMismatch,
    #[msg("Invalid gateway program")]
    InvalidGateway,
    #[msg("Serialization error")]
    SerializationError,
}