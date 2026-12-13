# SPDX-License-Identifier: MIT
"""Generate corpus/README.md from the manifest (the intro is hand-written here)."""

from __future__ import annotations

from collections import defaultdict

from .manifest import FileEntry, Manifest

INTRO = """\
# Benchmark corpus

This directory holds the benchmark corpus definition for krapfli. The files themselves are
not committed: `corpus/data/` is git-ignored and is rebuilt from `manifest.toml` by

```sh
cd bench
uv run krapfli-bench corpus fetch                  # everything except the large files
uv run krapfli-bench corpus fetch --include-large  # also enwik8 (100 MB)
uv run krapfli-bench corpus verify                 # re-check checksums of files on disk
```

`manifest.toml` is the source of truth. Every entry records the source URL (or the
generator for synthetic files), the SHA-256 and size of the final file, the license, the
content category, the corpus it came from, and the split. `fetch` refuses to keep a file
whose checksum differs from the manifest, so a result is always tied to exact bytes.
`krapfli-bench corpus pin` fills in checksums for newly added entries.

## Design

- Individual files, not tarballs. Archives (Canterbury, Calgary) are downloaded once into
  `corpus/data/.archives/` and the members are extracted and hashed individually.
- Splits are `dev` (about 60%) and `heldout` (about 40%), stratified by category. Use `dev`
  for tuning and experiments. The held-out split exists only to measure whether a gain
  generalizes. Every web library (React, jQuery, Bootstrap, ...) appears in exactly one split,
  so held-out files never share a library with dev files. `bench/tests` enforces this.
- The `web` split is separate from `dev` and `heldout`: about 2,000 files (about 385 MB) of
  web assets of the kind people serve precompressed, taken from pinned npm tarballs and
  versioned documentation archives (see "The web split" below). `--split all` means dev plus
  heldout only, so existing runs are unchanged; ask for `--split web` explicitly.
- Categories: `text`, `source`, `js`, `css`, `html`, `json`, `xml`, `svg`, `wasm`, `font`,
  `sourcemap`, `binary`, plus synthetic edge cases `tiny`, `repetitive`, `incompressible`,
  `synthetic`.
  Already-compressed real files (woff2, PNG, JPEG) are in `font` and `binary`.
- `large = true` marks enwik8 (100 MB). It is excluded unless you pass `--include-large`.
- Synthetic files come from a SHA-256 counter-mode generator with fixed seeds
  (`bench/src/krapfli_bench/synthetic.py`), so they are identical on every platform and
  Python version. `krapfli-bench corpus fetch` regenerates them.

## The web split

```sh
cd bench
uv run krapfli-bench corpus fetch --split web --workers 2   # about 1.1 GB of downloads
uv run krapfli-bench corpus verify --split web
uv run krapfli-bench run --encoders ref-q11-cli --split web --out results/web.json
```

`corpus/web-packages.toml` lists the sources: npm packages pinned to an exact version and the
registry's sha512 `integrity` for the tarball, a few documentation archives, and single pages
at versioned URLs (Node.js 20.11.0 API docs, Maven Central POM files). The manifest is
generated from it by `bench/scripts/make_web_corpus.py build`; the rules are in
`bench/src/krapfli_bench/webcorpus.py`:

- From each tarball the files a site would serve are considered: `.js`, `.mjs`, `.cjs`, `.css`,
  `.json`, `.html`, `.svg`, `.wasm`, source maps (`.map`, category `sourcemap`), `.ttf` and `.otf`
  (WOFF2 is skipped because it already contains Brotli), `.xml`, `.txt` and `.d.ts`. Tests,
  fixtures, `node_modules`, license and readme files, `package.json` and similar are skipped.
- At most 30 files and 25 MiB per package (the selection mixes categories by the weights in the
  toml, then takes files in a fixed pseudo-random order seeded by the path), files under 512
  bytes or over 16 MiB are skipped, and files are deduplicated by SHA-256 across the split.
- The selection is then cut to about 2,000 files with a fixed category mix (JS 40%, CSS 12%,
  JSON 12%, HTML 10%, SVG 8%, WASM 5%, source maps 5%, fonts 4%, other text 4%) and the
  largest files are dropped until the split is under 390 MB.
- Archives are untrusted. They are read in memory with `tarfile`: no path from an archive is
  used on disk, only regular files are read (links and devices are ignored), and sizes are
  enforced from the header and while reading. Nothing from a package is executed.
- The license of each npm file is the `license` field of that package's `package.json`.
  Maven POMs and documentation keep the license of their project. The files are used only to
  benchmark compression and are not redistributed by this repository.

## Provenance and licensing notes

- **Canterbury, Large Canterbury, Calgary.** The canonical host (corpus.canterbury.ac.nz)
  rejects non-browser clients with HTTP 403, so the original 1990s archives are fetched
  from the Internet Archive's copy of those URLs. The checksums pin the exact bytes. These
  corpora are widely redistributed for compression research.
- **Silesia.** The original host (sun.aei.polsl.pl) serves a certificate chain that
  Python's TLS stack rejects, so the per-file zips from the MiloszKrajewski/SilesiaCorpus
  GitHub mirror are used. Extracted sizes match the published Silesia sizes
  (for example dickens is 10,192,446 bytes). Silesia components carry their own licenses
  (see the corpus page); the corpus is distributed for research use.
- **enwik8** (Large Text Compression Benchmark). First 10^8 bytes of the 2006-03-03
  English Wikipedia XML dump, CC BY-SA.
- **Web assets** are pinned by package version through jsDelivr (npm and GitHub tags or
  commit SHAs), by dated W3C URLs, by IETF RFC numbers, by Unicode release number, and by
  Wikipedia `oldid` revisions. Wikimedia Commons files are not version-pinned by URL; their
  checksums are the pin (a changed upstream file fails verification instead of silently
  changing results). Per-file licenses are listed below; they are the upstream licenses.
  The files are used only to benchmark compression and are not redistributed by this
  repository.
- **Synthetic files** are generated, CC0.

## Known drift

Three Wikipedia entries no longer match their pinned checksums when fetched today, because the
live pages changed even though the URLs name a fixed `oldid`:

- `web/html/wikipedia-Rust-1192796759.html` (dev)
- `web/html/wikipedia-Tokyo-1192475684.html` (heldout)
- `web/html/wikipedia-Einstein-1192295214.html` (heldout)

They were deliberately not re-pinned: every published result that includes them used the
original bytes, and re-pinning would silently change those results. A fresh `corpus fetch`
therefore reports a checksum mismatch for these three files. A
machine that still has the original files in `corpus/data/` reproduces the published results.
Anyone rerunning the benchmark from scratch should exclude these three ids (or accept that the
three rows differ) and should not compare their rows against the published numbers.

If an upstream URL disappears, `fetch` reports the file as an error and the benchmark
refuses to run on a corrupt or missing corpus. Replace the URL (keep the checksum if the
bytes are identical) or re-pin the entry and record the change.
"""


def _fmt(n: int) -> str:
    return f"{n:,}"


def render(man: Manifest) -> str:
    out: list[str] = [INTRO]
    by_split: dict[str, list[FileEntry]] = defaultdict(list)
    for e in man.entries:
        by_split[e.split].append(e)
    splits = [s for s in ("dev", "heldout", "web") if by_split[s]]
    out.append("## Summary\n")
    out.append("| split | files | bytes | files (excluding large) | bytes (excluding large) |")
    out.append("|---|---:|---:|---:|---:|")
    for split in splits:
        es = by_split[split]
        small = [e for e in es if not e.large]
        out.append(
            f"| {split} | {len(es)} | {_fmt(sum(e.size for e in es))} | {len(small)} "
            f"| {_fmt(sum(e.size for e in small))} |"
        )
    out.append("")
    cats = sorted({e.category for e in man.entries})
    head = "| category |"
    rule = "|---|"
    for split in splits:
        head += f" {split} files | {split} bytes |"
        rule += "---:|---:|"
    out.append(head)
    out.append(rule)
    for c in cats:
        row = f"| {c} |"
        for split in splits:
            es = [e for e in by_split[split] if e.category == c and not e.large]
            row += f" {len(es)} | {_fmt(sum(e.size for e in es))} |"
        out.append(row)
    out.append("\n(Counts exclude the large enwik8 file.)\n")
    out.append("## Files\n")
    out.append(
        "`id` is the path under `corpus/data/`. `source` is the download URL, the archive member "
        "(`url#member`), or the generator name.\n"
    )
    by_corpus: dict[str, list[FileEntry]] = defaultdict(list)
    for e in man.entries:
        by_corpus[e.corpus].append(e)
    for corp in sorted(by_corpus):
        out.append(f"### {corp}\n")
        out.append("| id | split | category | bytes | sha256 | license | version | source |")
        out.append("|---|---|---|---:|---|---|---|---|")
        for e in sorted(by_corpus[corp], key=lambda x: x.id):
            if e.generator:
                src = f"generator `{e.generator}`"
            elif e.member:
                src = f"{e.url}#{e.member}"
            else:
                src = e.url
            lic = e.license.replace("|", "/")
            ver = (e.version or "").replace("|", "/")
            flag = " (large)" if e.large else ""
            out.append(
                f"| `{e.id}`{flag} | {e.split} | {e.category} | {_fmt(e.size)} | `{e.sha256}` "
                f"| {lic} | {ver} | {src} |"
            )
        out.append("")
    return "\n".join(out)
