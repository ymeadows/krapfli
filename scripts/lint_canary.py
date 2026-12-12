#!/usr/bin/env python3
"""Lint canary (SECURITY_ANALYSIS.md, section 4.2).

Compiles intentionally bad snippets from scripts/lint_canary/ under the workspace lint table and
the repo clippy.toml, and fails if any snippet does not trigger the lint named on its first line
(`// expect: <lint>`). This detects a silently renamed, removed, or downgraded lint after a
toolchain bump or a lint-table edit.

Snippets in scripts/lint_canary/disallowed/ test the clippy `disallowed-methods` and
`disallowed-macros` lists. They are checked only when the active clippy config has them: the
repo clippy.toml, or docs/proposed-clippy-disallowed.toml when CANARY_PROPOSED=1.

Usage: lint_canary.py [REPO_ROOT]    (env: CARGO_TARGET_DIR, CANARY_PROPOSED=1)
"""
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


def lints_from_workspace(cargo_toml: str) -> str:
    """Extract [workspace.lints.*] tables and rename them to [lints.*]."""
    out, keep = [], False
    for line in cargo_toml.splitlines():
        m = re.match(r"\[(.+)\]\s*$", line)
        if m:
            keep = m.group(1).startswith("workspace.lints")
            if keep:
                out.append("[" + m.group(1).replace("workspace.", "", 1) + "]")
            continue
        if keep:
            out.append(line)
    return "\n".join(out) + "\n"


def main() -> int:
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    canary = root / "scripts" / "lint_canary"
    clippy_toml = (root / "clippy.toml").read_text() if (root / "clippy.toml").exists() else ""
    proposed = root / "docs" / "proposed-clippy-disallowed.toml"
    use_disallowed = "disallowed-methods" in clippy_toml
    if not use_disallowed and os.environ.get("CANARY_PROPOSED") == "1" and proposed.exists():
        clippy_toml += "\n" + proposed.read_text()
        use_disallowed = True

    snippets = sorted(canary.glob("*.rs"))
    if use_disallowed:
        snippets += sorted((canary / "disallowed").glob("*.rs"))
    else:
        print("note: no disallowed-methods in clippy config; skipping disallowed/ snippets")

    expect = {}
    for s in snippets:
        first = s.read_text().splitlines()[0]
        m = re.match(r"//\s*expect:\s*(\S+)", first)
        if not m:
            print(f"error: {s} lacks an '// expect: <lint>' first line")
            return 2
        expect[s.stem] = (s, m.group(1))

    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        (tmp_path / "src").mkdir()
        (tmp_path / "conf").mkdir()
        (tmp_path / "conf" / "clippy.toml").write_text(clippy_toml)
        toolchain = root / "rust-toolchain.toml"
        if toolchain.exists():
            (tmp_path / "rust-toolchain.toml").write_text(toolchain.read_text())
        (tmp_path / "Cargo.toml").write_text(
            '[package]\nname = "lint_canary"\nversion = "0.0.0"\nedition = "2024"\n'
            "publish = false\n[workspace]\n\n"
            + lints_from_workspace((root / "Cargo.toml").read_text())
        )
        lib = []
        for name, (path, _) in expect.items():
            (tmp_path / "src" / f"{name}.rs").write_text(path.read_text())
            lib.append(f"pub mod {name};")
        (tmp_path / "src" / "lib.rs").write_text("\n".join(lib) + "\n")

        env = dict(os.environ, CLIPPY_CONF_DIR=str(tmp_path / "conf"))
        proc = subprocess.run(
            ["cargo", "clippy", "--keep-going", "--message-format=json", "--",
             "--cap-lints", "warn", "-W", "clippy::disallowed_methods",
             "-W", "clippy::disallowed_macros"],
            cwd=tmp_path, env=env, capture_output=True, text=True,
        )
        hits = {}
        for line in proc.stdout.splitlines():
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if msg.get("reason") != "compiler-message":
                continue
            m = msg["message"]
            code = (m.get("code") or {}).get("code")
            for span in m.get("spans", []):
                stem = Path(span["file_name"]).stem
                hits.setdefault(stem, set()).add(code)
        if not hits:
            print(proc.stderr[-2000:])
            print("error: clippy produced no diagnostics at all; the canary is broken")
            return 2

    failures = 0
    for name, (path, lint) in expect.items():
        status = "ok" if lint in hits.get(name, set()) else "MISSING"
        if status != "ok":
            failures += 1
        print(f"{status:8} {lint:40} {path.relative_to(root)}")
    print(f"lint canary: {len(expect) - failures}/{len(expect)} snippets triggered their lint")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
