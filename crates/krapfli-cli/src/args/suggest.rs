// SPDX-License-Identifier: MIT
//! "Did you mean" suggestions for mistyped options.

use super::spec::OPTIONS;

/// Edit distance (insertions, deletions, substitutions) between two short
/// ASCII-ish strings, by characters.
fn distance(a: &str, b: &str) -> usize {
    let b_chars: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut row: Vec<usize> = Vec::new();
        row.push(i.saturating_add(1));
        for (j, cb) in b_chars.iter().enumerate() {
            let substitute = prev
                .get(j)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(usize::from(ca != *cb));
            let delete = prev
                .get(j.saturating_add(1))
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let insert = row.last().copied().unwrap_or(usize::MAX).saturating_add(1);
            row.push(substitute.min(delete).min(insert));
        }
        prev = row;
    }
    prev.last().copied().unwrap_or(0)
}

/// The long option (with dashes) closest to `typed`, if one is
/// close enough to be a plausible typo. Matching ignores leading dashes, so
/// `-effort` suggests `--effort`.
#[must_use]
pub fn nearest_option(typed: &str) -> Option<&'static str> {
    let bare = typed.trim_start_matches('-');
    let bare = bare.split_once('=').map_or(bare, |(name, _)| name);
    if bare.is_empty() {
        return None;
    }
    let limit = (bare.chars().count() / 3).clamp(2, 3);
    OPTIONS
        .iter()
        .map(|o| (distance(bare, o.long.trim_start_matches('-')), o.long))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        assert_eq!(distance("", ""), 0);
        assert_eq!(distance("abc", ""), 3);
        assert_eq!(distance("", "ab"), 2);
        assert_eq!(distance("effort", "effort"), 0);
        assert_eq!(distance("efort", "effort"), 1);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn suggestions() {
        assert_eq!(nearest_option("--efort"), Some("--effort"));
        assert_eq!(nearest_option("-effort"), Some("--effort"));
        assert_eq!(nearest_option("--treads"), Some("--threads"));
        assert_eq!(nearest_option("--recursiv"), Some("--recursive"));
        assert_eq!(nearest_option("--jsno"), Some("--json"));
        assert_eq!(nearest_option("--output=x"), Some("--output"));
        assert_eq!(nearest_option("--zzzzzzzz"), None);
        assert_eq!(nearest_option("--"), None);
        assert_eq!(nearest_option("-z"), None);
    }

    #[test]
    fn longer_names_tolerate_more_edits() {
        // Three edits: allowed from nine letters on, not below six.
        assert_eq!(nearest_option("--recursixxx"), Some("--recursive"));
        assert_eq!(nearest_option("--effxxx"), None);
        assert_eq!(nearest_option("--effxrt"), Some("--effort"));
    }
}
