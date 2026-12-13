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

/// The pinned reference encoder, for example `google/brotli 1.2.1`, or `None`
/// in a build without the `cref` feature.
#[must_use]
pub fn reference_encoder() -> Option<String> {
    #[cfg(feature = "cref")]
    {
        let (major, minor, patch) = krapfli_cref::version();
        Some(format!("google/brotli {major}.{minor}.{patch}"))
    }
    #[cfg(not(feature = "cref"))]
    {
        None
    }
}

/// A string that changes whenever the bytes krapfli produces may change:
/// the crate version, [`OUTPUT_EPOCH`], and whether the reference encoder is
/// built in. Equal fingerprints and equal options give equal output.
#[must_use]
pub fn encoder_fingerprint() -> String {
    let backend = if cfg!(feature = "cref") {
        "cref"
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
}
