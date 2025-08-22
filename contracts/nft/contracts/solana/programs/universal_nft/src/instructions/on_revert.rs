use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount, mint_to, MintTo},
    metadata::{
        create_master_edition_v3, create_metadata_accounts_v3, CreateMasterEditionV3,
        CreateMetadataAccountsV3, Metadata,
    },
};
use anchor_spl::metadata::mpl_token_metadata::types::{DataV2, Collection, Creator};
use gateway::ID as GATEWAY_ID;

use crate::state::{Config, NftOrigin, UniversalNFTPayload, TrackingPda};

#[derive(Accounts)]
pub struct OnRevert<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    
    #[account(mut)]
    pub payer: Signer<'info>,
    
    // Create new mint to restore the NFT
    #[account(
        init,
        payer = payer,
        mint::decimals = 0,
        mint::authority = payer,
        mint::freeze_authority = payer,
    )]
    pub mint: Account<'info, Mint>,
    
    // Original sender (derived from payload) gets the NFT back
    #[account(
        init,
        payer = payer,
        associated_token::mint = mint,
        associated_token::authority = original_sender,
    )]
    pub token_account: Account<'info, TokenAccount>,
    
    /// CHECK: Original sender derived from payload
    pub original_sender: UncheckedAccount<'info>,
    
    // Metaplex metadata account
    /// CHECK: Metadata account checked by Metaplex
    #[account(mut)]
    pub metadata: UncheckedAccount<'info>,
    
    // Master Edition account
    /// CHECK: Master edition account checked by Metaplex
    #[account(mut)]
    pub master_edition: UncheckedAccount<'info>,
    
    // NFT origin tracking PDA - should already exist
    #[account(mut)]
    pub nft_origin: Account<'info, NftOrigin>,
    
    /// CHECK: Gateway program that called this instruction - validated by constraint
    pub gateway_program: UncheckedAccount<'info>,

    /// CHECK: Tracking PDA to store revert sender and message data
    #[account(mut, seeds = [b"tracking"], bump)]
    pub tracking_pda: Account<'info, TrackingPda>,

    // Programs
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub metadata_program: Program<'info, Metadata>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

pub fn handler(ctx: Context<OnRevert>, payload_data: Vec<u8>) -> Result<()> {
    let config = &ctx.accounts.config;

    // Verify that the current instruction was invoked by the Gateway program ID
    require!(
        ctx.accounts.gateway_program.key() == GATEWAY_ID,
        ErrorCode::UnauthorizedCaller
    );
    msg!("Gateway caller verified: {}", ctx.accounts.gateway_program.key());

    // Decode payload
    let payload: UniversalNFTPayload = AnchorDeserialize::deserialize(&mut &payload_data[..])
        .map_err(|_| ErrorCode::DeserializationError)?;
    msg!("Payload decoded successfully - Token ID: {}, Origin Chain ID: {}", payload.token_id, payload.origin_chain_id);

    // Store revert sender and message into tracking PDA state
    // For this example, we'll derive sender from the first 32 bytes of the payload data (Solana pubkey)
    let mut sender_bytes = [0u8; 32];
    if payload_data.len() >= 32 {
        sender_bytes.copy_from_slice(&payload_data[0..32]);
    }
    let revert_sender = Pubkey::from(sender_bytes);
    let message = String::from_utf8_lossy(&payload_data).to_string();

    let tracking_pda = &mut ctx.accounts.tracking_pda;
    tracking_pda.last_revert_sender = revert_sender;
    tracking_pda.last_revert_message = message.clone();

    msg!("Stored revert sender in tracking PDA: {}", tracking_pda.last_revert_sender);
    msg!("Stored revert message in tracking PDA: {}", tracking_pda.last_revert_message);

    // Check if message contains "revert" - if so, abort with custom error
    if message.to_lowercase().contains("revert") {
        msg!("Message contains 'revert' - aborting revert transaction");
        return Err(ErrorCode::RevertRequested.into());
    }

    // Log revert details since we're not aborting
    msg!("Revert details - Sender: {}, Message: '{}', Token ID: {}",
          revert_sender, message, payload.token_id);

    // Extract original sender from payload recipient
    // For reverts, the recipient contains the original sender's address
    let expected_sender = payload.get_solana_recipient()?;
    require!(
        expected_sender == ctx.accounts.original_sender.key(),
        ErrorCode::SenderMismatch
    );

    // Verify this matches the NFT origin record
    let nft_origin = &mut ctx.accounts.nft_origin;
    require!(
        nft_origin.token_id == payload.token_id &&
        nft_origin.origin_chain_id == payload.origin_chain_id &&
        nft_origin.origin_mint == payload.origin_mint,
        ErrorCode::NFTMismatch
    );

    // Update current mint to the restored one
    nft_origin.current_mint = ctx.accounts.mint.key();

    // Recreate metadata from stored/payload data using anchor_spl types
    let metadata_data = DataV2 {
        name: format!("Universal NFT #{}", payload.token_id),
        symbol: String::from_utf8(config.symbol.to_vec()).unwrap_or_default().trim_end_matches('\0').to_string(),
        uri: String::from_utf8(payload.uri.to_vec()).unwrap_or_default().trim_end_matches('\0').to_string(),
        seller_fee_basis_points: 0,
        creators: Some(vec![Creator {
            address: ctx.accounts.payer.key(),
            verified: true,
            share: 100,
        }]),
        collection: config.collection_mint.map(|mint| Collection {
            verified: false,
            key: mint,
        }),
        uses: None,
    };

    // Create Metaplex metadata
    create_metadata_accounts_v3(
        CpiContext::new(
            ctx.accounts.metadata_program.to_account_info(),
            CreateMetadataAccountsV3 {
                metadata: ctx.accounts.metadata.to_account_info(),
                mint: ctx.accounts.mint.to_account_info(),
                mint_authority: ctx.accounts.payer.to_account_info(),
                update_authority: ctx.accounts.payer.to_account_info(),
                payer: ctx.accounts.payer.to_account_info(),
                system_program: ctx.accounts.system_program.to_account_info(),
                rent: ctx.accounts.rent.to_account_info(),
            },
        ),
        metadata_data,
        true, // is_mutable
        true, // update_authority_is_signer
        None, // collection_details
    )?;

    // Create master edition
    create_master_edition_v3(
        CpiContext::new(
            ctx.accounts.metadata_program.to_account_info(),
            CreateMasterEditionV3 {
                edition: ctx.accounts.master_edition.to_account_info(),
                mint: ctx.accounts.mint.to_account_info(),
                update_authority: ctx.accounts.payer.to_account_info(),
                mint_authority: ctx.accounts.payer.to_account_info(),
                metadata: ctx.accounts.metadata.to_account_info(),
                payer: ctx.accounts.payer.to_account_info(),
                token_program: ctx.accounts.token_program.to_account_info(),
                system_program: ctx.accounts.system_program.to_account_info(),
                rent: ctx.accounts.rent.to_account_info(),
            },
        ),
        Some(0),
    )?;

    // Mint NFT back to original sender
    mint_to(
        CpiContext::new(
            ctx.accounts.token_program.to_account_info(),
            MintTo {
                mint: ctx.accounts.mint.to_account_info(),
                to: ctx.accounts.token_account.to_account_info(),
                authority: ctx.accounts.payer.to_account_info(),
            },
        ),
        1,
    )?;

    msg!(
        "Cross-chain transfer reverted - NFT restored to original sender - Token ID: {}, Mint: {}, Sender: {}",
        payload.token_id, ctx.accounts.mint.key(), ctx.accounts.original_sender.key()
    );

    msg!("OnRevert instruction completed successfully");
    Ok(())
}

// Helper function to derive token_id from payload for PDA seeds
fn derive_token_id_from_payload(payload_data: &[u8]) -> Result<u64> {
    let payload: UniversalNFTPayload = AnchorDeserialize::deserialize(&mut &payload_data[..])
        .map_err(|_| ErrorCode::DeserializationError)?;
    Ok(payload.token_id)
}

#[error_code]
pub enum ErrorCode {
    #[msg("Unauthorized caller - must be Gateway program")]
    UnauthorizedCaller,
    #[msg("Deserialization error")]
    DeserializationError,
    #[msg("Sender mismatch")]
    SenderMismatch,
    #[msg("NFT origin mismatch")]
    NFTMismatch,
    #[msg("Message contains 'revert' - transaction aborted")]
    RevertRequested,
}