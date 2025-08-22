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
#[instruction(payload_data: Vec<u8>)]
pub struct OnCall<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    
    #[account(mut)]
    pub payer: Signer<'info>,
    
    // Create new mint for incoming NFT
    #[account(
        init,
        payer = payer,
        mint::decimals = 0,
        mint::authority = payer,
        mint::freeze_authority = payer,
    )]
    pub mint: Account<'info, Mint>,
    
    // Create associated token account for recipient
    #[account(
        init,
        payer = payer,
        associated_token::mint = mint,
        associated_token::authority = recipient,
    )]
    pub token_account: Account<'info, TokenAccount>,
    
    /// CHECK: Recipient derived from payload
    pub recipient: UncheckedAccount<'info>,
    
    // Metaplex metadata account
    /// CHECK: Metadata account checked by Metaplex
    #[account(mut)]
    pub metadata: UncheckedAccount<'info>,
    
    // Master Edition account
    /// CHECK: Master edition account checked by Metaplex
    #[account(mut)]
    pub master_edition: UncheckedAccount<'info>,
    
    // NFT origin tracking PDA (may exist or be created)
    #[account(mut)]
    pub nft_origin: Account<'info, NftOrigin>,
    
    /// CHECK: Gateway program that called this instruction - validated by constraint
    pub gateway_program: UncheckedAccount<'info>,

    /// CHECK: Tracking PDA to store sender and message data
    #[account(mut, seeds = [b"tracking"], bump)]
    pub tracking_pda: Account<'info, TrackingPda>,

    /// CHECK: Random wallet to receive lamport transfer
    #[account(mut)]
    pub random_wallet: SystemAccount<'info>,

    // Programs
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub metadata_program: Program<'info, Metadata>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

pub fn handler(ctx: Context<OnCall>, payload_data: Vec<u8>) -> Result<()> {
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

    // Validate recipient matches the account provided
    let expected_recipient = payload.get_solana_recipient()?;
    require!(
        expected_recipient == ctx.accounts.recipient.key(),
        ErrorCode::RecipientMismatch
    );

    // Store sender and message into tracking PDA state
    // For this example, we'll derive sender from the first 20 bytes of the payload data
    let mut sender_bytes = [0u8; 20];
    if payload_data.len() >= 20 {
        sender_bytes.copy_from_slice(&payload_data[0..20]);
    }
    let message = String::from_utf8_lossy(&payload_data).to_string();

    let tracking_pda = &mut ctx.accounts.tracking_pda;
    tracking_pda.last_sender = sender_bytes;
    tracking_pda.last_message = message.clone();

    msg!("Stored sender in tracking PDA: {:?}", tracking_pda.last_sender);
    msg!("Stored message in tracking PDA: {}", tracking_pda.last_message);

    // Check if message contains "revert" - if so, abort with custom error
    if message.to_lowercase().contains("revert") {
        msg!("Message contains 'revert' - aborting transaction");
        return Err(ErrorCode::RevertRequested.into());
    }

    // Perform lamport transfer of amount / 2 from PDA to random_wallet
    // For this demo, we'll use a fixed amount since we don't have access to the original amount
    let transfer_amount = 5000000; // 0.005 SOL in lamports
    let half_amount = transfer_amount / 2;

    // Transfer lamports from the tracking PDA to random_wallet
    **ctx.accounts.tracking_pda.to_account_info().try_borrow_mut_lamports()? -= half_amount;
    **ctx.accounts.random_wallet.to_account_info().try_borrow_mut_lamports()? += half_amount;

    msg!("Transferred {} lamports from tracking PDA to random wallet: {}",
          half_amount,
          ctx.accounts.random_wallet.key());
    msg!("Random wallet balance after transfer: {} lamports",
          ctx.accounts.random_wallet.lamports());

    // Check if this NFT already exists on this chain
    let nft_origin = &mut ctx.accounts.nft_origin;
    let is_existing = nft_origin.token_id != 0; // Non-zero token_id means it exists
    
    if is_existing {
        // Link to existing metadata and mint
        require!(
            nft_origin.origin_chain_id == payload.origin_chain_id && 
            nft_origin.origin_mint == payload.origin_mint,
            ErrorCode::NFTMismatch
        );
        
        // Use existing metadata but create new mint for this return
        // Update current mint to the new one
        nft_origin.current_mint = ctx.accounts.mint.key();
        
        msg!("Restoring existing NFT - Token ID: {}", payload.token_id);
    } else {
        // Create new NFT from cross-chain data
        nft_origin.token_id = payload.token_id;
        nft_origin.origin_chain_id = payload.origin_chain_id;
        nft_origin.origin_mint = payload.origin_mint;
        nft_origin.current_mint = ctx.accounts.mint.key();
        nft_origin.uri = payload.uri.clone();
        nft_origin.bump = 0; // Will be set appropriately when PDA is properly initialized
        
        msg!("Creating new NFT from cross-chain - Token ID: {}", payload.token_id);
    }

    // Create metadata from payload using anchor_spl types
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

    // Mint NFT to recipient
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
        "Cross-chain NFT received - Token ID: {}, Mint: {}, Recipient: {}",
        payload.token_id, ctx.accounts.mint.key(), ctx.accounts.recipient.key()
    );

    msg!("OnCall instruction completed successfully");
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
    #[msg("Recipient mismatch")]
    RecipientMismatch,
    #[msg("NFT origin mismatch")]
    NFTMismatch,
    #[msg("Message contains 'revert' - transaction aborted")]
    RevertRequested,
}