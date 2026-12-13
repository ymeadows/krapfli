// SPDX-License-Identifier: MIT
//! Forced meta-block splits with full re-optimization, in exact bits.
//!
//! Usage: `cargo run --release -p krapfli-opt --example split_eval INPUT STREAM.br OUTDIR`
//!
//! For K in 2, 4, 8, every compressed meta-block of `STREAM.br` is cut into
//! K pieces at the command boundaries nearest to equal output lengths. Each
//! piece then gets the level-10 entropy stage, `RE_ROUNDS` (default 2)
//! level-10 parse and entropy rounds, with the distance cache chained across
//! pieces. The stream is serialized with the strongest options, checked to
//! decode to the input, and written to `OUTDIR/kK.br`. Prints the size of
//! the input stream and of each K.
#![allow(
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::excessive_nesting,
    clippy::print_stderr,
    clippy::arithmetic_side_effects,
    reason = "a command-line measurement tool"
)]

use krapfli::ir::{CompressedMetaBlock, MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions};
use krapfli_lz::Config;
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::entropy::optimize_entropy;
use krapfli_opt::meta::surgery::{head_len, split};
use krapfli_opt::parse::{
    MatchSource, ParseConfig, SourcedInputs, build_match_table, end_cache, meta_block_len,
    rebase_start_cache, reparse_sourced,
};
use std::error::Error;

type Res<T> = Result<T, Box<dyn Error>>;

fn rounds() -> u32 {
    std::env::var("RE_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)
}

/// Cuts `mb` into up to `k` pieces near equal output lengths.
fn cut(mb: &CompressedMetaBlock, env: &MetaBlockEnv<'_>, k: usize) -> Res<Vec<MetaBlock>> {
    let total = meta_block_len(mb, env)?;
    let mut pieces = Vec::new();
    let mut rest = mb.clone();
    let mut start = env.start;
    for i in 1..k {
        let target = env.start + total * i / k;
        let e = MetaBlockEnv { start, ..*env };
        // First command index whose head reaches the target.
        let n = rest.commands.len();
        let at = (1..n).find(|&a| head_len(&rest, a, &e).is_some_and(|l| start + l >= target));
        let Some(at) = at else { break };
        let Some((left, right, llen)) = split(&rest, at, &e) else {
            break;
        };
        pieces.push(MetaBlock::Compressed(Box::new(left)));
        rest = right;
        start += llen;
    }
    pieces.push(MetaBlock::Compressed(Box::new(rest)));
    Ok(pieces)
}

fn optimize(stream: &mut Stream, data: &[u8]) -> Res<()> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let effort = Effort { level: 10, seed: 0 };
    let cfg = ParseConfig::from_effort(&effort);
    let dict = DictIndex::shared()?;
    let mut cache = krapfli::distance::DistanceCache::default().0;
    let window_bits = stream.window_bits;
    for (block, trace) in stream.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data,
            start: trace.start,
            window_bits,
        };
        rebase_start_cache(mb, &env, cache)?;
        let len = meta_block_len(mb, &env)?;
        let table = build_match_table(&env, len, Config::practical())?;
        let inputs = SourcedInputs {
            start_cache: cache,
            matches: MatchSource::Table(&table),
            dict: Some(dict),
        };
        optimize_entropy(mb, &env, &effort)?;
        for _ in 0..rounds() {
            reparse_sourced(mb, &env, &cfg, &inputs)?;
            optimize_entropy(mb, &env, &effort)?;
        }
        cache = end_cache(mb, &env, cache)?;
    }
    Ok(())
}

fn run(input: &str, br: &str, outdir: &str) -> Res<()> {
    let data = std::fs::read(input)?;
    let bytes = std::fs::read(br)?;
    let stream = krapfli::parse(&bytes, &Limits::unlimited())?;
    let (_, traces) = krapfli::interpret::execute(&stream, &Limits::unlimited())?;
    let mut fields = vec![format!(
        "in={} mb={}",
        bytes.len(),
        stream.meta_blocks.len()
    )];
    for k in [1usize, 2, 4, 8] {
        let mut s = Stream {
            window_bits: stream.window_bits,
            meta_blocks: Vec::new(),
        };
        for (block, trace) in stream.meta_blocks.iter().zip(&traces) {
            match block {
                MetaBlock::Compressed(mb) => {
                    let env = MetaBlockEnv {
                        data: &data,
                        start: trace.start,
                        window_bits: stream.window_bits,
                    };
                    s.meta_blocks.extend(cut(mb, &env, k)?);
                }
                MetaBlock::Uncompressed(_) => s.meta_blocks.push(block.clone()),
            }
        }
        optimize(&mut s, &data)?;
        let enc = krapfli::serialize_with(&s, &SerializeOptions::strongest())?;
        if krapfli::decode(&enc, &Limits::unlimited())? != data {
            return Err("result does not decode to the input".into());
        }
        std::fs::write(format!("{outdir}/k{k}.br"), &enc)?;
        fields.push(format!("k{k}={}", enc.len()));
    }
    println!("{input} {}", fields.join(" "));
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [input, br, outdir] = args.as_slice() {
        if let Err(e) = run(input, br, outdir) {
            eprintln!("{input}: {e}");
        }
    } else {
        eprintln!("usage: split_eval INPUT STREAM.br OUTDIR");
    }
}
