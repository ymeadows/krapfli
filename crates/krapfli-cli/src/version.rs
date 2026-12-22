// SPDX-License-Identifier: MIT
//! `--version` and `--version --json`, including the encoder fingerprint that
//! integrations use as a cache key.

use crate::batch::records::SCHEMA;
use crate::json::Json;

/// Bump this whenever a change can alter the compressed bytes produced for
/// some input and options (seed plans, optimizer tiers, tie-breaking, the
/// vendored reference encoder, defaults that feed the encoder). Integrations
/// cache compressed output under [`encoder_fingerprint`], so forgetting to
/// bump it serves stale results. See CONTRIBUTING.md, "Output changes".
pub const OUTPUT_EPOCH: u32 = 2;

/// The crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The reference encoder behind the seeds, or `None` in a build without the
/// `seed` feature: `krapfli-seed 0.1.0 (google/brotli 1.2.1)` by default (the
/// safe Rust encoder, byte-identical to that C version), or
/// `google/brotli 1.2.1` with the `cref` feature (the vendored C encoder).
#[must_use]
pub fn reference_encoder() -> Option<String> {
    #[cfg(feature = "cref")]
    {
        let (major, minor, patch) = krapfli_encoder::seeds::seed_encoder::version();
        Some(format!("google/brotli {major}.{minor}.{patch}"))
    }
    #[cfg(all(feature = "seed", not(feature = "cref")))]
    {
        let (major, minor, patch) = krapfli_encoder::seeds::seed_encoder::REFERENCE_VERSION;
        Some(format!(
            "krapfli-seed {} (google/brotli {major}.{minor}.{patch})",
            krapfli_encoder::seeds::seed_encoder::VERSION
        ))
    }
    #[cfg(not(feature = "seed"))]
    {
        None
    }
}

/// A string that changes whenever the bytes krapfli produces may change:
/// the crate version, [`OUTPUT_EPOCH`], and which seed encoder is built in
/// (`rs` for krapfli-seed, `cref` for the C encoder, `pure` for none). The
/// first two give the same bytes, but each names its own cache entries.
/// Equal fingerprints and equal options give equal output.
#[must_use]
pub fn encoder_fingerprint() -> String {
    let backend = if cfg!(feature = "cref") {
        "cref"
    } else if cfg!(feature = "seed") {
        "rs"
    } else {
        "pure"
    };
    format!("krapfli-{VERSION}+out{OUTPUT_EPOCH}.{backend}")
}

/// The `--version` line.
#[must_use]
pub fn text() -> String {
    format!("krapfli {VERSION}\n")
}

/// The `--version --json` object, one line.
#[must_use]
pub fn json() -> String {
    let doc = Json::Obj(Vec::from([
        ("schema", Json::Uint(SCHEMA)),
        ("type", Json::Str("version".to_string())),
        ("tool", Json::Str("krapfli".to_string())),
        ("version", Json::Str(VERSION.to_string())),
        (
            "reference_encoder",
            reference_encoder().map_or(Json::Null, Json::Str),
        ),
        ("encoder_fingerprint", Json::Str(encoder_fingerprint())),
    ]));
    let mut text = doc.render();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_names_version_and_epoch() {
        let f = encoder_fingerprint();
        assert!(f.starts_with(&format!("krapfli-{VERSION}+out{OUTPUT_EPOCH}.")));
        assert!(json().contains(&f));
        assert!(text().starts_with("krapfli "));
    }

    #[test]
    fn the_fingerprint_and_reference_name_the_seed_encoder() {
        let f = encoder_fingerprint();
        let backend = f.rsplit('.').next();
        let reference = reference_encoder();
        if cfg!(feature = "cref") {
            assert_eq!(backend, Some("cref"), "{f}");
            assert_eq!(reference.as_deref(), Some("google/brotli 1.2.1"));
        } else if cfg!(feature = "seed") {
            assert_eq!(backend, Some("rs"), "{f}");
            let reference = reference.unwrap_or_default();
            assert!(reference.starts_with("krapfli-seed "), "{reference}");
            assert!(reference.ends_with(" (google/brotli 1.2.1)"), "{reference}");
        } else {
            assert_eq!(backend, Some("pure"), "{f}");
            assert_eq!(reference, None);
        }
    }
}
