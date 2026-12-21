/* Writes src/rounds.json: the address of every market slot (coin × length × slot), worked out from the program id.
   Run after changing the program id, the coins or the lengths: pnpm --filter @easyperp/linemarkets exec tsx scripts/round-table.ts */
import { writeFileSync } from "node:fs";
import { getProgramDerivedAddress } from "@solana/kit";
import { LINE_MARKETS_PROGRAM_ADDRESS } from "../src/generated";

const table: Record<string, string[]> = {};
for (const [i, sym] of ["SOL", "BTC", "ETH"].entries())
  for (const len of [5, 60, 240])
    table[`${sym}-${len}`] = await Promise.all(
      [0, 1, 2].map(async (slot) => {
        const seeds = [new TextEncoder().encode("round"), new Uint8Array([i]), new Uint8Array([len & 255, len >> 8]), new Uint8Array([slot])];
        return (await getProgramDerivedAddress({ programAddress: LINE_MARKETS_PROGRAM_ADDRESS, seeds }))[0];
      }),
    );
writeFileSync(new URL("../src/rounds.json", import.meta.url), `${JSON.stringify(table, null, 2)}\n`);
