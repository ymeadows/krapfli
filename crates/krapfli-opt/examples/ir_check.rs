// SPDX-License-Identifier: MIT
//! Checks a Brotli stream for distance coding choices that look wasteful, and
//! measures two exact rewrites with the parse lengths held fixed.
//!
//! Usage: `cargo run --release -p krapfli-opt --example ir_check LEVEL INPUT STREAM.br [OUT.br]`
//!
//! Prints one line of `key=value` fields:
//!
//! - `copies`, `implicit`, `cache0`, `cache1_3`, `cache4_15`, `explicit`,
//!   `dict`: how the copies code their distances;
//! - `expl_in_cache`: explicit distances equal to one of the 16 short code
//!   distances at that point (`expl_in_c0` for the last distance);
//! - `short_not_min`: short codes `k` where a lower code gives the same distance;
//! - `c0_implicit_ok`: short code 0 where the implicit command code exists;
//! - `dup_lit_trees`, `dup_dist_trees`: identical prefix codes in the stream;
//! - `chain_chances`: explicit copies that could have used the distance of the
//!   next explicit copy (same full length matches there), which would turn
//!   that next copy into a short code;
//! - `base`, `tocache`, `chain`: exact bits of the stream, of the rewrite
//!   that recodes explicit distances found in the cache as short codes, and
//!   of the repeat-chain rewrite (accepted greedily when it lowers the number
//!   of explicit distances), each after the entropy stage at `LEVEL`.
//!
//! If `OUT.br` is given, the smallest of the three is written there after it
//! decodes to the input.
#![allow(
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::print_stderr,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    reason = "a command-line measurement tool"
)]

use krapfli::distance::DistanceCache;
use krapfli::ir::{Command, CompressedMetaBlock, DistSymbol, MetaBlock, PrefixCode, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions};
use krapfli_opt::Effort;
use krapfli_opt::entropy::{exact_bits, optimize_entropy};
use std::collections::{BTreeMap, HashSet};
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

fn max_backward(wbits: u8) -> u32 {
    (1u32 << wbits) - 16
}

/// Output bytes of a command's copy at absolute position `pos`.
fn produced(cmd: &Command, pos: usize, mb_max: u32) -> (usize, bool) {
    let max_distance = u32::try_from(pos).unwrap_or(u32::MAX).min(mb_max);
    if cmd.distance <= max_distance {
        return (cmd.copy_len as usize, false);
    }
    let bits = krapfli::dictionary::size_bits(cmd.copy_len).unwrap_or(0);
    let id = (cmd.distance - max_distance - 1) >> bits;
    let n = krapfli::transform::transformed_len(cmd.copy_len as usize, id).unwrap_or(0);
    (n, true)
}

fn lowest_code(cache: &DistanceCache, d: u32) -> Option<u8> {
    (0..16u8).find(|&k| cache.resolve(k) == Some(d))
}

/// Re-derives every distance symbol from the actual distances: keeps a
/// symbol that is still valid, else the lowest matching short code, else
/// explicit. With `to_cache`, explicit distances found in the cache become
/// short codes. Returns `None` if an implicit symbol would become invalid.
fn resymbolize(
    cmds: &mut [Command],
    start: usize,
    start_cache: DistanceCache,
    mb_max: u32,
    to_cache: bool,
) -> Option<()> {
    let mut cache = start_cache;
    let mut pos = start;
    for cmd in cmds.iter_mut() {
        pos += cmd.insert_len as usize;
        if cmd.copy_len == 0 {
            continue;
        }
        let (n, dict) = produced(cmd, pos, mb_max);
        if dict {
            pos += n;
            continue;
        }
        let d = cmd.distance;
        let sym = match cmd.dist_symbol {
            DistSymbol::Implicit => {
                if cache.resolve(0) != Some(d) {
                    return None;
                }
                DistSymbol::Implicit
            }
            DistSymbol::Cache(k) if cache.resolve(k) == Some(d) => DistSymbol::Cache(k),
            DistSymbol::Explicit if !to_cache => DistSymbol::Explicit,
            _ => lowest_code(&cache, d).map_or(DistSymbol::Explicit, DistSymbol::Cache),
        };
        cmd.dist_symbol = sym;
        if !matches!(sym, DistSymbol::Implicit | DistSymbol::Cache(0)) {
            cache.push(d);
        }
        pos += n;
    }
    Some(())
}

fn count_explicit(cmds: &[Command]) -> usize {
    cmds.iter()
        .filter(|c| c.copy_len > 0 && c.dist_symbol == DistSymbol::Explicit)
        .count()
}

fn implicit_ok(cmd: &Command) -> bool {
    use krapfli::tables::{COPY_LENGTH, INSERT_LENGTH, find_code};
    let ic = find_code(&INSERT_LENGTH, cmd.insert_len).unwrap_or(99);
    let cc = find_code(&COPY_LENGTH, cmd.copy_len).unwrap_or(99);
    ic < 8 && cc < 16
}

fn add(out: &mut BTreeMap<&'static str, u64>, k: &'static str, v: u64) {
    *out.entry(k).or_insert(0) += v;
}

fn stats(
    mb: &CompressedMetaBlock,
    start: usize,
    cache0: DistanceCache,
    mb_max: u32,
    out: &mut BTreeMap<&'static str, u64>,
) {
    let mut cache = cache0;
    let mut pos = start;
    for cmd in &mb.commands {
        pos += cmd.insert_len as usize;
        if cmd.copy_len == 0 {
            continue;
        }
        add(out, "copies", 1);
        let (n, dict) = produced(cmd, pos, mb_max);
        pos += n;
        if dict {
            add(out, "dict", 1);
            continue;
        }
        let d = cmd.distance;
        match cmd.dist_symbol {
            DistSymbol::Implicit => add(out, "implicit", 1),
            DistSymbol::Cache(k) => {
                let key = match k {
                    0 => "cache0",
                    1..=3 => "cache1_3",
                    _ => "cache4_15",
                };
                add(out, key, 1);
                if lowest_code(&cache, d).is_some_and(|l| l < k) {
                    add(out, "short_not_min", 1);
                }
                if k == 0 && implicit_ok(cmd) {
                    add(out, "c0_implicit_ok", 1);
                }
            }
            DistSymbol::Explicit => {
                add(out, "explicit", 1);
                if let Some(l) = lowest_code(&cache, d) {
                    add(out, "expl_in_cache", 1);
                    if l == 0 {
                        add(out, "expl_in_c0", 1);
                    }
                }
            }
        }
        if !matches!(cmd.dist_symbol, DistSymbol::Implicit | DistSymbol::Cache(0)) {
            cache.push(d);
        }
    }
    if let Some(codes) = &mb.codes {
        add(out, "dup_lit_trees", dups(&codes.literal));
        add(out, "dup_dist_trees", dups(&codes.distance));
    }
}

fn dups(codes: &[PrefixCode]) -> u64 {
    let mut seen = HashSet::new();
    codes.iter().filter(|c| !seen.insert(*c)).count() as u64
}

/// The repeat-chain rewrite: an explicit copy takes the distance of the next
/// explicit copy when the data matches there over its whole length and the
/// number of explicit distances drops. Returns the number accepted.
fn chain_rewrite(
    mb: &mut CompressedMetaBlock,
    data: &[u8],
    start: usize,
    cache0: DistanceCache,
    mb_max: u32,
    chances: &mut u64,
) -> usize {
    let mut accepted = 0;
    let n = mb.commands.len();
    let mut pos_of = Vec::with_capacity(n);
    let mut pos = start;
    for cmd in &mb.commands {
        pos += cmd.insert_len as usize;
        pos_of.push(pos);
        if cmd.copy_len > 0 {
            pos += produced(cmd, pos, mb_max).0;
        }
    }
    let mut cur = count_explicit(&mb.commands);
    for i in 0..n {
        let c = mb.commands[i];
        if c.copy_len == 0 || c.dist_symbol != DistSymbol::Explicit {
            continue;
        }
        let p = pos_of[i];
        if produced(&c, p, mb_max).1 {
            continue;
        }
        let maxd = u32::try_from(p).unwrap_or(u32::MAX).min(mb_max);
        let len = c.copy_len as usize;
        // The next few explicit, non-dictionary distances.
        let mut seen = 0;
        for j in i + 1..n {
            let cj = mb.commands[j];
            if cj.copy_len == 0 || cj.dist_symbol != DistSymbol::Explicit {
                continue;
            }
            if produced(&cj, pos_of[j], mb_max).1 {
                continue;
            }
            seen += 1;
            if seen > 3 {
                break;
            }
            let d2 = cj.distance;
            if d2 == c.distance || d2 > maxd || (d2 as usize) > p {
                continue;
            }
            let src = p - d2 as usize;
            let ok = (0..len).all(|t| data.get(p + t) == data.get(src + t));
            if !ok {
                continue;
            }
            *chances += 1;
            let mut trial = mb.commands.clone();
            trial[i].distance = d2;
            // An invalid code: re-derived as the lowest matching short code.
            trial[j].dist_symbol = DistSymbol::Cache(255);
            if resymbolize(&mut trial, start, cache0, mb_max, false).is_none() {
                continue;
            }
            let e = count_explicit(&trial);
            if e < cur {
                mb.commands = trial;
                cur = e;
                accepted += 1;
                break;
            }
        }
    }
    accepted
}

fn polish(stream: &mut Stream, data: &[u8], level: u32) -> Res<u64> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let effort = Effort { level, seed: 0 };
    let mut total = 0;
    for (block, trace) in stream.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data,
            start: trace.start,
            window_bits: stream.window_bits,
        };
        optimize_entropy(mb, &env, &effort)?;
        total += exact_bits(mb, &env)?;
    }
    Ok(total)
}

/// Applies `f` to every compressed meta-block with its start and cache.
fn rewrite(
    stream: &Stream,
    f: &mut dyn FnMut(&mut CompressedMetaBlock, usize, DistanceCache, u32),
) -> Res<Stream> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let mut s = stream.clone();
    let mb_max = max_backward(s.window_bits);
    for (block, trace) in s.meta_blocks.iter_mut().zip(&traces) {
        if let MetaBlock::Compressed(mb) = block {
            f(mb, trace.start, trace.cache_before, mb_max);
            mb.codes = None;
        }
    }
    Ok(s)
}

fn run(level: u32, input: &str, br: &str, out: Option<&String>) -> Res<()> {
    let data = std::fs::read(input)?;
    let bytes = std::fs::read(br)?;
    let stream = krapfli::parse(&bytes, &Limits::unlimited())?;
    let (_, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited())?;
    let mut fields: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mb_max = max_backward(stream.window_bits);
    for (block, trace) in stream.meta_blocks.iter().zip(&traces) {
        if let MetaBlock::Compressed(mb) = block {
            stats(mb, trace.start, trace.cache_before, mb_max, &mut fields);
        }
    }
    let mut base = stream.clone();
    let b0 = polish(&mut base, &data, level)?;
    let mut to_cache = rewrite(&stream, &mut |mb, start, c, m| {
        let mut cmds = mb.commands.clone();
        if resymbolize(&mut cmds, start, c, m, true).is_some() {
            mb.commands = cmds;
        }
    })?;
    let mut chances = 0u64;
    let mut acc = 0usize;
    let mut chain = rewrite(&stream, &mut |mb, start, c, m| {
        acc += chain_rewrite(mb, &data, start, c, m, &mut chances);
    })?;
    let b1 = polish(&mut to_cache, &data, level)?;
    let b2 = polish(&mut chain, &data, level)?;
    fields.insert("chain_chances", chances);
    fields.insert("chain_acc", acc as u64);
    fields.insert("base", b0);
    fields.insert("tocache", b1);
    fields.insert("chain", b2);
    let text: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
    println!("{input} bytes={} {}", bytes.len(), text.join(" "));
    if let Some(out) = out {
        let best = [(b0, &base), (b1, &to_cache), (b2, &chain)]
            .into_iter()
            .min_by_key(|x| x.0)
            .map(|x| x.1)
            .ok_or("no candidate")?;
        let enc = krapfli::serialize_with(best, &SerializeOptions::strongest())?;
        if krapfli::decode(&enc, &Limits::unlimited())? != data {
            return Err("rewrite does not decode to the input".into());
        }
        std::fs::write(out, &enc)?;
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let level: u32 = args.first().and_then(|l| l.parse().ok()).unwrap_or(10);
    match args.as_slice() {
        [_, input, br, rest @ ..] => {
            if let Err(e) = run(level, input, br, rest.first()) {
                eprintln!("{input}: {e}");
            }
        }
        _ => eprintln!("usage: ir_check LEVEL INPUT STREAM.br [OUT.br]"),
    }
}
