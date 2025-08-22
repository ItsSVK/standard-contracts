import * as anchor from '@coral-xyz/anchor';
import { Program } from '@coral-xyz/anchor';
import { UniversalNft } from '../target/types/universal_nft';

describe('universal_nft', () => {
  // Configure the client to use the local cluster.
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.universalNft as Program<UniversalNft>;

  it('Is initialized!', async () => {
    // Add your test here.
    const tx = await program.methods
      .initialize('Test NFT', 'TEST')
      .accounts({
        payer: provider.wallet.publicKey,
      })
      .rpc();
    console.log('Your transaction signature', tx);
  });
});
