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
        let message = build_message(receiver_evm, solana_mint, token_id, uri);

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
/// Format: [20 bytes receiver] + [32 bytes solana_mint] + [8 bytes token_id] + [200 bytes uri]
fn build_message(
    receiver: [u8; 20],
    solana_mint: Pubkey,
    token_id: u64,
    uri: String,
) -> Vec<u8> {
    let mut buf = Vec::new();

    // receiver (20 bytes, already passed as array)
    buf.extend_from_slice(&receiver);

    // solana mint (32 bytes)
    buf.extend_from_slice(&solana_mint.to_bytes());

    // token id (8 bytes big-endian)
    buf.extend_from_slice(&token_id.to_be_bytes());

    // uri (200 bytes padded)
    let mut uri_bytes = uri.into_bytes();
    uri_bytes.resize(200, 0); // pad with null bytes
    buf.extend_from_slice(&uri_bytes);

    buf
}

fn pubkey_to_evm_address(pk: &Pubkey) -> [u8; 20] {
    let bytes = pk.to_bytes();
    let mut addr = [0u8; 20];
    addr.copy_from_slice(&bytes[0..20]); // take first 20 bytes
    addr
}

