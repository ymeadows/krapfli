//! The entropy-stage optimizer.
//!
//! Keeps the commands and literals of a compressed meta-block and
//! re-optimizes everything else: literal, command, and distance block
//! splits; literal context modes (per block type); literal and distance
//! context maps (assignment and number of trees); and the distance
//! parameters. Every accepted change is confirmed with the exact serialized
//! cost ([`krapfli::meta_block_cost`] with codes rebuilt), so the result is
//! never larger than the input; when nothing improves, the input is left
//! exactly as it was.
//!
//! Search is driven by fast models (entropy tables for dynamic-programming
//! re-splits and cluster moves) and a near-exact per-category cost (real
//! optimal codes and their real header encodings, the real context map
//! encoding, and the block switch codes).
//!
//! Per category, candidate layouts start from the incoming split (with
//! several switch costs), from fresh splits of several type counts, from
//! the incoming split coarsened to fewer types, and (at high effort) from
//! seeded random splits. Each candidate alternates context mode choice,
//! re-clustering of the context map (from scratch and incrementally, with
//! Lloyd passes, cost-aware unit moves, and map-aware greedy merging), and
//! dynamic-programming re-splitting, keeping its best layout. The best few
//! candidates are checked with the exact cost.

mod category;
mod cluster;
mod cost;
mod engine;
mod modes;
mod moves;
mod plan;
mod search;
mod split;
mod streams;

use crate::types::{Effort, Error, Outcome};
use category::Kind;
use krapfli::ir::{CompressedMetaBlock, DistanceParams};
use krapfli::{MetaBlockEnv, SerializeOptions, meta_block_cost};
pub use plan::{Pass, Passes};
use plan::{Plan, Rng};
use streams::Streams;

/// An invalid-IR error.
fn invalid(what: &'static str) -> Error {
    Error::Core(krapfli::Error::InvalidIr(what))
}

/// Exact bits of `mb` with codes rebuilt by the serializer.
///
/// # Errors
/// [`Error::Core`] if `mb` is invalid.
pub fn exact_bits(mb: &CompressedMetaBlock, env: &MetaBlockEnv<'_>) -> Result<u64, Error> {
    let opts = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    };
    Ok(meta_block_cost(mb, env, &opts)?.total())
}

/// Runs every entropy sub-pass on `mb` (see the module documentation).
///
/// `env.data` must hold the decoded output up to the end of `mb`. On
/// return `mb` is valid, decodes to the same bytes, and its exact cost is
/// not larger than before; `mb.codes` is `None` if anything changed.
///
/// # Errors
/// [`Error::Core`] if `mb` is invalid, [`Error::AllocationFailed`] if
/// working memory cannot be allocated. `mb` is unchanged on error.
pub fn optimize_entropy(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
) -> Result<Outcome, Error> {
    optimize_entropy_with(mb, env, effort, Passes::all())
}

/// Like [`optimize_entropy`], running only the sub-passes in `passes`.
///
/// # Errors
/// As [`optimize_entropy`].
pub fn optimize_entropy_with(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
    passes: Passes,
) -> Result<Outcome, Error> {
    let mut session = Session::new(mb, env, effort, passes)?;
    let bits_before = session.best_bits;
    if effort.level > 0 {
        session.run(passes)?;
    }
    if session.best_bits < bits_before {
        *mb = session.best;
    }
    Ok(Outcome {
        bits_before,
        bits_after: session.best_bits.min(bits_before),
    })
}

/// Optimizes only the literal block split, context modes, and context map.
///
/// # Errors
/// As [`optimize_entropy`].
pub fn optimize_literals(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
) -> Result<Outcome, Error> {
    let passes = Passes::all()
        .without(Pass::Commands)
        .without(Pass::Distances)
        .without(Pass::DistanceParams);
    optimize_entropy_with(mb, env, effort, passes)
}

/// Optimizes only the command block split.
///
/// # Errors
/// As [`optimize_entropy`].
pub fn optimize_commands(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
) -> Result<Outcome, Error> {
    let passes = Passes::all()
        .without(Pass::Literals)
        .without(Pass::Distances)
        .without(Pass::DistanceParams);
    optimize_entropy_with(mb, env, effort, passes)
}

/// Optimizes only the distance block split and context map.
///
/// # Errors
/// As [`optimize_entropy`].
pub fn optimize_distances(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
) -> Result<Outcome, Error> {
    let passes = Passes::all()
        .without(Pass::Literals)
        .without(Pass::Commands)
        .without(Pass::DistanceParams);
    optimize_entropy_with(mb, env, effort, passes)
}

/// Optimizes only the distance parameters (with the distance split and map
/// re-optimized for the most promising candidates).
///
/// # Errors
/// As [`optimize_entropy`].
pub fn optimize_distance_params(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
) -> Result<Outcome, Error> {
    let passes = Passes::all()
        .without(Pass::Literals)
        .without(Pass::Commands)
        .without(Pass::Distances);
    optimize_entropy_with(mb, env, effort, passes)
}

/// The best meta-block found so far and everything needed to improve it.
struct Session<'a, 'e> {
    env: &'a MetaBlockEnv<'e>,
    streams: Streams,
    best: CompressedMetaBlock,
    best_bits: u64,
    plan: Plan,
    rng: Rng,
}

impl<'a, 'e> Session<'a, 'e> {
    fn new(
        mb: &CompressedMetaBlock,
        env: &'a MetaBlockEnv<'e>,
        effort: &Effort,
        passes: Passes,
    ) -> Result<Self, Error> {
        let best_bits = exact_bits(mb, env)?;
        let streams = Streams::extract(mb, env)?;
        Ok(Self {
            env,
            streams,
            best: mb.clone(),
            best_bits,
            plan: Plan::new(effort, passes),
            rng: Rng::new(effort.seed),
        })
    }

    fn run(&mut self, passes: Passes) -> Result<(), Error> {
        for _ in 0..self.plan.outer {
            let mut improved = false;
            if passes.has(Pass::DistanceParams) {
                improved |= self.distance_params()?;
            }
            if passes.has(Pass::Literals) {
                improved |= self.category(Kind::Literal)?;
            }
            if passes.has(Pass::Commands) {
                improved |= self.category(Kind::Command)?;
            }
            if passes.has(Pass::Distances) {
                improved |= self.category(Kind::Distance)?;
            }
            if !improved {
                break;
            }
        }
        Ok(())
    }

    /// Accepts `candidate` if its exact cost is lower.
    fn offer(&mut self, candidate: CompressedMetaBlock) -> Result<bool, Error> {
        let bits = exact_bits(&candidate, self.env)?;
        if bits < self.best_bits {
            self.best = candidate;
            self.best_bits = bits;
            return Ok(true);
        }
        Ok(false)
    }

    /// Distance symbols under the current parameters.
    fn dist_symbols(&self, params: DistanceParams) -> Result<Vec<u16>, Error> {
        self.streams
            .distance_symbols(params)
            .map(|(s, _)| s)
            .ok_or(invalid("distance not encodable"))
    }

    fn category(&mut self, kind: Kind) -> Result<bool, Error> {
        let params = self.best.distance_params;
        let dist = self.dist_symbols(params)?;
        let alphabet = usize::try_from(params.alphabet_size()).map_err(|_| invalid("alphabet"))?;
        let src = category::source(kind, &self.streams, &dist, alphabet);
        let n = src.symbols.len();
        if n == 0 {
            return Ok(false);
        }
        let incoming = category::layout_of(kind, &self.best, n);
        let candidates = search::candidates(kind, &src, &incoming, &self.plan, &mut self.rng)?;
        let mut improved = false;
        for layout in candidates {
            let mut mb = self.best.clone();
            category::apply(kind, &mut mb, &layout);
            improved |= self.offer(mb)?;
        }
        Ok(improved)
    }

    fn distance_params(&mut self) -> Result<bool, Error> {
        let ranked = search::rank_distance_params(&self.streams, &self.best)?;
        let mut improved = false;
        for params in ranked.into_iter().take(self.plan.dist_top.max(1)) {
            let dist = self.dist_symbols(params)?;
            let alphabet =
                usize::try_from(params.alphabet_size()).map_err(|_| invalid("alphabet"))?;
            let src = category::source(Kind::Distance, &self.streams, &dist, alphabet);
            let mut mb = self.best.clone();
            mb.distance_params = params;
            mb.codes = None;
            if !src.symbols.is_empty() {
                let incoming = category::layout_of(Kind::Distance, &mb, src.symbols.len());
                let switch = category::base_switch(Kind::Distance, &incoming);
                let cfg = category::config(Kind::Distance, &self.plan, switch);
                let (layout, _) = category::run(&src, &incoming, &cfg)?;
                category::apply(Kind::Distance, &mut mb, &layout);
            }
            improved |= self.offer(mb)?;
        }
        Ok(improved)
    }
}
