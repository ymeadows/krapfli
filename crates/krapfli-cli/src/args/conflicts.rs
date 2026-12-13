// SPDX-License-Identifier: MIT
//! Option combinations that cannot work, each refused with the way out.

use super::{InputSpec, Options, OutputSpec, StatsTarget};
use crate::error::UsageError;

/// Combinations that cannot work, each with the way out in its message.
pub(super) fn check(o: &Options) -> Result<(), UsageError> {
    let stdin_count = o.inputs.iter().filter(|i| **i == InputSpec::Stdin).count();
    let rules: [(bool, &'static str); 12] = [
        (
            stdin_count > 0 && o.inputs.len() > 1,
            "'-' (standard input) must be the only input",
        ),
        (
            o.is_batch() && matches!(o.output, OutputSpec::Path(_)),
            "-o names one output file, so it needs exactly one input file; drop -o to write INPUT.br next to each input",
        ),
        (
            o.is_batch() && o.output == OutputSpec::Stdout,
            "-c writes one stream to standard output, so it needs exactly one input file",
        ),
        (
            o.is_batch() && o.stats_json.is_some(),
            "--stats-json describes one file, so it needs exactly one input; use --json for several files",
        ),
        (
            o.json && o.writes_to_stdout(),
            "--json writes records to standard output, which would also carry the compressed data; use -o FILE or drop --json",
        ),
        (
            o.json && o.stats_json == Some(StatsTarget::Stdout),
            "--json and --stats-json - both write to standard output; give --stats-json a file name",
        ),
        (
            o.stats_json == Some(StatsTarget::Stdout) && o.writes_to_stdout(),
            "--stats-json - cannot be used while compressed data goes to standard output",
        ),
        (
            o.quiet && o.verbose,
            "-q and -v cannot be combined; pick one",
        ),
        (
            o.if_smaller && o.writes_to_stdout(),
            "--if-smaller needs an output file; it cannot skip writing to standard output",
        ),
        (
            same_stats_and_output(o),
            "--stats-json and -o name the same file",
        ),
        (
            o.skip_existing && o.force,
            "--skip-existing keeps existing outputs and -f replaces them; pick one",
        ),
        (
            o.skip_existing && o.writes_to_stdout(),
            "--skip-existing needs an output file; it cannot skip writing to standard output",
        ),
    ];
    match rules.iter().find(|(bad, _)| *bad) {
        Some((_, why)) => Err(UsageError::Conflict(why)),
        None => Ok(()),
    }
}

fn same_stats_and_output(o: &Options) -> bool {
    matches!((&o.stats_json, &o.output), (Some(StatsTarget::Path(s)), OutputSpec::Path(p)) if s == p)
}
