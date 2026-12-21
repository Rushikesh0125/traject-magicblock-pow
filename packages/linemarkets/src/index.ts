/* Traject draw-the-line markets on MagicBlock Ephemeral Rollups (devnet): the generated Codama client for
   onchain/line-markets plus addresses, the market schedule and drawing conversion. The rules mirror
   packages/core/src/predict.ts; the program re-checks everything. */
import type { LineShape, PredictSym } from "@easyperp/core";
import { type Address, address, getAddressEncoder, getProgramDerivedAddress } from "@solana/kit";
import { findAssociatedTokenPda, TOKEN_PROGRAM_ADDRESS } from "@solana-program/token";
import { findConfigPda, findPlayerPda, LINE_MARKETS_PROGRAM_ADDRESS, type Round } from "./generated";

export * from "./generated";

export const LM_PROGRAM = LINE_MARKETS_PROGRAM_ADDRESS;

/** MagicBlock devnet: Solana devnet for setup and deposits, the Asia ER for play (the validator every account is
 *  delegated to). */
export const LM_DEVNET = {
  base: "https://rpc.magicblock.app/devnet",
  er: "https://devnet-as.magicblock.app",
  erWs: "wss://devnet-as.magicblock.app",
  validator: address("MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57"),
} as const;

/** Coins by the program's index, and MagicBlock's price-feed accounts for them (Pyth Lazer, exponent −8). */
export const LM_SYMS = ["SOL", "BTC", "ETH"] as const satisfies readonly PredictSym[];
export const LM_FEEDS: Record<PredictSym, Address> = {
  SOL: address("ENYwebBThHzmzwPLAQvCucUTsjyfBSZdD9ViXksS4jPu"),
  BTC: address("71wtTRDY8Gxgw56bXFt2oc6qeAbTxzStdNiC425Z51sr"),
  ETH: address("5vaYr1hpv8yrSpu8w3K95x22byYxUJCCNCSYJtqVWPvG"),
};
export const symIndex = (s: PredictSym) => LM_SYMS.indexOf(s);

/** Mirrors of the program's constants. */
export const LM = {
  lens: [5, 60, 240] as const,
  lockSec: 5,
  minStake: 1_000_000,
  maxStake: 500_000_000,
  minPlayers: 3,
  maxPlayers: 64,
  maxPoints: 64,
  /** Test USDC has 6 decimals, like USDC: amounts are micro-dollars, as in @easyperp/core. */
  decimals: 6,
} as const;
export const STATUS = { empty: 0, open: 1, final: 2, done: 3 } as const;
export const OUTCOME = { none: 0, settled: 1, refund: 2 } as const;
export const SEAT_SCORED = 1;
export const SEAT_PAID = 2;

/** Bar size in seconds: 1 minute, 5 minutes for the 4-hour market. */
export const lmBarSec = (len: number) => (len >= 240 ? 300 : 60);
/** Bar ends after the start: 5, 60 or 48. */
export const lmPathPoints = (len: number) => (len * 60) / lmBarSec(len);

/** Which of the three reusable slots a market starting at `startSec` lives in. */
export const slotOf = (startSec: number, len: number) => Math.floor(startSec / (len * 60)) % 3;

/** A chain market id, e.g. "C-SOL-5-1766236800" (start in unix seconds). */
export const chainMarketId = (sym: PredictSym, len: number, startSec: number) => `C-${sym}-${len}-${startSec}`;
export function parseChainMarketId(id: string) {
  const m = /^C-([A-Z]+)-(\d+)-(\d+)$/.exec(id);
  if (!m) return null;
  const sym = m[1] as PredictSym;
  const len = Number(m[2]);
  const startSec = Number(m[3]);
  if (!LM_SYMS.includes(sym as (typeof LM_SYMS)[number]) || !(LM.lens as readonly number[]).includes(len)) return null;
  if (startSec % (len * 60) !== 0) return null;
  return { sym, len, startSec };
}

/** The market you can join (starts at the next boundary; the next one in the last seconds) and the one running. */
export function chainMarketsAt(len: number, nowSec: number) {
  const step = len * 60;
  const running = Math.floor(nowSec / step) * step;
  let open = running + step;
  if (nowSec >= open - LM.lockSec) open += step;
  return { open, running };
}

export async function findRoundPda(sym: PredictSym, len: number, slot: number) {
  const lenBytes = new Uint8Array(2);
  new DataView(lenBytes.buffer).setUint16(0, len, true);
  const [pda] = await getProgramDerivedAddress({
    programAddress: LM_PROGRAM,
    seeds: [new TextEncoder().encode("round"), new Uint8Array([symIndex(sym)]), lenBytes, new Uint8Array([slot])],
  });
  return pda;
}

export async function configAddress() {
  const [pda] = await findConfigPda();
  return pda;
}
export async function playerAddress(user: Address) {
  const [pda] = await findPlayerPda({ user });
  return pda;
}
/** A wallet's test-USDC token account (the same address on Solana and, once deposited, on the ER). */
export async function tokenAccount(owner: Address, mint: Address) {
  const [ata] = await findAssociatedTokenPda({ owner, mint, tokenProgram: TOKEN_PROGRAM_ADDRESS });
  return ata;
}
/** The bank: the Config PDA's token account, which holds every stake. */
export async function bankAddress(mint: Address) {
  return tokenAccount(await configAddress(), mint);
}

/** A drawing in the program's units: t in hundredths of a minute, d in millionths from the start price. Longer
 *  drawings are thinned to 64 points (always keeping the first and the last). */
export function encodeShape(shape: LineShape) {
  let pts = shape.map((q) => ({ t: Math.round(q.t * 100), d: Math.round((q.r - 1) * 1e6) }));
  if (pts.length > LM.maxPoints) {
    const n = LM.maxPoints;
    pts = Array.from({ length: n }, (_, i) => pts[Math.round((i * (pts.length - 1)) / (n - 1))]!);
  }
  const t: number[] = [];
  const d: number[] = [];
  for (const q of pts) {
    if (t.length && q.t <= t[t.length - 1]!) continue;
    t.push(q.t);
    d.push(q.d);
  }
  t[0] = 0;
  d[0] = 0;
  return { t, d };
}
export function decodeShape(t: readonly number[], d: readonly number[], n: number): LineShape {
  return Array.from({ length: n }, (_, i) => ({ t: t[i]! / 100, r: 1 + d[i]! / 1e6 }));
}

/** The real path so far as a drawing-shaped line ({0, 1}, then each recorded bar end), and the start price in
 *  dollars. Null before the start price is in. */
export function roundPath(r: Pick<Round, "path" | "len">) {
  const start = Number(r.path[0] ?? 0n);
  if (!start) return null;
  const g = lmBarSec(r.len);
  const path: LineShape = [{ t: 0, r: 1 }];
  for (let k = 1; k < r.path.length && k <= lmPathPoints(r.len); k++) {
    const p = Number(r.path[k]!);
    if (p > 0) path.push({ t: (k * g) / 60, r: p / start });
  }
  return { start: start / 1e8, path };
}

export const addressBytes = (a: Address) => getAddressEncoder().encode(a);
