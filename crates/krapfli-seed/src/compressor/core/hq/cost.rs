// SPDX-License-Identifier: MIT
//! What the dynamic program believes each command would cost.
//!
//! Ports `ZopfliCostModel` and its two initialisers from
//! `c/enc/backward_references_hq.c` of the pinned reference (`google/brotli`
//! v1.2.0, commit `028fb5a`).
//!
//! Everything here is `f32`, in the reference's operation order, because the
//! dynamic program compares these numbers with a strict `<` and a difference in
//! the last bit changes which command it picks. Two details carry that weight
//! and are easy to lose in translation:
//!
//! * `FastLog2` returns a `double` in the reference and is narrowed to `f32`
//!   at each use, so the intermediate is computed at full width and rounded
//!   once.
//! * The cumulative literal costs are built with an explicit carry, which
//!   recovers the precision a running `f32` sum would throw away. The carry is
//!   not an optimisation: remove it and the prices drift, and with them the
//!   chosen commands.

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::cast::{f32_from_f64, u16_low_bits, usize_from_u32};
use super::literal_cost::{LiteralCostArena, RingSpan, bump, estimate_bit_costs_for_literals};
use super::nodes::INFINITY;
use crate::ix::{at, head, head_mut, sub_mut, tail, tail_mut};
use crate::shared::command::{Command, combine_length_codes, insert_length_code};
use crate::shared::constants::{NUM_COMMAND_SYMBOLS, NUM_LITERAL_SYMBOLS};
use crate::shared::distance::NUM_HISTOGRAM_DISTANCE_SYMBOLS;
use crate::shared::fast_log::fast_log2;
use crate::shared::fixed::fixed_table;

/// Prior the literal-cost model uses for command symbols: `log2(11 + symbol)`.
const COMMAND_PRIOR_OFFSET: usize = 11;

/// Prior the literal-cost model uses for distance symbols: `log2(20 + symbol)`.
const DISTANCE_PRIOR_OFFSET: usize = 20;

/// Short blocks cannot amortize preparing every reachable command-price row.
const COMMAND_PRICE_CACHE_MIN_BYTES: usize = 128;

/// Turns a histogram into per-symbol costs (`SetCost`).
///
/// A symbol that never occurred is priced as if it had, at the cost of two
/// extra bits; for a non-literal histogram the missing symbols are also counted
/// into the total first, which makes an unused symbol dearer the more of them
/// there are.
fn set_cost(histogram: &[u32], literal_histogram: bool, cost: &mut [f32]) {
    let sum = histogram
        .iter()
        .map(|&count| usize_from_u32(count))
        .fold(0usize, usize::saturating_add);
    let log2sum = f32_from_f64(fast_log2(sum));

    let mut missing_symbol_sum = sum;
    if !literal_histogram {
        missing_symbol_sum = missing_symbol_sum
            .saturating_add(histogram.iter().filter(|&&count| count == 0).count());
    }
    let missing_symbol_cost = f32_from_f64(fast_log2(missing_symbol_sum)) + 2.0;

    for (slot, &count) in cost.iter_mut().zip(histogram) {
        if count == 0 {
            *slot = missing_symbol_cost;
            continue;
        }
        // Shannon bits for this symbol, floored at one: no prefix code can
        // spend less.
        let bits = log2sum - f32_from_f64(fast_log2(usize_from_u32(count)));
        *slot = if bits < 1.0 { 1.0 } else { bits };
    }
}

/// The prices the dynamic program decides on (`ZopfliCostModel`).
pub(crate) struct ZopfliCostModel {
    /// Command-symbol prices, followed by two 32-slot copy-code rows per
    /// reachable insert code. A symbol-only length selects stack scratch.
    cost_cmd: Vec<f32>,
    cost_dist: Vec<f32>,
    /// Cumulative literal cost: `literal_costs[to] - literal_costs[from]` is
    /// what coding `from..to` as literals would cost.
    literal_costs: Vec<f32>,
    min_cost_cmd: f32,
    distance_histogram_size: usize,
    histogram_literal: Box<[u32; NUM_LITERAL_SYMBOLS]>,
    histogram_cmd: Box<[u32; NUM_COMMAND_SYMBOLS]>,
    histogram_dist: Box<[u32; NUM_HISTOGRAM_DISTANCE_SYMBOLS]>,
    cost_literal: Box<[f32; NUM_LITERAL_SYMBOLS]>,
    literal_arena: LiteralCostArena,
}

impl ZopfliCostModel {
    /// Allocates a model for `alphabet_size` distance symbols.
    ///
    /// The per-byte literal costs are sized by [`ZopfliCostModel::reserve`]
    /// for each block, as the reference sizes its model per block: a stream
    /// far shorter than the largest possible meta-block would otherwise pay
    /// to zero a whole block's worth of prices it never reads.
    pub(crate) fn new(alphabet_size: usize) -> Self {
        Self {
            cost_cmd: crate::checked::filled(0f32, NUM_COMMAND_SYMBOLS),
            cost_dist: crate::checked::filled(0f32, alphabet_size.max(1)),
            literal_costs: Vec::new(),
            min_cost_cmd: 0.0,
            distance_histogram_size: alphabet_size,
            histogram_literal: fixed_table(0),
            histogram_cmd: fixed_table(0),
            histogram_dist: fixed_table(0),
            cost_literal: fixed_table(0.0),
            literal_arena: LiteralCostArena::default(),
        }
    }

    /// Makes sure the model can price a block of `num_bytes` bytes.
    ///
    /// Growth is the only allocation the model ever does after construction,
    /// and it happens outside the dynamic program.
    pub(crate) fn reserve(&mut self, num_bytes: usize, alphabet_size: usize) {
        let needed = num_bytes.saturating_add(2);
        if self.literal_costs.len() < needed {
            self.literal_costs.resize(needed, 0.0);
        }
        if self.cost_dist.len() < alphabet_size {
            self.cost_dist.resize(alphabet_size, 0.0);
        }
        self.distance_histogram_size = alphabet_size;
    }

    /// Prices a block from the literal-cost estimator alone.
    ///
    /// Mirrors `ZopfliCostModelSetFromLiteralCosts`, the model the first — and
    /// for quality ten only — pass uses. Commands and distances get flat
    /// logarithmic priors, because nothing is yet known about them.
    pub(crate) fn set_from_literal_costs(
        &mut self,
        position: usize,
        ringbuffer: &[u8],
        mask: usize,
        num_bytes: usize,
    ) {
        let span = RingSpan {
            data: ringbuffer,
            pos: position,
            mask,
            len: num_bytes,
        };
        estimate_bit_costs_for_literals(
            span,
            &mut self.literal_arena,
            tail_mut(&mut self.literal_costs, 1),
        );
        accumulate_literal_costs(&mut self.literal_costs, num_bytes);

        for (symbol, slot) in self
            .cost_cmd
            .iter_mut()
            .take(NUM_COMMAND_SYMBOLS)
            .enumerate()
        {
            *slot = f32_from_f64(fast_log2(COMMAND_PRIOR_OFFSET.saturating_add(symbol)));
        }
        for (symbol, slot) in self
            .cost_dist
            .iter_mut()
            .take(self.distance_histogram_size)
            .enumerate()
        {
            *slot = f32_from_f64(fast_log2(DISTANCE_PRIOR_OFFSET.saturating_add(symbol)));
        }
        self.min_cost_cmd = f32_from_f64(fast_log2(COMMAND_PRIOR_OFFSET));
        self.prepare_command_costs(num_bytes);
    }

    /// Prices a block from the commands a previous pass produced.
    ///
    /// Mirrors `ZopfliCostModelSetFromCommands`, which quality eleven uses for
    /// its second pass: now that a plausible command sequence exists, its own
    /// symbol frequencies are a far better price list than the priors. `span`
    /// is the block, starting at its first byte.
    pub(crate) fn set_from_commands(
        &mut self,
        span: RingSpan<'_>,
        commands: &[Command],
        last_insert_len: usize,
    ) {
        let RingSpan {
            data: ringbuffer,
            pos: position,
            mask,
            len: num_bytes,
        } = span;
        self.count_commands(
            ringbuffer,
            mask,
            commands,
            position.saturating_sub(last_insert_len),
        );

        set_cost(&*self.histogram_literal, true, &mut *self.cost_literal);
        set_cost(
            &*self.histogram_cmd,
            false,
            head_mut(&mut self.cost_cmd, NUM_COMMAND_SYMBOLS),
        );
        set_cost(
            head(&*self.histogram_dist, self.distance_histogram_size),
            false,
            head_mut(&mut self.cost_dist, self.distance_histogram_size),
        );

        self.min_cost_cmd = head(&self.cost_cmd, NUM_COMMAND_SYMBOLS)
            .iter()
            .copied()
            .fold(INFINITY, f32::min);
        self.prepare_command_costs(num_bytes);

        // Spread the per-symbol literal costs over the block, then accumulate.
        let slots = sub_mut(&mut self.literal_costs, 1..num_bytes.saturating_add(1));
        for (index, slot) in (position..).zip(slots) {
            let literal = at(ringbuffer, index & mask);
            *slot = at(&*self.cost_literal, usize::from(literal));
        }
        accumulate_literal_costs(&mut self.literal_costs, num_bytes);
    }

    /// Counts the symbols of `commands`, whose literals start at `pos`.
    fn count_commands(&mut self, ringbuffer: &[u8], mask: usize, commands: &[Command], pos: usize) {
        self.histogram_literal.fill(0);
        self.histogram_cmd.fill(0);
        self.histogram_dist.fill(0);

        let mut pos = pos;
        for command in commands {
            let inslength = usize_from_u32(command.insert_len);
            let copylength = usize_from_u32(command.copy_len());
            let distcode = usize::from(command.distance_code());
            let cmdcode = usize::from(command.cmd_prefix);

            bump(&mut *self.histogram_cmd, cmdcode);
            if cmdcode >= 128 {
                bump(&mut *self.histogram_dist, distcode);
            }
            for offset in pos..pos.saturating_add(inslength) {
                let literal = at(ringbuffer, offset & mask);
                bump(&mut *self.histogram_literal, usize::from(literal));
            }
            pos = pos.saturating_add(inslength).saturating_add(copylength);
        }
    }

    /// Rearranges exact command prices once per model rebuild.
    fn prepare_command_costs(&mut self, num_bytes: usize) {
        // Queued starts and positions both belong to this block, so their
        // insert length cannot exceed its byte count. Copy codes still cover
        // the whole alphabet, including transformed dictionary words.
        if num_bytes < COMMAND_PRICE_CACHE_MIN_BYTES {
            // Retain capacity across streams, but mark the rows unavailable.
            // A cold short block never grows its symbol-price allocation.
            self.cost_cmd.truncate(NUM_COMMAND_SYMBOLS);
            return;
        }
        let insert_codes = usize::from(insert_length_code(num_bytes)).saturating_add(1);
        let required = NUM_COMMAND_SYMBOLS.saturating_add(insert_codes.saturating_mul(64));
        if self.cost_cmd.len() < required {
            self.cost_cmd.resize(required, INFINITY);
        }
        let Some((symbols, rows)) = self.cost_cmd.split_at_mut_checked(NUM_COMMAND_SYMBOLS) else {
            return;
        };
        let symbols = &*symbols;
        let rows = rows.as_chunks_mut::<64>().0.iter_mut().take(insert_codes);
        for (insert, row) in rows.enumerate() {
            let halves = row.as_chunks_mut::<32>().0;
            for (use_last, half) in [false, true].into_iter().zip(halves) {
                fill_command_row(symbols, insert, use_last, half);
            }
        }
    }

    /// Prices copy-length codes for a fixed insert code and distance policy.
    ///
    /// Short blocks fill caller-owned scratch only after a useful match is
    /// found. Larger blocks borrow the retained rows. Callers use copy codes
    /// below 24 and insert codes reachable within the current block.
    #[inline]
    pub(crate) fn command_costs<'a>(
        &'a self,
        insert: u16,
        use_last: bool,
        scratch: &'a mut [f32; 32],
    ) -> &'a [f32; 32] {
        if self.cost_cmd.len() != NUM_COMMAND_SYMBOLS
            && let Some(row) = tail(&self.cost_cmd, NUM_COMMAND_SYMBOLS)
                .as_chunks::<64>()
                .0
                .get(usize::from(insert) & 31)
            && let Some(half) = row.as_chunks::<32>().0.get(usize::from(use_last))
        {
            return half;
        }
        for (copy, slot) in scratch.iter_mut().take(24).enumerate() {
            *slot = self.command_cost(combine_length_codes(insert, u16_low_bits(copy), use_last));
        }
        scratch
    }

    /// Returns what coding command symbol `cmdcode` would cost.
    #[inline]
    pub(crate) fn command_cost(&self, cmdcode: u16) -> f32 {
        symbol_cost(&self.cost_cmd, cmdcode)
    }

    /// Returns what coding distance symbol `distcode` would cost.
    #[inline]
    pub(crate) fn distance_cost(&self, distcode: usize) -> f32 {
        self.cost_dist.get(distcode).copied().unwrap_or(INFINITY)
    }

    /// Returns what coding `from..to` as literals would cost.
    #[inline]
    pub(crate) fn literal_costs(&self, from: usize, to: usize) -> f32 {
        let at = |index: usize| self.literal_costs.get(index).copied().unwrap_or(0.0);
        at(to) - at(from)
    }

    /// Returns the cheapest command symbol in the model.
    #[inline]
    pub(crate) const fn min_cost_cmd(&self) -> f32 {
        self.min_cost_cmd
    }
}

/// Turns per-byte literal costs into a cumulative sum, with carry.
///
/// `costs[1..=num_bytes]` holds one cost per byte on entry and the running
/// total on exit, with `costs[0]` zero. The carry keeps the part of each
/// addend that the running total was too large to represent, and feeds it back
/// in; without it the sum drifts low over a long block and the dynamic program
/// starts preferring literals it should not.
fn accumulate_literal_costs(costs: &mut [f32], num_bytes: usize) {
    let mut literal_carry = 0f32;
    let mut total = 0f32;
    let Some((first, rest)) = costs.split_first_mut() else {
        return;
    };
    *first = 0.0;
    for slot in head_mut(rest, num_bytes) {
        literal_carry += *slot;
        let next = total + literal_carry;
        literal_carry -= next - total;
        *slot = next;
        total = next;
    }
}

/// Returns the price of command symbol `cmdcode` from the symbol prices at
/// the start of `cost_cmd`.
#[inline]
fn symbol_cost(cost_cmd: &[f32], cmdcode: u16) -> f32 {
    head(cost_cmd, NUM_COMMAND_SYMBOLS)
        .get(usize::from(cmdcode))
        .copied()
        .unwrap_or(INFINITY)
}

/// Fills one 32-slot row of copy-code prices for insert code `insert`.
///
/// `insert` is below 25 and copy codes below 24, so the narrowing is exact.
fn fill_command_row(symbols: &[f32], insert: usize, use_last: bool, row: &mut [f32; 32]) {
    for (copy, slot) in row.iter_mut().take(24).enumerate() {
        let code = combine_length_codes(u16_low_bits(insert), u16_low_bits(copy), use_last);
        *slot = symbol_cost(symbols, code);
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;
    use crate::shared::distance::DistanceParams;

    /// The distance alphabet a default-parameter stream uses.
    fn alphabet() -> usize {
        DistanceParams::default().alphabet_size_limit as usize
    }

    #[test]
    fn a_missing_symbol_costs_more_than_a_rare_one() {
        let mut histogram = vec![0u32; 8];
        histogram[0] = 1000;
        histogram[1] = 1;
        let mut cost = vec![0f32; 8];
        set_cost(&histogram, false, &mut cost);
        assert!(cost[0] < cost[1], "{cost:?}");
        assert!(cost[1] < cost[2], "a missing symbol was not the dearest");
    }

    #[test]
    fn a_literal_histogram_does_not_inflate_its_missing_symbols() {
        // The non-literal form counts the missing symbols into the total
        // first, so it prices them higher.
        let mut histogram = vec![0u32; 64];
        histogram[0] = 100;
        let mut literal = vec![0f32; 64];
        let mut other = vec![0f32; 64];
        set_cost(&histogram, true, &mut literal);
        set_cost(&histogram, false, &mut other);
        assert!(literal[1] < other[1]);
    }

    #[test]
    fn no_symbol_costs_less_than_one_bit() {
        let mut histogram = vec![0u32; 4];
        histogram[0] = 1_000_000;
        histogram[1] = 1;
        let mut cost = vec![0f32; 4];
        set_cost(&histogram, true, &mut cost);
        assert_eq!(cost[0], 1.0);
    }

    #[test]
    fn the_literal_prior_prices_every_command_symbol() {
        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(4096, alphabet());
        let data = vec![b'a'; 4096];
        model.set_from_literal_costs(0, &data, usize::MAX, 4096);
        // `log2(11 + symbol)`, narrowed once.
        assert_eq!(model.command_cost(0), fast_log2(11) as f32);
        assert_eq!(model.command_cost(5), fast_log2(16) as f32);
        assert_eq!(model.distance_cost(0), fast_log2(20) as f32);
        assert_eq!(model.min_cost_cmd(), fast_log2(11) as f32);
    }

    #[test]
    fn length_prices_preserve_symbol_cost_bits_across_model_rebuilds() {
        let data = b"abcabcabcabcabcabcabcabcabcabcabcabc".repeat(1024);
        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(data.len(), alphabet());
        let commands = [Command::new(&DistanceParams::default(), 3, 20, 0, 3)];
        let mut scratch = [INFINITY; 32];
        for use_commands in [false, true, false] {
            if use_commands {
                model.set_from_commands(
                    RingSpan {
                        data: &data,
                        pos: 0,
                        mask: usize::MAX,
                        len: data.len(),
                    },
                    &commands,
                    0,
                );
            } else {
                model.set_from_literal_costs(0, &data, usize::MAX, data.len());
            }
            for use_last in [false, true] {
                for insert in 0..24 {
                    for copy in 0..24 {
                        let symbol = combine_length_codes(insert, copy, use_last);
                        assert_eq!(
                            model.command_costs(insert, use_last, &mut scratch)[usize::from(copy)]
                                .to_bits(),
                            model.command_cost(symbol).to_bits(),
                            "insert {insert}, copy {copy}, last {use_last}, histogram {use_commands}",
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn length_prices_grow_and_rebuild_after_shorter_blocks() {
        let data = b"abcabcabcabcabcabcabcabcabcabcabcabc".repeat(1024);
        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(data.len(), alphabet());
        let mut scratch = [INFINITY; 32];
        for length in [0, 1, 44, 127, 128, 129, data.len(), 3, 128] {
            model.set_from_literal_costs(0, &data, usize::MAX, length);
            let capacity = model.cost_cmd.capacity();
            if length < COMMAND_PRICE_CACHE_MIN_BYTES {
                assert_eq!(model.cost_cmd.len(), NUM_COMMAND_SYMBOLS);
            }
            for insert in 0..=insert_length_code(length) {
                for use_last in [false, true] {
                    for copy in 0..24 {
                        assert_eq!(
                            model.command_costs(insert, use_last, &mut scratch)[usize::from(copy)]
                                .to_bits(),
                            model
                                .command_cost(combine_length_codes(insert, copy, use_last))
                                .to_bits(),
                        );
                    }
                }
            }
            model.set_from_commands(
                RingSpan {
                    data: &data,
                    pos: 0,
                    mask: usize::MAX,
                    len: length,
                },
                &[],
                0,
            );
            assert_eq!(model.cost_cmd.capacity(), capacity);
            assert_eq!(
                model.command_costs(0, true, &mut scratch)[0],
                model.command_cost(0)
            );
        }
    }

    #[test]
    fn short_price_models_keep_symbol_storage_and_reject_non_symbols() {
        let data = b"The quick brown fox jumps over the lazy dog.";
        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(data.len(), alphabet());
        let capacity = model.cost_cmd.capacity();
        model.set_from_literal_costs(0, data, usize::MAX, data.len());
        assert_eq!(model.cost_cmd.capacity(), capacity);
        assert_eq!(model.command_cost(NUM_COMMAND_SYMBOLS as u16), INFINITY);
        // The appended cache must never extend the command-symbol alphabet.
        model.prepare_command_costs(1 << 15);
        assert_eq!(model.command_cost(NUM_COMMAND_SYMBOLS as u16), INFINITY);
        assert_eq!(model.command_cost(u16::MAX), INFINITY);
    }

    #[test]
    fn cumulative_literal_costs_are_monotone_and_additive() {
        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(4096, alphabet());
        let data: Vec<u8> = (0..4096u32).map(|i| (i * 31 % 256) as u8).collect();
        model.set_from_literal_costs(0, &data, usize::MAX, 4096);

        assert_eq!(model.literal_costs(0, 0), 0.0);
        let whole = model.literal_costs(0, 4096);
        let first = model.literal_costs(0, 2000);
        let second = model.literal_costs(2000, 4096);
        assert!(whole > 0.0);
        // Additive to within one rounding of the running sum.
        assert!((whole - (first + second)).abs() <= whole.abs() * f32::EPSILON * 4.0);
        for split in [1usize, 100, 1000, 4095] {
            assert!(model.literal_costs(0, split) <= model.literal_costs(0, split + 1));
        }
    }

    #[test]
    fn the_carry_beats_a_plain_running_sum() {
        // Over a long block of small equal costs a naive `f32` sum stalls once
        // the total outgrows the addend; the carry does not.
        let count = 200_000usize;
        // A cost with no exact binary representation, so the running sum loses
        // a little of every addend once it has grown.
        let addend = 3.7f32;
        let mut with_carry = vec![0f32; count + 2];
        for slot in &mut with_carry[1..=count] {
            *slot = addend;
        }
        accumulate_literal_costs(&mut with_carry, count);

        let mut naive = 0f32;
        for _ in 0..count {
            naive += addend;
        }
        let exact = f64::from(addend) * count as f64;
        let carried_error = (f64::from(with_carry[count]) - exact).abs();
        let naive_error = (f64::from(naive) - exact).abs();
        assert!(
            naive_error > carried_error * 100.0,
            "carry {} (error {carried_error}), naive {naive} (error {naive_error})",
            with_carry[count]
        );
    }

    #[test]
    fn a_command_model_prices_the_symbols_it_saw() {
        let dist = DistanceParams::default();
        let data = vec![b'z'; 4096];
        // Twenty identical commands: their symbols become cheap and everything
        // else becomes the missing-symbol price.
        let commands: Vec<Command> = (0..20)
            .map(|_| Command::new(&dist, 4, 20, 0, 100))
            .collect();

        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(4096, alphabet());
        model.set_from_commands(
            RingSpan {
                data: &data,
                pos: 200,
                mask: usize::MAX,
                len: 2048,
            },
            &commands,
            0,
        );

        let used = commands[0].cmd_prefix;
        let unused = (0..NUM_COMMAND_SYMBOLS as u16)
            .find(|&symbol| symbol != used)
            .expect("another symbol exists");
        assert!(model.command_cost(used) < model.command_cost(unused));
        assert!(model.min_cost_cmd() <= model.command_cost(used));
    }

    #[test]
    fn an_empty_command_list_still_prices_every_symbol() {
        let data = vec![b'q'; 1024];
        let mut model = ZopfliCostModel::new(alphabet());
        model.reserve(1024, alphabet());
        model.set_from_commands(
            RingSpan {
                data: &data,
                pos: 0,
                mask: usize::MAX,
                len: 1024,
            },
            &[],
            0,
        );
        for symbol in [0u16, 1, 100, (NUM_COMMAND_SYMBOLS - 1) as u16] {
            assert!(model.command_cost(symbol).is_finite());
        }
        assert!(model.literal_costs(0, 1024).is_finite());
    }

    #[test]
    fn rebuilding_the_model_does_not_carry_state_over() {
        let dist = DistanceParams::default();
        let data = vec![b'k'; 4096];
        let commands: Vec<Command> = (0..8).map(|_| Command::new(&dist, 2, 10, 0, 60)).collect();

        let mut fresh = ZopfliCostModel::new(alphabet());
        fresh.reserve(4096, alphabet());
        fresh.set_from_commands(
            RingSpan {
                data: &data,
                pos: 100,
                mask: usize::MAX,
                len: 1024,
            },
            &commands,
            0,
        );

        let mut reused = ZopfliCostModel::new(alphabet());
        reused.reserve(4096, alphabet());
        reused.set_from_literal_costs(0, &data, usize::MAX, 4096);
        reused.set_from_commands(
            RingSpan {
                data: &data,
                pos: 100,
                mask: usize::MAX,
                len: 1024,
            },
            &commands,
            0,
        );

        for symbol in 0..NUM_COMMAND_SYMBOLS as u16 {
            assert_eq!(fresh.command_cost(symbol), reused.command_cost(symbol));
        }
        assert_eq!(fresh.literal_costs(0, 1024), reused.literal_costs(0, 1024));
    }

    #[test]
    fn reserving_grows_the_model_without_changing_its_prices() {
        let data: Vec<u8> = (0..8192u32).map(|i| (i % 251) as u8).collect();
        let mut small = ZopfliCostModel::new(alphabet());
        small.reserve(1024, alphabet());
        small.reserve(8192, alphabet());
        small.set_from_literal_costs(0, &data, usize::MAX, 8192);

        let mut large = ZopfliCostModel::new(alphabet());
        large.reserve(8192, alphabet());
        large.set_from_literal_costs(0, &data, usize::MAX, 8192);

        assert_eq!(small.literal_costs(0, 8192), large.literal_costs(0, 8192));
    }
}
