// SPDX-License-Identifier: MIT
//! Exact error messages and parameter validation order of the wrapper. None of this needs the
//! reference binary.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli_cref::{Error, Mode, Params, compress};

#[test]
fn every_error_has_an_exact_message() {
    let cases: [(Error, &str); 10] = [
        (Error::InvalidQuality(12), "quality 12 is outside 0..=11"),
        (Error::InvalidLgwin(9), "lgwin 9 is outside 10..=24"),
        (
            Error::InvalidLgblock(3),
            "lgblock 3 is neither 0 nor in 16..=24",
        ),
        (
            Error::InvalidSizeHint(1 << 40),
            "size_hint 1099511627776 does not fit in 32 bits",
        ),
        (Error::InvalidNpostfix(4), "npostfix 4 is outside 0..=3"),
        (
            Error::InvalidNdirect {
                ndirect: 3,
                npostfix: 1,
            },
            "ndirect 3 is not a multiple of 1<<1 up to 15<<1",
        ),
        (Error::CreateFailed, "BrotliEncoderCreateInstance failed"),
        (
            Error::SetParameterFailed("lgwin"),
            "BrotliEncoderSetParameter rejected lgwin",
        ),
        (Error::CompressFailed, "BrotliEncoderCompressStream failed"),
        (Error::Stalled, "encoder made no progress"),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn validation_reports_the_first_violation_in_field_order() {
    let all_bad = Params {
        quality: 12,
        lgwin: 9,
        lgblock: 3,
        mode: Mode::Text,
        size_hint: Some(u64::MAX),
        disable_literal_context_modeling: true,
        npostfix: Some(9),
        ndirect: Some(1),
    };
    assert_eq!(all_bad.validate(), Err(Error::InvalidQuality(12)));
    let p = Params {
        quality: 5,
        ..all_bad.clone()
    };
    assert_eq!(p.validate(), Err(Error::InvalidLgwin(9)));
    let p = Params { lgwin: 16, ..p };
    assert_eq!(p.validate(), Err(Error::InvalidLgblock(3)));
    let p = Params { lgblock: 16, ..p };
    assert_eq!(p.validate(), Err(Error::InvalidSizeHint(u64::MAX)));
    let p = Params {
        size_hint: Some(u64::from(u32::MAX)),
        ..p
    };
    assert_eq!(p.validate(), Err(Error::InvalidNpostfix(9)));
    let p = Params {
        npostfix: Some(3),
        ndirect: Some(121),
        ..p
    };
    assert_eq!(
        p.validate(),
        Err(Error::InvalidNdirect {
            ndirect: 121,
            npostfix: 3
        })
    );
    let p = Params {
        ndirect: Some(120),
        ..p
    };
    assert_eq!(p.validate(), Ok(()));
}

#[test]
fn compress_rejects_invalid_params_before_calling_c() {
    let p = Params {
        quality: 12,
        ..Params::default()
    };
    assert_eq!(compress(b"abc", &p), Err(Error::InvalidQuality(12)));
}

#[test]
fn new_validates_quality_and_window() {
    assert_eq!(Params::new(12, 22), Err(Error::InvalidQuality(12)));
    assert_eq!(Params::new(5, 25), Err(Error::InvalidLgwin(25)));
    let p = Params::new(0, 10).unwrap();
    assert_eq!((p.quality, p.lgwin, p.lgblock), (0, 10, 0));
}
