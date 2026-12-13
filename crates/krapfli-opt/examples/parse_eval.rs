// SPDX-License-Identifier: MIT
//! Measures the optimal re-parser against Google Brotli quality 11.
//!
//! Usage: `cargo run --release -p krapfli-opt --example parse_eval [FILES...]`
//!
//! For each file: compress with the reference C encoder at quality 11, parse
//! the result into the IR, build one exact match table, and re-parse every
//! meta-block under several parser settings (no static dictionary matcher;
//! only the seed's own dictionary references are offered). Every result is
//! serialized and decoded back before its size is reported.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "an experiment tool for local runs, not library code; it builds buffers and sorts results directly"
)]

use krapfli::MetaBlockEnv;
use krapfli::ir::{MetaBlock, Stream};
use krapfli::{Limits, SerializeOptions};
use krapfli_lz::{Config, MatchTable};
use krapfli_opt::Effort;
use krapfli_opt::dict::DictIndex;
use krapfli_opt::entropy::optimize_entropy;
use krapfli_opt::parse::{
    CostMode, DictMatcher, ParseConfig, ParseInputs, end_cache, rebase_start_cache, reparse_stream,
    reparse_with,
};
use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error>>;

const DEFAULT_FILES: [&str; 7] = [
    "tests/conformance/google-brotli/alice29.txt",
    "tests/conformance/google-brotli/asyoulik.txt",
    "tests/conformance/google-brotli/lcet10.txt",
    "tests/conformance/google-brotli/plrabn12.txt",
    "tests/conformance/google-brotli/mapsdatazrh",
    "tests/conformance/google-brotli/ukkonooa",
    "tests/conformance/google-brotli/monkey",
];

/// Settings run when `PARSE_EVAL_ONLY` (a comma-separated list of names) is unset.
const DEFAULT_SETTINGS: &str = "K8M1i1,K8M1i3,K32M1i1,K8M4i1,K8M4i3,alt3M4";

/// A named parser setting.
struct Setting {
    name: &'static str,
    cfg: ParseConfig,
    /// Rounds alternating re-parse and the entropy optimizer (0: re-parse only).
    rounds: u32,
    /// Offer static dictionary candidates from [`DictIndex`].
    dict: bool,
}

fn base() -> ParseConfig {
    ParseConfig {
        starts: 8,
        labels: 1,
        iterations: 1,
        length_cap: 325,
        skip_len: 4096,
        cost_mode: CostMode::Shannon,
        missing_penalty: 2.0,
        label_memory: krapfli_opt::parse::DEFAULT_LABEL_MEMORY,
        perturb: None,
        segment: krapfli_opt::parse::DEFAULT_SEGMENT,
    }
}

fn settings() -> Vec<Setting> {
    let b = base();
    vec![
        Setting {
            name: "entropy",
            cfg: b,
            rounds: 1,
            dict: false,
        },
        Setting {
            name: "alt3",
            cfg: ParseConfig { iterations: 2, ..b },
            rounds: 3,
            dict: false,
        },
        Setting {
            name: "alt3M4",
            cfg: ParseConfig {
                iterations: 2,
                labels: 4,
                ..b
            },
            rounds: 3,
            dict: false,
        },
        Setting {
            name: "K8M1i1",
            cfg: b,
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K8M1i3",
            cfg: ParseConfig { iterations: 3, ..b },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K32M1i1",
            cfg: ParseConfig { starts: 32, ..b },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K8M2i1",
            cfg: ParseConfig { labels: 2, ..b },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K8M8i1",
            cfg: ParseConfig { labels: 8, ..b },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K8M4i1",
            cfg: ParseConfig { labels: 4, ..b },
            rounds: 0,
            dict: false,
        },
    ]
    .into_iter()
    .chain(variants(b))
    .collect()
}

/// Effort levels and the static dictionary matcher.
fn variants(b: ParseConfig) -> Vec<Setting> {
    vec![
        Setting {
            name: "e10",
            cfg: ParseConfig::from_effort(&Effort::default()),
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "e10d",
            cfg: ParseConfig::from_effort(&Effort::default()),
            rounds: 0,
            dict: true,
        },
        Setting {
            name: "alt3M4d",
            cfg: ParseConfig {
                iterations: 2,
                labels: 4,
                ..b
            },
            rounds: 3,
            dict: true,
        },
        Setting {
            name: "e100",
            cfg: ParseConfig::from_effort(&Effort {
                level: 100,
                seed: 0,
            }),
            rounds: 0,
            dict: false,
        },
    ]
    .into_iter()
    .chain(model_variants(b))
    .collect()
}

/// Variants of the cost model and length limits.
fn model_variants(b: ParseConfig) -> Vec<Setting> {
    vec![
        Setting {
            name: "skip325",
            cfg: ParseConfig { skip_len: 325, ..b },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "cap1000",
            cfg: ParseConfig {
                length_cap: 1000,
                skip_len: 4096,
                ..b
            },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "floor",
            cfg: ParseConfig {
                cost_mode: CostMode::ShannonFloor,
                ..b
            },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "codes",
            cfg: ParseConfig {
                cost_mode: CostMode::CodeLengths,
                ..b
            },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "pen0",
            cfg: ParseConfig {
                missing_penalty: 0.0,
                ..b
            },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "pen5",
            cfg: ParseConfig {
                missing_penalty: 5.0,
                ..b
            },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K8M4i3",
            cfg: ParseConfig {
                labels: 4,
                iterations: 3,
                ..b
            },
            rounds: 0,
            dict: false,
        },
        Setting {
            name: "K32M4i3",
            cfg: ParseConfig {
                starts: 32,
                labels: 4,
                iterations: 3,
                ..b
            },
            rounds: 0,
            dict: false,
        },
    ]
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files() -> Vec<PathBuf> {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if !args.is_empty() {
        return args;
    }
    let root = workspace_root();
    DEFAULT_FILES.iter().map(|f| root.join(f)).collect()
}

fn serialized(stream: &Stream, data: &[u8]) -> Res<usize> {
    let opts = SerializeOptions {
        keep_codes: false,
        ..SerializeOptions::default()
    };
    let bytes = krapfli::serialize_with(stream, &opts)?;
    let back = krapfli::decode(&bytes, &Limits::unlimited())?;
    if back != data {
        return Err("decoded output differs".into());
    }
    Ok(bytes.len())
}

fn percent(new: usize, reference: usize) -> f64 {
    let n = f64::from(u32::try_from(new).unwrap_or(u32::MAX));
    let r = f64::from(u32::try_from(reference).unwrap_or(u32::MAX)).max(1.0);
    100.0 * (n - r) / r
}

fn clear_codes(stream: &mut Stream) {
    for b in &mut stream.meta_blocks {
        if let MetaBlock::Compressed(mb) = b {
            mb.codes = None;
        }
    }
}

/// Alternates re-parsing and the entropy optimizer on every meta-block. The
/// "entropy" setting (one round) runs the entropy optimizer alone.
fn alternate(
    stream: &mut Stream,
    data: &[u8],
    s: &Setting,
    (table, dict): (&MatchTable, Option<&dyn DictMatcher>),
) -> Res<()> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let mut cache = krapfli::distance::DistanceCache::default().0;
    let effort = Effort::default();
    let window_bits = stream.window_bits;
    for (block, tr) in stream.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data,
            start: tr.start,
            window_bits,
        };
        rebase_start_cache(mb, &env, cache)?;
        let inputs = ParseInputs {
            start_cache: cache,
            matches: table,
            dict,
        };
        for _ in 0..s.rounds {
            if s.name != "entropy" {
                reparse_with(mb, &env, &s.cfg, &inputs)?;
            }
            optimize_entropy(mb, &env, &effort)?;
        }
        cache = end_cache(mb, &env, cache)?;
    }
    Ok(())
}

fn run_file(path: &PathBuf, list: &[Setting]) -> Res<()> {
    let data = std::fs::read(path)?;
    let reference = krapfli_cref::compress(&data, &krapfli_cref::Params::new(11, 22)?)?;
    let mut seed = krapfli::parse(&reference, &Limits::unlimited())?;
    clear_codes(&mut seed);
    let reser = serialized(&seed, &data)?;
    let window = (1usize << seed.window_bits).saturating_sub(16);
    let t0 = Instant::now();
    let config = Config {
        max_distance: window.min(krapfli_lz::MAX_DISTANCE),
        ..Config::exact()
    };
    let table = MatchTable::build(&data, 0..data.len(), config)?;
    let table_secs = t0.elapsed().as_secs_f64();
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    print!(
        "{name:<14} {:>9} {:>8} {:>8} ({:+.2}%) tbl {table_secs:.2}s",
        data.len(),
        reference.len(),
        reser,
        percent(reser, reference.len())
    );
    for s in list {
        let mut stream = seed.clone();
        let t = Instant::now();
        let dict: Option<&dyn DictMatcher> = if s.dict {
            Some(DictIndex::shared()?)
        } else {
            None
        };
        if s.rounds == 0 {
            reparse_stream(&mut stream, &data, &s.cfg, &table, dict)?;
        } else {
            alternate(&mut stream, &data, s, (&table, dict))?;
        }
        let secs = t.elapsed().as_secs_f64();
        let size = serialized(&stream, &data)?;
        print!(
            " | {} {size} ({:+.2}%) {secs:.2}s",
            s.name,
            percent(size, reference.len())
        );
    }
    println!();
    Ok(())
}

fn main() {
    let only = std::env::var("PARSE_EVAL_ONLY")
        .ok()
        .or_else(|| Some(DEFAULT_SETTINGS.to_owned()));
    let list: Vec<Setting> = settings()
        .into_iter()
        .filter(|s| {
            only.as_deref()
                .is_none_or(|o| o.split(',').any(|x| x == s.name))
        })
        .collect();
    println!("file size q11 reser(%vs q11) | setting bytes (%vs q11) seconds ...");
    for path in files() {
        if let Err(e) = run_file(&path, &list) {
            println!("{}: error {e}", path.display());
        }
    }
}
