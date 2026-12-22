// SPDX-License-Identifier: MIT
//! Defaults from environment variables. Flags always take precedence; an
//! empty variable counts as unset.

use crate::error::UsageError;
use std::ffi::OsString;

/// Looks up an environment variable.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// An environment with no variables set.
#[must_use]
pub fn no_env(_name: &str) -> Option<OsString> {
    None
}

/// `flag` if given, otherwise the parsed value of `var` if set and not empty.
///
/// # Errors
///
/// Returns [`UsageError::InvalidEnv`] naming `var` when its value is used and invalid.
pub(super) fn or_env<T>(
    flag: Option<T>,
    env: Env<'_>,
    var: &'static str,
    parse: impl Fn(&str) -> Result<T, &'static str>,
) -> Result<Option<T>, UsageError> {
    if flag.is_some() {
        return Ok(flag);
    }
    let Some(raw) = env(var).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let text = raw.to_str().ok_or(UsageError::InvalidEnv {
        var,
        reason: "value is not valid UTF-8",
    })?;
    parse(text.trim())
        .map(Some)
        .map_err(|reason| UsageError::InvalidEnv { var, reason })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_environment_has_no_variables() {
        assert_eq!(no_env("KRAPFLI_EFFORT"), None);
        assert_eq!(no_env("PATH"), None);
    }
}
