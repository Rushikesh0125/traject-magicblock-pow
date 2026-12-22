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

## Submission

> The live app and the deployed program run a newer version than the code in this repo: 1, 3 and 5-minute rounds,
> a price every 5 seconds, and up to 3 lines per player, each with its own amount.

### Pitch

**Traject: draw where the price goes.**

Prediction markets today ask one yes/no question: "Will SOL be above $150 at 5 pm?" Traject asks for the whole path.
You drag a line across the chart for the next 1, 3 or 5 minutes. When the round ends, every line is scored on how close
it stayed to the real price the whole way. Lines closer than the middle player win the money of the lines further away
(5% fee, never more than the losers put in). Up to 3 lines per round, each with its own amount.

**Why it needs MagicBlock.** A path game only works if the real path is recorded on chain, often, and cheaply:

- **Ephemeral Rollups.** Every market and every player's drawing book is delegated to MagicBlock's devnet ER. Entering,
  redrawing, recording prices, scoring, settling and paying are all ER transactions: free and confirmed in a few hundred
  milliseconds. A 1-minute round records 12 prices, a 5-minute round 60, which would be slow and costly on the base layer.
- **Real-time price oracle.** The program reads MagicBlock's Pyth Lazer price feeds on the ER (updated every 50–200 ms)
  and writes the price into the market every 5 seconds. It checks the feed's address, owner and layout and only takes a
  fresh price, so nobody can pick a convenient one.
- **Scoring on chain.** The program scores every line against that recorded path, works out the middle, the fee and
  every payout in integers. Payouts plus fee equal the pot exactly, and anyone can send the steps (record, score,
  finalize, pay).
- **The browser streams the same feed.** The app subscribes to the oracle account over the ER's WebSocket, so the price
  line on screen is the price that scores you.


### Demo (about 2 minutes)

1. **0:00** Open the app. "Draw where the price goes: closer than the middle wins." Point at the green "Real time" dot:
   the price is streamed from MagicBlock's oracle.
2. **0:15** Pick SOL, 1 min. Tap "Get test USDC" (minted on devnet and deposited into the ER).
3. **0:30** Drag a line across the drawing area, pick $5, "Place line". It confirms in under a second: "You're in!"
4. **0:45** "Add a new line" with $1 and a different shape, to show several lines with their own amounts.
5. **1:00** 5, 4, 3, 2, 1: the round starts. The price moves smoothly against your lines, the leading line glows green
   on the chart and on the leaderboard, and "If it ended now" shows what you would get back.
6. **1:45** The round ends: the result card shows won or lost and your rank, seconds after the end.
7. **1:55** Open the explorer links below: the same market's enter, record, score, finalize and pay transactions on the ER.

### Explorer links (integration proof)

Program, deployed on Solana devnet:
https://explorer.solana.com/address/9MmviEbDG2ueaA54Nd1zQykJUxfpXaLg5Q3ygpZzJwZ7?cluster=devnet

One market from start to payout: SOL, 5 minutes, 7 lines, $23 pot, settled. All on MagicBlock's devnet ER
(Explorer set to the ER's address):

| Step | Transaction |
| --- | --- |
| A player places a line (`enter_line`) | https://explorer.solana.com/tx/ZfVotw8oZwRcB9XpXXwMShcvU2Atd38FwSMA3WxUYetAkoHegX9B9WX92ycn9QxyAWRq2RS2oTuzEBh7cc5HnQP?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app |
| The oracle price is written in (`record`) | https://explorer.solana.com/tx/2t9QrMSBD7KcHTYNZz8EKTCmYAV681MmP8ASqmJaqLX1sWZYj3yUui3ye2Ei5Akivx4yxkep9Xfu3apGpCNv8uuf?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app |
| Lines are scored (`score`) | https://explorer.solana.com/tx/2oua8XpD5cWs5N6zyxyhSo7jEnHcSy7P7KTc19YEi2JkmpCNxgMwDNvHQ3kFLwjxEHjhN8kFY4embqHzudkWPimd?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app |
| Middle, fee and payouts worked out (`finalize`) | https://explorer.solana.com/tx/3ytHy9aV3teUya5DNfiWycuyYD4XagDmCbKmUtoz5E2Y1B3tMZCweQbYG1szY7eH9RUnv4dykz2k1WfaWivwhQnK?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app |
| Winners paid (`pay`) | https://explorer.solana.com/tx/uhxFEcE1DJdxqZoSdQx3RDf69dX3KLt8ZuDNEmJ8nkR48yvJ2bGNswzfuYu8H3k1kHRET7jEG4q9jGcrssQS1Bg?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app |

That market's account on the ER:
https://explorer.solana.com/address/A4dj1QCAupt2q5iuZKrojyzbQTPgeUMfnM4WXmt9rw61?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app

Its delegation to the ER, on Solana devnet:
https://explorer.solana.com/tx/4i6LiTspD5oPFFhUHyFBo9S7cCG3698RaQ2LNVTVU9UkCkeckbRgrK4jBXt1fZN37pcLUoppgmfCRUp7K98AYhRm?cluster=devnet

A 1-minute market with all 12 prices recorded, 5 seconds apart:
https://explorer.solana.com/address/CnLFydn67hNjCB5WBoZQ2gseRRHroScKHVgJyEU7NFB4?cluster=custom&customUrl=https%3A%2F%2Fdevnet-as.magicblock.app

### On-chain addresses

| What | Address |
| --- | --- |
| Line markets program (devnet) | `9MmviEbDG2ueaA54Nd1zQykJUxfpXaLg5Q3ygpZzJwZ7` |
| Config | `2w5B95pgUZhFNNBJJKKqjoEHuxNWV9GwsgFcSVa7Lhmy` |
| Bank (holds every stake) | `HDDaVrRQiforNxbNyEprLdqjpNbstdw1wP2otYhcejcM` |
| Test USDC mint | `49dLu26oTqvUDVa7Ut5jiuBQcnYoj9zVs4WakJAtsXxG` |
| ER validator (Asia) | `MAS1Dt9qreoRMQ14YQuhg8UTZMMzDdKhmkZMECCzk57` |
| MagicBlock price oracle program | `PriCems5tHihc6UDXDjzjeawomAwBduWMGAi8ZUjppd` |
| SOL price feed | `ENYwebBThHzmzwPLAQvCucUTsjyfBSZdD9ViXksS4jPu` |
| BTC price feed | `71wtTRDY8Gxgw56bXFt2oc6qeAbTxzStdNiC425Z51sr` |
| ETH price feed | `5vaYr1hpv8yrSpu8w3K95x22byYxUJCCNCSYJtqVWPvG` |
| ER endpoint | `https://devnet-as.magicblock.app` |

Market accounts: 45 reusable slots (3 coins × 5 lengths × 3), listed in `packages/linemarkets/src/rounds.json`.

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
