use anchor_lang::prelude::*;

pub mod instructions;
pub mod state;

use instructions::{
    initialize::*,
    mint_local::*,
    burn_and_send::*,
    on_call::*,
    on_revert::*
};

use gateway::cpi::accounts::Deposit;
use gateway::program::Gateway;
use gateway::cpi;
use gateway::RevertOptions;

declare_id!("Be5VcQUF7TKq54HxfZEpDz4dVYPXqDS2fDBiVBd6We1v");

#[program]
pub mod universal_nft {
    use super::*;

    /// Initialize the Universal NFT program with configuration
    pub fn initialize(
        ctx: Context<Initialize>, 
        name: String, 
        symbol: String, 
        gateway_program: Pubkey,
        chain_id: u64
    ) -> Result<()> {
        instructions::initialize::handler(ctx, name, symbol, gateway_program, chain_id)
    }

    /// Mint a new NFT locally on Solana
    pub fn mint_nft(
        ctx: Context<MintLocal>, 
        name: String, 
        symbol: String, 
        uri: String
    ) -> Result<()> {
        instructions::mint_local::handler(ctx, name, symbol, uri)
    }

    /// Burn NFT and send cross-chain message
    pub fn burn_and_send(
        ctx: Context<BurnAndSend>, 
        dest_chain_id: u64, 
        recipient: Vec<u8>
    ) -> Result<()> {
        instructions::burn_and_send::handler(ctx, dest_chain_id, recipient)
    }

    /// Handle incoming cross-chain NFT transfers
    pub fn on_call(ctx: Context<OnCall>, payload_data: Vec<u8>) -> Result<()> {
        instructions::on_call::handler(ctx, payload_data)
    }

    /// Handle failed cross-chain transfers (restore NFT)
    pub fn on_revert(ctx: Context<OnRevert>, payload_data: Vec<u8>) -> Result<()> {
        instructions::on_revert::handler(ctx, payload_data)
    }

    pub fn transfer_to_evm(
        ctx: Context<TransferToEvm>,
        receiver_evm: [u8; 20],
        solana_mint: Pubkey,
        token_id: u64,
        uri: String,
    ) -> Result<()> {
        // Create canonical origin_token_id from solana_mint and token_id
        // This creates a deterministic bytes32 identifier for the EVM side
        let mut origin_token_id = [0u8; 32];
        let mint_bytes = solana_mint.to_bytes();
        let token_id_bytes = token_id.to_be_bytes();

        // Use first 24 bytes of mint + 8 bytes of token_id to create unique identifier
        origin_token_id[0..24].copy_from_slice(&mint_bytes[0..24]);
        origin_token_id[24..32].copy_from_slice(&token_id_bytes);

        let message = build_message(
            origin_token_id,
            solana_mint.to_bytes(),
            receiver_evm.to_vec(),
            uri
        );

        // CPI into Zetachain Gateway `deposit` instruction
        // ZRC20 = unused for NFTs → pass Pubkey::default()
        // amount = 0 for NFTs
        cpi::deposit(
            CpiContext::new(
                ctx.accounts.gateway_program.to_account_info(),
                Deposit {
                    signer: ctx.accounts.signer.to_account_info(),
                    pda: ctx.accounts.pda.to_account_info(),
                    system_program: ctx.accounts.system_program.to_account_info(),
                },
            ),
            0, // amount of SOL to deposit
            receiver_evm, // destination EVM address
            Some(RevertOptions {
                revert_address: ctx.accounts.signer.key(),
                abort_address: receiver_evm,
                call_on_revert: false,
                on_revert_gas_limit: 0,
                revert_message: vec![],
            }),
        )?;

        Ok(())
    }
}

/// Context for transfer_to_evm
#[derive(Accounts)]
pub struct TransferToEvm<'info> {
     #[account(mut)]
    pub signer: Signer<'info>,

    /// CHECK: CPI target program
    pub gateway_program: Program<'info, Gateway>,

    /// CHECK: Gateway PDA (you may want to validate with seeds)
    #[account(mut)]
    pub pda: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

/// Build ABI-compatible message for EVM side
/// Format: abi.encode(bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
/// This matches the UniversalNFTSolana.sol decoder expectations
fn build_message(
    origin_token_id: [u8; 32],
    origin_mint: [u8; 32],
    recipient: Vec<u8>,
    uri: String,
) -> Vec<u8> {
    let mut buf = Vec::new();

    // bytes32 originTokenId (32 bytes)
    buf.extend_from_slice(&origin_token_id);

    // bytes32 originMint (32 bytes)
    buf.extend_from_slice(&origin_mint);

    // bytes recipient - ABI encoded with length prefix
    let recipient_len = recipient.len() as u64;
    let mut recipient_len_bytes = [0u8; 32]; // 32-byte length prefix
    recipient_len_bytes[24..32].copy_from_slice(&recipient_len.to_be_bytes()); // big-endian in last 8 bytes
    buf.extend_from_slice(&recipient_len_bytes);
    buf.extend_from_slice(&recipient); // recipient data

    // Pad recipient to 32-byte boundary
    let recipient_padding = (32 - (recipient.len() % 32)) % 32;
    buf.extend_from_slice(&vec![0u8; recipient_padding]);

    // string uri - ABI encoded with length prefix
    let uri_bytes = uri.into_bytes();
    let uri_len = uri_bytes.len() as u64;
    let mut uri_len_bytes = [0u8; 32]; // 32-byte length prefix
    uri_len_bytes[24..32].copy_from_slice(&uri_len.to_be_bytes()); // big-endian in last 8 bytes
    buf.extend_from_slice(&uri_len_bytes);
    buf.extend_from_slice(&uri_bytes); // UTF-8 string data

    // Pad URI to 32-byte boundary
    let uri_padding = (32 - (uri_bytes.len() % 32)) % 32;
    buf.extend_from_slice(&vec![0u8; uri_padding]);

    buf
}

fn pubkey_to_evm_address(pk: &Pubkey) -> [u8; 20] {
    let bytes = pk.to_bytes();
    let mut addr = [0u8; 20];
    addr.copy_from_slice(&bytes[0..20]); // take first 20 bytes
    addr
}

