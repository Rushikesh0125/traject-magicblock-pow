//! Scoring and payouts for draw-the-line markets, in integers. Mirrors packages/core/src/predict.ts (lineScale,
//! checkLineShape, scoreLine, settleLine) so the on-chain markets play by the same rules as the play-money ones.
//!
//! Units: time `t` in hundredths of a minute after the start; a price ratio as `d` = (price ÷ start − 1) in
//! millionths (ppm); accuracy in tenths (0..=1000 = 0.0..=100.0).

/// Points a drawing may have on chain (the app simplifies longer drawings before sending).
pub const MAX_POINTS: usize = 64;

/// How far a drawing may go from the start price, and the miss that scores 50, both in ppm.
pub fn line_scale(len_min: u16) -> (i32, u64) {
    if len_min >= 240 {
        (150_000, 5_000)
    } else {
        (60_000, 2_500)
    }
}

/// Bar size in seconds the real path is sampled at: 1 minute, 5 minutes for the 4-hour market.
pub fn bar_sec(len_min: u16) -> i64 {
    if len_min >= 240 {
        300
    } else {
        60
    }
}

/// Real-path points after the start: 60 for the 1-hour market, 48 for the 4-hour one.
pub fn path_points(len_min: u16) -> usize {
    (len_min as i64 * 60 / bar_sec(len_min)) as usize
}

#[derive(Debug, PartialEq, Eq)]
pub enum ShapeError {
    Count,
    TooFar,
    Backwards,
    PastEnd,
    TooShort,
}

/// Checks a drawing: 2..=64 points, starts at the start, moves forward, stays in range, reaches the last eighth.
/// The first point is forced to {0, 0}, as the app does.
pub fn check_shape(t: &[u16], d: &[i32], len_min: u16) -> Result<(), ShapeError> {
    if t.len() != d.len() || t.len() < 2 || t.len() > MAX_POINTS {
        return Err(ShapeError::Count);
    }
    let (max_move, _) = line_scale(len_min);
    let end = len_min as u32 * 100;
    if t[0] != 0 {
        return Err(ShapeError::Backwards);
    }
    for i in 0..t.len() {
        if d[i].unsigned_abs() > max_move as u32 {
            return Err(ShapeError::TooFar);
        }
        if i > 0 && t[i] <= t[i - 1] {
            return Err(ShapeError::Backwards);
        }
        if t[i] as u32 > end {
            return Err(ShapeError::PastEnd);
        }
    }
    if (*t.last().unwrap() as u32) * 8 < end * 7 {
        return Err(ShapeError::TooShort);
    }
    Ok(())
}

/// The drawing's value (ppm offset) at time `at`, joining its points with straight lines.
pub fn shape_at(t: &[u16], d: &[i32], at: u32) -> i64 {
    if at <= t[0] as u32 {
        return d[0] as i64;
    }
    for i in 1..t.len() {
        let (ta, tb) = (t[i - 1] as i64, t[i] as i64);
        if at as i64 <= tb {
            let (da, db) = (d[i - 1] as i64, d[i] as i64);
            return da + (db - da) * (at as i64 - ta) / (tb - ta).max(1);
        }
    }
    *d.last().unwrap() as i64
}

/// The real price as a ppm offset from the start price.
pub fn ratio_ppm(price: i64, start: i64) -> i64 {
    ((price as i128 - start as i128) * 1_000_000 / start as i128) as i64
}

/// Accuracy in tenths: the mean miss over the recorded points after the start, 50.0 at `half` ppm.
/// `path[k]` is the price at the end of bar k (k = 1..=n), 0 when it wasn't recorded.
pub fn score(t: &[u16], d: &[i32], path: &[i64], start: i64, len_min: u16) -> u16 {
    let g = bar_sec(len_min);
    let (_, half) = line_scale(len_min);
    let (mut sum, mut n) = (0u64, 0u64);
    for (k, &p) in path.iter().enumerate().skip(1) {
        if p <= 0 {
            continue;
        }
        let at = (k as i64 * g * 100 / 60) as u32;
        sum += (shape_at(t, d, at) - ratio_ppm(p, start)).unsigned_abs();
        n += 1;
    }
    if n == 0 {
        return 1000;
    }
    let err = sum / n;
    // round(1000 · half / (half + err))
    let den = half + err;
    ((2000 * half + den) / (2 * den)) as u16
}

/// Twice the median of the accuracies (so a half-way median stays an integer).
pub fn median2(accs: &mut [u16]) -> u32 {
    accs.sort_unstable();
    let n = accs.len();
    if n % 2 == 1 {
        2 * accs[n / 2] as u32
    } else {
        accs[n / 2 - 1] as u32 + accs[n / 2] as u32
    }
}

/// A stake's weight for its share of the losers' money: amount × (accuracy − median)², 0 at or below the median.
pub fn weight(amount: u64, acc: u16, med2: u32) -> u128 {
    let a2 = 2 * acc as u32;
    if a2 <= med2 {
        return 0;
    }
    let diff = (a2 - med2) as u128;
    amount as u128 * diff * diff
}

/// The app fee: fee_bps of the whole pot, never more than what the losers put in.
pub fn fee_of(pot: u64, losers: u64, fee_bps: u64) -> u64 {
    ((pot as u128 * fee_bps as u128 / 10_000) as u64).min(losers)
}

/// What one player gets back once the market is final.
/// Below the median: nothing. On it: the stake. Above it: the stake plus a weighted share of the losers' money.
pub fn payout(amount: u64, acc: u16, med2: u32, share: u64, total_weight: u128) -> u64 {
    let a2 = 2 * acc as u32;
    if a2 < med2 {
        0
    } else if a2 == med2 || total_weight == 0 {
        amount
    } else {
        amount + (share as u128 * weight(amount, acc, med2) / total_weight) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_rules() {
        assert_eq!(check_shape(&[0, 6000], &[0, 1000], 60), Ok(()));
        assert_eq!(check_shape(&[0], &[0], 60), Err(ShapeError::Count));
        assert_eq!(check_shape(&[0, 6000], &[0, 70_000], 60), Err(ShapeError::TooFar));
        assert_eq!(check_shape(&[0, 6000], &[0, 70_000], 240).is_ok(), false); // 240-min end is 24000
        assert_eq!(check_shape(&[0, 24000], &[0, 70_000], 240), Ok(()));
        assert_eq!(check_shape(&[0, 3000], &[0, 0], 60), Err(ShapeError::TooShort));
        assert_eq!(check_shape(&[0, 5250], &[0, 0], 60), Ok(())); // exactly 7/8
        assert_eq!(check_shape(&[0, 6001], &[0, 0], 60), Err(ShapeError::PastEnd));
        assert_eq!(check_shape(&[0, 100, 100], &[0, 0, 0], 60), Err(ShapeError::Backwards));
        assert_eq!(check_shape(&[5, 6000], &[0, 0], 60), Err(ShapeError::Backwards));
    }

    #[test]
    fn interpolation() {
        let (t, d) = ([0u16, 1000, 2000], [0i32, 1000, -1000]);
        assert_eq!(shape_at(&t, &d, 500), 500);
        assert_eq!(shape_at(&t, &d, 1500), 0);
        assert_eq!(shape_at(&t, &d, 9999), -1000);
    }

    #[test]
    fn scoring_matches_the_app() {
        // A flat drawing against a path that sits 0.25% above the start everywhere scores 50.0 on a 1-hour market.
        let start = 100_000_000i64;
        let mut path = vec![start; 61];
        for p in path.iter_mut().skip(1) {
            *p = start + start / 400;
        }
        assert_eq!(score(&[0, 6000], &[0, 0], &path, start, 60), 500);
        // A perfect drawing scores 100.0; missing points are skipped.
        let mut exact = vec![0i64; 61];
        exact[0] = start;
        exact[60] = start + start / 100;
        assert_eq!(score(&[0, 6000], &[0, 10_000], &exact, start, 60), 1000);
    }

    #[test]
    fn settling_pays_above_the_median() {
        // Three players, $10 each: accuracies 80, 50, 20. Median 50: the top player wins the bottom one's $10 less
        // the fee (5% of $30 = $1.50).
        let (a, accs) = (10_000_000u64, [800u16, 500, 200]);
        let med2 = median2(&mut accs.clone());
        assert_eq!(med2, 1000);
        let losers = a;
        let fee = fee_of(3 * a, losers, 500);
        assert_eq!(fee, 1_500_000);
        let total: u128 = accs.iter().map(|&x| weight(a, x, med2)).sum();
        let pays: Vec<u64> = accs.iter().map(|&x| payout(a, x, med2, losers - fee, total)).collect();
        assert_eq!(pays, vec![18_500_000, 10_000_000, 0]);
    }

    #[test]
    fn two_players_closer_line_wins() {
        // $10 each, accuracies 70 and 40: the median sits between them, so the closer line wins the other's $10 less
        // the fee (5% of $20 = $1). A tie leaves nobody below the median, so finalize refunds both.
        let (a, accs) = (10_000_000u64, [700u16, 400]);
        let med2 = median2(&mut accs.clone());
        let fee = fee_of(2 * a, a, 500);
        let total: u128 = accs.iter().map(|&x| weight(a, x, med2)).sum();
        let pays: Vec<u64> = accs.iter().map(|&x| payout(a, x, med2, a - fee, total)).collect();
        assert_eq!(pays, vec![19_000_000, 0]);
        let tie = median2(&mut [500, 500]);
        assert_eq!((weight(a, 500, tie), payout(a, 500, tie, 0, 0)), (0, a));
    }

    #[test]
    fn even_median_is_half_way() {
        assert_eq!(median2(&mut [100, 200, 300, 400]), 500);
    }
}
