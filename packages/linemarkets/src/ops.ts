/* What the app's server does with the line markets program: onboard a wallet (test USDC, drawing book, deposit
   into the ER), build an entry for the player to sign, and crank every market (record prices, score, finalize, pay).
   Every crank instruction is permissionless; the server's devnet key only pays fees and mints test USDC. */

import type { LineShape, PredictSym } from "@easyperp/core";
import { delegateSpl } from "@magicblock-labs/ephemeral-rollups-kit";
import {
  type Address,
  fetchEncodedAccount,
  fetchEncodedAccounts,
  type Instruction,
  type KeyPairSigner,
  type TransactionSigner,
} from "@solana/kit";
import { getSetComputeUnitLimitInstruction } from "@solana-program/compute-budget";
import {
  getCreateAssociatedTokenIdempotentInstructionAsync,
  getMintToInstruction,
  TOKEN_PROGRAM_ADDRESS,
} from "@solana-program/token";
import {
  bankAddress,
  chainMarketsAt,
  configAddress,
  decodePlayer,
  encodeShape,
  getDelegatePlayerInstructionAsync,
  getEnterInstruction,
  getFinalizeInstruction,
  getInitPlayerInstructionAsync,
  getPayInstruction,
  getRecordInstruction,
  getScoreInstruction,
  LM,
  LM_DEVNET,
  LM_FEEDS,
  LM_SYMS,
  lmBarSec,
  lmPathPoints,
  playerAddress,
  readRound,
  roundAddress,
  SEAT_PAID,
  SEAT_SCORED,
  STATUS,
  slotOf,
  tokenAccount,
} from "./index";
import { type Rpc, send } from "./send";

const cu = (units: number) => getSetComputeUnitLimitInstruction({ units }) as Instruction;
const DELEGATION_PROGRAM = "DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh";

/* ---------- onboarding (Solana devnet) ---------- */

/** Has this wallet a drawing book in the ER yet? */
export async function isOnboarded(base: Rpc, user: Address) {
  const a = await fetchEncodedAccount(base, await playerAddress(user));
  return a.exists && a.programAddress === DELEGATION_PROGRAM;
}

/** Instructions the server signs alone: the wallet's token account, `amount` test USDC minted into it, and (first
 *  time) its drawing book, made and moved into the ER. */
export async function grantIxs(base: Rpc, admin: KeyPairSigner, user: Address, mint: Address, amount: bigint) {
  const ata = await tokenAccount(user, mint);
  const ixs: Instruction[] = [
    cu(400_000),
    (await getCreateAssociatedTokenIdempotentInstructionAsync({ payer: admin, owner: user, mint })) as Instruction,
    getMintToInstruction({ mint, token: ata, mintAuthority: admin, amount }) as Instruction,
  ];
  const player = await playerAddress(user);
  const book = await fetchEncodedAccount(base, player);
  if (!book.exists) ixs.push((await getInitPlayerInstructionAsync({ payer: admin, user, player })) as Instruction);
  if (!book.exists || book.programAddress !== DELEGATION_PROGRAM)
    ixs.push((await getDelegatePlayerInstructionAsync({ payer: admin, user, player })) as Instruction);
  return ixs;
}

/** Instructions that move `amount` of the wallet's test USDC into the ER (the wallet must sign; the server pays).
 *  The first deposit creates and delegates the wallet's ephemeral token account. */
export async function depositIxs(base: Rpc, admin: Address, user: Address, mint: Address, amount: bigint) {
  const [eata] = await (await import("@magicblock-labs/ephemeral-rollups-kit")).deriveEphemeralAta(user, mint);
  const first = !(await fetchEncodedAccount(base, eata)).exists;
  return (await delegateSpl(user, mint, amount, {
    payer: admin,
    validator: LM_DEVNET.validator,
    idempotent: !first,
    initIfMissing: first,
    initVaultIfMissing: false,
  })) as Instruction[];
}

/* ---------- playing (ER) ---------- */

/** The `enter` instruction for a drawing; the player signs it. `amount` 0 redraws without adding money. */
export async function enterIx(
  user: TransactionSigner,
  mint: Address,
  sym: PredictSym,
  len: number,
  startSec: number,
  amount: bigint,
  shape: LineShape,
) {
  const { t, d } = encodeShape(shape);
  return getEnterInstruction({
    user,
    config: await configAddress(),
    round: roundAddress(sym, len, slotOf(startSec, len)),
    player: await playerAddress(user.address),
    userAta: await tokenAccount(user.address, mint),
    bank: await bankAddress(mint),
    startAt: startSec,
    amount,
    t,
    d,
  }) as Instruction;
}

/* ---------- reading ---------- */

async function readRounds(er: Rpc, addrs: Address[]) {
  const accts = await fetchEncodedAccounts(er, addrs);
  return accts.flatMap((a) => (a.exists && a.data.length >= 3632 ? [{ address: a.address, ...readRound(a.data) }] : []));
}
/** Every market slot for a coin and length, decoded (missing ones skipped). */
export const loadRounds = (er: Rpc, sym: PredictSym, len: number) =>
  readRounds(
    er,
    [0, 1, 2].map((s) => roundAddress(sym, len, s)),
  );
export type RoundView = Awaited<ReturnType<typeof loadRounds>>[number];

/** Every market slot of every coin and length (27 accounts, one request). */
export const loadAllRounds = (er: Rpc) =>
  readRounds(
    er,
    LM_SYMS.flatMap((sym) => LM.lens.flatMap((len) => [0, 1, 2].map((s) => roundAddress(sym, len, s)))),
  );

/** The market with this start in its slot, if it has been opened. */
export const roundFor = (rounds: RoundView[], startSec: number) => rounds.find((r) => Number(r.startAt) === startSec) ?? null;

/** A wallet's ER token balance (micro-dollars), or null before its first deposit. */
export async function erBalance(er: Rpc, user: Address, mint: Address) {
  const { value } = await er
    .getTokenAccountBalance(await tokenAccount(user, mint))
    .send()
    .catch(() => ({ value: null }));
  return value ? BigInt(value.amount) : null;
}

/** A wallet's drawings, decoded. */
export async function loadPlayer(er: Rpc, user: Address) {
  const p = decodePlayer(await fetchEncodedAccount(er, await playerAddress(user)));
  return p.exists ? p.data : null;
}

/* ---------- the crank (ER) ---------- */

const scoringAt = (r: RoundView) => Number(r.startAt) + r.len * 60 + lmBarSec(r.len) / 2;

/** What a market needs next, given the time: a price recorded, drawings scored, the result worked out, payouts. */
export async function crankIxs(r: RoundView, mint: Address, nowSec: number) {
  const out: Instruction[][] = [];
  const start = Number(r.startAt);
  const sym = LM_SYMS[r.sym]!;
  const seats = r.seats.slice(0, r.players);
  if (r.status === STATUS.open && start > 0) {
    if (nowSec < scoringAt(r)) {
      const g = lmBarSec(r.len);
      const k = Math.floor((nowSec - start) / g);
      if (k >= 0 && k <= lmPathPoints(r.len) && nowSec < start + k * g + g / 2 && r.path[k] === 0n)
        out.push([getRecordInstruction({ round: r.address, feed: LM_FEEDS[sym] }) as Instruction]);
      return out;
    }
    const unscored = seats.filter((s) => !(s.flags & SEAT_SCORED));
    for (let i = 0; i < unscored.length; i += 6) {
      const batch = await Promise.all(
        unscored
          .slice(i, i + 6)
          .map(async (s) => getScoreInstruction({ round: r.address, player: await playerAddress(s.user) }) as Instruction),
      );
      out.push([cu(1_000_000), ...batch]);
    }
    out.push([getFinalizeInstruction({ config: await configAddress(), round: r.address }) as Instruction]);
    return out;
  }
  if (r.status === STATUS.final) {
    const unpaid = seats.filter((s) => !(s.flags & SEAT_PAID));
    const [config, bank] = [await configAddress(), await bankAddress(mint)];
    for (let i = 0; i < unpaid.length; i += 4) {
      const batch = await Promise.all(
        unpaid.slice(i, i + 4).map(
          async (s) =>
            getPayInstruction({
              config,
              round: r.address,
              player: await playerAddress(s.user),
              userAta: await tokenAccount(s.user, mint),
              bank,
            }) as Instruction,
        ),
      );
      out.push([cu(600_000), ...batch]);
    }
  }
  return out;
}

/** One pass over these markets: sends whatever each needs, several markets at a time. Failures are logged and retried
 *  next pass (a record sent a moment early, a market another crank just moved on). */
export async function crankRounds(
  er: Rpc,
  payer: KeyPairSigner,
  mint: Address,
  rounds: RoundView[],
  nowSec = Math.floor(Date.now() / 1000),
  log = console.log,
) {
  let sent = 0;
  await Promise.all(
    rounds.map(async (r) => {
      for (const ixs of await crankIxs(r, mint, nowSec)) {
        try {
          await send(er, ixs, [payer], { timeoutMs: 20_000 });
          sent++;
        } catch (e) {
          log(`crank ${LM_SYMS[r.sym]}-${r.len} ${Number(r.startAt)}: ${(e as Error).message.slice(0, 200)}`);
        }
      }
    }),
  );
  return sent;
}

/** One pass over every market. */
export const crankAll = async (er: Rpc, payer: KeyPairSigner, mint: Address, nowSec?: number, log = console.log) =>
  crankRounds(er, payer, mint, await loadAllRounds(er), nowSec, log);

export { chainMarketsAt, TOKEN_PROGRAM_ADDRESS };
