#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The single local quality gate for krapfli. CI runs this same script.
#
# Steps run in this order; every step runs even if an earlier one fails, and a summary table
# is printed at the end. The exit status is 1 if any step failed.
#
#   fmt          cargo fmt --all -- --check
#   clippy       cargo clippy --workspace --all-targets --all-features -- -D warnings
#   doc          cargo doc --workspace --no-deps --all-features with RUSTDOCFLAGS=-D warnings
#   test         cargo test --workspace --all-features (unit, integration, doc tests)
#   deny         cargo deny check (advisories, licenses, bans, sources)
#   audit        cargo audit
#   typos        typos (spell check, config in _typos.toml)
#   machete      cargo machete (unused dependencies)
#   file-length  no .rs file over MAX_RS_LINES (default 600) under crates/*/src, except
#                crates/krapfli-seed (adopted code, kept in its upstream file layout so that
#                upstream changes stay easy to compare) with MAX_SEED_RS_LINES (default 1150)
#   allows       #[allow]/#[expect] outside test code must carry a reason
#   vet          every dependency has an audit or exemption in supply-chain/
#   spdx         every tracked source file carries an SPDX license line
#   canary       scripts/lint_canary.py: intentionally bad snippets must still be rejected
#
# Skip a step by setting SKIP_<NAME>=1, with NAME in upper case and '-' replaced by '_':
#   SKIP_TEST=1 SKIP_AUDIT=1 scripts/check.sh
# Run only some steps with ONLY="fmt clippy" scripts/check.sh.
#
# Other environment variables:
#   MAX_RS_LINES=600         file-length limit
#   MAX_SEED_RS_LINES=1150   file-length limit for crates/krapfli-seed
#   CARGO_BUILD_JOBS=N       parallelism for cargo (also used for test threads via cargo)
#   FETCH_UPSTREAM=1         run scripts/fetch_upstream.sh first (builds the reference brotli binary
#                            that the krapfli-cref and differential tests need)
#   ALLOW_MISSING_TOOLS=1    mark a step SKIP instead of FAIL when its tool is not installed
#   CARGO_TEST_ARGS="..."    extra arguments for `cargo test` (for example "-- --skip slow")
#   KEEP_GOING=0             stop at the first failing step instead of running all of them
# shellcheck disable=SC2329  # step_* functions are invoked indirectly by run_step
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

MAX_RS_LINES="${MAX_RS_LINES:-600}"
MAX_SEED_RS_LINES="${MAX_SEED_RS_LINES:-1150}"
KEEP_GOING="${KEEP_GOING:-1}"
ALLOW_MISSING_TOOLS="${ALLOW_MISSING_TOOLS:-0}"
ONLY="${ONLY:-}"

RESULT_NAMES=()
RESULT_STATUS=()
RESULT_SECS=()
RESULT_NOTE=()
FAILED=0

record() { # name status secs note
  RESULT_NAMES+=("$1")
  RESULT_STATUS+=("$2")
  RESULT_SECS+=("$3")
  RESULT_NOTE+=("$4")
}

wanted() {
  local name="$1" var
  var="SKIP_$(printf '%s' "$name" | tr 'a-z-' 'A-Z_')"
  if [[ -n "$ONLY" ]]; then
    case " $ONLY " in *" $name "*) ;; *) return 1 ;; esac
  fi
  [[ "${!var:-0}" != "1" ]]
}

need_tool() { # command-name
  command -v "$1" >/dev/null 2>&1
}

run_step() { # name tool-check-cmd function
  local name="$1" tool="$2" fn="$3" start rc=0
  if ! wanted "$name"; then
    record "$name" SKIP 0 "skipped by flag"
    return 0
  fi
  if [[ -n "$tool" ]] && ! need_tool "$tool"; then
    if [[ "$ALLOW_MISSING_TOOLS" == "1" ]]; then
      record "$name" SKIP 0 "$tool not installed"
    else
      echo "error: '$tool' is not installed (set ALLOW_MISSING_TOOLS=1 to skip)" >&2
      record "$name" FAIL 0 "$tool not installed"
      FAILED=1
    fi
    return 0
  fi
  echo
  echo "=== $name ==="
  start=$SECONDS
  "$fn" || rc=$?
  if [[ $rc -eq 0 ]]; then
    record "$name" PASS $((SECONDS - start)) ""
  else
    record "$name" FAIL $((SECONDS - start)) "exit $rc"
    FAILED=1
    if [[ "$KEEP_GOING" != "1" ]]; then
      print_summary
      exit 1
    fi
  fi
}

step_fmt() { cargo fmt --all -- --check; }

step_clippy() {
  cargo clippy --workspace --all-targets --all-features -- -D warnings
}

step_doc() {
  RUSTDOCFLAGS="${RUSTDOCFLAGS:-} -D warnings" \
    cargo doc --workspace --no-deps --all-features
}

step_test() {
  # shellcheck disable=SC2086
  cargo test --workspace --all-features ${CARGO_TEST_ARGS:-}
}

step_deny() { cargo deny check; }

step_vet() { cargo vet --locked; }
step_audit() {
  cargo audit
  # The fuzz crate has its own lockfile (it is not a workspace member).
  cargo audit --file fuzz/Cargo.lock
}

step_typos() { typos; }

step_machete() { cargo machete crates; }

step_file_length() {
  local over=0 f n limit
  while IFS= read -r f; do
    n="$(wc -l <"$f" | tr -d ' ')"
    limit="$MAX_RS_LINES"
    if [[ "$f" == crates/krapfli-seed/* ]]; then limit="$MAX_SEED_RS_LINES"; fi
    if ((n > limit)); then
      echo "$f: $n lines (limit $limit)"
      over=$((over + 1))
    fi
  done < <(find crates -path '*/src/*' -name '*.rs' -type f | sort)
  if ((over > 0)); then
    echo "$over file(s) over the line limit"
    return 1
  fi
  echo "all .rs files under crates/*/src are at most $MAX_RS_LINES lines" \
    "($MAX_SEED_RS_LINES in crates/krapfli-seed)"
}

step_allows() { python3 scripts/check_allows.py "$ROOT"; }
step_spdx() { python3 scripts/check_spdx.py; }

step_canary() { python3 scripts/lint_canary.py "$ROOT"; }

print_summary() {
  local i
  echo
  echo "Quality gate summary"
  printf '%-12s %-6s %6s  %s\n' STEP STATUS SECS NOTE
  printf '%-12s %-6s %6s  %s\n' ------------ ------ ------ ----
  for i in "${!RESULT_NAMES[@]}"; do
    printf '%-12s %-6s %6s  %s\n' \
      "${RESULT_NAMES[$i]}" "${RESULT_STATUS[$i]}" "${RESULT_SECS[$i]}" "${RESULT_NOTE[$i]}"
  done
  echo
  if [[ "$FAILED" == "0" ]]; then echo "RESULT: PASS"; else echo "RESULT: FAIL"; fi
}

if [[ "${FETCH_UPSTREAM:-0}" == "1" ]]; then
  scripts/fetch_upstream.sh
fi

run_step fmt cargo step_fmt
run_step clippy cargo step_clippy
run_step doc cargo step_doc
run_step test cargo step_test
run_step deny cargo-deny step_deny
run_step audit cargo-audit step_audit
run_step vet cargo-vet step_vet
run_step typos typos step_typos
run_step machete cargo-machete step_machete
run_step file-length "" step_file_length
run_step allows python3 step_allows
run_step spdx python3 step_spdx
run_step canary python3 step_canary

print_summary
exit "$FAILED"
