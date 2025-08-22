use anchor_lang::prelude::*;

/// PDA state account to track gateway interactions
#[account]
pub struct TrackingPda {
    /// Last sender address from on_call ([u8; 20])
    pub last_sender: [u8; 20],
    /// Last message from on_call
    pub last_message: String,
    /// Last revert sender from on_revert
    pub last_revert_sender: Pubkey,
    /// Last revert message from on_revert
    pub last_revert_message: String,
    /// Bump seed for PDA
    pub bump: u8,
}
