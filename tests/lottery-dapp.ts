import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { LotteryDapp } from "../target/types/lottery_dapp";
import { assert } from "chai";

describe("lottery-dapp", () => {
  // Load the environment provider
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  // Load the compiled program
  const program = anchor.workspace.LotteryDapp as Program<LotteryDapp>;

  // Generate a new user keypair
  const user = anchor.web3.Keypair.generate();

  // Declare reusable variables
  let lotteryPda: anchor.web3.PublicKey;
  let ticketPda: anchor.web3.PublicKey;

  it("Airdrops SOL to user", async () => {
    const signature = await provider.connection.requestAirdrop(user.publicKey, 2 * anchor.web3.LAMPORTS_PER_SOL);
    await provider.connection.confirmTransaction(signature);
  });

  it("Creates a new lottery", async () => {
    [lotteryPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("lottery"), provider.wallet.publicKey.toBuffer()],
      program.programId
    );

    await program.methods.createLottery()
      .accounts({
        lottery: lotteryPda,
        authority: provider.wallet.publicKey,
        systemProgram: anchor.web3.SystemProgram.programId
      })
      .rpc();

    const lotteryAccount = await program.account.lottery.fetch(lotteryPda);
    assert.ok(lotteryAccount.isActive);
    assert.ok(lotteryAccount.authority.equals(provider.wallet.publicKey));
  });

  it("Buys a ticket", async () => {
    const lotteryAccount = await program.account.lottery.fetch(lotteryPda);

    [ticketPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [
        Buffer.from("ticket"),
        lotteryPda.toBuffer(),
        new anchor.BN(lotteryAccount.lastTicketId).toArrayLike(Buffer, "le", 4)
      ],
      program.programId
    );

    await program.methods.buyTicket(77)
      .accounts({
        lottery: lotteryPda,
        ticket: ticketPda,
        user: user.publicKey,
        systemProgram: anchor.web3.SystemProgram.programId
      })
      .signers([user])
      .rpc();

    const ticketAccount = await program.account.ticket.fetch(ticketPda);
    assert.equal(ticketAccount.lotteryNumber, 77);
    assert.equal(ticketAccount.claimed, false);
  });

  it("Picks a winner", async () => {
    await program.methods.pickWinner()
      .accounts({
        lottery: lotteryPda,
        authority: provider.wallet.publicKey
      })
      .rpc();

    const updatedLottery = await program.account.lottery.fetch(lotteryPda);
    assert.ok(updatedLottery.winningTicketId !== null);
    console.log("Winning Ticket ID:", updatedLottery.winningTicketId);
  });

  it("Claims prize if winner", async () => {
    const ticket = await program.account.ticket.fetch(ticketPda);
    const lottery = await program.account.lottery.fetch(lotteryPda);

    if (lottery.winningTicketId && ticket.id === lottery.winningTicketId) {
      await program.methods.claimPrize()
        .accounts({
          lottery: lotteryPda,
          ticket: ticketPda,
          user: user.publicKey
        })
        .signers([user])
        .rpc();

      const updatedTicket = await program.account.ticket.fetch(ticketPda);
      assert.ok(updatedTicket.claimed);
      console.log("Prize claimed!");
    } else {
      console.log("Not the winning ticket — prize not claimed.");
    }
  });
});
