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

declare_id!("GTC22TGi2sabvNV7ZooPpHVdFL2iFLbGK9SwFaS8i8Rd");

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


}


