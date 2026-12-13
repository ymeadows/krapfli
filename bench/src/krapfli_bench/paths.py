# SPDX-License-Identifier: MIT
"""Repository path helpers."""

from __future__ import annotations

import os
from pathlib import Path


def repo_root() -> Path:
    """Return the repository root (the directory that holds ``bench/`` and ``corpus/``)."""
    env = os.environ.get("KRAPFLI_ROOT")
    if env:
        return Path(env).resolve()
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / "bench").is_dir() and (parent / "corpus").is_dir():
            return parent
    # Fallback for an editable install: src/krapfli_bench/paths.py -> repo is 4 levels up.
    return here.parents[3]


def corpus_dir() -> Path:
    return repo_root() / "corpus"


def corpus_data_dir() -> Path:
    return corpus_dir() / "data"


def manifest_path() -> Path:
    return corpus_dir() / "manifest.toml"


def bench_dir() -> Path:
    return repo_root() / "bench"


def cache_dir() -> Path:
    return bench_dir() / ".cache"


def ref_dir() -> Path:
    return repo_root() / "third_party" / "build" / "ref"


def ref_brotli() -> Path:
    return ref_dir() / "brotli"


def ref_refenc() -> Path:
    return ref_dir() / "refenc"
