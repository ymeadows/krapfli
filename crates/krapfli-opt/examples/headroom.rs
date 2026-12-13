// SPDX-License-Identifier: MIT
//! Headroom accounting: where the bits of an optimized stream go, and
//! optimistic lower bounds for better modeling inside the Brotli format.
//!
//! Usage: `cargo run --release -p krapfli-opt --example headroom INPUT STREAM.br ...`
//! (pairs of an input file and a Brotli stream of it).
//!
//! For each pair it prints one line of `key=value` fields (bits):
//!
//! - actual bits by category from the exact serializer (`hdr`, `pc_*`, `cmap`,
//!   `bsw`, `*_pay`, `*_extra`), with the prefix code bits split by the code
//!   kind (`pc_lit`, `pc_cmd`, `pc_dist`, `pc_sw` for block switch codes);
//! - free-header static bounds, `n * H` of the empirical distribution of each
//!   class: `L_trees` (the stream's own literal trees), `L_btctx` (block type
//!   and 6-bit context with the stream's modes, no clustering), `L_btctx_best`
//!   (the same with the best of the 4 modes per block type), `L_ctx_best` (one
//!   block type, best single mode), `L_o0` (order 0); likewise `C_*` for
//!   command symbols and `D_*` for distance symbols (`D_btctx`: block type
//!   and the 4 distance contexts);
//! - honest adaptive code lengths (sequential estimates, no header at all):
//!   `*_ad1` without forgetting and `*_adf` with the best exponential
//!   forgetting factor per context, to show non-stationarity a better
//!   block split could exploit.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a command-line measurement tool doing float statistics"
)]

use krapfli::context::literal_context;
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, MetaBlock, PrefixCode,
    Stream,
};
use krapfli::prefix::encoded_code_cost;
use krapfli::tables::{COPY_LENGTH, CommandCode, INSERT_LENGTH, find_code, join_command};
use krapfli::{CostBreakdown, Limits, SerializeOptions};
use std::collections::BTreeMap;
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

const MODES: [ContextMode; 4] = [
    ContextMode::Lsb6,
    ContextMode::Msb6,
    ContextMode::Utf8,
    ContextMode::Signed,
];

/// One literal: byte, context under each mode, block type, mode index of its block type.
#[derive(Clone, Copy)]
struct Lit {
    byte: u8,
    ctx: [u8; 4],
    bt: u16,
    tree: u8,
}

/// Symbol streams of one meta-block with their block types.
#[derive(Default)]
struct Syms {
    lits: Vec<Lit>,
    /// Command symbol, block type.
    cmds: Vec<(u16, u16)>,
    /// Distance symbol, distance context, block type, tree.
    dists: Vec<(u16, u8, u16, u8)>,
}

/// Block type of every symbol index of a split.
fn types_of(split: &BlockSplit) -> Vec<u16> {
    let mut out = Vec::new();
    for (&t, &len) in split.types.iter().zip(&split.lengths) {
        out.extend(std::iter::repeat_n(u16::from(t), len as usize));
    }
    out
}

fn command_symbol(cmd: &Command) -> Option<u16> {
    let code = CommandCode {
        insert_code: u32::try_from(find_code(&INSERT_LENGTH, cmd.insert_len)?).ok()?,
        copy_code: u32::try_from(find_code(&COPY_LENGTH, cmd.copy_len)?).ok()?,
        implicit_distance: cmd.dist_symbol == DistSymbol::Implicit,
    };
    u16::try_from(join_command(code)?).ok()
}

/// Output bytes of a command's copy (dictionary references by transformed length).
fn produced(cmd: &Command, pos: usize, max_backward: u32) -> usize {
    let max_distance = u32::try_from(pos).unwrap_or(u32::MAX).min(max_backward);
    if cmd.distance <= max_distance {
        return cmd.copy_len as usize;
    }
    let bits = krapfli::dictionary::size_bits(cmd.copy_len).unwrap_or(0);
    let id = (cmd.distance - max_distance - 1) >> bits;
    krapfli::transform::transformed_len(cmd.copy_len as usize, id).unwrap_or(0)
}

fn byte_at(data: &[u8], pos: usize, back: usize) -> u8 {
    pos.checked_sub(back)
        .and_then(|i| data.get(i))
        .copied()
        .unwrap_or(0)
}

fn lit_ctx(data: &[u8], pos: usize) -> [u8; 4] {
    let (p1, p2) = (byte_at(data, pos, 1), byte_at(data, pos, 2));
    MODES.map(|m| literal_context(m, p1, p2))
}

fn extract(mb: &CompressedMetaBlock, data: &[u8], start: usize, wbits: u8) -> Syms {
    let max_backward = (1u32 << wbits) - 16;
    let (lt, ct, dt) = (
        types_of(&mb.literal_split),
        types_of(&mb.command_split),
        types_of(&mb.distance_split),
    );
    let mut s = Syms::default();
    let mut pos = start;
    let mut lit = mb.literals.iter();
    for (i, cmd) in mb.commands.iter().enumerate() {
        for _ in 0..cmd.insert_len {
            let bt = lt.get(s.lits.len()).copied().unwrap_or(0);
            let ctx = lit_ctx(data, pos);
            let mode = mb.context_modes.get(usize::from(bt)).copied();
            let mi = MODES.iter().position(|&m| Some(m) == mode).unwrap_or(0);
            let ci = usize::from(bt) * 64 + usize::from(*ctx.get(mi).unwrap_or(&0));
            let tree = mb.literal_context_map.get(ci).copied().unwrap_or(0);
            let byte = lit.next().copied().unwrap_or(0);
            s.lits.push(Lit {
                byte,
                ctx,
                bt,
                tree,
            });
            pos += 1;
        }
        if cmd.copy_len == 0 {
            continue;
        }
        let bt = ct.get(i).copied().unwrap_or(0);
        s.cmds.push((command_symbol(cmd).unwrap_or(0), bt));
        if let Some(sym) = dist_symbol(mb, cmd) {
            let dbt = dt.get(s.dists.len()).copied().unwrap_or(0);
            let dctx = krapfli::tables::distance_context(cmd.copy_len) as u8;
            let tree = mb
                .distance_context_map
                .get(usize::from(dbt) * 4 + usize::from(dctx))
                .copied()
                .unwrap_or(0);
            s.dists.push((sym, dctx, dbt, tree));
        }
        pos += produced(cmd, pos, max_backward);
    }
    s
}

fn dist_symbol(mb: &CompressedMetaBlock, cmd: &Command) -> Option<u16> {
    match cmd.dist_symbol {
        DistSymbol::Implicit => None,
        DistSymbol::Cache(k) => Some(u16::from(k)),
        DistSymbol::Explicit => {
            let (sym, _, _) = mb.distance_params.encode(cmd.distance)?;
            u16::try_from(sym).ok()
        }
    }
}

/// `sum n_i log2(n / n_i)` of grouped histograms.
fn group_entropy<K: Ord>(items: impl Iterator<Item = (K, u16)>) -> f64 {
    let mut groups: BTreeMap<K, BTreeMap<u16, u64>> = BTreeMap::new();
    for (k, s) in items {
        *groups.entry(k).or_default().entry(s).or_default() += 1;
    }
    groups
        .values()
        .map(|h| {
            let n: u64 = h.values().sum();
            h.values()
                .map(|&c| c as f64 * (n as f64 / c as f64).log2())
                .sum::<f64>()
        })
        .sum()
}

/// Sequential code length with per-context counts, additive prior `alpha`
/// over `alphabet` symbols, and forgetting factor `gamma` per occurrence.
fn adaptive(items: &[(u32, u16)], alphabet: usize, alpha: f64, gamma: f64) -> f64 {
    let mut tables: BTreeMap<u32, (Vec<f64>, f64, f64)> = BTreeMap::new();
    let mut bits = 0.0;
    for &(k, s) in items {
        let (counts, total, scale) = tables
            .entry(k)
            .or_insert_with(|| (vec![0.0; alphabet], 0.0, 1.0));
        let Some(c) = counts.get_mut(usize::from(s)) else {
            continue;
        };
        let p = (*c + alpha * *scale) / (*total + alpha * *scale * alphabet as f64);
        bits -= p.log2();
        *scale /= gamma;
        *c += *scale;
        *total += *scale;
        if *scale > 1e200 {
            for x in counts.iter_mut() {
                *x /= *scale;
            }
            *total /= *scale;
            *scale = 1.0;
        }
    }
    bits
}

/// Best adaptive code length over a small grid of priors and forgetting factors.
fn adaptive_best(items: &[(u32, u16)], alphabet: usize, forget: bool) -> f64 {
    let gammas: &[f64] = if forget {
        &[1.0, 0.999, 0.995, 0.98]
    } else {
        &[1.0]
    };
    let mut best = f64::INFINITY;
    for &g in gammas {
        for alpha in [1.0 / 64.0, 1.0 / 16.0, 0.25] {
            best = best.min(adaptive(items, alphabet, alpha, g));
        }
    }
    best
}

/// Free-header and adaptive literal bounds of one meta-block.
fn literal_bounds(s: &Syms, nbt: usize, out: &mut BTreeMap<&'static str, f64>) {
    let l = &s.lits;
    let ent = |f: &dyn Fn(&Lit) -> u32| group_entropy(l.iter().map(|x| (f(x), u16::from(x.byte))));
    add(out, "L_trees", ent(&|x| u32::from(x.tree)));
    add(out, "L_o0", ent(&|_| 0));
    let mut best_ctx = f64::INFINITY;
    let mut best_mode = 0usize;
    for m in 0..4 {
        let e = ent(&|x| u32::from(*x.ctx.get(m).unwrap_or(&0)));
        if e < best_ctx {
            best_ctx = e;
            best_mode = m;
        }
    }
    add(out, "L_ctx_best", best_ctx);
    // Per block type: best mode, and the mode of the tree (actual).
    let mut btbest = 0.0;
    for bt in 0..nbt {
        let sub: Vec<&Lit> = l.iter().filter(|x| usize::from(x.bt) == bt).collect();
        let e = (0..4)
            .map(|m| {
                group_entropy(
                    sub.iter()
                        .map(|x| (*x.ctx.get(m).unwrap_or(&0), u16::from(x.byte))),
                )
            })
            .fold(f64::INFINITY, f64::min);
        if e.is_finite() {
            btbest += e;
        }
    }
    add(out, "L_btctx_best", btbest);
    let key = |x: &Lit, m: usize| u32::from(x.bt) * 64 + u32::from(*x.ctx.get(m).unwrap_or(&0));
    let ctx_items: Vec<(u32, u16)> = l
        .iter()
        .map(|x| {
            (
                u32::from(*x.ctx.get(best_mode).unwrap_or(&0)),
                u16::from(x.byte),
            )
        })
        .collect();
    add(out, "L_ad1", adaptive_best(&ctx_items, 256, false));
    add(out, "L_adf", adaptive_best(&ctx_items, 256, true));
    let bt_items: Vec<(u32, u16)> = l
        .iter()
        .map(|x| (key(x, best_mode), u16::from(x.byte)))
        .collect();
    add(out, "L_adbt", adaptive_best(&bt_items, 256, false));
}

fn add(out: &mut BTreeMap<&'static str, f64>, key: &'static str, v: f64) {
    *out.entry(key).or_insert(0.0) += v;
}

fn literal_actual_mode(mb: &CompressedMetaBlock, s: &Syms) -> f64 {
    group_entropy(s.lits.iter().map(|x| {
        let mode = mb.context_modes.get(usize::from(x.bt)).copied();
        let mi = MODES.iter().position(|&m| Some(m) == mode).unwrap_or(0);
        (
            u32::from(x.bt) * 64 + u32::from(*x.ctx.get(mi).unwrap_or(&0)),
            u16::from(x.byte),
        )
    }))
}

fn command_distance_bounds(s: &Syms, out: &mut BTreeMap<&'static str, f64>) {
    let c = &s.cmds;
    add(out, "C_bt", group_entropy(c.iter().map(|&(x, b)| (b, x))));
    add(
        out,
        "C_one",
        group_entropy(c.iter().map(|&(x, _)| (0u8, x))),
    );
    let items: Vec<(u32, u16)> = c.iter().map(|&(x, _)| (0, x)).collect();
    add(out, "C_ad1", adaptive_best(&items, 704, false));
    add(out, "C_adf", adaptive_best(&items, 704, true));
    let d = &s.dists;
    add(out, "D_trees", group_entropy(d.iter().map(|x| (x.3, x.0))));
    add(
        out,
        "D_btctx",
        group_entropy(d.iter().map(|x| ((x.2, x.1), x.0))),
    );
    add(out, "D_ctx", group_entropy(d.iter().map(|x| (x.1, x.0))));
    add(out, "D_one", group_entropy(d.iter().map(|x| (0u8, x.0))));
    let items: Vec<(u32, u16)> = d.iter().map(|x| (u32::from(x.1), x.0)).collect();
    add(out, "D_ad1", adaptive_best(&items, 544, false));
    add(out, "D_adf", adaptive_best(&items, 544, true));
}

fn code_bits(codes: &[PrefixCode], alphabet: u32) -> u64 {
    codes.iter().map(|c| encoded_code_cost(c, alphabet)).sum()
}

fn actual(mb: &CompressedMetaBlock, cost: &CostBreakdown, out: &mut BTreeMap<&'static str, f64>) {
    let pairs = [
        ("hdr", cost.header),
        ("pc", cost.prefix_codes),
        ("cmap", cost.context_maps),
        ("bsw", cost.block_switches),
        ("L_pay", cost.literals),
        ("C_pay", cost.commands),
        ("C_extra", cost.command_extra),
        ("D_pay", cost.distances),
        ("D_extra", cost.distance_extra),
    ];
    for (k, v) in pairs {
        add(out, k, v as f64);
    }
    if let Some(codes) = &mb.codes {
        let lit = code_bits(&codes.literal, 256);
        let cmd = code_bits(&codes.command, 704);
        let dist = code_bits(&codes.distance, mb.distance_params.alphabet_size());
        add(out, "pc_lit", lit as f64);
        add(out, "pc_cmd", cmd as f64);
        add(out, "pc_dist", dist as f64);
        let sw = cost.prefix_codes.saturating_sub(lit + cmd + dist);
        add(out, "pc_sw", sw as f64);
    }
    add(out, "nbt_L", f64::from(mb.literal_split.num_types));
    add(out, "nbt_C", f64::from(mb.command_split.num_types));
    add(out, "nbt_D", f64::from(mb.distance_split.num_types));
    add(out, "nsw_L", mb.literal_split.types.len() as f64);
    add(out, "nsw_C", mb.command_split.types.len() as f64);
    add(out, "nsw_D", mb.distance_split.types.len() as f64);
    let trees = krapfli::encode::histogram::num_trees(&mb.literal_context_map);
    add(out, "ntree_L", trees as f64);
}

fn run(input: &str, br: &str) -> Res<()> {
    let data = std::fs::read(input)?;
    let bytes = std::fs::read(br)?;
    let stream: Stream = krapfli::parse(&bytes, &Limits::unlimited())?;
    let (_, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited())?;
    let opts = SerializeOptions::strongest();
    let ser = krapfli::serialize_detailed(&stream, &opts)?;
    let mut out: BTreeMap<&'static str, f64> = BTreeMap::new();
    add(&mut out, "file_bits", (bytes.len() * 8) as f64);
    add(&mut out, "reser_bits", (ser.bytes.len() * 8) as f64);
    add(&mut out, "n_bytes", data.len() as f64);
    for ((block, trace), cost) in stream.meta_blocks.iter().zip(&traces).zip(&ser.costs) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        add(&mut out, "n_mb", 1.0);
        let Some(cost) = cost else { continue };
        actual(mb, cost, &mut out);
        let s = extract(mb, &data, trace.start, stream.window_bits);
        add(&mut out, "n_lit", s.lits.len() as f64);
        add(&mut out, "n_cmd", s.cmds.len() as f64);
        add(&mut out, "n_dist", s.dists.len() as f64);
        add(&mut out, "L_btctx", literal_actual_mode(mb, &s));
        literal_bounds(&s, usize::from(mb.literal_split.num_types), &mut out);
        command_distance_bounds(&s, &mut out);
    }
    let fields: Vec<String> = out.iter().map(|(k, v)| format!("{k}={v:.0}")).collect();
    println!("{input} {}", fields.join(" "));
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for pair in args.chunks(2) {
        if let [input, br] = pair
            && let Err(e) = run(input, br)
        {
            eprintln!("{input}: {e}");
        }
    }
}
