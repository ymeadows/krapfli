// SPDX-License-Identifier: MIT
//! The parameters krapfli's seeds leave at their defaults (distance
//! parameters, literal context modeling) still match the C encoder, and
//! invalid parameters are rejected the same way as by `krapfli_cref`.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::disallowed_macros,
    clippy::excessive_nesting,
    reason = "test code may use plain arithmetic, indexing, and panicking std APIs"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

mod common;

use common::{random_bytes, text_like};

fn both(data: &[u8], params: &krapfli_seed::Params) -> (Vec<u8>, Vec<u8>) {
    let rust = krapfli_seed::compress(data, params).unwrap();
    let c = krapfli_cref::compress(
        data,
        &krapfli_cref::Params {
            quality: params.quality,
            lgwin: params.lgwin,
            lgblock: params.lgblock,
            size_hint: params.size_hint,
            disable_literal_context_modeling: params.disable_literal_context_modeling,
            npostfix: params.npostfix,
            ndirect: params.ndirect,
            ..krapfli_cref::Params::default()
        },
    )
    .unwrap();
    (rust, c)
}

#[test]
fn distance_parameters_and_context_modeling_match() {
    let inputs = [text_like(40_000, 3), random_bytes(20_000, 4)];
    let mut cases = 0;
    for data in &inputs {
        for quality in [10, 11] {
            for (npostfix, ndirect) in [
                (Some(0), Some(0)),
                (Some(1), Some(4)),
                (Some(3), Some(120)),
                (None, Some(12)),
                (Some(2), None),
            ] {
                for disable in [false, true] {
                    let params = krapfli_seed::Params {
                        quality,
                        lgwin: 18,
                        npostfix,
                        ndirect,
                        disable_literal_context_modeling: disable,
                        ..krapfli_seed::Params::default()
                    };
                    let (rust, c) = both(data, &params);
                    assert!(
                        rust == c,
                        "{params:?}: {} versus {} bytes",
                        rust.len(),
                        c.len()
                    );
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 40);
}

#[test]
fn invalid_parameters_are_rejected_with_a_message() {
    let base = krapfli_seed::Params::default();
    let cases = [
        (
            krapfli_seed::Params {
                quality: 9,
                ..base.clone()
            },
            "quality 9 is outside 10..=11",
        ),
        (
            krapfli_seed::Params {
                lgwin: 25,
                ..base.clone()
            },
            "lgwin 25 is outside 10..=24",
        ),
        (
            krapfli_seed::Params {
                lgwin: 9,
                ..base.clone()
            },
            "lgwin 9 is outside 10..=24",
        ),
        (
            krapfli_seed::Params {
                lgblock: 15,
                ..base.clone()
            },
            "lgblock 15 is neither 0 nor in 16..=24",
        ),
        (
            krapfli_seed::Params {
                size_hint: Some(1 << 32),
                ..base.clone()
            },
            "size_hint 4294967296 does not fit in 32 bits",
        ),
        (
            krapfli_seed::Params {
                npostfix: Some(4),
                ..base.clone()
            },
            "npostfix 4 is outside 0..=3",
        ),
        (
            krapfli_seed::Params {
                npostfix: Some(1),
                ndirect: Some(3),
                ..base.clone()
            },
            "ndirect 3 is not a multiple of 1<<1 up to 15<<1",
        ),
        (
            krapfli_seed::Params {
                ndirect: Some(16),
                ..base.clone()
            },
            "ndirect 16 is not a multiple of 1<<0 up to 15<<0",
        ),
    ];
    for (params, message) in cases {
        let error = krapfli_seed::compress(b"abc", &params).unwrap_err();
        assert_eq!(error.to_string(), message, "{params:?}");
        assert!(params.validate().is_err());
    }
    assert!(krapfli_seed::Params::new(10, 16).is_ok());
    assert_eq!(
        krapfli_seed::Params::new(12, 16).unwrap_err(),
        krapfli_seed::Error::InvalidQuality(12)
    );
    assert!(matches!(
        krapfli_seed::Params::new(11, 30),
        Err(krapfli_seed::Error::InvalidLgwin(30))
    ));
}

#[test]
fn empty_input_matches() {
    for quality in [10, 11] {
        let params = krapfli_seed::Params {
            quality,
            ..krapfli_seed::Params::default()
        };
        let (rust, c) = both(&[], &params);
        assert_eq!(rust, c);
    }
}
