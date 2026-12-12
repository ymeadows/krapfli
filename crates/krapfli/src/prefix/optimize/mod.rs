//! Header-aware code length search: lengths minimizing data bits plus the
//! exact bits of the code's definition.
//!
//! Seeds are optimal length-limited codes for every length limit (lower
//! limits use fewer distinct lengths, so their headers are often cheaper) and
//! the code of the RLE-smoothed histogram. The best seed is refined by local
//! search: one symbol takes the length of a neighbor (or moves by one), and
//! the Kraft sum is restored exactly by the cheapest compensating length
//! changes. Moves are scored by data bits plus the optimal run-length parse
//! under the current code length code costs; each search result is then
//! re-measured exactly and kept only if the exact total improves.
//!
//! All of it is metered in [`Work`] units. When the units run out, the
//! search stops where it is (keeping the best code measured so far), and a
//! search that starts without units only compares the two candidates of
//! [`CodeEffort::Exact`]: the optimal code and the code of the smoothed
//! histogram. So the result is never worse than that choice.

mod local;

use crate::checked;
use crate::ir::PrefixCode;
use crate::prefix::build::data_cost;
use crate::prefix::work::Work;
use crate::prefix::write::choose_encoding_with;
use crate::prefix::{CodeEffort, MAX_CODE_LEN, is_valid_code, optimal_code, smooth_for_rle};
use local::Search;

/// Seeds refined by local search, best first.
const SEARCHED_SEEDS: usize = 3;
/// Search rounds, each followed by an exact re-measurement.
const OUTER_ROUNDS: usize = 4;
/// Work units of one exact measurement of a definition, per code length
/// position up to the last non-zero length.
const EXACT_UNITS_PER_LENGTH: u64 = 24;
/// Work units of one exact measurement, independent of the code size
/// (mostly the code length code choices).
const EXACT_UNITS_FIXED: u64 = 4_000;
/// Work units of one optimal length-limited code, per used symbol.
const SEED_UNITS_PER_SYMBOL: u64 = 16;

/// Kraft weight of a length in units of `2^-15`.
fn weight(len: u8) -> i64 {
    if len == 0 || len > MAX_CODE_LEN {
        return 0;
    }
    1i64.wrapping_shl(u32::from(MAX_CODE_LEN.saturating_sub(len)))
}

/// Positions up to the last non-zero length of `code`.
fn extent(code: &PrefixCode) -> u64 {
    match code {
        PrefixCode::Single(_) => 1,
        PrefixCode::Lengths(l) => l.iter().rposition(|&x| x != 0).map_or(0, |p| {
            u64::try_from(p).unwrap_or(u64::MAX).saturating_add(1)
        }),
    }
}

/// Work units of one exact measurement of `code`.
fn exact_units(code: &PrefixCode) -> u64 {
    extent(code)
        .saturating_mul(EXACT_UNITS_PER_LENGTH)
        .saturating_add(EXACT_UNITS_FIXED)
}

/// Data bits plus exact definition bits of `code`, if it codes `hist`.
fn exact_total(hist: &[u32], code: &PrefixCode, alphabet: u32) -> Option<u64> {
    let size = usize::try_from(alphabet).ok()?;
    if !is_valid_code(code, size) {
        return None;
    }
    let data = data_cost(hist, code)?;
    let header = choose_encoding_with(code, alphabet, CodeEffort::Exact).bits();
    Some(data.saturating_add(header))
}

/// Seed codes with their exact totals, unsorted: the optimal code, the
/// optimal codes for lower length limits while `work` lasts, and the code of
/// the smoothed histogram. The first and the last are the candidates of
/// [`CodeEffort::Exact`], measured whatever `work` holds.
fn seeds(
    hist: &[u32],
    alphabet: u32,
    first: PrefixCode,
    work: &mut Work,
) -> Vec<(u64, PrefixCode)> {
    let mut out: Vec<(u64, PrefixCode)> = Vec::new();
    let mut add = |code: PrefixCode, work: &mut Work| {
        if out.iter().all(|(_, c)| *c != code) {
            work.charge(exact_units(&code));
            if let Some(total) = exact_total(hist, &code, alphabet) {
                out.push((total, code));
            }
        }
    };
    add(first, work);
    let used = hist.iter().filter(|&&c| c != 0).count();
    let per_seed = u64::try_from(used)
        .unwrap_or(u64::MAX)
        .saturating_mul(SEED_UNITS_PER_SYMBOL);
    for limit in (1..MAX_CODE_LEN).rev() {
        if work.exhausted() || !work.charge(per_seed) {
            break;
        }
        let Some(code) = optimal_code(hist, limit) else {
            break;
        };
        add(code, work);
    }
    if let Some(code) = smooth_for_rle(hist).and_then(|s| optimal_code(&s, MAX_CODE_LEN)) {
        add(code, work);
    }
    out
}

/// A code for `histogram` over `alphabet` symbols minimizing data bits plus
/// the exact bits of its definition (as [`choose_encoding_with`] with
/// [`CodeEffort::Exact`] writes it), found by a seeded local search.
///
/// The result is never worse by that measure than the optimal length-limited
/// code or the code of the RLE-smoothed histogram. Symbols that do not occur
/// may get a non-zero length when that makes the definition cheaper.
/// Returns `None` exactly when [`optimal_code`] would (with limit 15).
#[must_use]
pub fn search_code(hist: &[u32], alphabet: u32) -> Option<PrefixCode> {
    search_code_within(hist, alphabet, &mut Work::unlimited())
}

/// As [`search_code`], spending at most the units left in `work` (see the
/// module documentation for what happens when they run out).
pub(crate) fn search_code_within(
    hist: &[u32],
    alphabet: u32,
    work: &mut Work,
) -> Option<PrefixCode> {
    let first = optimal_code(hist, MAX_CODE_LEN)?;
    if matches!(first, PrefixCode::Single(_)) {
        return Some(first);
    }
    let fallback = first.clone();
    let mut ranked = seeds(hist, alphabet, first, work);
    checked::sort_by_key(&mut ranked, |(total, _)| *total);
    let Some((mut best_total, mut best_code)) = ranked.first().cloned() else {
        return Some(fallback);
    };
    if hist.iter().filter(|&&c| c != 0).count() <= 4 {
        return Some(best_code);
    }
    for (total, code) in ranked.into_iter().take(SEARCHED_SEEDS) {
        if work.exhausted() {
            break;
        }
        let (t, c) = descend(hist, alphabet, (total, code), work);
        if t < best_total {
            best_total = t;
            best_code = c;
        }
    }
    Some(best_code)
}

/// Alternates local search and exact re-measurement from `start`.
fn descend(
    hist: &[u32],
    alphabet: u32,
    start: (u64, PrefixCode),
    work: &mut Work,
) -> (u64, PrefixCode) {
    let (mut best_total, mut best_code) = start;
    for _ in 0..OUTER_ROUNDS {
        let PrefixCode::Lengths(lengths) = &best_code else {
            break;
        };
        if work.exhausted() {
            break;
        }
        let costs = choose_encoding_with(&best_code, alphabet, CodeEffort::Exact).token_costs();
        let Some(found) = Search::new(hist, lengths.clone(), &costs, work).run() else {
            break;
        };
        let code = PrefixCode::Lengths(found);
        work.charge(exact_units(&code));
        match exact_total(hist, &code, alphabet) {
            Some(total) if total < best_total => {
                best_total = total;
                best_code = code;
            }
            _ => break,
        }
    }
    (best_total, best_code)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::excessive_nesting
)]
mod tests {
    use super::*;
    use crate::bit_reader::BitReader;
    use crate::bit_writer::{BitSink, BitWriter};
    use crate::error::Budget;
    use crate::prefix::kraft_sum;
    use crate::prefix::read::read_prefix_code;
    use crate::prefix::write::write_encoding;

    fn next(seed: &mut u64) -> u32 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (*seed >> 33) as u32
    }

    fn random_hist(alphabet: usize, seed: &mut u64) -> Vec<u32> {
        let mut hist = vec![0u32; alphabet];
        let density = next(seed) % 4;
        for h in &mut hist {
            let r = next(seed);
            *h = match (r % 8, density) {
                (0..=2, 0) | (0, _) => 0,
                (3, _) => r % 3,
                (4, _) => r % 1000,
                _ => r % 20,
            };
        }
        hist
    }

    /// The exact total of the choice [`CodeEffort::Exact`] makes.
    fn exact_choice_total(hist: &[u32], a: u32) -> u64 {
        let base = optimal_code(hist, 15).unwrap();
        let mut best = exact_total(hist, &base, a).unwrap();
        if let Some(s) = smooth_for_rle(hist).and_then(|s| optimal_code(&s, 15)) {
            best = best.min(exact_total(hist, &s, a).unwrap());
        }
        best
    }

    #[test]
    fn search_is_valid_and_never_worse() {
        let mut seed = 5u64;
        for alphabet in [18usize, 26, 64, 256, 704] {
            for _ in 0..25 {
                let hist = random_hist(alphabet, &mut seed);
                let a = alphabet as u32;
                let base = optimal_code(&hist, 15).unwrap();
                let found = search_code(&hist, a).unwrap();
                let PrefixCode::Lengths(l) = &found else {
                    assert!(matches!(base, PrefixCode::Single(_)));
                    continue;
                };
                assert_eq!(kraft_sum(l), Some(1 << 15));
                assert!(l.iter().all(|&x| x <= 15));
                assert!(hist.iter().zip(l).all(|(&c, &x)| c == 0 || x != 0));
                let fast = data_cost(&hist, &base).unwrap()
                    + choose_encoding_with(&base, a, CodeEffort::Fast).bits();
                assert!(exact_total(&hist, &found, a).unwrap() <= fast);
                // The definition round-trips through the parser.
                let enc = choose_encoding_with(&found, a, CodeEffort::Exact);
                let mut w = BitWriter::new();
                write_encoding(&mut w, &enc, a);
                assert_eq!(w.bit_len(), enc.bits());
                let bytes = w.finish();
                let back =
                    read_prefix_code(&mut BitReader::new(&bytes), a, &mut Budget::new(usize::MAX));
                assert_eq!(back.unwrap(), found);
            }
        }
    }

    #[test]
    fn any_budget_is_respected_and_never_worse_than_exact() {
        let mut seed = 11u64;
        for alphabet in [26usize, 256, 704] {
            for _ in 0..12 {
                let hist = random_hist(alphabet, &mut seed);
                let a = alphabet as u32;
                let Some(PrefixCode::Lengths(_)) = optimal_code(&hist, 15) else {
                    continue;
                };
                let exact = exact_choice_total(&hist, a);
                for limit in [0u64, 1, 5_000, 50_000, 500_000, u64::MAX] {
                    let mut work = Work::new(limit);
                    let found = search_code_within(&hist, a, &mut work).unwrap();
                    let total = exact_total(&hist, &found, a).unwrap();
                    assert!(total <= exact, "limit {limit}: {total} > exact {exact}");
                    assert!(work.spent() <= limit);
                }
            }
        }
    }

    #[test]
    fn weights() {
        assert_eq!(weight(0), 0);
        assert_eq!(weight(1), 1 << 14);
        assert_eq!(weight(15), 1);
        assert_eq!(weight(16), 0);
    }

    #[test]
    fn extent_and_exact_total_edge_cases() {
        assert_eq!(extent(&PrefixCode::Single(7)), 1);
        assert_eq!(extent(&PrefixCode::Lengths(vec![0, 1, 0, 1, 0, 0])), 4);
        assert_eq!(extent(&PrefixCode::Lengths(vec![0; 4])), 0);
        // A code that does not fit the alphabet is not measured.
        let wide = PrefixCode::Lengths(vec![1, 1, 0, 0]);
        assert_eq!(exact_total(&[3, 3], &wide, 2), None);
        assert!(exact_total(&[3, 3, 0, 0], &wide, 4).is_some());
        assert_eq!(
            exact_units(&PrefixCode::Single(0)),
            EXACT_UNITS_PER_LENGTH + EXACT_UNITS_FIXED
        );
    }
}
