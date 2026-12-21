use anchor_lang::prelude::*;

use crate::math::MAX_POINTS;

/// Players one market can take.
pub const MAX_PLAYERS: usize = 64;
/// Markets one player can be in at once (open, running and waiting to pay, across coins and lengths).
pub const MAX_DRAWINGS: usize = 12;
/// Real-path prices: the start plus up to 60 bar ends.
pub const PATH_LEN: usize = 61;

pub const STATUS_EMPTY: u8 = 0;
pub const STATUS_OPEN: u8 = 1;
pub const STATUS_FINAL: u8 = 2;
pub const STATUS_DONE: u8 = 3;

pub const OUTCOME_NONE: u8 = 0;
pub const OUTCOME_SETTLED: u8 = 1;
pub const OUTCOME_REFUND: u8 = 2;

pub const SEAT_SCORED: u8 = 1;
pub const SEAT_PAID: u8 = 2;

/// One per deployment: the test-USDC mint and the bank that holds every stake. Stays on Solana; the ER reads it.
#[account]
pub struct Config {
    pub admin: Pubkey,
    pub mint: Pubkey,
    /// The Config PDA's token account: every stake goes in, every payout comes out.
    pub bank: Pubkey,
    pub fee_bps: u16,
    /// The ER validator every account is delegated to.
    pub validator: Pubkey,
    pub bump: u8,
}
impl Config {
    pub const LEN: usize = 32 + 32 + 32 + 2 + 32 + 1;
}

/// A player's place in a market.
#[zero_copy]
#[derive(Default)]
pub struct Seat {
    pub user: Pubkey,
    pub amount: u64,
    /// Accuracy in tenths, once scored.
    pub acc: u16,
    pub flags: u8,
    pub _pad: [u8; 5],
}

/// One of three reusable market slots for a coin and length: a market is opened in slot (start ÷ length) mod 3,
/// so the open, running and paying-out markets never share one. Delegated to the ER once and reused.
/// Zero-copy: read in place (it is too big for the stack).
#[account(zero_copy)]
pub struct Round {
    /// Unix seconds; 0 before the first market.
    pub start_at: i64,
    /// path[0] is the start price, path[k] the price at the end of bar k; 0 = not recorded.
    pub path: [i64; PATH_LEN],
    pub pot: u64,
    pub fee: u64,
    pub losers: u64,
    /// The losers' money less the fee, shared among those above the median.
    pub share: u64,
    /// Sum of the winners' weights (fits u64: at most 64 × $500 × 2000²).
    pub total_weight: u64,
    pub seats: [Seat; MAX_PLAYERS],
    /// Twice the median accuracy (tenths).
    pub med2: u32,
    pub len: u16,
    pub sym: u8,
    pub slot: u8,
    pub bump: u8,
    pub status: u8,
    pub outcome: u8,
    /// Bar ends recorded (not counting the start).
    pub recorded: u8,
    pub players: u8,
    pub scored: u8,
    pub paid: u8,
    pub _pad: [u8; 1],
}

/// A drawing in a player's book: up to 64 points, t in hundredths of a minute, d in ppm from the start price.
#[zero_copy]
pub struct Drawing {
    pub round: Pubkey,
    /// 0 = free.
    pub start_at: i64,
    pub d: [i32; MAX_POINTS],
    pub t: [u16; MAX_POINTS],
    pub n: u8,
    pub _pad: [u8; 7],
}

/// Each player's drawings. Created and delegated to the ER once per wallet. Zero-copy, like Round.
#[account(zero_copy)]
pub struct Player {
    pub user: Pubkey,
    pub drawings: [Drawing; MAX_DRAWINGS],
    pub bump: u8,
    pub _pad: [u8; 7],
}
