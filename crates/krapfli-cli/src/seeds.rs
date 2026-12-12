//! Candidate seeds: the starting streams that the optimizers improve.
//!
//! The guarantee baseline is the stock `brotli -q 11 FILE` command line: the
//! reference encoder at quality 11 with the window chosen from the input size
//! (smallest window whose backward limit `2^w - 16` covers the input, at most
//! 24) and the input size as the size hint. In recompress mode the input
//! stream itself comes first. The library default (lgwin 22, no size hint) is
//! always added as a second guarantee, unoptimized at effort 1. Higher effort
//! adds more reference parameter choices.

use crate::checked;
use core::num::NonZeroUsize;
use krapfli::Error as CoreError;
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};

/// Smallest and largest window size exponents.
pub const MIN_LGWIN: u8 = 10;
/// Largest window size exponent.
pub const MAX_LGWIN: u8 = 24;
/// The reference default window size exponent.
pub const DEFAULT_LGWIN: u8 = 22;
/// Maximum symbols in one meta-block.
const MAX_META_BLOCK: NonZeroUsize = match NonZeroUsize::new(1 << 24) {
    Some(n) => n,
    None => NonZeroUsize::MIN,
};

/// How a seed stream is produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedKind {
    /// The stream given to `--recompress`, unchanged.
    Original,
    /// The unmodified reference encoder.
    #[cfg(feature = "cref")]
    Reference(Box<krapfli_cref::Params>),
    /// A trivial all-literals stream built by krapfli itself.
    Builtin {
        /// Window size exponent.
        lgwin: u8,
    },
}

/// Why a seed is in the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The stream given to `--recompress`.
    Original,
    /// Equivalent to `brotli -q 11 FILE` (the guarantee baseline).
    StockCli,
    /// The library default window (lgwin 22, no size hint).
    LibraryDefault,
    /// Any other parameter choice.
    Extra,
}

/// A named seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    /// Human-readable description.
    pub label: String,
    /// How to produce it.
    pub kind: SeedKind,
    /// Why it is in the plan.
    pub role: Role,
    /// Whether the optimizers run on this seed (otherwise it is only a fallback).
    pub optimize: bool,
}

/// Largest input for which the library default fallback is always added.
const FALLBACK_MAX_LEN: usize = 64 << 20;
/// Largest size hint the stock command line passes.
const MAX_SIZE_HINT: u64 = 1 << 30;

/// The size hint the stock command line sets (none for empty input).
#[must_use]
pub fn stock_size_hint(len: usize) -> Option<u64> {
    let len = u64::try_from(len).unwrap_or(u64::MAX);
    (len > 0).then_some(len.min(MAX_SIZE_HINT))
}

fn add(seeds: &mut Vec<Seed>, seed: Seed) {
    if !seeds.iter().any(|s| s.kind == seed.kind) {
        seeds.push(seed);
    }
}

/// Smallest window exponent whose window (`2^w - 16` bytes) covers `len`.
#[must_use]
pub fn covering_lgwin(len: usize) -> u8 {
    (MIN_LGWIN..=MAX_LGWIN)
        .find(|&w| {
            1usize
                .checked_shl(u32::from(w))
                .is_some_and(|size| size.saturating_sub(16) >= len)
        })
        .unwrap_or(MAX_LGWIN)
}

/// Lists the seeds for an input of `len` bytes, in priority order.
///
/// `cap` bounds every window exponent. `original_window` is the window of the
/// stream being recompressed, which is kept as seed 0 if it respects `cap`.
#[must_use]
pub fn plan(len: usize, effort: u32, cap: u8, original_window: Option<u8>) -> Vec<Seed> {
    let mut seeds = Vec::new();
    if original_window.is_some_and(|w| w <= cap) {
        seeds.push(Seed {
            label: "original stream".to_string(),
            kind: SeedKind::Original,
            role: Role::Original,
            optimize: true,
        });
    }
    #[cfg(feature = "cref")]
    reference::extend(&mut seeds, len, effort, cap);
    #[cfg(not(feature = "cref"))]
    builtin_seeds(&mut seeds, len, effort, cap);
    seeds
}

#[cfg(not(feature = "cref"))]
fn builtin_seeds(seeds: &mut Vec<Seed>, len: usize, effort: u32, cap: u8) {
    let mut windows = vec![(covering_lgwin(len), Role::StockCli, true)];
    if len <= FALLBACK_MAX_LEN || effort >= 10 {
        windows.push((DEFAULT_LGWIN, Role::LibraryDefault, effort >= 10));
    }
    if effort >= 10 {
        windows.push((MAX_LGWIN, Role::Extra, true));
    }
    for (w, role, optimize) in windows {
        let lgwin = w.min(cap).max(MIN_LGWIN);
        add(
            seeds,
            Seed {
                label: format!("builtin lgwin{lgwin}"),
                kind: SeedKind::Builtin { lgwin },
                role,
                optimize,
            },
        );
    }
}

#[cfg(feature = "cref")]
mod reference {
    use super::{
        DEFAULT_LGWIN, FALLBACK_MAX_LEN, MAX_LGWIN, MIN_LGWIN, Role, Seed, SeedKind, add,
        covering_lgwin, stock_size_hint,
    };
    use krapfli_cref::{Mode, Params};

    /// One reference parameter choice: window, mode, block size, size hint.
    type Spec = (u8, Mode, u8, bool);

    fn params(len: usize, spec: Spec, cap: u8) -> Params {
        let (lgwin, mode, lgblock, hint) = spec;
        Params {
            quality: 11,
            lgwin: lgwin.min(cap).max(MIN_LGWIN),
            lgblock,
            mode,
            size_hint: if hint { stock_size_hint(len) } else { None },
            ..Params::default()
        }
    }

    fn push(seeds: &mut Vec<Seed>, len: usize, spec: Spec, cap: u8, how: (Role, bool)) {
        let (role, optimize) = how;
        let p = params(len, spec, cap);
        let text = match role {
            Role::StockCli => format!("stock cli q11 lgwin{}", p.lgwin),
            Role::LibraryDefault => format!("library default q11 lgwin{}", p.lgwin),
            Role::Original | Role::Extra => label(p.lgwin, spec.1, spec.2, spec.3),
        };
        add(
            seeds,
            Seed {
                label: text,
                kind: SeedKind::Reference(Box::new(p)),
                role,
                optimize,
            },
        );
    }

    pub(super) fn extend(seeds: &mut Vec<Seed>, len: usize, effort: u32, cap: u8) {
        let covering = covering_lgwin(len);
        // The stock command line: size-derived window plus the size hint.
        push(
            seeds,
            len,
            (covering, Mode::Generic, 0, true),
            cap,
            (Role::StockCli, true),
        );
        // The library default window, so the output is never larger than either
        // definition of "quality 11 default".
        if len <= FALLBACK_MAX_LEN || effort >= 10 {
            let spec = (DEFAULT_LGWIN, Mode::Generic, 0, false);
            push(seeds, len, spec, cap, (Role::LibraryDefault, effort >= 10));
        }
        let mut specs: Vec<Spec> = Vec::new();
        if effort >= 10 {
            specs.push((MAX_LGWIN, Mode::Generic, 0, false));
            specs.push((covering, Mode::Generic, 0, false));
        }
        if effort >= 100 {
            tier_100(&mut specs, covering);
        }
        if effort >= 1000 {
            tier_1000(&mut specs, covering);
        }
        for spec in specs {
            push(seeds, len, spec, cap, (Role::Extra, true));
        }
    }

    fn label(lgwin: u8, mode: Mode, lgblock: u8, hint: bool) -> String {
        let mode = match mode {
            Mode::Generic => "generic",
            Mode::Text => "text",
            Mode::Font => "font",
        };
        let hint = if hint { " hint" } else { "" };
        format!("ref q11 lgwin{lgwin} {mode} lgblock{lgblock}{hint}")
    }

    const MODES: [Mode; 3] = [Mode::Generic, Mode::Text, Mode::Font];

    fn tier_100(specs: &mut Vec<Spec>, covering: u8) {
        for win in [DEFAULT_LGWIN, covering, MAX_LGWIN] {
            specs.extend(MODES.iter().map(|&m| (win, m, 0, false)));
        }
        specs.extend([16, 18, 20, 22, 24].map(|lb| (DEFAULT_LGWIN, Mode::Generic, lb, false)));
        specs.push((DEFAULT_LGWIN, Mode::Generic, 0, true));
    }

    fn tier_1000(specs: &mut Vec<Spec>, covering: u8) {
        for win in 16..=MAX_LGWIN {
            specs.extend(MODES.iter().map(|&m| (win, m, 0, false)));
        }
        for win in [covering, DEFAULT_LGWIN, MAX_LGWIN] {
            for mode in [Mode::Generic, Mode::Text] {
                specs.extend([16, 18, 20, 24].map(|lb| (win, mode, lb, false)));
            }
        }
    }
}

/// Builds a trivial valid stream: the whole input as literals of compressed
/// meta-blocks (the serializer stores a block uncompressed if that is smaller).
#[must_use]
pub fn builtin_stream(data: &[u8], lgwin: u8) -> Stream {
    let meta_blocks = checked::chunks(data, MAX_META_BLOCK)
        .map(|chunk| {
            let insert_len = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
            MetaBlock::Compressed(Box::new(CompressedMetaBlock {
                commands: Vec::from([Command {
                    insert_len,
                    copy_len: 0,
                    distance: 0,
                    dist_symbol: DistSymbol::Implicit,
                }]),
                literals: chunk.to_vec(),
                distance_params: DistanceParams::default(),
                literal_split: BlockSplit::single(insert_len),
                command_split: BlockSplit::single(1),
                distance_split: BlockSplit::single(0),
                context_modes: Vec::from([ContextMode::Lsb6]),
                literal_context_map: Vec::from([0; 64]),
                distance_context_map: Vec::from([0; 4]),
                codes: None,
            }))
        })
        .collect();
    Stream {
        window_bits: lgwin.clamp(MIN_LGWIN, MAX_LGWIN),
        meta_blocks,
    }
}

/// Produces the serialized bytes of a seed stream.
///
/// # Errors
///
/// Returns a message if the encoder fails; the text never contains input bytes.
pub fn produce(kind: &SeedKind, data: &[u8], original: Option<&[u8]>) -> Result<Vec<u8>, String> {
    match kind {
        SeedKind::Original => original
            .map(<[u8]>::to_vec)
            .ok_or_else(|| "no original stream".to_string()),
        #[cfg(feature = "cref")]
        SeedKind::Reference(params) => {
            krapfli_cref::compress(data, params).map_err(|e| format!("reference encoder: {e}"))
        }
        SeedKind::Builtin { lgwin } => krapfli::serialize(&builtin_stream(data, *lgwin))
            .map_err(|e: CoreError| format!("builtin stream: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use krapfli::Limits;

    #[test]
    fn covering_window() {
        assert_eq!(covering_lgwin(0), 10);
        assert_eq!(covering_lgwin(1008), 10);
        assert_eq!(covering_lgwin(1009), 11);
        assert_eq!(covering_lgwin(usize::MAX), 24);
    }

    #[test]
    fn builtin_streams_round_trip() {
        for data in [&b""[..], b"x", b"hello hello hello", &[0u8; 5000][..]] {
            let bytes = produce(&SeedKind::Builtin { lgwin: 16 }, data, None).unwrap();
            let limits = Limits {
                max_output_bytes: data.len(),
                max_memory_bytes: Limits::DEFAULT_MAX_MEMORY,
            };
            assert_eq!(krapfli::decode(&bytes, &limits).unwrap(), data);
        }
    }

    #[test]
    fn plans_grow_with_effort_and_start_with_baseline() {
        let small = plan(5000, 1, 24, None);
        let mid = plan(5000, 10, 24, None);
        let high = plan(5000, 100, 24, None);
        let max = plan(5000, 1000, 24, None);
        assert_ne!(small.len(), 0);
        assert!(mid.len() >= small.len() && high.len() >= mid.len() && max.len() >= high.len());
        assert_eq!(small.first(), mid.first());
        #[cfg(feature = "cref")]
        {
            assert_eq!(small.len(), 2);
            assert!(max.len() > 30);
            // 5000 bytes: stock window 13 with the size hint, then lgwin 22.
            match small.first().map(|s| (&s.kind, s.role)) {
                Some((SeedKind::Reference(p), Role::StockCli)) => {
                    assert_eq!((p.quality, p.lgwin, p.lgblock), (11, 13, 0));
                    assert_eq!(p.size_hint, Some(5000));
                }
                other => panic!("unexpected {other:?}"),
            }
            let fallback = &small[1];
            assert_eq!(fallback.role, Role::LibraryDefault);
            assert!(!fallback.optimize);
            assert!(mid[1].optimize);
        }
    }

    #[test]
    fn no_duplicate_seeds_and_cap_is_respected() {
        let seeds = plan(100, 1000, 16, None);
        for (i, a) in seeds.iter().enumerate() {
            assert!(seeds.iter().skip(i + 1).all(|b| a.kind != b.kind));
        }
        #[cfg(feature = "cref")]
        for s in &seeds {
            if let SeedKind::Reference(p) = &s.kind {
                assert!(p.lgwin <= 16);
            }
        }
    }

    #[test]
    fn original_seed_requires_window_within_cap() {
        assert_eq!(
            plan(10, 1, 24, Some(22)).first().map(|s| &s.kind),
            Some(&SeedKind::Original)
        );
        assert_ne!(
            plan(10, 1, 16, Some(22)).first().map(|s| &s.kind),
            Some(&SeedKind::Original)
        );
    }
}
