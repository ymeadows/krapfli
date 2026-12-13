#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Inventory of lint suppressions in krapfli source.

Scans crates/*/src/**/*.rs for `#[allow(..)]`, `#![allow(..)]`, `#[expect(..)]`,
`#![expect(..)]`, and `cfg_attr(.., allow(..))`. Suppressions inside test code (files under
tests/, files named tests.rs or *_tests.rs, and `#[cfg(test)]` items) are listed but not
enforced. Every other suppression must carry `reason = "..."`; otherwise the script exits 1.

Usage: check_allows.py [--list] [ROOT]
"""
import re
import sys
from pathlib import Path

ATTR_START = re.compile(r"#!?\[\s*(?:cfg_attr\s*\([^\]]*?,\s*)?(allow|expect)\s*\(")
CFG_TEST = re.compile(r"#\[\s*cfg\s*\(\s*test\s*\)\s*\]")


def is_test_file(path: Path) -> bool:
    name = path.name
    return (
        "tests" in path.parts
        or name == "tests.rs"
        or name.endswith("_tests.rs")
        or name.endswith("_test.rs")
    )


def strip_comments_and_strings(text: str) -> str:
    """Blank out comments and string literals, preserving offsets and newlines."""
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if c == "/" and nxt == "/":
            j = text.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
        elif c == "/" and nxt == "*":
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            for k in range(i, min(j, n)):
                if out[k] != "\n":
                    out[k] = " "
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            for k in range(i + 1, min(j, n)):
                if out[k] != "\n":
                    out[k] = " "
            i = j + 1
        else:
            i += 1
    return "".join(out)


def test_ranges(clean: str):
    """Byte ranges of items annotated with #[cfg(test)] (brace matched)."""
    ranges = []
    for m in CFG_TEST.finditer(clean):
        i = m.end()
        depth = 0
        started = False
        while i < len(clean):
            ch = clean[i]
            if ch == "{":
                depth += 1
                started = True
            elif ch == "}":
                depth -= 1
                if started and depth == 0:
                    break
            elif ch == ";" and not started:
                break
            i += 1
        ranges.append((m.start(), i))
    return ranges


def attribute_text(raw: str, start: int) -> str:
    depth = 0
    for i in range(start, len(raw)):
        if raw[i] == "[":
            depth += 1
        elif raw[i] == "]":
            depth -= 1
            if depth == 0:
                return raw[start : i + 1]
    return raw[start:]


def main() -> int:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    list_all = "--list" in sys.argv
    root = Path(args[0]) if args else Path(".")
    bad, total, in_tests = [], 0, 0
    for path in sorted(root.glob("crates/*/src/**/*.rs")) + sorted(root.glob("crates/*/build.rs")):
        raw = path.read_text(encoding="utf-8", errors="replace")
        clean = strip_comments_and_strings(raw)
        ranges = test_ranges(clean)
        whole_file_test = is_test_file(path)
        for m in ATTR_START.finditer(clean):
            attr = attribute_text(raw, m.start())
            line = raw.count("\n", 0, m.start()) + 1
            test = whole_file_test or any(a <= m.start() <= b for a, b in ranges)
            # An inner attribute at the top of a file that is itself a #[cfg(test)] module is
            # covered by the module declaration in the parent; treat tests.rs as test code.
            has_reason = re.search(r"\breason\s*=", attr) is not None
            total += 1
            in_tests += test
            flat = " ".join(attr.split())
            if list_all:
                tag = "test" if test else ("ok" if has_reason else "MISSING-REASON")
                print(f"{path}:{line}: [{tag}] {flat}")
            if not test and not has_reason:
                bad.append((path, line, flat))
    for path, line, flat in bad:
        print(f"{path}:{line}: suppression without reason: {flat}")
    print(
        f"allow/expect inventory: {total} total, {in_tests} in test code, "
        f"{total - in_tests} outside tests, {len(bad)} without reason"
    )
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
