use anchor_lang::prelude::*;
use anchor_lang::solana_program::{sysvar, sysvar::instructions::get_instruction_relative};
use gateway::cpi::call;
use gateway::{RevertOptions, ID as GATEWAY_ID};
use std::mem::size_of;

use crate::state::TrackingPda;

// Initialize instruction
#[derive(Accounts)]
pub struct InitializeTracking<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(
        init,
        payer = signer,
        space = size_of::<TrackingPda>() + 32,
        seeds = [b"tracking"],
        bump
    )]
    pub tracking_pda: Account<'info, TrackingPda>,

    pub system_program: Program<'info, System>,
}

pub fn initialize_tracking_handler(ctx: Context<InitializeTracking>) -> Result<()> {
    let tracking_pda = &mut ctx.accounts.tracking_pda;

    // Initialize with default values
    tracking_pda.last_sender = [0; 20];
    tracking_pda.last_message = String::new();
    tracking_pda.last_revert_sender = Pubkey::default();
    tracking_pda.last_revert_message = String::new();
    tracking_pda.bump = ctx.bumps.tracking_pda;

    msg!("Tracking PDA initialized successfully");
    Ok(())
}

// OnCall instruction
#[derive(Accounts)]
pub struct OnCallTracking<'info> {
    #[account(mut, seeds = [b"tracking"], bump = tracking_pda.bump)]
    pub tracking_pda: Account<'info, TrackingPda>,

    /// CHECK: Gateway program for cross-chain calls - validated by constraint
    #[account(constraint = gateway_program.key() == GATEWAY_ID @ TrackingError::InvalidGateway)]
    pub gateway_program: UncheckedAccount<'info>,

    /// CHECK: Sysvar for instruction validation
    #[account(address = sysvar::instructions::id())]
    pub instruction_sysvar: UncheckedAccount<'info>,
}

pub fn on_call_tracking_handler(
    ctx: Context<OnCallTracking>,
    sender: [u8; 20],
    message: String,
) -> Result<()> {
    // Validate caller is Gateway program using instruction introspection
    let current_ix = get_instruction_relative(0, &ctx.accounts.instruction_sysvar.to_account_info())
        .map_err(|_| TrackingError::InvalidInstructionData)?;

    require!(
        current_ix.program_id == GATEWAY_ID,
        TrackingError::InvalidCaller
    );

    let tracking_pda = &mut ctx.accounts.tracking_pda;

    // Store the sender and message
    tracking_pda.last_sender = sender;
    tracking_pda.last_message = message.clone();

    msg!(
        "OnCall tracking updated - sender: {:?}, message: {}",
        tracking_pda.last_sender,
        tracking_pda.last_message
    );

    Ok(())
}

// OnRevert instruction
#[derive(Accounts)]
pub struct OnRevertTracking<'info> {
    #[account(mut, seeds = [b"tracking"], bump = tracking_pda.bump)]
    pub tracking_pda: Account<'info, TrackingPda>,

    /// CHECK: Gateway program for cross-chain calls - validated by constraint
    #[account(constraint = gateway_program.key() == GATEWAY_ID @ TrackingError::InvalidGateway)]
    pub gateway_program: UncheckedAccount<'info>,

    /// CHECK: Sysvar for instruction validation
    #[account(address = sysvar::instructions::id())]
    pub instruction_sysvar: UncheckedAccount<'info>,
}

pub fn on_revert_tracking_handler(
    ctx: Context<OnRevertTracking>,
    sender: Pubkey,
    message: String,
) -> Result<()> {
    // Validate caller is Gateway program using instruction introspection
    let current_ix = get_instruction_relative(0, &ctx.accounts.instruction_sysvar.to_account_info())
        .map_err(|_| TrackingError::InvalidInstructionData)?;

    require!(
        current_ix.program_id == GATEWAY_ID,
        TrackingError::InvalidCaller
    );

    let tracking_pda = &mut ctx.accounts.tracking_pda;

    // Store the revert sender and message
    tracking_pda.last_revert_sender = sender;
    tracking_pda.last_revert_message = message.clone();

    msg!(
        "OnRevert tracking updated - sender: {}, message: {}",
        tracking_pda.last_revert_sender,
        tracking_pda.last_revert_message
    );

    Ok(())
}

// TriggerDeposit instruction
#[derive(Accounts)]
pub struct TriggerDepositTracking<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(mut, seeds = [b"tracking"], bump = tracking_pda.bump)]
    pub tracking_pda: Account<'info, TrackingPda>,

    /// CHECK: Gateway program for CPI calls
    pub gateway_program: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn trigger_deposit_tracking_handler(
    ctx: Context<TriggerDepositTracking>,
    amount: u64,
    receiver: [u8; 20],
    revert_options: Option<RevertOptions>,
) -> Result<()> {
    let gateway_program = ctx.accounts.gateway_program.to_account_info();

    // Create CPI accounts for deposit call
    let cpi_accounts = gateway::cpi::accounts::Call {
        signer: ctx.accounts.signer.to_account_info(),
    };

    let cpi_program = gateway_program;
    let cpi_ctx = CpiContext::new(cpi_program, cpi_accounts);

    // Create deposit message data for the call
    let receiver_hex: String = receiver.iter().map(|b| format!("{:02x}", b)).collect();
    let deposit_message = format!("deposit:{}:{}:{}", amount, receiver_hex, revert_options.is_some());
    let message_data = deposit_message.into_bytes();

    // Make CPI call to gateway with deposit message (call function expects Option<RevertOptions> as last param)
    call(cpi_ctx, receiver, message_data, None)?;

    let receiver_preview: String = receiver.iter().take(4).map(|b| format!("{:02x}", b)).collect();
    msg!("Deposit triggered successfully - Amount: {}, Receiver: {}..., Has Revert Options: {}",
         amount, receiver_preview, revert_options.is_some());
    Ok(())
}

#[error_code]
pub enum TrackingError {
    #[msg("Caller is not the gateway program")]
    InvalidCaller,
    #[msg("Invalid gateway program")]
    InvalidGateway,
    #[msg("Invalid instruction data")]
    InvalidInstructionData,
}
