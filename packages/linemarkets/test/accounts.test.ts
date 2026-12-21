/* The quick readers in src/index.ts against the generated (complete) ones. */
import {
  decodeShape,
  encodeShape,
  findRoundPda,
  getPlayerEncoder,
  getRoundDecoder,
  getRoundEncoder,
  LM,
  LM_FEEDS,
  LM_SYMS,
  readDrawing,
  readRound,
  roundAddress,
} from "@easyperp/linemarkets";
import { describe, expect, it } from "vitest";

const users = [LM_FEEDS.SOL, LM_FEEDS.BTC];
const pad = (n: number) => new Uint8Array(n);

describe("line market accounts", () => {
  it("has the right address for every market slot", async () => {
    for (const sym of LM_SYMS)
      for (const len of LM.lens) for (const s of [0, 1, 2]) expect(roundAddress(sym, len, s)).toBe(await findRoundPda(sym, len, s));
  });

  it("reads a market like the generated decoder, with only the taken seats", () => {
    const data = getRoundEncoder().encode({
      startAt: 1_797_840_000,
      path: Array.from({ length: 61 }, (_, i) => 5_800_000_000 + i),
      pot: 11,
      fee: 12,
      losers: 13,
      share: 14,
      totalWeight: 15,
      seats: Array.from({ length: 64 }, (_, i) => ({ user: users[i % 2]!, amount: 100 + i, acc: 700 - i, flags: i % 4, pad: pad(5) })),
      med2: 100_001,
      len: 240,
      sym: 2,
      slot: 1,
      bump: 254,
      status: 2,
      outcome: 1,
      recorded: 48,
      players: 2,
      scored: 3,
      paid: 4,
      pad: pad(1),
    });
    const { discriminator, bump, pad: _p, seats, ...full } = getRoundDecoder().decode(data);
    const { seats: mine, ...quick } = readRound(data);
    expect(quick).toEqual(full);
    expect(mine).toEqual(seats.slice(0, 2).map(({ pad: _s, ...s }) => s));
  });

  it("finds one drawing in a player's book by market and start", () => {
    const shape = [
      { t: 0, r: 1 },
      { t: 2.5, r: 0.9988 },
      { t: 5, r: 1.0021 },
    ];
    const e = encodeShape(shape);
    const fill = (a: number[]) => [...a, ...Array(64 - a.length).fill(0)];
    const at = (i: number) => ({ round: users[i % 2]!, startAt: 1000 + (i >> 1), d: fill(e.d), t: fill(e.t), n: i === 5 ? 3 : 0, pad: pad(7) });
    const data = getPlayerEncoder().encode({
      user: users[0]!,
      drawings: Array.from({ length: 12 }, (_, i) => at(i)),
      bump: 255,
      pad: pad(7),
    });
    expect(readDrawing(data, users[1]!, 1002)).toEqual(decodeShape(e.t, e.d, 3));
    expect(readDrawing(data, users[1]!, 999)).toBeNull();
  });
});
