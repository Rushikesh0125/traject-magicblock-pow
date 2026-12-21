/* Traject draw-the-line markets on MagicBlock Ephemeral Rollups (devnet): the generated Codama client for
   onchain/line-markets plus addresses, the market schedule and drawing conversion. The rules mirror
   packages/core/src/predict.ts; the program re-checks everything. */
import type { LineShape, PredictSym } from "@easyperp/core";
import { type Address, address, getAddressDecoder, getAddressEncoder, getProgramDerivedAddress } from "@solana/kit";
import { findAssociatedTokenPda, TOKEN_PROGRAM_ADDRESS } from "@solana-program/token";
import { findConfigPda, findPlayerPda, LINE_MARKETS_PROGRAM_ADDRESS, type Round } from "./generated";
import roundTable from "./rounds.json";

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
  minPlayers: 2,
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

/** The same address from a fixed table: working one out takes real processing time, and the server reads all 27
 *  over and over. scripts/round-table.ts writes the table; a test checks it. */
export const roundAddress = (sym: PredictSym, len: number, slot: number) =>
  (roundTable as Record<string, string[]>)[`${sym}-${len}`]![slot] as Address;

/** Remembers worked-out addresses, for the same reason. */
const known = new Map<string, Promise<Address>>();
function remember(key: string, find: () => Promise<Address>) {
  const hit = known.get(key);
  if (hit) return hit;
  if (known.size > 2000) known.clear();
  const p = find();
  known.set(key, p);
  p.catch(() => known.delete(key));
  return p;
}

export const configAddress = () => remember("config", async () => (await findConfigPda())[0]);
export const playerAddress = (user: Address) => remember(`player ${user}`, async () => (await findPlayerPda({ user }))[0]);
/** A wallet's test-USDC token account (the same address on Solana and, once deposited, on the ER). */
export const tokenAccount = (owner: Address, mint: Address) =>
  remember(
    `token ${owner} ${mint}`,
    async () => (await findAssociatedTokenPda({ owner, mint, tokenProgram: TOKEN_PROGRAM_ADDRESS }))[0],
  );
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

const view = (b: Uint8Array | ReadonlyBytes) => new DataView(b.buffer as ArrayBuffer, b.byteOffset, b.byteLength);
type ReadonlyBytes = { readonly buffer: ArrayBufferLike; readonly byteOffset: number; readonly byteLength: number };
const addressAt = (b: Parameters<ReturnType<typeof getAddressDecoder>["decode"]>[0], at: number) =>
  getAddressDecoder().decode(b, at);

/** A market account, reading only the seats that are taken (the generated decoder turns all 64 into addresses, which
 *  is most of its cost). Offsets follow the program's `Round`; a test compares it with the generated decoder. */
export function readRound(data: Parameters<typeof addressAt>[0]) {
  const v = view(data);
  const u64 = (at: number) => v.getBigUint64(at, true);
  const players = v.getUint8(3628);
  return {
    startAt: v.getBigInt64(8, true),
    path: Array.from({ length: 61 }, (_, k) => v.getBigInt64(16 + k * 8, true)),
    pot: u64(504),
    fee: u64(512),
    losers: u64(520),
    share: u64(528),
    totalWeight: u64(536),
    seats: Array.from({ length: players }, (_, i) => {
      const at = 544 + i * 48;
      return { user: addressAt(data, at), amount: u64(at + 32), acc: v.getUint16(at + 40, true), flags: v.getUint8(at + 42) };
    }),
    med2: v.getUint32(3616, true),
    len: v.getUint16(3620, true),
    sym: v.getUint8(3622),
    slot: v.getUint8(3623),
    status: v.getUint8(3625),
    outcome: v.getUint8(3626),
    recorded: v.getUint8(3627),
    players,
    scored: v.getUint8(3629),
    paid: v.getUint8(3630),
  };
}

/** One drawing out of a player's book: the one for this market, or null. */
export function readDrawing(data: Parameters<typeof addressAt>[0], round: Address, startSec: number): LineShape | null {
  const v = view(data);
  for (let i = 0; i < 12; i++) {
    const at = 40 + i * 432;
    if (Number(v.getBigInt64(at + 32, true)) !== startSec || addressAt(data, at) !== round) continue;
    const n = v.getUint8(at + 424);
    return Array.from({ length: n }, (_, k) => ({
      t: v.getUint16(at + 296 + k * 2, true) / 100,
      r: 1 + v.getInt32(at + 40 + k * 4, true) / 1e6,
    }));
  }
  return null;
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
