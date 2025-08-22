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
use anchor_lang::solana_program::clock::Clock;

use crate::state::{Config, NftOrigin};

#[derive(Accounts)]
#[instruction(uri: String)]
pub struct MintLocal<'info> {
    #[account(mut, seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    
    #[account(mut)]
    pub payer: Signer<'info>,
    
    /// CHECK: Recipient of the NFT
    pub recipient: UncheckedAccount<'info>,
    
    // Create new mint account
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
    
    // Metaplex metadata account
    /// CHECK: Metadata account checked by Metaplex
    #[account(mut)]
    pub metadata: UncheckedAccount<'info>,
    
    // Master Edition account for NFT (edition size = 0)
    /// CHECK: Master edition account checked by Metaplex
    #[account(mut)]
    pub master_edition: UncheckedAccount<'info>,
    
    // Create NFT origin tracking PDA
    #[account(
        init,
        payer = payer,
        space = 8 + 8 + 8 + 32 + 32 + 200 + 1, // Fixed 200 bytes for URI
        seeds = [b"nft_origin", config.counter.to_le_bytes().as_ref()],
        bump
    )]
    pub nft_origin: Account<'info, NftOrigin>,
    
    // Programs
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub metadata_program: Program<'info, Metadata>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

pub fn handler(ctx: Context<MintLocal>, _name: String, _symbol: String, uri: String) -> Result<()> {
    let config = &mut ctx.accounts.config;
    let clock = Clock::get()?;
    
    // Generate deterministic token ID: mint_pubkey + block_height + counter
    let token_id = {
        let mint_bytes = ctx.accounts.mint.key().to_bytes();
        let height_bytes = clock.slot.to_le_bytes();
        let counter_bytes = config.counter.to_le_bytes();
        
        // Create deterministic ID by combining mint + slot + counter
        let mut hasher = anchor_lang::solana_program::hash::Hasher::default();
        hasher.hash(&mint_bytes);
        hasher.hash(&height_bytes);
        hasher.hash(&counter_bytes);
        let hash = hasher.result();
        
        u64::from_le_bytes([
            hash.as_ref()[0], hash.as_ref()[1], hash.as_ref()[2], hash.as_ref()[3],
            hash.as_ref()[4], hash.as_ref()[5], hash.as_ref()[6], hash.as_ref()[7],
        ])
    };

    // Convert fixed-size arrays back to strings for metadata
    let name_str = String::from_utf8(config.name.to_vec()).unwrap_or_default();
    let name_str = name_str.trim_end_matches('\0').to_string(); // Remove null padding
    let symbol_str = String::from_utf8(config.symbol.to_vec()).unwrap_or_default();
    let symbol_str = symbol_str.trim_end_matches('\0').to_string(); // Remove null padding

    // Create metadata with DataV2 struct using anchor_spl types
    let metadata_data = DataV2 {
        name: name_str,
        symbol: symbol_str,
        uri: uri.clone(),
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

    // Create master edition (makes it an NFT with max_supply = 0)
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
        Some(0), // max_supply = 0 for unique NFT
    )?;

    // Mint one token to recipient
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

    // Store NFT origin mapping
    let nft_origin = &mut ctx.accounts.nft_origin;
    nft_origin.token_id = token_id;
    nft_origin.origin_chain_id = config.chain_id;
    nft_origin.origin_mint = ctx.accounts.mint.key().to_bytes();
    nft_origin.current_mint = ctx.accounts.mint.key();

    // Convert URI string to fixed-size byte array
    let uri_bytes = uri.as_bytes();
    nft_origin.uri[..uri_bytes.len().min(200)].copy_from_slice(&uri_bytes[..uri_bytes.len().min(200)]);
    nft_origin.uri[uri_bytes.len().min(200)..].fill(0);

    nft_origin.bump = ctx.bumps.nft_origin;

    // Increment counter
    config.counter += 1;

    msg!("Minted NFT - Token ID: {}, Mint: {}, URI: {}", token_id, ctx.accounts.mint.key(), uri);

    Ok(())
}