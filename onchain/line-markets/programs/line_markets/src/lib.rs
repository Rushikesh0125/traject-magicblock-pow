//! Traject draw-the-line markets on MagicBlock Ephemeral Rollups (devnet test version).
//!
//! On Solana (once): `init_config` makes the bank and moves it into the ER; `init_round` + `delegate_round` make the
//! three reusable market slots per coin and length; `init_player` + `delegate_player` make each wallet's drawing book.
//!
//! On the ER (every market): `enter` takes a drawing and a stake; `record` (anyone, every bar) writes the live price
//! from MagicBlock's oracle into the market; after the end, `score` (anyone, per player) scores each drawing against
//! that path, `finalize` (anyone) works out the median and the fee, and `pay` (anyone, per player) sends the money.
//! The rules match the play-money markets (packages/core/src/predict.ts); the maths is in `math.rs`.
use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};
use ephemeral_rollups_sdk::anchor::{delegate, ephemeral};
use ephemeral_rollups_sdk::cpi::DelegateConfig;

mod error;
pub mod math;
mod state;
mod etoken;

use error::ErrorCode;
use math::*;
pub use state::*;
use etoken::*;

declare_id!("9MmviEbDG2ueaA54Nd1zQykJUxfpXaLg5Q3ygpZzJwZ7");

pub const CONFIG_SEED: &[u8] = b"config";
pub const ROUND_SEED: &[u8] = b"round";
pub const PLAYER_SEED: &[u8] = b"player";

/// Coins, by index: SOL, BTC, ETH.
pub const SYMS: usize = 3;
/// Market lengths, minutes (5 is a quick market for demos and tests).
pub const LENS: [u16; 3] = [5, 60, 240];
/// Entries close this long before the start.
pub const LOCK_SEC: i64 = 5;
pub const MIN_STAKE: u64 = 1_000_000;
pub const MAX_STAKE: u64 = 500_000_000;
/// Fewer players than this and everyone is refunded.
pub const MIN_PLAYERS: u8 = 2;

/// MagicBlock's real-time pricing oracle (Pyth Lazer prices, written on the ER every 50–200 ms).
pub const ORACLE_PROGRAM_ID: Pubkey = pubkey!("PriCems5tHihc6UDXDjzjeawomAwBduWMGAi8ZUjppd");
/// Feed accounts: PDA ["price_feed", "pyth-lazer", id] with Lazer ids 6 (SOL), 1 (BTC), 2 (ETH). All exponent −8.
pub const FEEDS: [Pubkey; SYMS] = [
    pubkey!("ENYwebBThHzmzwPLAQvCucUTsjyfBSZdD9ViXksS4jPu"),
    pubkey!("71wtTRDY8Gxgw56bXFt2oc6qeAbTxzStdNiC425Z51sr"),
    pubkey!("5vaYr1hpv8yrSpu8w3K95x22byYxUJCCNCSYJtqVWPvG"),
];
const PRICE_UPDATE_V3: [u8; 8] = [234, 161, 14, 36, 172, 239, 15, 232];
const PRICE_OFFSET: usize = 73;
const PUBLISH_TIME_OFFSET: usize = 93;

#[ephemeral]
#[program]
pub mod line_markets {
    use super::*;

    /* ---------- on Solana ---------- */

    /// Sets up the deployment: the test-USDC mint, the fee, the ER validator, and the bank, moved into the ER.
    pub fn init_config(ctx: Context<InitConfig>, fee_bps: u16, validator: Pubkey) -> Result<()> {
        require!(fee_bps <= 1_000, ErrorCode::BadFee);
        let c = &mut ctx.accounts.config;
        c.admin = ctx.accounts.admin.key();
        c.mint = ctx.accounts.mint.key();
        c.bank = ctx.accounts.bank.key();
        c.fee_bps = fee_bps;
        c.validator = validator;
        c.bump = ctx.bumps.config;

        let a = &ctx.accounts;
        let program = a.ephemeral_token_program.to_account_info();
        init_ephemeral_ata(
            &program,
            &a.bank_eata.to_account_info(),
            &a.config.to_account_info(),
            &a.mint.to_account_info(),
            &a.admin.to_account_info(),
            &a.system_program.to_account_info(),
        )?;
        init_vault(
            &program,
            &a.vault.to_account_info(),
            &a.mint.to_account_info(),
            &a.admin.to_account_info(),
            &a.vault_eata.to_account_info(),
            &a.vault_ata.to_account_info(),
            &a.token_program.to_account_info(),
            &a.associated_token_program.to_account_info(),
            &a.system_program.to_account_info(),
        )?;
        delegate_ephemeral_ata(
            &program,
            &a.admin.to_account_info(),
            &a.bank_eata.to_account_info(),
            &a.bank_eata_buffer.to_account_info(),
            &a.bank_eata_record.to_account_info(),
            &a.bank_eata_metadata.to_account_info(),
            &a.delegation_program.to_account_info(),
            &a.system_program.to_account_info(),
            Some(validator),
        )?;
        Ok(())
    }

    /// Makes one reusable market slot (anyone can pay for it).
    pub fn init_round(ctx: Context<InitRound>, sym: u8, len: u16, slot: u8) -> Result<()> {
        require!((sym as usize) < SYMS && LENS.contains(&len) && slot < 3, ErrorCode::BadMarket);
        let mut r = ctx.accounts.round.load_init()?;
        r.sym = sym;
        r.len = len;
        r.slot = slot;
        r.bump = ctx.bumps.round;
        r.status = STATUS_EMPTY;
        Ok(())
    }

    /// Moves a market slot into the ER, on the deployment's validator.
    pub fn delegate_round(ctx: Context<DelegateRound>, sym: u8, len: u16, slot: u8) -> Result<()> {
        let validator = Some(ctx.accounts.config.validator);
        ctx.accounts.delegate_round(
            &ctx.accounts.payer,
            &[ROUND_SEED, &[sym], &len.to_le_bytes(), &[slot]],
            DelegateConfig { validator, ..Default::default() },
        )?;
        Ok(())
    }

    /// Makes a wallet's drawing book (anyone can pay for it).
    pub fn init_player(ctx: Context<InitPlayer>) -> Result<()> {
        let mut p = ctx.accounts.player.load_init()?;
        p.user = ctx.accounts.user.key();
        p.bump = ctx.bumps.player;
        Ok(())
    }

    /// Moves a drawing book into the ER, on the deployment's validator.
    pub fn delegate_player(ctx: Context<DelegatePlayer>) -> Result<()> {
        let validator = Some(ctx.accounts.config.validator);
        let user = ctx.accounts.user.key();
        ctx.accounts.delegate_player(
            &ctx.accounts.payer,
            &[PLAYER_SEED, user.as_ref()],
            DelegateConfig { validator, ..Default::default() },
        )?;
        Ok(())
    }

    /* ---------- on the ER ---------- */

    /// Joins the market starting at `start_at` (unix seconds) with a drawing, or redraws it (amount 0) and/or adds
    /// to the stake. The first entry opens the market in its slot.
    pub fn enter(ctx: Context<Enter>, start_at: i64, amount: u64, t: Vec<u16>, d: Vec<i32>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let round_key = ctx.accounts.round.key();
        let user = ctx.accounts.user.key();
        {
            let mut r = ctx.accounts.round.load_mut()?;
            let step = r.len as i64 * 60;
            require!(start_at > 0 && start_at % step == 0, ErrorCode::BadMarket);
            require!(((start_at / step) % 3) as u8 == r.slot, ErrorCode::BadMarket);
            require!(now < start_at - LOCK_SEC, ErrorCode::MarketStarted);
            require!(now >= start_at - step, ErrorCode::MarketNotOpen);
            if r.start_at != start_at {
                require!(r.status == STATUS_EMPTY || r.status == STATUS_DONE, ErrorCode::SlotBusy);
                reset_round(&mut r, start_at);
            }
            check_shape(&t, &d, r.len).map_err(|e| match e {
                ShapeError::Count => ErrorCode::ShapeCount,
                ShapeError::TooFar => ErrorCode::ShapeTooFar,
                ShapeError::Backwards => ErrorCode::ShapeBackwards,
                ShapeError::PastEnd => ErrorCode::ShapePastEnd,
                ShapeError::TooShort => ErrorCode::ShapeTooShort,
            })?;

            // The seat: a new one needs a stake; an existing one may add to it or only redraw.
            let n = r.players as usize;
            let seat = match r.seats[..n].iter().position(|s| s.user == user) {
                Some(i) => i,
                None => {
                    require!(amount > 0, ErrorCode::StakeMissing);
                    require!(n < MAX_PLAYERS, ErrorCode::MarketFull);
                    r.seats[n] = Seat { user, ..Default::default() };
                    r.players += 1;
                    n
                }
            };
            if amount > 0 {
                require!(amount >= MIN_STAKE, ErrorCode::StakeTooSmall);
            }
            let total = r.seats[seat].amount.checked_add(amount).ok_or(ErrorCode::Overflow)?;
            require!(total <= MAX_STAKE, ErrorCode::StakeTooBig);
            r.seats[seat].amount = total;
            r.pot = r.pot.checked_add(amount).ok_or(ErrorCode::Overflow)?;
        }
        {
            // The drawing, in the player's book.
            let mut p = ctx.accounts.player.load_mut()?;
            let slot = p
                .drawings
                .iter()
                .position(|w| w.round == round_key && w.start_at == start_at)
                .or_else(|| p.drawings.iter().position(|w| w.start_at == 0))
                .ok_or(ErrorCode::TooManyMarkets)?;
            let w = &mut p.drawings[slot];
            w.round = round_key;
            w.start_at = start_at;
            w.n = t.len() as u8;
            w.t = [0; MAX_POINTS];
            w.d = [0; MAX_POINTS];
            w.t[..t.len()].copy_from_slice(&t);
            w.d[..d.len()].copy_from_slice(&d);
            w.d[0] = 0;
        }
        if amount > 0 {
            let a = &ctx.accounts;
            token::transfer(
                CpiContext::new(
                    a.token_program.key(),
                    Transfer {
                        from: a.user_ata.to_account_info(),
                        to: a.bank.to_account_info(),
                        authority: a.user.to_account_info(),
                    },
                ),
                amount,
            )?;
        }
        Ok(())
    }

    /// Writes the live price into the market at its start and at the end of each bar. Anyone can call it; it only
    /// accepts a price published after the moment it records, within half a bar of it.
    pub fn record(ctx: Context<Record>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let mut r = ctx.accounts.round.load_mut()?;
        require!(r.status == STATUS_OPEN && r.start_at > 0, ErrorCode::NothingToRecord);
        let (price, published) = read_price(&ctx.accounts.feed, r.sym)?;
        let g = bar_sec(r.len);
        let n = path_points(r.len) as i64;
        let since = now - r.start_at;
        require!(since >= 0, ErrorCode::NothingToRecord);
        let k = since / g;
        let at = r.start_at + k * g;
        require!(k <= n && now < at + g / 2, ErrorCode::NothingToRecord);
        require!(r.path[k as usize] == 0, ErrorCode::NothingToRecord);
        require!(published >= at - 1, ErrorCode::BadPriceFeed);
        r.path[k as usize] = price;
        if k > 0 {
            r.recorded += 1;
        }
        Ok(())
    }

    /// Scores one player's drawing once the market has ended.
    pub fn score(ctx: Context<Score>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let round_key = ctx.accounts.round.key();
        let mut r = ctx.accounts.round.load_mut()?;
        require!(r.status == STATUS_OPEN, ErrorCode::AlreadyDone);
        require!(now >= scoring_at(&r), ErrorCode::NotFinished);
        let p = ctx.accounts.player.load()?;
        let n = r.players as usize;
        let i = r.seats[..n].iter().position(|s| s.user == p.user).ok_or(ErrorCode::NotInMarket)?;
        require!(r.seats[i].flags & SEAT_SCORED == 0, ErrorCode::AlreadyDone);
        let w = p
            .drawings
            .iter()
            .find(|w| w.round == round_key && w.start_at == r.start_at)
            .ok_or(ErrorCode::NotInMarket)?;
        let pts = path_points(r.len);
        let acc = if path_void(&r) {
            0
        } else {
            math::score(&w.t[..w.n as usize], &w.d[..w.n as usize], &r.path[..=pts], r.path[0], r.len)
        };
        r.seats[i].acc = acc;
        r.seats[i].flags |= SEAT_SCORED;
        r.scored += 1;
        Ok(())
    }

    /// Works out the result once every drawing is scored: the median, who lost, the fee and the share to split.
    /// Too few players or too few recorded prices: everyone gets their stake back.
    pub fn finalize(ctx: Context<Finalize>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let fee_bps = ctx.accounts.config.fee_bps as u64;
        let mut r = ctx.accounts.round.load_mut()?;
        require!(r.status == STATUS_OPEN, ErrorCode::AlreadyDone);
        require!(now >= scoring_at(&r), ErrorCode::NotFinished);
        if r.players == 0 {
            r.status = STATUS_DONE;
            r.outcome = OUTCOME_REFUND;
            return Ok(());
        }
        r.status = STATUS_FINAL;
        r.outcome = OUTCOME_REFUND;
        if path_void(&r) || r.players < MIN_PLAYERS {
            return Ok(());
        }
        require!(r.scored == r.players, ErrorCode::NotAllScored);
        let n = r.players as usize;
        let mut accs: Vec<u16> = r.seats[..n].iter().map(|s| s.acc).collect();
        let med2 = median2(&mut accs);
        let losers: u64 = r.seats[..n].iter().filter(|s| 2 * (s.acc as u32) < med2).map(|s| s.amount).sum();
        let total: u128 = r.seats[..n].iter().map(|s| weight(s.amount, s.acc, med2)).sum();
        if losers == 0 || total == 0 {
            return Ok(());
        }
        let fee = fee_of(r.pot, losers, fee_bps);
        r.med2 = med2;
        r.losers = losers;
        r.total_weight = u64::try_from(total).map_err(|_| ErrorCode::Overflow)?;
        r.fee = fee;
        r.share = losers - fee;
        r.outcome = OUTCOME_SETTLED;
        Ok(())
    }

    /// Pays one player (anyone can send it) and frees their drawing slot. The fee stays in the bank.
    pub fn pay(ctx: Context<Pay>) -> Result<()> {
        let round_key = ctx.accounts.round.key();
        let amount = {
            let mut r = ctx.accounts.round.load_mut()?;
            require!(r.status == STATUS_FINAL, ErrorCode::NotFinal);
            let mut p = ctx.accounts.player.load_mut()?;
            let n = r.players as usize;
            let i = r.seats[..n].iter().position(|s| s.user == p.user).ok_or(ErrorCode::NotInMarket)?;
            let s = r.seats[i];
            require!(s.flags & SEAT_PAID == 0, ErrorCode::AlreadyDone);
            let amount = if r.outcome == OUTCOME_SETTLED {
                payout(s.amount, s.acc, r.med2, r.share, r.total_weight as u128)
            } else {
                s.amount
            };
            r.seats[i].flags |= SEAT_PAID;
            r.paid += 1;
            if r.paid == r.players {
                r.status = STATUS_DONE;
            }
            let start_at = r.start_at;
            if let Some(w) = p.drawings.iter_mut().find(|w| w.round == round_key && w.start_at == start_at) {
                w.start_at = 0;
                w.n = 0;
                w.round = Pubkey::default();
            }
            amount
        };
        if amount > 0 {
            let a = &ctx.accounts;
            let bump = [a.config.bump];
            let seeds: &[&[&[u8]]] = &[&[CONFIG_SEED, &bump]];
            token::transfer(
                CpiContext::new_with_signer(
                    a.token_program.key(),
                    Transfer {
                        from: a.bank.to_account_info(),
                        to: a.user_ata.to_account_info(),
                        authority: a.config.to_account_info(),
                    },
                    seeds,
                ),
                amount,
            )?;
        }
        Ok(())
    }
}

/// Clears a slot for a new market, in place (the account is too big to build on the stack).
fn reset_round(r: &mut Round, start_at: i64) {
    let (sym, len, slot, bump) = (r.sym, r.len, r.slot, r.bump);
    bytemuck::bytes_of_mut(r).fill(0);
    r.sym = sym;
    r.len = len;
    r.slot = slot;
    r.bump = bump;
    r.status = STATUS_OPEN;
    r.outcome = OUTCOME_NONE;
    r.start_at = start_at;
}
/// When scoring may start: the end, plus the last bar's recording window.
fn scoring_at(r: &Round) -> i64 {
    r.start_at + r.len as i64 * 60 + bar_sec(r.len) / 2
}

/// No start price, or fewer than three quarters of the bar ends recorded: the market can't be scored fairly.
fn path_void(r: &Round) -> bool {
    r.path[0] <= 0 || (r.recorded as usize) * 4 < path_points(r.len) * 3
}

/// Reads MagicBlock's oracle feed for `sym`: checks the address, owner and layout; returns (price, publish time).
fn read_price(feed: &UncheckedAccount, sym: u8) -> Result<(i64, i64)> {
    require_keys_eq!(feed.key(), FEEDS[sym as usize], ErrorCode::BadPriceFeed);
    require_keys_eq!(*feed.owner, ORACLE_PROGRAM_ID, ErrorCode::BadPriceFeed);
    let data = feed.try_borrow_data()?;
    require!(data.len() >= PUBLISH_TIME_OFFSET + 8 && data[..8] == PRICE_UPDATE_V3, ErrorCode::BadPriceFeed);
    let price = i64::from_le_bytes(data[PRICE_OFFSET..PRICE_OFFSET + 8].try_into().unwrap());
    let published = i64::from_le_bytes(data[PUBLISH_TIME_OFFSET..PUBLISH_TIME_OFFSET + 8].try_into().unwrap());
    require!(price > 0, ErrorCode::BadPriceFeed);
    Ok((price, published))
}

/* ---------- accounts ---------- */

#[derive(Accounts)]
pub struct InitConfig<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    pub mint: Account<'info, Mint>,
    #[account(init, payer = admin, space = 8 + Config::LEN, seeds = [CONFIG_SEED], bump)]
    pub config: Account<'info, Config>,
    #[account(init_if_needed, payer = admin, associated_token::mint = mint, associated_token::authority = config)]
    pub bank: Account<'info, TokenAccount>,
    /// CHECK: created and delegated by the Ephemeral SPL Token program.
    #[account(mut, constraint = bank_eata.key() == ephemeral_ata_pda(&config.key(), &mint.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub bank_eata: UncheckedAccount<'info>,
    /// CHECK: the per-mint vault, created by the Ephemeral SPL Token program if missing.
    #[account(mut, constraint = vault.key() == vault_pda(&mint.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub vault: UncheckedAccount<'info>,
    /// CHECK: the vault's eATA.
    #[account(mut, constraint = vault_eata.key() == ephemeral_ata_pda(&vault.key(), &mint.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub vault_eata: UncheckedAccount<'info>,
    /// CHECK: the vault's token account.
    #[account(mut, constraint = vault_ata.key() == associated_token_pda(&vault.key(), &mint.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub vault_ata: UncheckedAccount<'info>,
    /// CHECK: delegation buffer for the bank eATA.
    #[account(mut, constraint = bank_eata_buffer.key() == eata_buffer_pda(&bank_eata.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub bank_eata_buffer: UncheckedAccount<'info>,
    /// CHECK: delegation record for the bank eATA.
    #[account(mut, constraint = bank_eata_record.key() == record_pda(&bank_eata.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub bank_eata_record: UncheckedAccount<'info>,
    /// CHECK: delegation metadata for the bank eATA.
    #[account(mut, constraint = bank_eata_metadata.key() == metadata_pda(&bank_eata.key()) @ ErrorCode::WrongEphemeralAccount)]
    pub bank_eata_metadata: UncheckedAccount<'info>,
    /// CHECK: fixed program id.
    #[account(address = EPHEMERAL_SPL_TOKEN_PROGRAM_ID)]
    pub ephemeral_token_program: UncheckedAccount<'info>,
    /// CHECK: fixed program id.
    #[account(address = DELEGATION_PROGRAM_ID)]
    pub delegation_program: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(sym: u8, len: u16, slot: u8)]
pub struct InitRound<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(init, payer = payer, space = 8 + std::mem::size_of::<Round>(), seeds = [ROUND_SEED, &[sym], &len.to_le_bytes(), &[slot]], bump)]
    pub round: AccountLoader<'info, Round>,
    pub system_program: Program<'info, System>,
}

#[delegate]
#[derive(Accounts)]
#[instruction(sym: u8, len: u16, slot: u8)]
pub struct DelegateRound<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    /// CHECK: a Round PDA, handed to the delegation program.
    #[account(mut, del, seeds = [ROUND_SEED, &[sym], &len.to_le_bytes(), &[slot]], bump)]
    pub round: UncheckedAccount<'info>,
}

#[derive(Accounts)]
pub struct InitPlayer<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    /// CHECK: the wallet this book belongs to.
    pub user: UncheckedAccount<'info>,
    #[account(init, payer = payer, space = 8 + std::mem::size_of::<Player>(), seeds = [PLAYER_SEED, user.key().as_ref()], bump)]
    pub player: AccountLoader<'info, Player>,
    pub system_program: Program<'info, System>,
}

#[delegate]
#[derive(Accounts)]
pub struct DelegatePlayer<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    /// CHECK: the wallet this book belongs to.
    pub user: UncheckedAccount<'info>,
    /// CHECK: a Player PDA, handed to the delegation program.
    #[account(mut, del, seeds = [PLAYER_SEED, user.key().as_ref()], bump)]
    pub player: UncheckedAccount<'info>,
}

#[derive(Accounts)]
pub struct Enter<'info> {
    pub user: Signer<'info>,
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub round: AccountLoader<'info, Round>,
    #[account(mut, constraint = player.load()?.user == user.key() @ ErrorCode::NotInMarket)]
    pub player: AccountLoader<'info, Player>,
    #[account(mut, constraint = user_ata.owner == user.key() && user_ata.mint == config.mint @ ErrorCode::WrongTokenAccount)]
    pub user_ata: Account<'info, TokenAccount>,
    #[account(mut, address = config.bank @ ErrorCode::WrongTokenAccount)]
    pub bank: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Record<'info> {
    #[account(mut)]
    pub round: AccountLoader<'info, Round>,
    /// CHECK: checked in read_price (address, owner, layout).
    pub feed: UncheckedAccount<'info>,
}

#[derive(Accounts)]
pub struct Score<'info> {
    #[account(mut)]
    pub round: AccountLoader<'info, Round>,
    pub player: AccountLoader<'info, Player>,
}

#[derive(Accounts)]
pub struct Finalize<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub round: AccountLoader<'info, Round>,
}

#[derive(Accounts)]
pub struct Pay<'info> {
    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub round: AccountLoader<'info, Round>,
    #[account(mut)]
    pub player: AccountLoader<'info, Player>,
    #[account(mut, constraint = user_ata.owner == player.load()?.user && user_ata.mint == config.mint @ ErrorCode::WrongTokenAccount)]
    pub user_ata: Account<'info, TokenAccount>,
    #[account(mut, address = config.bank @ ErrorCode::WrongTokenAccount)]
    pub bank: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}
