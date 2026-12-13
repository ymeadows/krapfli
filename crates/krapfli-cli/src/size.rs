// SPDX-License-Identifier: MIT
//! Parsing of byte sizes such as `512M` or `2G`.

/// Why a size string was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeError {
    /// No digits were given.
    NotANumber,
    /// The suffix is not one of `K`, `M`, `G` (optionally followed by `B` or `iB`).
    UnknownSuffix,
    /// The value does not fit in 64 bits.
    Overflow,
    /// The value is zero.
    Zero,
}

impl SizeError {
    /// A short, fixed description that never echoes the input.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NotANumber => "expected a number such as 512M or 2G",
            Self::UnknownSuffix => "unknown size suffix (use K, M, or G)",
            Self::Overflow => "size is too large",
            Self::Zero => "size must be greater than zero",
        }
    }
}

/// Parses a positive byte count: decimal digits followed by an optional
/// suffix `K`, `M`, or `G` (powers of 1024; case-insensitive; an optional
/// trailing `B` or `iB` is accepted).
///
/// # Errors
///
/// Returns a [`SizeError`] for empty or non-numeric text, unknown suffixes,
/// overflow, and zero.
pub fn parse_size(text: &str) -> Result<u64, SizeError> {
    let digits_end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, suffix) = text
        .split_at_checked(digits_end)
        .ok_or(SizeError::NotANumber)?;
    if digits.is_empty() {
        return Err(SizeError::NotANumber);
    }
    let base: u64 = digits.parse().map_err(|_| SizeError::Overflow)?;
    let shift: u32 = match suffix.to_ascii_lowercase().as_str() {
        "" | "b" => 0,
        "k" | "kb" | "kib" => 10,
        "m" | "mb" | "mib" => 20,
        "g" | "gb" | "gib" => 30,
        _ => return Err(SizeError::UnknownSuffix),
    };
    let multiplier = 1u64.checked_shl(shift).ok_or(SizeError::Overflow)?;
    let value = base.checked_mul(multiplier).ok_or(SizeError::Overflow)?;
    if value == 0 {
        return Err(SizeError::Zero);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_suffixed() {
        assert_eq!(parse_size("1"), Ok(1));
        assert_eq!(parse_size("1024"), Ok(1024));
        assert_eq!(parse_size("1K"), Ok(1024));
        assert_eq!(parse_size("2k"), Ok(2048));
        assert_eq!(parse_size("3M"), Ok(3 << 20));
        assert_eq!(parse_size("2G"), Ok(2 << 30));
        assert_eq!(parse_size("2GiB"), Ok(2 << 30));
        assert_eq!(parse_size("5mb"), Ok(5 << 20));
        assert_eq!(parse_size("7B"), Ok(7));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(parse_size(""), Err(SizeError::NotANumber));
        assert_eq!(parse_size("G"), Err(SizeError::NotANumber));
        assert_eq!(parse_size("-5"), Err(SizeError::NotANumber));
        assert_eq!(parse_size("1.5G"), Err(SizeError::UnknownSuffix));
        assert_eq!(parse_size("5T"), Err(SizeError::UnknownSuffix));
        assert_eq!(parse_size("0"), Err(SizeError::Zero));
        assert_eq!(parse_size("0G"), Err(SizeError::Zero));
    }

    #[test]
    fn overflow_is_detected() {
        assert_eq!(parse_size("99999999999999999999"), Err(SizeError::Overflow));
        assert_eq!(parse_size("17179869184G"), Err(SizeError::Overflow));
        assert_eq!(parse_size("18446744073709551615"), Ok(u64::MAX));
    }

    #[test]
    fn non_ascii_does_not_panic() {
        assert_eq!(parse_size("5\u{e9}"), Err(SizeError::UnknownSuffix));
        assert_eq!(parse_size("\u{e9}"), Err(SizeError::NotANumber));
    }

    #[test]
    fn reasons_are_fixed_texts() {
        assert_eq!(
            SizeError::NotANumber.reason(),
            "expected a number such as 512M or 2G"
        );
        assert_eq!(
            SizeError::UnknownSuffix.reason(),
            "unknown size suffix (use K, M, or G)"
        );
        assert_eq!(SizeError::Overflow.reason(), "size is too large");
        assert_eq!(SizeError::Zero.reason(), "size must be greater than zero");
    }
}
