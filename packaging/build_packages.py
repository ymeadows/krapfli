#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Turn the release archives into npm packages, Python wheels, and a Homebrew formula.

Every package manager ships the same binaries as the GitHub release; nothing is compiled here.
Standard library only, so the publishing jobs install nothing.

    build_packages.py {npm,wheels,formula,all} --version X.Y.Z --dist DIR --out DIR

DIR given to --dist holds krapfli-vX.Y.Z-TARGET.tar.gz for every target below.
"""

import argparse
import base64
import hashlib
import json
import re
import shutil
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "https://github.com/ymeadows/krapfli"
SUMMARY = "Ultra-high-effort Brotli encoder that emits standard RFC 7932 streams"

# target: (npm os, npm cpu, wheel platform tag). The Linux binaries are static, so one binary
# satisfies both the manylinux and the musllinux tags.
TARGETS = {
    "x86_64-unknown-linux-musl": (
        "linux", "x64", "manylinux2014_x86_64.manylinux_2_17_x86_64.musllinux_1_1_x86_64",
    ),
    "aarch64-unknown-linux-musl": (
        "linux", "arm64", "manylinux2014_aarch64.manylinux_2_17_aarch64.musllinux_1_1_aarch64",
    ),
    "x86_64-apple-darwin": ("darwin", "x64", "macosx_10_12_x86_64"),
    "aarch64-apple-darwin": ("darwin", "arm64", "macosx_11_0_arm64"),
}
# In publishing order: the plugins depend on the Node package.
NPM_SOURCES = ("node", "vite", "webpack")
ABOUT = f"""\
# krapfli

{SUMMARY}. It spends far more CPU time than `brotli -q 11` to produce a smaller file that every
Brotli decoder reads unchanged.

{{detail}}

Documentation: {REPO}
"""


def archive_path(dist: Path, version: str, target: str) -> Path:
    return dist / f"krapfli-v{version}-{target}.tar.gz"


def read_member(dist: Path, version: str, target: str, name: str) -> bytes:
    """One regular file from a release archive, read without extracting anything to disk."""
    with tarfile.open(archive_path(dist, version, target)) as tar:
        member = tar.extractfile(f"krapfli-v{version}-{target}/{name}")
        if member is None:
            raise SystemExit(f"{name} in the {target} archive is not a regular file")
        return member.read()


def write_json(path: Path, data: dict) -> None:
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def npm_platform(dist: Path, out: Path, version: str, target: str) -> str:
    """Write the package that carries the binary for one platform, and return its name."""
    os_name, cpu, _ = TARGETS[target]
    short = f"krapfli-{os_name}-{cpu}"
    package = out / f"1-{short}"
    (package / "bin").mkdir(parents=True)
    binary = package / "bin" / "krapfli"
    binary.write_bytes(read_member(dist, version, target, "krapfli"))
    binary.chmod(0o755)
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.md"):
        (package / name).write_bytes(read_member(dist, version, target, name))
    detail = f"This package holds the {os_name} {cpu} binary. Install `krapfli` instead of this package."
    (package / "README.md").write_text(ABOUT.format(detail=detail), encoding="utf-8")
    write_json(package / "package.json", {
        "name": f"@ymeadows/{short}",
        "version": version,
        "description": f"The {os_name} {cpu} binary for krapfli",
        "license": "MIT",
        "author": "Y Meadows",
        # npm checks this against the building repository when it records provenance.
        "repository": {"type": "git", "url": f"git+{REPO}.git"},
        "homepage": f"{REPO}#readme",
        "os": [os_name],
        "cpu": [cpu],
        "files": ["bin", "README.md", "LICENSE", "THIRD_PARTY_NOTICES.md"],
        "preferUnplugged": True,
        "publishConfig": {"access": "public"},
    })
    return f"@ymeadows/{short}"


def build_npm(dist: Path, out: Path, version: str) -> None:
    """Write one directory per package; their names sort in publishing order."""
    platforms = {npm_platform(dist, out, version, target): version for target in TARGETS}
    for index, source in enumerate(NPM_SOURCES, start=2):
        origin = ROOT / "integrations" / source
        package = out / f"{index}-{source}"
        shutil.copytree(origin, package, ignore=shutil.ignore_patterns("node_modules", "test"))
        manifest = json.loads((origin / "package.json").read_text(encoding="utf-8"))
        if manifest["version"] != version:
            raise SystemExit(f"integrations/{source} is {manifest['version']}, expected {version}")
        if source == "node":
            # Added here, not in the repository: a lockfile cannot name a version of these
            # packages before it is published, so `npm ci` would fail on every version bump.
            manifest["optionalDependencies"] = platforms
        # Nothing in these belongs in a published package.
        manifest.pop("scripts", None)
        manifest.pop("devDependencies", None)
        write_json(package / "package.json", manifest)


def wheel_entry(archive: zipfile.ZipFile, name: str, data: bytes, mode: int, records: list[str]) -> None:
    info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))  # a fixed time keeps the wheel reproducible
    info.external_attr = (0o100000 | mode) << 16
    info.compress_type = zipfile.ZIP_DEFLATED
    archive.writestr(info, data)
    digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
    records.append(f"{name},sha256={digest},{len(data)}")


def build_wheels(dist: Path, out: Path, version: str) -> None:
    detail = "This package installs the `krapfli` command. It has no Python API."
    metadata = (
        f"Metadata-Version: 2.4\nName: krapfli\nVersion: {version}\nSummary: {SUMMARY}\n"
        "Author: Y Meadows\nLicense-Expression: MIT\nLicense-File: LICENSE\n"
        "License-File: THIRD_PARTY_NOTICES.md\nKeywords: brotli,compression,zopfli,encoder\n"
        f"Project-URL: Repository, {REPO}\n"
        f"Project-URL: Changelog, {REPO}/blob/main/CHANGELOG.md\n"
        "Requires-Python: >=3.8\nDescription-Content-Type: text/markdown\n\n"
        + ABOUT.format(detail=detail)
    )
    for target, (_, _, platform) in TARGETS.items():
        tags = "".join(f"Tag: py3-none-{tag}\n" for tag in platform.split("."))
        info = f"krapfli-{version}.dist-info"
        records: list[str] = []
        with zipfile.ZipFile(out / f"krapfli-{version}-py3-none-{platform}.whl", "w") as wheel:
            binary = read_member(dist, version, target, "krapfli")
            wheel_entry(wheel, f"krapfli-{version}.data/scripts/krapfli", binary, 0o755, records)
            for name in ("LICENSE", "THIRD_PARTY_NOTICES.md"):
                data = read_member(dist, version, target, name)
                wheel_entry(wheel, f"{info}/licenses/{name}", data, 0o644, records)
            header = f"Wheel-Version: 1.0\nGenerator: krapfli\nRoot-Is-Purelib: false\n{tags}"
            wheel_entry(wheel, f"{info}/WHEEL", header.encode(), 0o644, records)
            wheel_entry(wheel, f"{info}/METADATA", metadata.encode(), 0o644, records)
            record = "\n".join([*records, f"{info}/RECORD,,", ""])
            wheel_entry(wheel, f"{info}/RECORD", record.encode(), 0o644, [])


def build_formula(dist: Path, out: Path, version: str) -> None:
    text = (ROOT / "packaging" / "krapfli.rb.in").read_text(encoding="utf-8")
    text = text.replace("@VERSION@", version)
    for target in TARGETS:
        digest = hashlib.sha256(archive_path(dist, version, target).read_bytes()).hexdigest()
        text = text.replace(f"@SHA256:{target}@", digest)
    if "@" in text:
        raise SystemExit("krapfli.rb.in has a placeholder that was not filled in")
    (out / "krapfli.rb").write_text(text, encoding="utf-8")


BUILDERS = {"npm": build_npm, "wheels": build_wheels, "formula": build_formula}


def main() -> int:
    parser = argparse.ArgumentParser(description="Build packages from the release archives.")
    parser.add_argument("kind", choices=[*BUILDERS, "all"])
    parser.add_argument("--version", required=True)
    parser.add_argument("--dist", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    if not re.fullmatch(r"\d+\.\d+\.\d+", args.version):
        # PyPI and npm spell pre-releases differently, so they are not published.
        raise SystemExit(f"not a release version: {args.version}")
    for kind in BUILDERS if args.kind == "all" else [args.kind]:
        out = args.out / kind
        out.mkdir(parents=True)
        BUILDERS[kind](args.dist, out, args.version)
    return 0


if __name__ == "__main__":
    sys.exit(main())
