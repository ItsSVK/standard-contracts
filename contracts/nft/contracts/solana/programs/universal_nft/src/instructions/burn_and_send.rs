use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{burn, Burn, Mint, Token, TokenAccount},
};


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
    
    /// CHECK: Gateway program for cross-chain calls - validated by constraint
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
        origin_token_id: nft_origin.origin_token_id,
        origin_mint: nft_origin.origin_mint,
        token_id: nft_origin.token_id,
        uri: nft_origin.uri.clone(), // URI is now a String
        recipient,
    };

    // Serialize payload for Gateway call
    let mut payload_data = Vec::new();
    payload.serialize(&mut payload_data).map_err(|_| ErrorCode::SerializationError)?;

    // Direct instruction call to Gateway program
    // Convert dest_chain_id to Ethereum address format (20 bytes) for receiver
    let mut receiver = [0u8; 20];
    // For cross-chain calls, we use the destination chain's gateway address
    // This should be configured in the program's configuration
    // For now, we'll use a placeholder that should be replaced with actual logic
    receiver[0..8].copy_from_slice(&dest_chain_id.to_le_bytes());

    // Create instruction data for gateway call
    // The gateway call instruction has the following format:
    // - discriminator (8 bytes)
    // - receiver (20 bytes)
    // - message (variable length)
    // - revert_options (optional)
    let mut instruction_data = Vec::new();

    // Gateway call instruction discriminator - this would need to match the actual gateway program
    // For now, using a placeholder discriminator
    instruction_data.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]); // 8-byte discriminator

    // Receiver (20 bytes)
    instruction_data.extend_from_slice(&receiver);

    // Message length + message
    instruction_data.extend_from_slice(&(payload_data.len() as u32).to_le_bytes());
    instruction_data.extend_from_slice(&payload_data);

    // No revert options for now
    instruction_data.extend_from_slice(&0u32.to_le_bytes()); // 0 indicates no revert options

    // Create the instruction
    let gateway_instruction = anchor_lang::solana_program::instruction::Instruction {
        program_id: ctx.accounts.gateway_program.key(),
        accounts: vec![
            anchor_lang::solana_program::instruction::AccountMeta {
                pubkey: ctx.accounts.owner.key(),
                is_signer: true,
                is_writable: true,
            },
        ],
        data: instruction_data,
    };

    // Invoke the gateway instruction
    anchor_lang::solana_program::program::invoke(
        &gateway_instruction,
        &[ctx.accounts.owner.to_account_info()],
    )?;

    msg!(
        "Burned NFT and sent to chain {} - Token ID: {}, Mint: {}", 
        dest_chain_id, nft_origin.token_id, ctx.accounts.mint.key()
    );

    Ok(())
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