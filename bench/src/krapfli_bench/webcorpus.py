# SPDX-License-Identifier: MIT
"""Build the ``web`` split of the corpus manifest from pinned npm tarballs and doc archives.

Usage (from ``bench/``; ``-I`` keeps the current directory and user site off ``sys.path``)::

    uv run python -I scripts/make_web_corpus.py resolve NAME [NAME ...]   # print toml stanzas
    uv run python -I scripts/make_web_corpus.py build [--dry-run]         # download, select, pin

``corpus/web-packages.toml`` lists the sources. ``build`` downloads each tarball into
``corpus/data/.archives`` (the same cache ``krapfli-bench corpus fetch`` uses), picks the files a
site would serve with deterministic rules, writes them into ``corpus/data``, and replaces every
``split = "web"`` entry of ``corpus/manifest.toml``. Other entries are left byte for byte alone.

Archives are untrusted. Members are only ever read through ``tarfile`` into memory: no path from
an archive is used on disk, only regular files are considered, sizes are checked from the header
and while reading, and nothing from a package is executed.
"""

from __future__ import annotations

import argparse
import base64
import fnmatch
import hashlib
import json
import re
import sys
import tarfile
import tomllib
import urllib.error
import urllib.request
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from functools import partial
from pathlib import Path
from typing import cast

from krapfli_bench import corpus as corpus_mod
from krapfli_bench import manifest as manifest_mod
from krapfli_bench.paths import corpus_data_dir, corpus_dir, manifest_path

REGISTRY = "https://registry.npmjs.org"
MIN_FILE = 512
MAX_FILE = 16 << 20
MAX_ARCHIVE = 200 << 20
MAX_MEMBERS = 200_000
DEFAULT_MAX_FILES = 30
DEFAULT_MAX_BYTES = 25 << 20

# Extension to category. Longest suffix wins (".d.ts" before ".ts").
SUFFIX_CATEGORY: dict[str, str] = {
    ".js": "js",
    ".mjs": "js",
    ".cjs": "js",
    ".css": "css",
    ".json": "json",
    ".webmanifest": "json",
    ".html": "html",
    ".htm": "html",
    ".svg": "svg",
    ".wasm": "wasm",
    ".map": "sourcemap",
    ".ttf": "font",
    ".otf": "font",
    ".xml": "xml",
    ".pom": "xml",
    ".xsd": "xml",
    ".xsl": "xml",
    ".xslt": "xml",
    ".rss": "xml",
    ".atom": "xml",
    ".csv": "text",
    ".txt": "text",
    ".d.ts": "source",
    ".d.mts": "source",
    ".d.cts": "source",
}
CATEGORY_ORDER = (
    "js",
    "css",
    "json",
    "html",
    "svg",
    "wasm",
    "sourcemap",
    "font",
    "source",
    "xml",
    "text",
)
DEFAULT_WEIGHTS = {
    "js": 40,
    "css": 12,
    "json": 12,
    "html": 10,
    "svg": 8,
    "wasm": 5,
    "sourcemap": 5,
    "font": 4,
    "source": 2,
    "xml": 1,
    "text": 1,
}
SKIP_DIRS = {
    "node_modules",
    "test",
    "tests",
    "__tests__",
    "__mocks__",
    "__snapshots__",
    "spec",
    "specs",
    "coverage",
    "benchmark",
    "benchmarks",
    ".github",
    ".vscode",
    ".idea",
    "fixtures",
}
SKIP_NAME = re.compile(
    r"(^|/)(package(-lock)?\.json|tsconfig[^/]*\.json|bower\.json|component\.json|composer\.json"
    r"|\.[^/]*rc\.json|[^/]*\.tsbuildinfo|jsconfig\.json|renovate\.json|\.prettierrc\.json"
    r"|(license|licence|notice|changelog|changes|history|readme|authors|contributing|"
    r"code_of_conduct|security|patents|copying|contributors|maintainers|todo)[^/]*"
    r"|[^/]*\.(test|spec)\.[^/]*)$",
    re.IGNORECASE,
)
SAFE_PATH = re.compile(r"^[A-Za-z0-9._@+~=,-]+(/[A-Za-z0-9._@+~=,-]+)*$")
PREFERRED_DIRS = {
    "dist",
    "build",
    "umd",
    "esm",
    "es",
    "lib",
    "cjs",
    "bundles",
    "browser",
    "min",
    "static",
    "public",
    "assets",
    "data",
    "css",
    "fonts",
    "webfonts",
    "svg",
    "icons",
    "wasm",
    "locale",
    "locales",
    "fesm2022",
    "fesm2020",
    "fesm2015",
    "docs",
}


def _no_strs() -> list[str]:
    return []


def _no_pins() -> dict[str, str]:
    return {}


def _no_weights() -> dict[str, int]:
    return {}


@dataclass
class Source:
    """One tarball (npm package or doc archive) or a list of single pages."""

    key: str  # package name or archive name
    corpus: str
    id_prefix: str
    version: str
    url: str
    license: str = ""
    integrity: str = ""
    sha256: str = ""
    strip: int = 1
    include: list[str] = field(default_factory=_no_strs)
    exclude: list[str] = field(default_factory=_no_strs)
    max_files: int = DEFAULT_MAX_FILES
    max_bytes: int = DEFAULT_MAX_BYTES
    weights: dict[str, int] = field(default_factory=_no_weights)
    kinds: list[str] = field(default_factory=_no_strs)  # restrict categories (empty = all)
    npm: bool = False
    pages: list[str] = field(default_factory=_no_strs)  # single-file sources: URLs
    page_sha256: dict[str, str] = field(default_factory=_no_pins)  # file name -> sha256, pages only


@dataclass
class Candidate:
    name: str  # full archive member name
    rel: str  # path with the archive prefix stripped
    category: str
    size: int
    sha256: str
    rank: tuple[int, str]


@dataclass
class Picked:
    source: Source
    cand: Candidate
    license: str


# ---------------------------------------------------------------------------------------------
# configuration


def _strs(d: dict[str, object], key: str) -> list[str]:
    return [str(x) for x in cast("list[object]", d.get(key, []))]


def _ints(d: dict[str, object], key: str) -> dict[str, int]:
    return {str(k): int(v) for k, v in cast("dict[str, int]", d.get(key, {})).items()}


def load_config(path: Path) -> tuple[dict[str, int], list[Source], int, int]:
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    weights = {**DEFAULT_WEIGHTS, **{k: int(v) for k, v in raw.get("mix", {}).items()}}
    d = raw.get("defaults", {})
    max_files = int(d.get("max_files", DEFAULT_MAX_FILES))
    max_bytes = int(d.get("max_bytes", DEFAULT_MAX_BYTES))
    target_files = int(raw.get("target", {}).get("files", 0))
    target_bytes = int(raw.get("target", {}).get("bytes", 0))
    sources: list[Source] = []
    for p in raw.get("package", []):
        name = str(p["name"])
        version = str(p["version"])
        base = name.rsplit("/", 1)[-1]
        sources.append(
            Source(
                key=name,
                corpus=f"npm-{name}",
                id_prefix=f"npm/{name}/{version}",
                version=version,
                url=f"{REGISTRY}/{name}/-/{base}-{version}.tgz",
                integrity=str(p.get("integrity", "")),
                include=_strs(p, "include"),
                exclude=_strs(p, "exclude"),
                max_files=int(p.get("max_files", max_files)),
                max_bytes=int(p.get("max_bytes", max_bytes)),
                weights=_ints(p, "weights"),
                kinds=_strs(p, "kinds"),
                npm=True,
            )
        )
    for a in raw.get("archive", []):
        name = str(a["name"])
        sources.append(
            Source(
                key=name,
                corpus=str(a.get("corpus", name)),
                id_prefix=str(a.get("id_prefix", f"archive/{name}")),
                version=str(a["version"]),
                url=str(a["url"]),
                license=str(a["license"]),
                sha256=str(a.get("sha256", "")),
                strip=int(a.get("strip", 1)),
                include=_strs(a, "include"),
                exclude=_strs(a, "exclude"),
                max_files=int(a.get("max_files", max_files)),
                max_bytes=int(a.get("max_bytes", max_bytes)),
                weights=_ints(a, "weights"),
                kinds=_strs(a, "kinds"),
            )
        )
    for g in raw.get("pages", []):
        name = str(g["name"])
        base = str(g["base"])
        sources.append(
            Source(
                key=name,
                corpus=str(g.get("corpus", name)),
                id_prefix=str(g.get("id_prefix", f"pages/{name}")),
                version=str(g["version"]),
                url=base,
                license=str(g["license"]),
                pages=[f"{base}{f}" for f in _strs(g, "files")],
                page_sha256={
                    str(k): str(v) for k, v in cast("dict[str, str]", g.get("sha256", {})).items()
                },
                max_files=len(_strs(g, "files")),
            )
        )
    return weights, sources, target_files, target_bytes


# ---------------------------------------------------------------------------------------------
# reading archives


def categorize(rel: str) -> str | None:
    low = rel.lower()
    best = ""
    for suf in SUFFIX_CATEGORY:
        if low.endswith(suf) and len(suf) > len(best):
            best = suf
    return SUFFIX_CATEGORY.get(best)


def rank_of(rel: str) -> tuple[int, str]:
    parts = rel.split("/")[:-1]
    preferred = 0 if any(p.lower() in PREFERRED_DIRS for p in parts) else 1
    return (preferred, hashlib.sha1(rel.encode()).hexdigest())


def wanted(rel: str, src: Source) -> str | None:
    """Return the category when ``rel`` is a file we may pick, else None."""
    if not SAFE_PATH.match(rel) or len(rel) > 160:
        return None
    parts = rel.split("/")
    if any(p in SKIP_DIRS or p in ("..", ".") for p in parts[:-1]):
        return None
    if SKIP_NAME.search(rel):
        return None
    cat = categorize(rel)
    if cat is None or (src.kinds and cat not in src.kinds):
        return None
    if src.include and not any(fnmatch.fnmatchcase(rel, pat) for pat in src.include):
        return None
    if any(fnmatch.fnmatchcase(rel, pat) for pat in src.exclude):
        return None
    return cat


def _strip(name: str, n: int) -> str | None:
    name = name.removeprefix("./")
    parts = name.split("/")
    if len(parts) <= n:
        return None
    return "/".join(parts[n:])


def _check_integrity(path: Path, integrity: str) -> bool:
    algo, _, b64 = integrity.partition("-")
    if algo not in ("sha512", "sha256", "sha1") or not b64:
        return False
    h = hashlib.new(algo)
    with path.open("rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return base64.b64decode(b64) == h.digest()


_SHA256_RE = re.compile(r"[0-9a-f]{64}")


def check_pins(sources: list[Source]) -> list[str]:
    """Problems with missing or malformed integrity pins. An empty list means all are pinned.

    npm packages need ``integrity``, archives need a ``sha256``, and page sources need a
    ``sha256`` table with one entry per file. An empty string counts as missing.
    """
    problems: list[str] = []
    for s in sources:
        if s.pages:
            names = [u.removeprefix(s.url) for u in s.pages]
            missing = [n for n in names if not _SHA256_RE.fullmatch(s.page_sha256.get(n, ""))]
            if missing:
                problems.append(
                    f"{s.key}: {len(missing)} page(s) without a valid sha256, e.g. {missing[0]}"
                )
        elif s.npm:
            if not s.integrity.startswith(("sha512-", "sha256-")):
                problems.append(f"{s.key}: integrity is missing or not sha512/sha256")
        elif not _SHA256_RE.fullmatch(s.sha256):
            problems.append(f"{s.key}: sha256 is missing or not 64 lowercase hex characters")
    return problems


def ensure_archive(src: Source, data_dir: Path) -> Path:
    arch = corpus_mod.archive_path(data_dir, src.url)
    if not arch.exists():
        corpus_mod.download(src.url, arch, max_bytes=MAX_ARCHIVE)
    if src.integrity and not _check_integrity(arch, src.integrity):
        arch.unlink(missing_ok=True)
        raise RuntimeError(f"{src.key}: integrity mismatch for {src.url}")
    if src.sha256 and corpus_mod.sha256_file(arch) != src.sha256:
        arch.unlink(missing_ok=True)
        raise RuntimeError(f"{src.key}: sha256 mismatch for {src.url}")
    return arch


def _license_text(value: object) -> str:
    if isinstance(value, str):
        return value.strip()
    if isinstance(value, dict):
        d = cast("dict[str, object]", value)
        return str(d.get("type", "")).strip()
    if isinstance(value, list):
        parts = [_license_text(v) for v in cast("list[object]", value)]
        return " OR ".join(p for p in parts if p)
    return ""


def scan(src: Source, arch: Path) -> tuple[list[Candidate], str]:
    """Hash every wanted regular member; return candidates and the package license."""
    cands: list[Candidate] = []
    license_str = src.license
    names: dict[str, int] = defaultdict(int)
    with tarfile.open(arch, "r:*") as t:
        for count, m in enumerate(t):
            if count >= MAX_MEMBERS:
                break
            if not m.isreg():
                continue
            rel = _strip(m.name, src.strip)
            if rel is None:
                continue
            names[m.name.removeprefix("./")] += 1
            if src.npm and not license_str and rel == "package.json":
                f = t.extractfile(m)
                if f is not None and m.size <= 1 << 20:
                    try:
                        pj = json.loads(f.read(m.size))
                        license_str = _license_text(pj.get("license") or pj.get("licenses"))
                    except (ValueError, AttributeError):
                        pass
                continue
            cat = wanted(rel, src)
            if cat is None or m.size < MIN_FILE or m.size > MAX_FILE:
                continue
            f = t.extractfile(m)
            if f is None:
                continue
            data = f.read(MAX_FILE + 1)
            if len(data) != m.size:
                continue
            cands.append(
                Candidate(
                    name=m.name.removeprefix("./"),
                    rel=rel,
                    category=cat,
                    size=m.size,
                    sha256=hashlib.sha256(data).hexdigest(),
                    rank=rank_of(rel),
                )
            )
    # A name that occurs twice is ambiguous (the extractor takes the first); skip it.
    cands = [c for c in cands if names[c.name] == 1]
    return cands, license_str or "unspecified in package.json"


# ---------------------------------------------------------------------------------------------
# selection


def select(
    cands: list[Candidate], src: Source, weights: dict[str, int], seen: set[str], seen_ids: set[str]
) -> list[Candidate]:
    """Pick up to ``max_files`` files, mixing categories by weight (stride scheduling)."""
    w = {**weights, **src.weights}
    pools: dict[str, list[Candidate]] = defaultdict(list)
    for c in sorted(cands, key=lambda c: c.rank):
        pools[c.category].append(c)
    picked: list[Candidate] = []
    taken: dict[str, int] = defaultdict(int)
    total = 0
    local_seen: set[str] = set()
    while len(picked) < src.max_files:
        live = [cat for cat in CATEGORY_ORDER if pools.get(cat) and w.get(cat, 0) > 0]
        if not live:
            break
        cat = min(live, key=lambda k: ((taken[k] + 1) / w[k], CATEGORY_ORDER.index(k)))
        c = pools[cat].pop(0)
        id_ = f"{src.id_prefix}/{c.rel}".lower()
        if c.sha256 in seen or c.sha256 in local_seen or id_ in seen_ids:
            continue
        if total + c.size > src.max_bytes:
            continue
        picked.append(c)
        local_seen.add(c.sha256)
        taken[cat] += 1
        total += c.size
    return picked


# ---------------------------------------------------------------------------------------------
# page sources (single URLs)


def fetch_page(url: str, data_dir: Path, sha256: str = "") -> bytes:
    dest = corpus_mod.archive_path(data_dir, url)
    if not dest.exists():
        corpus_mod.download(url, dest, max_bytes=MAX_FILE)
    data = dest.read_bytes()
    if sha256 and hashlib.sha256(data).hexdigest() != sha256:
        dest.unlink(missing_ok=True)
        raise RuntimeError(f"sha256 mismatch for {url}")
    return data


# ---------------------------------------------------------------------------------------------
# main build


def _entry(src: Source, c: Candidate, lic: str) -> manifest_mod.FileEntry:
    page = bool(src.pages)
    return manifest_mod.FileEntry(
        id=f"{src.id_prefix}/{c.rel}",
        category=c.category,
        split="web",
        corpus=src.corpus,
        license=lic,
        url=c.name if page else src.url,
        member="" if page else c.name,
        version=src.version,
        sha256=c.sha256,
        size=c.size,
    )


def _page_candidates(src: Source, data_dir: Path, problems: list[str]) -> list[Candidate]:
    out: list[Candidate] = []
    for url in src.pages:
        try:
            data = fetch_page(url, data_dir, src.page_sha256.get(url.removeprefix(src.url), ""))
        except RuntimeError as exc:
            problems.append(f"{url}: {exc}")
            print(f"SKIPPED {url}: {exc}", file=sys.stderr)
            continue
        if MIN_FILE <= len(data) <= MAX_FILE:
            rel = url.removeprefix(src.url)
            cat = categorize(rel) or "html"
            out.append(
                Candidate(url, rel, cat, len(data), hashlib.sha256(data).hexdigest(), rank_of(rel))
            )
    return out


def trim(
    chosen: list[tuple[Source, list[Candidate], str]], weights: dict[str, int], target: int
) -> list[tuple[Source, list[Candidate], str]]:
    """Cut the selection to about ``target`` files with the category mix given by ``weights``.

    Category quotas follow the weights; a category with too little supply gives its unused share
    to the others. Within a category, files are removed from the source that currently has the
    most of them (lowest priority first), so no single package dominates.
    """
    supply: dict[str, int] = defaultdict(int)
    for _, picks, _ in chosen:
        for c in picks:
            supply[c.category] += 1
    quota: dict[str, int] = {}
    open_cats = {k for k in supply if weights.get(k, 0) > 0}
    left = target
    while open_cats:
        wsum = sum(weights[k] for k in open_cats)
        capped = {k for k in open_cats if supply[k] <= left * weights[k] / wsum}
        if not capped:
            for k in open_cats:
                quota[k] = int(left * weights[k] / wsum)
            break
        for k in capped:
            quota[k] = supply[k]
            left -= supply[k]
        open_cats -= capped
    result = [(src, list(picks), lic) for src, picks, lic in chosen]
    for cat, q in quota.items():
        total = supply[cat]
        counts = [sum(1 for c in picks if c.category == cat) for _, picks, _ in result]
        while total > q:
            # Source with the most files of this category; ties go to the later source.
            i = max(range(len(result)), key=lambda k: (counts[k], k))
            picks = result[i][1]
            j = max(
                (k for k, c in enumerate(picks) if c.category == cat), key=lambda k: picks[k].rank
            )
            del picks[j]
            counts[i] -= 1
            total -= 1
    return result


def trim_bytes(
    chosen: list[tuple[Source, list[Candidate], str]], budget: int
) -> list[tuple[Source, list[Candidate], str]]:
    """Drop the largest files until the total is within ``budget`` bytes."""
    result = [(src, list(picks), lic) for src, picks, lic in chosen]
    total = sum(c.size for _, picks, _ in result for c in picks)
    while total > budget:
        i, j = max(
            ((i, j) for i, (_, picks, _) in enumerate(result) for j in range(len(picks))),
            key=lambda ij: (result[ij[0]][1][ij[1]].size, ij),
        )
        total -= result[i][1][j].size
        del result[i][1][j]
    return result


def _process_source(
    src: Source, *, data_dir: Path, weights: dict[str, int]
) -> tuple[Source, list[Candidate], str] | str:
    try:
        if src.pages:
            return src, [], src.license
        arch = ensure_archive(src, data_dir)
        cands, lic = scan(src, arch)
        return src, cands, lic
    except Exception as exc:
        return f"{src.key}: {type(exc).__name__}: {exc}"


def build(args: argparse.Namespace) -> int:
    cfg = Path(args.config)
    weights, sources, target_files, target_bytes = load_config(cfg)
    if args.only and not args.dry_run:
        print(
            "error: --only requires --dry-run (a partial build would drop entries)", file=sys.stderr
        )
        return 2
    if args.only:
        sources = [s for s in sources if any(o in s.key for o in args.only)]
    unpinned = check_pins(sources)
    if unpinned and not args.allow_unpinned:
        for p in unpinned:
            print(f"error: unpinned source: {p}", file=sys.stderr)
        print(
            "error: every source needs an integrity pin (see corpus/web-packages.toml); "
            "pass --allow-unpinned to build anyway",
            file=sys.stderr,
        )
        return 2
    for p in unpinned:
        print(f"warning: building with an unpinned source: {p}", file=sys.stderr)
    data_dir = corpus_data_dir()
    data_dir.mkdir(parents=True, exist_ok=True)
    scanned: list[tuple[Source, list[Candidate], str]] = []
    problems: list[str] = []
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        for res in pool.map(partial(_process_source, data_dir=data_dir, weights=weights), sources):
            if isinstance(res, str):
                problems.append(res)
                print(f"SKIPPED {res}", file=sys.stderr)
            else:
                scanned.append(res)
    seen: set[str] = set()
    seen_ids: set[str] = set()
    chosen: list[tuple[Source, list[Candidate], str]] = []
    for src, cands, lic in scanned:
        if src.pages:
            cands = _page_candidates(src, data_dir, problems)
        picks = select(cands, src, weights, seen, seen_ids)
        for c in picks:
            seen.add(c.sha256)
            seen_ids.add(f"{src.id_prefix}/{c.rel}".lower())
        chosen.append((src, picks, lic))
    if target_files:
        chosen = trim(chosen, weights, target_files)
    if target_bytes:
        chosen = trim_bytes(chosen, target_bytes)
    entries: list[manifest_mod.FileEntry] = []
    by_url: dict[str, list[tuple[Source, Candidate]]] = defaultdict(list)
    for src, picks, lic in chosen:
        for c in picks:
            entries.append(_entry(src, c, lic))
            by_url[c.name if src.pages else src.url].append((src, c))
    entries.sort(key=lambda e: e.id)
    if not args.dry_run:
        for url, items in by_url.items():
            _write_members(url, items, data_dir)
    _report(entries, problems, args.dry_run)
    if args.top:
        for e in sorted(entries, key=lambda e: -e.size)[: args.top]:
            print(f"  {e.size:10d} {e.id}")
    if args.dry_run:
        return 0
    old = manifest_mod.load(manifest_path())
    kept = [e for e in old.entries if e.split != "web"]
    manifest_mod.save(old.with_entries([*kept, *entries]), manifest_path())
    print(f"wrote {len(entries)} web entries to {manifest_path()}")
    return 1 if problems and args.strict else 0


def _write_members(url: str, items: list[tuple[Source, Candidate]], data_dir: Path) -> None:
    if items[0][0].pages:  # a single downloaded page, cached under its own URL
        src, c = items[0]
        data = fetch_page(url, data_dir)
        if hashlib.sha256(data).hexdigest() != c.sha256:
            raise RuntimeError(f"{url} changed between passes")
        dest = data_dir / f"{src.id_prefix}/{c.rel}"
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        return
    arch = corpus_mod.archive_path(data_dir, url)
    want = {c.name: (s, c) for s, c in items}
    done = 0
    with tarfile.open(arch, "r:*") as t:
        for count, m in enumerate(t):
            if count >= MAX_MEMBERS or done == len(want):
                break
            name = m.name.removeprefix("./")
            if name not in want or not m.isreg():
                continue
            src, c = want[name]
            f = t.extractfile(m)
            if f is None:
                continue
            data = f.read(MAX_FILE + 1)
            if hashlib.sha256(data).hexdigest() != c.sha256:
                raise RuntimeError(f"{url}#{name} changed between passes")
            dest = data_dir / f"{src.id_prefix}/{c.rel}"
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
            done += 1
    if done != len(want):
        raise RuntimeError(f"{url}: wrote {done} of {len(want)} members")


def _bucket(n: int) -> str:
    edges = [
        (4 << 10, "<4 KiB"),
        (16 << 10, "4-16 KiB"),
        (64 << 10, "16-64 KiB"),
        (256 << 10, "64-256 KiB"),
        (1 << 20, "256 KiB-1 MiB"),
        (4 << 20, "1-4 MiB"),
    ]
    for edge, label in edges:
        if n < edge:
            return label
    return ">=4 MiB"


def _report(entries: list[manifest_mod.FileEntry], problems: list[str], dry: bool) -> None:
    cats: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    sizes: dict[str, int] = defaultdict(int)
    for e in entries:
        cats[e.category][0] += 1
        cats[e.category][1] += e.size
        sizes[_bucket(e.size)] += 1
    total = len(entries)
    nbytes = sum(e.size for e in entries)
    print(
        f"{'dry run: ' if dry else ''}{total} files, {nbytes / 1e6:.1f} MB, "
        f"{len({e.corpus for e in entries})} sources"
    )
    for cat in sorted(cats, key=lambda k: -cats[k][0]):
        n, b = cats[cat]
        print(f"  {cat:10} {n:5d} {100 * n / max(total, 1):5.1f}% {b / 1e6:9.1f} MB")
    for label in (
        "<4 KiB",
        "4-16 KiB",
        "16-64 KiB",
        "64-256 KiB",
        "256 KiB-1 MiB",
        "1-4 MiB",
        ">=4 MiB",
    ):
        print(f"  size {label:14} {sizes[label]:5d}")
    for p in problems:
        print(f"  problem: {p}")


# ---------------------------------------------------------------------------------------------
# resolve helper


def _registry_doc(name: str) -> dict[str, object]:
    req = urllib.request.Request(
        f"{REGISTRY}/{name}/latest",
        headers={"User-Agent": corpus_mod.USER_AGENT, "Accept": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        doc: object = json.loads(resp.read(8 << 20))
    if not isinstance(doc, dict):
        raise ValueError("unexpected registry response")
    return cast("dict[str, object]", doc)


def _version_doc(name: str, version: str) -> dict[str, object]:
    req = urllib.request.Request(
        f"{REGISTRY}/{name}/{version}",
        headers={"User-Agent": corpus_mod.USER_AGENT, "Accept": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        doc: object = json.loads(resp.read(8 << 20))
    if not isinstance(doc, dict):
        raise ValueError("unexpected registry response")
    return cast("dict[str, object]", doc)


def resolve(args: argparse.Namespace) -> int:
    """Print ``[[package]]`` stanzas pinned to the current latest version of each name.

    ``name@version`` pins an explicit version instead. The versions are written into the toml and
    never resolved again, so builds stay reproducible.
    """

    def one(spec: str) -> str:
        at = spec.rfind("@")
        name, ver = (spec[:at], spec[at + 1 :]) if at > 0 else (spec, "")
        try:
            doc = _version_doc(name, ver) if ver else _registry_doc(name)
            dist = doc["dist"]
            assert isinstance(dist, dict)
            return (
                f"[[package]]\nname = {json.dumps(name)}\nversion = {json.dumps(doc['version'])}\n"
                f"integrity = {json.dumps(dist['integrity'])}\n"
            )
        except (urllib.error.URLError, KeyError, ValueError, AssertionError) as exc:
            print(f"# FAILED {spec}: {exc}", file=sys.stderr)
            return ""

    with ThreadPoolExecutor(max_workers=4) as pool:
        for stanza in pool.map(one, args.names):
            if stanza:
                print(stanza)
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build", help="download, select and pin the web split")
    b.add_argument("--config", default=str(corpus_dir() / "web-packages.toml"))
    b.add_argument("--dry-run", action="store_true", help="select and report; write nothing")
    b.add_argument("--workers", type=int, default=2)
    b.add_argument("--only", nargs="*", default=None, help="substrings of source names")
    b.add_argument("--top", type=int, default=0, help="also list the N largest selected files")
    b.add_argument(
        "--allow-unpinned",
        action="store_true",
        help="build even when a source has no integrity/sha256 pin (unsafe: unverified downloads)",
    )
    b.add_argument("--strict", action="store_true", help="exit 1 when any source failed")
    r = sub.add_parser("resolve", help="print pinned [[package]] stanzas for npm names")
    r.add_argument("names", nargs="+")
    args = ap.parse_args()
    return build(args) if args.cmd == "build" else resolve(args)


if __name__ == "__main__":
    raise SystemExit(main())
