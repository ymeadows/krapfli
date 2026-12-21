// SPDX-License-Identifier: MIT
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
use super::{
    COLOR_WORDS, Complete, Group, OPTIONS, OptSpec, SHELLS, by_long, by_short, flag, valued,
};
use std::collections::HashSet;

fn long(name: &str) -> &'static OptSpec {
    by_long(name).unwrap_or_else(|| panic!("no option {name}"))
}

#[test]
fn group_titles_are_the_help_headings() {
    let titles: Vec<&str> = Group::ALL.iter().map(|g| g.title()).collect();
    assert_eq!(
        titles,
        [
            "Input and output",
            "Compression",
            "Output and reporting",
            "Information"
        ]
    );
}

#[test]
fn every_group_lists_at_least_one_option() {
    for group in Group::ALL {
        assert!(OPTIONS.iter().any(|o| o.group == group), "{group:?}");
    }
}

#[test]
fn options_are_unique_by_long_name_and_short_letter() {
    let longs: HashSet<_> = OPTIONS.iter().map(|o| o.long).collect();
    assert_eq!(longs.len(), OPTIONS.len());
    let shorts: Vec<char> = OPTIONS.iter().filter_map(|o| o.short).collect();
    let unique: HashSet<_> = shorts.iter().collect();
    assert_eq!(unique.len(), shorts.len());
}

#[test]
fn every_option_is_well_formed() {
    for o in OPTIONS {
        assert!(o.long.starts_with("--") && o.long.len() > 2, "{}", o.long);
        assert!(!o.help.is_empty(), "{}", o.long);
        assert!(o.help.chars().count() <= 52, "{} help is too long", o.long);
        assert_eq!(o.detail, o.detail.trim(), "{}", o.long);
        // Value completion only makes sense for options that take a value.
        if o.complete != Complete::Nothing {
            assert!(o.value.is_some(), "{}", o.long);
        }
    }
}

#[test]
fn lookup_by_long_name_finds_each_option_and_rejects_others() {
    for o in OPTIONS {
        assert_eq!(by_long(o.long), Some(o));
    }
    assert_eq!(by_long("--nope"), None);
    assert_eq!(by_long("output"), None, "the leading dashes are required");
    assert_eq!(by_long("-o"), None);
    assert_eq!(by_long(""), None);
    assert_eq!(by_long("--OUTPUT"), None, "names are case sensitive");
}

#[test]
fn lookup_by_short_letter_finds_each_option_and_rejects_others() {
    for o in OPTIONS {
        if let Some(c) = o.short {
            assert_eq!(by_short(c), Some(o));
        }
    }
    assert_eq!(by_short('o').map(|o| o.long), Some("--output"));
    assert_eq!(by_short('c').map(|o| o.long), Some("--stdout"));
    assert_eq!(by_short('V').map(|o| o.long), Some("--version"));
    assert_eq!(by_short('h').map(|o| o.long), Some("--help"));
    assert_eq!(by_short('O'), None, "letters are case sensitive");
    assert_eq!(by_short('z'), None);
    assert_eq!(by_short('-'), None);
}

#[test]
fn flags_take_no_value_and_valued_options_name_a_placeholder() {
    for flag in [
        "--stdout",
        "--force",
        "--recursive",
        "--dry-run",
        "--quiet",
        "--help",
    ] {
        assert_eq!(long(flag).value, None, "{flag}");
    }
    assert_eq!(long("--output").value, Some("FILE"));
    assert_eq!(long("--jobs").value, Some("N"));
    assert_eq!(long("--min-size").value, Some("SIZE"));
    assert_eq!(long("--time-limit").value, Some("SECS"));
    assert_eq!(long("--stats-json").value, Some("PATH"));
    assert_eq!(long("--completions").value, Some("SHELL"));
}

#[test]
fn builders_set_group_help_and_defaults() {
    let flag = long("--force");
    assert_eq!(flag.group, Group::Files);
    assert_eq!(flag.short, Some('f'));
    assert_eq!(flag.detail, "");
    assert_eq!(flag.env, None);
    assert_eq!(flag.complete, Complete::Nothing);

    let valued = long("--seed");
    assert_eq!(valued.group, Group::Compression);
    assert_eq!(valued.short, None);
    assert_eq!(valued.value, Some("N"));
    assert_eq!(valued.detail, "");
    assert_eq!(valued.env, None);
}

#[test]
fn only_the_documented_options_read_an_environment_variable() {
    let with_env: Vec<(&str, &str)> = OPTIONS
        .iter()
        .filter_map(|o| o.env.map(|e| (o.long, e)))
        .collect();
    assert_eq!(
        with_env,
        [
            ("--jobs", "KRAPFLI_JOBS"),
            ("--effort", "KRAPFLI_EFFORT"),
            ("--threads", "KRAPFLI_THREADS"),
            ("--memory-limit", "KRAPFLI_MEMORY_LIMIT"),
        ]
    );
    // An environment default needs a value to default.
    assert!(
        OPTIONS
            .iter()
            .filter(|o| o.env.is_some())
            .all(|o| o.value.is_some())
    );
}

#[test]
fn completions_name_files_or_the_accepted_words() {
    assert_eq!(long("--output").complete, Complete::File);
    assert_eq!(long("--stats-json").complete, Complete::File);
    assert_eq!(long("--color").complete, Complete::Words(COLOR_WORDS));
    assert_eq!(long("--completions").complete, Complete::Words(SHELLS));
    assert_eq!(long("--effort").complete, Complete::Nothing);
    assert_eq!(COLOR_WORDS, ["auto", "always", "never"]);
    assert_eq!(SHELLS, ["bash", "zsh", "fish"]);
}

#[test]
fn detail_text_is_attached_where_help_is_not_enough() {
    assert!(long("--output").detail.contains("--force"));
    assert!(long("--stdout").detail.contains("terminal"));
    assert!(long("--skip-existing").detail.contains("rsync"));
    assert!(long("--threads").detail.contains("thread count"));
    assert!(long("--color").detail.contains("NO_COLOR"));
    assert_eq!(long("--min-size").detail, "");
    assert_eq!(long("--quiet").detail, "");
}

#[test]
fn synopsis_pads_missing_short_names_and_appends_the_placeholder() {
    assert_eq!(long("--jobs").synopsis(), "-j, --jobs N");
    assert_eq!(long("--min-size").synopsis(), "    --min-size SIZE");
    assert_eq!(long("--help").synopsis(), "-h, --help");
    assert_eq!(long("--no-color").synopsis(), "    --no-color");
    for o in OPTIONS {
        let s = o.synopsis();
        assert!(s.contains(o.long), "{}", o.long);
        assert_eq!(s.starts_with('-'), o.short.is_some(), "{}", o.long);
    }
}

#[test]
fn flag_builder_makes_a_valueless_option_with_no_extras() {
    let o = flag("--x", Some('x'), Group::Info, "help text");
    assert_eq!(o.long, "--x");
    assert_eq!(o.short, Some('x'));
    assert_eq!(o.value, None);
    assert_eq!(o.group, Group::Info);
    assert_eq!(o.help, "help text");
    assert_eq!((o.detail, o.env, o.complete), ("", None, Complete::Nothing));
    assert_eq!(o.synopsis(), "-x, --x");
}

#[test]
fn valued_builder_records_the_placeholder() {
    let o = valued("--y", None, "WORD", Group::Files, "h");
    assert_eq!(o.short, None);
    assert_eq!(o.value, Some("WORD"));
    assert_eq!(o.group, Group::Files);
    assert_eq!((o.detail, o.env, o.complete), ("", None, Complete::Nothing));
    assert_eq!(o.synopsis(), "    --y WORD");
}

#[test]
fn chained_modifiers_set_only_their_own_field() {
    let base = valued("--z", None, "N", Group::Compression, "h");
    let d = base.detail("more");
    assert_eq!(
        (d.detail, d.env, d.complete),
        ("more", None, Complete::Nothing)
    );
    let e = base.env("KRAPFLI_Z");
    assert_eq!(
        (e.detail, e.env, e.complete),
        ("", Some("KRAPFLI_Z"), Complete::Nothing)
    );
    let c = base.complete(Complete::File);
    assert_eq!((c.detail, c.env, c.complete), ("", None, Complete::File));
    assert_eq!(c.long, "--z");
    assert_eq!(c.value, Some("N"));
}
