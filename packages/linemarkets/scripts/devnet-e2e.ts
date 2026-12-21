/* End-to-end run of one 5-minute market on MagicBlock devnet, with two or three test wallets:
   onboard (test USDC + drawing book + deposit into the ER), enter three different drawings, crank (record the live
   price every minute, then score, finalize, pay) and print what each wallet got back.
   Run: pnpm --filter @easyperp/linemarkets exec tsx scripts/devnet-e2e.ts [SOL|BTC|ETH] [2|3]   (default SOL, 3; takes up to ~11 minutes) */
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { generateKeyPairSync } from "node:crypto";
import { address, createKeyPairSignerFromBytes, createSolanaRpc, type KeyPairSigner } from "@solana/kit";
import type { LineShape, PredictSym } from "@easyperp/core";
import { chainMarketsAt, LM_DEVNET, roundPath, STATUS } from "../src/index";
import { crankAll, depositIxs, enterIx, erBalance, grantIxs, isOnboarded, loadRounds, roundFor } from "../src/ops";
import { send } from "../src/send";
import dep from "../src/devnet.json";

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const secrets = here("../../../onchain/line-markets/.secrets/");
const admin = await createKeyPairSignerFromBytes(new Uint8Array(JSON.parse(readFileSync(`${secrets}devnet-admin.json`, "utf8"))));
const base = createSolanaRpc(LM_DEVNET.base);
const er = createSolanaRpc(LM_DEVNET.er);
const mint = address(dep.mint);
const USD = 1_000_000n;
const log = (...a: unknown[]) => console.log(new Date().toISOString().slice(11, 19), ...a);

// Three reusable test wallets (64-byte secret keys, devnet only).
async function wallets(): Promise<KeyPairSigner[]> {
  const path = `${secrets}devnet-players.json`;
  if (!existsSync(path)) {
    const keys = [0, 1, 2].map(() => {
      const jwk = generateKeyPairSync("ed25519").privateKey.export({ format: "jwk" });
      return [...Buffer.from(jwk.d!, "base64url"), ...Buffer.from(jwk.x!, "base64url")];
    });
    writeFileSync(path, JSON.stringify(keys));
  }
  const keys = JSON.parse(readFileSync(path, "utf8")) as number[][];
  return Promise.all(keys.map((b) => createKeyPairSignerFromBytes(new Uint8Array(b))));
}

const sym = (process.argv[2] ?? "SOL") as PredictSym;
const players = (await wallets()).slice(0, Number(process.argv[3] ?? 3));
const len = 5;
const drawings: LineShape[] = [
  [{ t: 0, r: 1 }, { t: 5, r: 1 }], // flat
  [{ t: 0, r: 1 }, { t: 5, r: 1.002 }], // up 0.2%
  [{ t: 0, r: 1 }, { t: 5, r: 0.998 }], // down 0.2%
];

// 1. Onboard: $100 test USDC each, drawing book, deposit $50 into the ER.
for (const p of players) {
  if (!(await isOnboarded(base, p.address)) || ((await erBalance(er, p.address, mint)) ?? 0n) < 10n * USD) {
    log("onboard", p.address);
    log(" grant", await send(base, await grantIxs(base, admin, p.address, mint, 100n * USD), [admin]));
    log(" deposit", await send(base, await depositIxs(base, admin.address, p.address, mint, 50n * USD), [admin, p]));
  }
}
for (let i = 0; i < 30; i++) {
  const bals = await Promise.all(players.map((p) => erBalance(er, p.address, mint)));
  if (bals.every((b) => (b ?? 0n) >= 10n * USD)) break;
  await new Promise((r) => setTimeout(r, 2000));
}
const before = await Promise.all(players.map((p) => erBalance(er, p.address, mint)));
log("ER balances", before.map((b) => Number(b ?? 0n) / 1e6));

// 2. Enter the next 5-minute market (wait for the next one if this one is about to lock).
let now = Math.floor(Date.now() / 1000);
const { open } = chainMarketsAt(len, now);
log("market starts", new Date(open * 1000).toISOString(), "in", open - now, "s");
for (const [i, p] of players.entries()) {
  const t0 = Date.now();
  const sig = await send(er, [await enterIx(p, mint, sym, len, open, 10n * USD, drawings[i]!)], [admin, p]);
  log(`enter #${i}`, `${Date.now() - t0} ms`, sig.slice(0, 16));
}

// 3. Crank until every wallet is paid.
for (;;) {
  now = Math.floor(Date.now() / 1000);
  await crankAll(er, admin, mint, now, (m) => log(m));
  const r = roundFor(await loadRounds(er, sym, len), open);
  if (r) {
    const p = roundPath(r);
    log(`status ${r.status} recorded ${r.recorded} scored ${r.scored} paid ${r.paid}/${r.players}`, p ? `start $${p.start.toFixed(3)} last r ${p.path.at(-1)!.r.toFixed(5)}` : "");
    if (r.status === STATUS.done) {
      log("outcome", r.outcome === 1 ? "settled" : "refund", "pot", Number(r.pot) / 1e6, "fee", Number(r.fee) / 1e6, "median", r.med2 / 20);
      r.seats.slice(0, r.players).forEach((s, i) => log(` seat ${i} acc ${s.acc / 10} stake ${Number(s.amount) / 1e6}`));
      break;
    }
  }
  await new Promise((res) => setTimeout(res, 5000));
}
const after = await Promise.all(players.map((p) => erBalance(er, p.address, mint)));
players.forEach((p, i) => log(`wallet ${i}`, `${Number(before[i] ?? 0n) / 1e6} → ${Number(after[i] ?? 0n) / 1e6}`));
