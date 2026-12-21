/* Builds, signs and sends a transaction to Solana devnet or the MagicBlock ER, and waits for it. Shared by the setup
   scripts and the API crank. The ER is a separate RPC with its own blockhashes, so each call names the RPC it uses. */
import {
  type Address,
  appendTransactionMessageInstructions,
  compileTransaction,
  type createSolanaRpc,
  createTransactionMessage,
  getBase64EncodedWireTransaction,
  type Instruction,
  type KeyPairSigner,
  pipe,
  setTransactionMessageFeePayer,
  setTransactionMessageLifetimeUsingBlockhash,
  signTransaction,
  type Transaction,
  type TransactionSigner,
} from "@solana/kit";

export type Rpc = ReturnType<typeof createSolanaRpc>;

/** An unsigned transaction (fee payer set) ready for other signers, as bytes, plus its blockhash expiry. */
export async function buildTransaction(rpc: Rpc, feePayer: Address, ixs: Instruction[]) {
  const { value: bh } = await rpc.getLatestBlockhash({ commitment: "confirmed" }).send();
  const msg = pipe(
    createTransactionMessage({ version: 0 }),
    (m) => setTransactionMessageFeePayer(feePayer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(bh, m),
    (m) => appendTransactionMessageInstructions(ixs, m),
  );
  return compileTransaction(msg);
}

/** Signs with key pairs (any order, partial signing allowed for the others). */
export async function signWith(tx: Transaction, signers: KeyPairSigner[]) {
  return signTransaction(
    signers.map((s) => s.keyPair),
    tx,
  ) as Promise<Transaction>;
}

/** Sends a fully signed transaction and waits until it is confirmed (or fails). Returns the signature. */
export async function sendAndConfirm(rpc: Rpc, tx: Transaction, opts: { timeoutMs?: number; skipPreflight?: boolean } = {}) {
  const wire = getBase64EncodedWireTransaction(tx);
  const sig = await rpc
    .sendTransaction(wire, { encoding: "base64", skipPreflight: opts.skipPreflight ?? false, preflightCommitment: "confirmed" })
    .send();
  const until = Date.now() + (opts.timeoutMs ?? 60_000);
  while (Date.now() < until) {
    const { value } = await rpc.getSignatureStatuses([sig]).send();
    const s = value[0];
    if (s?.err)
      throw new Error(`transaction ${sig} failed: ${JSON.stringify(s.err, (_, v) => (typeof v === "bigint" ? Number(v) : v))}`);
    if (s && (s.confirmationStatus === "confirmed" || s.confirmationStatus === "finalized")) return sig;
    await new Promise((r) => setTimeout(r, 400));
  }
  throw new Error(`transaction ${sig} was not confirmed in time`);
}

/** Build, sign with every key pair given (the first pays), send, confirm. */
export async function send(
  rpc: Rpc,
  ixs: Instruction[],
  signers: KeyPairSigner[],
  opts?: { timeoutMs?: number; skipPreflight?: boolean },
) {
  const tx = await buildTransaction(rpc, signers[0]!.address, ixs);
  return sendAndConfirm(rpc, await signWith(tx, signers), opts);
}

export type { TransactionSigner };
