# SPDX-License-Identifier: MIT
"""Encoder abstraction: named command templates plus the parameter-search encoder."""

from __future__ import annotations

import hashlib
import os
import shlex
import shutil
import tomllib
from collections.abc import Callable, Mapping
from concurrent.futures import Executor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Protocol

from .corpus import sha256_file
from .manifest import FileEntry
from .measure import run_measured
from .paths import bench_dir, ref_brotli, ref_refenc, repo_root
from .refrun import slot

SEARCH_ALGORITHM_VERSION = "1"


def _empty_extra() -> dict[str, object]:
    return {}


@dataclass(frozen=True)
class CompressOutcome:
    ok: bool
    compressed_bytes: int = 0
    wall_s: float = 0.0
    cpu_s: float = 0.0
    max_rss_bytes: int = 0
    error: str = ""
    extra: dict[str, object] = field(default_factory=_empty_extra)
    skipped: bool = False


@dataclass(frozen=True)
class CompressJob:
    entry: FileEntry
    src: Path
    out: Path  # where the compressed bytes must end up
    work_dir: Path
    inner: Executor  # executor for fan-out inside an encoder (parameter search)


class Encoder(Protocol):
    @property
    def name(self) -> str: ...

    @property
    def description(self) -> str: ...

    def version(self) -> str:
        """Stable hash of everything that can change this encoder's output or timing."""
        ...

    def compress(self, job: CompressJob) -> CompressOutcome: ...


def _file_hash_or_empty(path: str) -> str:
    resolved = shutil.which(path) or path
    p = Path(resolved)
    if p.is_file():
        return sha256_file(p)
    return ""


def placeholders() -> dict[str, str]:
    """Values for ``{brotli}``, ``{refenc}`` and ``{root}`` in command templates."""
    return {
        "brotli": str(ref_brotli()),
        "refenc": str(ref_refenc()),
        "root": str(repo_root()),
    }


@dataclass(frozen=True)
class CmdEncoder:
    """Encoder defined by an argv template with ``{in}``, ``{out}`` and ``{size}``."""

    name: str
    template: str
    description: str = ""
    extra_version: str = ""

    def argv(self, src: Path, out: Path, size: int) -> list[str]:
        subs = {**placeholders(), "in": str(src), "out": str(out), "size": str(size)}
        tokens = shlex.split(self.template)
        res: list[str] = []
        for tok in tokens:
            for k, v in subs.items():
                tok = tok.replace("{" + k + "}", v)
            res.append(tok)
        return res

    def version(self) -> str:
        h = hashlib.sha256()
        h.update(self.template.encode())
        h.update(self.extra_version.encode())
        toks = shlex.split(self.template)
        if toks:
            exe = toks[0]
            for k, v in placeholders().items():
                exe = exe.replace("{" + k + "}", v)
            h.update(_file_hash_or_empty(exe).encode())
        return h.hexdigest()[:16]

    def compress(self, job: CompressJob) -> CompressOutcome:
        job.out.unlink(missing_ok=True)
        argv = self.argv(job.src, job.out, job.entry.size)
        with slot():
            st = run_measured(argv, timeout_s=7200)
        if not st.ok:
            return CompressOutcome(False, error=f"exit {st.returncode}: {st.stderr.strip()}")
        if not job.out.exists():
            return CompressOutcome(False, error="encoder did not create the output file")
        return CompressOutcome(
            True,
            compressed_bytes=job.out.stat().st_size,
            wall_s=st.wall_s,
            cpu_s=st.cpu_s,
            max_rss_bytes=st.max_rss_bytes,
        )


# `ref-q11` pins the library default window (lgwin 22). `ref-q11-cli` is what a user gets from
# `brotli -q 11 FILE`: with no --lgwin the CLI derives the window from the input size (smallest
# window whose backward limit 2^w - 16 covers the file, at most 24) and sets the size hint.
REF_Q11_TEMPLATE = "{brotli} -q 11 -w 22 -f -o {out} {in}"
REF_Q11_CLI_TEMPLATE = "{brotli} -q 11 -f -o {out} {in}"
REF_Q11_W24_TEMPLATE = "{brotli} -q 11 -w 24 -f -o {out} {in}"


def builtin_encoders(max_search_bytes: int = 0) -> dict[str, Encoder]:
    from .search_encoder import SearchEncoder  # noqa: PLC0415  (circular import)

    encs: dict[str, Encoder] = {
        "ref-q11": CmdEncoder(
            "ref-q11",
            REF_Q11_TEMPLATE,
            "Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22)",
        ),
        "ref-q11-cli": CmdEncoder(
            "ref-q11-cli",
            REF_Q11_CLI_TEMPLATE,
            "Unmodified Google Brotli v1.2.1 CLI, quality 11, stock CLI window rule "
            "(no --lgwin: size-derived window, at most 24)",
        ),
        "ref-q11-w24": CmdEncoder(
            "ref-q11-w24",
            REF_Q11_W24_TEMPLATE,
            "Unmodified Google Brotli v1.2.1 CLI, quality 11, lgwin 24",
        ),
        "ref-best": SearchEncoder("ref-best", "quick", max_search_bytes),
        "ref-best-full": SearchEncoder("ref-best-full", "full", max_search_bytes),
    }
    return encs


def load_encoder_file(path: Path) -> dict[str, Encoder]:
    """Load extra named command encoders from a TOML file.

    Format::

        [encoders.my-encoder]
        cmd = "{root}/target/release/krapfli {in} -o {out}"
        description = "optional"
        version = "optional free-form tag mixed into the cache key"
    """
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    out: dict[str, Encoder] = {}
    for name, spec in data.get("encoders", {}).items():
        out[name] = CmdEncoder(
            name=name,
            template=str(spec["cmd"]),
            description=str(spec.get("description", "")),
            extra_version=str(spec.get("version", "")),
        )
    return out


def default_encoder_file() -> Path:
    return bench_dir() / "encoders.toml"


def resolve_encoders(
    names: list[str],
    encoder_file: Path | None = None,
    max_search_bytes: int = 0,
    lookup_extra: Callable[[], Mapping[str, Encoder]] | None = None,
) -> list[Encoder]:
    """Turn ``--encoders`` tokens into encoder objects.

    Tokens are built-in names, names from the encoder file, or ``cmd:[NAME=]TEMPLATE``.
    """
    available: dict[str, Encoder] = dict(builtin_encoders(max_search_bytes))
    ef = encoder_file or default_encoder_file()
    if ef.exists():
        available.update(load_encoder_file(ef))
    if lookup_extra is not None:
        available.update(lookup_extra())
    chosen: list[Encoder] = []
    for tok in names:
        if tok.startswith("cmd:"):
            body = tok[4:]
            name, sep, template = body.partition("=")
            if not sep or " " in name or "{" in name or "/" in name:
                template = body
                name = "cmd-" + hashlib.sha256(template.encode()).hexdigest()[:8]
            chosen.append(CmdEncoder(name, template, f"ad hoc command: {template}"))
        elif tok in available:
            chosen.append(available[tok])
        else:
            raise SystemExit(f"unknown encoder {tok!r}; known: {', '.join(sorted(available))}")
    return chosen


def ensure_tools() -> None:
    for p in (ref_brotli(), ref_refenc()):
        if not (p.is_file() and os.access(p, os.X_OK)):
            raise SystemExit(f"missing {p}; run scripts/fetch_upstream.sh")
