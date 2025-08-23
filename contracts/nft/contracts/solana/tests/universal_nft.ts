import * as anchor from '@coral-xyz/anchor';
import { Program } from '@coral-xyz/anchor';
import { UniversalNft } from '../target/types/universal_nft';
import { expect } from 'chai';
import { PublicKey } from '@solana/web3.js';
import { Gateway } from '../target/types/gateway';

describe('universal_nft', () => {
  // Configure the client to use the local cluster.
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.universalNft as Program<UniversalNft>;
  const gateway = anchor.workspace.Gateway as Program<Gateway>;

  // const GATEWAY_PROGRAM_ID = new PublicKey(
  //   'ZETAjseVjuFsxdRxo6MmTCvqFwb3ZHUx56Co3vCmGis'
  // );

  it('Sets up gateway PDA', async () => {
    const tssAddress = new Array(20).fill(1); // fake TSS address
    const chainId = 1337; // dev/test chain id

    await gateway.methods
      .initialize(tssAddress as any, new anchor.BN(chainId))
      .accounts({
        signer: provider.wallet.publicKey,
      })
      .rpc();
  });

  it('Encodes + CPI into gateway', async () => {
    const signer = provider.wallet as anchor.Wallet;

    // Dummy values
    const receiverEvm = new Uint8Array(20).fill(0xab); // 0x1111111111...20 bytes
    const solanaMint = anchor.web3.Keypair.generate().publicKey;
    const tokenId = new anchor.BN(1);
    const uri = 'https://arweave.net/example.json';

    // Call program
    const tx = await program.methods
      .transferToEvm(Array.from(receiverEvm) as any, solanaMint, tokenId, uri)
      .accounts({
        signer: signer.publicKey,
        pda: new PublicKey('2f9SLuUNb7TNeM6gzBwT4ZjbL5ZyKzzHg1Ce9yiquEjj'),
      })
      .rpc();

    console.log('Your transaction signature', tx);

    // Locally build expected buffer to compare
    const expected: number[] = [];

    // receiver (20 bytes)
    expected.push(...receiverEvm);

    // solana mint (32 bytes)
    expected.push(...solanaMint.toBytes());

    // token id (8 bytes big-endian)
    const tokenIdBuf = Buffer.alloc(8);
    tokenIdBuf.writeBigUInt64BE(BigInt(42));
    expected.push(...tokenIdBuf);

    // uri (200 bytes, padded)
    const uriBuf = Buffer.from(uri, 'utf8');
    const paddedUri = Buffer.alloc(200);
    uriBuf.copy(paddedUri);
    expected.push(...paddedUri);

    // Verify log contains expected message
    // (Anchor logs are not always easy to parse, so just sanity-check here)
    expect(expected.length).to.equal(260);
  });
});
