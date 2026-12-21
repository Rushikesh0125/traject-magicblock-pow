# Traject line markets on MagicBlock

**Don't guess up or down. Draw where it goes.**

[Traject](https://traject.markets) is a new way to trade and predict on Solana: you draw a line on the price chart, and
the line becomes a trade or a prediction. This repo is the prediction side: draw-the-line markets that run on chain
in a [MagicBlock](https://magicblock.gg) Ephemeral Rollup.

You draw the price path of SOL, BTC or ETH for the next 5 minutes, 1 hour or 4 hours and stake test USDC on it. When
the time is up, every line is scored on how closely it followed the real price. Lines closer than the median share
the losers' stakes.

- **Live demo (test money):** https://easyperp-devnet.jadhav-rushikesh-ggl.workers.dev/#predict
- **Program (Solana devnet):** [`9MmviEbDG2ueaA54Nd1zQykJUxfpXaLg5Q3ygpZzJwZ7`](https://explorer.solana.com/address/9MmviEbDG2ueaA54Nd1zQykJUxfpXaLg5Q3ygpZzJwZ7?cluster=devnet)
- **Status:** devnet only, test USDC, not audited.

## What MagicBlock does here

| MagicBlock piece | How it's used | Where |
|---|---|---|
| **Ephemeral Rollup** | Every market and every player's drawings are delegated once. Entering, recording prices, scoring and paying all run in the rollup. | [`lib.rs`](onchain/line-markets/programs/line_markets/src/lib.rs) |
| **Real-time price oracle** | A line is scored against the whole price path, so the program itself reads the live feed and stores a point at each bar. | `record` in [`lib.rs`](onchain/line-markets/programs/line_markets/src/lib.rs) |
| **Ephemeral SPL Token** | Stakes and payouts are real token transfers inside the rollup, between players' accounts and the program's bank. | [`etoken.rs`](onchain/line-markets/programs/line_markets/src/etoken.rs), [`ops.ts`](packages/linemarkets/src/ops.ts) |

Why it matters: a 5-minute market needs many small transactions (entries, redraws, a price each minute, a score and a
payout per player). In our devnet run, entries confirmed in 370–700 ms.

## How a market runs

| Step | Instruction | Layer | Who sends it |
|---|---|---|---|
| Set up once | `init_config`, then `init_round` + `delegate_round` for 27 reusable slots | Solana | admin |
| A wallet joins | `init_player` + `delegate_player`, then a test USDC deposit | Solana | server pays; the wallet signs the deposit |
| Enter or redraw | `enter` | rollup | the player's wallet |
| Each bar | `record`: the oracle price, accepted only within half a bar of its time | rollup | anyone |
| After the end | `score` per player, `finalize`, `pay` per player | rollup | anyone |

- **Slots:** three reusable accounts per coin and length. A market uses slot `(start / length) mod 3`, so the open,
  running and paying-out markets never collide, and nothing is created per market.
- **Scoring:** integer maths in [`math.rs`](onchain/line-markets/programs/line_markets/src/math.rs), with the same rules
  in TypeScript in [`predict.ts`](packages/core/src/predict.ts). Below the median loses the stake, on it gets the stake
  back, above it shares the losers' money by stake × (accuracy − median)².
- **Fee:** 5% of the pot, never more than the losers put in, so a winner never gets back less than their stake.
- **Refunds:** fewer than 2 players, no start price, or under ¾ of the prices recorded.
- **Limits:** 64 players a market, 64 points a line, 12 open lines per wallet, $1–$500 a market.

### A real run

One 5-minute SOL market on devnet, three test wallets, $10 each (`devnet-e2e.ts`):

| Line | Accuracy (median 61.7) | Got back |
|---|---|---|
| Up 0.2% | 78.6 | $18.50 |
| Flat | 61.7 | $10.00 |
| Down 0.2% | 47.6 | $0.00 |

Two players are enough. One 5-minute ETH market, two test wallets, $10 each (`devnet-e2e.ts ETH 2`):

| Line | Accuracy (median 77.55) | Got back |
|---|---|---|
| Flat | 87.7 | $19.00 |
| Up 0.2% | 67.4 | $0.00 |

## What's in the repo

| Path | What it is |
|---|---|
| `onchain/line-markets` | The Anchor program |
| `packages/linemarkets` | Typed client, onboarding, entry and crank code, devnet setup and end-to-end scripts |
| `packages/core` | The market rules in TypeScript, with tests |

## Run it

Needs Node 22+, pnpm, Rust, the Solana CLI and (only to regenerate the IDL) Anchor 1.0.2.

```sh
pnpm install
pnpm test
pnpm typecheck
cargo test --manifest-path onchain/line-markets/programs/line_markets/Cargo.toml --lib
```

Build the program (devnet accepts only SBPFv3 for new programs, which platform tools v1.57 produce):

```sh
cd onchain/line-markets
cargo build-sbf --manifest-path programs/line_markets/Cargo.toml --tools-version v1.57
```

To run your own copy on devnet:

1. Make an admin key at `onchain/line-markets/.secrets/devnet-admin.json` (git-ignored; devnet only) and fund it:
   `solana airdrop 1 -k <key> --url https://rpc.magicblock.app/devnet`.
2. Make a program key and put its address in `declare_id!` and `Anchor.toml`. Build and deploy with `solana program deploy`.
3. Refresh the client: `anchor idl build -p line_markets -o target/idl/line_markets.json`, copy it to
   `packages/linemarkets/src/line_markets.idl.json`, then `pnpm codegen` and
   `pnpm --filter @easyperp/linemarkets exec tsx scripts/round-table.ts` (the market addresses).
4. Set `packages/linemarkets/src/devnet.json` to `{}` so setup creates your own test USDC, then `pnpm devnet:setup`.
5. `pnpm devnet:e2e` plays a full 5-minute market with three test wallets (up to about 11 minutes). Add `ETH 2` for a
   two-player ETH market.

## Not done yet

- **Session keys:** each entry is one wallet approval. MagicBlock session keys would remove it.
- **Scheduled cranks:** our server sends `record`, `score`, `finalize` and `pay`, although anyone may. A missed price is
  skipped, not guessed.
- **Withdrawals:** the app can't move test USDC back out of the rollup yet. A player who undelegated their token
  account before being paid could hold up that slot.
- **Fees** stay in the program's bank; there's no instruction to move them.

## Credits

`etoken.rs` is adapted from MagicBlock's binary-prediction example in
[magicblock-engine-examples](https://github.com/magicblock-labs/magicblock-engine-examples) (MIT, © 2024 MagicBlock Pte. Ltd.).
