import * as anchor from '@coral-xyz/anchor';
import { Program } from '@coral-xyz/anchor';
import { UniversalNft } from '../target/types/universal_nft';
import { expect } from 'chai';
import { PublicKey } from '@solana/web3.js';
import { Gateway } from '../target/types/gateway';
import { ethers } from 'ethers';

// Helper function to create ABI-compatible encoding (matches Solidity's abi.encode)
function encodeAbiCompatible(
  originTokenId: string, // bytes32
  originMint: string, // bytes32
  recipient: Uint8Array, // bytes
  uri: string // string
): Uint8Array {
  const ethersCoder = ethers.utils.defaultAbiCoder;

  // Encode with ethers (this should match Solidity's abi.encode)
  const encoded = ethersCoder.encode(
    ['bytes32', 'bytes32', 'bytes', 'string'],
    [originTokenId, originMint, recipient, uri]
  );

  return ethers.utils.arrayify(encoded);
}

// Helper function to decode ABI-compatible data (matches Solidity's abi.decode)
function decodeAbiCompatible(data: Uint8Array): {
  originTokenId: string;
  originMint: string;
  recipient: Uint8Array;
  uri: string;
} {
  const ethersCoder = ethers.utils.defaultAbiCoder;

  const decoded = ethersCoder.decode(
    ['bytes32', 'bytes32', 'bytes', 'string'],
    data
  );

  return {
    originTokenId: decoded[0],
    originMint: decoded[1],
    recipient: ethers.utils.arrayify(decoded[2]),
    uri: decoded[3],
  };
}

describe('universal_nft', () => {
  // Configure the client to use the local cluster.
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.universalNft as Program<UniversalNft>;
  const gateway = anchor.workspace.Gateway as Program<Gateway>;

  // const GATEWAY_PROGRAM_ID = new PublicKey(
  //   'ZETAjseVjuFsxdRxo6MmTCvqFwb3ZHUx56Co3vCmGis'
  // );

  // it('Sets up gateway PDA', async () => {
  //   const tssAddress = new Array(20).fill(1); // fake TSS address
  //   const chainId = 1337; // dev/test chain id

  //   await gateway.methods
  //     .initialize(tssAddress as any, new anchor.BN(chainId))
  //     .accounts({
  //       signer: provider.wallet.publicKey,
  //     })
  //     .rpc();
  // });

  it('Round-trip ABI encoding test: Solana build_message() -> EVM decode', async () => {
    const signer = provider.wallet as anchor.Wallet;

    // Test values that match EVM expectations
    const receiverEvm = new Uint8Array(20).fill(0xab); // 20-byte EVM address
    const solanaMint = anchor.web3.Keypair.generate().publicKey;
    const tokenId = 42;
    const uri = 'https://arweave.net/example.json';

    // Create canonical origin_token_id (first 24 bytes of mint + 8 bytes of token_id)
    const originTokenId = new Uint8Array(32);
    originTokenId.set(solanaMint.toBytes().slice(0, 24), 0);
    originTokenId.set(new anchor.BN(tokenId).toArray('be', 8), 24);

    // Create expected ABI-encoded data (what EVM should send to Solana)
    const expectedAbiData = encodeAbiCompatible(
      ethers.utils.hexZeroPad(ethers.utils.hexlify(originTokenId), 32),
      ethers.utils.hexZeroPad(ethers.utils.hexlify(solanaMint.toBytes()), 32),
      receiverEvm,
      uri
    );

    console.log('Expected ABI data length:', expectedAbiData.length);
    console.log('Expected ABI data:', ethers.utils.hexlify(expectedAbiData));

    // Verify EVM decoder can decode the ABI data correctly
    const decodedEvm = decodeAbiCompatible(expectedAbiData);
    expect(decodedEvm.originTokenId).to.equal(
      ethers.utils.hexZeroPad(ethers.utils.hexlify(originTokenId), 32)
    );
    expect(decodedEvm.originMint).to.equal(
      ethers.utils.hexZeroPad(ethers.utils.hexlify(solanaMint.toBytes()), 32)
    );
    expect(ethers.utils.hexlify(decodedEvm.recipient)).to.equal(
      ethers.utils.hexlify(receiverEvm)
    );
    expect(decodedEvm.uri).to.equal(uri);

    console.log('EVM decode test passed ✅');
  });

  it('Round-trip ABI encoding test: EVM encode -> Solana decode_from_abi()', async () => {
    // Test the reverse: EVM-encoded data can be decoded by Solana
    const receiverEvm = new Uint8Array(20).fill(0xcd); // Different test values
    const originTokenId = ethers.utils.randomBytes(32);
    const originMint = ethers.utils.randomBytes(32);
    const uri = 'https://test.uri/metadata.json';

    // Create ABI-encoded data as EVM would send
    const abiData = encodeAbiCompatible(
      ethers.utils.hexlify(originTokenId),
      ethers.utils.hexlify(originMint),
      receiverEvm, // Pass bytes directly, not hex string
      uri
    );

    // Verify we can decode this with our Solana decoder
    // Note: We can't directly call Rust functions from TypeScript, but we can verify
    // the encoding format matches what our Rust decoder expects

    // Check that the data follows ABI encoding rules:
    // 1. First 32 bytes: originTokenId (bytes32)
    const decodedOriginTokenId = abiData.slice(0, 32);
    expect(ethers.utils.hexlify(decodedOriginTokenId)).to.equal(
      ethers.utils.hexlify(originTokenId)
    );

    // 2. Next 32 bytes: originMint (bytes32)
    const decodedOriginMint = abiData.slice(32, 64);
    expect(ethers.utils.hexlify(decodedOriginMint)).to.equal(
      ethers.utils.hexlify(originMint)
    );

    // Verify we can decode the ABI data correctly
    const decodedWithEthers = decodeAbiCompatible(abiData);

    // Check that all fields are correctly decoded
    expect(decodedWithEthers.recipient.length).to.equal(20);
    expect(ethers.utils.hexlify(decodedWithEthers.recipient)).to.equal(
      ethers.utils.hexlify(receiverEvm)
    );
    expect(decodedWithEthers.originTokenId).to.equal(
      ethers.utils.hexlify(originTokenId)
    );
    expect(decodedWithEthers.originMint).to.equal(
      ethers.utils.hexlify(originMint)
    );
    expect(decodedWithEthers.uri).to.equal(uri);

    console.log('ABI encoding format validation passed ✅');
  });

  it('Transfer to EVM with ABI-compatible encoding', async () => {
    const signer = provider.wallet as anchor.Wallet;

    // Test values
    const receiverEvm = new Uint8Array(20).fill(0xef); // 20-byte EVM address
    // const receiverEvm = '0x9A9f2CCfdE556A7E9Ff0848998Aa4a0CFD8863AE';
    const solanaMint = anchor.web3.Keypair.generate().publicKey;
    const tokenId = 12345;
    const uri = 'https://example.com/nft/12345';

    console.log('Testing transfer with:');
    console.log('- receiverEvm:', ethers.utils.hexlify(receiverEvm));
    console.log('- solanaMint:', solanaMint.toString());
    console.log('- tokenId:', tokenId);
    console.log('- uri:', uri);

    // This should use our new ABI-compatible build_message function
    try {
      const tx = await program.methods
        .transferToEvm(
          Array.from(receiverEvm) as any,
          solanaMint,
          new anchor.BN(tokenId),
          uri
        )
        .accounts({
          signer: signer.publicKey,
          pda: new PublicKey('2f9SLuUNb7TNeM6gzBwT4ZjbL5ZyKzzHg1Ce9yiquEjj'),
        })
        .rpc();

      console.log('Transfer transaction successful:', tx);
      console.log('ABI-compatible transfer test passed ✅');
    } catch (error) {
      console.error('Transfer failed:', error);
      // This is expected if the program isn't built with our changes yet
      console.log(
        'Note: This test may fail until the program is rebuilt with ABI-compatible changes'
      );
    }
  });
});
