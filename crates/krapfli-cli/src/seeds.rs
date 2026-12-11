//! Candidate seeds: the starting streams that the optimizers improve.
//!
//! Seed 0 is always the guarantee baseline: the reference encoder at quality
//! 11 with the default window (or, in recompress mode, the input stream
//! itself). Higher effort adds more reference parameter choices.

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
const MAX_META_BLOCK: usize = 1 << 24;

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

/// A named seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    /// Human-readable description.
    pub label: String,
    /// How to produce it.
    pub kind: SeedKind,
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
    let mut windows = vec![DEFAULT_LGWIN];
    if effort >= 10 {
        windows.extend([MAX_LGWIN, covering_lgwin(len)]);
    }
    for w in windows {
        let lgwin = w.min(cap).max(MIN_LGWIN);
        let kind = SeedKind::Builtin { lgwin };
        if !seeds.iter().any(|s| s.kind == kind) {
            seeds.push(Seed {
                label: format!("builtin lgwin{lgwin}"),
                kind,
            });
        }
    }
}

#[cfg(feature = "cref")]
mod reference {
    use super::{DEFAULT_LGWIN, MAX_LGWIN, MIN_LGWIN, Seed, SeedKind, covering_lgwin};
    use krapfli_cref::{Mode, Params};

    /// One reference parameter choice: window, mode, block size, size hint.
    type Spec = (u8, Mode, u8, bool);

    pub(super) fn extend(seeds: &mut Vec<Seed>, len: usize, effort: u32, cap: u8) {
        let covering = covering_lgwin(len);
        let mut specs: Vec<Spec> = vec![(DEFAULT_LGWIN, Mode::Generic, 0, false)];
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
        for (lgwin, mode, lgblock, hint) in specs {
            let lgwin = lgwin.min(cap).max(MIN_LGWIN);
            let params = Params {
                quality: 11,
                lgwin,
                lgblock,
                mode,
                size_hint: if hint { u64::try_from(len).ok() } else { None },
                ..Params::default()
            };
            let kind = SeedKind::Reference(Box::new(params));
            if !seeds.iter().any(|s| s.kind == kind) {
                seeds.push(Seed {
                    label: label(lgwin, mode, lgblock, hint),
                    kind,
                });
            }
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
    let meta_blocks = data
        .chunks(MAX_META_BLOCK)
        .map(|chunk| {
            let insert_len = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
            MetaBlock::Compressed(Box::new(CompressedMetaBlock {
                commands: vec![Command {
                    insert_len,
                    copy_len: 0,
                    distance: 0,
                    dist_symbol: DistSymbol::Implicit,
                }],
                literals: chunk.to_vec(),
                distance_params: DistanceParams::default(),
                literal_split: BlockSplit::single(insert_len),
                command_split: BlockSplit::single(1),
                distance_split: BlockSplit::single(0),
                context_modes: vec![ContextMode::Lsb6],
                literal_context_map: vec![0; 64],
                distance_context_map: vec![0; 4],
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
            assert_eq!(small.len(), 1);
            assert!(max.len() > 30);
            match small.first().map(|s| &s.kind) {
                Some(SeedKind::Reference(p)) => {
                    assert_eq!((p.quality, p.lgwin, p.lgblock), (11, 22, 0));
                }
                other => panic!("unexpected {other:?}"),
            }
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
