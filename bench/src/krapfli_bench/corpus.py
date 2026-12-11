"""Corpus fetching, pinning and verification."""

from __future__ import annotations

import hashlib
import os
import shutil
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
import zipfile
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, replace
from pathlib import Path

from . import synthetic
from .manifest import FileEntry, Manifest

USER_AGENT = "krapfli-bench/0.1 (compression research; corpus fetch)"
ARCHIVE_DIR = ".archives"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def download(url: str, dest: Path, retries: int = 4) -> None:
    """Download ``url`` to ``dest`` (atomic rename), retrying transient failures."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    last: Exception | None = None
    for attempt in range(retries):
        tmp = dest.with_name(dest.name + f".part{os.getpid()}")
        try:
            req = urllib.request.Request(
                url, headers={"User-Agent": USER_AGENT, "Accept-Encoding": "identity"}
            )
            with urllib.request.urlopen(req, timeout=120) as resp, tmp.open("wb") as out:
                shutil.copyfileobj(resp, out, 1 << 20)
            tmp.replace(dest)
            return
        except (urllib.error.URLError, TimeoutError, ConnectionError, OSError) as exc:
            last = exc
            tmp.unlink(missing_ok=True)
            if isinstance(exc, urllib.error.HTTPError) and exc.code in (403, 404, 410):
                break
            time.sleep(2 * (attempt + 1))
    raise RuntimeError(f"download failed for {url}: {last}")


def archive_kind(url: str) -> str:
    low = url.lower().split("?")[0]
    if low.endswith(".zip"):
        return "zip"
    if low.endswith((".tar.gz", ".tgz")):
        return "tar"
    raise ValueError(f"unsupported archive type for {url}")


def archive_path(data_dir: Path, url: str) -> Path:
    name = hashlib.sha256(url.encode()).hexdigest()[:16] + "-" + url.rsplit("/", 1)[-1]
    return data_dir / ARCHIVE_DIR / name


def extract_member(archive: Path, kind: str, member: str) -> bytes:
    if kind == "zip":
        with zipfile.ZipFile(archive) as z:
            return z.read(member)
    with tarfile.open(archive, "r:gz") as t:
        names = {m.name.removeprefix("./"): m for m in t.getmembers()}
        m = names.get(member)
        if m is None:
            raise KeyError(f"{member} not in {archive.name}: {sorted(names)[:20]}")
        f = t.extractfile(m)
        if f is None:
            raise KeyError(f"{member} is not a regular file")
        return f.read()


def dest_path(data_dir: Path, entry: FileEntry) -> Path:
    return data_dir / entry.id


def _materialize(entry: FileEntry, data_dir: Path) -> bytes:
    """Produce the file bytes for an entry (download, extract or generate)."""
    if entry.generator:
        return synthetic.generate(entry.generator)
    if entry.member:
        arch = archive_path(data_dir, entry.url)
        if not arch.exists():
            download(entry.url, arch)
        return extract_member(arch, archive_kind(entry.url), entry.member)
    tmp = Path(tempfile.mkdtemp(prefix="krapfli-dl-", dir=str(data_dir)))
    try:
        part = tmp / "f"
        download(entry.url, part)
        return part.read_bytes()
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


@dataclass(frozen=True)
class FetchResult:
    entry: FileEntry
    status: str  # ok | cached | mismatch | error | pinned
    detail: str = ""


def fetch_one(entry: FileEntry, data_dir: Path, pin: bool = False) -> FetchResult:
    dest = dest_path(data_dir, entry)
    try:
        if entry.pinned and dest.exists() and dest.stat().st_size == entry.size:
            if sha256_file(dest) == entry.sha256:
                return FetchResult(entry, "cached")
        data = _materialize(entry, data_dir)
        digest = sha256_bytes(data)
        if pin and not entry.pinned:
            updated = replace(entry, sha256=digest, size=len(data))
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
            return FetchResult(updated, "pinned")
        if digest != entry.sha256 or len(data) != entry.size:
            return FetchResult(
                entry,
                "mismatch",
                f"expected sha256 {entry.sha256} size {entry.size}, got {digest} size {len(data)}",
            )
        dest.parent.mkdir(parents=True, exist_ok=True)
        tmp = dest.with_name(dest.name + ".tmp")
        tmp.write_bytes(data)
        tmp.replace(dest)
        return FetchResult(entry, "ok")
    except Exception as exc:  # report per-file, keep going
        return FetchResult(entry, "error", f"{type(exc).__name__}: {exc}")


def fetch_all(
    manifest: Manifest,
    entries: list[FileEntry],
    data_dir: Path,
    workers: int = 6,
    pin: bool = False,
    log: Callable[[str], None] = print,
) -> list[FetchResult]:
    data_dir.mkdir(parents=True, exist_ok=True)
    # Warm archives serially so concurrent members do not download the same archive twice.
    seen: set[str] = set()
    for e in entries:
        if e.member and e.url not in seen:
            seen.add(e.url)
            arch = archive_path(data_dir, e.url)
            if not arch.exists():
                log(f"downloading archive {e.url}")
                try:
                    download(e.url, arch)
                except RuntimeError as exc:
                    log(f"  archive failed: {exc}")
    results: list[FetchResult] = []

    def work(e: FileEntry) -> FetchResult:
        return fetch_one(e, data_dir, pin)

    with ThreadPoolExecutor(max_workers=workers) as pool:
        for res in pool.map(work, entries):
            results.append(res)
            if res.status not in ("cached", "ok", "pinned"):
                log(f"{res.status.upper():9} {res.entry.id}: {res.detail}")
    del manifest
    return results


def verify(entries: list[FileEntry], data_dir: Path) -> list[tuple[FileEntry, str]]:
    """Return (entry, problem) for every entry whose file is missing or wrong."""
    bad: list[tuple[FileEntry, str]] = []
    for e in entries:
        p = dest_path(data_dir, e)
        if not p.exists():
            bad.append((e, "missing"))
        elif p.stat().st_size != e.size:
            bad.append((e, f"size {p.stat().st_size} != {e.size}"))
        elif sha256_file(p) != e.sha256:
            bad.append((e, "sha256 mismatch"))
    return bad


def human(n: int) -> str:
    x = float(n)
    for unit in ("B", "KiB", "MiB", "GiB"):
        if x < 1024 or unit == "GiB":
            return f"{x:.0f} {unit}" if unit == "B" else f"{x:.1f} {unit}"
        x /= 1024
    return f"{n} B"
