# SPDX-License-Identifier: MIT
"""On-disk result cache keyed by (file sha256, encoder id, encoder version hash)."""

from __future__ import annotations

import hashlib
import json
import os
import threading
from pathlib import Path
from typing import Any, cast

from .paths import cache_dir

CACHE_SCHEMA = 1


def cache_key(file_sha256: str, encoder_id: str, encoder_version: str) -> str:
    raw = f"{CACHE_SCHEMA}|{file_sha256}|{encoder_id}|{encoder_version}"
    return hashlib.sha256(raw.encode()).hexdigest()


def _path(key: str, root: Path | None = None) -> Path:
    return (root or cache_dir()) / "results" / key[:2] / f"{key}.json"


def load(key: str, root: Path | None = None) -> dict[str, Any] | None:
    p = _path(key, root)
    try:
        data = json.loads(p.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return cast("dict[str, Any]", data) if isinstance(data, dict) else None


def store(key: str, record: dict[str, Any], root: Path | None = None) -> None:
    p = _path(key, root)
    p.parent.mkdir(parents=True, exist_ok=True)
    tmp = p.with_name(p.name + f".{os.getpid()}.{threading.get_ident()}.tmp")
    tmp.write_text(json.dumps(record), encoding="utf-8")
    tmp.replace(p)
