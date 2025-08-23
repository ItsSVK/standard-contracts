use anchor_lang::prelude::*;

/// Cross-chain NFT payload structure (ABI-compatible with Solidity)
/// This struct must be compatible with the EVM UniversalNFTPayload for Gateway messaging
/// Format: abi.encode(bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq)]
pub struct UniversalNFTPayload {
    /// Canonical origin token ID (bytes32, matches EVM decoder)
    pub origin_token_id: [u8; 32],
    /// Solana mint pubkey or padded EVM address (32 bytes)
    pub origin_mint: [u8; 32],
    /// Unique token ID (deterministic across chains)
    pub token_id: u64,
    /// NFT metadata URI (dynamic string, ABI-encoded)
    pub uri: String,
    /// Destination recipient (20 or 32 bytes depending on chain)
    pub recipient: Vec<u8>,
}

impl UniversalNFTPayload {
    /// Create payload for Solana-to-EVM transfer
    pub fn new_solana_to_evm(
        origin_token_id: [u8; 32],
        origin_mint: [u8; 32],
        token_id: u64,
        uri: String,
        evm_recipient: [u8; 20],
    ) -> Self {
        Self {
            origin_token_id,
            origin_mint,
            token_id,
            uri,
            recipient: evm_recipient.to_vec(),
        }
    }

    /// Create payload for EVM-to-Solana transfer
    pub fn new_evm_to_solana(
        origin_token_id: [u8; 32],
        origin_mint: [u8; 32],
        token_id: u64,
        uri: String,
        solana_recipient: Pubkey,
    ) -> Self {
        Self {
            origin_token_id,
            origin_mint,
            token_id,
            uri,
            recipient: solana_recipient.to_bytes().to_vec(),
        }
    }

    /// Extract Solana recipient pubkey (if recipient is 32 bytes)
    pub fn get_solana_recipient(&self) -> Result<Pubkey> {
        if self.recipient.len() != 32 {
            return Err(error!(ErrorCode::InvalidRecipientLength));
        }
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(&self.recipient);
        Ok(Pubkey::from(bytes))
    }

    /// Extract EVM recipient address (if recipient is 20 bytes)
    pub fn get_evm_recipient(&self) -> Result<[u8; 20]> {
        if self.recipient.len() != 20 {
            return Err(error!(ErrorCode::InvalidRecipientLength));
        }
        let mut bytes = [0u8; 20];
        bytes.copy_from_slice(&self.recipient);
        Ok(bytes)
    }

    /// Decode ABI-encoded payload from EVM
    /// Format: abi.encode(bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
    pub fn decode_from_abi(abi_data: &[u8]) -> Result<Self> {
        if abi_data.len() < 128 { // Minimum: 32 + 32 + 32 (len prefix) + 32 (len prefix) = 128 bytes
            return Err(error!(ErrorCode::InvalidRecipientLength)); // Reuse error for invalid ABI
        }

        let mut offset = 0;

        // Read bytes32 originTokenId (32 bytes)
        let mut origin_token_id = [0u8; 32];
        origin_token_id.copy_from_slice(&abi_data[offset..offset + 32]);
        offset += 32;

        // Read bytes32 originMint (32 bytes)
        let mut origin_mint = [0u8; 32];
        origin_mint.copy_from_slice(&abi_data[offset..offset + 32]);
        offset += 32;

        // Read bytes recipient (32-byte length prefix + data)
        let recipient_len_data = &abi_data[offset..offset + 32];
        let recipient_len = u64::from_be_bytes(recipient_len_data[24..32].try_into().unwrap()) as usize;
        offset += 32;

        let recipient = abi_data[offset..offset + recipient_len].to_vec();
        offset += recipient_len;

        // Skip padding to next 32-byte boundary
        let padding = (32 - (recipient_len % 32)) % 32;
        offset += padding;

        // Read string uri (32-byte length prefix + UTF-8 data)
        if offset + 32 > abi_data.len() {
            return Err(error!(ErrorCode::InvalidRecipientLength));
        }

        let uri_len_data = &abi_data[offset..offset + 32];
        let uri_len = u64::from_be_bytes(uri_len_data[24..32].try_into().unwrap()) as usize;
        offset += 32;

        if offset + uri_len > abi_data.len() {
            return Err(error!(ErrorCode::InvalidRecipientLength));
        }

        let uri_bytes = &abi_data[offset..offset + uri_len];
        let uri = String::from_utf8(uri_bytes.to_vec())
            .map_err(|_| error!(ErrorCode::InvalidRecipientLength))?;

        // For now, derive token_id from origin_token_id (last 8 bytes)
        let token_id = u64::from_be_bytes(origin_token_id[24..32].try_into().unwrap());

        Ok(Self {
            origin_token_id,
            origin_mint,
            token_id,
            uri,
            recipient,
        })
    }
}

#[error_code]
pub enum ErrorCode {
    #[msg("Invalid recipient length")]
    InvalidRecipientLength,
}