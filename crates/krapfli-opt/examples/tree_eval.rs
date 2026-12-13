// SPDX-License-Identifier: MIT
//! Exact cost of more literal trees: re-clusters the literal context map of
//! each meta-block to K trees for several K and serializes with the
//! strongest code search (true header and context map cost).
//!
//! Usage: `cargo run --release -p krapfli-opt --example tree_eval INPUT STREAM.br`
//!
//! For every compressed meta-block the literal histograms per (block type,
//! context) are clustered from scratch by greedy agglomerative merging (the
//! merge that adds the fewest bits of `n * H`) down to K trees, then refined
//! by a few Lloyd passes. K is the stream's own tree count times 1, 2 and 4,
//! and the number of used contexts (no clustering), capped at 256. Prints the
//! exact bits of the stream as given and of each K (summed over blocks).
//! With a third argument `OUT.br`, the stream with the best map of each
//! block is written there after it decodes to the input (one file only).
#![allow(
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::excessive_nesting,
    clippy::print_stderr,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    reason = "a command-line measurement tool doing float statistics"
)]

use krapfli::context::literal_context;
use krapfli::ir::{BlockSplit, CompressedMetaBlock, MetaBlock};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions, meta_block_cost};
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

type Hist = Vec<u32>;

fn types_of(split: &BlockSplit) -> Vec<u16> {
    let mut out = Vec::new();
    for (&t, &len) in split.types.iter().zip(&split.lengths) {
        out.extend(std::iter::repeat_n(u16::from(t), len as usize));
    }
    out
}

/// Literal histograms indexed by `64 * block_type + context`.
fn histograms(mb: &CompressedMetaBlock, data: &[u8], start: usize, wbits: u8) -> Vec<Hist> {
    let nbt = usize::from(mb.literal_split.num_types);
    let mut h = vec![vec![0u32; 256]; 64 * nbt];
    let lt = types_of(&mb.literal_split);
    let max_backward = (1u32 << wbits) - 16;
    let mut pos = start;
    let mut li = 0usize;
    for cmd in &mb.commands {
        for _ in 0..cmd.insert_len {
            let bt = usize::from(lt.get(li).copied().unwrap_or(0));
            let p1 = if pos >= 1 { data[pos - 1] } else { 0 };
            let p2 = if pos >= 2 { data[pos - 2] } else { 0 };
            let mode = mb.context_modes[bt];
            let ctx = usize::from(literal_context(mode, p1, p2));
            h[64 * bt + ctx][usize::from(data[pos])] += 1;
            pos += 1;
            li += 1;
        }
        if cmd.copy_len == 0 {
            continue;
        }
        let max_distance = u32::try_from(pos).unwrap_or(u32::MAX).min(max_backward);
        if cmd.distance <= max_distance {
            pos += cmd.copy_len as usize;
        } else {
            let bits = krapfli::dictionary::size_bits(cmd.copy_len).unwrap_or(0);
            let id = (cmd.distance - max_distance - 1) >> bits;
            pos += krapfli::transform::transformed_len(cmd.copy_len as usize, id).unwrap_or(0);
        }
    }
    h
}

fn cost(h: &[u32]) -> f64 {
    let n: u64 = h.iter().map(|&c| u64::from(c)).sum();
    if n == 0 {
        return 0.0;
    }
    let nf = n as f64;
    h.iter()
        .filter(|&&c| c > 0)
        .map(|&c| f64::from(c) * (nf / f64::from(c)).log2())
        .sum()
}

fn merged(a: &[u32], b: &[u32]) -> Hist {
    a.iter().zip(b).map(|(x, y)| x + y).collect()
}

/// Greedy agglomerative clustering of the used contexts to `k` clusters,
/// then Lloyd passes. Returns the cluster of every context (`None`: unused).
fn cluster(hists: &[Hist], k: usize) -> Vec<Option<usize>> {
    let used: Vec<usize> = (0..hists.len())
        .filter(|&i| hists[i].iter().any(|&c| c > 0))
        .collect();
    let mut clusters: Vec<(Hist, Vec<usize>)> =
        used.iter().map(|&i| (hists[i].clone(), vec![i])).collect();
    let mut costs: Vec<f64> = clusters.iter().map(|c| cost(&c.0)).collect();
    while clusters.len() > k.max(1) {
        let mut best = (f64::INFINITY, 0, 0);
        for a in 0..clusters.len() {
            for b in a + 1..clusters.len() {
                let d = cost(&merged(&clusters[a].0, &clusters[b].0)) - costs[a] - costs[b];
                if d < best.0 {
                    best = (d, a, b);
                }
            }
        }
        let (_, a, b) = best;
        let cb = clusters.swap_remove(b);
        costs.swap_remove(b);
        let ca = &mut clusters[a];
        ca.0 = merged(&ca.0, &cb.0);
        ca.1.extend(cb.1);
        costs[a] = cost(&ca.0);
    }
    let mut assign = vec![None; hists.len()];
    for (ci, c) in clusters.iter().enumerate() {
        for &i in &c.1 {
            assign[i] = Some(ci);
        }
    }
    // Lloyd passes: move each context to the cluster whose model codes it
    // cheapest (models with add-half smoothing).
    for _ in 0..4 {
        let mut sums = vec![vec![0u32; 256]; clusters.len()];
        for (i, a) in assign.iter().enumerate() {
            if let Some(a) = a {
                for s in 0..256 {
                    sums[*a][s] += hists[i][s];
                }
            }
        }
        let models: Vec<Vec<f64>> = sums
            .iter()
            .map(|h| {
                let n: f64 = h.iter().map(|&c| f64::from(c)).sum::<f64>() + 128.0;
                h.iter()
                    .map(|&c| (n / (f64::from(c) + 0.5)).log2())
                    .collect()
            })
            .collect();
        let mut changed = false;
        for &i in &used {
            let best = (0..models.len())
                .map(|m| {
                    let b: f64 = (0..256)
                        .map(|s| f64::from(hists[i][s]) * models[m][s])
                        .sum();
                    (b, m)
                })
                .fold((f64::INFINITY, 0), |x, y| if y.0 < x.0 { y } else { x });
            if assign[i] != Some(best.1) {
                assign[i] = Some(best.1);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    assign
}

/// A context map from an assignment: unused contexts repeat the previous
/// entry (cheap to encode); tree ids renumbered by first use.
fn to_map(assign: &[Option<usize>]) -> Vec<u8> {
    let mut ids: Vec<Option<u8>> = vec![None; 257];
    let mut next = 0u8;
    let mut prev = 0u8;
    let mut map = Vec::with_capacity(assign.len());
    for a in assign {
        let v = match a {
            Some(c) => {
                let id = *ids[*c].get_or_insert_with(|| {
                    let v = next;
                    next = next.saturating_add(1);
                    v
                });
                prev = id;
                id
            }
            None => prev,
        };
        map.push(v);
    }
    map
}

fn bits(mb: &CompressedMetaBlock, env: &MetaBlockEnv<'_>) -> Res<u64> {
    let opts = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::strongest()
    };
    Ok(meta_block_cost(mb, env, &opts)?.total())
}

fn run(input: &str, br: &str, out: Option<&String>) -> Res<()> {
    let data = std::fs::read(input)?;
    let bytes = std::fs::read(br)?;
    let stream = krapfli::parse(&bytes, &Limits::unlimited())?;
    let mut best_stream = stream.clone();
    let (_, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited())?;
    let mut totals = [0u64; 5];
    let mut trees = (0usize, 0usize);
    for ((block, trace), slot_out) in stream
        .meta_blocks
        .iter()
        .zip(&traces)
        .zip(best_stream.meta_blocks.iter_mut())
    {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data: &data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        let hists = histograms(mb, &data, trace.start, stream.window_bits);
        let used = hists.iter().filter(|h| h.iter().any(|&c| c > 0)).count();
        let t = krapfli::encode::histogram::num_trees(&mb.literal_context_map);
        trees.0 += t;
        trees.1 += used;
        let given = bits(mb, &env)?;
        totals[0] += given;
        let mut best = given;
        for (slot, k) in [t, 2 * t, 4 * t, used].into_iter().enumerate() {
            let k = k.min(256).min(used);
            let mut cand = (**mb).clone();
            cand.literal_context_map = to_map(&cluster(&hists, k));
            cand.codes = None;
            let b = bits(&cand, &env)?;
            totals[slot + 1] += b;
            if b < best {
                best = b;
                *slot_out = MetaBlock::Compressed(Box::new(cand));
            }
        }
    }
    println!(
        "{input} trees={} used_ctx={} given={} k1={} k2={} k4={} all={}",
        trees.0, trees.1, totals[0], totals[1], totals[2], totals[3], totals[4]
    );
    if let Some(out) = out {
        let enc = krapfli::serialize_with(&best_stream, &SerializeOptions::strongest())?;
        if krapfli::decode(&enc, &Limits::unlimited())? != data {
            return Err("result does not decode to the input".into());
        }
        std::fs::write(out, &enc)?;
        println!(
            "{input} wrote {} bytes (input stream {} bytes)",
            enc.len(),
            bytes.len()
        );
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [input, br, out] => {
            if let Err(e) = run(input, br, Some(out)) {
                eprintln!("{input}: {e}");
            }
        }
        _ => {
            for pair in args.chunks(2) {
                if let [input, br] = pair
                    && let Err(e) = run(input, br, None)
                {
                    eprintln!("{input}: {e}");
                }
            }
        }
    }
}
