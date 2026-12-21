use anchor_lang::prelude::*;

/// Messages a player may see: plain words, what happened and what to do.
#[error_code]
pub enum ErrorCode {
    #[msg("That market doesn't exist.")]
    BadMarket,
    #[msg("This market has started. Join the next one.")]
    MarketStarted,
    #[msg("This market isn't open yet.")]
    MarketNotOpen,
    #[msg("The last market in this slot is still paying out. Try again in a moment.")]
    SlotBusy,
    #[msg("This market is full. Join the next one.")]
    MarketFull,
    #[msg("You're in too many markets at once. Wait for one to finish.")]
    TooManyMarkets,
    #[msg("Draw 2 to 64 points.")]
    ShapeCount,
    #[msg("The drawing goes too far from the price.")]
    ShapeTooFar,
    #[msg("Start at the start and move forward in time.")]
    ShapeBackwards,
    #[msg("The drawing runs past the end.")]
    ShapePastEnd,
    #[msg("Draw all the way to the end.")]
    ShapeTooShort,
    #[msg("The smallest entry is $1.")]
    StakeTooSmall,
    #[msg("You can put at most $500 in one market.")]
    StakeTooBig,
    #[msg("Enter an amount to join this market.")]
    StakeMissing,
    #[msg("The price feed is wrong or out of date.")]
    BadPriceFeed,
    #[msg("Nothing to record yet.")]
    NothingToRecord,
    #[msg("This market hasn't finished yet.")]
    NotFinished,
    #[msg("This market isn't ready to pay out.")]
    NotFinal,
    #[msg("Every drawing has to be scored first.")]
    NotAllScored,
    #[msg("This player isn't in this market.")]
    NotInMarket,
    #[msg("Already done.")]
    AlreadyDone,
    #[msg("That token account belongs to someone else.")]
    WrongTokenAccount,
    #[msg("Wrong ephemeral account.")]
    WrongEphemeralAccount,
    #[msg("Number too large.")]
    Overflow,
    #[msg("The fee is out of range.")]
    BadFee,
}
