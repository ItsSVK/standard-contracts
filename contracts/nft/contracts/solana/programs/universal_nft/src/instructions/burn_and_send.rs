use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{burn, Burn, Mint, Token, TokenAccount},
};

use gateway::cpi::call as gateway_call_cpi;
use gateway::program::Gateway;
use gateway::RevertOptions;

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
    pub gateway_program: Program<'info, Gateway>,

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
        recipient: recipient.clone(),
    };

    // Serialize payload for Gateway call
    let mut payload_data = Vec::new();
    payload.serialize(&mut payload_data).map_err(|_| ErrorCode::SerializationError)?;

    // Convert recipient to 20-byte Ethereum address format
    // Note: For Base Sepolia, this should be the deployed UniversalNFTReceiver contract address
    // Example: 0x1234567890123456789012345678901234567890
    // TODO: Replace with actual deployed contract address from deployment scripts
    let mut receiver = [0u8; 20];
    if recipient.len() >= 20 {
        receiver.copy_from_slice(&recipient[0..20]);
    } else {
        // If recipient is shorter than 20 bytes, pad with zeros
        receiver[0..recipient.len()].copy_from_slice(&recipient);
    }

    msg!("Sending to receiver address: {:?}", receiver);

    // Set up revert options
    // For this example, we'll use the owner as the revert address and a simple abort address
    let revert_options = Some(RevertOptions {
        revert_address: ctx.accounts.owner.key(),
        abort_address: [0u8; 20], // Zero address as abort address
        call_on_revert: true,
        revert_message: payload_data.clone(), // Include original payload in revert message
        on_revert_gas_limit: 200000, // Gas limit for revert operations
    });

    // Create CPI context for gateway call
    // The call instruction only requires a signer, no gateway PDA needed
    let cpi_ctx = CpiContext::new(
        ctx.accounts.gateway_program.to_account_info(),
        gateway::cpi::accounts::Call {
            signer: ctx.accounts.owner.to_account_info(),
        },
    );

    // Call the gateway's call function
    gateway_call_cpi(
        cpi_ctx,
        receiver,
        payload_data,
        revert_options,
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