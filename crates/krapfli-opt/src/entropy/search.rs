//! Candidate generation: which starting layouts and switch costs to try,
//! and the distance parameter ranking.

use super::category::{self, Kind, Seed};
use super::engine::{self, Config, Layout, Source};
use super::plan::{Plan, Rng};
use super::streams::Streams;
use crate::types::Error;
use krapfli::ir::{CompressedMetaBlock, DistanceParams};

/// Most candidates checked with the exact cost per category.
const EXACT_CHECKS: usize = 3;

/// Optimized candidate layouts for one category, best estimate first.
pub(super) fn candidates(
    kind: Kind,
    src: &Source<'_>,
    incoming: &Layout,
    plan: &Plan,
    rng: &mut Rng,
) -> Result<Vec<Layout>, Error> {
    let base = category::base_switch(kind, incoming);
    let scales = if kind == Kind::Literal {
        &plan.switch_scales
    } else {
        &plan.switch_scales_cheap
    };
    let mut jobs: Vec<(Layout, Config)> = Vec::new();
    for &scale in scales {
        jobs.push((incoming.clone(), category::config(kind, plan, base * scale)));
    }
    let cfg = category::config(kind, plan, base);
    if incoming.num_types > 2 {
        for &k in &plan.coarse_types {
            if k < incoming.num_types {
                jobs.push((category::coarse_layout(src, incoming, k), cfg));
            }
        }
    }
    let fresh = if kind == Kind::Literal {
        &plan.fresh_types
    } else {
        &plan.fresh_types_cheap
    };
    for &k in fresh {
        let seed = Seed {
            types: k,
            switch: base,
            lloyd: plan.lloyd,
        };
        jobs.push((category::fresh_layout(src, incoming, &seed, None)?, cfg));
    }
    for _ in 0..plan.restarts {
        let k = rng.below(48).saturating_add(2);
        let scale = rng.uniform(0.4, 2.5);
        let seed = Seed {
            types: k,
            switch: base * scale,
            lloyd: plan.lloyd,
        };
        let start = category::fresh_layout(src, incoming, &seed, Some(rng))?;
        jobs.push((start, category::config(kind, plan, base * scale)));
    }
    let mut pool = run_all(src, &jobs)?;
    // Polish the best candidate with every other switch cost.
    if let Some(best) = best_of(&pool) {
        let polish: Vec<(Layout, Config)> = scales
            .iter()
            .map(|&scale| (best.clone(), category::config(kind, plan, base * scale)))
            .collect();
        pool.extend(run_all(src, &polish)?);
    }
    pool.sort_by(|a, b| a.0.total_cmp(&b.0));
    pool.dedup_by(|a, b| a.1 == b.1);
    Ok(pool
        .into_iter()
        .take(EXACT_CHECKS)
        .map(|(_, l)| l)
        .collect())
}

/// Runs every job (on several threads when available); results keep job order.
fn run_all(src: &Source<'_>, jobs: &[(Layout, Config)]) -> Result<Vec<(f64, Layout)>, Error> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let per = jobs.len().div_ceil(threads.max(1)).max(1);
    let mut out = Vec::with_capacity(jobs.len());
    let results: Vec<Result<Vec<(f64, Layout)>, Error>> = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .chunks(per)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|(start, cfg)| category::run(src, start, cfg).map(swap))
                        .collect::<Result<Vec<_>, Error>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or(Err(Error::InvariantViolated("worker panicked")))
            })
            .collect()
    });
    for r in results {
        out.extend(r?);
    }
    Ok(out)
}

fn swap((layout, cost): (Layout, f64)) -> (f64, Layout) {
    (cost, layout)
}

fn best_of(pool: &[(f64, Layout)]) -> Option<Layout> {
    pool.iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, l)| l.clone())
}

/// Every valid distance parameter pair, ranked by the estimated cost of the
/// distance stream under the current distance split and context map.
pub(super) fn rank_distance_params(
    streams: &Streams,
    mb: &CompressedMetaBlock,
) -> Result<Vec<DistanceParams>, Error> {
    let n = streams.distances.len();
    let layout = category::layout_of(Kind::Distance, mb, n);
    let mut scored: Vec<(f64, DistanceParams)> = Vec::new();
    for npostfix in 0..=3u8 {
        for field in 0..=15u8 {
            let Ok(params) = DistanceParams::new(npostfix, field.wrapping_shl(u32::from(npostfix)))
            else {
                continue;
            };
            let Some((symbols, extra)) = streams.distance_symbols(params) else {
                continue;
            };
            let alphabet = usize::try_from(params.alphabet_size()).unwrap_or(usize::MAX);
            let src = category::source(Kind::Distance, streams, &symbols, alphabet);
            let cost = engine::evaluate(&src, &layout)? + super::cost::f64_of(extra);
            scored.push((cost, params));
        }
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(scored.into_iter().map(|(_, p)| p).collect())
}
