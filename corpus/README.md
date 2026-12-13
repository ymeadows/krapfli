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

## Summary

| split | files | bytes | files (excluding large) | bytes (excluding large) |
|---|---:|---:|---:|---:|
| dev | 106 | 296,405,598 | 105 | 196,405,598 |
| heldout | 72 | 178,553,132 | 72 | 178,553,132 |
| web | 1986 | 385,002,517 | 1986 | 385,002,517 |

| category | dev files | dev bytes | heldout files | heldout bytes | web files | web bytes |
|---|---:|---:|---:|---:|---:|---:|
| binary | 12 | 83,371,406 | 6 | 17,023,426 | 0 | 0 |
| css | 7 | 792,963 | 8 | 7,267,731 | 236 | 14,627,772 |
| font | 2 | 576,216 | 4 | 1,443,636 | 78 | 19,951,532 |
| html | 6 | 2,825,206 | 5 | 9,911,902 | 197 | 14,085,195 |
| incompressible | 3 | 1,104,561 | 2 | 214,486 | 0 | 0 |
| js | 12 | 3,203,322 | 13 | 17,404,761 | 787 | 126,021,635 |
| json | 10 | 4,792,144 | 3 | 1,798,615 | 236 | 52,175,266 |
| repetitive | 3 | 6,291,456 | 1 | 1,048,576 | 0 | 0 |
| source | 12 | 23,224,764 | 9 | 3,777,671 | 59 | 3,511,964 |
| sourcemap | 0 | 0 | 0 | 0 | 98 | 35,720,276 |
| svg | 5 | 521,466 | 4 | 146,661 | 157 | 1,711,120 |
| synthetic | 3 | 526,336 | 4 | 1,836,032 | 0 | 0 |
| text | 20 | 51,206,164 | 4 | 52,902,068 | 9 | 1,628,092 |
| tiny | 2 | 31 | 2 | 201 | 0 | 0 |
| wasm | 3 | 11,036,143 | 4 | 63,056,901 | 90 | 114,475,190 |
| xml | 5 | 6,933,420 | 3 | 720,465 | 39 | 1,094,475 |

(Counts exclude the large enwik8 file.)

## Files

`id` is the path under `corpus/data/`. `source` is the download URL, the archive member (`url#member`), or the generator name.

### calgary

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `calgary/bib` | dev | text | 111,261 | `0f1a13936e358191533aca4a32ff42906d1b7f641f3afb0a90458b2410419fcf` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#bib |
| `calgary/book1` | heldout | text | 768,771 | `9ffa47cd93bccd732f20e0c304203cfbc1b8a91bedac536e2d8f6051003d9951` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#book1 |
| `calgary/book2` | dev | text | 610,856 | `c8538730cf2ce6a243acf3eb299c43d619b5c695d892f4884df796c13081fdf8` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#book2 |
| `calgary/geo` | heldout | binary | 102,400 | `913ff6f45610599020c02f543a0d5a1f46cf772412e25a568b683d23db8c447d` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#geo |
| `calgary/news` | dev | text | 377,109 | `7f0482f9774681429eb7021050c17966f6acf19450e170de6611e1ed953d42e8` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#news |
| `calgary/obj1` | dev | binary | 21,504 | `8c06109caffd7e794516e4ed10095b0238ea8df63ed66840907cd4dd23e2cf72` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#obj1 |
| `calgary/obj2` | heldout | binary | 246,814 | `8b3e7f028bfefaebdd48a791060a1ab11d1ffd9bf27e0d63b15e58dda0deb984` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#obj2 |
| `calgary/paper1` | dev | text | 53,161 | `8d9c42d9fa58b5bce1a8b5fae3cc27c9eb7cc7a032bc12a633d44e816497e143` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#paper1 |
| `calgary/paper2` | dev | text | 82,199 | `dc4b9cf68094c632a920f4e76d0a0a8b9617b624c36928ca46a5d29798c5bbbe` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#paper2 |
| `calgary/pic` | dev | binary | 513,216 | `0ec3a75089bb52342813496b17e51377bc9eba3cb519a444d67025354841d650` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#pic |
| `calgary/progc` | heldout | source | 39,611 | `151377a9d6aa9b7e872000269707a15e2b038c826340628e6f4d8b4db9ec3c19` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#progc |
| `calgary/progl` | dev | source | 71,646 | `9388db0cfb71ffbe5687d381819a5ff69cdd992d6931e0cf81a310a1caed0ba0` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#progl |
| `calgary/progp` | dev | source | 49,379 | `d0cd70ab5f7381a8584b25fa73b3608571a17ee1042cc5c546f63b904614d1bc` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#progp |
| `calgary/trans` | dev | text | 93,695 | `117a00c6af3e1c57f20013a8f1b468158f70634f685a348bedb7e4069cdd576a` | Calgary Corpus (free research use) | 1990 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/calgary.tar.gz#trans |

### canterbury

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `canterbury-large/E.coli` | dev | binary | 4,638,690 | `9125dfd87315961ef4286f3856098069e050cc3a2abe65735fe43e69d1996f40` | Canterbury Corpus terms (free research use) | large corpus 1997 | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/large.tar.gz#E.coli |
| `canterbury-large/bible.txt` | heldout | text | 4,047,392 | `4e0a7e8dff7d9c82dbded57305c0ca3cdd3c4ca014db27121782fe9710f4723f` | Canterbury Corpus terms (free research use) | large corpus 1997 | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/large.tar.gz#bible.txt |
| `canterbury-large/world192.txt` | dev | text | 2,473,400 | `1aebdc97d29904b25791da9aa32be90b69d7da6dc0ac9b95512ed27ed40d2112` | Canterbury Corpus terms (free research use) | large corpus 1997 | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/large.tar.gz#world192.txt |
| `canterbury/alice29.txt` | dev | text | 152,089 | `7467306ee0feed4971260f3c87421154a05be571d944e9cb021a5713700c38f0` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#alice29.txt |
| `canterbury/asyoulik.txt` | dev | text | 125,179 | `eaa3526fe53859f34ecdf255712f9ecf0b2c903451d4755b2edaa2e2599cb0fc` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#asyoulik.txt |
| `canterbury/cp.html` | dev | html | 24,603 | `e0cd21cef5b6c4069461e949be100080c3ce887de6f1dd8626c480528efaaf61` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#cp.html |
| `canterbury/fields.c` | dev | source | 11,150 | `85d73e354cc50cec76cb5a50537cf8dc035f8cbb8480f9e1cbe2f7d6c23393c7` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#fields.c |
| `canterbury/grammar.lsp` | dev | source | 3,721 | `1b0805dfc0ae706b35aac2bb4e15f02485efd24dda5dbd29de7b2f84d1a88c15` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#grammar.lsp |
| `canterbury/kennedy.xls` | dev | binary | 1,029,744 | `9af47239ca29dfe20e633f80bbbb9a4cc9783d0803d7b2b5626f42e4c3790420` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#kennedy.xls |
| `canterbury/lcet10.txt` | dev | text | 426,754 | `5314ba1dbb03f471df88bec6cd120a938ef60d0fd3511c5c1dce61bf7463245f` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#lcet10.txt |
| `canterbury/plrabn12.txt` | dev | text | 481,861 | `07e2e0b461af78c7c647cb53dab39de560198e16f799b4516eccf0fbd69f764c` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#plrabn12.txt |
| `canterbury/ptt5` | heldout | binary | 513,216 | `0ec3a75089bb52342813496b17e51377bc9eba3cb519a444d67025354841d650` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#ptt5 |
| `canterbury/sum` | heldout | binary | 38,240 | `ee5733cd76ecc2f9d8ff156adc3c02a7a851051dcf43a2d56ff4ee4ff606bdb3` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#sum |
| `canterbury/xargs.1` | dev | text | 4,227 | `c58aeb5d2d1e12751d47e7412b45784405fc30a5671b03d480fa05776e183619` | Canterbury Corpus terms (free research use) | 1997 distribution | https://web.archive.org/web/2022id_/https://corpus.canterbury.ac.nz/resources/cantrbry.zip#xargs.1 |

### html-git-docs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `html/git-docs/2.43.0/git-archive.html` | web | html | 29,857 | `2f3557570f8602500ebae73ba9b9f9567edf57ef91f3ca3ec28c198215175b52` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-archive.html |
| `html/git-docs/2.43.0/git-bisect-lk2009.html` | web | html | 81,254 | `e8ad6165d3e0286b091a1c0842fd98f69b3172e58a1d94348de48973b4beb51b` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-bisect-lk2009.html |
| `html/git-docs/2.43.0/git-bisect.html` | web | html | 40,417 | `44d46ab3fcb57aff3b58ca309cd48ce411b079c8de19a31eb0d7507923d7f1f0` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-bisect.html |
| `html/git-docs/2.43.0/git-check-ignore.html` | web | html | 23,136 | `8343a410358047e4c10bb5845b9f3eed553ce4ed213a136b55bb87121136e901` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-check-ignore.html |
| `html/git-docs/2.43.0/git-citool.html` | web | html | 17,643 | `0548170d4a1aee7327095f9a953fef3747ac002c09eab5b93a33650160b24211` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-citool.html |
| `html/git-docs/2.43.0/git-daemon.html` | web | html | 34,944 | `27cf8e3bd28c9eb6088b9a02ed67cd3a8a8faeafa5d03aa18dbc99ff6ba2729f` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-daemon.html |
| `html/git-docs/2.43.0/git-fast-import.html` | web | html | 103,284 | `9ae36ce202547afba1c554d34454484cbf6dcd212fae055062b378456b72a28a` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-fast-import.html |
| `html/git-docs/2.43.0/git-fmt-merge-msg.html` | web | html | 21,436 | `76fb8a7aa5602be58e93d1c0effe6abc54b056a47a3dda35732e356a8322ef31` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-fmt-merge-msg.html |
| `html/git-docs/2.43.0/git-mailsplit.html` | web | html | 19,265 | `8305f6d3927e4aae846038a311efdbe743b85be4829cc66ccc8708018c399a06` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-mailsplit.html |
| `html/git-docs/2.43.0/git-maintenance.html` | web | html | 46,001 | `44e9346eb8ea57414795cac5853e253a609fa08f4e1a7125a8cceed19f6de467` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-maintenance.html |
| `html/git-docs/2.43.0/git-merge-index.html` | web | html | 20,451 | `bb430bae6d52ef4f706ffdb1231345d357f7d88a6f7798a11e2798bab7deed1e` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-merge-index.html |
| `html/git-docs/2.43.0/git-name-rev.html` | web | html | 21,671 | `c454ca952d30e8acf280072a4d3c66b40025b4962b224d059d733bdba0fe1b10` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-name-rev.html |
| `html/git-docs/2.43.0/git-submodule.html` | web | html | 45,582 | `eb2ede7198e32780714fe18593824a1e7848130d17eb979b0dae70ae8df7a961` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-submodule.html |
| `html/git-docs/2.43.0/git-symbolic-ref.html` | web | html | 20,453 | `da797945a02fe3df4d6b8138b4f9c10e0cc80a5630c07e94783da2cab103767e` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-symbolic-ref.html |
| `html/git-docs/2.43.0/git-verify-commit.html` | web | html | 17,949 | `454f50a2a69b50c5fd358d66867dedff4b9c65949355549ea4ee9f89ffbc047e` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-verify-commit.html |
| `html/git-docs/2.43.0/git-write-tree.html` | web | html | 18,442 | `11ef6da99ce2b3761a5a19dbdb8714d28c3b7ab2232f1b456da52f781e8921ad` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#git-write-tree.html |
| `html/git-docs/2.43.0/gitformat-index.html` | web | html | 40,270 | `9f8cbd4ec1a5a7072564719cdedc67b5385d6fab6b07b4d22274f72039027eca` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#gitformat-index.html |
| `html/git-docs/2.43.0/gitk.html` | web | html | 28,394 | `d7a37ead44e7265fcf1fc3f8c824b3a4944766f04ede06841163d594eff94a57` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#gitk.html |
| `html/git-docs/2.43.0/gitmailmap.html` | web | html | 22,820 | `8e8add3481bb0c099cddedbf027aa4fdae9c2a897426fc9f4a4aacf7701f361a` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#gitmailmap.html |
| `html/git-docs/2.43.0/gittutorial.html` | web | html | 46,264 | `870ec74952ff55d39f6a324e7ca61e1f047893bd5e50c832b2801318405d09d2` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#gittutorial.html |
| `html/git-docs/2.43.0/howto/maintain-git.html` | web | html | 41,743 | `2c820761171122fcc3e93899a131207d7ba17dd853aec8ec19f330cca5bd2053` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#howto/maintain-git.html |
| `html/git-docs/2.43.0/howto/rebase-from-internal-branch.html` | web | html | 24,467 | `52ad04470416238e5839c525d68209f94af57680dd2112a00a065960813e4b05` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#howto/rebase-from-internal-branch.html |
| `html/git-docs/2.43.0/howto/recover-corrupted-object-harder.html` | web | html | 36,049 | `92e0af647da76ccfa908dabc60e0ade3a2bdee613b0a9ba21e85fc3defa0bc67` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#howto/recover-corrupted-object-harder.html |
| `html/git-docs/2.43.0/howto/revert-branch-rebase.html` | web | html | 24,751 | `ea61bbb3b6cab6c92a16ad1e80408fb7404089e3002fccb3dce8850a431ba2df` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#howto/revert-branch-rebase.html |
| `html/git-docs/2.43.0/howto/update-hook-example.html` | web | html | 23,283 | `f0b3e7ae5c7bfc89ef6616aae13b6e319f747ad2d1f286611286af9bbb9cb37d` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#howto/update-hook-example.html |
| `html/git-docs/2.43.0/technical/multi-pack-index.html` | web | html | 22,473 | `916b70aa791201794ed653d53ae8c4d45b0b070d00a4abc08419c40de5e4abc3` | GPL-2.0-only | 2.43.0 | https://www.kernel.org/pub/software/scm/git/git-htmldocs-2.43.0.tar.xz#technical/multi-pack-index.html |

### html-node-docs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `html/node-docs/20.11.0/assert.html` | web | html | 196,194 | `bae804adf35087a66ee9e15db5be41f2bf794fac95b58268c001fffd51c8ae66` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/assert.html |
| `html/node-docs/20.11.0/async_hooks.html` | web | html | 89,483 | `39d45d9e3310a1a588f2ec3af51c6534bb52c0135f157553c1d515f8a8324f8e` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/async_hooks.html |
| `html/node-docs/20.11.0/buffer.html` | web | html | 490,629 | `420f2383ec476d9283c67fe9e327db5e91353da13c45979b6b8361debcaa93cc` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/buffer.html |
| `html/node-docs/20.11.0/child_process.html` | web | html | 173,811 | `1ecd6071197e0411e25e5d0f0980afab9dfd11c8aebf7f8645c3e6a2f0546a1b` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/child_process.html |
| `html/node-docs/20.11.0/cluster.html` | web | html | 92,878 | `3a43bc3d717e5bc515031973042351fa832266b23381ebf0baf75ee1e1ab9410` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/cluster.html |
| `html/node-docs/20.11.0/corepack.html` | web | html | 23,757 | `8b1f09eb9a648d96f52217d227ccda67a7a28773cb64cb912e10bcad5daefe18` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/corepack.html |
| `html/node-docs/20.11.0/deprecations.html` | web | html | 209,388 | `9ad17575f788e6d77b304b19758e2e50463a6d8d9ad13ece66f5c54005865cdf` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/deprecations.html |
| `html/node-docs/20.11.0/diagnostics_channel.html` | web | html | 100,341 | `9fa4766a279fe2907e8bf1bd895e4fdf884edfd5fb33d2db1399814015d2665e` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/diagnostics_channel.html |
| `html/node-docs/20.11.0/embedding.html` | web | html | 26,545 | `881986fffa6def66ce40c0c2d335b12a6ffa31613345ca3ad49945181d32bd1b` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/embedding.html |
| `html/node-docs/20.11.0/esm.html` | web | html | 93,404 | `020f52fbdf6d0f61e6dcf57f96c635d4ea7ef85a8d33f6be520198283f125c43` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/esm.html |
| `html/node-docs/20.11.0/globals.html` | web | html | 83,484 | `19a220d9d84feebc1ace936235d5e78afd472edc1c00c97d41b7636c0317338a` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/globals.html |
| `html/node-docs/20.11.0/http.html` | web | html | 311,537 | `4760fc3573f77b757dce070f92373a5a7be1f35f3f1992505a24184b8c4445c1` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/http.html |
| `html/node-docs/20.11.0/http2.html` | web | html | 327,590 | `926e8d00ce7c83f4c7cf1b8550467a7b09cb65f448324736424cb356a4c9d69f` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/http2.html |
| `html/node-docs/20.11.0/intl.html` | web | html | 33,973 | `97520d13024e2b94e4c99636435c27fc1f27e5baa8d18bf9e282fab41e341e4a` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/intl.html |
| `html/node-docs/20.11.0/packages.html` | web | html | 103,736 | `b70f68fab14b525117e4d338f72cd8785146aad48fdf8f1147a7516bd9e5eb8b` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/packages.html |
| `html/node-docs/20.11.0/path.html` | web | html | 54,560 | `f851de7ccbb2fa58930890a8ef7a977e6a40f2e732e268ad0cc19d487a257661` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/path.html |
| `html/node-docs/20.11.0/process.html` | web | html | 302,959 | `9f0ec72f07abc6dd176840bc84ab6122533f01b52858252d216dedacf69e6d68` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/process.html |
| `html/node-docs/20.11.0/punycode.html` | web | html | 26,996 | `4aa35e2f6fa9c24d843eaa9cea7ae24069e33b9f735468ad9747e63ec9455ee2` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/punycode.html |
| `html/node-docs/20.11.0/synopsis.html` | web | html | 19,552 | `848f25c7930e3fd951f0f2bddebd9564e8ffeacf4b9ab54734117f00d48bb023` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/synopsis.html |
| `html/node-docs/20.11.0/test.html` | web | html | 277,290 | `cd2175f2409101c09c33fad06635ce57f1caf6e9c74c23f6b0ce925f99435ce2` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/test.html |
| `html/node-docs/20.11.0/tls.html` | web | html | 185,492 | `5bd9af4a1eff994287c51f938bf2fcb154db2f813ad7b6afc0cde6bcdccd87de` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/tls.html |
| `html/node-docs/20.11.0/tracing.html` | web | html | 35,329 | `ecad3445b24c65bcae4cff7668c32e7b58dd760e12383a12d67dd67e910d79a3` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/tracing.html |
| `html/node-docs/20.11.0/url.html` | web | html | 155,801 | `989f332cb92ab734d52052e6b7e43d4fe9a207c25e82c806f01244f89855daca` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/url.html |
| `html/node-docs/20.11.0/v8.html` | web | html | 116,126 | `000baeca838a20ad16e15e25b5abf986b8c5cb57cff725c857ac7e3a905ba853` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/v8.html |
| `html/node-docs/20.11.0/vm.html` | web | html | 150,176 | `33f9de9be0ac79dba1f89651b2b6fc41125819bbe72151d478467f0427168f88` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/vm.html |
| `html/node-docs/20.11.0/zlib.html` | web | html | 111,585 | `30b81405053fbce3bcf59f8fb296889cb85a6e46d9b00d0fb3005bdcf6439b1c` | MIT | 20.11.0 | https://nodejs.org/docs/v20.11.0/api/zlib.html |

### html-postgresql-docs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `html/postgresql-docs/16.1/doc/src/sgml/html/catalog-pg-foreign-server.html` | web | html | 5,826 | `0339866bb65e3f0e150ec75afd8c61adbdb0479c8cb6952aaf02cdf4f1e2b867` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/catalog-pg-foreign-server.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/contrib.html` | web | html | 39,675 | `3c3259bdde96085ae2474bcea64e974d3a308df12b00e60fcf3c017da12a0048` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/contrib.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/custom-scan-plan.html` | web | html | 6,780 | `c98e3d80fe2011abd414a701219ff6322571645a38b7a793d9d2c69a5c8c8859` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/custom-scan-plan.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/datetime-keywords.html` | web | html | 5,557 | `f80c249fe5b86e570c989e2c2474aef51578a3de5781bcc549808de2d45840ea` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/datetime-keywords.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/ecpg-pgtypes.html` | web | html | 65,373 | `55d3b4056d709307cf0556c64354b4bdaef9f3d91dfcbc5d8869ff0db068edd9` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/ecpg-pgtypes.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/gssapi-auth.html` | web | html | 10,816 | `306fe68caa6c355c6d55efbd1e175843f1d8245227f4c92517dce1f256bbf509` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/gssapi-auth.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/infoschema-foreign-table-options.html` | web | html | 4,721 | `cab61f297ba3a6ce089a8f7fc99c9a2e9a9e81aeb7047ccf0cccf52496d2a306` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/infoschema-foreign-table-options.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/infoschema-parameters.html` | web | html | 14,077 | `d03e4619a98fa884ea7c3dd22b3b846f28343c8fdc044108cafd7d98a1422fc0` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/infoschema-parameters.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/libpq.html` | web | html | 9,698 | `8d1be97c40927acc9db09d7a69854fc19e08c35100a771f435dab300b44f5bf1` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/libpq.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/logical-replication-config.html` | web | html | 6,978 | `3c6e45e56a36be25e73451574723571a6784de3759545511cf156ca7bc5a5648` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/logical-replication-config.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/logicaldecoding-catalogs.html` | web | html | 3,571 | `e8af068ac88978e8e0d91b47b846baa097dd48b228cf668965835ecd1919a3de` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/logicaldecoding-catalogs.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/monitoring-stats.html` | web | html | 217,442 | `572bb63a41dcbab5ab5ae4f0b55c4d8093b25ea8631d8ce8572f1035053b2ebd` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/monitoring-stats.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/pltcl-trigger.html` | web | html | 9,887 | `4eef902cebb82b81abaa28800d99950a65ae319c1f25df208aafc9165c276bc2` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/pltcl-trigger.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/spi-spi-freetupletable.html` | web | html | 4,088 | `678ffe0cd9f634fe5f2065c3d230cdf1547f133ddd079298fad628768827610d` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/spi-spi-freetupletable.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/spi-spi-rollback.html` | web | html | 3,536 | `2c10fa222f1465ac83f6397424e121a55ce4e4f1a56bd44392c124fd0bc5c05e` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/spi-spi-rollback.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/sql-altertsdictionary.html` | web | html | 6,859 | `e139d1096d3c447d80a71779fb8acbbf87aca4445cc01c8b6cc0c5e7b03135fd` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/sql-altertsdictionary.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/sql-createeventtrigger.html` | web | html | 7,221 | `45eeeaebb4c0dddccb48f5cdcae968c470c572da95a99a3f46b980c761e7da59` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/sql-createeventtrigger.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/sql-createsubscription.html` | web | html | 27,715 | `5225f30ab68dcb47a74136fc1511f4e8a510e83abb15891780590229133a96a2` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/sql-createsubscription.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/sql-prepare-transaction.html` | web | html | 8,929 | `bc816b271b844d5b2f92d4ab302029f4d63f0da0588ae7f040f9b81b9843858a` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/sql-prepare-transaction.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/sql-rollback-prepared.html` | web | html | 4,706 | `7689bac9e42d3fc1f95f7706f7addb4c6265b43990d043819c1164e93fae1eaf` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/sql-rollback-prepared.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/sql-unlisten.html` | web | html | 5,015 | `cc185458cfd55231d69a5058298473ec3f1be3bbb39d8396eb7b9d37a0c4bd7a` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/sql-unlisten.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/textsearch-configuration.html` | web | html | 6,383 | `91d604e2b3d8e7666ac86d267715f9e49bbc6fb3e4ad5015742e49c23c80bb2f` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/textsearch-configuration.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/trigger-definition.html` | web | html | 23,753 | `b9bcc2a0cb8d9d610613ae84c71ffdb75b294788b23adf1f835e85a18592b29c` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/trigger-definition.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/tutorial-window.html` | web | html | 12,764 | `1f1db7413c1825e72570f2fc765694df2cc196063f309cbf71913af099d25d4c` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/tutorial-window.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/tutorial.html` | web | html | 5,975 | `08a8c0ae1e2c706013390f03a2f71ab81634664e03efe8210c3da43c91a96a72` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/tutorial.html |
| `html/postgresql-docs/16.1/doc/src/sgml/html/view-pg-stats-ext-exprs.html` | web | html | 12,422 | `c6d80c2be3c6f86f06bf69cf7debfd00370288ce7cb1b50ed84d54334e4c82a9` | PostgreSQL | 16.1 | https://ftp.postgresql.org/pub/source/v16.1/postgresql-16.1.tar.bz2#postgresql-16.1/doc/src/sgml/html/view-pg-stats-ext-exprs.html |

### html-python-docs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `html/python-docs/3.12.8/c-api/frame.html` | web | html | 36,560 | `ae4a40059363862d869bb59c6fbbaff4158bc13123212e0749fe16d6b9a18815` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/c-api/frame.html |
| `html/python-docs/3.12.8/c-api/intro.html` | web | html | 105,921 | `14253b8c1643a043c07909cca0509b6967beb5b7b77ef0e02337a1af2f815d4f` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/c-api/intro.html |
| `html/python-docs/3.12.8/c-api/tuple.html` | web | html | 53,827 | `81eae10481c1e500de9c37f81a186703ad730407605730576b716f899b37ec7c` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/c-api/tuple.html |
| `html/python-docs/3.12.8/deprecations/pending-removal-in-future.html` | web | html | 36,211 | `d5d2e6347de8d05d987fe8af547389ef1bdafd0977126212a9777f3ae0cb13c8` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/deprecations/pending-removal-in-future.html |
| `html/python-docs/3.12.8/faq/design.html` | web | html | 96,447 | `82835ab30366f2a818bf1a8b064765f5904fd4953662b23d5992955f99bd75b4` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/faq/design.html |
| `html/python-docs/3.12.8/faq/extending.html` | web | html | 51,175 | `80650e7a234bf88cbe4e2a2542d436dd30177bb1adc0061bfa906eef7bcd5bbd` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/faq/extending.html |
| `html/python-docs/3.12.8/faq/gui.html` | web | html | 20,079 | `5a195e00fdf41a9cb0811fef590d33a782e80d254bb3be0bacd9b1bbc52edec8` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/faq/gui.html |
| `html/python-docs/3.12.8/genindex-Q.html` | web | html | 15,022 | `031f3c583dc5b3ec5a354a2a2bde8356d682661b82365873066f64a3b840656e` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/genindex-Q.html |
| `html/python-docs/3.12.8/howto/enum.html` | web | html | 194,131 | `0c8156671fa4a604bc7ab32f2bebb78670b093ff429e8218153eecd866a27c68` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/howto/enum.html |
| `html/python-docs/3.12.8/library/dataclasses.html` | web | html | 128,884 | `0c6991d28679014cceeec2c3c3d701b649122ac24881a05c307771364e803e86` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/dataclasses.html |
| `html/python-docs/3.12.8/library/email.contentmanager.html` | web | html | 44,120 | `ba289d5139fe981ef8dba5e26b579e90e6798a2213ba1e88109461070742cd3e` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/email.contentmanager.html |
| `html/python-docs/3.12.8/library/email.encoders.html` | web | html | 23,759 | `eaf5bcde6a8c9996d96c4ba1f46dcaec14dfc6442a99855b32bcd18dad7ca475` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/email.encoders.html |
| `html/python-docs/3.12.8/library/email.mime.html` | web | html | 52,529 | `2444924e13cc02d7501b134eb472068ffee5063fcaa2cbebfc060443a329212e` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/email.mime.html |
| `html/python-docs/3.12.8/library/faulthandler.html` | web | html | 38,671 | `be09932244cc58bcd7bac53cb53bbe81cb35ea6449656aa6647478e605f8a2d4` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/faulthandler.html |
| `html/python-docs/3.12.8/library/html.parser.html` | web | html | 57,178 | `4c3f58cb1163538049c7ad80aa8e610308cdcb4d4f55563dc8205baa9b2a933d` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/html.parser.html |
| `html/python-docs/3.12.8/library/http.html` | web | html | 61,093 | `4aa5ce5830799cb4a98d83497e13836544c53e980ae1f46d8453d54b880cd8b7` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/http.html |
| `html/python-docs/3.12.8/library/lzma.html` | web | html | 76,228 | `302d80b50218f0823e5d9bdee6d39021ec322f1fd9d4602ca955ac261c660e3a` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/lzma.html |
| `html/python-docs/3.12.8/library/math.html` | web | html | 111,811 | `e6cd788ce410ce037147624bb44c6ab971c2e424628098c01241dde87d5edbf4` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/math.html |
| `html/python-docs/3.12.8/library/poplib.html` | web | html | 50,998 | `48bc250bd018858eef15936d0b931862bbf1e96618214c217be232210c7c01c1` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/poplib.html |
| `html/python-docs/3.12.8/library/shlex.html` | web | html | 74,024 | `0db3560cfede876b5ee1267734b2b9a83b72f225ab71046d0b41d5d4a1f62b1b` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/shlex.html |
| `html/python-docs/3.12.8/library/smtpd.html` | web | html | 14,527 | `efa2cefb22d9e9df966f68aeba06b937bbe38e9a16669c2314951ed256fd3896` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/smtpd.html |
| `html/python-docs/3.12.8/library/urllib.error.html` | web | html | 27,029 | `7665fbc8149295d935271dbc94fe24a3929baebc2f1ffa088cd54661e39082ac` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/urllib.error.html |
| `html/python-docs/3.12.8/library/urllib.robotparser.html` | web | html | 29,965 | `2e5a9dff63961b6953ef3c854ab049000c38c62d06a823e83a128eeed2868eba` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/library/urllib.robotparser.html |
| `html/python-docs/3.12.8/reference/expressions.html` | web | html | 222,200 | `a32227743c2bb6566f146e93838a744282d26cb76742580085075a65aed593ed` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/reference/expressions.html |
| `html/python-docs/3.12.8/tutorial/interactive.html` | web | html | 17,598 | `41946cc142752981aca0c97e7a8efb9adba3411db85b2431a22fedd1fd42cb72` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/tutorial/interactive.html |
| `html/python-docs/3.12.8/whatsnew/2.7.html` | web | html | 349,219 | `1581997bc432130cfdcd53e68fd9e122db1c37629e2a57a358e43a620f64baec` | PSF-2.0 | 3.12.8 | https://www.python.org/ftp/python/doc/3.12.8/python-3.12.8-docs-html.tar.bz2#python-3.12.8-docs-html/whatsnew/2.7.html |

### lctb

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `lctb/enwik8` (large) | dev | xml | 100,000,000 | `2b49720ec4d78c3c9fabaee6e4179a5e997302b3a70029f30f2d582218c024a8` | CC BY-SA (Wikipedia text dump 2006-03-03) | enwik8 | https://mattmahoney.net/dc/enwik8.zip#enwik8 |

### npm-@angular/animations

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/animations/22.3.3/fesm2022/_private_export-chunk.mjs` | web | js | 8,451 | `c332f8ff8ce44d73a45c6e7f3cfead490186fd252679f09c4c0bdfc9babbb8d9` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/animations/-/animations-22.3.3.tgz#package/fesm2022/_private_export-chunk.mjs |
| `npm/@angular/animations/22.3.3/fesm2022/_util-chunk.mjs.map` | web | sourcemap | 50,225 | `0428c4776e287eeff1f2df56eaad06d11a9b382d3faa07a0a4c65195a54527a8` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/animations/-/animations-22.3.3.tgz#package/fesm2022/_util-chunk.mjs.map |
| `npm/@angular/animations/22.3.3/fesm2022/animations.mjs` | web | js | 5,527 | `3c1ca7b3ad6fcc9d9094ecfb9b63ff93982ec002dec0d38a26f905b41b40a0ad` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/animations/-/animations-22.3.3.tgz#package/fesm2022/animations.mjs |
| `npm/@angular/animations/22.3.3/fesm2022/browser.mjs` | web | js | 125,406 | `b5553c91e899dcdcc43fd4699968ae58aff26f194696d6913a9a5144dd573294` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/animations/-/animations-22.3.3.tgz#package/fesm2022/browser.mjs |
| `npm/@angular/animations/22.3.3/types/_animation_player-chunk.d.ts` | web | source | 50,277 | `efbc45d6837f2b7fcca8cda908faaab5e3d72d31de8b4918a67422872d029a34` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/animations/-/animations-22.3.3.tgz#package/types/_animation_player-chunk.d.ts |

### npm-@angular/cdk

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/cdk/22.3.3/fesm2022/a11y.mjs` | web | js | 24,586 | `89ae8993f43e7f4d0549517f771874cf27f12f52ead81bffba8c5a0004f4567d` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/fesm2022/a11y.mjs |
| `npm/@angular/cdk/22.3.3/fesm2022/dialog.mjs` | web | js | 24,204 | `d05f1c201548768f8726df86b742a108cb8a47fd4945ac961d7e79fb4b2ddf70` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/fesm2022/dialog.mjs |
| `npm/@angular/cdk/22.3.3/fesm2022/observers-private.mjs` | web | js | 3,324 | `65475af6279416f20087503d150cc534dc0ed93396965c178868d19230f252e0` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/fesm2022/observers-private.mjs |
| `npm/@angular/cdk/22.3.3/fesm2022/observers.mjs.map` | web | sourcemap | 13,334 | `253839c594dc66c0a60f5d27ede5183b099a1eb867fdbb5829cbe99db03246cc` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/fesm2022/observers.mjs.map |
| `npm/@angular/cdk/22.3.3/overlay-prebuilt.css` | web | css | 2,127 | `7f0031f8fde16ef69aa259d2ec2b1ffbbf032102e8490d59d8fad5dcc8b6fd0e` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/overlay-prebuilt.css |
| `npm/@angular/cdk/22.3.3/schematics/collection.json` | web | json | 559 | `62e647845283f789c88543ba5724095a792331467e7d45816f7e29f906e7ff87` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/schematics/collection.json |
| `npm/@angular/cdk/22.3.3/schematics/ng-generate/drag-drop/schema.json` | web | json | 2,704 | `feb88cb69ac7d37cc8069d91034ee6a3d8f515dcbecaa805b8eb57c4563ff545` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/schematics/ng-generate/drag-drop/schema.json |
| `npm/@angular/cdk/22.3.3/schematics/ng-update/data/output-names.d.ts` | web | source | 815 | `3984e96a7edafa4863d1784be1e9345528ebffe8bb146aa9bc666674a9e9d67d` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/schematics/ng-update/data/output-names.d.ts |
| `npm/@angular/cdk/22.3.3/text-field-prebuilt.css` | web | css | 687 | `f40f34a8232b06d78725213bf96fc9b7c7882b1ee63633b08013f88f50c4f8c8` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/cdk/-/cdk-22.3.3.tgz#package/text-field-prebuilt.css |

### npm-@angular/common

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/common/22.3.3/locales/ar.d.ts` | web | source | 1,698 | `62a5598b24aa75e257dd5867b8c9380b24faf2ccc51d2e059853a99bb85fc779` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/common/-/common-22.3.3.tgz#package/locales/ar.d.ts |
| `npm/@angular/common/22.3.3/locales/bal-Latn.js` | web | js | 4,009 | `7ac874d74c3648b301d350030e21c1193bc8a08e872dd3a791a10535274de008` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/common/-/common-22.3.3.tgz#package/locales/bal-Latn.js |
| `npm/@angular/common/22.3.3/locales/global/dje.js` | web | js | 1,398 | `979b14e09790e0b570012e0d20e1a8cad5a2df813fca5069c4eea37e0e7babbf` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/common/-/common-22.3.3.tgz#package/locales/global/dje.js |
| `npm/@angular/common/22.3.3/locales/ha-NE.js` | web | js | 1,391 | `7c84acdc54a147910e452feb5c264726ed6ace2258b38aa93e314da8b8dd24c7` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/common/-/common-22.3.3.tgz#package/locales/ha-NE.js |
| `npm/@angular/common/22.3.3/locales/pap-AW.js.map` | web | sourcemap | 2,575 | `23c740782eca7d713a5def27b5ae6265f5be5ac48c9ae55181a9eb5ccd735b86` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/common/-/common-22.3.3.tgz#package/locales/pap-AW.js.map |

### npm-@angular/core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/core/22.3.3/fesm2022/primitives-event-dispatch.mjs.map` | web | sourcemap | 119,755 | `8aa0497c32898f84fd6ef4ab58c60ea2d9be474d9bf68d28e87e800639737aa5` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/fesm2022/primitives-event-dispatch.mjs.map |
| `npm/@angular/core/22.3.3/schematics/bundles/migrate_ts_type_references-BNAUjJht.cjs` | web | js | 88,844 | `dbb89abaf3b1678c42af571f4cc4f8acec00298a1ea5ad73e86f8c3b871b5b9a` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/bundles/migrate_ts_type_references-BNAUjJht.cjs |
| `npm/@angular/core/22.3.3/schematics/bundles/ngclass-to-class-migration.cjs` | web | js | 29,460 | `ea187e3b63a46cba80263d8673ddceafa6be17cf98bade9cbede2716699863a9` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/bundles/ngclass-to-class-migration.cjs |
| `npm/@angular/core/22.3.3/schematics/bundles/service-migration.cjs` | web | js | 7,108 | `88506c4bc89d67a518ec7aa723fc1940dd913e736d85ca3c3306b52c527f2683` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/bundles/service-migration.cjs |
| `npm/@angular/core/22.3.3/schematics/collection.json` | web | json | 4,571 | `06564fad9d692ee9766073425ca1dc5d9205559827c36b734a2f51bfb870752a` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/collection.json |
| `npm/@angular/core/22.3.3/schematics/migrations.json` | web | json | 1,915 | `ac2785db0b95a48eb83cf1f8fb838bb7949e419d7b5649eea8e1bdbe8f3b83d7` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/migrations.json |
| `npm/@angular/core/22.3.3/schematics/ng-generate/control-flow-migration/schema.json` | web | json | 610 | `698114ea1a4c00dbe55fb55796765e7467a46d9429812df12a3972d48a0bb730` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/ng-generate/control-flow-migration/schema.json |
| `npm/@angular/core/22.3.3/schematics/ng-generate/signal-input-migration/schema.json` | web | json | 1,200 | `0442e738eabb7e21c41587c9b22c7fd4b54860bd74742ea323676e8f3fdc657d` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/ng-generate/signal-input-migration/schema.json |
| `npm/@angular/core/22.3.3/schematics/ng-generate/standalone-migration/schema.json` | web | json | 1,205 | `d170aa83266c577716d0f951f969d53cf10e9a4bee5e9bd338265ce9185fd51b` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/schematics/ng-generate/standalone-migration/schema.json |
| `npm/@angular/core/22.3.3/third_party/webmcp-types/dist/index.d.ts` | web | source | 11,409 | `ea7f5cb1c9e048ce92065655da2e093123a39e3f80e8755e3696020efa9523a0` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/core/-/core-22.3.3.tgz#package/third_party/webmcp-types/dist/index.d.ts |

### npm-@angular/forms

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/forms/22.3.3/fesm2022/_validation_errors-chunk.mjs` | web | js | 57,345 | `c4bf8fcf6fd3e7fb51b0f1640a3adac8cc27667fd9832e488dd9f09bf1a36044` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/forms/-/forms-22.3.3.tgz#package/fesm2022/_validation_errors-chunk.mjs |
| `npm/@angular/forms/22.3.3/fesm2022/forms.mjs` | web | js | 167,083 | `9354e0712814214f0767a864cd3176f132bbe958d36d652ec6f21cf088f8b499` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/forms/-/forms-22.3.3.tgz#package/fesm2022/forms.mjs |
| `npm/@angular/forms/22.3.3/fesm2022/signals-compat.mjs` | web | js | 22,830 | `caa4b25e08366f46324f448def9121f73687e57977d076fb28c24ad4c9aa759b` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/forms/-/forms-22.3.3.tgz#package/fesm2022/signals-compat.mjs |
| `npm/@angular/forms/22.3.3/fesm2022/signals.mjs.map` | web | sourcemap | 203,437 | `f1d8721283401075062a948a5f8ee93e7910e5c4421c162da5690b15dce0677d` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/forms/-/forms-22.3.3.tgz#package/fesm2022/signals.mjs.map |
| `npm/@angular/forms/22.3.3/types/signals-compat.d.ts` | web | source | 12,112 | `f91e9973ea01a09c105450711f5d694501ff164d49ff547ac3882bd6d276aa2d` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/forms/-/forms-22.3.3.tgz#package/types/signals-compat.d.ts |

### npm-@angular/material

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/material/22.3.3/fesm2022/_line-chunk.mjs.map` | web | sourcemap | 3,884 | `790976197ca9e714673baabedad38250ba6248493171e6e0963bb608ace0ae9e` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/fesm2022/_line-chunk.mjs.map |
| `npm/@angular/material/22.3.3/fesm2022/_ripple-loader-chunk.mjs` | web | js | 5,060 | `43c6e627d7ca5b769190d2934c655f3e82c661beab76f5a7ba77f17ba6dc6e4a` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/fesm2022/_ripple-loader-chunk.mjs |
| `npm/@angular/material/22.3.3/fesm2022/dialog-testing.mjs` | web | js | 4,106 | `bfc43973f12d79d430d780ffabc80aec8267be387a17dca9dbcf4695db542abf` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/fesm2022/dialog-testing.mjs |
| `npm/@angular/material/22.3.3/fesm2022/sidenav-testing.mjs` | web | js | 2,805 | `76a49bee7c5a9956545c25a64f87da70562adecec34ba69b45c7e9ed8ce34128` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/fesm2022/sidenav-testing.mjs |
| `npm/@angular/material/22.3.3/prebuilt-themes/azure-blue.css` | web | css | 7,394 | `4d1e650c1cbd8dcd16fa0369ab73ad321750c58a888c6bf29052f089ee906ed2` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/prebuilt-themes/azure-blue.css |
| `npm/@angular/material/22.3.3/prebuilt-themes/indigo-pink.css` | web | css | 110,845 | `a3253fd09eda531c9539a738b9fe6eedcec5e18f2883edb82d9d760a390ad1a1` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/prebuilt-themes/indigo-pink.css |
| `npm/@angular/material/22.3.3/prebuilt-themes/rose-red.css` | web | css | 7,394 | `72d91da2a5906689c53a07ecd23c53751ec874c7c8d525d67b1a78ed5b7a112a` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/prebuilt-themes/rose-red.css |
| `npm/@angular/material/22.3.3/schematics/collection.json` | web | json | 2,090 | `0e38c43bf3d4f35efc6c95d3b3a42d52dcb1cbfcf75b62de6e086507d7a47ef9` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/schematics/collection.json |
| `npm/@angular/material/22.3.3/schematics/ng-generate/address-form/schema.json` | web | json | 2,713 | `b66504e6d68ec9351db4f407b46640c2e99da2e0a05260cb88a4cc702fc04930` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/schematics/ng-generate/address-form/schema.json |
| `npm/@angular/material/22.3.3/schematics/ng-generate/navigation/schema.json` | web | json | 2,913 | `db980d81282115f97e829dc0e9a3d79edfc8a9c2204dc5c11e67ff7691dcf0ad` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/schematics/ng-generate/navigation/schema.json |
| `npm/@angular/material/22.3.3/schematics/ng-generate/theme-color/schema.json` | web | json | 2,803 | `64a3b1b53baa5dff7ad4cc0346fdc32f08867c51de63daf4b750a626bba42fac` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/schematics/ng-generate/theme-color/schema.json |
| `npm/@angular/material/22.3.3/schematics/ng-generate/tree/schema.json` | web | json | 2,698 | `ddfeb3c4e3a1fc3c39217b4321e4dac757b147783dd3ccdaf3daa54431957252` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/schematics/ng-generate/tree/schema.json |
| `npm/@angular/material/22.3.3/types/button.d.ts` | web | source | 5,889 | `ab8a1d858d8722c1d5fe7322dfa480dfd30a0b7f1473f90b53a7fa82fc237f77` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/material/-/material-22.3.3.tgz#package/types/button.d.ts |

### npm-@angular/platform-browser

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/platform-browser/22.3.3/fesm2022/_dom_renderer-chunk.mjs` | web | js | 26,397 | `793216035f11496968b07fc50e8358400ed5d1bc0f6c29896f4f4f59d795fa45` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/platform-browser/-/platform-browser-22.3.3.tgz#package/fesm2022/_dom_renderer-chunk.mjs |
| `npm/@angular/platform-browser/22.3.3/fesm2022/animations-async.mjs` | web | js | 7,485 | `e88e9aec4f363d20440015d315282c08e6bf841c1a4104ebc8753f93a147bc34` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/platform-browser/-/platform-browser-22.3.3.tgz#package/fesm2022/animations-async.mjs |
| `npm/@angular/platform-browser/22.3.3/fesm2022/animations.mjs` | web | js | 5,478 | `73eb3bed81066f0e6df9e16a5ee1d701cdc749c98ab6482847237ed23240e568` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/platform-browser/-/platform-browser-22.3.3.tgz#package/fesm2022/animations.mjs |
| `npm/@angular/platform-browser/22.3.3/fesm2022/animations.mjs.map` | web | sourcemap | 11,108 | `54152b62db699cc2e5678fe24a47d1146a0bc9cb3a51a6d1c20f62ad3833e431` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/platform-browser/-/platform-browser-22.3.3.tgz#package/fesm2022/animations.mjs.map |
| `npm/@angular/platform-browser/22.3.3/types/platform-browser.d.ts` | web | source | 32,490 | `53af93812326c6baae3f1cfd66449194da425e70dd74e09a6d0afe71cb8a55dd` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/platform-browser/-/platform-browser-22.3.3.tgz#package/types/platform-browser.d.ts |

### npm-@angular/router

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@angular/router/22.3.3/fesm2022/_router-chunk.mjs` | web | js | 176,492 | `9d865dae428535b46b4dde9928bfb1c55fa4c840468ccfa7da124dcefee5887b` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/router/-/router-22.3.3.tgz#package/fesm2022/_router-chunk.mjs |
| `npm/@angular/router/22.3.3/fesm2022/_router_module-chunk.mjs` | web | js | 68,129 | `4f1b1ce8f4929c21cd20106a4bb496aada9fc7528950d1210e7df086cb517735` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/router/-/router-22.3.3.tgz#package/fesm2022/_router_module-chunk.mjs |
| `npm/@angular/router/22.3.3/fesm2022/router.mjs` | web | js | 2,770 | `95f9863e2d4f060e6678aa6f09fb2f2df4ceb9549bf96b49982b02650f330c8e` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/router/-/router-22.3.3.tgz#package/fesm2022/router.mjs |
| `npm/@angular/router/22.3.3/fesm2022/upgrade.mjs.map` | web | sourcemap | 7,095 | `d9dd366cef1caba85a2ef14853b1c094d8901a25f6adb7cbcb7f56140f16bc8a` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/router/-/router-22.3.3.tgz#package/fesm2022/upgrade.mjs.map |
| `npm/@angular/router/22.3.3/types/_router_module-chunk.d.ts` | web | source | 157,480 | `0d3337c35567e2c150cffde6d236a8c14ab0a4755c8acda956e1a89a814f5a29` | MIT | 22.3.3 | https://registry.npmjs.org/@angular/router/-/router-22.3.3.tgz#package/types/_router_module-chunk.d.ts |

### npm-@antv/g2

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@antv/g2/5.4.9/esm/shape/line/smooth.js` | web | js | 1,223 | `e6cb73a25369797a676c8a168b197db7fc5d8530f816e395987efb272edd099e` | MIT | 5.4.9 | https://registry.npmjs.org/@antv/g2/-/g2-5.4.9.tgz#package/esm/shape/line/smooth.js |
| `npm/@antv/g2/5.4.9/lib/component/legendContinuousBlock.js` | web | js | 624 | `accfaa72ea33b84a43a16affc00cb9489c2b328b8ee5189331c717bdd803f074` | MIT | 5.4.9 | https://registry.npmjs.org/@antv/g2/-/g2-5.4.9.tgz#package/lib/component/legendContinuousBlock.js |
| `npm/@antv/g2/5.4.9/lib/utils/mark.js.map` | web | sourcemap | 1,165 | `431ed65a88a3244bff41eeb20e125a86c2a8d0070bacf1dc644b71af2419fccd` | MIT | 5.4.9 | https://registry.npmjs.org/@antv/g2/-/g2-5.4.9.tgz#package/lib/utils/mark.js.map |

### npm-@aws-sdk/client-s3

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@aws-sdk/client-s3/3.1189.0/dist-es/endpoint/EndpointParameters.js` | web | js | 1,460 | `a71259f26aa6b2c94a9729b8c238d68a7c39c709d4d5fa92cb2c8c0d4b7b3414` | Apache-2.0 | 3.1189.0 | https://registry.npmjs.org/@aws-sdk/client-s3/-/client-s3-3.1189.0.tgz#package/dist-es/endpoint/EndpointParameters.js |
| `npm/@aws-sdk/client-s3/3.1189.0/dist-es/endpoint/endpointResolver.js` | web | js | 922 | `516c4ac5c2fb877676c8f7e3981d4b05bf3fbce542445b1a4636710bba8d1c51` | Apache-2.0 | 3.1189.0 | https://registry.npmjs.org/@aws-sdk/client-s3/-/client-s3-3.1189.0.tgz#package/dist-es/endpoint/endpointResolver.js |

### npm-@babel/runtime

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@babel/runtime/8.1.7/helpers/esm/applyDecs2311.js` | web | js | 4,493 | `53c05ffd4988b149ec4cfb4ee2ee80c7b01e96b84426ab12a92ea6ef8f63185b` | MIT | 8.1.7 | https://registry.npmjs.org/@babel/runtime/-/runtime-8.1.7.tgz#package/helpers/esm/applyDecs2311.js |
| `npm/@babel/runtime/8.1.7/helpers/esm/usingCtx.js` | web | js | 1,733 | `638141c6ff255fd00c4a1f7c1e0d2b15431d60954c3f963e152d604cfe27bc26` | MIT | 8.1.7 | https://registry.npmjs.org/@babel/runtime/-/runtime-8.1.7.tgz#package/helpers/esm/usingCtx.js |

### npm-@babel/standalone

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@babel/standalone/8.1.7/babel.js` | web | js | 4,091,861 | `9724abbf9410a4f0c402b3fdb030f810bdf7da69cd1bec9259e040c735f0d79d` | MIT | 8.1.7 | https://registry.npmjs.org/@babel/standalone/-/standalone-8.1.7.tgz#package/babel.js |
| `npm/@babel/standalone/8.1.7/babel.min.js` | web | js | 2,251,186 | `d1d32106472179b54dcd9a71c874ccf4722e5840012997aa4ce7ad20827da562` | MIT | 8.1.7 | https://registry.npmjs.org/@babel/standalone/-/standalone-8.1.7.tgz#package/babel.min.js |

### npm-@babylonjs/core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@babylonjs/core/9.39.0/FlowGraph/Blocks/Data/Physics/flowGraphGetAngularVelocityBlock.pure.js` | web | js | 1,994 | `63080fe25e8d4b124a9975cdf16832b90e906640540d304b305dfe9856ef9421` | Apache-2.0 | 9.39.0 | https://registry.npmjs.org/@babylonjs/core/-/core-9.39.0.tgz#package/FlowGraph/Blocks/Data/Physics/flowGraphGetAngularVelocityBlock.pure.js |
| `npm/@babylonjs/core/9.39.0/FlowGraph/Blocks/Data/Utils/flowGraphFunctionReferenceBlock.pure.js` | web | js | 1,946 | `5077038b7956d1ae18c3865ba73841290fc123a34814e48edb7a32ab9aa719ab` | Apache-2.0 | 9.39.0 | https://registry.npmjs.org/@babylonjs/core/-/core-9.39.0.tgz#package/FlowGraph/Blocks/Data/Utils/flowGraphFunctionReferenceBlock.pure.js |
| `npm/@babylonjs/core/9.39.0/FlowGraph/Blocks/Data/flowGraphConstantBlock.js.map` | web | sourcemap | 637 | `86dec9f025b3cd9ad6c05f07047cd4fabfb41ac4b4a655843956fe03afa3402e` | Apache-2.0 | 9.39.0 | https://registry.npmjs.org/@babylonjs/core/-/core-9.39.0.tgz#package/FlowGraph/Blocks/Data/flowGraphConstantBlock.js.map |
| `npm/@babylonjs/core/9.39.0/assets/Basis/basis_transcoder.wasm` | web | wasm | 472,914 | `57edc886080bbcda30a399c9d56efed5813335c8ac968a6f9bb080826c1d099c` | Apache-2.0 | 9.39.0 | https://registry.npmjs.org/@babylonjs/core/-/core-9.39.0.tgz#package/assets/Basis/basis_transcoder.wasm |
| `npm/@babylonjs/core/9.39.0/assets/glslang/glslang.wasm` | web | wasm | 943,680 | `d79453e0803ebcdf3753c6b1d8d51543b52fed96f7f0d4aec94acd847e225169` | Apache-2.0 | 9.39.0 | https://registry.npmjs.org/@babylonjs/core/-/core-9.39.0.tgz#package/assets/glslang/glslang.wasm |
| `npm/@babylonjs/core/9.39.0/assets/twgsl/twgsl.wasm` | web | wasm | 1,702,916 | `a434c2decdbb38caadf5f486d806384a1543554828c983c77922b2d92579914c` | Apache-2.0 | 9.39.0 | https://registry.npmjs.org/@babylonjs/core/-/core-9.39.0.tgz#package/assets/twgsl/twgsl.wasm |

### npm-@biomejs/wasm-web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@biomejs/wasm-web/2.6.11/biome_wasm.js` | web | js | 37,858 | `5b859961d433525f7010c97e9edff3baac77419ab51933ef9abe9497707801d7` | MIT OR Apache-2.0 | 2.6.11 | https://registry.npmjs.org/@biomejs/wasm-web/-/wasm-web-2.6.11.tgz#package/biome_wasm.js |

### npm-@bokuweb/zstd-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@bokuweb/zstd-wasm/0.0.28/dist/common/zstd.wasm` | web | wasm | 250,531 | `c2b26d1969ae6f4d52bcc04b506cc480312e71b28023da4d0eb2e6b3b7ed664b` | MIT | 0.0.28 | https://registry.npmjs.org/@bokuweb/zstd-wasm/-/zstd-wasm-0.0.28.tgz#package/dist/common/zstd.wasm |
| `npm/@bokuweb/zstd-wasm/0.0.28/dist/esm/simple/decompress.js` | web | js | 1,851 | `6eaabc6264e21840cefa886a018c9d5d2dc343f807e3f470bde7bebd845fe647` | MIT | 0.0.28 | https://registry.npmjs.org/@bokuweb/zstd-wasm/-/zstd-wasm-0.0.28.tgz#package/dist/esm/simple/decompress.js |
| `npm/@bokuweb/zstd-wasm/0.0.28/dist/esm/simple/decompress_using_dict.js` | web | js | 1,714 | `002e59458ce00c2e480099d9ba069c9b177c726819b4513917aaadcc8445ed68` | MIT | 0.0.28 | https://registry.npmjs.org/@bokuweb/zstd-wasm/-/zstd-wasm-0.0.28.tgz#package/dist/esm/simple/decompress_using_dict.js |

### npm-@builder.io/qwik

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@builder.io/qwik/1.20.5/bindings/qwik_wasm_bg.wasm` | web | wasm | 3,125,516 | `c901391d9f7d6e91934e9425abce474d660833ee516bb1867f7afd4a0f37e346` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/bindings/qwik_wasm_bg.wasm |
| `npm/@builder.io/qwik/1.20.5/dist/core.cjs` | web | js | 381,351 | `bc7d5d13a351a1188e552462f09611da4e75e4a911ee01440a3ef683a48ca34e` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/core.cjs |
| `npm/@builder.io/qwik/1.20.5/dist/core.mjs` | web | js | 338,613 | `83c5a4369fbbffb38273c0a59a162e9f506fa5dbc443f77972184d1f3ef788be` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/core.mjs |
| `npm/@builder.io/qwik/1.20.5/dist/core.mjs.map` | web | sourcemap | 1,722,494 | `c2983071881582b6484c3386f4dc6ce8f93761b03ef9d27d2db5ec4e504cb4ee` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/core.mjs.map |
| `npm/@builder.io/qwik/1.20.5/dist/server.d.ts` | web | source | 13,672 | `eb1ddaaa2f4c71e426399e704a21bc28dd1f5c8d62f702eccd3232db6f819611` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/server.d.ts |
| `npm/@builder.io/qwik/1.20.5/dist/server.mjs` | web | js | 44,428 | `3b14281dce0e60367ce89db6c6559f7391de5b1c34658e027404a6c97848972b` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/server.mjs |
| `npm/@builder.io/qwik/1.20.5/dist/starters/adapters/azure-swa/public/staticwebapp.config.json` | web | json | 525 | `71045c2e301330665eead60048d7e6a1716599be4484a3f674542c2d2374ceba` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/starters/adapters/azure-swa/public/staticwebapp.config.json |
| `npm/@builder.io/qwik/1.20.5/dist/starters/adapters/firebase/firebase.json` | web | json | 662 | `2638999e527675a4227f741af6ee0528d70bb1d09eb77de2eefe4ff2a6832471` | MIT | 1.20.5 | https://registry.npmjs.org/@builder.io/qwik/-/qwik-1.20.5.tgz#package/dist/starters/adapters/firebase/firebase.json |

### npm-@chakra-ui/react

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@chakra-ui/react/3.38.0/dist/cjs/components/fieldset/index.cjs` | web | js | 654 | `b7bedf4cfe1c8752f3c451eb1f2a4005eb8b9b212aee1b8b0acd9c0867fb953f` | MIT | 3.38.0 | https://registry.npmjs.org/@chakra-ui/react/-/react-3.38.0.tgz#package/dist/cjs/components/fieldset/index.cjs |
| `npm/@chakra-ui/react/3.38.0/dist/cjs/components/slider/namespace.cjs` | web | js | 846 | `1c00197649366599867730e7a201df40c0ee5b5c8de5dce7f9bc5029f9b53409` | MIT | 3.38.0 | https://registry.npmjs.org/@chakra-ui/react/-/react-3.38.0.tgz#package/dist/cjs/components/slider/namespace.cjs |

### npm-@codemirror/lang-javascript

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@codemirror/lang-javascript/6.2.5/dist/index.cjs` | web | js | 20,753 | `85086af4aa0f197d88080d2a72a7e16b7c056d3353a834b6f49589c1059bd477` | MIT | 6.2.5 | https://registry.npmjs.org/@codemirror/lang-javascript/-/lang-javascript-6.2.5.tgz#package/dist/index.cjs |
| `npm/@codemirror/lang-javascript/6.2.5/dist/index.d.cts` | web | source | 3,685 | `3282b8668ebf36b1a79d70a09b015e5301e76ffa4f9e8a2042bbbfe03cd934d5` | MIT | 6.2.5 | https://registry.npmjs.org/@codemirror/lang-javascript/-/lang-javascript-6.2.5.tgz#package/dist/index.d.cts |
| `npm/@codemirror/lang-javascript/6.2.5/dist/index.js` | web | js | 20,788 | `3f6f84c3139a3e2601e2c81c9b26f80e5bcc4ba2da4e493303c74d948a327400` | MIT | 6.2.5 | https://registry.npmjs.org/@codemirror/lang-javascript/-/lang-javascript-6.2.5.tgz#package/dist/index.js |

### npm-@codemirror/language

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@codemirror/language/6.13.1/dist/index.cjs` | web | js | 98,684 | `4fd7d0b7a5fc9480e1d89ee5abbec41e95649c81f098e2e587194f3542d55d81` | MIT | 6.13.1 | https://registry.npmjs.org/@codemirror/language/-/language-6.13.1.tgz#package/dist/index.cjs |
| `npm/@codemirror/language/6.13.1/dist/index.d.cts` | web | source | 39,395 | `1e8ac12db5ddd9d0d3a5550485b99765d751794514ed98913445df064b3bfcf2` | MIT | 6.13.1 | https://registry.npmjs.org/@codemirror/language/-/language-6.13.1.tgz#package/dist/index.d.cts |
| `npm/@codemirror/language/6.13.1/dist/index.js` | web | js | 97,134 | `3ee82597686d97904b1c0df409661c2e6386e206b9122ac309622e225a0075ff` | MIT | 6.13.1 | https://registry.npmjs.org/@codemirror/language/-/language-6.13.1.tgz#package/dist/index.js |

### npm-@codemirror/state

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@codemirror/state/6.7.6/dist/index.cjs` | web | js | 147,725 | `fe86b098b892ec3aa3b1043fb77f7ab1495ea751420a536f906ff2d7603c255f` | MIT | 6.7.6 | https://registry.npmjs.org/@codemirror/state/-/state-6.7.6.tgz#package/dist/index.cjs |
| `npm/@codemirror/state/6.7.6/dist/index.d.cts` | web | source | 66,274 | `ed7979834d3ba56cf6391fcb23eac0e550fc58cb322ef76defa83aa9e0a23d22` | MIT | 6.7.6 | https://registry.npmjs.org/@codemirror/state/-/state-6.7.6.tgz#package/dist/index.d.cts |
| `npm/@codemirror/state/6.7.6/dist/index.js` | web | js | 147,400 | `cf4ffe7d177bf2c7c5da66c49be0811cc79a29e12cb658238876bbdcef12939c` | MIT | 6.7.6 | https://registry.npmjs.org/@codemirror/state/-/state-6.7.6.tgz#package/dist/index.js |

### npm-@codemirror/view

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@codemirror/view/6.44.3/dist/index.cjs` | web | js | 505,371 | `8c6e9a57f2bef1498e6d90b0459b6976d33e8749f14fdffcb152843b85ca4374` | MIT | 6.44.3 | https://registry.npmjs.org/@codemirror/view/-/view-6.44.3.tgz#package/dist/index.cjs |
| `npm/@codemirror/view/6.44.3/dist/index.d.cts` | web | source | 93,000 | `b6095756656a7d9ac780e3f8572745d10ebe93253a8dfc7d5dd0575de76e7543` | MIT | 6.44.3 | https://registry.npmjs.org/@codemirror/view/-/view-6.44.3.tgz#package/dist/index.d.cts |
| `npm/@codemirror/view/6.44.3/dist/index.js` | web | js | 504,388 | `04199b4d626fd4efd295fa427bd3e62fb84961a4fbf8df94508588908606da73` | MIT | 6.44.3 | https://registry.npmjs.org/@codemirror/view/-/view-6.44.3.tgz#package/dist/index.js |

### npm-@dimforge/rapier2d

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@dimforge/rapier2d/0.21.0/dynamics/soft_body.js` | web | js | 52,604 | `2486f15d897e03afe9039925183365948dc3e2742f5c511445b406cc780b2a53` | Apache-2.0 | 0.21.0 | https://registry.npmjs.org/@dimforge/rapier2d/-/rapier2d-0.21.0.tgz#package/dynamics/soft_body.js |
| `npm/@dimforge/rapier2d/0.21.0/rapier_wasm2d.js` | web | js | 1,199 | `3c8432b664b15c987a344b2249c1ef570b10454e1d6d9642b9d294972bbb8033` | Apache-2.0 | 0.21.0 | https://registry.npmjs.org/@dimforge/rapier2d/-/rapier2d-0.21.0.tgz#package/rapier_wasm2d.js |
| `npm/@dimforge/rapier2d/0.21.0/rapier_wasm2d_bg.wasm` | web | wasm | 2,404,467 | `322b00649f412e75e047c79741b6b89e6323f6f81034d114a9e8ab872bae7435` | Apache-2.0 | 0.21.0 | https://registry.npmjs.org/@dimforge/rapier2d/-/rapier2d-0.21.0.tgz#package/rapier_wasm2d_bg.wasm |

### npm-@dimforge/rapier3d

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@dimforge/rapier3d/0.21.0/dynamics/soft_body.js` | web | js | 55,465 | `8f780ee0818e45edd10807d67df1927c83e2d9d760ae9f324d66c777d623b468` | Apache-2.0 | 0.21.0 | https://registry.npmjs.org/@dimforge/rapier3d/-/rapier3d-0.21.0.tgz#package/dynamics/soft_body.js |
| `npm/@dimforge/rapier3d/0.21.0/geometry/broad_phase.js` | web | js | 14,763 | `9f0fe25bc00602bbf2b7d7d3f2a4f74f588e79bd8c652308fd48dbcc77980583` | Apache-2.0 | 0.21.0 | https://registry.npmjs.org/@dimforge/rapier3d/-/rapier3d-0.21.0.tgz#package/geometry/broad_phase.js |
| `npm/@dimforge/rapier3d/0.21.0/rapier_wasm3d_bg.wasm` | web | wasm | 3,082,103 | `17cfa80eebd8de0291b948496dbffba724b98b489687f8272ca236a7bbf1dd4b` | Apache-2.0 | 0.21.0 | https://registry.npmjs.org/@dimforge/rapier3d/-/rapier3d-0.21.0.tgz#package/rapier_wasm3d_bg.wasm |

### npm-@dqbd/tiktoken

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@dqbd/tiktoken/1.0.22/encoders/cl100k_base.json` | web | json | 1,090,747 | `49a4e05dea02c8fafbd50cc4725c4aab8f39386c0afedef118e0dfebc2fe523a` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/encoders/cl100k_base.json |
| `npm/@dqbd/tiktoken/1.0.22/encoders/gpt2.json` | web | json | 545,308 | `199cf7ee5013d4cd95015d672fdc9d9d8ebf942f69fc5ed424148add1f533493` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/encoders/gpt2.json |
| `npm/@dqbd/tiktoken/1.0.22/encoders/o200k_base.js` | web | js | 2,325,473 | `d7be536526a9efd03b46910bdfbfcf73930bd58d23b7c8f433947805eeffa47d` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/encoders/o200k_base.js |
| `npm/@dqbd/tiktoken/1.0.22/encoders/o200k_base.json` | web | json | 2,325,457 | `df53e1a5f146e33a1b144d12ad9d685ee1b54dbc8b0950791ed45c933b119dc1` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/encoders/o200k_base.json |
| `npm/@dqbd/tiktoken/1.0.22/encoders/p50k_base.cjs` | web | js | 545,823 | `645a9f1937f10e285b30947ef1e64af7876a63cf1256d9b5dc6b85445a66050b` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/encoders/p50k_base.cjs |
| `npm/@dqbd/tiktoken/1.0.22/lite/tiktoken_bg.wasm` | web | wasm | 1,073,364 | `870fa4e0d8fe30a02b4703b2c4e24e7a8d99dcf6a1e8416c14b239f52a2eed55` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/lite/tiktoken_bg.wasm |
| `npm/@dqbd/tiktoken/1.0.22/registry.json` | web | json | 2,697 | `14f210869183775a5de95f11c790dcfac07fcd5ed18eca37ac09a4b581ee379c` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/registry.json |
| `npm/@dqbd/tiktoken/1.0.22/tiktoken_bg.wasm` | web | wasm | 5,593,287 | `dedd9a7b5d8d98b44448bedb371ade1c5327f7bb5dd9effe159da816473a415f` | MIT | 1.0.22 | https://registry.npmjs.org/@dqbd/tiktoken/-/tiktoken-1.0.22.tgz#package/tiktoken_bg.wasm |

### npm-@duckdb/duckdb-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@duckdb/duckdb-wasm/1.33.1-dev57.0/dist/duckdb-node-eh.worker.cjs` | web | js | 1,248,294 | `632b3d1f318bfb33aee886a2c583f83090bd2c743b1c2709024ef46b37cbd02e` | MIT | 1.33.1-dev57.0 | https://registry.npmjs.org/@duckdb/duckdb-wasm/-/duckdb-wasm-1.33.1-dev57.0.tgz#package/dist/duckdb-node-eh.worker.cjs |
| `npm/@duckdb/duckdb-wasm/1.33.1-dev57.0/dist/duckdb-node-mvp.worker.cjs` | web | js | 731,342 | `ac52ffa33bf1b759844889159f74baee3b8c0687be5c01295c9d5e01154e3a07` | MIT | 1.33.1-dev57.0 | https://registry.npmjs.org/@duckdb/duckdb-wasm/-/duckdb-wasm-1.33.1-dev57.0.tgz#package/dist/duckdb-node-mvp.worker.cjs |
| `npm/@duckdb/duckdb-wasm/1.33.1-dev57.0/dist/img/duckdb_version_badge.svg` | web | svg | 1,139 | `f5bf1844a1a7e8511407db1cd260bd96eafbd6d463e2711d8d789ebb59941bed` | MIT | 1.33.1-dev57.0 | https://registry.npmjs.org/@duckdb/duckdb-wasm/-/duckdb-wasm-1.33.1-dev57.0.tgz#package/dist/img/duckdb_version_badge.svg |
| `npm/@duckdb/duckdb-wasm/1.33.1-dev57.0/dist/img/duckdb_wasm.svg` | web | svg | 1,338 | `b7477c88de5e486f82fcdb2dabf25ac5bcb624dc13ddee8231fafd61025fef12` | MIT | 1.33.1-dev57.0 | https://registry.npmjs.org/@duckdb/duckdb-wasm/-/duckdb-wasm-1.33.1-dev57.0.tgz#package/dist/img/duckdb_wasm.svg |

### npm-@electric-sql/pglite

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@electric-sql/pglite/0.6.3/dist/contrib/isn.cjs` | web | js | 832 | `8089d6c1023473a96890ae86c9632a846746b17b5b1915fe837fcf2c8d9c6169` | Apache-2.0 | 0.6.3 | https://registry.npmjs.org/@electric-sql/pglite/-/pglite-0.6.3.tgz#package/dist/contrib/isn.cjs |
| `npm/@electric-sql/pglite/0.6.3/dist/contrib/pgcrypto.cjs` | web | js | 857 | `11039b661c5e61ea25db1785f6fcb263a0d6c8a4384f86b97d1ff0066e4421bf` | Apache-2.0 | 0.6.3 | https://registry.npmjs.org/@electric-sql/pglite/-/pglite-0.6.3.tgz#package/dist/contrib/pgcrypto.cjs |
| `npm/@electric-sql/pglite/0.6.3/dist/initdb.wasm` | web | wasm | 299,102 | `c2c2d7405169331202a2cdeb8cf7a5fe617c5f5b012e1f35186ae0d08b026584` | Apache-2.0 | 0.6.3 | https://registry.npmjs.org/@electric-sql/pglite/-/pglite-0.6.3.tgz#package/dist/initdb.wasm |

### npm-@expo-google-fonts/anton

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/anton/0.4.2/400Regular/Anton_400Regular.ttf` | web | font | 161,588 | `97aae409210d255fb3b92f18c8af2ed14941e10a1ee134a35bb91f52086de1d0` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/anton/-/anton-0.4.2.tgz#package/400Regular/Anton_400Regular.ttf |

### npm-@expo-google-fonts/archivo

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/archivo/0.4.2/800ExtraBold_Italic/Archivo_800ExtraBold_Italic.ttf` | web | font | 133,628 | `73e3e63c29283e3dc7e729c68d7114e31447fe3a67e78778480d8768ed5571ee` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/archivo/-/archivo-0.4.2.tgz#package/800ExtraBold_Italic/Archivo_800ExtraBold_Italic.ttf |
| `npm/@expo-google-fonts/archivo/0.4.2/index.js` | web | js | 1,845 | `7e5952000aefd097c8e7079d808c92afe110576caa5f786825e378aab67a9010` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/archivo/-/archivo-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/archivo/0.4.2/metadata.json` | web | json | 2,842 | `4ac6e5c61f9e22d8925d80486c9761557713838311c1dcc86592f7d8d1f76b8f` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/archivo/-/archivo-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/barlow

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/barlow/0.4.1/500Medium/Barlow_500Medium.ttf` | web | font | 98,244 | `f1f57edb6604f544ff75805ce37fffcd05ae00c308b0a0e83d28da1faa902fe1` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/barlow/-/barlow-0.4.1.tgz#package/500Medium/Barlow_500Medium.ttf |
| `npm/@expo-google-fonts/barlow/0.4.1/index.js` | web | js | 1,809 | `2526ecc6092da5cf109e0e30273e850f88bf0616489f528b8c573408d522521e` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/barlow/-/barlow-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/barlow/0.4.1/metadata.json` | web | json | 2,199 | `abbefedee91cbd6dcada8b379634c472296582720e4e7d222ac4a8f913ef039a` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/barlow/-/barlow-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/bebas-neue

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/bebas-neue/0.4.1/400Regular/BebasNeue_400Regular.ttf` | web | font | 57,676 | `830ea186acffc2316ed1a4e42319246ba3b46b04e33a211079249bf901193f04` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/bebas-neue/-/bebas-neue-0.4.1.tgz#package/400Regular/BebasNeue_400Regular.ttf |

### npm-@expo-google-fonts/bitter

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/bitter/0.4.2/100Thin/Bitter_100Thin.ttf` | web | font | 185,732 | `e23825ace30d7981787ef6b7c22061dcc782f6f4e6af06cd5edb63eda7d2e96c` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/bitter/-/bitter-0.4.2.tgz#package/100Thin/Bitter_100Thin.ttf |
| `npm/@expo-google-fonts/bitter/0.4.2/index.js` | web | js | 1,809 | `cf35d00a82490ffe46b3b8c5c4f6c0b609475b79a281b81e2b67ff6f1fcb0fd2` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/bitter/-/bitter-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/bitter/0.4.2/metadata.json` | web | json | 2,494 | `3a91606cf0894ca5b36308f7f02c5406402af6febe833acae5d5eee727896dc9` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/bitter/-/bitter-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/cabin

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/cabin/0.4.2/400Regular/Cabin_400Regular.ttf` | web | font | 76,536 | `e47570f20877067f12cbef70ce70a823c517b095ef461cc63cbc0f6ecaa2177b` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/cabin/-/cabin-0.4.2.tgz#package/400Regular/Cabin_400Regular.ttf |
| `npm/@expo-google-fonts/cabin/0.4.2/index.js` | web | js | 900 | `241358f1a70f2c9431e44ddd2af56178ca80796d19084594897989c8df63200a` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/cabin/-/cabin-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/cabin/0.4.2/metadata.json` | web | json | 1,374 | `90ae89676fe0fa0701e18412f30f45cabfe4f3044f47c13a711693a62b3c3890` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/cabin/-/cabin-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/crimson-text

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/crimson-text/0.4.0/600SemiBold_Italic/CrimsonText_600SemiBold_Italic.ttf` | web | font | 111,332 | `64ea5935b594bb9e52ebfe8d8bbfed0797a922ce3155606835077dbda7947f4b` | MIT AND OFL-1.1 | 0.4.0 | https://registry.npmjs.org/@expo-google-fonts/crimson-text/-/crimson-text-0.4.0.tgz#package/600SemiBold_Italic/CrimsonText_600SemiBold_Italic.ttf |
| `npm/@expo-google-fonts/crimson-text/0.4.0/index.js` | web | js | 801 | `9db30c1a3b53f120736575416bb242a95cf1533980bd8ce1ff962842a47dac25` | MIT AND OFL-1.1 | 0.4.0 | https://registry.npmjs.org/@expo-google-fonts/crimson-text/-/crimson-text-0.4.0.tgz#package/index.js |
| `npm/@expo-google-fonts/crimson-text/0.4.0/metadata.json` | web | json | 994 | `577e9665002461d8d84f06c457a73e75eff77d7c158cb401bfc91398c2015adf` | MIT AND OFL-1.1 | 0.4.0 | https://registry.npmjs.org/@expo-google-fonts/crimson-text/-/crimson-text-0.4.0.tgz#package/metadata.json |

### npm-@expo-google-fonts/dancing-script

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/dancing-script/0.4.2/600SemiBold/DancingScript_600SemiBold.ttf` | web | font | 81,460 | `c82ea04d971050fb11a74c60037d74c92040a3e5e0f49f67f22d53f1a6fd7484` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/dancing-script/-/dancing-script-0.4.2.tgz#package/600SemiBold/DancingScript_600SemiBold.ttf |
| `npm/@expo-google-fonts/dancing-script/0.4.2/index.js` | web | js | 577 | `252fff044aa4814c2db845980695a652c8c1dab3a358d35803237a631a83d918` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/dancing-script/-/dancing-script-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/dancing-script/0.4.2/metadata.json` | web | json | 852 | `67e06e1bded2d5a7ada230fc318e041ceb21b371e904b39f783f100f8dc10365` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/dancing-script/-/dancing-script-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/dm-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/dm-sans/0.4.2/800ExtraBold_Italic/DMSans_800ExtraBold_Italic.ttf` | web | font | 61,272 | `c8042ff9bcacaa9f73f69558969b1302a091b3a9028597dd4f83cf62bbde800c` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/dm-sans/-/dm-sans-0.4.2.tgz#package/800ExtraBold_Italic/DMSans_800ExtraBold_Italic.ttf |
| `npm/@expo-google-fonts/dm-sans/0.4.2/index.js` | web | js | 1,809 | `110784d861645cc340a7abdb61228781350eaf0b34dfb5dca936f2921a90aebd` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/dm-sans/-/dm-sans-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/dm-sans/0.4.2/metadata.json` | web | json | 2,809 | `a619e4071de6a213cb9b3b30966754c2c123e2b7ef7782f2041d7cd8b4b82e90` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/dm-sans/-/dm-sans-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/fira-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/fira-sans/0.4.1/100Thin_Italic/FiraSans_100Thin_Italic.ttf` | web | font | 441,292 | `7b7bb007c1ef9f2a92207aea40c936b11560ddcf22964e06e8869f0bcce7bf71` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/fira-sans/-/fira-sans-0.4.1.tgz#package/100Thin_Italic/FiraSans_100Thin_Italic.ttf |
| `npm/@expo-google-fonts/fira-sans/0.4.1/500Medium/FiraSans_500Medium.ttf` | web | font | 441,384 | `7c2d4961dd4a2dbe3ec9c6a2fc60d7ee21f44dfa7c5c71256b28d15e8af89535` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/fira-sans/-/fira-sans-0.4.1.tgz#package/500Medium/FiraSans_500Medium.ttf |
| `npm/@expo-google-fonts/fira-sans/0.4.1/index.js` | web | js | 1,881 | `ba85c05de45edb92b81790c774753c641d1c82bbbdb8650d86458e0935913044` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/fira-sans/-/fira-sans-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/fira-sans/0.4.1/metadata.json` | web | json | 2,366 | `e1e5f9aa4371e3bc992cd613a6bb138a19c73940dad9a267b0153919cff907e6` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/fira-sans/-/fira-sans-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/ibm-plex-mono

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/ibm-plex-mono/0.4.2/100Thin/IBMPlexMono_100Thin.ttf` | web | font | 135,856 | `e2c3dc4de727135e554ad4dba20c391332805e4148466d9c9843b2b5e5f39d5c` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/ibm-plex-mono/-/ibm-plex-mono-0.4.2.tgz#package/100Thin/IBMPlexMono_100Thin.ttf |
| `npm/@expo-google-fonts/ibm-plex-mono/0.4.2/index.js` | web | js | 1,587 | `1e9e6030a2581e136909a60c4cfbe4fbaa92e89e27a03bade98e407794ba33e0` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/ibm-plex-mono/-/ibm-plex-mono-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/ibm-plex-mono/0.4.2/metadata.json` | web | json | 2,039 | `fc3fcb4f3c9f08111ad34a60250805f3d6a4b3f4d1bbb95178fc42d4cf345714` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/ibm-plex-mono/-/ibm-plex-mono-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/ibm-plex-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/ibm-plex-sans/0.4.1/100Thin_Italic/IBMPlexSans_100Thin_Italic.ttf` | web | font | 234,196 | `c0466d64e6e13b4849c42f4ce1d433e3e717c58dcd1681d33ab8d4b2bca5992f` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/ibm-plex-sans/-/ibm-plex-sans-0.4.1.tgz#package/100Thin_Italic/IBMPlexSans_100Thin_Italic.ttf |
| `npm/@expo-google-fonts/ibm-plex-sans/0.4.1/index.js` | web | js | 1,587 | `84ed79d8859e9ff3ab9422f3a712a81803a9233d53200d341a4177c10b1a964a` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/ibm-plex-sans/-/ibm-plex-sans-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/ibm-plex-sans/0.4.1/metadata.json` | web | json | 2,509 | `d0a4b089f930c2d467c9ebfb835ee85db06837d9a9e0a791f2e6e9363dde070b` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/ibm-plex-sans/-/ibm-plex-sans-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/inconsolata

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/inconsolata/0.4.2/600SemiBold/Inconsolata_600SemiBold.ttf` | web | font | 102,264 | `cca693f0fe1b0a1f5229d12b864e5cefa7bd707eeb50785fb8c75cbeed91e9a5` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/inconsolata/-/inconsolata-0.4.2.tgz#package/600SemiBold/Inconsolata_600SemiBold.ttf |
| `npm/@expo-google-fonts/inconsolata/0.4.2/index.js` | web | js | 924 | `66c5960457ea81130321f867a6932879d38106a5e42f272f7fdadc84a31c0627` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/inconsolata/-/inconsolata-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/inconsolata/0.4.2/metadata.json` | web | json | 1,451 | `ed02677b452d63b71c690dbe02a39900e6bdecc62fb9a9a5bc1468405cdd4084` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/inconsolata/-/inconsolata-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/inter

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/inter/0.4.3/600SemiBold/Inter_600SemiBold.ttf` | web | font | 343,632 | `f30e9d2574c3bec5144347ff965f9841c8f06857f0b7383000f8c9489a161841` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/inter/-/inter-0.4.3.tgz#package/600SemiBold/Inter_600SemiBold.ttf |
| `npm/@expo-google-fonts/inter/0.4.3/800ExtraBold_Italic/Inter_800ExtraBold_Italic.ttf` | web | font | 348,700 | `952cccc4badf3d0ea5aed7e1b2434238692c196b91f94510ef8a2271a2547f13` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/inter/-/inter-0.4.3.tgz#package/800ExtraBold_Italic/Inter_800ExtraBold_Italic.ttf |
| `npm/@expo-google-fonts/inter/0.4.3/index.js` | web | js | 1,773 | `517ab2ba21a0746e9253e3c9df31e4928dcc62dec7698026d1272bae40bf181b` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/inter/-/inter-0.4.3.tgz#package/index.js |
| `npm/@expo-google-fonts/inter/0.4.3/metadata.json` | web | json | 2,805 | `899e79e50967895feac27a4e01e5b1bfbbbedd77aeb7933021f15c30565f8c8e` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/inter/-/inter-0.4.3.tgz#package/metadata.json |
| `npm/@expo-google-fonts/inter/0.4.3/useFonts.js` | web | js | 748 | `7fd639d2e7ba906d6fb44565422affa7c8ed85de0332cf257ce08f535c5439a1` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/inter/-/inter-0.4.3.tgz#package/useFonts.js |

### npm-@expo-google-fonts/jetbrains-mono

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/jetbrains-mono/0.4.1/600SemiBold/JetBrainsMono_600SemiBold.ttf` | web | font | 114,900 | `55987f26bab41b3fc9f13ce5ca9db9d99a75e3be4bba0f7341d3c026ff6e4706` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/jetbrains-mono/-/jetbrains-mono-0.4.1.tgz#package/600SemiBold/JetBrainsMono_600SemiBold.ttf |
| `npm/@expo-google-fonts/jetbrains-mono/0.4.1/index.js` | web | js | 1,864 | `547ed4da85481749b816486e50d66d29dd64b8d266661f9e4aaca0365a09ead8` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/jetbrains-mono/-/jetbrains-mono-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/jetbrains-mono/0.4.1/metadata.json` | web | json | 2,573 | `7293838884f2a6ab0f2934566d2fc9314639ce9ee7abfaf325a9af996faf7eac` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/jetbrains-mono/-/jetbrains-mono-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/josefin-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/josefin-sans/0.4.2/700Bold/JosefinSans_700Bold.ttf` | web | font | 59,756 | `da0bfc0a721eeed9caddc619953fa1177d216c548ab9660ebc5a7b1e7bad0c21` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/josefin-sans/-/josefin-sans-0.4.2.tgz#package/700Bold/JosefinSans_700Bold.ttf |
| `npm/@expo-google-fonts/josefin-sans/0.4.2/index.js` | web | js | 1,587 | `b612059c4c8830215eb8bab9edd5357850bc9c68cdcef3d05d56bc227266c5e9` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/josefin-sans/-/josefin-sans-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/josefin-sans/0.4.2/metadata.json` | web | json | 2,194 | `ca4b356809ff72cf7c55d94e645ee92d1d662996e4d3e134cb3d053094433d51` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/josefin-sans/-/josefin-sans-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/karla

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/karla/0.4.2/300Light_Italic/Karla_300Light_Italic.ttf` | web | font | 45,424 | `fc09904da46e260ff2ca57c953aee979ea838b5a64418036f1eb268051f364d8` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/karla/-/karla-0.4.2.tgz#package/300Light_Italic/Karla_300Light_Italic.ttf |
| `npm/@expo-google-fonts/karla/0.4.2/index.js` | web | js | 1,449 | `5fa306a7fd059b631ae6f8236af2d316a0e62c18abdfd558aca6f72994d628ce` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/karla/-/karla-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/karla/0.4.2/metadata.json` | web | json | 1,940 | `0991863481b1bfadba20fe8c81a75df69fd6ca096afa0e895c48c56bfa8f4371` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/karla/-/karla-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/lato

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/lato/0.4.1/400Regular/Lato_400Regular.ttf` | web | font | 75,152 | `e82542aed8293f49fc83c4aaea566b1f6b4fc7a9ab5da11e6fb9bc0973b5324b` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/lato/-/lato-0.4.1.tgz#package/400Regular/Lato_400Regular.ttf |
| `npm/@expo-google-fonts/lato/0.4.1/700Bold/Lato_700Bold.ttf` | web | font | 73,332 | `d7f0b7f2570f2f28b504da1181b4d71b1420b10be2c4fd690927f1c8ee3b19c3` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/lato/-/lato-0.4.1.tgz#package/700Bold/Lato_700Bold.ttf |
| `npm/@expo-google-fonts/lato/0.4.1/index.js` | web | js | 1,015 | `8866080be46a8f68d811e90ac60ce41ac8ffb9f3e8088cb90b540b3943fac3e6` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/lato/-/lato-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/lato/0.4.1/metadata.json` | web | json | 1,286 | `bf6f04f960fb755e40226a4d56f24dd335dc7a4c87657b4719bc269d840e42b9` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/lato/-/lato-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/libre-baskerville

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/libre-baskerville/0.4.3/600SemiBold_Italic/LibreBaskerville_600SemiBold_Italic.ttf` | web | font | 121,776 | `022121e397b74311d23cd642d28b0892a5fe7bfd0c353dde25456ba475dc5574` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/libre-baskerville/-/libre-baskerville-0.4.3.tgz#package/600SemiBold_Italic/LibreBaskerville_600SemiBold_Italic.ttf |
| `npm/@expo-google-fonts/libre-baskerville/0.4.3/index.js` | web | js | 1,076 | `0081d2afcf8b89c36ea9e93932b4a56e747061363bc1af268b057fc744739c8b` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/libre-baskerville/-/libre-baskerville-0.4.3.tgz#package/index.js |
| `npm/@expo-google-fonts/libre-baskerville/0.4.3/metadata.json` | web | json | 1,452 | `67963dea963211a5d6e41447aa82f8ec85538ee2ac9e43b94b32586add3c012a` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/libre-baskerville/-/libre-baskerville-0.4.3.tgz#package/metadata.json |

### npm-@expo-google-fonts/lora

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/lora/0.4.2/700Bold/Lora_700Bold.ttf` | web | font | 133,828 | `7d74015e950c2fb66519c7295b8155621d22200ae2ca2a4c6b43ce3c490cac87` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/lora/-/lora-0.4.2.tgz#package/700Bold/Lora_700Bold.ttf |
| `npm/@expo-google-fonts/lora/0.4.2/index.js` | web | js | 884 | `1a97cc5929c28fe6f7112e528fab4bbce67ccf0acdd0ad1f7977e5dfcb199154` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/lora/-/lora-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/lora/0.4.2/metadata.json` | web | json | 1,235 | `1a24030048dd3ae2f40afe6ae69321591ab614f2bda9a42a17db71cda1beecd5` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/lora/-/lora-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/merriweather

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/merriweather/0.4.2/400Regular/Merriweather_400Regular.ttf` | web | font | 1,064,500 | `f1541057f1765ffa5ee7eb873f01bec1dd2238c85a8b1602c462fd8eda92b6df` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/merriweather/-/merriweather-0.4.2.tgz#package/400Regular/Merriweather_400Regular.ttf |
| `npm/@expo-google-fonts/merriweather/0.4.2/700Bold_Italic/Merriweather_700Bold_Italic.ttf` | web | font | 1,069,360 | `7edc04d596294242b71a01369f7e57da772247a30bbd77f27db215c4da93f231` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/merriweather/-/merriweather-0.4.2.tgz#package/700Bold_Italic/Merriweather_700Bold_Italic.ttf |
| `npm/@expo-google-fonts/merriweather/0.4.2/index.js` | web | js | 1,615 | `9da70edc6be0b9f4c6978d368af780617b6b7f1387b12b6c640ddf905e655d54` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/merriweather/-/merriweather-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/merriweather/0.4.2/metadata.json` | web | json | 2,749 | `f66dcd93f9d54c0c34a280fd91e36fabd9ef6790eb661e171e0c9460405924cb` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/merriweather/-/merriweather-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/montserrat

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/montserrat/0.4.2/300Light_Italic/Montserrat_300Light_Italic.ttf` | web | font | 337,208 | `02c8b14a1dc4f0b5920364ea7ccd966476e7450f22fc54e05e370fdfe6609141` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/montserrat/-/montserrat-0.4.2.tgz#package/300Light_Italic/Montserrat_300Light_Italic.ttf |
| `npm/@expo-google-fonts/montserrat/0.4.2/400Regular_Italic/Montserrat_400Regular_Italic.ttf` | web | font | 337,132 | `7e87c0f96b39fbb919b30aef8991323d0b257649f391e6456bcf03c231448f49` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/montserrat/-/montserrat-0.4.2.tgz#package/400Regular_Italic/Montserrat_400Regular_Italic.ttf |
| `npm/@expo-google-fonts/montserrat/0.4.2/index.js` | web | js | 1,953 | `2aed71844020906159173295520a34b02188be7b23e5d66466ebb13839295394` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/montserrat/-/montserrat-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/montserrat/0.4.2/metadata.json` | web | json | 2,674 | `771c308cbbe55ce305dbd568530520a7c73db3ca400c5fc0edada5e18df6db8e` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/montserrat/-/montserrat-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/mulish

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/mulish/0.4.2/800ExtraBold/Mulish_800ExtraBold.ttf` | web | font | 106,532 | `4c880a6efe6a4040418f1207f795d330c0a1f06753c21f43a293e42456746426` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/mulish/-/mulish-0.4.2.tgz#package/800ExtraBold/Mulish_800ExtraBold.ttf |
| `npm/@expo-google-fonts/mulish/0.4.2/index.js` | web | js | 1,646 | `0d1ce7776e2ecc2bc623ad37ff447486f33ffc790a04eb4ae51f93007a0aac55` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/mulish/-/mulish-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/mulish/0.4.2/metadata.json` | web | json | 2,260 | `5226dbae8a068f177a288441bd21af4e3a8731e7e141b3232b5a4d66258e363d` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/mulish/-/mulish-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/noto-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/noto-sans/0.4.2/600SemiBold_Italic/NotoSans_600SemiBold_Italic.ttf` | web | font | 644,544 | `2278c2c315883b452a3ae4387f57638490c9d7645e334c961129af4e744a4150` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-sans/-/noto-sans-0.4.2.tgz#package/600SemiBold_Italic/NotoSans_600SemiBold_Italic.ttf |
| `npm/@expo-google-fonts/noto-sans/0.4.2/800ExtraBold/NotoSans_800ExtraBold.ttf` | web | font | 631,288 | `d0ba2f6bcc66ff9cadf6c0c8022484ba591db8a170691437485fb95b25dc18b8` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-sans/-/noto-sans-0.4.2.tgz#package/800ExtraBold/NotoSans_800ExtraBold.ttf |
| `npm/@expo-google-fonts/noto-sans/0.4.2/index.js` | web | js | 1,881 | `4ac71e8a04d996123f955c7563d6298a258515dfe136d8d6daa5f19243623b81` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-sans/-/noto-sans-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/noto-sans/0.4.2/metadata.json` | web | json | 3,011 | `2472a8f163319f65292a39caa8a671e1bbe388edbfc047b6bab13ee101fbc6c9` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-sans/-/noto-sans-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/noto-serif

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/noto-serif/0.4.2/300Light/NotoSerif_300Light.ttf` | web | font | 506,024 | `79fdbf59bce35b0d74b5a684fd4efad9b6e5488d1872f5f2c7a1ed240f1d214b` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-serif/-/noto-serif-0.4.2.tgz#package/300Light/NotoSerif_300Light.ttf |
| `npm/@expo-google-fonts/noto-serif/0.4.2/index.js` | web | js | 1,917 | `c8db187dc18b956a76c544e499a96cc11ef96269b5a3f92d985371c949c1d43f` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-serif/-/noto-serif-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/noto-serif/0.4.2/metadata.json` | web | json | 3,048 | `0cfaf46cb9f04ea4a7e628f9078ce088f48d2fd9d3f859696cedf79b04e9eb55` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/noto-serif/-/noto-serif-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/nunito

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/nunito/0.4.2/400Regular_Italic/Nunito_400Regular_Italic.ttf` | web | font | 135,528 | `8df076e52665fc1b0c603bb50ef33308357b0d79e076aea17af85c4a6b80d8d9` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/nunito/-/nunito-0.4.2.tgz#package/400Regular_Italic/Nunito_400Regular_Italic.ttf |
| `npm/@expo-google-fonts/nunito/0.4.2/900Black_Italic/Nunito_900Black_Italic.ttf` | web | font | 135,332 | `09c3a07b01e8224410f1d6524cc9a3121962a0d53d65da65d9845e7ff32e9b5a` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/nunito/-/nunito-0.4.2.tgz#package/900Black_Italic/Nunito_900Black_Italic.ttf |
| `npm/@expo-google-fonts/nunito/0.4.2/index.js` | web | js | 1,646 | `383b712dd90bf1f1dc7950ad650285af37fa9395d43863db4f76bf4bd49f48e7` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/nunito/-/nunito-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/nunito/0.4.2/metadata.json` | web | json | 2,260 | `4303befd03315d750f7f0768e2dbcad7506292f6aeb32e509e0623f5bce15489` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/nunito/-/nunito-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/open-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/open-sans/0.4.2/800ExtraBold/OpenSans_800ExtraBold.ttf` | web | font | 131,244 | `1c5a37e45cdeb42a94314e7beb51d8027edca0bc7e2b42f218e34475df974aa3` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/open-sans/-/open-sans-0.4.2.tgz#package/800ExtraBold/OpenSans_800ExtraBold.ttf |
| `npm/@expo-google-fonts/open-sans/0.4.2/800ExtraBold_Italic/OpenSans_800ExtraBold_Italic.ttf` | web | font | 136,928 | `5beb62f58f3498e15301f0dc9258b551bf7c7f1011c63e8b927c1dd97b2669d4` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/open-sans/-/open-sans-0.4.2.tgz#package/800ExtraBold_Italic/OpenSans_800ExtraBold_Italic.ttf |
| `npm/@expo-google-fonts/open-sans/0.4.2/index.js` | web | js | 1,326 | `aab80ea740ca476e5e8d711695c553efde7939b0817339d76eb1373995d47766` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/open-sans/-/open-sans-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/open-sans/0.4.2/metadata.json` | web | json | 2,179 | `e7b6ff1d65a153a7d4cd21b9545b013d5ae4c43c6ce9398c732fa7393e00179a` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/open-sans/-/open-sans-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/oswald

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/oswald/0.4.2/600SemiBold/Oswald_600SemiBold.ttf` | web | font | 87,604 | `901c0d593fcb06080fd49d01262391254e472efd4e1d21734557e9ef869922d6` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/oswald/-/oswald-0.4.2.tgz#package/600SemiBold/Oswald_600SemiBold.ttf |
| `npm/@expo-google-fonts/oswald/0.4.2/index.js` | web | js | 684 | `dd7f34867f95304652230a6a02dd939bbb5e190fba51fc159f9d66513513863a` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/oswald/-/oswald-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/oswald/0.4.2/metadata.json` | web | json | 998 | `859b69c2b693825254964416279bdf7c4696912c4038341532f64bb5bbe62904` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/oswald/-/oswald-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/pacifico

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/pacifico/0.4.1/400Regular/Pacifico_400Regular.ttf` | web | font | 315,408 | `4dac9db3fa9ca072f7861fd916bf04bdceac6069d0f3a886f5e523d922e918f1` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/pacifico/-/pacifico-0.4.1.tgz#package/400Regular/Pacifico_400Regular.ttf |

### npm-@expo-google-fonts/playfair-display

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/playfair-display/0.4.2/800ExtraBold/PlayfairDisplay_800ExtraBold.ttf` | web | font | 193,688 | `eba64eefaeabbb7f65986c59eae2d6c0ba28fdb4e8ab6e578390af0bf1fcbbbf` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/playfair-display/-/playfair-display-0.4.2.tgz#package/800ExtraBold/PlayfairDisplay_800ExtraBold.ttf |
| `npm/@expo-google-fonts/playfair-display/0.4.2/800ExtraBold_Italic/PlayfairDisplay_800ExtraBold_Italic.ttf` | web | font | 178,460 | `65f753e06921f90290f2e12218cb3771a5ad09f7bfd86e976f0cb57889bca45f` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/playfair-display/-/playfair-display-0.4.2.tgz#package/800ExtraBold_Italic/PlayfairDisplay_800ExtraBold_Italic.ttf |
| `npm/@expo-google-fonts/playfair-display/0.4.2/index.js` | web | js | 1,494 | `19db300a82bb4923a3c78841c0c22803dde4deb59563a7a6dddebc4d0a2c183c` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/playfair-display/-/playfair-display-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/playfair-display/0.4.2/metadata.json` | web | json | 2,057 | `279be0469694d965a0f3fb5f361beb27c541c0e581b20c54e6a54e84eeae2c0b` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/playfair-display/-/playfair-display-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/poppins

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/poppins/0.4.1/300Light/Poppins_300Light.ttf` | web | font | 159,892 | `647f014d36822ef7e0413ffbb65598ae0cb57fb798e635c63912c93d94eb356a` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/poppins/-/poppins-0.4.1.tgz#package/300Light/Poppins_300Light.ttf |
| `npm/@expo-google-fonts/poppins/0.4.1/400Regular/Poppins_400Regular.ttf` | web | font | 158,240 | `707fdc5c8bab57a90061c6a8ed7b70d5ffb82fc810e994e79f90bace890c255a` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/poppins/-/poppins-0.4.1.tgz#package/400Regular/Poppins_400Regular.ttf |
| `npm/@expo-google-fonts/poppins/0.4.1/index.js` | web | js | 1,845 | `03d914cf116666afb2903a7fdfcf31ebec1f4b6d429a0cc2537bd91e02689171` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/poppins/-/poppins-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/poppins/0.4.1/metadata.json` | web | json | 2,248 | `f36ee851190d02ee27175bc6b620799849b0fb61e3fc080f1fdf2a57a338bc72` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/poppins/-/poppins-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/pt-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/pt-sans/0.4.1/700Bold_Italic/PTSans_700Bold_Italic.ttf` | web | font | 210,224 | `18c002cfa215bac056c4de4399bc9bae6bd009ae1b240738c45ffa39e3dbeb71` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/pt-sans/-/pt-sans-0.4.1.tgz#package/700Bold_Italic/PTSans_700Bold_Italic.ttf |
| `npm/@expo-google-fonts/pt-sans/0.4.1/index.js` | web | js | 554 | `cc5161f120b84b0c9ddf7b1cce387a48d3092dab4a8423b96f0f902d596aa0c7` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/pt-sans/-/pt-sans-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/pt-sans/0.4.1/metadata.json` | web | json | 721 | `e663c16f91d7b31dbe2f006a895eb9d387cc033ecba89fbe0cd31100d6233f4f` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/pt-sans/-/pt-sans-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/quicksand

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/quicksand/0.4.1/600SemiBold/Quicksand_600SemiBold.ttf` | web | font | 78,816 | `11fc358c00af45748b2fdb8f5e23030a46affa77542d2a371145b140f3e9db43` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/quicksand/-/quicksand-0.4.1.tgz#package/600SemiBold/Quicksand_600SemiBold.ttf |
| `npm/@expo-google-fonts/quicksand/0.4.1/index.js` | web | js | 625 | `0de3b2a071fea58cbfccfcd0ec91b22d1a15cb18fb47aba001c65300179af816` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/quicksand/-/quicksand-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/quicksand/0.4.1/metadata.json` | web | json | 907 | `ccceb7abf0338672add7cd0cf7c4cc818da0fd6f51ee72c42c4f9daa90df45f2` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/quicksand/-/quicksand-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/raleway

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/raleway/0.4.2/200ExtraLight_Italic/Raleway_200ExtraLight_Italic.ttf` | web | font | 162,200 | `76062ddd9e4ffe691ca3970e0e25dca08d39d477106d5f953310722235d9ae21` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/raleway/-/raleway-0.4.2.tgz#package/200ExtraLight_Italic/Raleway_200ExtraLight_Italic.ttf |
| `npm/@expo-google-fonts/raleway/0.4.2/800ExtraBold_Italic/Raleway_800ExtraBold_Italic.ttf` | web | font | 162,500 | `bf20918c9d69bd6142164769e5223d29e67dee820f718bed3e34cdd4e2122f30` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/raleway/-/raleway-0.4.2.tgz#package/800ExtraBold_Italic/Raleway_800ExtraBold_Italic.ttf |
| `npm/@expo-google-fonts/raleway/0.4.2/index.js` | web | js | 1,845 | `6a08131bc298aad4ac28874d9677f4ed4416b9781fe7fc87cfaea84115cb9150` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/raleway/-/raleway-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/raleway/0.4.2/metadata.json` | web | json | 2,538 | `359ca7299a4777278d573d8ee0c4e82e8699eee0988fa8cf77019f1c92f6e7d6` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/raleway/-/raleway-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/roboto

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/roboto/0.4.3/100Thin/Roboto_100Thin.ttf` | web | font | 158,840 | `97610d693caecc007e532da2ba4703b693667819badc2e88a724236402094c65` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/roboto/-/roboto-0.4.3.tgz#package/100Thin/Roboto_100Thin.ttf |
| `npm/@expo-google-fonts/roboto/0.4.3/300Light/Roboto_300Light.ttf` | web | font | 159,200 | `cce4405e885544376ce20621001274e2ac9080a171ad4d2e097bf04d790157ea` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/roboto/-/roboto-0.4.3.tgz#package/300Light/Roboto_300Light.ttf |
| `npm/@expo-google-fonts/roboto/0.4.3/index.js` | web | js | 1,809 | `645615ed1aff16e71f2bb4f0c27c56327556f66d473bc181764db8088d9175ca` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/roboto/-/roboto-0.4.3.tgz#package/index.js |
| `npm/@expo-google-fonts/roboto/0.4.3/metadata.json` | web | json | 2,903 | `744f9878f02afeaa23c33fb37d1a2da5dd6683e6711b93ad534bb55e52919006` | MIT AND OFL-1.1 | 0.4.3 | https://registry.npmjs.org/@expo-google-fonts/roboto/-/roboto-0.4.3.tgz#package/metadata.json |

### npm-@expo-google-fonts/roboto-mono

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/roboto-mono/0.4.2/500Medium/RobotoMono_500Medium.ttf` | web | font | 87,476 | `2bee0e92e0676d233ef433273a624e0a19f8665bbb7d12365c3e50a3a749e203` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/roboto-mono/-/roboto-mono-0.4.2.tgz#package/500Medium/RobotoMono_500Medium.ttf |
| `npm/@expo-google-fonts/roboto-mono/0.4.2/700Bold_Italic/RobotoMono_700Bold_Italic.ttf` | web | font | 95,100 | `5bc2918abfd7399aff52e0a7ee22c97d544601f7ae8ff3b49ad176497acff1ed` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/roboto-mono/-/roboto-mono-0.4.2.tgz#package/700Bold_Italic/RobotoMono_700Bold_Italic.ttf |
| `npm/@expo-google-fonts/roboto-mono/0.4.2/index.js` | web | js | 1,559 | `50603213bac00d855ee201c924b0871759b942c8b1a9001fd1bac1a0b1afa8e1` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/roboto-mono/-/roboto-mono-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/roboto-mono/0.4.2/metadata.json` | web | json | 2,191 | `ed0e1d629c1ddfe2d48ae86b6c3b51fb1b0582dc3625aac6c4ffc77e07af18c5` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/roboto-mono/-/roboto-mono-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/rubik

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/rubik/0.4.2/700Bold/Rubik_700Bold.ttf` | web | font | 208,316 | `2fb105e3a66c3540e2308321e7c5bd786ce98a232930cd31c62e20d47747ad20` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/rubik/-/rubik-0.4.2.tgz#package/700Bold/Rubik_700Bold.ttf |
| `npm/@expo-google-fonts/rubik/0.4.2/index.js` | web | js | 1,419 | `6969d9acd60f8cba723932d9701a1e5aa6e6518b75c9f2ca813b27b0d983d82a` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/rubik/-/rubik-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/rubik/0.4.2/metadata.json` | web | json | 1,988 | `afc7dd7a6e96103a48dcc748b14d6508a75a0462de6a94ee632b8a7c391f82d0` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/rubik/-/rubik-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/source-code-pro

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/source-code-pro/0.4.2/500Medium/SourceCodePro_500Medium.ttf` | web | font | 133,384 | `8cc8e75930153db545db04bc5bfec6181f6d15329181358aa993ddabf077c23a` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/source-code-pro/-/source-code-pro-0.4.2.tgz#package/500Medium/SourceCodePro_500Medium.ttf |
| `npm/@expo-google-fonts/source-code-pro/0.4.2/index.js` | web | js | 1,870 | `07982ed33313b495f3192f5013180a9e9649e1f3846529ee5e18f0a8c8ae019c` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/source-code-pro/-/source-code-pro-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/source-code-pro/0.4.2/metadata.json` | web | json | 2,613 | `8aa419b6f81d6469c1330918c79d4fa63ac7e61c5b0e798394a86decbbd48ecd` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/source-code-pro/-/source-code-pro-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/source-sans-pro

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/source-sans-pro/0.2.3/SourceSansPro_400Regular_Italic.ttf` | web | font | 109,456 | `7987a699ff7c1bfa3f4fceac4baa9f7db3be559bf5cecd42b39f6251ed39d8fd` | MIT | 0.2.3 | https://registry.npmjs.org/@expo-google-fonts/source-sans-pro/-/source-sans-pro-0.2.3.tgz#package/SourceSansPro_400Regular_Italic.ttf |
| `npm/@expo-google-fonts/source-sans-pro/0.2.3/SourceSansPro_700Bold.ttf` | web | font | 247,412 | `66f0aa8e9800d58bb49d5324da9f5a3573d393a14b408f149756273f05718efe` | MIT | 0.2.3 | https://registry.npmjs.org/@expo-google-fonts/source-sans-pro/-/source-sans-pro-0.2.3.tgz#package/SourceSansPro_700Bold.ttf |
| `npm/@expo-google-fonts/source-sans-pro/0.2.3/index.js` | web | js | 1,276 | `bcea036d7cab3c30e7c8565697b967f9b1aea33a93617f4d4e96f535b89297a5` | MIT | 0.2.3 | https://registry.npmjs.org/@expo-google-fonts/source-sans-pro/-/source-sans-pro-0.2.3.tgz#package/index.js |
| `npm/@expo-google-fonts/source-sans-pro/0.2.3/metadata.json` | web | json | 1,764 | `c809c6a457aeac1ffa34ae7dc93558f74767fa6727768c642f24bc6b6aa8dc96` | MIT | 0.2.3 | https://registry.npmjs.org/@expo-google-fonts/source-sans-pro/-/source-sans-pro-0.2.3.tgz#package/metadata.json |
| `npm/@expo-google-fonts/source-sans-pro/0.2.3/useFonts.js` | web | js | 745 | `728dc20dac71412f55ac7047838cf486779c7e856f1b2358a318a85abe025d5e` | MIT | 0.2.3 | https://registry.npmjs.org/@expo-google-fonts/source-sans-pro/-/source-sans-pro-0.2.3.tgz#package/useFonts.js |

### npm-@expo-google-fonts/space-grotesk

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/space-grotesk/0.4.1/300Light/SpaceGrotesk_300Light.ttf` | web | font | 86,612 | `4ea1b1687f9c1994228e842ef35941c72f125e97da80dacdcbecd9184d0ae185` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/space-grotesk/-/space-grotesk-0.4.1.tgz#package/300Light/SpaceGrotesk_300Light.ttf |
| `npm/@expo-google-fonts/space-grotesk/0.4.1/index.js` | web | js | 655 | `0144d1b3f4c941b5c3e931cc862fc1ca189933a6879e306d05102e7756c27bc8` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/space-grotesk/-/space-grotesk-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/space-grotesk/0.4.1/metadata.json` | web | json | 959 | `c090b39d362fcfbb1316a1a0ff59764b616be744ce0b1c02fd83340a9e085d62` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/space-grotesk/-/space-grotesk-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/ubuntu

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/ubuntu/0.4.1/400Regular_Italic/Ubuntu_400Regular_Italic.ttf` | web | font | 326,932 | `fac23c3966f8714a75646cca73d643da6bd86e9cd8d00f020d3c2349685af08b` | MIT AND UFL-1.0 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/ubuntu/-/ubuntu-0.4.1.tgz#package/400Regular_Italic/Ubuntu_400Regular_Italic.ttf |
| `npm/@expo-google-fonts/ubuntu/0.4.1/index.js` | web | js | 898 | `de90abf2d159a333b78e4bec47dd888aa0a9357d81a1ddd84bfce2f908e76769` | MIT AND UFL-1.0 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/ubuntu/-/ubuntu-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/ubuntu/0.4.1/metadata.json` | web | json | 1,142 | `a8c19348d3b3cb136adc16c637e4a0cc15179d3d6fb7ecccf5b0d0fed20e5750` | MIT AND UFL-1.0 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/ubuntu/-/ubuntu-0.4.1.tgz#package/metadata.json |

### npm-@expo-google-fonts/work-sans

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/work-sans/0.4.2/900Black/WorkSans_900Black.ttf` | web | font | 192,176 | `4da71adfd340f6d36758166fa4f0f4935e36f76b82fba252d8495a97df60de9f` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/work-sans/-/work-sans-0.4.2.tgz#package/900Black/WorkSans_900Black.ttf |
| `npm/@expo-google-fonts/work-sans/0.4.2/index.js` | web | js | 1,881 | `30ba54e37ffffc63fdb60a0cc7da234233e170a6ba8263d860383e3216ab081e` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/work-sans/-/work-sans-0.4.2.tgz#package/index.js |
| `npm/@expo-google-fonts/work-sans/0.4.2/metadata.json` | web | json | 2,588 | `a470c5ff6ac18e5b4a2fa27b8f11520d1ef786966a0bfd29d8034eb7d99b952c` | MIT AND OFL-1.1 | 0.4.2 | https://registry.npmjs.org/@expo-google-fonts/work-sans/-/work-sans-0.4.2.tgz#package/metadata.json |

### npm-@expo-google-fonts/zilla-slab

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@expo-google-fonts/zilla-slab/0.4.1/700Bold_Italic/ZillaSlab_700Bold_Italic.ttf` | web | font | 255,272 | `c6b6bca747b4cd8679832bb9c3a05e47c7e73896d991ea0844566e466f85a442` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/zilla-slab/-/zilla-slab-0.4.1.tgz#package/700Bold_Italic/ZillaSlab_700Bold_Italic.ttf |
| `npm/@expo-google-fonts/zilla-slab/0.4.1/index.js` | web | js | 1,145 | `89e54abd7d7906af07a364d31583ef450b7bd5b25f9612443f91580d17eec496` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/zilla-slab/-/zilla-slab-0.4.1.tgz#package/index.js |
| `npm/@expo-google-fonts/zilla-slab/0.4.1/metadata.json` | web | json | 1,433 | `1f2f070680315e29aa1e93ba40a8a3179349d9ae2339e7c4c23e48931a84f8db` | MIT AND OFL-1.1 | 0.4.1 | https://registry.npmjs.org/@expo-google-fonts/zilla-slab/-/zilla-slab-0.4.1.tgz#package/metadata.json |

### npm-@fancyapps/ui

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@fancyapps/ui/6.1.15/dist/carousel/carousel.arrows.css` | web | css | 1,881 | `f0c01a7e700510c97afe4f8644344748a6ed0f1b835b76b1fd497c296763af76` | SEE LICENSE IN LICENSE.md | 6.1.15 | https://registry.npmjs.org/@fancyapps/ui/-/ui-6.1.15.tgz#package/dist/carousel/carousel.arrows.css |
| `npm/@fancyapps/ui/6.1.15/dist/carousel/carousel.autoplay.css` | web | css | 706 | `876a8b4364ea6ebb4138180657c725112a3ebb7f5fcc216a9ccf7f81d34f7604` | SEE LICENSE IN LICENSE.md | 6.1.15 | https://registry.npmjs.org/@fancyapps/ui/-/ui-6.1.15.tgz#package/dist/carousel/carousel.autoplay.css |
| `npm/@fancyapps/ui/6.1.15/dist/carousel/carousel.video.css` | web | css | 1,193 | `3205f804811dc6708023f89db524264e9c99aa40f5058d36db30f5399103197b` | SEE LICENSE IN LICENSE.md | 6.1.15 | https://registry.npmjs.org/@fancyapps/ui/-/ui-6.1.15.tgz#package/dist/carousel/carousel.video.css |
| `npm/@fancyapps/ui/6.1.15/dist/fancybox/fancybox.sidebar.umd.js` | web | js | 2,363 | `3c20ebd979cce4e7e2f80ffdaee93515506cf78200bf346adeaba3a8816306f8` | SEE LICENSE IN LICENSE.md | 6.1.15 | https://registry.npmjs.org/@fancyapps/ui/-/ui-6.1.15.tgz#package/dist/fancybox/fancybox.sidebar.umd.js |
| `npm/@fancyapps/ui/6.1.15/dist/utils/isEqual.umd.js` | web | js | 681 | `f5d9e073e0d9b58a78708a78cd160f14b6b20c83977d286447799103edbd5363` | SEE LICENSE IN LICENSE.md | 6.1.15 | https://registry.npmjs.org/@fancyapps/ui/-/ui-6.1.15.tgz#package/dist/utils/isEqual.umd.js |

### npm-@ffmpeg/core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@ffmpeg/core/0.12.10/dist/esm/ffmpeg-core.js` | web | js | 111,804 | `67a48f11645f85439f3fde4f2119042c16b374b910206b7a7a24f342e28dcae3` | GPL-2.0-or-later | 0.12.10 | https://registry.npmjs.org/@ffmpeg/core/-/core-0.12.10.tgz#package/dist/esm/ffmpeg-core.js |
| `npm/@ffmpeg/core/0.12.10/dist/umd/ffmpeg-core.js` | web | js | 112,059 | `b266ab5b952555881dd6310663986994a182acb2b7ff25cf10a25f7a37ac2b21` | GPL-2.0-or-later | 0.12.10 | https://registry.npmjs.org/@ffmpeg/core/-/core-0.12.10.tgz#package/dist/umd/ffmpeg-core.js |

### npm-@ffmpeg/core-mt

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@ffmpeg/core-mt/0.12.10/dist/esm/ffmpeg-core.worker.js` | web | js | 2,115 | `f77898d631dc010b45c29c23cb4379c611a7d7b131bf591d08a656bb729a4ca3` | GPL-2.0-or-later | 0.12.10 | https://registry.npmjs.org/@ffmpeg/core-mt/-/core-mt-0.12.10.tgz#package/dist/esm/ffmpeg-core.worker.js |
| `npm/@ffmpeg/core-mt/0.12.10/dist/umd/ffmpeg-core.worker.js` | web | js | 2,213 | `97322a227c5f3d5ccfd0d0825890a6deeba137106a09b633ca75cadf49ddd2cb` | GPL-2.0-or-later | 0.12.10 | https://registry.npmjs.org/@ffmpeg/core-mt/-/core-mt-0.12.10.tgz#package/dist/umd/ffmpeg-core.worker.js |

### npm-@ffmpeg/ffmpeg

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@ffmpeg/ffmpeg/0.12.15/dist/esm/classes.js` | web | js | 9,747 | `7a829c898bdbc3a8806652a5502d9101178ce4e988a2c50b3abc1306ce4fc919` | MIT | 0.12.15 | https://registry.npmjs.org/@ffmpeg/ffmpeg/-/ffmpeg-0.12.15.tgz#package/dist/esm/classes.js |
| `npm/@ffmpeg/ffmpeg/0.12.15/dist/esm/worker.js` | web | js | 5,085 | `feff0ac937ea225e997e1fae997a74f8b8d572423a526da59eb56624b1f3cde7` | MIT | 0.12.15 | https://registry.npmjs.org/@ffmpeg/ffmpeg/-/ffmpeg-0.12.15.tgz#package/dist/esm/worker.js |
| `npm/@ffmpeg/ffmpeg/0.12.15/dist/umd/ffmpeg.js` | web | js | 4,420 | `ad4cfe957589995dea03fc8de1fd5e9f5cb4558a7282913172203082a65bbfaa` | MIT | 0.12.15 | https://registry.npmjs.org/@ffmpeg/ffmpeg/-/ffmpeg-0.12.15.tgz#package/dist/umd/ffmpeg.js |
| `npm/@ffmpeg/ffmpeg/0.12.15/dist/umd/ffmpeg.js.map` | web | sourcemap | 22,121 | `b32ef2b9d2e45050e6d7ae46dc0b8e9f2704b8128def0df280d58200896d0671` | MIT | 0.12.15 | https://registry.npmjs.org/@ffmpeg/ffmpeg/-/ffmpeg-0.12.15.tgz#package/dist/umd/ffmpeg.js.map |

### npm-@ffmpeg/util

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@ffmpeg/util/0.12.2/dist/cjs/index.js` | web | js | 6,197 | `fc8420a9174b9605520a7df1ab6e532225342fb4fad18e53b119d5c28f774c92` | MIT | 0.12.2 | https://registry.npmjs.org/@ffmpeg/util/-/util-0.12.2.tgz#package/dist/cjs/index.js |
| `npm/@ffmpeg/util/0.12.2/dist/esm/index.js` | web | js | 4,775 | `0b33f10af6800c3ca00a4533963f66a8adc541269ec40e605b0336dc026880c0` | MIT | 0.12.2 | https://registry.npmjs.org/@ffmpeg/util/-/util-0.12.2.tgz#package/dist/esm/index.js |

### npm-@firebase/app

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@firebase/app/0.16.8/dist/esm/index.esm.js` | web | js | 51,102 | `5088cabbc4f270300dbedbafa009dd1e8001ecd94e03ef9f401e66c079101298` | Apache-2.0 | 0.16.8 | https://registry.npmjs.org/@firebase/app/-/app-0.16.8.tgz#package/dist/esm/index.esm.js |
| `npm/@firebase/app/0.16.8/dist/esm/index.esm.js.map` | web | sourcemap | 89,536 | `0fd8987caf5df8173281e963882dd44818bf1926033239b7d47d18350f1f4061` | Apache-2.0 | 0.16.8 | https://registry.npmjs.org/@firebase/app/-/app-0.16.8.tgz#package/dist/esm/index.esm.js.map |
| `npm/@firebase/app/0.16.8/dist/index.cjs.js` | web | js | 51,726 | `917a7f5ac299cc6cd2bda8677adad55196f9a4349fc897524b8870f7d7b77852` | Apache-2.0 | 0.16.8 | https://registry.npmjs.org/@firebase/app/-/app-0.16.8.tgz#package/dist/index.cjs.js |

### npm-@floating-ui/dom

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@floating-ui/dom/1.8.0/dist/floating-ui.dom.browser.min.mjs` | web | js | 9,855 | `96c4bf63ebf119c1575ee930e0b0ae76bc4eaf84f33d6cc55398cf15ef986a17` | MIT | 1.8.0 | https://registry.npmjs.org/@floating-ui/dom/-/dom-1.8.0.tgz#package/dist/floating-ui.dom.browser.min.mjs |
| `npm/@floating-ui/dom/1.8.0/dist/floating-ui.dom.mjs` | web | js | 27,950 | `a1c916ed18ed8bb2c586079f7946d35797b45bc79eafae1d99ec6f812672ef54` | MIT | 1.8.0 | https://registry.npmjs.org/@floating-ui/dom/-/dom-1.8.0.tgz#package/dist/floating-ui.dom.mjs |

### npm-@fortawesome/fontawesome-free

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@fortawesome/fontawesome-free/7.3.1/css/brands.css` | web | css | 22,660 | `af2e900661ff931a30d0577eab72817cc175c7b6ca37e846c7e1dd54303f361e` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/css/brands.css |
| `npm/@fortawesome/fontawesome-free/7.3.1/css/fontawesome.min.css` | web | css | 71,623 | `405bfb2a5312e363b88650a68ed90b6c06c41d5cfa3cbf5c68251cafafb3c078` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/css/fontawesome.min.css |
| `npm/@fortawesome/fontawesome-free/7.3.1/css/svg-with-js.css` | web | css | 33,452 | `535a3da40ba9d3bf722dcb44b7654301249ab99294c5e92c1afaa06d1a6cd25f` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/css/svg-with-js.css |
| `npm/@fortawesome/fontawesome-free/7.3.1/js/brands.min.js` | web | js | 577,431 | `6ad3f21e0cf39f5cfa516f510cc5b033ef60dfc1ace5802ffe6caf904304e034` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/js/brands.min.js |
| `npm/@fortawesome/fontawesome-free/7.3.1/js/fontawesome.min.js` | web | js | 88,633 | `48a4a4673692828b7d08216f969ed369b313a9aa93859de2b22bc5de09bff243` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/js/fontawesome.min.js |
| `npm/@fortawesome/fontawesome-free/7.3.1/js/solid.js` | web | js | 848,134 | `023496231d3b9b179f356de278156abcecbeb7e07ff79f9258375faca4ad8e46` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/js/solid.js |
| `npm/@fortawesome/fontawesome-free/7.3.1/metadata/icon-families.json` | web | json | 5,403,884 | `9102b36fb8444b441fc8b155d85ebeeb596d01fd9a8c8dee625d3b2b9c5e1aee` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/metadata/icon-families.json |
| `npm/@fortawesome/fontawesome-free/7.3.1/svgs-full/brands/font-awesome-alt.svg` | web | svg | 923 | `153561364a39dbc57644cce147cce5b787bb6a175bcf4dc3fc95d6a58c4c3f7c` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/svgs-full/brands/font-awesome-alt.svg |
| `npm/@fortawesome/fontawesome-free/7.3.1/svgs-full/regular/square-minus.svg` | web | svg | 745 | `b076f7018525333636ed2618a097af7f3c1f6b60e348ef451d42ca8960d0acd6` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/svgs-full/regular/square-minus.svg |
| `npm/@fortawesome/fontawesome-free/7.3.1/svgs-full/solid/bible.svg` | web | svg | 933 | `e5f16222bbfe71acec7215a8fef3498b6cd4b6e88600e5d97bedb9c6be15c22c` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/svgs-full/solid/bible.svg |
| `npm/@fortawesome/fontawesome-free/7.3.1/svgs-full/solid/skating.svg` | web | svg | 1,410 | `29a84e34590290b17e5d566f4968f28b166475183051245307c14e675debdb12` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/svgs-full/solid/skating.svg |
| `npm/@fortawesome/fontawesome-free/7.3.1/svgs/regular/list-alt.svg` | web | svg | 809 | `985b5dabb40959f1c36d564e8b445852b145eae4a0f63e70a4fa5b2391834d06` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/svgs/regular/list-alt.svg |
| `npm/@fortawesome/fontawesome-free/7.3.1/svgs/solid/tablets.svg` | web | svg | 896 | `cb71a7f97a953b9ff69b02909d6756a1d0da1076d60623da7afe12fc9a71a12b` | (CC-BY-4.0 AND OFL-1.1 AND MIT) | 7.3.1 | https://registry.npmjs.org/@fortawesome/fontawesome-free/-/fontawesome-free-7.3.1.tgz#package/svgs/solid/tablets.svg |

### npm-@fullcalendar/core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@fullcalendar/core/7.1.5/protected-api.js` | web | js | 1,107 | `f50056f888349205b2aadcefbfe447518404b2d8b40e8dad06e0290f0a197a94` | MIT | 7.1.5 | https://registry.npmjs.org/@fullcalendar/core/-/core-7.1.5.tgz#package/protected-api.js |

### npm-@fullcalendar/daygrid

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@fullcalendar/daygrid/6.1.22/index.global.js` | web | js | 58,557 | `7ff9a5206c054724e444db506906ffd667d9bb841383b95139cb0c9a54637f34` | MIT | 6.1.22 | https://registry.npmjs.org/@fullcalendar/daygrid/-/daygrid-6.1.22.tgz#package/index.global.js |
| `npm/@fullcalendar/daygrid/6.1.22/index.global.min.js` | web | js | 26,985 | `0c2c4c48d5d3386e11980af3ab2536edb6be8da5e57334c8ccefb6eaba89c836` | MIT | 6.1.22 | https://registry.npmjs.org/@fullcalendar/daygrid/-/daygrid-6.1.22.tgz#package/index.global.min.js |

### npm-@glidejs/glide

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@glidejs/glide/3.7.1/dist/css/glide.core.css` | web | css | 1,020 | `2c9ac620ca8390ba850a5c46ea17dfcffc8e711c45b69fa215f208852100f259` | MIT | 3.7.1 | https://registry.npmjs.org/@glidejs/glide/-/glide-3.7.1.tgz#package/dist/css/glide.core.css |
| `npm/@glidejs/glide/3.7.1/dist/css/glide.core.min.css` | web | css | 843 | `6e6765981015a3543a5d5d9c1e2c9a06e05f7bd2a0610842adf426a11abcf928` | MIT | 3.7.1 | https://registry.npmjs.org/@glidejs/glide/-/glide-3.7.1.tgz#package/dist/css/glide.core.min.css |
| `npm/@glidejs/glide/3.7.1/dist/css/glide.theme.min.css` | web | css | 1,321 | `1a04c7d342fe039e4b9a1a3764ca7bc6119fe94624bfc23ff302f284b2c35e3a` | MIT | 3.7.1 | https://registry.npmjs.org/@glidejs/glide/-/glide-3.7.1.tgz#package/dist/css/glide.theme.min.css |
| `npm/@glidejs/glide/3.7.1/dist/glide.esm.js` | web | js | 90,593 | `311dcb4c569a2cb1c9093cee332c48e924c8c23fe3af8452a4110dc8467568fd` | MIT | 3.7.1 | https://registry.npmjs.org/@glidejs/glide/-/glide-3.7.1.tgz#package/dist/glide.esm.js |
| `npm/@glidejs/glide/3.7.1/dist/glide.js` | web | js | 97,730 | `1509d9652806a736fe289ba87591b796d5408480a8ffdefe9bd3fd6ca1e907c1` | MIT | 3.7.1 | https://registry.npmjs.org/@glidejs/glide/-/glide-3.7.1.tgz#package/dist/glide.js |

### npm-@hotwired/stimulus

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@hotwired/stimulus/3.2.2/dist/stimulus.js` | web | js | 88,680 | `23deecdac6f36c08e8f39fbed6b27f60c850cacad3a34eb71194462b7b1647f3` | MIT | 3.2.2 | https://registry.npmjs.org/@hotwired/stimulus/-/stimulus-3.2.2.tgz#package/dist/stimulus.js |
| `npm/@hotwired/stimulus/3.2.2/dist/stimulus.umd.js` | web | js | 99,583 | `60c23dc9e99519da0f7ce35512f0d1d1b0ab307d548e39f21e061cfd12bb2ff2` | MIT | 3.2.2 | https://registry.npmjs.org/@hotwired/stimulus/-/stimulus-3.2.2.tgz#package/dist/stimulus.umd.js |
| `npm/@hotwired/stimulus/3.2.2/dist/types/core/value_properties.d.ts` | web | source | 2,257 | `4fdc34d749e73a146b833831207bbc724375de1d3472ef87cf59351edcf52416` | MIT | 3.2.2 | https://registry.npmjs.org/@hotwired/stimulus/-/stimulus-3.2.2.tgz#package/dist/types/core/value_properties.d.ts |

### npm-@hotwired/turbo

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@hotwired/turbo/8.0.23/dist/turbo.es2017-esm.js` | web | js | 203,701 | `b9d35d123a07614f55eaaf993f74d687a503ae41ba50ef835aafa18dbb265a13` | MIT | 8.0.23 | https://registry.npmjs.org/@hotwired/turbo/-/turbo-8.0.23.tgz#package/dist/turbo.es2017-esm.js |
| `npm/@hotwired/turbo/8.0.23/dist/turbo.es2017-umd.js` | web | js | 217,020 | `f9e09e3a3093874fe56d5341ca3594ac959f8b097c9b6171a5b37838da3aec81` | MIT | 8.0.23 | https://registry.npmjs.org/@hotwired/turbo/-/turbo-8.0.23.tgz#package/dist/turbo.es2017-umd.js |

### npm-@imagemagick/magick-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@imagemagick/magick-wasm/0.0.47/dist/index.js` | web | js | 421,344 | `fb1e8bf6e29d0abc5ef2a8c2f48375c7ccbba28aab5b023fdea10e972be04688` | Apache-2.0 | 0.0.47 | https://registry.npmjs.org/@imagemagick/magick-wasm/-/magick-wasm-0.0.47.tgz#package/dist/index.js |
| `npm/@imagemagick/magick-wasm/0.0.47/dist/index.umd.cjs` | web | js | 333,072 | `97a316681d714b77797a6aece63216520b754d2734859d5d1bbb75b6ecb48c7a` | Apache-2.0 | 0.0.47 | https://registry.npmjs.org/@imagemagick/magick-wasm/-/magick-wasm-0.0.47.tgz#package/dist/index.umd.cjs |

### npm-@jitl/quickjs-wasmfile-release-sync

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@jitl/quickjs-wasmfile-release-sync/0.32.0/dist/emscripten-module.wasm` | web | wasm | 503,134 | `105c3bed22d457e43e3d1c3c1c6959fda62a8fe06f0fc8a985303c3a2be72232` | MIT | 0.32.0 | https://registry.npmjs.org/@jitl/quickjs-wasmfile-release-sync/-/quickjs-wasmfile-release-sync-0.32.0.tgz#package/dist/emscripten-module.wasm |
| `npm/@jitl/quickjs-wasmfile-release-sync/0.32.0/dist/ffi.js` | web | js | 7,158 | `8c4be0aaf96b13d5d0fbf2ee165285b85e6260daac0a1ace1dd4be1ec6e00014` | MIT | 0.32.0 | https://registry.npmjs.org/@jitl/quickjs-wasmfile-release-sync/-/quickjs-wasmfile-release-sync-0.32.0.tgz#package/dist/ffi.js |
| `npm/@jitl/quickjs-wasmfile-release-sync/0.32.0/dist/index.js` | web | js | 7,850 | `74991fd063dceb1515d44de01cf52543f95ec0de6975f92e3b6a384cea40a3dc` | MIT | 0.32.0 | https://registry.npmjs.org/@jitl/quickjs-wasmfile-release-sync/-/quickjs-wasmfile-release-sync-0.32.0.tgz#package/dist/index.js |

### npm-@jsquash/avif

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@jsquash/avif/2.1.1/codec/dec/avif_dec.wasm` | web | wasm | 1,170,930 | `5c35dde23dfd862088a49a6b8a9fe81f9f9a1a46aaa27de7efd7baa7611c4b47` | Apache-2.0 | 2.1.1 | https://registry.npmjs.org/@jsquash/avif/-/avif-2.1.1.tgz#package/codec/dec/avif_dec.wasm |
| `npm/@jsquash/avif/2.1.1/codec/enc/avif_enc.js` | web | js | 39,621 | `c6805e62cae5c1b9870fcc0448437da9e4edfc58c3da264af52361281082c63c` | Apache-2.0 | 2.1.1 | https://registry.npmjs.org/@jsquash/avif/-/avif-2.1.1.tgz#package/codec/enc/avif_enc.js |
| `npm/@jsquash/avif/2.1.1/codec/enc/avif_enc.wasm` | web | wasm | 3,485,872 | `d9f2a95164362af48558d176e619becfd49dd97b50b86c679b47100860522b3d` | Apache-2.0 | 2.1.1 | https://registry.npmjs.org/@jsquash/avif/-/avif-2.1.1.tgz#package/codec/enc/avif_enc.wasm |
| `npm/@jsquash/avif/2.1.1/codec/enc/avif_enc_mt.js` | web | js | 54,909 | `b2fbada547e79de2b436a63c5eafcd000f169a6a2e6fc02b80ab8e8926db6ed9` | Apache-2.0 | 2.1.1 | https://registry.npmjs.org/@jsquash/avif/-/avif-2.1.1.tgz#package/codec/enc/avif_enc_mt.js |
| `npm/@jsquash/avif/2.1.1/codec/enc/avif_enc_mt.wasm` | web | wasm | 3,534,665 | `202d7ec9fb7d658df7cbf17fd85d83da724ac9551818c2d5161c858353a683a4` | Apache-2.0 | 2.1.1 | https://registry.npmjs.org/@jsquash/avif/-/avif-2.1.1.tgz#package/codec/enc/avif_enc_mt.wasm |

### npm-@jsquash/jpeg

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@jsquash/jpeg/1.6.0/codec/dec/mozjpeg_dec.js` | web | js | 36,057 | `a6836b2d03d4fdda64b4aef380e6298d7421c070e7e1e4cf13ec129df7aa0b5e` | Apache-2.0 | 1.6.0 | https://registry.npmjs.org/@jsquash/jpeg/-/jpeg-1.6.0.tgz#package/codec/dec/mozjpeg_dec.js |
| `npm/@jsquash/jpeg/1.6.0/codec/dec/mozjpeg_dec.wasm` | web | wasm | 166,470 | `a7c4b12169817e779ff4af137981393ae924944e167ad1bd95747c9199162d3e` | Apache-2.0 | 1.6.0 | https://registry.npmjs.org/@jsquash/jpeg/-/jpeg-1.6.0.tgz#package/codec/dec/mozjpeg_dec.wasm |
| `npm/@jsquash/jpeg/1.6.0/codec/enc/mozjpeg_enc.wasm` | web | wasm | 251,524 | `24d4177f1c4963e2058b107189249651c61fdef125570e79b1dfb63c8bb49326` | Apache-2.0 | 1.6.0 | https://registry.npmjs.org/@jsquash/jpeg/-/jpeg-1.6.0.tgz#package/codec/enc/mozjpeg_enc.wasm |
| `npm/@jsquash/jpeg/1.6.0/decode.js` | web | js | 1,597 | `399ae5ee673223c43d68727192eac9545796a031710608c950381b33c1df6429` | Apache-2.0 | 1.6.0 | https://registry.npmjs.org/@jsquash/jpeg/-/jpeg-1.6.0.tgz#package/decode.js |

### npm-@jsquash/oxipng

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@jsquash/oxipng/2.3.0/codec/pkg-parallel/squoosh_oxipng_bg.wasm` | web | wasm | 236,042 | `2f579c4be8d88aaa44ee5db950df97e15c49738f92c690bb6aa9cbf49caaa8eb` | Apache-2.0 | 2.3.0 | https://registry.npmjs.org/@jsquash/oxipng/-/oxipng-2.3.0.tgz#package/codec/pkg-parallel/squoosh_oxipng_bg.wasm |
| `npm/@jsquash/oxipng/2.3.0/codec/pkg/squoosh_oxipng.js` | web | js | 6,307 | `ac29a688c0311c09a809e33d06c9702e84c9242169f81a04589d69a8ad6a782b` | Apache-2.0 | 2.3.0 | https://registry.npmjs.org/@jsquash/oxipng/-/oxipng-2.3.0.tgz#package/codec/pkg/squoosh_oxipng.js |
| `npm/@jsquash/oxipng/2.3.0/codec/pkg/squoosh_oxipng_bg.wasm` | web | wasm | 164,172 | `5ea3e53c0b4fc1b4e8d1511d35b89329d9376bec75a9c4d3c054774487e5f9a3` | Apache-2.0 | 2.3.0 | https://registry.npmjs.org/@jsquash/oxipng/-/oxipng-2.3.0.tgz#package/codec/pkg/squoosh_oxipng_bg.wasm |
| `npm/@jsquash/oxipng/2.3.0/optimise.js` | web | js | 2,457 | `5b84f77d43b7e5596edbd7f97a230ae6c1ad7080c0a112e339a17cfeb21a6754` | Apache-2.0 | 2.3.0 | https://registry.npmjs.org/@jsquash/oxipng/-/oxipng-2.3.0.tgz#package/optimise.js |

### npm-@jsquash/png

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@jsquash/png/3.1.1/codec/pkg/squoosh_png.js` | web | js | 8,818 | `65ebe1192f970c46263d52a122edf6bd01be81174c6bf1736a16f1e6f0e9b411` | Apache-2.0 | 3.1.1 | https://registry.npmjs.org/@jsquash/png/-/png-3.1.1.tgz#package/codec/pkg/squoosh_png.js |
| `npm/@jsquash/png/3.1.1/codec/pkg/squoosh_png_bg.wasm` | web | wasm | 181,088 | `263d6e658808a74b72a1a99c5cc1d619237e70c150db6e41d5d84d3d117ab9be` | Apache-2.0 | 3.1.1 | https://registry.npmjs.org/@jsquash/png/-/png-3.1.1.tgz#package/codec/pkg/squoosh_png_bg.wasm |
| `npm/@jsquash/png/3.1.1/decode.js` | web | js | 1,380 | `e9c9b1eabb5993f85e13f95720bee2a875f6fc4a9d976b6680dcf7b9843ac738` | Apache-2.0 | 3.1.1 | https://registry.npmjs.org/@jsquash/png/-/png-3.1.1.tgz#package/decode.js |

### npm-@jsquash/webp

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@jsquash/webp/1.5.0/codec/dec/webp_dec.wasm` | web | wasm | 137,960 | `30fb52fa2a80166d25ba7debf902218904ba1f05ccce9f959f722beff9e2f344` | Apache-2.0 | 1.5.0 | https://registry.npmjs.org/@jsquash/webp/-/webp-1.5.0.tgz#package/codec/dec/webp_dec.wasm |
| `npm/@jsquash/webp/1.5.0/codec/enc/webp_enc.js` | web | js | 38,665 | `5fd62301662e37785aec38e38807926f72933d4c8b919018a43faf1b1ca760f6` | Apache-2.0 | 1.5.0 | https://registry.npmjs.org/@jsquash/webp/-/webp-1.5.0.tgz#package/codec/enc/webp_enc.js |
| `npm/@jsquash/webp/1.5.0/codec/enc/webp_enc.wasm` | web | wasm | 281,261 | `b6085bb6702f144e9dc6016d58d230b34a84976bf0d080b7390b4b4b137d6ab7` | Apache-2.0 | 1.5.0 | https://registry.npmjs.org/@jsquash/webp/-/webp-1.5.0.tgz#package/codec/enc/webp_enc.wasm |
| `npm/@jsquash/webp/1.5.0/codec/enc/webp_enc_simd.wasm` | web | wasm | 345,584 | `39c279269ec1163b987b6d69749458e3d5b03b9585f58b6ca5455b76b504a305` | Apache-2.0 | 1.5.0 | https://registry.npmjs.org/@jsquash/webp/-/webp-1.5.0.tgz#package/codec/enc/webp_enc_simd.wasm |
| `npm/@jsquash/webp/1.5.0/utils.js` | web | js | 1,272 | `e71535eeee820d68b68ece7c8af761c39f3ddec93d3d957d2f83b19191339e0d` | Apache-2.0 | 1.5.0 | https://registry.npmjs.org/@jsquash/webp/-/webp-1.5.0.tgz#package/utils.js |

### npm-@lit/reactive-element

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@lit/reactive-element/2.1.2/css-tag.js` | web | js | 1,585 | `902f8d23ab8fb24afe05596988c22941f080ab58d263e419877006e58ea6c366` | BSD-3-Clause | 2.1.2 | https://registry.npmjs.org/@lit/reactive-element/-/reactive-element-2.1.2.tgz#package/css-tag.js |
| `npm/@lit/reactive-element/2.1.2/development/decorators/query-all.d.ts` | web | source | 1,196 | `6eab9baa28d5af65e9725319dda4f7a34dadefa8d2a7180efed1f156aaa64f1d` | BSD-3-Clause | 2.1.2 | https://registry.npmjs.org/@lit/reactive-element/-/reactive-element-2.1.2.tgz#package/development/decorators/query-all.d.ts |
| `npm/@lit/reactive-element/2.1.2/node/decorators/query-all.js.map` | web | sourcemap | 2,594 | `fb38ef66bb8794962d6262e8bf3fb2e0b48339335d8ade29a5d7e933fbcc17d3` | BSD-3-Clause | 2.1.2 | https://registry.npmjs.org/@lit/reactive-element/-/reactive-element-2.1.2.tgz#package/node/decorators/query-all.js.map |
| `npm/@lit/reactive-element/2.1.2/node/development/decorators/query-assigned-nodes.js` | web | js | 1,374 | `32d1350cf9dc659f123fd0accf17ec15993b4a714bfd2f670da21ff0475e1d8a` | BSD-3-Clause | 2.1.2 | https://registry.npmjs.org/@lit/reactive-element/-/reactive-element-2.1.2.tgz#package/node/development/decorators/query-assigned-nodes.js |
| `npm/@lit/reactive-element/2.1.2/polyfill-support.js` | web | js | 1,536 | `2480bc84baa83612dd3a4680d069fdf630542d60c6a1876ac5142bb9e46021b9` | BSD-3-Clause | 2.1.2 | https://registry.npmjs.org/@lit/reactive-element/-/reactive-element-2.1.2.tgz#package/polyfill-support.js |

### npm-@lottiefiles/dotlottie-web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@lottiefiles/dotlottie-web/0.83.2/dist/dotlottie-player.wasm` | web | wasm | 1,225,695 | `70c460be2e3723737823562727526eda36d4f115b947d0c24a11715951d752f8` | MIT | 0.83.2 | https://registry.npmjs.org/@lottiefiles/dotlottie-web/-/dotlottie-web-0.83.2.tgz#package/dist/dotlottie-player.wasm |
| `npm/@lottiefiles/dotlottie-web/0.83.2/dist/index.js` | web | js | 161,008 | `3c2e97589baa386ff4e5cb4d879c92cd06db5a01f19c038ab9a2442497be85d8` | MIT | 0.83.2 | https://registry.npmjs.org/@lottiefiles/dotlottie-web/-/dotlottie-web-0.83.2.tgz#package/dist/index.js |
| `npm/@lottiefiles/dotlottie-web/0.83.2/dist/webgl/dotlottie-player.wasm` | web | wasm | 1,362,052 | `57ec8e6d8a5288a01de4e280b0d5277656498a8fdef2602f678e0b9fade73195` | MIT | 0.83.2 | https://registry.npmjs.org/@lottiefiles/dotlottie-web/-/dotlottie-web-0.83.2.tgz#package/dist/webgl/dotlottie-player.wasm |
| `npm/@lottiefiles/dotlottie-web/0.83.2/dist/webgpu/dotlottie-player.wasm` | web | wasm | 1,407,302 | `97f3a05cac4bd95d31aa326545265606b73ab5243eefec245a522d827cd1d418` | MIT | 0.83.2 | https://registry.npmjs.org/@lottiefiles/dotlottie-web/-/dotlottie-web-0.83.2.tgz#package/dist/webgpu/dotlottie-player.wasm |
| `npm/@lottiefiles/dotlottie-web/0.83.2/dist/webgpu/index.cjs` | web | js | 103,508 | `680b6e99fdf9357c61c2899e07254ab351be11272f942d181a4f92233a17e97c` | MIT | 0.83.2 | https://registry.npmjs.org/@lottiefiles/dotlottie-web/-/dotlottie-web-0.83.2.tgz#package/dist/webgpu/index.cjs |

### npm-@material-design-icons/svg

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@material-design-icons/svg/0.14.15/filled/settings_input_svideo.svg` | web | svg | 618 | `a9d78b79f959631fcc745ed145a9cda9a9637177be5322eaecd6edeb887cf70e` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/filled/settings_input_svideo.svg |
| `npm/@material-design-icons/svg/0.14.15/outlined/shower.svg` | web | svg | 521 | `ab66259bd4fd1b572c8be19e96952529a19801447b629744c5cb613536199515` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/outlined/shower.svg |
| `npm/@material-design-icons/svg/0.14.15/outlined/tty.svg` | web | svg | 664 | `061759e1f2fd333d317426d08d3b9c89f445c793d9ed46f479d8c7bffcd0b556` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/outlined/tty.svg |
| `npm/@material-design-icons/svg/0.14.15/round/handshake.svg` | web | svg | 608 | `58b96ae9190e472b06588b1244a0cc19bb3833d27f763306e5f671b8482e00b9` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/round/handshake.svg |
| `npm/@material-design-icons/svg/0.14.15/sharp/panorama_photosphere_select.svg` | web | svg | 527 | `3f3a7305ceb67f1385defa56bf5b50d358057e130000a4f0813e30e6e667810d` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/sharp/panorama_photosphere_select.svg |
| `npm/@material-design-icons/svg/0.14.15/two-tone/slow_motion_video.svg` | web | svg | 569 | `6cb95edd6ef8ec0a316c85a960bf87d3d9d940babb397f805510c880e8cd1b8d` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/two-tone/slow_motion_video.svg |
| `npm/@material-design-icons/svg/0.14.15/two-tone/spoke.svg` | web | svg | 591 | `dbe483145200f88391275582aabc3ecf675ca67ca2b8a269f437f98bdc199dc8` | Apache-2.0 | 0.14.15 | https://registry.npmjs.org/@material-design-icons/svg/-/svg-0.14.15.tgz#package/two-tone/spoke.svg |

### npm-@mdi/font

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@mdi/font/7.4.47/css/materialdesignicons.css` | web | css | 417,931 | `cd66a937a12b4368031fb980d57346803260c6cfa5e737bbad526aed2c5cda0e` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/font/-/font-7.4.47.tgz#package/css/materialdesignicons.css |
| `npm/@mdi/font/7.4.47/css/materialdesignicons.min.css` | web | css | 346,626 | `03fe3caba05e65b14e4035139eee89b12be87cd0bcf342ac3886770eec3a9962` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/font/-/font-7.4.47.tgz#package/css/materialdesignicons.min.css |
| `npm/@mdi/font/7.4.47/css/materialdesignicons.min.css.map` | web | sourcemap | 446,764 | `21f5ac75da129c964a9dd430b85651219727c15b327a3014c9fe08401448e47b` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/font/-/font-7.4.47.tgz#package/css/materialdesignicons.min.css.map |
| `npm/@mdi/font/7.4.47/fonts/materialdesignicons-webfont.ttf` | web | font | 1,307,660 | `61e8aba5a4e981fe22cf7c8e8bcdbea00476e75c62c37f01bf7ee33361d68428` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/font/-/font-7.4.47.tgz#package/fonts/materialdesignicons-webfont.ttf |
| `npm/@mdi/font/7.4.47/preview.html` | web | html | 428,256 | `e079119e6229d25c252d48438e780498bc88fb973b3c54c9fc1b8807e22e513a` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/font/-/font-7.4.47.tgz#package/preview.html |
| `npm/@mdi/font/7.4.47/scripts/verify.js` | web | js | 1,720 | `0b9dddc902b2950b60b46ad0fdc436e25e57db53220d2a4017551a7a1acfba77` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/font/-/font-7.4.47.tgz#package/scripts/verify.js |

### npm-@mdi/svg

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@mdi/svg/7.4.47/font-build.json` | web | json | 931 | `e3a8ca84e30145f53b1877352eb0b745cfe0f9842f11ddb4ccf31c45c2e17375` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/font-build.json |
| `npm/@mdi/svg/7.4.47/meta.json` | web | json | 2,045,073 | `ed9d7c7a5ca3ce7dee023fb6c1d62715dbec5b27503d268cbc10b9c8894ef3e8` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/meta.json |
| `npm/@mdi/svg/7.4.47/scripts/verify.js` | web | js | 1,983 | `497010c810655d2f8877539daf6a9dfc34dffa5bf11263e5c224a070a1bf97f6` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/scripts/verify.js |
| `npm/@mdi/svg/7.4.47/svg/bag-checked.svg` | web | svg | 519 | `9eac900983d0f5f847a5f28c7af05ebd1008d1b17652ec890d0492f8f1f2114c` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/bag-checked.svg |
| `npm/@mdi/svg/7.4.47/svg/candy-outline.svg` | web | svg | 792 | `ed4ff7c8649dd2ca02dcc0951b30904caad8fd9d386f81f2ae108f0474ccb35c` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/candy-outline.svg |
| `npm/@mdi/svg/7.4.47/svg/card-account-details-star-outline.svg` | web | svg | 656 | `f431a9e6d6055aa0713af335f82c0a48b9003f2f3b0272cf346bef2774893a30` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/card-account-details-star-outline.svg |
| `npm/@mdi/svg/7.4.47/svg/cellphone-wireless.svg` | web | svg | 608 | `0fd7003de5cb8a6282a3ff14decddf4aa980af63ff164d491ee3a99e5c909138` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/cellphone-wireless.svg |
| `npm/@mdi/svg/7.4.47/svg/gamepad-circle-right.svg` | web | svg | 574 | `eaafc83182c2924bc1f5fa30eba167e569b3634a2d1e6eee744f4f499d8ba9d8` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/gamepad-circle-right.svg |
| `npm/@mdi/svg/7.4.47/svg/lightbulb-on-10.svg` | web | svg | 529 | `c033f3e863c28969139478f38eb822c2d77b6f34ee469b453fddc68fe5c09495` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/lightbulb-on-10.svg |
| `npm/@mdi/svg/7.4.47/svg/wifi-strength-lock-outline.svg` | web | svg | 641 | `3fdcd2dcc58435173bb83292edba85e14f06d2a1349e56a4dc54ae33f2846891` | Apache-2.0 | 7.4.47 | https://registry.npmjs.org/@mdi/svg/-/svg-7.4.47.tgz#package/svg/wifi-strength-lock-outline.svg |

### npm-@mediapipe/tasks-vision

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@mediapipe/tasks-vision/1.4.0/wasm/vision_wasm_internal.js` | web | js | 336,883 | `6923fb81cd329cc178bf6431810b075a5318ed82d4727ed0c14b99b4657159bb` | Apache-2.0 | 1.4.0 | https://registry.npmjs.org/@mediapipe/tasks-vision/-/tasks-vision-1.4.0.tgz#package/wasm/vision_wasm_internal.js |
| `npm/@mediapipe/tasks-vision/1.4.0/wasm/vision_wasm_module_internal.js` | web | js | 336,913 | `046d9379701c7dfe637daa64abfa9a7202b5600ce1ea59a8fed86a57bb7a35e7` | Apache-2.0 | 1.4.0 | https://registry.npmjs.org/@mediapipe/tasks-vision/-/tasks-vision-1.4.0.tgz#package/wasm/vision_wasm_module_internal.js |

### npm-@mui/material

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@mui/material/9.6.0/locale/kkKZ.mjs` | web | js | 2,324 | `4cc5b7dbaee69298c1848d17d32efa31229a5eb02c01c0386a2f833aa957b982` | MIT | 9.6.0 | https://registry.npmjs.org/@mui/material/-/material-9.6.0.tgz#package/locale/kkKZ.mjs |
| `npm/@mui/material/9.6.0/locale/ukUA.mjs` | web | js | 2,769 | `16f0a70d0db50d5d37ee02c3c3f4e031d5715b592d5e8137779d13127e1404a5` | MIT | 9.6.0 | https://registry.npmjs.org/@mui/material/-/material-9.6.0.tgz#package/locale/ukUA.mjs |

### npm-@observablehq/plot

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@observablehq/plot/0.6.19/dist/plot.js` | web | js | 498,858 | `606cfc3f02bb28a089da0db11c642906c156c93d2ac093bc5dbad485e7cb2705` | ISC | 0.6.19 | https://registry.npmjs.org/@observablehq/plot/-/plot-0.6.19.tgz#package/dist/plot.js |
| `npm/@observablehq/plot/0.6.19/dist/plot.min.js` | web | js | 211,833 | `ad46993bfde876c297f9db33b6d07af6c09755ea76567ffced9556b7e22e3951` | ISC | 0.6.19 | https://registry.npmjs.org/@observablehq/plot/-/plot-0.6.19.tgz#package/dist/plot.min.js |

### npm-@picocss/pico

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@picocss/pico/2.1.1/css/pico.fluid.classless.yellow.min.css` | web | css | 70,676 | `6a1ac1ed1d325d29da8aa9ae5bf0284cb11957a7a7fa2700e1a92ddf776057d8` | MIT | 2.1.1 | https://registry.npmjs.org/@picocss/pico/-/pico-2.1.1.tgz#package/css/pico.fluid.classless.yellow.min.css |
| `npm/@picocss/pico/2.1.1/css/pico.fluid.classless.zinc.css` | web | css | 79,136 | `6b6c3006708675ad426689da6a320decb52554f189b464a89428270c34fd778f` | MIT | 2.1.1 | https://registry.npmjs.org/@picocss/pico/-/pico-2.1.1.tgz#package/css/pico.fluid.classless.zinc.css |
| `npm/@picocss/pico/2.1.1/css/pico.fuchsia.css` | web | css | 93,421 | `c5a4d138de13a6ec730c9be3e721ffa337893a18bab5612efce62f507907e913` | MIT | 2.1.1 | https://registry.npmjs.org/@picocss/pico/-/pico-2.1.1.tgz#package/css/pico.fuchsia.css |
| `npm/@picocss/pico/2.1.1/scripts/build-themes.js` | web | js | 3,515 | `56d2d2c29e9c252c3d9f9b950d84e249842b68a035dbe6f5bc9555a636cec50d` | MIT | 2.1.1 | https://registry.npmjs.org/@picocss/pico/-/pico-2.1.1.tgz#package/scripts/build-themes.js |

### npm-@popperjs/core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@popperjs/core/2.11.8/dist/esm/createPopper.js` | web | js | 7,344 | `f9939ec81f7feaec3131624f824e6417ab944c06029d977ae7a818feb6ec6f27` | MIT | 2.11.8 | https://registry.npmjs.org/@popperjs/core/-/core-2.11.8.tgz#package/dist/esm/createPopper.js |
| `npm/@popperjs/core/2.11.8/dist/esm/popper.js` | web | js | 1,090 | `24263c9d2dad6c3aaf208b58ac10994dbb3a83bb0e2e81297a17d0015ed7f6fc` | MIT | 2.11.8 | https://registry.npmjs.org/@popperjs/core/-/core-2.11.8.tgz#package/dist/esm/popper.js |
| `npm/@popperjs/core/2.11.8/dist/umd/popper-base.min.js.map` | web | sourcemap | 58,159 | `0c3a7871a1b14e29ccac375c4a804257c520efcdf1bffce7b971a91839c93867` | MIT | 2.11.8 | https://registry.npmjs.org/@popperjs/core/-/core-2.11.8.tgz#package/dist/umd/popper-base.min.js.map |

### npm-@primer/css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@primer/css/22.3.4/dist/classnames.cjs` | web | js | 44,071 | `57fe4906b91e718e06b27b91bc935104abadc74b852984b8a4f265c6baea4e14` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/classnames.cjs |
| `npm/@primer/css/22.3.4/dist/classnames.js` | web | js | 44,069 | `51dda5000157553d608b754c1f1b4a5329a3b84a6b1a491ea82ed5ce93ee1032` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/classnames.js |
| `npm/@primer/css/22.3.4/dist/color-modes.css` | web | css | 803,838 | `b58174f6aff32525012a7637e519c7e44e0086bffbc3d941b891c0dfc87075c4` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/color-modes.css |
| `npm/@primer/css/22.3.4/dist/navigation.css` | web | css | 7,044 | `26a40cf40969f2cd897656b4699af4ce345ff5268fc8146292e7b9a66283fa55` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/navigation.css |
| `npm/@primer/css/22.3.4/dist/pagination.css` | web | css | 2,665 | `e8838098b9c6593352bd85a928bc937922d3eb893f1a372e7bf824bbbdf2affa` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/pagination.css |
| `npm/@primer/css/22.3.4/dist/stats/color-modes.json` | web | json | 803,055 | `0a321c2d9b38dc1cb60a070ffc704020480cfdb45b1af3189dc10c3d6496e1e2` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/stats/color-modes.json |
| `npm/@primer/css/22.3.4/dist/stats/marketing-support.json` | web | json | 7,228 | `cf51edbec29a12d3374ec70bcb0055a2cc37540dbc7e286cfad6291fcf1ea731` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/stats/marketing-support.json |
| `npm/@primer/css/22.3.4/dist/stats/navigation.json` | web | json | 10,245 | `904ceab2af914182f5e0185b41f2fae5705b164000157a7b7df71f89b33e5d7d` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/stats/navigation.json |
| `npm/@primer/css/22.3.4/dist/variables.json` | web | json | 27,779 | `4961efebee6aa271107769c86c91b798449156cccf88074cd31360aea69d8235` | MIT | 22.3.4 | https://registry.npmjs.org/@primer/css/-/css-22.3.4.tgz#package/dist/variables.json |

### npm-@primer/octicons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@primer/octicons/19.43.0/build/data.json` | web | json | 1,043,294 | `00c7e83da6c5b55b405c1fc0b3f7b9ec68aedeff918cdef3cbb38dc305915a82` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/data.json |
| `npm/@primer/octicons/19.43.0/build/svg/desktop-download-24.svg` | web | svg | 751 | `7f1591d124803355ceb4efbb04ef259d8f96a38c229fcffbeea5798c04eea60e` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/desktop-download-24.svg |
| `npm/@primer/octicons/19.43.0/build/svg/dice-24.svg` | web | svg | 572 | `0c1cc7455137658ffa3a8a6e26798ab2610824e43edc819e3d729a7d3ebcbcae` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/dice-24.svg |
| `npm/@primer/octicons/19.43.0/build/svg/mute-16.svg` | web | svg | 643 | `7dcfc8396a11d3ae1e755b861121812878aec276d3fbcbbd70d71703e5282f51` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/mute-16.svg |
| `npm/@primer/octicons/19.43.0/build/svg/shield-lock-16.svg` | web | svg | 719 | `9ab3f4fdee031e9b4508ae8e0f7aba27e4d324c37eb9c35801f49a3c4ab64641` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/shield-lock-16.svg |
| `npm/@primer/octicons/19.43.0/build/svg/smiley-grin-16.svg` | web | svg | 567 | `ca4f4ac95bdb2a4a54f562e9773b446352bafe1739cc1e1b9034adfc009ceedb` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/smiley-grin-16.svg |
| `npm/@primer/octicons/19.43.0/build/svg/sync-16.svg` | web | svg | 518 | `3301bbcd87299dd029fe3a3fd4e07fc47caa518b3511f7f4ee01d43a11ed4924` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/sync-16.svg |
| `npm/@primer/octicons/19.43.0/build/svg/telescope-fill-16.svg` | web | svg | 546 | `a8506cc4f2bd82515bd1f67990129bc97afe037ca12b9ee8008a53975ecfb239` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/build/svg/telescope-fill-16.svg |
| `npm/@primer/octicons/19.43.0/index.js` | web | js | 3,135 | `88c37e89f772a9941925a6e7629dd3aae897f26e5d265e2c8aafbb61994487df` | MIT | 19.43.0 | https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz#package/index.js |

### npm-@recast-navigation/wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@recast-navigation/wasm/0.44.0/dist/recast-navigation.wasm-compat.js` | web | js | 1,013,548 | `8bc6efc4b50ac191e9a2eae6f2650560af66f62808e04780216f4a3404155ffb` | MIT | 0.44.0 | https://registry.npmjs.org/@recast-navigation/wasm/-/wasm-0.44.0.tgz#package/dist/recast-navigation.wasm-compat.js |
| `npm/@recast-navigation/wasm/0.44.0/dist/recast-navigation.wasm.js` | web | js | 560,115 | `991e05aec0024f559f1a816f05cb496d3f78c6143519145a98ce01c86d1138ae` | MIT | 0.44.0 | https://registry.npmjs.org/@recast-navigation/wasm/-/wasm-0.44.0.tgz#package/dist/recast-navigation.wasm.js |
| `npm/@recast-navigation/wasm/0.44.0/dist/recast-navigation.wasm.wasm` | web | wasm | 340,097 | `00bafffb2048740b76ca3ec865f49338af65335f6e55b968f8d98b92e8ec92dc` | MIT | 0.44.0 | https://registry.npmjs.org/@recast-navigation/wasm/-/wasm-0.44.0.tgz#package/dist/recast-navigation.wasm.wasm |

### npm-@reduxjs/toolkit

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@reduxjs/toolkit/2.16.0/dist/query/cjs/rtk-query.production.min.cjs.map` | web | sourcemap | 503,495 | `0bb5ffe181bc47756ae38332ffa9c2c67e0822694b3949b9b0c098768abb6442` | MIT | 2.16.0 | https://registry.npmjs.org/@reduxjs/toolkit/-/toolkit-2.16.0.tgz#package/dist/query/cjs/rtk-query.production.min.cjs.map |
| `npm/@reduxjs/toolkit/2.16.0/dist/query/react/rtk-query-react.legacy-esm.js` | web | js | 28,954 | `8cc33b30a52bb0f4ecfde3b2c37bf46ec38af3ae8383bf52cc6624302b0853ba` | MIT | 2.16.0 | https://registry.npmjs.org/@reduxjs/toolkit/-/toolkit-2.16.0.tgz#package/dist/query/react/rtk-query-react.legacy-esm.js |
| `npm/@reduxjs/toolkit/2.16.0/dist/react/cjs/redux-toolkit-react.development.cjs` | web | js | 1,396 | `a5aee31ed6ac68bd79dc20510389064707cb76ea9147cac148eb5500c689d0cc` | MIT | 2.16.0 | https://registry.npmjs.org/@reduxjs/toolkit/-/toolkit-2.16.0.tgz#package/dist/react/cjs/redux-toolkit-react.development.cjs |
| `npm/@reduxjs/toolkit/2.16.0/dist/react/cjs/redux-toolkit-react.production.min.cjs` | web | js | 727 | `41e3f6d415d54bdaa9d636635c04b5ad3e63e54dbfbf0834d8554188048d5ccd` | MIT | 2.16.0 | https://registry.npmjs.org/@reduxjs/toolkit/-/toolkit-2.16.0.tgz#package/dist/react/cjs/redux-toolkit-react.production.min.cjs |

### npm-@remix-run/router

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@remix-run/router/1.23.4/dist/index.d.ts` | web | source | 1,879 | `0a6e1a3f199d6cc3df0410b4df05a914987b1e152c4beacfd0c5142e15302cac` | MIT | 1.23.4 | https://registry.npmjs.org/@remix-run/router/-/router-1.23.4.tgz#package/dist/index.d.ts |
| `npm/@remix-run/router/1.23.4/dist/router.js` | web | js | 198,208 | `b99ec1f525cbbdc424746b09746a1030e3810e00011d1997f8376fddf31ced14` | MIT | 1.23.4 | https://registry.npmjs.org/@remix-run/router/-/router-1.23.4.tgz#package/dist/router.js |
| `npm/@remix-run/router/1.23.4/dist/router.umd.js` | web | js | 219,190 | `ac1e501f330c5629dc64e449dfeb56a6d215a948f1a365d33716463075e72c22` | MIT | 1.23.4 | https://registry.npmjs.org/@remix-run/router/-/router-1.23.4.tgz#package/dist/router.umd.js |
| `npm/@remix-run/router/1.23.4/dist/router.umd.js.map` | web | sourcemap | 452,100 | `0c03b9c963fe69f49d66e6b5a1eecb782e758d4ee35ee55b12de6be9a6d4835c` | MIT | 1.23.4 | https://registry.npmjs.org/@remix-run/router/-/router-1.23.4.tgz#package/dist/router.umd.js.map |
| `npm/@remix-run/router/1.23.4/dist/router.umd.min.js` | web | js | 59,190 | `89e7bfb10f2a28422a47e3927adab76a95c27875fc99ced8c83e316e04127178` | MIT | 1.23.4 | https://registry.npmjs.org/@remix-run/router/-/router-1.23.4.tgz#package/dist/router.umd.min.js |

### npm-@resvg/resvg-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@resvg/resvg-wasm/2.6.2/index.js` | web | js | 18,024 | `0c1cd17c478a10ad891b147808c4f27b1023216f7726c49528c22c310c83ee6c` | MPL-2.0 | 2.6.2 | https://registry.npmjs.org/@resvg/resvg-wasm/-/resvg-wasm-2.6.2.tgz#package/index.js |
| `npm/@resvg/resvg-wasm/2.6.2/index.mjs` | web | js | 17,048 | `10170d02d816f02ec76f9bc095b01d9becf536e7b1e12e5aa616652c84b237a1` | MPL-2.0 | 2.6.2 | https://registry.npmjs.org/@resvg/resvg-wasm/-/resvg-wasm-2.6.2.tgz#package/index.mjs |
| `npm/@resvg/resvg-wasm/2.6.2/index_bg.wasm` | web | wasm | 2,478,606 | `22bf6e9f9a100d972da0411a69c5ba504367fc1fa87b3b64e3f35e53926d2d70` | MPL-2.0 | 2.6.2 | https://registry.npmjs.org/@resvg/resvg-wasm/-/resvg-wasm-2.6.2.tgz#package/index_bg.wasm |

### npm-@rive-app/canvas

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@rive-app/canvas/2.59.0/rive.js` | web | js | 748,486 | `295af64419b65b4553ce2b698a89451edfd21ea1f3ae0ae1f16c42facbc820f3` | MIT | 2.59.0 | https://registry.npmjs.org/@rive-app/canvas/-/canvas-2.59.0.tgz#package/rive.js |
| `npm/@rive-app/canvas/2.59.0/rive.wasm` | web | wasm | 2,409,682 | `0a35ca6530ab7530459a02e54e4763b38e3417cd7d9bd82259eb7ceb2557af01` | MIT | 2.59.0 | https://registry.npmjs.org/@rive-app/canvas/-/canvas-2.59.0.tgz#package/rive.wasm |
| `npm/@rive-app/canvas/2.59.0/rive_fallback.wasm` | web | wasm | 2,437,716 | `226353eaa14096dd66723a0f00d41ad5cff7f3a6809622f242b4e89630f545c0` | MIT | 2.59.0 | https://registry.npmjs.org/@rive-app/canvas/-/canvas-2.59.0.tgz#package/rive_fallback.wasm |

### npm-@ruffle-rs/ruffle

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@ruffle-rs/ruffle/0.8.0/ruffle.js` | web | js | 683,062 | `3abfdeee9373e3ad654973d31cbb255d75dfdcbf44124d5d9882f026d99bc8b7` | (MIT OR Apache-2.0) | 0.8.0 | https://registry.npmjs.org/@ruffle-rs/ruffle/-/ruffle-0.8.0.tgz#package/ruffle.js |

### npm-@sentry/browser

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@sentry/browser/11.27.0/build/npm/cjs/dev/feedbackAsync.js` | web | js | 542 | `eff1e080c12229a2a2afc03d10648f082b01ab92afdb03ce0522d1be5a66875b` | MIT | 11.27.0 | https://registry.npmjs.org/@sentry/browser/-/browser-11.27.0.tgz#package/build/npm/cjs/dev/feedbackAsync.js |
| `npm/@sentry/browser/11.27.0/build/npm/cjs/dev/tracing/linkedTraces.js` | web | js | 5,537 | `b463c45c79cd3ef1562679bcfc84801497f108452895f4fa6f6c929d5592d8ad` | MIT | 11.27.0 | https://registry.npmjs.org/@sentry/browser/-/browser-11.27.0.tgz#package/build/npm/cjs/dev/tracing/linkedTraces.js |
| `npm/@sentry/browser/11.27.0/build/npm/types/integrations/featureFlags/openfeature/integration.d.ts.map` | web | sourcemap | 594 | `0790feadf33802111f221aa962d8dde0b88843ef3eb81c582f89143c70e9644b` | MIT | 11.27.0 | https://registry.npmjs.org/@sentry/browser/-/browser-11.27.0.tgz#package/build/npm/types/integrations/featureFlags/openfeature/integration.d.ts.map |

### npm-@shopify/draggable

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@shopify/draggable/1.2.1/build/esnext/Draggable/Plugins/Focusable/Focusable.mjs` | web | js | 1,789 | `158638dea522fd4da1749ce1e728db7fce9d81e144184ef3b864662f5285317d` | MIT | 1.2.1 | https://registry.npmjs.org/@shopify/draggable/-/draggable-1.2.1.tgz#package/build/esnext/Draggable/Plugins/Focusable/Focusable.mjs |
| `npm/@shopify/draggable/1.2.1/build/esnext/Draggable/Plugins/Mirror/Mirror.mjs` | web | js | 12,117 | `1ffd8c2c942f73dc1286fc9039689a6130a7b2b80fb28563bc181f453bf2d266` | MIT | 1.2.1 | https://registry.npmjs.org/@shopify/draggable/-/draggable-1.2.1.tgz#package/build/esnext/Draggable/Plugins/Mirror/Mirror.mjs |

### npm-@splidejs/splide

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@splidejs/splide/4.1.4/dist/css/splide-core.min.css` | web | css | 1,964 | `6405c8982634e928d5b88ac97d65044e4c8272d5f968674bd40544057e42c590` | MIT | 4.1.4 | https://registry.npmjs.org/@splidejs/splide/-/splide-4.1.4.tgz#package/dist/css/splide-core.min.css |
| `npm/@splidejs/splide/4.1.4/dist/css/splide.min.css` | web | css | 5,002 | `e6e2a25c4c1b69087d720776ff9569e9698c9ec52bdd5659c346bcaca9ce28d5` | MIT | 4.1.4 | https://registry.npmjs.org/@splidejs/splide/-/splide-4.1.4.tgz#package/dist/css/splide.min.css |
| `npm/@splidejs/splide/4.1.4/dist/css/themes/splide-skyblue.min.css` | web | css | 5,137 | `0214a37289804a084551094248e7c3c27f76ecbf4d41a794a51d8fccb8d613f9` | MIT | 4.1.4 | https://registry.npmjs.org/@splidejs/splide/-/splide-4.1.4.tgz#package/dist/css/themes/splide-skyblue.min.css |
| `npm/@splidejs/splide/4.1.4/dist/js/splide-renderer.min.js.map` | web | sourcemap | 78,454 | `c5b14c989d88f5477a8ebdf9fa4c6aa76eeae44c71c7c951dc9c28bbd6d63ff0` | MIT | 4.1.4 | https://registry.npmjs.org/@splidejs/splide/-/splide-4.1.4.tgz#package/dist/js/splide-renderer.min.js.map |
| `npm/@splidejs/splide/4.1.4/dist/js/splide.js` | web | js | 85,483 | `d26cf14e8f345036bfc7108b790703195e62a78925d493f8123fecf637848857` | MIT | 4.1.4 | https://registry.npmjs.org/@splidejs/splide/-/splide-4.1.4.tgz#package/dist/js/splide.js |
| `npm/@splidejs/splide/4.1.4/dist/js/utils/splide-utils.esm.js` | web | js | 7,271 | `a761b6810201dda3247b1a0aeca70868ed14fea7d1c7aa6543bcce821a8c569b` | MIT | 4.1.4 | https://registry.npmjs.org/@splidejs/splide/-/splide-4.1.4.tgz#package/dist/js/utils/splide-utils.esm.js |

### npm-@sqlite.org/sqlite-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@sqlite.org/sqlite-wasm/3.55.0-build1/dist/node.mjs` | web | js | 512,300 | `ad29a85a6a151aaf193592bb5788cb9e0541542562412173cb78195c696c92b9` | Apache-2.0 | 3.55.0-build1 | https://registry.npmjs.org/@sqlite.org/sqlite-wasm/-/sqlite-wasm-3.55.0-build1.tgz#package/dist/node.mjs |
| `npm/@sqlite.org/sqlite-wasm/3.55.0-build1/dist/sqlite3-opfs-async-proxy.js` | web | js | 32,436 | `eb5538f9486db2560d141988cb7fc41dbe28e543059cb5930527763f1752bfa9` | Apache-2.0 | 3.55.0-build1 | https://registry.npmjs.org/@sqlite.org/sqlite-wasm/-/sqlite-wasm-3.55.0-build1.tgz#package/dist/sqlite3-opfs-async-proxy.js |
| `npm/@sqlite.org/sqlite-wasm/3.55.0-build1/dist/sqlite3.wasm` | web | wasm | 909,466 | `179b9ead9276152427a51ff88a9e670fb35a13ff432713f9fdf0a4788ecdb3b5` | Apache-2.0 | 3.55.0-build1 | https://registry.npmjs.org/@sqlite.org/sqlite-wasm/-/sqlite-wasm-3.55.0-build1.tgz#package/dist/sqlite3.wasm |

### npm-@stripe/stripe-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@stripe/stripe-js/10.5.0/dist/index.js` | web | js | 6,911 | `8b60d9aec5be1a032e005681d7826bbdc507781251b86c70fc85db8c2d49c256` | MIT | 10.5.0 | https://registry.npmjs.org/@stripe/stripe-js/-/stripe-js-10.5.0.tgz#package/dist/index.js |
| `npm/@stripe/stripe-js/10.5.0/dist/pure.js` | web | js | 7,574 | `6f675e30945a14aeb017272418080ee036d1f2ba2259355dd26bb0c85cd04763` | MIT | 10.5.0 | https://registry.npmjs.org/@stripe/stripe-js/-/stripe-js-10.5.0.tgz#package/dist/pure.js |

### npm-@supabase/supabase-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@supabase/supabase-js/2.120.0/dist/tracing.mjs` | web | js | 2,078 | `82a18ed55970c9a13237b778336376d93b484b1ae4b77547e3da42aef16f301b` | MIT | 2.120.0 | https://registry.npmjs.org/@supabase/supabase-js/-/supabase-js-2.120.0.tgz#package/dist/tracing.mjs |
| `npm/@supabase/supabase-js/2.120.0/dist/tracing.mjs.map` | web | sourcemap | 2,891 | `eec95ae30a4a466ab4e31be053b2745ba3c7ec7dbc08f1704b9fc4851cb6e4f5` | MIT | 2.120.0 | https://registry.npmjs.org/@supabase/supabase-js/-/supabase-js-2.120.0.tgz#package/dist/tracing.mjs.map |
| `npm/@supabase/supabase-js/2.120.0/dist/tracingRegistry.mjs` | web | js | 694 | `1682402eb4078c171f9b70e9a8e52c17eeefee593d94b167059c354ba74eac8f` | MIT | 2.120.0 | https://registry.npmjs.org/@supabase/supabase-js/-/supabase-js-2.120.0.tgz#package/dist/tracingRegistry.mjs |

### npm-@svgdotjs/svg.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@svgdotjs/svg.js/3.2.9/dist/svg.esm.js.map` | web | sourcemap | 395,207 | `76b78673a97affb44421333c707ddd1a824dc85688a4da77caeb3a64f545a0c1` | MIT | 3.2.9 | https://registry.npmjs.org/@svgdotjs/svg.js/-/svg.js-3.2.9.tgz#package/dist/svg.esm.js.map |
| `npm/@svgdotjs/svg.js/3.2.9/dist/svg.js` | web | js | 187,422 | `91a2959944ba716ee5d71043d76c7e8a71dbc8506955cc4b42041144959f59e4` | MIT | 3.2.9 | https://registry.npmjs.org/@svgdotjs/svg.js/-/svg.js-3.2.9.tgz#package/dist/svg.js |
| `npm/@svgdotjs/svg.js/3.2.9/dist/svg.node.cjs` | web | js | 141,058 | `902a85174d386df62f1735eb409c4bbf726da88a4737094b082bf73c08bbb8cb` | MIT | 3.2.9 | https://registry.npmjs.org/@svgdotjs/svg.js/-/svg.js-3.2.9.tgz#package/dist/svg.node.cjs |

### npm-@swc/wasm-web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@swc/wasm-web/1.16.30/wasm.js` | web | js | 26,727 | `4e234f0369c965c6e00bf01bcac0a2afff5034fa568af88e60d0595189f3f889` | Apache-2.0 | 1.16.30 | https://registry.npmjs.org/@swc/wasm-web/-/wasm-web-1.16.30.tgz#package/wasm.js |

### npm-@tabler/icons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@tabler/icons/3.58.0/icons.json` | web | json | 2,191,214 | `2f7d3e0394f725228545fedae2a0f12ec27464a44208b17d27c5760140d23177` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons.json |
| `npm/@tabler/icons/3.58.0/icons/filled/square-rounded-letter-g.svg` | web | svg | 649 | `427bd2f31a68966ffc458ee37a2896ded094e61f42b848e423718b6ad128509f` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/filled/square-rounded-letter-g.svg |
| `npm/@tabler/icons/3.58.0/icons/outline/cash-x.svg` | web | svg | 690 | `3d404da4fa5bff1f344a34f3453ad1d0109df5b7eb516e284b1eaa84bb1c6867` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/outline/cash-x.svg |
| `npm/@tabler/icons/3.58.0/icons/outline/file-symlink.svg` | web | svg | 515 | `1cea374c841aad8bde1b3de83168783c42475d583203c2ae9c453978491835ab` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/outline/file-symlink.svg |
| `npm/@tabler/icons/3.58.0/icons/outline/flame.svg` | web | svg | 591 | `79132f59cc962ad34e7cc863def86b8b1e425058dc80dd10dd231b2c02379b5e` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/outline/flame.svg |
| `npm/@tabler/icons/3.58.0/icons/outline/hexagonal-pyramid.svg` | web | svg | 630 | `989a7a6e509c33be9a8bbc6ae3bf4b6ad3fa6fccbadffef8a44effaf91fd632e` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/outline/hexagonal-pyramid.svg |
| `npm/@tabler/icons/3.58.0/icons/outline/number-85-small.svg` | web | svg | 579 | `71b96531fb6e8d2a8fccdfe1a2e867bc1cffc7220b49819137b70b5eed247a09` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/outline/number-85-small.svg |
| `npm/@tabler/icons/3.58.0/icons/outline/vaccine-off.svg` | web | svg | 569 | `55f2219226296b58dc8b26fd907ba10673d602ae16b841e1b341d2d4d0377809` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/icons/outline/vaccine-off.svg |
| `npm/@tabler/icons/3.58.0/tabler-nodes-filled.json` | web | json | 736,725 | `f9ae05ab642643c7ba27301903baa263efde7363682c80afdeb5c34b9c858572` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/tabler-nodes-filled.json |
| `npm/@tabler/icons/3.58.0/tabler-nodes-outline.json` | web | json | 2,407,703 | `09f1127d2e00e3e60e4de9fea379961fc06316d3a74b20299650e00b65079695` | MIT | 3.58.0 | https://registry.npmjs.org/@tabler/icons/-/icons-3.58.0.tgz#package/tabler-nodes-outline.json |

### npm-@tensorflow/tfjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@tensorflow/tfjs/4.22.0/.rollup.cache/tmp/tfjs-publish/tfjs/dist/index.js` | web | js | 2,072 | `7e7b63285188c9ef107515e13563f7291f88877fe1a1391cd7234e14acc84b5a` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/.rollup.cache/tmp/tfjs-publish/tfjs/dist/index.js |
| `npm/@tensorflow/tfjs/4.22.0/dist/tf.es2017.js` | web | js | 4,421,105 | `dfbfe4d7e4026c95163eef37f1abe4da4915a40979ac8029683e854470161842` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/dist/tf.es2017.js |
| `npm/@tensorflow/tfjs/4.22.0/dist/tf.es2017.min.js.html` | web | html | 762,685 | `744921ce10218245619553e03bb432547838d5b760d71c890d3cae0ab397e001` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/dist/tf.es2017.min.js.html |
| `npm/@tensorflow/tfjs/4.22.0/dist/tf.fesm.min.js.html` | web | html | 760,087 | `d6f979276df418e0250bb8acc5fde6f5b1dc500801af88eaed29a53f9a63d0eb` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/dist/tf.fesm.min.js.html |
| `npm/@tensorflow/tfjs/4.22.0/dist/tf.min.js.html` | web | html | 1,167,707 | `bc54d1c487b2fc335026a042244a384d1142ddcc7a6d3c78a402d2ef4ac4b7e5` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/dist/tf.min.js.html |
| `npm/@tensorflow/tfjs/4.22.0/dist/tools/custom_module/cli.js.map` | web | sourcemap | 2,855 | `f009949bc921c22344cff8f642c8feac4d9680afc7e159fbdd3c58fdc8a68dff` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/dist/tools/custom_module/cli.js.map |
| `npm/@tensorflow/tfjs/4.22.0/dist/tools/custom_module/custom_module.js` | web | js | 4,877 | `2ec82d45423c82bb4b87bd7e60a2ec0532ac630a9bf53c2e0b0ac3f1f883671c` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs/-/tfjs-4.22.0.tgz#package/dist/tools/custom_module/custom_module.js |

### npm-@tensorflow/tfjs-backend-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@tensorflow/tfjs-backend-wasm/4.22.0/dist/kernels/Atan2.js` | web | js | 2,661 | `9dc5af2a6b193c47b09f340aa409da935d5bb2f596cd64493ea8d65296f402d5` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-backend-wasm/-/tfjs-backend-wasm-4.22.0.tgz#package/dist/kernels/Atan2.js |
| `npm/@tensorflow/tfjs-backend-wasm/4.22.0/dist/kernels/LeakyRelu.js` | web | js | 5,970 | `4a504f97c43159b720de5d6bb2e1668b6f5f4bfd1a3db7ca562d23e45a7402fe` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-backend-wasm/-/tfjs-backend-wasm-4.22.0.tgz#package/dist/kernels/LeakyRelu.js |
| `npm/@tensorflow/tfjs-backend-wasm/4.22.0/dist/tfjs-backend-wasm-simd.wasm` | web | wasm | 424,594 | `77ebb28a6d34f371dbbf2086b7f2de8994acd8ea5a3cf1fa24d2c26c840cac7b` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-backend-wasm/-/tfjs-backend-wasm-4.22.0.tgz#package/dist/tfjs-backend-wasm-simd.wasm |
| `npm/@tensorflow/tfjs-backend-wasm/4.22.0/dist/tfjs-backend-wasm-threaded-simd.wasm` | web | wasm | 435,643 | `c052228d4bef185c27bbe59a9e029570c78bbb9f08b3cb46b597851650373de2` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-backend-wasm/-/tfjs-backend-wasm-4.22.0.tgz#package/dist/tfjs-backend-wasm-threaded-simd.wasm |
| `npm/@tensorflow/tfjs-backend-wasm/4.22.0/dist/tfjs-backend-wasm.wasm` | web | wasm | 311,123 | `70a5d516060464e5269f01c74bac1772d6b8ab6cb612acf16b5cdaf61f78d892` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-backend-wasm/-/tfjs-backend-wasm-4.22.0.tgz#package/dist/tfjs-backend-wasm.wasm |

### npm-@tensorflow/tfjs-core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@tensorflow/tfjs-core/4.22.0/dist/gradients/AddN_grad.js` | web | js | 3,328 | `6133b1bd20e691bccad54a2dcd0ededd12f10221feafad5f53dafaff21642972` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-core/-/tfjs-core-4.22.0.tgz#package/dist/gradients/AddN_grad.js |
| `npm/@tensorflow/tfjs-core/4.22.0/dist/gradients/Reciprocal_grad.js` | web | js | 3,602 | `5d7f9ace0eb3e7499431d39b9e911d1f239623d16edb8377a7f87fdf8d154295` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-core/-/tfjs-core-4.22.0.tgz#package/dist/gradients/Reciprocal_grad.js |
| `npm/@tensorflow/tfjs-core/4.22.0/dist/ops/softplus_test.js` | web | js | 20,135 | `c05733f0c881f67e36c2feef4c0ee9038c89a3a4fdeabd8eac74e77c8676bebd` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-core/-/tfjs-core-4.22.0.tgz#package/dist/ops/softplus_test.js |
| `npm/@tensorflow/tfjs-core/4.22.0/dist/tf-core.es2017.js.map` | web | sourcemap | 2,045,154 | `d752ee3fae2787a7498773b97c75da06d729362b0242c386b7a9a26ae368fc24` | Apache-2.0 | 4.22.0 | https://registry.npmjs.org/@tensorflow/tfjs-core/-/tfjs-core-4.22.0.tgz#package/dist/tf-core.es2017.js.map |

### npm-@vue/compiler-sfc

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@vue/compiler-sfc/3.5.47/dist/compiler-sfc.cjs.js` | web | js | 935,908 | `3549f6472cd03ee9e11dbbcb25a6f50714772502461d9c461a4a34805efd0247` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/compiler-sfc/-/compiler-sfc-3.5.47.tgz#package/dist/compiler-sfc.cjs.js |
| `npm/@vue/compiler-sfc/3.5.47/dist/compiler-sfc.d.ts` | web | source | 16,718 | `53e20e8909d20265d69643189a0ab49cf6da081bac8e340d46a4bd88de769c91` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/compiler-sfc/-/compiler-sfc-3.5.47.tgz#package/dist/compiler-sfc.d.ts |
| `npm/@vue/compiler-sfc/3.5.47/dist/compiler-sfc.esm-browser.js` | web | js | 1,768,091 | `4c5b0967543aec21151fab4cb6fffe62a6e757f4ae742efffc68750fc60f62e7` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/compiler-sfc/-/compiler-sfc-3.5.47.tgz#package/dist/compiler-sfc.esm-browser.js |

### npm-@vue/reactivity

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@vue/reactivity/3.5.47/dist/reactivity.cjs.js` | web | js | 56,246 | `a77d6381cb5ecc48c0160c5d000ca05e67403fe3f01391007f2f9d9c8e3c502f` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/reactivity/-/reactivity-3.5.47.tgz#package/dist/reactivity.cjs.js |
| `npm/@vue/reactivity/3.5.47/dist/reactivity.d.ts` | web | source | 27,457 | `d64542dac60ff49d4926903a900d4cdb05e0d44ba570da5e91c951b96041e42b` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/reactivity/-/reactivity-3.5.47.tgz#package/dist/reactivity.d.ts |
| `npm/@vue/reactivity/3.5.47/dist/reactivity.esm-browser.prod.js` | web | js | 20,430 | `68db70c773660ed657aa1753acaf4dce0b1c71a167ef0906c110f7228e29362b` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/reactivity/-/reactivity-3.5.47.tgz#package/dist/reactivity.esm-browser.prod.js |
| `npm/@vue/reactivity/3.5.47/dist/reactivity.global.js` | web | js | 62,039 | `953466e5fc67ebfd07c849feaa6941411a0335dff45fcc7169e4d3cc8d7f7e72` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/reactivity/-/reactivity-3.5.47.tgz#package/dist/reactivity.global.js |

### npm-@vue/runtime-dom

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@vue/runtime-dom/3.5.47/dist/runtime-dom.cjs.prod.js` | web | js | 59,019 | `1747c7e40b67bbedc7c297555ea1818f37bfb717118a38ffc16f918b3b3b7476` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/runtime-dom/-/runtime-dom-3.5.47.tgz#package/dist/runtime-dom.cjs.prod.js |
| `npm/@vue/runtime-dom/3.5.47/dist/runtime-dom.d.ts` | web | source | 58,175 | `81ddd3d77908712fef00f54ec226aba663e583901ad62449a8b0194c1457467b` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/runtime-dom/-/runtime-dom-3.5.47.tgz#package/dist/runtime-dom.d.ts |
| `npm/@vue/runtime-dom/3.5.47/dist/runtime-dom.global.js` | web | js | 437,847 | `bf287c65edcbcca9c57f5791d3185c8094f66aa2d9828d7133d5c798ff06ebd8` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/runtime-dom/-/runtime-dom-3.5.47.tgz#package/dist/runtime-dom.global.js |
| `npm/@vue/runtime-dom/3.5.47/dist/runtime-dom.global.prod.js` | web | js | 115,360 | `092b13879b28f44f3def5208ccc4f0b2c4b8bbebd5867140c306108fcadc48f6` | MIT | 3.5.47 | https://registry.npmjs.org/@vue/runtime-dom/-/runtime-dom-3.5.47.tgz#package/dist/runtime-dom.global.prod.js |

### npm-@wasm-audio-decoders/flac

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@wasm-audio-decoders/flac/0.2.12/dist/flac-decoder.min.js` | web | js | 69,049 | `b89bef2ccbcd7fa95f1bf8ff39f6c60c713398dfb2594a60999c3eb23f195646` | MIT | 0.2.12 | https://registry.npmjs.org/@wasm-audio-decoders/flac/-/flac-0.2.12.tgz#package/dist/flac-decoder.min.js |
| `npm/@wasm-audio-decoders/flac/0.2.12/src/EmscriptenWasm.js` | web | js | 41,784 | `5849d2e8b960d9c72289f862d5ec431b84673e32eb6773369bd9b77beea64f80` | MIT | 0.2.12 | https://registry.npmjs.org/@wasm-audio-decoders/flac/-/flac-0.2.12.tgz#package/src/EmscriptenWasm.js |

### npm-@wasmer/sdk

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/@wasmer/sdk/0.19.1/dist/capi-worker-bridge.js` | web | js | 4,303 | `fabe7fa99b107fcd08e14076ca2be50fc45ea73816fc15c96b13766e4eea260d` | SEE LICENSE IN LICENSE | 0.19.1 | https://registry.npmjs.org/@wasmer/sdk/-/sdk-0.19.1.tgz#package/dist/capi-worker-bridge.js |
| `npm/@wasmer/sdk/0.19.1/dist/node-compat.js` | web | js | 4,935 | `0bf9edddb8416667f55235ad51b2c12a5f96341ae53930e8548b8e0d47bc3928` | SEE LICENSE IN LICENSE | 0.19.1 | https://registry.npmjs.org/@wasmer/sdk/-/sdk-0.19.1.tgz#package/dist/node-compat.js |
| `npm/@wasmer/sdk/0.19.1/pkg/wasmer_sdk_js_bg.wasm` | web | wasm | 4,828,234 | `4935fe09e581c3c6d4da4e547125d828ba4bcfb7a9587da1b86f2f9e5ba1a9d4` | SEE LICENSE IN LICENSE | 0.19.1 | https://registry.npmjs.org/@wasmer/sdk/-/sdk-0.19.1.tgz#package/pkg/wasmer_sdk_js_bg.wasm |

### npm-ace-builds

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ace-builds/1.45.2/css/main-10.svg` | web | svg | 1,271 | `8aa7e401f5186e00fab6568e73bf60672d35a01662846cfba3a8c3bb7aad13f9` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/css/main-10.svg |
| `npm/ace-builds/1.45.2/css/main-11.svg` | web | svg | 2,627 | `968022dd259f4d77d4700c07cd7fdbe491c76b467aae3c474811b33d01ba6cf7` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/css/main-11.svg |
| `npm/ace-builds/1.45.2/css/main-6.svg` | web | svg | 672 | `aa91ed1aa6b222e26e112ec27cd743998e9e799e5e302725a05ca0787bd6889d` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/css/main-6.svg |
| `npm/ace-builds/1.45.2/css/theme/crimson_editor.css` | web | css | 2,829 | `5b696f464d3fefb52623a9101362d679da1cffdb1b6472859aef4a4220eed5ab` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/css/theme/crimson_editor.css |
| `npm/ace-builds/1.45.2/css/theme/nord_dark.css` | web | css | 2,093 | `2e4e92f17165fcbe5b69113fc02b249b9c5e421db2349ad026ac3c934a509f0e` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/css/theme/nord_dark.css |
| `npm/ace-builds/1.45.2/editor.html` | web | html | 804 | `1b53ce6b26b97904624282a52f227e525db6422b3b001f6a4500d5598ef13013` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/editor.html |
| `npm/ace-builds/1.45.2/src-min/mode-json.js` | web | js | 5,548 | `816362476a7cb347e422e03c8cb5c81918cce5de11ac4da7df1aec5b38cc8a31` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/src-min/mode-json.js |
| `npm/ace-builds/1.45.2/src/snippets/graphqlschema.js` | web | js | 1,267 | `ef85f7f6655dbd8775ba328e756458be1e20dfd0d62c04199f38b3ca48f7ec1a` | BSD-3-Clause | 1.45.2 | https://registry.npmjs.org/ace-builds/-/ace-builds-1.45.2.tgz#package/src/snippets/graphqlschema.js |

### npm-ag-grid-community

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/core-images/watermark.svg` | web | svg | 2,932 | `1cf047f2c2b82b0eb5cfb391e5d06b6453490def4361aa25ded95c5a0eb8e210` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/core-images/watermark.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/icon-set-alpine/excel.svg` | web | svg | 1,117 | `fc687518e6bc1b2a66353a7bd3659df894b0cf90648f841a68541433d33891a1` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/icon-set-alpine/excel.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/icon-set-balham/linked.svg` | web | svg | 1,167 | `d3ff21ec8aef1ae36f412adf26ec55b60283edcbd3a926521dcb8769769e0cc5` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/icon-set-balham/linked.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/icon-set-material/aasc.svg` | web | svg | 1,629 | `b95fb78df45988a48da9b0026a15a47c9480a9e63c4b6f25ec9bd9888e2d17ac` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/icon-set-material/aasc.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/icon-set-quartz-bold/column-arrow.svg` | web | svg | 779 | `8c13c4aa2281fcca9b5b254cd4d30755f50ea914c3da4ba8a33b2a99be9e696e` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/icon-set-quartz-bold/column-arrow.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/icon-set-quartz-regular/aasc.svg` | web | svg | 3,732 | `6527e189c7b6c4840d4e362516e35d57676e71e17de91ca7a2acf6bcd54f7528` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/icon-set-quartz-regular/aasc.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-files/icon-set-quartz-regular/filter-add.svg` | web | svg | 656 | `5630edef4bb23eb50e3ec74879f456f0f9e737d7be6229937f21599a775ef2c4` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-files/icon-set-quartz-regular/filter-add.svg |
| `npm/ag-grid-community/37.0.0/css/ag-grid-linked.css` | web | css | 525,774 | `1e01b950e72d7a9519f3d09849455d0292b0f0c05246741e931de7cd2a570df2` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid-linked.css |
| `npm/ag-grid-community/37.0.0/css/ag-grid.css` | web | css | 578,172 | `5002ccc46ad92f5993ad3a6f33cb8d671a723ff9a3f1a11319dcfa518f2cd231` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/ag-grid.css |
| `npm/ag-grid-community/37.0.0/css/icon-set-alpine.css` | web | css | 40,693 | `6f85a0a9817d73bfcbb7c832d56bad724c5c1e1d63170dc782351752ffbc6e4d` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/css/icon-set-alpine.css |
| `npm/ag-grid-community/37.0.0/dist/package/main.cjs.js` | web | js | 2,870,216 | `e3f0b859dcf7fabec482ce5d81ec22ed3af9452bd92b186fe4e05efc11308ebd` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/dist/package/main.cjs.js |
| `npm/ag-grid-community/37.0.0/dist/package/main.cjs.min.js` | web | js | 1,680,805 | `228f29e3a1d357ff5a2b2d185b79424a033914e1d470c3d71a027107655baff3` | MIT | 37.0.0 | https://registry.npmjs.org/ag-grid-community/-/ag-grid-community-37.0.0.tgz#package/dist/package/main.cjs.min.js |

### npm-ajv

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ajv/8.20.0/dist/compile/errors.js` | web | js | 5,771 | `53990f8f2cc05922bba410ae68231d3f869de4f8343277ede5b4834fa564c6c2` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/dist/compile/errors.js |
| `npm/ajv/8.20.0/dist/compile/validate/defaults.js` | web | js | 1,448 | `05721971df94faa57b09c8cfd60c2eef81b6d14910a7dea5f539d693a029c428` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/dist/compile/validate/defaults.js |
| `npm/ajv/8.20.0/dist/refs/json-schema-2019-09/schema.json` | web | json | 1,579 | `264720afa0dd61919e21bbe9bc1312121b70e43019ac696240e069adc72cce15` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/dist/refs/json-schema-2019-09/schema.json |
| `npm/ajv/8.20.0/dist/refs/json-schema-2020-12/schema.json` | web | json | 2,166 | `5333c7df76bceee098e865881d0808238dea836126c6c60b49299ec85c6c7a56` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/dist/refs/json-schema-2020-12/schema.json |
| `npm/ajv/8.20.0/dist/refs/json-schema-secure.json` | web | json | 2,521 | `b7840b4f1526eee47ac19780906a436d0c39df2aa3d505388caf18864085a421` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/dist/refs/json-schema-secure.json |
| `npm/ajv/8.20.0/dist/vocabularies/applicator/dependencies.js.map` | web | sourcemap | 3,172 | `58bd7453681e4e1f067f12ee46b0963fbb7b3dd91d5635146e892021541ea0af` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/dist/vocabularies/applicator/dependencies.js.map |
| `npm/ajv/8.20.0/lib/refs/json-schema-2020-12/meta/meta-data.json` | web | json | 758 | `eb008c756b29bdaa237c1f06d32ea4a21f6ef22148b03c6372cea5e4c0782273` | MIT | 8.20.0 | https://registry.npmjs.org/ajv/-/ajv-8.20.0.tgz#package/lib/refs/json-schema-2020-12/meta/meta-data.json |

### npm-alasql

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/alasql/4.23.5/dist/alasql.min.js` | web | js | 548,641 | `d447d629f86383cf6e35b4eb158d116177df21de538865396dfb1b622e609b54` | MIT | 4.23.5 | https://registry.npmjs.org/alasql/-/alasql-4.23.5.tgz#package/dist/alasql.min.js |
| `npm/alasql/4.23.5/modules/xlsx/dist/cpexcel.js` | web | js | 471,759 | `5f0cc8cc3c764e924a2877f32dcd93709756d0b6c26d2471bfd911ce6f8e81c2` | MIT | 4.23.5 | https://registry.npmjs.org/alasql/-/alasql-4.23.5.tgz#package/modules/xlsx/dist/cpexcel.js |
| `npm/alasql/4.23.5/modules/xlsx/dist/xlsx.core.min.map` | web | sourcemap | 737,777 | `fe461b67318b1c97abacd203fd7bbe999574e40041dd00d80fdf9bb84746b640` | MIT | 4.23.5 | https://registry.npmjs.org/alasql/-/alasql-4.23.5.tgz#package/modules/xlsx/dist/xlsx.core.min.map |
| `npm/alasql/4.23.5/modules/xlsx/package.ori.json` | web | json | 3,013 | `726c49164383daceeb6597e6ceff43e372a9e3677feff9b6fcb9b5b9b3e7c953` | MIT | 4.23.5 | https://registry.npmjs.org/alasql/-/alasql-4.23.5.tgz#package/modules/xlsx/package.ori.json |

### npm-alpinejs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/alpinejs/3.17.6/dist/module.cjs.js` | web | js | 184,571 | `0b66bba69355f44fe365b6affda51448336f044145c2f7e926891f37d2f1befc` | MIT | 3.17.6 | https://registry.npmjs.org/alpinejs/-/alpinejs-3.17.6.tgz#package/dist/module.cjs.js |
| `npm/alpinejs/3.17.6/dist/module.esm.js` | web | js | 128,395 | `7aa8d77da670a454739bb54ae76cf63e48507c7b76fd7aeba0eb6dd59f9b9938` | MIT | 3.17.6 | https://registry.npmjs.org/alpinejs/-/alpinejs-3.17.6.tgz#package/dist/module.esm.js |
| `npm/alpinejs/3.17.6/dist/module.esm.min.js` | web | js | 55,953 | `ec2e4887439badf9a5751fca8fa200253a3889cb4f0a76e0e5ee25aa1b887dac` | MIT | 3.17.6 | https://registry.npmjs.org/alpinejs/-/alpinejs-3.17.6.tgz#package/dist/module.esm.min.js |

### npm-animate.css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/animate.css/4.1.1/animate.compat.css` | web | css | 70,607 | `aeeea175effcca8b29d254064da115ea42299e782a4e49f83f6a82426678e943` | MIT | 4.1.1 | https://registry.npmjs.org/animate.css/-/animate.css-4.1.1.tgz#package/animate.compat.css |
| `npm/animate.css/4.1.1/source/attention_seekers/jello.css` | web | css | 616 | `3564c0cc820c5fa6708f94255c6724617d864a3a6856b77df7f906fc3969636e` | MIT | 4.1.1 | https://registry.npmjs.org/animate.css/-/animate.css-4.1.1.tgz#package/source/attention_seekers/jello.css |
| `npm/animate.css/4.1.1/source/flippers/flipInY.css` | web | css | 559 | `5147d14c8731b85d2d5c3bd84ec8295bbc5459d810842c132e86defc050937bf` | MIT | 4.1.1 | https://registry.npmjs.org/animate.css/-/animate.css-4.1.1.tgz#package/source/flippers/flipInY.css |

### npm-animejs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/animejs/5.0.1/dist/modules/adapters/three/helpers.js` | web | js | 8,673 | `c604e5e65f0a7e98fed55428050bbaebf613f152e10772f333a415af063596c4` | MIT | 5.0.1 | https://registry.npmjs.org/animejs/-/animejs-5.0.1.tgz#package/dist/modules/adapters/three/helpers.js |
| `npm/animejs/5.0.1/dist/modules/core/values.js` | web | js | 10,540 | `d16d3ac70a2849f2dfc2fa73f42bdff1ecbb79c24f74f96dee64076fcaa314d4` | MIT | 5.0.1 | https://registry.npmjs.org/animejs/-/animejs-5.0.1.tgz#package/dist/modules/core/values.js |
| `npm/animejs/5.0.1/dist/modules/utils/number.js` | web | js | 2,707 | `e60da76b1ba062fcc667b03abbea947a24f40f32ab8c694bf15da26bea8a5c49` | MIT | 5.0.1 | https://registry.npmjs.org/animejs/-/animejs-5.0.1.tgz#package/dist/modules/utils/number.js |

### npm-antd

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/antd/6.7.3/BUG_VERSIONS.json` | web | json | 4,393 | `1bc126627054f5776e74d09a53b08ed3f712a9949744cd734a96b5f1edf914d9` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/BUG_VERSIONS.json |
| `npm/antd/6.7.3/dist/antd.css` | web | css | 1,020,154 | `050a14992d80c68f6805559a5e2666ea7bb7a2d540cd317fc6a6d8446f9ccee4` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/dist/antd.css |
| `npm/antd/6.7.3/dist/reset.css` | web | css | 3,587 | `89ff6ee11a65c95b146579ba0168836d5b0e4e781ab88c0914da8e7628a3f023` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/dist/reset.css |
| `npm/antd/6.7.3/es/version/token.json` | web | json | 51,518 | `1d3eef2205c8be58e9b089f824136582215e390f46551294a9d369e0a1723fe3` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/es/version/token.json |
| `npm/antd/6.7.3/lib/button/IconWrapper.js` | web | js | 714 | `75b8525e58d8ace5e111dba806088e0e9e2dc55bb50447f7efc620b8045ce1f4` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/lib/button/IconWrapper.js |
| `npm/antd/6.7.3/lib/date-picker/locale/example.json` | web | json | 1,280 | `8a84e4a0a828184c1646c9ea95379001600dbf1f14f71899ad14d1acb9eb2db6` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/lib/date-picker/locale/example.json |
| `npm/antd/6.7.3/lib/modal/confirm.js` | web | js | 5,495 | `ebff3457b02b6f12d3aad4c30c344e1501dbd4052e2a7dbbb4d882078ba95bb6` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/lib/modal/confirm.js |
| `npm/antd/6.7.3/lib/version/token-meta.json` | web | json | 155,305 | `f4bc961cdd4281111bab313f232bbacf82a410ec74acdc2c0ae70f746c0f1aaa` | MIT | 6.7.3 | https://registry.npmjs.org/antd/-/antd-6.7.3.tgz#package/lib/version/token-meta.json |

### npm-aos

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/aos/2.3.4/demo/async.html` | web | html | 979 | `a874c8cf091a842bd010e28e089d9c60e3b5ca2f8563b3b7003a5edc22a409ea` | MIT | 2.3.4 | https://registry.npmjs.org/aos/-/aos-2.3.4.tgz#package/demo/async.html |
| `npm/aos/2.3.4/demo/css/styles.css` | web | css | 527 | `a38eb5e0e2d99dbf10f981dcfc009d0dca31ad560c39ae2133bd566bfd2f6b35` | MIT | 2.3.4 | https://registry.npmjs.org/aos/-/aos-2.3.4.tgz#package/demo/css/styles.css |
| `npm/aos/2.3.4/demo/simple.html` | web | html | 5,830 | `2d3168f196ecf54c47c5d15498861c83dd3f09286792f8c452febb6c9754eae2` | MIT | 2.3.4 | https://registry.npmjs.org/aos/-/aos-2.3.4.tgz#package/demo/simple.html |
| `npm/aos/2.3.4/dist/aos.css` | web | css | 26,053 | `1aa8845fd06e475aefe733d4e55b36a92fcd487975049c8172341827ac9cc03e` | MIT | 2.3.4 | https://registry.npmjs.org/aos/-/aos-2.3.4.tgz#package/dist/aos.css |
| `npm/aos/2.3.4/dist/aos.js` | web | js | 14,690 | `a5005b2e414770fd5ccb40bc221a12771966d02b5c1f9c89da48bd8e3811d377` | MIT | 2.3.4 | https://registry.npmjs.org/aos/-/aos-2.3.4.tgz#package/dist/aos.js |
| `npm/aos/2.3.4/src/js/aos.js` | web | js | 5,323 | `a57601e738f0cf0d931931da4e165439689550be7e7d7400cb4687ed7ca71403` | MIT | 2.3.4 | https://registry.npmjs.org/aos/-/aos-2.3.4.tgz#package/src/js/aos.js |

### npm-apexcharts

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/apexcharts/8.10.1/dist/apexcharts-ignite-ui.css` | web | css | 6,605 | `9ad21c71b9ef73ccc618e1826cf0ebbc4f9a54db0f4c033b0805f0adf3f04ec9` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/apexcharts-ignite-ui.css |
| `npm/apexcharts/8.10.1/dist/apexcharts.css` | web | css | 53,815 | `429be1ee92dbccfd2e1515e09263bb0879c2db9a368d212aad69e0cee5435402` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/apexcharts.css |
| `npm/apexcharts/8.10.1/dist/locales/it.json` | web | json | 1,437 | `e08d15798cf55a61ea6ac383f437c2be29f750a33d09f50afe68fa1550435c21` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/locales/it.json |
| `npm/apexcharts/8.10.1/dist/locales/ka.json` | web | json | 2,365 | `1321fd5eefef5e61607f1cd93b7c486e0564bfc3415d45453ddd753c0c533d88` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/locales/ka.json |
| `npm/apexcharts/8.10.1/dist/locales/sq.json` | web | json | 1,453 | `efcb85318dbba7aaaee80a5aaac4a40ff1141874c43ae55e176e6d5ba2995212` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/locales/sq.json |
| `npm/apexcharts/8.10.1/dist/radar.js` | web | js | 13,426 | `6fae1b3a388daeed498f8ceab0a082d57e1e88df987667c5df267decada2bb46` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/radar.js |
| `npm/apexcharts/8.10.1/dist/rangeArea.common.js` | web | js | 36,438 | `ad098e35f5e792f6a024f7e4cf72d91fef6ca45ddb4f3eb6c0358dfd7f358c82` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/dist/rangeArea.common.js |
| `npm/apexcharts/8.10.1/src/assets/apexcharts-legend.css` | web | css | 2,090 | `7095018503c45be3bbf8f0195078b09b5f8e764983d1b58c52afe49cd4065a69` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/src/assets/apexcharts-legend.css |
| `npm/apexcharts/8.10.1/src/assets/ico-zoom-out.svg` | web | svg | 600 | `e1028d5eb7118c22c3a77d1d9b8a426303290ff446fdc9bc494ec8c209341c82` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/src/assets/ico-zoom-out.svg |
| `npm/apexcharts/8.10.1/src/locales/ms.json` | web | json | 1,870 | `4cdaeaabcc48a243247334b35bb27be31943954722c973881f790990ccfe589f` | SEE LICENSE IN LICENSE.md | 8.10.1 | https://registry.npmjs.org/apexcharts/-/apexcharts-8.10.1.tgz#package/src/locales/ms.json |

### npm-argon2-browser

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/argon2-browser/1.18.0/dist/argon2-simd.wasm` | web | wasm | 26,176 | `b1a948019a8f4a798401f3f6abc669d8ed5b2ffb3f6b59d08b7f74b6834f8620` | MIT | 1.18.0 | https://registry.npmjs.org/argon2-browser/-/argon2-browser-1.18.0.tgz#package/dist/argon2-simd.wasm |
| `npm/argon2-browser/1.18.0/dist/argon2.js` | web | js | 14,215 | `cdb6ef704dbc287ffa0056376d9af297c8691ddeb985f9137b96fc9b0ddea8b0` | MIT | 1.18.0 | https://registry.npmjs.org/argon2-browser/-/argon2-browser-1.18.0.tgz#package/dist/argon2.js |
| `npm/argon2-browser/1.18.0/dist/argon2.wasm` | web | wasm | 25,725 | `0c2149886c13e4eae4a6ca25ee71d47423c5c8740a874cf04ff816d1b2c901d7` | MIT | 1.18.0 | https://registry.npmjs.org/argon2-browser/-/argon2-browser-1.18.0.tgz#package/dist/argon2.wasm |
| `npm/argon2-browser/1.18.0/lib/argon2.js` | web | js | 11,835 | `ecfe330a8f3c6d491b92197391088f117ab13ad13c784cb01235a1afb5757a3b` | MIT | 1.18.0 | https://registry.npmjs.org/argon2-browser/-/argon2-browser-1.18.0.tgz#package/lib/argon2.js |

### npm-async

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/async/3.2.6/dist/async.min.js` | web | js | 21,804 | `b83cd6b669b52bf5c137cd4db0a437771a74285de3cfb5cf3bc1775800345a18` | MIT | 3.2.6 | https://registry.npmjs.org/async/-/async-3.2.6.tgz#package/dist/async.min.js |
| `npm/async/3.2.6/dist/async.mjs` | web | js | 200,300 | `b16dfa501a9e86dc70b008f6268753c7c78a3ca1f93531deb93a6a81648809e2` | MIT | 3.2.6 | https://registry.npmjs.org/async/-/async-3.2.6.tgz#package/dist/async.mjs |

### npm-aws-sdk

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/aws-sdk/2.1693.0/lib/browser_loader.js` | web | js | 1,117 | `4b57780853508aa64f71182553dbefaa37c20cf53fb3015025aad2b55e4aeea6` | Apache-2.0 | 2.1693.0 | https://registry.npmjs.org/aws-sdk/-/aws-sdk-2.1693.0.tgz#package/lib/browser_loader.js |
| `npm/aws-sdk/2.1693.0/lib/credentials.js` | web | js | 9,791 | `b2059f3af0678b0a25a492bcb61d505c6f35a296a2af85d9faede7a72161222e` | Apache-2.0 | 2.1693.0 | https://registry.npmjs.org/aws-sdk/-/aws-sdk-2.1693.0.tgz#package/lib/credentials.js |
| `npm/aws-sdk/2.1693.0/lib/region_config_data.json` | web | json | 10,609 | `1eb1045a5058aff37b47d130c3972565626d07005c8c58bcf243ad39b8b8278a` | Apache-2.0 | 2.1693.0 | https://registry.npmjs.org/aws-sdk/-/aws-sdk-2.1693.0.tgz#package/lib/region_config_data.json |
| `npm/aws-sdk/2.1693.0/scripts/lib/extra-2018-08-02.normal.json` | web | json | 4,542 | `c14aba736e7a2ec391a6aa05dad5b5265660c6c732e89a39d67772633292bdf7` | Apache-2.0 | 2.1693.0 | https://registry.npmjs.org/aws-sdk/-/aws-sdk-2.1693.0.tgz#package/scripts/lib/extra-2018-08-02.normal.json |
| `npm/aws-sdk/2.1693.0/scripts/lib/foo-2018-03-30.normal.json` | web | json | 3,395 | `90d52d046a8307f0f91a8db886ffd249150bda30eb716067f809c15f7f7ece8a` | Apache-2.0 | 2.1693.0 | https://registry.npmjs.org/aws-sdk/-/aws-sdk-2.1693.0.tgz#package/scripts/lib/foo-2018-03-30.normal.json |
| `npm/aws-sdk/2.1693.0/scripts/lib/ts-customizations.json` | web | json | 1,234 | `b665f5ce93d1de89996599e767206abd38f6d0d4902cb3f8134955eb28d6a3d9` | Apache-2.0 | 2.1693.0 | https://registry.npmjs.org/aws-sdk/-/aws-sdk-2.1693.0.tgz#package/scripts/lib/ts-customizations.json |

### npm-axios

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/axios/1.22.0/dist/esm/axios.min.js.map` | web | sourcemap | 303,176 | `88f2f79c55933bc91686d3dae0eec88fcbecadbed595de26023f3aeca4445878` | MIT | 1.22.0 | https://registry.npmjs.org/axios/-/axios-1.22.0.tgz#package/dist/esm/axios.min.js.map |
| `npm/axios/1.22.0/index.d.cts` | web | source | 25,594 | `fd959df709e7e03f247626451fb2a62a45c14367ec770c0c3625b519fd0012e4` | MIT | 1.22.0 | https://registry.npmjs.org/axios/-/axios-1.22.0.tgz#package/index.d.cts |
| `npm/axios/1.22.0/lib/adapters/adapters.js` | web | js | 4,046 | `a9715956632fbeca6b5918db0c0bf010a7ed032ebe206ac507928fc78c2250e9` | MIT | 1.22.0 | https://registry.npmjs.org/axios/-/axios-1.22.0.tgz#package/lib/adapters/adapters.js |
| `npm/axios/1.22.0/lib/core/AxiosError.js` | web | js | 9,283 | `a5976f808c56077141697d3f3b9e64a3b493844d7206bc9f31adf7a58473388b` | MIT | 1.22.0 | https://registry.npmjs.org/axios/-/axios-1.22.0.tgz#package/lib/core/AxiosError.js |
| `npm/axios/1.22.0/lib/helpers/shouldBypassProxy.js` | web | js | 14,665 | `a0372c01940ba5b4902691f26e96a9ded5c5176727c6ec0c7b3bfe2c058ddd1a` | MIT | 1.22.0 | https://registry.npmjs.org/axios/-/axios-1.22.0.tgz#package/lib/helpers/shouldBypassProxy.js |

### npm-backbone

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/backbone/1.6.1/backbone-min.js` | web | js | 25,690 | `2d42cb138dcf8277903341663010cff4f56da441c6adaf8aa76c0b58579ec4e7` | MIT | 1.6.1 | https://registry.npmjs.org/backbone/-/backbone-1.6.1.tgz#package/backbone-min.js |
| `npm/backbone/1.6.1/backbone-min.js.map` | web | sourcemap | 37,563 | `611f319f14628fe4a71f5732c67f0824e9f6a5e88b634b3173c0253352f65a02` | MIT | 1.6.1 | https://registry.npmjs.org/backbone/-/backbone-1.6.1.tgz#package/backbone-min.js.map |
| `npm/backbone/1.6.1/backbone.js` | web | js | 80,436 | `843bd01aa3944ef9e3f426f35cf6fa46f4a55985bf9af23a2d01b3d447ed4121` | MIT | 1.6.1 | https://registry.npmjs.org/backbone/-/backbone-1.6.1.tgz#package/backbone.js |
| `npm/backbone/1.6.1/debug-info.js` | web | js | 1,862 | `5d9b0f658306d1623a13621488a88d19d262c8caa31eb6692fbdce547b050402` | MIT | 1.6.1 | https://registry.npmjs.org/backbone/-/backbone-1.6.1.tgz#package/debug-info.js |

### npm-basscss

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/basscss/8.1.0/css/basscss-important.min.css` | web | css | 44,190 | `92386a1517c5f9f5d61cee06c2402701abd2b8609d10ef8bcaedcc5b486fa61e` | MIT | 8.1.0 | https://registry.npmjs.org/basscss/-/basscss-8.1.0.tgz#package/css/basscss-important.min.css |
| `npm/basscss/8.1.0/css/basscss.css` | web | css | 13,481 | `e211b3f765223cc1bc01d79b5e3407ee1e6ef4aaa34d6cf8945441f669ffac82` | MIT | 8.1.0 | https://registry.npmjs.org/basscss/-/basscss-8.1.0.tgz#package/css/basscss.css |
| `npm/basscss/8.1.0/css/basscss.min.css` | web | css | 11,326 | `eb5a43f4d9d87d6161ae0c5842ac28415b02700179fe650d768067d788270342` | MIT | 8.1.0 | https://registry.npmjs.org/basscss/-/basscss-8.1.0.tgz#package/css/basscss.min.css |

### npm-billboard.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/billboard.js/4.1.5/dist/plugin/billboardjs-plugin-tableview.js` | web | js | 29,663 | `b59d54021bbdf30abb16d531ab1347cec3ecfc7057f333a76c50eed6291b1c4e` | MIT | 4.1.5 | https://registry.npmjs.org/billboard.js/-/billboard.js-4.1.5.tgz#package/dist/plugin/billboardjs-plugin-tableview.js |
| `npm/billboard.js/4.1.5/dist/plugin/pkgd/billboardjs-plugin-tableview.pkgd.min.js` | web | js | 254,043 | `6952b27a55b28000d01329260386f9dfff94591e5defaae8fdab1fe9accddf08` | MIT | 4.1.5 | https://registry.npmjs.org/billboard.js/-/billboard.js-4.1.5.tgz#package/dist/plugin/pkgd/billboardjs-plugin-tableview.pkgd.min.js |
| `npm/billboard.js/4.1.5/dist/theme/dark.css` | web | css | 7,989 | `135004b5bec3abed5401494e84d359b4315109b69c71be28dd877b2d23f3749d` | MIT | 4.1.5 | https://registry.npmjs.org/billboard.js/-/billboard.js-4.1.5.tgz#package/dist/theme/dark.css |
| `npm/billboard.js/4.1.5/dist/theme/datalab.min.css` | web | css | 6,185 | `3607a1228714b3e8a6e861e6a5c142537981306eca4b8575e9f1d0068fd33689` | MIT | 4.1.5 | https://registry.npmjs.org/billboard.js/-/billboard.js-4.1.5.tgz#package/dist/theme/datalab.min.css |
| `npm/billboard.js/4.1.5/dist/theme/graph.min.css` | web | css | 6,500 | `6e65826cba39a41a4cd8f6579b6c471b325683fdb74c155cf022b13db8e55be8` | MIT | 4.1.5 | https://registry.npmjs.org/billboard.js/-/billboard.js-4.1.5.tgz#package/dist/theme/graph.min.css |

### npm-bluebird

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/bluebird/3.7.2/js/browser/bluebird.core.js` | web | js | 123,379 | `76a26146580122f106508e66d178c25c589e7f1a7ecfc096f9a9bd7c8a8cae09` | MIT | 3.7.2 | https://registry.npmjs.org/bluebird/-/bluebird-3.7.2.tgz#package/js/browser/bluebird.core.js |
| `npm/bluebird/3.7.2/js/browser/bluebird.min.js` | web | js | 81,530 | `bd5da4364c94b11a9e56f0d0388439082ef6d3b29c15255ac17bad40abe0c248` | MIT | 3.7.2 | https://registry.npmjs.org/bluebird/-/bluebird-3.7.2.tgz#package/js/browser/bluebird.min.js |

### npm-bootstrap

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/bootstrap/5.3.9/dist/css/bootstrap-grid.min.css` | web | css | 51,789 | `21566f5e8bae9539f7711d9708bfc0217f3e8493bddee57a80317e67506cd028` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/dist/css/bootstrap-grid.min.css |
| `npm/bootstrap/5.3.9/dist/css/bootstrap-grid.rtl.css` | web | css | 70,397 | `0894cae401bdbf33ff5abfe9fd0ef44a20821536cb841fb379ec40a65a1559bf` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/dist/css/bootstrap-grid.rtl.css |
| `npm/bootstrap/5.3.9/dist/css/bootstrap-reboot.rtl.css` | web | css | 12,155 | `68e6208c16fb7b3ef8169399ba2efd616d3e9fe6b7760c459809066d4c11acdd` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/dist/css/bootstrap-reboot.rtl.css |
| `npm/bootstrap/5.3.9/dist/js/bootstrap.bundle.js.map` | web | sourcemap | 432,306 | `0fd9ebf521c0e6540096e669048d2f862e39e8e3b82bee88b81db312b144573b` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/dist/js/bootstrap.bundle.js.map |
| `npm/bootstrap/5.3.9/js/dist/util/component-functions.js` | web | js | 2,050 | `b1b07e7df70bb6c0dffab037c0859abb5008c24c6cafe3327c266a0ffd9e2121` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/js/dist/util/component-functions.js |
| `npm/bootstrap/5.3.9/js/dist/util/focustrap.js` | web | js | 3,464 | `ea7f3816f177459fb29629f2d81160a4e38aca785910581cce0db7fd60649287` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/js/dist/util/focustrap.js |
| `npm/bootstrap/5.3.9/js/dist/util/template-factory.js` | web | js | 4,695 | `27fdd99f9a20a778b622e0337d2ed2804f6822141e7453d94d41718ab8c74210` | MIT | 5.3.9 | https://registry.npmjs.org/bootstrap/-/bootstrap-5.3.9.tgz#package/js/dist/util/template-factory.js |

### npm-bootstrap-icons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/bootstrap-icons/1.13.2/font/bootstrap-icons.css` | web | css | 99,556 | `60da58893ec6f16edabdac4f79a10dd73151010407782e90236286db0ee71992` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/font/bootstrap-icons.css |
| `npm/bootstrap-icons/1.13.2/font/bootstrap-icons.json` | web | json | 53,043 | `1c9de1e3aaaa1bba5967bac7eada79475082dd86b4a41955e58d3c2569b23cf0` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/font/bootstrap-icons.json |
| `npm/bootstrap-icons/1.13.2/font/bootstrap-icons.min.css` | web | css | 87,008 | `79c99c1a1e0e937f808a58165728b7ed00800f02ef5efcfcd10dfe71464e675d` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/font/bootstrap-icons.min.css |
| `npm/bootstrap-icons/1.13.2/icons/at.svg` | web | svg | 786 | `3dfc674eecf0b2e098261fc2a957cb9fac3f54b364356c5eeec759eec6549f2e` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/at.svg |
| `npm/bootstrap-icons/1.13.2/icons/building-fill-up.svg` | web | svg | 1,161 | `29181980ab1a744df4b45011321dded4ddc95e29f6f96d4f14f430957c631a51` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/building-fill-up.svg |
| `npm/bootstrap-icons/1.13.2/icons/calendar2-day-fill.svg` | web | svg | 705 | `5f4c05f637f37a687544d7e358a53374b4b38d4902d39a06cb0cec06326c65c9` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/calendar2-day-fill.svg |
| `npm/bootstrap-icons/1.13.2/icons/ethernet.svg` | web | svg | 993 | `03db3ed3d5a07ead6ef89d6bc8e19386b31b1797c7ba4da468afecfcf8b0bd91` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/ethernet.svg |
| `npm/bootstrap-icons/1.13.2/icons/fuel-pump.svg` | web | svg | 682 | `6c19c0ddc1971ebfec788da072190c947f5c1168c53c029b958be3b5db7191b7` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/fuel-pump.svg |
| `npm/bootstrap-icons/1.13.2/icons/spellcheck.svg` | web | svg | 1,143 | `4a26bbd084b77b2c084ba09987592b983f13a7e7163845a7b77d331624309d13` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/spellcheck.svg |
| `npm/bootstrap-icons/1.13.2/icons/zoom-in.svg` | web | svg | 531 | `08bc5e3a9b3e03f6a2885a5e371f3c91549d0fa1884495bf3b439da160320e55` | MIT | 1.13.2 | https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz#package/icons/zoom-in.svg |

### npm-box2d-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/box2d-wasm/7.0.0/dist/es/Box2D.js` | web | js | 318,730 | `68bd486918f20068ca69d66b32a833f37db2b77521f656fc5ebef41b9abd3941` | Zlib | 7.0.0 | https://registry.npmjs.org/box2d-wasm/-/box2d-wasm-7.0.0.tgz#package/dist/es/Box2D.js |
| `npm/box2d-wasm/7.0.0/dist/es/Box2D.wasm` | web | wasm | 161,347 | `c8f283be5ab39e79d4c0ec99fef55beb144c3abcba57fc36bfa3a206cb97de2d` | Zlib | 7.0.0 | https://registry.npmjs.org/box2d-wasm/-/box2d-wasm-7.0.0.tgz#package/dist/es/Box2D.wasm |
| `npm/box2d-wasm/7.0.0/dist/umd/Box2D.js` | web | js | 319,046 | `bd51bc67395ad4ded0eba52454f758e4d945e1fe21ac07ac3a97cf6d5173c7da` | Zlib | 7.0.0 | https://registry.npmjs.org/box2d-wasm/-/box2d-wasm-7.0.0.tgz#package/dist/umd/Box2D.js |
| `npm/box2d-wasm/7.0.0/dist/umd/Box2D.simd.wasm` | web | wasm | 162,582 | `860ae5ed50a6139ee6034b3a2463217b11efa24f8975ae58e13f8864e22b3b76` | Zlib | 7.0.0 | https://registry.npmjs.org/box2d-wasm/-/box2d-wasm-7.0.0.tgz#package/dist/umd/Box2D.simd.wasm |

### npm-boxicons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/boxicons/2.1.4/css/animations.css` | web | css | 7,522 | `191cdca7fada774e3b7def243c223907ffa8a1afd4c45d3db85ac8d24cb63b2b` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/css/animations.css |
| `npm/boxicons/2.1.4/css/boxicons.min.css` | web | css | 68,028 | `620eea24b0cee1d8cc8395c80f295cf2e7b6fab962493c26b49a8d42b63a4dc9` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/css/boxicons.min.css |
| `npm/boxicons/2.1.4/css/transformations.css` | web | css | 683 | `16f65227569156e8c94e2303fb43155f024d3c38890847a667815f1eb75d7890` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/css/transformations.css |
| `npm/boxicons/2.1.4/dev.box-icon-element.html` | web | html | 24,718 | `0ce0a60f60cc2d6ddcd94c524078de6c707fd19a7cc6e3c50e639e8520e24d6b` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/dev.box-icon-element.html |
| `npm/boxicons/2.1.4/dist/boxicons.js` | web | js | 13,059 | `60649a6ff6595f8024551b2cc3fcb63b51c7ded2a9eac48978cb2eb195557389` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/dist/boxicons.js |
| `npm/boxicons/2.1.4/fonts/boxicons.ttf` | web | font | 320,944 | `47509a2dd79b019b0b914eed0ba4120748124889467a30a51f095c7adb41dc06` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/fonts/boxicons.ttf |
| `npm/boxicons/2.1.4/src/box-icon-element.js` | web | js | 7,409 | `126b9a0d58ef79dde463f3b0e7d0714625b4c6a2e2f4e53f091c55f70b3b2add` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/src/box-icon-element.js |
| `npm/boxicons/2.1.4/svg/logos/bxl-creative-commons.svg` | web | svg | 1,559 | `295cbd287cfca8e7640094f7117b5fe39e7c869a6b0480927b65db249085c25b` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/logos/bxl-creative-commons.svg |
| `npm/boxicons/2.1.4/svg/logos/bxl-shopify.svg` | web | svg | 1,192 | `1342d489bb2e9d0f950d6788fae3cf9629e7cd270715debc63b0547ab9a4cb88` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/logos/bxl-shopify.svg |
| `npm/boxicons/2.1.4/svg/regular/bx-basketball.svg` | web | svg | 1,061 | `3938c85744ef0b97b9bdabd64ac87cc843ddf4d0dc879db0ea3527ed1d3a1d8e` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/regular/bx-basketball.svg |
| `npm/boxicons/2.1.4/svg/regular/bx-camera-off.svg` | web | svg | 702 | `2a532be497d4ced3930604d64f06a56d25797db01ba35c9252030560e4267519` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/regular/bx-camera-off.svg |
| `npm/boxicons/2.1.4/svg/regular/bx-hard-hat.svg` | web | svg | 744 | `543efc3bf9b50d6a195ee682641ada11ad31b69241cba3e1abf33c8e9ca54c3c` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/regular/bx-hard-hat.svg |
| `npm/boxicons/2.1.4/svg/regular/bx-shape-polygon.svg` | web | svg | 1,077 | `07f8949e1b31676711972104a45fa65eea6671da5fa40cfd83812f6afcd3c6c6` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/regular/bx-shape-polygon.svg |
| `npm/boxicons/2.1.4/svg/solid/bxs-baseball.svg` | web | svg | 871 | `1eaafa0edbcd470feceade53c567943036af1e9f2dc9a44b8be19b04c96d0058` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svg/solid/bxs-baseball.svg |
| `npm/boxicons/2.1.4/svgo.config.js` | web | js | 1,263 | `7a1464c43bc7d654ce895fe2118667f5cf6504e8ba00a1873852212b5fcb4823` | (CC-BY-4.0 OR OFL-1.1 OR MIT) | 2.1.4 | https://registry.npmjs.org/boxicons/-/boxicons-2.1.4.tgz#package/svgo.config.js |

### npm-brotli-dec-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/brotli-dec-wasm/2.3.2/pkg/brotli_dec_wasm.js` | web | js | 9,355 | `19cf5d13fa62df4ebdf3fcefddeefa54b41fd7cca83be2b553dd5a1e9c81b2d0` | MIT OR Apache-2.0 | 2.3.2 | https://registry.npmjs.org/brotli-dec-wasm/-/brotli-dec-wasm-2.3.2.tgz#package/pkg/brotli_dec_wasm.js |
| `npm/brotli-dec-wasm/2.3.2/pkg/brotli_dec_wasm_bg.wasm` | web | wasm | 208,439 | `79b29cb1790560f0a0f32b4a31d935e2782875e4a367fde23c81d986b327ec3f` | MIT OR Apache-2.0 | 2.3.2 | https://registry.npmjs.org/brotli-dec-wasm/-/brotli-dec-wasm-2.3.2.tgz#package/pkg/brotli_dec_wasm_bg.wasm |

### npm-brotli-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/brotli-wasm/3.0.1/pkg.bundler/brotli_wasm_bg.wasm` | web | wasm | 1,057,020 | `dee8e4f7038e41844b85e9b18a1251074056b47bd427c719493b91b176242b16` | Apache-2.0 | 3.0.1 | https://registry.npmjs.org/brotli-wasm/-/brotli-wasm-3.0.1.tgz#package/pkg.bundler/brotli_wasm_bg.wasm |
| `npm/brotli-wasm/3.0.1/pkg.node/brotli_wasm.js` | web | js | 13,119 | `591fe1f9d2aa9b4b9c70a1d8641d470fcd87c40c4f8455b8ae2f7a17063d96e4` | Apache-2.0 | 3.0.1 | https://registry.npmjs.org/brotli-wasm/-/brotli-wasm-3.0.1.tgz#package/pkg.node/brotli_wasm.js |
| `npm/brotli-wasm/3.0.1/pkg.node/brotli_wasm_bg.wasm` | web | wasm | 1,057,070 | `6d5e77ad86911b665421dc98e6cedecb0977637afe5cf73d574758d9a2cade90` | Apache-2.0 | 3.0.1 | https://registry.npmjs.org/brotli-wasm/-/brotli-wasm-3.0.1.tgz#package/pkg.node/brotli_wasm_bg.wasm |
| `npm/brotli-wasm/3.0.1/pkg.web/brotli_wasm.js` | web | js | 14,343 | `cd7c6ad22230d9ad5618f4bc5b1a032677a18bcc9c7abecba6d5439beff031bc` | Apache-2.0 | 3.0.1 | https://registry.npmjs.org/brotli-wasm/-/brotli-wasm-3.0.1.tgz#package/pkg.web/brotli_wasm.js |
| `npm/brotli-wasm/3.0.1/pkg.web/brotli_wasm_bg.wasm` | web | wasm | 1,056,860 | `9ef0a025046bf7d87b7cdb8eac3f73a5c8fea2f1adb848cc9768345573fcd8a9` | Apache-2.0 | 3.0.1 | https://registry.npmjs.org/brotli-wasm/-/brotli-wasm-3.0.1.tgz#package/pkg.web/brotli_wasm_bg.wasm |

### npm-bulma

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/bulma/1.0.4/css/bulma.min.css` | web | css | 677,931 | `67fa26df1ca9e95d8f2adc7c04fa1b15fa3d24257470ebc10cc68b9aab914bee` | MIT | 1.0.4 | https://registry.npmjs.org/bulma/-/bulma-1.0.4.tgz#package/css/bulma.min.css |
| `npm/bulma/1.0.4/css/versions/bulma-no-helpers-prefixed.css` | web | css | 571,382 | `3bacbd288d56c54adf54c194dc29c4415e7c828934149c5a2140c9f37a3d93c5` | MIT | 1.0.4 | https://registry.npmjs.org/bulma/-/bulma-1.0.4.tgz#package/css/versions/bulma-no-helpers-prefixed.css |
| `npm/bulma/1.0.4/css/versions/bulma-no-helpers.css.map` | web | sourcemap | 67,161 | `3cdaa87371d094d677232f4d6f0d6a46ae84b25eba0c5426ad8eaa7e1ca7c832` | MIT | 1.0.4 | https://registry.npmjs.org/bulma/-/bulma-1.0.4.tgz#package/css/versions/bulma-no-helpers.css.map |
| `npm/bulma/1.0.4/css/versions/bulma-prefixed.css` | web | css | 812,628 | `3ccd48e6c580317cce8396f2795ca1d0fbe23224e10ce66b111cc5e91a591624` | MIT | 1.0.4 | https://registry.npmjs.org/bulma/-/bulma-1.0.4.tgz#package/css/versions/bulma-prefixed.css |

### npm-c3

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/c3/0.7.20/c3.css` | web | css | 3,369 | `266248317490fd864b3961317c2e40a3489cfbeaf9808defd6186fef9a7cf8e3` | MIT | 0.7.20 | https://registry.npmjs.org/c3/-/c3-0.7.20.tgz#package/c3.css |
| `npm/c3/0.7.20/c3.esm.js` | web | js | 387,550 | `e582a8fc35d23bc85639ccfe4a6224a0a8ea4e799ba4dfa2e6b79b66ee3b3751` | MIT | 0.7.20 | https://registry.npmjs.org/c3/-/c3-0.7.20.tgz#package/c3.esm.js |
| `npm/c3/0.7.20/c3.min.css` | web | css | 2,444 | `ea478cdfeb03505c2e881fad5d1abf1d5f2da90625bdaaebb285a4c79ddd4a06` | MIT | 0.7.20 | https://registry.npmjs.org/c3/-/c3-0.7.20.tgz#package/c3.min.css |
| `npm/c3/0.7.20/c3.min.js` | web | js | 207,705 | `0ad9fcb857327c13c2cb5eb9722e2cac75cc4f95ba4612c37966163a7780b06c` | MIT | 0.7.20 | https://registry.npmjs.org/c3/-/c3-0.7.20.tgz#package/c3.min.js |

### npm-caniuse-lite

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/caniuse-lite/1.0.30001833/data/regionVersions.js` | web | js | 2,855 | `59f311e71c0d64ad258c8d28ab3513d5013adcd9779b7d3c6c9ae741832b350b` | CC-BY-4.0 | 1.0.30001833 | https://registry.npmjs.org/caniuse-lite/-/caniuse-lite-1.0.30001833.tgz#package/data/regionVersions.js |
| `npm/caniuse-lite/1.0.30001833/dist/unpacker/feature.js` | web | js | 4,113 | `c54c539bdc08746696dfe8657de7dd0cfd956e932d9f5fb94d26512283b12e5f` | CC-BY-4.0 | 1.0.30001833 | https://registry.npmjs.org/caniuse-lite/-/caniuse-lite-1.0.30001833.tgz#package/dist/unpacker/feature.js |
| `npm/caniuse-lite/1.0.30001833/dist/unpacker/region.js` | web | js | 3,533 | `e3999899f7e1cae5a349397d77bb8a1c49857ff68fd7235aaae2d2bd189b0e96` | CC-BY-4.0 | 1.0.30001833 | https://registry.npmjs.org/caniuse-lite/-/caniuse-lite-1.0.30001833.tgz#package/dist/unpacker/region.js |

### npm-canvas-confetti

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/canvas-confetti/1.9.4/dist/confetti.browser.js` | web | js | 24,914 | `49f4bcbc56e7ceb5c3d25d13db1d0da965b6cd1c8a54a707bb055be0685b0a95` | ISC | 1.9.4 | https://registry.npmjs.org/canvas-confetti/-/canvas-confetti-1.9.4.tgz#package/dist/confetti.browser.js |
| `npm/canvas-confetti/1.9.4/dist/confetti.module.mjs` | web | js | 24,924 | `d29dc7b2dae5d04baf55666e4f677bbf7f8b0bf587e1ace6098823c4363e7589` | ISC | 1.9.4 | https://registry.npmjs.org/canvas-confetti/-/canvas-confetti-1.9.4.tgz#package/dist/confetti.module.mjs |

### npm-canvaskit-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/canvaskit-wasm/0.42.0/bidi.html` | web | html | 7,048 | `cf859466569f39476a7c720e2e10b7097ee00e77e4bafa241aa32da6ccc375ec` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/bidi.html |
| `npm/canvaskit-wasm/0.42.0/bin/canvaskit.wasm` | web | wasm | 7,317,345 | `25ebed8e60158c5854f8dc807b936daca21354f8bfb6a2231266b0a93812f301` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/bin/canvaskit.wasm |
| `npm/canvaskit-wasm/0.42.0/bin/full/canvaskit.wasm` | web | wasm | 8,242,911 | `aca7fa6019f95d3de98d4a49ae60a3d66a09e9d5ca74091fbc369b9be959f959` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/bin/full/canvaskit.wasm |
| `npm/canvaskit-wasm/0.42.0/bin/profiling/canvaskit.js` | web | js | 245,620 | `0709a344514c00dfaa43197cf251d3aec67d5a52d4200a89d7fd2545d1afb75a` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/bin/profiling/canvaskit.js |
| `npm/canvaskit-wasm/0.42.0/example.html` | web | html | 40,961 | `cec16bc19ca5a0a2158ece02c940a70773219ac1600510e8db5e1e1729864188` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/example.html |
| `npm/canvaskit-wasm/0.42.0/extra.html` | web | html | 31,619 | `55049a02455db6b41922619744d321a78b38afc4fc7a07c4f7357430fd98e6ce` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/extra.html |
| `npm/canvaskit-wasm/0.42.0/multicanvas.html` | web | html | 3,931 | `630ef46c849b67261684f9920cc3e62831245e71a6471200681870f14ef62084` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/multicanvas.html |
| `npm/canvaskit-wasm/0.42.0/node.example.js` | web | js | 3,268 | `fc34d769324ee81161b11327714faca6f3f5bb366efa1cf08664d4583829e177` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/node.example.js |
| `npm/canvaskit-wasm/0.42.0/paragraphs.html` | web | html | 6,700 | `f6045f2c734696fa76615ce62964cbf49dd20a3210a1448d22df2c3cec283b9e` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/paragraphs.html |
| `npm/canvaskit-wasm/0.42.0/shaping.html` | web | html | 6,823 | `3ae72236a277d5e409f50f154a37d2bed07b0b6452e3e0a42ce100c198f1de28` | BSD-3-Clause | 0.42.0 | https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.42.0.tgz#package/shaping.html |

### npm-chart.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/chart.js/4.6.3/dist/chart.js` | web | js | 428,811 | `0131a2d0ef4a9ece0f986167a84c4342d702ef54c194a3e53f9772421e3338ae` | MIT | 4.6.3 | https://registry.npmjs.org/chart.js/-/chart.js-4.6.3.tgz#package/dist/chart.js |
| `npm/chart.js/4.6.3/dist/chart.umd.js.map` | web | sourcemap | 1,066,024 | `eef25362673192bde6c6edcf3a3387d35a063fbade3025b252ceb35775ee4888` | MIT | 4.6.3 | https://registry.npmjs.org/chart.js/-/chart.js-4.6.3.tgz#package/dist/chart.umd.js.map |
| `npm/chart.js/4.6.3/dist/chart.umd.min.js` | web | js | 222,343 | `aa7281a46b2bee72d57d87f710ff7d4e085b6c44681b0eb79556dd2513c96ea8` | MIT | 4.6.3 | https://registry.npmjs.org/chart.js/-/chart.js-4.6.3.tgz#package/dist/chart.umd.min.js |
| `npm/chart.js/4.6.3/dist/chunks/helpers.dataset.cjs` | web | js | 87,929 | `36aa3eaaa00f3bdfed3697e7b0c258ae5479e3bca24c15f78395a6b6a0fe756a` | MIT | 4.6.3 | https://registry.npmjs.org/chart.js/-/chart.js-4.6.3.tgz#package/dist/chunks/helpers.dataset.cjs |
| `npm/chart.js/4.6.3/dist/core/core.config.d.ts` | web | source | 4,373 | `11b3be1bd8e1d83e8cc6a6c8a79d5eb0d73815f409d4f890c04db254eee10ed6` | MIT | 4.6.3 | https://registry.npmjs.org/chart.js/-/chart.js-4.6.3.tgz#package/dist/core/core.config.d.ts |

### npm-chartist

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/chartist/2.4.0/dist/chartist.min.css` | web | css | 13,988 | `70dc55aa70190fd155d847acbd2e46d137f6052f65c6d52fbb8753c1c666227f` | MIT OR WTFPL | 2.4.0 | https://registry.npmjs.org/chartist/-/chartist-2.4.0.tgz#package/dist/chartist.min.css |
| `npm/chartist/2.4.0/dist/compat.cjs.map` | web | sourcemap | 50,345 | `5a1462ae51c0c4f62002274d2b1c369a598e4777f2ddb2c10fe2e67141a3e609` | MIT OR WTFPL | 2.4.0 | https://registry.npmjs.org/chartist/-/chartist-2.4.0.tgz#package/dist/compat.cjs.map |
| `npm/chartist/2.4.0/dist/index.css` | web | css | 17,882 | `f687601b19643d6f106f0040576de0e43e0526855524579912e58c7fc4a78758` | MIT OR WTFPL | 2.4.0 | https://registry.npmjs.org/chartist/-/chartist-2.4.0.tgz#package/dist/index.css |
| `npm/chartist/2.4.0/dist/index.min.js` | web | js | 78,144 | `45fab83464fa6bf700bc1abc1051319f6b437748ffd792fd1c70d4da59c241c2` | MIT OR WTFPL | 2.4.0 | https://registry.npmjs.org/chartist/-/chartist-2.4.0.tgz#package/dist/index.min.js |
| `npm/chartist/2.4.0/dist/index.umd.js` | web | js | 78,310 | `4d2daaaf12d3d8020d699cb1806bf3a30270f2022b1851b8ffb229f61e5dd0a3` | MIT OR WTFPL | 2.4.0 | https://registry.npmjs.org/chartist/-/chartist-2.4.0.tgz#package/dist/index.umd.js |

### npm-choices.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/choices.js/11.2.4/public/assets/scripts/choices.search-basic.js` | web | js | 195,596 | `c3f4dee675bb50afd302a46a38db49130bd4d7bfd9b0f6e3c3a7e0ce73189998` | MIT | 11.2.4 | https://registry.npmjs.org/choices.js/-/choices.js-11.2.4.tgz#package/public/assets/scripts/choices.search-basic.js |
| `npm/choices.js/11.2.4/public/assets/scripts/choices.search-prefix.mjs` | web | js | 144,818 | `3153282364dbe070d218bbf1257bc01b47da4ffd4a4e8a320313752e8e3d6471` | MIT | 11.2.4 | https://registry.npmjs.org/choices.js/-/choices.js-11.2.4.tgz#package/public/assets/scripts/choices.search-prefix.mjs |
| `npm/choices.js/11.2.4/public/assets/styles/base.css` | web | css | 3,876 | `0fc960d04c46f1930d053919a08f2c2482029da9003e6032670bb550f1c3d1cc` | MIT | 11.2.4 | https://registry.npmjs.org/choices.js/-/choices.js-11.2.4.tgz#package/public/assets/styles/base.css |
| `npm/choices.js/11.2.4/public/assets/styles/base.min.css` | web | css | 3,034 | `c36cfbeb222384c43db07aa0ded7be17358de5877294c6f797efa158889e7997` | MIT | 11.2.4 | https://registry.npmjs.org/choices.js/-/choices.js-11.2.4.tgz#package/public/assets/styles/base.min.css |
| `npm/choices.js/11.2.4/public/assets/styles/choices.css` | web | css | 12,126 | `e7d50151e53a1363cb4f43a880c084fddb318fdc39b033484f30c56a926d752b` | MIT | 11.2.4 | https://registry.npmjs.org/choices.js/-/choices.js-11.2.4.tgz#package/public/assets/styles/choices.css |
| `npm/choices.js/11.2.4/public/assets/styles/choices.css.map` | web | sourcemap | 1,497 | `851f1d82310092aa0a40caf64e8a139e95625672e9257a1e8039b87f34d1ad60` | MIT | 11.2.4 | https://registry.npmjs.org/choices.js/-/choices.js-11.2.4.tgz#package/public/assets/styles/choices.css.map |

### npm-chosen-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/chosen-js/1.8.7/chosen.css` | web | css | 12,188 | `d0b8c9bab2c9a1ad63707691c0c0e75f6110f15a60a543054ffe22f9312d2f27` | MIT | 1.8.7 | https://registry.npmjs.org/chosen-js/-/chosen-js-1.8.7.tgz#package/chosen.css |
| `npm/chosen-js/1.8.7/chosen.min.css` | web | css | 10,220 | `107fc2ce0a096cd103fa0660ca6b30b083ab33d5e121b75227a1f0ae8d3d584e` | MIT | 1.8.7 | https://registry.npmjs.org/chosen-js/-/chosen-js-1.8.7.tgz#package/chosen.min.css |
| `npm/chosen-js/1.8.7/chosen.proto.js` | web | js | 48,013 | `ec33d2ae628c48c9837e8b2a8d557fa81755e70d39504a03a435a0128eef6f8f` | MIT | 1.8.7 | https://registry.npmjs.org/chosen-js/-/chosen-js-1.8.7.tgz#package/chosen.proto.js |
| `npm/chosen-js/1.8.7/chosen.proto.min.js` | web | js | 29,481 | `71a279777fbe0572f3072dcc2ac3a22561e556087c3b75bad56fd7c41377bb52` | MIT | 1.8.7 | https://registry.npmjs.org/chosen-js/-/chosen-js-1.8.7.tgz#package/chosen.proto.min.js |

### npm-classnames

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/classnames/2.5.1/dedupe.js` | web | js | 2,842 | `17bd40267f795fce2d3b2375e52fa6c7787953efc377573c0a9de8524fac6e5b` | MIT | 2.5.1 | https://registry.npmjs.org/classnames/-/classnames-2.5.1.tgz#package/dedupe.js |
| `npm/classnames/2.5.1/index.js` | web | js | 1,530 | `c15dcff094566d7119b447bc7484a93e09256b8309282b0d629d756de87fa948` | MIT | 2.5.1 | https://registry.npmjs.org/classnames/-/classnames-2.5.1.tgz#package/index.js |

### npm-cldr-core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-core/49.0.0/defaultContent.json` | web | json | 3,876 | `4e832b82e71024d89b326f8a901460e5a86242061b129470a73289b41301128e` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/defaultContent.json |
| `npm/cldr-core/49.0.0/pathCoverage/hi_Latn_IN.txt` | web | text | 3,739 | `89e27154b782bfca4f4c714882ef4c1b4bed626fad37122c7816f2573132b3ec` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/pathCoverage/hi_Latn_IN.txt |
| `npm/cldr-core/49.0.0/pathCoverage/nyn.txt` | web | text | 2,693 | `87a0601ebfc7cf8deb1ad170c687c6b355415acb032af28c1aadfa613afc0b34` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/pathCoverage/nyn.txt |
| `npm/cldr-core/49.0.0/supplemental/calendarPreferenceData.json` | web | json | 5,369 | `95d645a9754fa436551aa725e885a384abbec09004b13c54f357c7c9c4e9785e` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/supplemental/calendarPreferenceData.json |
| `npm/cldr-core/49.0.0/supplemental/currencyData.json` | web | json | 71,167 | `c187138fb1a91508056924caa7e11a63d4d579c2f34176949afa817f7ed63715` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/supplemental/currencyData.json |
| `npm/cldr-core/49.0.0/supplemental/plurals.json` | web | json | 76,770 | `166cc4c4d7f45a3888c781e4e48974aab40f50bd42e592eacdcc79419f280353` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/supplemental/plurals.json |
| `npm/cldr-core/49.0.0/supplemental/windowsZones.json` | web | json | 90,051 | `d883b3715b5982a4e0058099a7c0b50d133249ed7cb657ad7f12c785200969be` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-core/-/cldr-core-49.0.0.tgz#package/supplemental/windowsZones.json |

### npm-cldr-dates-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-dates-full/49.0.0/main/es/ca-generic.json` | web | json | 36,334 | `a24b344c618f6c87d2185da932b9452b5b5bbdd23b96ea7f456355c7ca4d4604` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-dates-full/-/cldr-dates-full-49.0.0.tgz#package/main/es/ca-generic.json |
| `npm/cldr-dates-full/49.0.0/main/es/ca-gregorian.json` | web | json | 19,660 | `7c71a54a232254006ddf14a5905af158c12d01be979266805f0db54a28b3bcb3` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-dates-full/-/cldr-dates-full-49.0.0.tgz#package/main/es/ca-gregorian.json |
| `npm/cldr-dates-full/49.0.0/main/es/dateFields.json` | web | json | 27,431 | `4dd376d05f0b7b12b1c1de2550c0c04e92482c1f387ae8e7daf55539389ad303` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-dates-full/-/cldr-dates-full-49.0.0.tgz#package/main/es/dateFields.json |
| `npm/cldr-dates-full/49.0.0/main/es/timeZoneNames.json` | web | json | 57,332 | `3d79eedbc66519b66f9fea42d5621087c55db2a5ba774961bbc097a4273ab555` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-dates-full/-/cldr-dates-full-49.0.0.tgz#package/main/es/timeZoneNames.json |

### npm-cldr-localenames-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-localenames-full/49.0.0/main/es/languages.json` | web | json | 17,623 | `e2d84c932d359372c395fbee876f822158430632f51c3c025209600eab068841` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-localenames-full/-/cldr-localenames-full-49.0.0.tgz#package/main/es/languages.json |
| `npm/cldr-localenames-full/49.0.0/main/es/scripts.json` | web | json | 4,372 | `8540048154e9ed74b41d2d0ceda1ee8ea9a1765692789935c82f08a8663d6c6b` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-localenames-full/-/cldr-localenames-full-49.0.0.tgz#package/main/es/scripts.json |
| `npm/cldr-localenames-full/49.0.0/main/es/territories.json` | web | json | 9,892 | `027b9c91d4e923d506b404415648691ef41ebde721aa454cee4d9f7f66b3ea62` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-localenames-full/-/cldr-localenames-full-49.0.0.tgz#package/main/es/territories.json |
| `npm/cldr-localenames-full/49.0.0/main/es/variants.json` | web | json | 695 | `45654d5b07ac7a7654b3bd47f5b1a0069a77f651642df234ad138b769a7271f1` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-localenames-full/-/cldr-localenames-full-49.0.0.tgz#package/main/es/variants.json |

### npm-cldr-misc-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-misc-full/49.0.0/main/es/characterLabels.json` | web | json | 4,655 | `dd24587f7a71f478c9ca70fd45f8c614437486536b3ac8ac1f0b6319cd268a74` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-misc-full/-/cldr-misc-full-49.0.0.tgz#package/main/es/characterLabels.json |
| `npm/cldr-misc-full/49.0.0/main/es/characters.json` | web | json | 1,934 | `39edad23cb1fe78d2c3bfd299da2196280a2e4df6869a14c267f06057c1a0ad9` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-misc-full/-/cldr-misc-full-49.0.0.tgz#package/main/es/characters.json |
| `npm/cldr-misc-full/49.0.0/main/es/contextTransforms.json` | web | json | 987 | `c9087bb60a82233f82e8e71dc903583581f70f87e1b6ed771462cca98db1f9cf` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-misc-full/-/cldr-misc-full-49.0.0.tgz#package/main/es/contextTransforms.json |
| `npm/cldr-misc-full/49.0.0/main/es/listPatterns.json` | web | json | 1,655 | `5cacc4173563fbf44da2db2192041683ca5f69b2a84258d423e7de6afe27660b` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-misc-full/-/cldr-misc-full-49.0.0.tgz#package/main/es/listPatterns.json |

### npm-cldr-numbers-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-numbers-full/49.0.0/main/es/currencies.json` | web | json | 60,234 | `9f7e9eea22088036ad7c4a2ae5e9bc4b8b7469be56bd5ce00a1f652a0aa9cfe0` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-numbers-full/-/cldr-numbers-full-49.0.0.tgz#package/main/es/currencies.json |
| `npm/cldr-numbers-full/49.0.0/main/es/numbers.json` | web | json | 6,611 | `5b4cbfbb9ae7b858ad9f76ffc93a24c91346c2c4c2fcbc5630084929f9f3d635` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-numbers-full/-/cldr-numbers-full-49.0.0.tgz#package/main/es/numbers.json |
| `npm/cldr-numbers-full/49.0.0/main/hr-BA/currencies.json` | web | json | 85,779 | `51573c2fb0623c3992a7a956e299d6e427ae1bf3cb484f97d4884f221af83514` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-numbers-full/-/cldr-numbers-full-49.0.0.tgz#package/main/hr-BA/currencies.json |
| `npm/cldr-numbers-full/49.0.0/main/mas-TZ/currencies.json` | web | json | 16,377 | `cc73d4627273f39704896f2fd5049c731c338a3e1f7192b8f07345582993790a` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-numbers-full/-/cldr-numbers-full-49.0.0.tgz#package/main/mas-TZ/currencies.json |

### npm-cldr-segments-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-segments-full/49.0.0/segments/de/suppressions.json` | web | json | 14,495 | `5167ed91fe44a1731436a2504ad41031e4c11cf90911be3be5511d1d8eb94696` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-segments-full/-/cldr-segments-full-49.0.0.tgz#package/segments/de/suppressions.json |
| `npm/cldr-segments-full/49.0.0/segments/es/suppressions.json` | web | json | 9,920 | `e2727f33f3d5d4968fdb241d51482780472d8ba9382db43027395d3b99e83b86` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-segments-full/-/cldr-segments-full-49.0.0.tgz#package/segments/es/suppressions.json |
| `npm/cldr-segments-full/49.0.0/segments/ja/suppressions.json` | web | json | 827 | `21c1ad3fc64606298002ba68c0c9c3f9fe10ccd510b9f4dcd73c4d56be3d4ed2` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-segments-full/-/cldr-segments-full-49.0.0.tgz#package/segments/ja/suppressions.json |
| `npm/cldr-segments-full/49.0.0/segments/ru/suppressions.json` | web | json | 1,289 | `4fc6e5057d3dde0cc9120395413b7bfa16045a233b11d160f2d1e66aab6f8648` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-segments-full/-/cldr-segments-full-49.0.0.tgz#package/segments/ru/suppressions.json |

### npm-cldr-units-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cldr-units-full/49.0.0/main/es/units.json` | web | json | 137,966 | `f5ce9140a4ba407020bded1ed27debc3cc0666ab21df4323dca477a6cfc2bcea` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-units-full/-/cldr-units-full-49.0.0.tgz#package/main/es/units.json |
| `npm/cldr-units-full/49.0.0/main/fa-AF/units.json` | web | json | 146,551 | `05687a3f306cdc0de0a0aed24dcd5763aa4f06c16b6e65e6ac6eb39baf167057` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-units-full/-/cldr-units-full-49.0.0.tgz#package/main/fa-AF/units.json |
| `npm/cldr-units-full/49.0.0/main/shi/units.json` | web | json | 102,647 | `f43f5faf1729fb6b1c100fb2dda44162eab184e9cc08595515e2a0909bbd1dc6` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-units-full/-/cldr-units-full-49.0.0.tgz#package/main/shi/units.json |
| `npm/cldr-units-full/49.0.0/main/so-KE/units.json` | web | json | 128,716 | `d434970ee5275948a507a272885c3b0f283b101787f4e4eb4e335c8786ffe59d` | Unicode-3.0 | 49.0.0 | https://registry.npmjs.org/cldr-units-full/-/cldr-units-full-49.0.0.tgz#package/main/so-KE/units.json |

### npm-clsx

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/clsx/2.1.1/dist/clsx.min.js` | web | js | 543 | `232113196916be666253d1565e76e6924d82e4309bb877f0e44c07c73c32e665` | MIT | 2.1.1 | https://registry.npmjs.org/clsx/-/clsx-2.1.1.tgz#package/dist/clsx.min.js |

### npm-codemirror

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/codemirror/6.0.2/dist/index.cjs` | web | js | 4,719 | `f340cb3d4840d5efa10015119013387828e2ffbbeaf852ec18e75dc98d5ee9bb` | MIT | 6.0.2 | https://registry.npmjs.org/codemirror/-/codemirror-6.0.2.tgz#package/dist/index.cjs |
| `npm/codemirror/6.0.2/dist/index.d.cts` | web | source | 3,060 | `760c9ccae9612ff1cd7d39c6eb7cdf913ca528a7f89afeee33f6759d62715e43` | MIT | 6.0.2 | https://registry.npmjs.org/codemirror/-/codemirror-6.0.2.tgz#package/dist/index.d.cts |
| `npm/codemirror/6.0.2/dist/index.js` | web | js | 4,737 | `6ae1617a0804ef9aeaae4278d9c001dcbfac914d0b0c81c23752c8369e1dcf2c` | MIT | 6.0.2 | https://registry.npmjs.org/codemirror/-/codemirror-6.0.2.tgz#package/dist/index.js |

### npm-core-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/core-js/3.51.0/es/iterator/zip.js` | web | js | 1,048 | `0bd8582a4faf3d4b483b5d084c0589633eb2e917546b939ef2c1874daf5e85c5` | MIT | 3.51.0 | https://registry.npmjs.org/core-js/-/core-js-3.51.0.tgz#package/es/iterator/zip.js |
| `npm/core-js/3.51.0/es/number/index.js` | web | js | 714 | `ebff459d0a481de30d7671769c12d23f92e397f98eb1e1f874e4f2bcb2162926` | MIT | 3.51.0 | https://registry.npmjs.org/core-js/-/core-js-3.51.0.tgz#package/es/number/index.js |
| `npm/core-js/3.51.0/es/object/index.js` | web | js | 1,632 | `22b7cc52f5c2d184e56a1b0046438cda201f789add75612bd88cca86689fec02` | MIT | 3.51.0 | https://registry.npmjs.org/core-js/-/core-js-3.51.0.tgz#package/es/object/index.js |

### npm-core-js-bundle

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/core-js-bundle/3.51.0/index.js` | web | js | 912,015 | `382cf416b868da131207ea776b29fb8a4dfb88ee7d9ef2152013056e1627ebdc` | MIT | 3.51.0 | https://registry.npmjs.org/core-js-bundle/-/core-js-bundle-3.51.0.tgz#package/index.js |
| `npm/core-js-bundle/3.51.0/minified.js` | web | js | 273,916 | `4375576f4f1d3c9c5982a3abc565af14cb39dcb2e413ebef312a31fb94e946ec` | MIT | 3.51.0 | https://registry.npmjs.org/core-js-bundle/-/core-js-bundle-3.51.0.tgz#package/minified.js |
| `npm/core-js-bundle/3.51.0/minified.js.map` | web | sourcemap | 493,351 | `1fd92553c2576d23904697524e2d586a70baef76ce37fa2c7a8f22d2199c2c40` | MIT | 3.51.0 | https://registry.npmjs.org/core-js-bundle/-/core-js-bundle-3.51.0.tgz#package/minified.js.map |
| `npm/core-js-bundle/3.51.0/postinstall.js` | web | js | 2,443 | `d3b9868d8e5e1f0d63dd75538d15b94deafc10b38fde22dc95ad30b32f83ab8a` | MIT | 3.51.0 | https://registry.npmjs.org/core-js-bundle/-/core-js-bundle-3.51.0.tgz#package/postinstall.js |

### npm-countries-list

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/countries-list/3.4.1/cjs/currencies.js` | web | js | 24,331 | `acb12233fc331c78a9d87002b6cd72d6290d0380e64f57a2d48d7464db7f1625` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/cjs/currencies.js |
| `npm/countries-list/3.4.1/cjs/index.js` | web | js | 49,017 | `22009dcb66622669914dfbae4d342060b0912bac0aa82ffcfa3c4b0e43a7fda7` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/cjs/index.js |
| `npm/countries-list/3.4.1/countries.csv` | web | text | 18,414 | `3c3b019d7804d1f5ca29537c92d003befb00d4fcc3ac7482bf23dc7a00e20037` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/countries.csv |
| `npm/countries-list/3.4.1/countries.min.json` | web | json | 37,902 | `f928b8d86c99790c1c789f7a4b8e3311b77f4624eefa1c4e149cd7882462d610` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/countries.min.json |
| `npm/countries-list/3.4.1/languages.all.min.json` | web | json | 9,103 | `3159f64e6605976366bdf6d7cacd4b1afc7c9499da593c3925d61a06e195b59a` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/languages.all.min.json |
| `npm/countries-list/3.4.1/languages.min.json` | web | json | 5,599 | `a757c318ae9dbc7f6bdb37b11f3e37cab6889fcda6b4899111de25aa08f8eaa8` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/languages.min.json |
| `npm/countries-list/3.4.1/minimal/countries.3to2.min.json` | web | json | 2,774 | `1b6b670dacee8c2505fb521d0fb785293325a04f08d31f48ecc27bff7ac7d276` | MIT | 3.4.1 | https://registry.npmjs.org/countries-list/-/countries-list-3.4.1.tgz#package/minimal/countries.3to2.min.json |

### npm-cytoscape

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/cytoscape/3.35.1/.size-snapshot.json` | web | json | 1,487 | `f24014b39f55e2079894a94ee1f1355be950e1aafd8acc5eabae9fa0a4fece6e` | MIT | 3.35.1 | https://registry.npmjs.org/cytoscape/-/cytoscape-3.35.1.tgz#package/.size-snapshot.json |
| `npm/cytoscape/3.35.1/dist/cytoscape.esm.min.mjs` | web | js | 442,194 | `cddcd342a18b4242c29a3dfefd3aaf26997f1fa99cd4324dca9141cac7bb4321` | MIT | 3.35.1 | https://registry.npmjs.org/cytoscape/-/cytoscape-3.35.1.tgz#package/dist/cytoscape.esm.min.mjs |
| `npm/cytoscape/3.35.1/dist/cytoscape.min.js` | web | js | 443,591 | `01f8eb13651e2ab576d59b3757006707a916e460828707de37a34b40b7a0ff06` | MIT | 3.35.1 | https://registry.npmjs.org/cytoscape/-/cytoscape-3.35.1.tgz#package/dist/cytoscape.min.js |
| `npm/cytoscape/3.35.1/playwright-page/index.html` | web | html | 752 | `d9458c0e4aebebb384066fe5d2a023f115b195cc96988cddf4a7ef3c532f7be4` | MIT | 3.35.1 | https://registry.npmjs.org/cytoscape/-/cytoscape-3.35.1.tgz#package/playwright-page/index.html |

### npm-d3

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/d3/7.9.2/dist/d3.min.js` | web | js | 280,622 | `912111098ea99503a6f4967361d2bbdc9dbf58cf9c678c8e27e5b02d1a07f0c1` | ISC | 7.9.2 | https://registry.npmjs.org/d3/-/d3-7.9.2.tgz#package/dist/d3.min.js |
| `npm/d3/7.9.2/dist/d3.min.mjs` | web | js | 796 | `9d7cadffa2d832ec3c728c4239e4a01385f2dec3502da0b5741f9ae43c443ffd` | ISC | 7.9.2 | https://registry.npmjs.org/d3/-/d3-7.9.2.tgz#package/dist/d3.min.mjs |
| `npm/d3/7.9.2/dist/d3.mjs` | web | js | 925 | `529f2207577824a7a891cabd1da5dfc8f6d3d671bcbf605b28bbe93ff4a4a2e8` | ISC | 7.9.2 | https://registry.npmjs.org/d3/-/d3-7.9.2.tgz#package/dist/d3.mjs |

### npm-dashjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dashjs/5.3.0/contrib/akamai/controlbar/controlbar.css` | web | css | 5,511 | `dc4d66e47531fa8263b59efde03003e5b2ea11ccb4d87fe7cea99159011881a0` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/contrib/akamai/controlbar/controlbar.css |
| `npm/dashjs/5.3.0/contrib/akamai/controlbar/icomoon.ttf` | web | font | 4,688 | `eb74e5b704d851ac05f5f9e63511e25ccc4a4b54ec58fe4fecd31c3960623292` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/contrib/akamai/controlbar/icomoon.ttf |
| `npm/dashjs/5.3.0/contrib/akamai/controlbar/snippet.html` | web | html | 1,617 | `57b24f95bdcadbc58714ad076c26469348fdc03b8b76c4e8eafd5fa7d4bf179c` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/contrib/akamai/controlbar/snippet.html |
| `npm/dashjs/5.3.0/contrib/controlbar/controlbar.css` | web | css | 6,455 | `28cdfb7f4cd84e32835c37def1e4837a828c86b3fe6cd9a6627656416a8e6d97` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/contrib/controlbar/controlbar.css |
| `npm/dashjs/5.3.0/dist/legacy/umd/dash.reporting.debug.js` | web | js | 1,972,181 | `7e66fe69d0629395d1004422ed9889a67c0aa28669b04428e6185cf6169f1d95` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/dist/legacy/umd/dash.reporting.debug.js |
| `npm/dashjs/5.3.0/dist/modern/esm/dash.offline.min.js` | web | js | 274,657 | `da63804f8745f19dc9db3c9b0bb86661f95ebbd6003c222b5bd6ad96f4df4e31` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/dist/modern/esm/dash.offline.min.js |
| `npm/dashjs/5.3.0/dist/modern/umd/dash.offline.min.js.map` | web | sourcemap | 1,526,330 | `a01c443c0a8266fcc24bf84566a467c39a15aa4f8f2b6ed4782f3cc9a366d3ba` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/dist/modern/umd/dash.offline.min.js.map |
| `npm/dashjs/5.3.0/dist/modern/umd/dash.protection.debug.js` | web | js | 537,891 | `a85a6dbd2f76a4abf070e7ca405f4180fca78b3aec4f2ea4942bce4781e800b9` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/dist/modern/umd/dash.protection.debug.js |
| `npm/dashjs/5.3.0/index.d.ts` | web | source | 172,377 | `8c27a02f53d941895494ba06e15ced7aecca93d176600f60e1c8a64a81c825a8` | BSD-3-Clause | 5.3.0 | https://registry.npmjs.org/dashjs/-/dashjs-5.3.0.tgz#package/index.d.ts |

### npm-datatables.net

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/datatables.net/3.1.8/js/dataTables.min.js` | web | js | 124,148 | `0ed90f4fd0a1440a5eea9ace8c8f1796fe4b131625c4ffdf8799351e28b700c8` | MIT | 3.1.8 | https://registry.npmjs.org/datatables.net/-/datatables.net-3.1.8.tgz#package/js/dataTables.min.js |
| `npm/datatables.net/3.1.8/js/dataTables.mjs` | web | js | 442,616 | `e0a424e306623efd3c452c0122738eece591b4e02c94b927444ee8e9f77d337f` | MIT | 3.1.8 | https://registry.npmjs.org/datatables.net/-/datatables.net-3.1.8.tgz#package/js/dataTables.mjs |

### npm-datatables.net-dt

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/datatables.net-dt/3.1.8/css/dataTables.dataTables.css` | web | css | 33,075 | `635d7dd63bc844725da6697820634495e17ce017ffedf237907a0695df3bcc75` | MIT | 3.1.8 | https://registry.npmjs.org/datatables.net-dt/-/datatables.net-dt-3.1.8.tgz#package/css/dataTables.dataTables.css |
| `npm/datatables.net-dt/3.1.8/css/dataTables.dataTables.min.css` | web | css | 30,007 | `156624d53bf9385a37f857fbc290361d4104d3536d30930fb86bce5cc0f19387` | MIT | 3.1.8 | https://registry.npmjs.org/datatables.net-dt/-/datatables.net-dt-3.1.8.tgz#package/css/dataTables.dataTables.min.css |
| `npm/datatables.net-dt/3.1.8/js/dataTables.dataTables.js` | web | js | 1,029 | `6b2dac69a55443aa993dbcc6e6e01082e610fcf15ae3c788dc9198264c744733` | MIT | 3.1.8 | https://registry.npmjs.org/datatables.net-dt/-/datatables.net-dt-3.1.8.tgz#package/js/dataTables.dataTables.js |

### npm-date-fns

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/date-fns/4.4.0/docs/logo.svg` | web | svg | 2,431 | `8b8f0874dc693ceaef3414f6e8e14132dc4eda685acd4f147b47606cfbbf25e6` | MIT | 4.4.0 | https://registry.npmjs.org/date-fns/-/date-fns-4.4.0.tgz#package/docs/logo.svg |
| `npm/date-fns/4.4.0/docs/logotype.svg` | web | svg | 2,694 | `2972189094129bad33c1a4fc00993a59f714ce6fe22489b52d36bc7411af51f5` | MIT | 4.4.0 | https://registry.npmjs.org/date-fns/-/date-fns-4.4.0.tgz#package/docs/logotype.svg |
| `npm/date-fns/4.4.0/locale/_lib/buildLocalizeFn.d.ts` | web | source | 2,829 | `1d8d54953bc655f23fab2c6a0448028ff042934dcd1861cde511c4be8a6ff1fe` | MIT | 4.4.0 | https://registry.npmjs.org/date-fns/-/date-fns-4.4.0.tgz#package/locale/_lib/buildLocalizeFn.d.ts |
| `npm/date-fns/4.4.0/locale/eu/_lib/localize.js` | web | js | 3,119 | `9570ead983144635b165754acd6a5d5534cf55647d878641704aedf74418d340` | MIT | 4.4.0 | https://registry.npmjs.org/date-fns/-/date-fns-4.4.0.tgz#package/locale/eu/_lib/localize.js |
| `npm/date-fns/4.4.0/locale/ht.cjs` | web | js | 842 | `bb5c94c98b5527d42acdd2bfb5eccd8377375c493f447a3431c49b3f46d859d6` | MIT | 4.4.0 | https://registry.npmjs.org/date-fns/-/date-fns-4.4.0.tgz#package/locale/ht.cjs |
| `npm/date-fns/4.4.0/locale/ro/_lib/localize.js` | web | js | 3,077 | `59f1e9b2d8e8115b1f96f903e09b6102ae8f6c82334f92e14b469f9f17c96d28` | MIT | 4.4.0 | https://registry.npmjs.org/date-fns/-/date-fns-4.4.0.tgz#package/locale/ro/_lib/localize.js |

### npm-dayjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dayjs/1.11.23/esm/index.d.ts` | web | source | 13,872 | `3c5bb5207df7095882400323d692957e90ec17323ccff5fd5f29a1ecf3b165d0` | MIT | 1.11.23 | https://registry.npmjs.org/dayjs/-/dayjs-1.11.23.tgz#package/esm/index.d.ts |
| `npm/dayjs/1.11.23/esm/locale/he.js` | web | js | 2,164 | `ee6662e52387befb9a5d3cf843d4b8bfff09e6455010a37c358a64eade1763ca` | MIT | 1.11.23 | https://registry.npmjs.org/dayjs/-/dayjs-1.11.23.tgz#package/esm/locale/he.js |
| `npm/dayjs/1.11.23/esm/locale/ml.js` | web | js | 1,789 | `ed43257a0e783e7ca7504ba6ec03febfca49bed54843a317fe3328aca6abf1eb` | MIT | 1.11.23 | https://registry.npmjs.org/dayjs/-/dayjs-1.11.23.tgz#package/esm/locale/ml.js |
| `npm/dayjs/1.11.23/locale.json` | web | json | 5,033 | `b7a237e55cc86f7e51ce88386cd4d8e43f737e81377919d67aa507b637787840` | MIT | 1.11.23 | https://registry.npmjs.org/dayjs/-/dayjs-1.11.23.tgz#package/locale.json |
| `npm/dayjs/1.11.23/locale/tzl.js` | web | js | 988 | `cc167f4f881b2a942e6d2e56722aa49b3fc7e3be13b848bfe92196ca6febb505` | MIT | 1.11.23 | https://registry.npmjs.org/dayjs/-/dayjs-1.11.23.tgz#package/locale/tzl.js |

### npm-dejavu-fonts-ttf

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dejavu-fonts-ttf/2.37.3/langcover.txt` | web | text | 26,001 | `4a20d8b8aa1f8c874735ca089dfe6ee7da8cd45269d16e8eefb81dc6ae534e84` | SEE LICENSE IN README.md AND LICENSE | 2.37.3 | https://registry.npmjs.org/dejavu-fonts-ttf/-/dejavu-fonts-ttf-2.37.3.tgz#package/langcover.txt |
| `npm/dejavu-fonts-ttf/2.37.3/status.txt` | web | text | 1,544,005 | `d6ee79fc94930cd8193d4abd6ba3e9b88fd7c6e296bfad45cd4453c9397d808e` | SEE LICENSE IN README.md AND LICENSE | 2.37.3 | https://registry.npmjs.org/dejavu-fonts-ttf/-/dejavu-fonts-ttf-2.37.3.tgz#package/status.txt |
| `npm/dejavu-fonts-ttf/2.37.3/ttf/DejaVuSansCondensed-Oblique.ttf` | web | font | 599,292 | `dc3526fa25fae4278c4e34b47d4c049b6923421c70921032a0db11bfe9c1b0cf` | SEE LICENSE IN README.md AND LICENSE | 2.37.3 | https://registry.npmjs.org/dejavu-fonts-ttf/-/dejavu-fonts-ttf-2.37.3.tgz#package/ttf/DejaVuSansCondensed-Oblique.ttf |
| `npm/dejavu-fonts-ttf/2.37.3/ttf/DejaVuSerif-Bold.ttf` | web | font | 356,088 | `c47b5527bcdc8dcf9ea8c77054454c5a884beaca2f44851a2a823ee639cbf07f` | SEE LICENSE IN README.md AND LICENSE | 2.37.3 | https://registry.npmjs.org/dejavu-fonts-ttf/-/dejavu-fonts-ttf-2.37.3.tgz#package/ttf/DejaVuSerif-Bold.ttf |
| `npm/dejavu-fonts-ttf/2.37.3/unicover.txt` | web | text | 29,009 | `a51f48776eb2bf3a5bbe8d410a89b17d9a67a748770307b899a899744a51bb76` | SEE LICENSE IN README.md AND LICENSE | 2.37.3 | https://registry.npmjs.org/dejavu-fonts-ttf/-/dejavu-fonts-ttf-2.37.3.tgz#package/unicover.txt |

### npm-devicon

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/devicon/2.18.0/devicon-base.css` | web | css | 79,741 | `157a5e957333cecf1a33b9060e7369d9978a5ba4f22a3ffa72160fbbbbef5a7e` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/devicon-base.css |
| `npm/devicon/2.18.0/devicon.json` | web | json | 355,257 | `c23c643f14bf5031c994c0d225d51f4562c76a0a957d9d650e06449779ee1d33` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/devicon.json |
| `npm/devicon/2.18.0/devicon.min.css` | web | css | 145,786 | `3aa2a00f8090f817721a968bd7a475ac1a3e82e06263a1e1807cf0ed6c703731` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/devicon.min.css |
| `npm/devicon/2.18.0/docs/assets/css/style.css` | web | css | 9,690 | `1af471dcacd7fc4dc5a5522332029e982397f8eebe8f96760d6326a599bc1277` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/docs/assets/css/style.css |
| `npm/devicon/2.18.0/docs/assets/js/script.js` | web | js | 9,768 | `777e8e636485bd5eee9ff64253f019269a416a0a0577c6d5c6076e21038fe1c4` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/docs/assets/js/script.js |
| `npm/devicon/2.18.0/docs/index.html` | web | html | 14,033 | `c5d9f400885d7449e4de721ba34fe59a0fa2f2dd1f160a113625e8a9c867b190` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/docs/index.html |
| `npm/devicon/2.18.0/docs/manifest.json` | web | json | 773 | `63acfc1c0473ecbd26131325e927ca1d72c329e917a7c4bc4a5dc255923be4ac` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/docs/manifest.json |
| `npm/devicon/2.18.0/fonts/devicon.ttf` | web | font | 1,706,524 | `94e07032e8a5bcace228d280235e237d02d2cdd5124e2cbd128533920f7d959d` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/fonts/devicon.ttf |
| `npm/devicon/2.18.0/gulpfile.js` | web | js | 6,051 | `17511c0fdbd581fa2a0cbf8abb741faf99043059e5abe3103c11c1ee33eae28d` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/gulpfile.js |
| `npm/devicon/2.18.0/icons/adonisjs/adonisjs-original.svg` | web | svg | 738 | `99d342fa077dfcc0e355ac076d02df00bfb7b9868fa66a0006853059129060b8` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/icons/adonisjs/adonisjs-original.svg |
| `npm/devicon/2.18.0/icons/burpsuite/burpsuite-line-wordmark.svg` | web | svg | 8,560 | `4230fa8adc39a0b02a58db6489afa802a2f70b3b5bbaf3eb6c7c422945e53f4f` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/icons/burpsuite/burpsuite-line-wordmark.svg |
| `npm/devicon/2.18.0/icons/couchbase/couchbase-original-wordmark.svg` | web | svg | 4,199 | `bd8b4a3eb4fd1a7c4c9f828e8bebf9e5453499d3a316f93789e83053fedc14f3` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/icons/couchbase/couchbase-original-wordmark.svg |
| `npm/devicon/2.18.0/icons/hardhat/hardhat-original.svg` | web | svg | 2,835 | `0492c75668d7faa84d743858270f23b72666214980a9f2be8aa053200b1b0bf3` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/icons/hardhat/hardhat-original.svg |
| `npm/devicon/2.18.0/icons/towergit/towergit-original.svg` | web | svg | 13,872 | `6b41d7769e14cc6f56e10de91c4a62382da8f7d7d74dd539ba2d9d32b4750358` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/icons/towergit/towergit-original.svg |
| `npm/devicon/2.18.0/icons/weblate/weblate-original.svg` | web | svg | 2,289 | `c6d1984f3ce44a340ccce0e3c4f24c9fe983d1fceca3de77fd0d229042dd8a00` | MIT | 2.18.0 | https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz#package/icons/weblate/weblate-original.svg |

### npm-dexie

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dexie/4.4.7/dist/dexie.min.js` | web | js | 96,272 | `cb8f25adfa9df62e466ab2ce0c1d7c06cfc0dd2651256b2b022ccd923bfc9a1a` | Apache-2.0 | 4.4.7 | https://registry.npmjs.org/dexie/-/dexie-4.4.7.tgz#package/dist/dexie.min.js |
| `npm/dexie/4.4.7/dist/modern/dexie.min.mjs.map` | web | sourcemap | 140,572 | `7e43f019a5864ed6986d2e0aef8a8dc676b9448375e1c831993542537c83aabe` | Apache-2.0 | 4.4.7 | https://registry.npmjs.org/dexie/-/dexie-4.4.7.tgz#package/dist/modern/dexie.min.mjs.map |
| `npm/dexie/4.4.7/dist/modern/dexie.mjs` | web | js | 240,552 | `46455ef477a974109b0036735625b8e0d5efabf2b0fb08c6477217e365cdb254` | Apache-2.0 | 4.4.7 | https://registry.npmjs.org/dexie/-/dexie-4.4.7.tgz#package/dist/modern/dexie.mjs |
| `npm/dexie/4.4.7/testmuai-logo-white.svg` | web | svg | 12,597 | `197edc15e2e4a717c3c65e5ce2f2d040c025a56c51c257574c96ac9a99d51f87` | Apache-2.0 | 4.4.7 | https://registry.npmjs.org/dexie/-/dexie-4.4.7.tgz#package/testmuai-logo-white.svg |
| `npm/dexie/4.4.7/testmuai-logo.svg` | web | svg | 12,601 | `bab28c858172b103ec6c7f5aa766689a0c32cdf54d63b8db9496858564c37be3` | Apache-2.0 | 4.4.7 | https://registry.npmjs.org/dexie/-/dexie-4.4.7.tgz#package/testmuai-logo.svg |

### npm-dompurify

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dompurify/3.5.1/dist/purify.cjs.js` | web | js | 89,077 | `ec79948bec4ae6dba341a70c20c67a3d2fac12e0f5ea9a1d17077e58ef82d651` | (MPL-2.0 OR Apache-2.0) | 3.5.1 | https://registry.npmjs.org/dompurify/-/dompurify-3.5.1.tgz#package/dist/purify.cjs.js |
| `npm/dompurify/3.5.1/dist/purify.cov.cjs.js` | web | js | 559,103 | `5e6038ee47efed44524948e109decaccee5bd9b6a456ec264332024561937995` | (MPL-2.0 OR Apache-2.0) | 3.5.1 | https://registry.npmjs.org/dompurify/-/dompurify-3.5.1.tgz#package/dist/purify.cov.cjs.js |

### npm-draco3d

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/draco3d/1.5.9/draco_decoder.wasm` | web | wasm | 272,672 | `385c0b1853b7b08b1aa3c2aafbd590b876f74e0418170e3b9527672dbe66402a` | Apache-2.0 | 1.5.9 | https://registry.npmjs.org/draco3d/-/draco3d-1.5.9.tgz#package/draco_decoder.wasm |
| `npm/draco3d/1.5.9/draco_decoder_nodejs.js` | web | js | 55,120 | `4318e2c098de29b25acda57695db35177722ef95a7127a00aa129150d69fb6b8` | Apache-2.0 | 1.5.9 | https://registry.npmjs.org/draco3d/-/draco3d-1.5.9.tgz#package/draco_decoder_nodejs.js |
| `npm/draco3d/1.5.9/draco_encoder.wasm` | web | wasm | 360,048 | `89579de81b9d64cd1dc8accd57ab0c0793aa045fad851c97f465e99a5948c0fb` | Apache-2.0 | 1.5.9 | https://registry.npmjs.org/draco3d/-/draco3d-1.5.9.tgz#package/draco_encoder.wasm |
| `npm/draco3d/1.5.9/draco_minimal_encoder_example.js` | web | js | 1,019 | `84937f6170cde8ac746c44bc87de47f8e0fb7b80d527955e3e17e96eadb90945` | Apache-2.0 | 1.5.9 | https://registry.npmjs.org/draco3d/-/draco3d-1.5.9.tgz#package/draco_minimal_encoder_example.js |

### npm-dragula

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dragula/3.7.3/dist/dragula.css` | web | css | 548 | `1184a6892cf675a017e57abe9bc9711857fea960015207423d4bd4e57d2fa48e` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/dist/dragula.css |
| `npm/dragula/3.7.3/dist/dragula.js` | web | js | 86,057 | `90e41ce604594ddf9bbcf8efe3b384f3c2cd2c77afe6cc98c049b565d9b7993b` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/dist/dragula.js |
| `npm/dragula/3.7.3/dist/dragula.min.js` | web | js | 13,953 | `7a08f9c71b63e340ecd0651b39b559ee6d8b10eb27beef62e4e82d99dd48fa39` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/dist/dragula.min.js |
| `npm/dragula/3.7.3/example/example.css` | web | css | 4,928 | `d7968e5949c13e018434644b2c1fed945b9e47e025dd404d7f7934aa0c4a9819` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/example/example.css |
| `npm/dragula/3.7.3/index.html` | web | html | 11,622 | `09f4b146a7b4b7426b7bacfe4ad9c6b1ed262fa83b07907dc940134fe20ba304` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/index.html |
| `npm/dragula/3.7.3/resources/icon.svg` | web | svg | 2,331 | `eacc44902b2a72c727a1d7d5695eb04cdc5c79bffeeba8969054edaf3cc6c855` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/resources/icon.svg |
| `npm/dragula/3.7.3/resources/logo.svg` | web | svg | 8,564 | `1a646cc7db6d4bd09937846a653a71994efbbcbf82ff60c89dc002f1752aa59a` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/resources/logo.svg |
| `npm/dragula/3.7.3/resources/patreon.svg` | web | svg | 520 | `61b59f352e322509312b46b5e1dc8cf5ac1eb95f39eb1d0a06ea123ad215f472` | MIT | 3.7.3 | https://registry.npmjs.org/dragula/-/dragula-3.7.3.tgz#package/resources/patreon.svg |

### npm-dygraphs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/dygraphs/2.2.2/_site/common/vextlnk.css` | web | css | 858 | `d27b818725274588eb8005addbf28028c29a7f8ad9f49b460c4c007cc498a962` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/common/vextlnk.css |
| `npm/dygraphs/2.2.2/_site/dist/dygraph.css` | web | css | 2,685 | `4f1bd849f6eca1aa22495a5d1dd6cca96a91838aae0b314d63519946e68abb5b` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/dist/dygraph.css |
| `npm/dygraphs/2.2.2/_site/dist/dygraph.min.js.map` | web | sourcemap | 613,745 | `89ef35222b275d2843559f989ff8b0b10e0aeef4ce1a2f2866fddde39eaf8d9c` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/dist/dygraph.min.js.map |
| `npm/dygraphs/2.2.2/_site/dist/extras/hairlines.js` | web | js | 55,593 | `ba7d01673bd488a23bd46f71f9a57ae15fd45669f9e39a62a7a793a22301ad8b` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/dist/extras/hairlines.js |
| `npm/dygraphs/2.2.2/_site/dist/extras/smooth-plotter.js` | web | js | 19,183 | `ed9aeb7034a2c7f52a45dacc7db613bae56f7cc89eded3958b290cffaedaa1fa` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/dist/extras/smooth-plotter.js |
| `npm/dygraphs/2.2.2/_site/download.html` | web | html | 10,344 | `238245bbdbcd9b5fbf016ac743f8b87a485724bcbb2fbc142f71966d0f79ed4d` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/download.html |
| `npm/dygraphs/2.2.2/_site/ie.html` | web | html | 6,788 | `955d7869ae43fd94af7a05f6f8675bf7f51f7684320d0e7f2211eb4e0e661784` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/ie.html |
| `npm/dygraphs/2.2.2/_site/jsdoc/symbols/DygraphLayout.html` | web | html | 13,938 | `7173816f6a95a7926ae9a7b4b394dcb3f7f16c522adbd618fc9733ba9df5106f` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/jsdoc/symbols/DygraphLayout.html |
| `npm/dygraphs/2.2.2/_site/jsdoc/symbols/src/src_dygraph-tickers.js.html` | web | html | 133,139 | `a8bace75b06862c046e246de606deaef9c65311a3179fc970040bf6ccf3de89e` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/_site/jsdoc/symbols/src/src_dygraph-tickers.js.html |
| `npm/dygraphs/2.2.2/dist/dygraph.min.css` | web | css | 1,255 | `26c4ef2356454f40e108e4d9649bf92139671cb49ef214ec1879fd8ffad848c9` | MIT | 2.2.2 | https://registry.npmjs.org/dygraphs/-/dygraphs-2.2.2.tgz#package/dist/dygraph.min.css |

### npm-echarts

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/echarts/6.1.0/lib/animation/customGraphicKeyframeAnimation.js` | web | js | 5,307 | `6cb49969f32a33a3433c1d6801a2e514da8f3d7713a78c9448c9bbc3aefac67e` | Apache-2.0 | 6.1.0 | https://registry.npmjs.org/echarts/-/echarts-6.1.0.tgz#package/lib/animation/customGraphicKeyframeAnimation.js |
| `npm/echarts/6.1.0/lib/component/dataZoom/dataZoomAction.js` | web | js | 2,171 | `0082e0eed0695742a716015f56a3af527a1185b4d99254406938db2193f68487` | Apache-2.0 | 6.1.0 | https://registry.npmjs.org/echarts/-/echarts-6.1.0.tgz#package/lib/component/dataZoom/dataZoomAction.js |
| `npm/echarts/6.1.0/lib/component/graphic.js` | web | js | 1,733 | `40211bbf7da5c3e7d640d3061e3ccd8466b0fbf0e4bce763003a2a195a7be254` | Apache-2.0 | 6.1.0 | https://registry.npmjs.org/echarts/-/echarts-6.1.0.tgz#package/lib/component/graphic.js |
| `npm/echarts/6.1.0/ssr/client/dist/index.js.map` | web | sourcemap | 4,180 | `a6f097673645f44841362d6f506c953513d5ee710838174d49fcbdf3d2700112` | Apache-2.0 | 6.1.0 | https://registry.npmjs.org/echarts/-/echarts-6.1.0.tgz#package/ssr/client/dist/index.js.map |
| `npm/echarts/6.1.0/types/src/data/SeriesData.d.ts` | web | source | 20,605 | `6147e6ac139844da536d6932ea86702cb30ae64c06b1dc3b07d65013ff2d8223` | Apache-2.0 | 6.1.0 | https://registry.npmjs.org/echarts/-/echarts-6.1.0.tgz#package/types/src/data/SeriesData.d.ts |

### npm-ejs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ejs/7.0.2/lib/cjs/utils.js` | web | js | 6,057 | `613c511d1a420c0ed7e28147d7590e3e6a6e13dc0b5f87b59a018dd524ada3fc` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/ejs/-/ejs-7.0.2.tgz#package/lib/cjs/utils.js |
| `npm/ejs/7.0.2/lib/esm/ejs.js` | web | js | 27,083 | `950f4b221e93a8571733c116c332778acffc017c5efce04654ffdf8e870d7e00` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/ejs/-/ejs-7.0.2.tgz#package/lib/esm/ejs.js |
| `npm/ejs/7.0.2/usage.txt` | web | text | 1,654 | `1279717c16a53d9bd6fcb1445f9a35a4a6e5cd072475ca1fc6e6f5692858d82d` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/ejs/-/ejs-7.0.2.tgz#package/usage.txt |

### npm-element-plus

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/element-plus/2.14.9/attributes.json` | web | json | 331,145 | `933aa741f99396c009ee844338686d05ebe9adfc8e7b432e52e74a67106e8540` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/attributes.json |
| `npm/element-plus/2.14.9/dist/index.css` | web | css | 363,665 | `d1b3ec72fee16f11cbafea99d67a9416d62fb58a9cb2179bfdc090f33ee2c0c3` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/dist/index.css |
| `npm/element-plus/2.14.9/dist/locale/hu.min.mjs` | web | js | 3,953 | `8c40196e2ed61e6960a24e525e69cd03cb819c57f75c1e60592104995adac00f` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/dist/locale/hu.min.mjs |
| `npm/element-plus/2.14.9/lib/components/form/src/hooks/use-form-common-props.js` | web | js | 1,529 | `93ea017b98b26773a9db39bb54538f60395173a52b303db18bbf1b8e82f9a814` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/lib/components/form/src/hooks/use-form-common-props.js |
| `npm/element-plus/2.14.9/tags.json` | web | json | 37,574 | `17488366da2f6acaeadf33d5de73198c281a68ea84297203540bc32c57a6367c` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/tags.json |
| `npm/element-plus/2.14.9/theme-chalk/el-collapse-item.css` | web | css | 1,358 | `c75ae5868b95ac1f8c7979106b043e9401ae7fe0579d421399c78f5d57dd3352` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/theme-chalk/el-collapse-item.css |
| `npm/element-plus/2.14.9/theme-chalk/el-upload.css` | web | css | 12,000 | `2cf4d98494765289a90388e2abf6313570f7079e39d9dba08faeec90f93cccc3` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/theme-chalk/el-upload.css |
| `npm/element-plus/2.14.9/web-types.json` | web | json | 384,644 | `7679fa8d9fbe9ed6c1945994f990aea61ccce2a95c73271d9390af78f14a91d6` | MIT | 2.14.9 | https://registry.npmjs.org/element-plus/-/element-plus-2.14.9.tgz#package/web-types.json |

### npm-element-ui

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/element-ui/2.15.14/lib/option-group.js` | web | js | 10,104 | `42f481d1097881433548fd0561cb9a84fbcb8b64a4111bfb71c1edabe342a341` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/lib/option-group.js |
| `npm/element-ui/2.15.14/lib/theme-chalk/fonts/element-icons.ttf` | web | font | 55,956 | `a30f5b3ba6a48822eae041e0ca5412a289125e4ba661d047dae565ac43b4a6b2` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/lib/theme-chalk/fonts/element-icons.ttf |
| `npm/element-ui/2.15.14/lib/theme-chalk/select.css` | web | css | 18,995 | `8387898a644d4cc68bed0cd56d5f18482efbaa0aefaa2c9df29550cd3df19389` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/lib/theme-chalk/select.css |
| `npm/element-ui/2.15.14/lib/theme-chalk/tree.css` | web | css | 12,878 | `92078a7a7aab5297de6ac63957811b2a42118fc5061491871b9e9efc8747fa1d` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/lib/theme-chalk/tree.css |
| `npm/element-ui/2.15.14/lib/utils/menu/aria-submenu.js` | web | js | 1,729 | `62364c7cfea678ec15c101d350fbf72ec2d8423bf9bb29bfd406138a9e0f2dc5` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/lib/utils/menu/aria-submenu.js |
| `npm/element-ui/2.15.14/packages/theme-chalk/lib/row.css` | web | css | 965 | `b90fef55053d9acae42796699c8e6c39354b36b39f99389bd2addfbdce67dde7` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/packages/theme-chalk/lib/row.css |
| `npm/element-ui/2.15.14/web-types.json` | web | json | 140,355 | `9753b2a5e62a5116b34a3c72313293bc574adf58b22511591c98dbb110f322be` | MIT | 2.15.14 | https://registry.npmjs.org/element-ui/-/element-ui-2.15.14.tgz#package/web-types.json |

### npm-ember-source

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ember-source/7.5.0/dist/dev/packages/shared-chunks/capture-render-tree-BVuL_Ttu.js` | web | js | 1,049 | `d2acd9de86fe071a1929a6d7dd9a950358da667437a168b234275dac02a99251` | MIT | 7.5.0 | https://registry.npmjs.org/ember-source/-/ember-source-7.5.0.tgz#package/dist/dev/packages/shared-chunks/capture-render-tree-BVuL_Ttu.js |
| `npm/ember-source/7.5.0/dist/prod/packages/@ember/service/index.js` | web | js | 3,183 | `3dbbb1827a6f5fce7b2f7345b9c87aeac20a86f010dba4e900b32d0dfe74341d` | MIT | 7.5.0 | https://registry.npmjs.org/ember-source/-/ember-source-7.5.0.tgz#package/dist/prod/packages/@ember/service/index.js |
| `npm/ember-source/7.5.0/dist/prod/packages/shared-chunks/registers-C_W2qYHJ.js` | web | js | 973 | `37fb7676a476efa0778ae7f148550a4efae3e662551e9fb2246683f994ef38b0` | MIT | 7.5.0 | https://registry.npmjs.org/ember-source/-/ember-source-7.5.0.tgz#package/dist/prod/packages/shared-chunks/registers-C_W2qYHJ.js |
| `npm/ember-source/7.5.0/docs/data.json` | web | json | 1,663,888 | `0886f6a8cc7d343d4f9303ee718dd604b01633364e1fec81e51d540b6674a78a` | MIT | 7.5.0 | https://registry.npmjs.org/ember-source/-/ember-source-7.5.0.tgz#package/docs/data.json |
| `npm/ember-source/7.5.0/types/stable/@glimmer/validator/lib/debug.d.ts` | web | source | 1,055 | `515679b348ccab51423471dd8220dcafefa6f628691aae56abde7d09f59fd9ea` | MIT | 7.5.0 | https://registry.npmjs.org/ember-source/-/ember-source-7.5.0.tgz#package/types/stable/@glimmer/validator/lib/debug.d.ts |

### npm-emoji-datasource

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/emoji-datasource/16.0.0/categories.json` | web | json | 54,394 | `05b7c3b10440d2c111064c72f047f22d242675feabf208e89df4494c36ca1ad7` | MIT | 16.0.0 | https://registry.npmjs.org/emoji-datasource/-/emoji-datasource-16.0.0.tgz#package/categories.json |
| `npm/emoji-datasource/16.0.0/emoji.json` | web | json | 1,313,457 | `1d602e65be88772bf8cc368ce16b855d719eeddbafe128d471b80203f494d29f` | MIT | 16.0.0 | https://registry.npmjs.org/emoji-datasource/-/emoji-datasource-16.0.0.tgz#package/emoji.json |
| `npm/emoji-datasource/16.0.0/emoji_pretty.json` | web | json | 2,193,040 | `12982210be59e9b8912c8fbee4d3338557162faa378a079a70b647aa7c111cb2` | MIT | 16.0.0 | https://registry.npmjs.org/emoji-datasource/-/emoji-datasource-16.0.0.tgz#package/emoji_pretty.json |

### npm-esbuild-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/esbuild-wasm/0.28.2/esm/browser.min.js` | web | js | 52,913 | `0d8890748ceca85752d40d62753c6c3517c9ffa3ae369b20485246ac9403b805` | MIT | 0.28.2 | https://registry.npmjs.org/esbuild-wasm/-/esbuild-wasm-0.28.2.tgz#package/esm/browser.min.js |
| `npm/esbuild-wasm/0.28.2/lib/browser.js` | web | js | 133,484 | `91593b8f5d1021600a92443717a52e311bb1e1b772981f6aab76cd0ffba33169` | MIT | 0.28.2 | https://registry.npmjs.org/esbuild-wasm/-/esbuild-wasm-0.28.2.tgz#package/lib/browser.js |
| `npm/esbuild-wasm/0.28.2/lib/browser.min.js` | web | js | 54,035 | `99b95743dee12457a052902ee9eba66d256b7b954e4ad33557a64bff6093ce2d` | MIT | 0.28.2 | https://registry.npmjs.org/esbuild-wasm/-/esbuild-wasm-0.28.2.tgz#package/lib/browser.min.js |

### npm-eva-icons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/eva-icons/1.1.3/eva-icons.json` | web | json | 222,393 | `d4db6b1576a383f08ea0e3f649aaec3f9d13b877d05ce2c8fe84263353dcf91d` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/eva-icons.json |
| `npm/eva-icons/1.1.3/eva.js` | web | js | 260,072 | `b34e3882fe1a1caf8b415a407ec0de4c4de2b93c431dcd39028e4d4e6234fc22` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/eva.js |
| `npm/eva-icons/1.1.3/eva.min.js` | web | js | 236,652 | `823cd2d1aff4e6f29c6df647f95fa5e55117592ccc85d773eb1e6cc219618ed6` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/eva.min.js |
| `npm/eva-icons/1.1.3/eva.min.js.map` | web | sourcemap | 30,797 | `5df0afb13d6739393212ddbdd8bf2abdd2dfd182666c4c3d9bde12ce584b2582` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/eva.min.js.map |
| `npm/eva-icons/1.1.3/fill-icons.json` | web | json | 104,475 | `5a8e905aee9a6792a4adaeebe8f676f6566dd16c65f9f15eda9ec3f2638c2bfd` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/fill-icons.json |
| `npm/eva-icons/1.1.3/fill/svg/globe-3.svg` | web | svg | 633 | `e2dba5c6a068fc7f00366fca41140430cc8a66f692fe1c7265e257066693477d` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/fill/svg/globe-3.svg |
| `npm/eva-icons/1.1.3/fill/svg/settings-2.svg` | web | svg | 1,257 | `9a093804251236e9f1e75d29fcb310fa7149d14861a35c97f1128b395c836c58` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/fill/svg/settings-2.svg |
| `npm/eva-icons/1.1.3/fill/svg/shake.svg` | web | svg | 1,149 | `3029e66fc750af4a091a40c96dc375e7e7e3bea8966a47064db90fdff792d49e` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/fill/svg/shake.svg |
| `npm/eva-icons/1.1.3/outline-icons.json` | web | json | 117,919 | `e63df3e9863a5c687ef8563d46ad9c88a01f5e4a712da25d553b88e15363e396` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/outline-icons.json |
| `npm/eva-icons/1.1.3/outline/svg/eye-outline.svg` | web | svg | 531 | `36b34d098e8eeac8e8d30f4d4f0d2415c3a19eab77e34e96f46da4ce9440c092` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/outline/svg/eye-outline.svg |
| `npm/eva-icons/1.1.3/outline/svg/shuffle-2-outline.svg` | web | svg | 613 | `58499e28912366fb66210c61f77f5919b6f7c6c34414f574e507acf108c97e00` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/outline/svg/shuffle-2-outline.svg |
| `npm/eva-icons/1.1.3/outline/svg/thermometer-plus-outline.svg` | web | svg | 531 | `98730a93da2ec6d622df10bad65c16f896aa6ad08cc2724bceb87ecb1572e33e` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/outline/svg/thermometer-plus-outline.svg |
| `npm/eva-icons/1.1.3/outline/svg/wifi-outline.svg` | web | svg | 569 | `e35d071fd61466ba52e44486cb4659c6f7133b6ca72e7e7f72864e320a904a40` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/outline/svg/wifi-outline.svg |
| `npm/eva-icons/1.1.3/style/eva-icons.css` | web | css | 27,415 | `158bf6ede96abf7669ca7108fb50f454b01b15ea731561d0fcb2a412bd415e5f` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/style/eva-icons.css |
| `npm/eva-icons/1.1.3/style/fonts/Eva-Icons.ttf` | web | font | 78,824 | `55d173e03578a681093027b6c4666cd52876bfba9d140a77a82871fb0178be40` | MIT | 1.1.3 | https://registry.npmjs.org/eva-icons/-/eva-icons-1.1.3.tgz#package/style/fonts/Eva-Icons.ttf |

### npm-exceljs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/exceljs/4.4.0/dist/es5/utils/browser-buffer-decode.js.map` | web | sourcemap | 962 | `8ab56938731d786aa74014e606ce8b2b2f2874cfd5b2304cc4da92aca6632619` | MIT | 4.4.0 | https://registry.npmjs.org/exceljs/-/exceljs-4.4.0.tgz#package/dist/es5/utils/browser-buffer-decode.js.map |
| `npm/exceljs/4.4.0/dist/es5/utils/string-buf.js` | web | js | 1,986 | `3ff70e0a131d2f2357336a48e6bbd954df9ae179e6a42d7fc62ad33851ae2463` | MIT | 4.4.0 | https://registry.npmjs.org/exceljs/-/exceljs-4.4.0.tgz#package/dist/es5/utils/string-buf.js |
| `npm/exceljs/4.4.0/lib/doc/data/theme1.json` | web | json | 9,079 | `ba4debed2079bf8c4021a062b51360e7710bf23931171f42b235dbcaa01245e7` | MIT | 4.4.0 | https://registry.npmjs.org/exceljs/-/exceljs-4.4.0.tgz#package/lib/doc/data/theme1.json |
| `npm/exceljs/4.4.0/lib/stream/xlsx/workbook-writer.js` | web | js | 9,768 | `d255ad6d111cb1010c7c9b9aff01c1440ea7388202b7c242319c22dcf0fe60b3` | MIT | 4.4.0 | https://registry.npmjs.org/exceljs/-/exceljs-4.4.0.tgz#package/lib/stream/xlsx/workbook-writer.js |
| `npm/exceljs/4.4.0/lib/xlsx/styles.xml` | web | xml | 1,631 | `55b536b2c885b21121ddee1ddea09c27a9177a031056b028a908cd7a33580b67` | MIT | 4.4.0 | https://registry.npmjs.org/exceljs/-/exceljs-4.4.0.tgz#package/lib/xlsx/styles.xml |

### npm-fabric

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/fabric/7.4.0/dist/src/parser/loadSVGFromURL.mjs` | web | js | 1,977 | `732ab5b9b2160383cbc36b82911d9c253a5fdbf500f7c6323f7da6293f93eed0` | MIT | 7.4.0 | https://registry.npmjs.org/fabric/-/fabric-7.4.0.tgz#package/dist/src/parser/loadSVGFromURL.mjs |
| `npm/fabric/7.4.0/dist/src/shapes/IText/ITextClickBehavior.min.mjs` | web | js | 3,009 | `5cb580f71853150bcf37acec600346fa35e4d11a5c8ccbf07deab0874d1f5671` | MIT | 7.4.0 | https://registry.npmjs.org/fabric/-/fabric-7.4.0.tgz#package/dist/src/shapes/IText/ITextClickBehavior.min.mjs |
| `npm/fabric/7.4.0/dist/src/util/misc/projectStroke/StrokeLineCapProjections.mjs.map` | web | sourcemap | 6,657 | `b363c317f0103d4383e1b4629a36974b702b84fa757fc1b217a22e6941730a7a` | MIT | 7.4.0 | https://registry.npmjs.org/fabric/-/fabric-7.4.0.tgz#package/dist/src/util/misc/projectStroke/StrokeLineCapProjections.mjs.map |

### npm-fast-average-color

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/fast-average-color/9.6.0/dist/index.browser.js` | web | js | 20,230 | `1b64068209d3952a8dd5f95852521c8aa82339b82deca89c49c3ae95a07deb78` | MIT | 9.6.0 | https://registry.npmjs.org/fast-average-color/-/fast-average-color-9.6.0.tgz#package/dist/index.browser.js |
| `npm/fast-average-color/9.6.0/dist/index.js` | web | js | 18,073 | `436aaf24c50580e59af73a060c151f4f0ee8772ffed45ccbd9732571bca8940f` | MIT | 9.6.0 | https://registry.npmjs.org/fast-average-color/-/fast-average-color-9.6.0.tgz#package/dist/index.js |

### npm-feather-icons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/feather-icons/4.29.2/dist/feather.js` | web | js | 159,029 | `0949528eeff986b5c13f177df26366d74b74f00a8e65a76147acb3f6cf749bac` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/feather.js |
| `npm/feather-icons/4.29.2/dist/feather.js.map` | web | sourcemap | 66,648 | `d9355303041e7bf8bc8d1a83c1410afb8c8f47e714c3b9a15ea258087d9f80c4` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/feather.js.map |
| `npm/feather-icons/4.29.2/dist/feather.min.js` | web | js | 76,047 | `ea465ac6b69a037dc49fda6ab1c585f95725091eff4515df61db91d9d3c5e54e` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/feather.min.js |
| `npm/feather-icons/4.29.2/dist/icons.json` | web | json | 53,786 | `6d1810f4df69fcfbb4eff6a7298bb18093fcfe730456af70f6013935e3ac6199` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons.json |
| `npm/feather-icons/4.29.2/dist/icons/cloud-drizzle.svg` | web | svg | 557 | `335a8d42c7970016eabbd269b8c349c2e9e503605835a4755d9bf5be7a7c8e53` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/cloud-drizzle.svg |
| `npm/feather-icons/4.29.2/dist/icons/cloud-snow.svg` | web | svg | 572 | `29631893463e61e9bbbd95f011d0b14a86af3f42d79230dbd16df0baf597c891` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/cloud-snow.svg |
| `npm/feather-icons/4.29.2/dist/icons/github.svg` | web | svg | 527 | `2f80c3367c46f586f8195640b78cd3cb5b343307f1ee6e768cd3b6bb7c470d62` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/github.svg |
| `npm/feather-icons/4.29.2/dist/icons/life-buoy.svg` | web | svg | 575 | `a202e1b3a62e72b3d5852550b903116daf343489f09cd208df5adfdee8dcc655` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/life-buoy.svg |
| `npm/feather-icons/4.29.2/dist/icons/phone-missed.svg` | web | svg | 613 | `bc6ff721241d7e5fe6aa43c0dacfef8cb51e2711363dc9f397308c517426347b` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/phone-missed.svg |
| `npm/feather-icons/4.29.2/dist/icons/slack.svg` | web | svg | 999 | `3a1c84eac8fc60d54082943e549b9393896d36094226d4a739f360ed028f1ca3` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/slack.svg |
| `npm/feather-icons/4.29.2/dist/icons/sunrise.svg` | web | svg | 589 | `9592dd29502548bb7b54ab6a6e90b6a4e1962e14c10c8436af2bc2849eb40ef8` | MIT | 4.29.2 | https://registry.npmjs.org/feather-icons/-/feather-icons-4.29.2.tgz#package/dist/icons/sunrise.svg |

### npm-fflate

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/fflate/0.8.4/esm/index.mjs` | web | js | 96,369 | `bbf9aea1da4313c2cdba6d808881f180adb8a9e41b9e21c03572496275106ff5` | MIT | 0.8.4 | https://registry.npmjs.org/fflate/-/fflate-0.8.4.tgz#package/esm/index.mjs |
| `npm/fflate/0.8.4/lib/node.cjs` | web | js | 96,984 | `079cdfff1df5f069af1899dc761f5fd0b1bce06808c9bb0bad1f465943ce066f` | MIT | 0.8.4 | https://registry.npmjs.org/fflate/-/fflate-0.8.4.tgz#package/lib/node.cjs |

### npm-file-saver

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/file-saver/2.0.5/dist/FileSaver.js` | web | js | 6,153 | `6060c139808ad689ae6f055ea65eb8eaa90314fcceda72af727a369a7e69f263` | MIT | 2.0.5 | https://registry.npmjs.org/file-saver/-/file-saver-2.0.5.tgz#package/dist/FileSaver.js |
| `npm/file-saver/2.0.5/dist/FileSaver.min.js` | web | js | 2,749 | `c68874cbaa2fd1650b7d770b328680ea765fb3376023cc3608427fde4f0d0481` | MIT | 2.0.5 | https://registry.npmjs.org/file-saver/-/file-saver-2.0.5.tgz#package/dist/FileSaver.min.js |
| `npm/file-saver/2.0.5/dist/FileSaver.min.js.map` | web | sourcemap | 10,452 | `b12f3dbb39290d0680d14e642afa9031ef6844e349d1227f56179528c2f63b9a` | MIT | 2.0.5 | https://registry.npmjs.org/file-saver/-/file-saver-2.0.5.tgz#package/dist/FileSaver.min.js.map |

### npm-firebase

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/firebase/13.5.0/compat/app/dist/index.mjs.map` | web | sourcemap | 1,001 | `1c1b232bad4df2777b44439f7e98e9c304c6f0c252d64204818927e3a9a4948d` | Apache-2.0 | 13.5.0 | https://registry.npmjs.org/firebase/-/firebase-13.5.0.tgz#package/compat/app/dist/index.mjs.map |
| `npm/firebase/13.5.0/compat/dist/index.node.cjs` | web | js | 1,745 | `f8a9b7f746884e2102bfeb273160c5b20437a575fcfdd8ac4575834153d6be23` | Apache-2.0 | 13.5.0 | https://registry.npmjs.org/firebase/-/firebase-13.5.0.tgz#package/compat/dist/index.node.cjs |
| `npm/firebase/13.5.0/compat/dist/index.rn.cjs.js` | web | js | 1,668 | `517375cd3945de62f6c692e82c8351600203426727a5695ce9944386c10a2d31` | Apache-2.0 | 13.5.0 | https://registry.npmjs.org/firebase/-/firebase-13.5.0.tgz#package/compat/dist/index.rn.cjs.js |

### npm-flag-icons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/flag-icons/7.8.0/country.json` | web | json | 54,339 | `f77d56e2e09a879ebc773df804ec9de18613083ec389d3c03a6f84b770be8e12` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/country.json |
| `npm/flag-icons/7.8.0/css/flag-icons.css` | web | css | 33,583 | `a9714c1bf0cdd36b9f8b75b4a5db8e0829208042605f5336a8266c082afa9293` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/css/flag-icons.css |
| `npm/flag-icons/7.8.0/css/flag-icons.min.css` | web | css | 28,804 | `0af06658c1726b66a6f70e0e5fdae435abaf2b954ab5a37b4454a7e5a932c6e1` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/css/flag-icons.min.css |
| `npm/flag-icons/7.8.0/flags/1x1/bi.svg` | web | svg | 1,052 | `9508881d785b4c75ce629481da0d24669da4cc84432ec431aaa159e7e54fb6a4` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/flags/1x1/bi.svg |
| `npm/flag-icons/7.8.0/flags/1x1/ck.svg` | web | svg | 1,822 | `08e507c0bb8662a8c2d009f7cb499b51ebde14d40b54ab998fb078c745a96f48` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/flags/1x1/ck.svg |
| `npm/flag-icons/7.8.0/flags/1x1/pf.svg` | web | svg | 3,995 | `5de180b952196d7960db9803a4595bacc1705d3bc08f2526c948bebf2ecd2e6f` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/flags/1x1/pf.svg |
| `npm/flag-icons/7.8.0/flags/4x3/arab.svg` | web | svg | 23,182 | `d1ce678f778344edb099f242e91e602d2fca94f92a4b6bcb613bea633e6ce77f` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/flags/4x3/arab.svg |
| `npm/flag-icons/7.8.0/flags/4x3/bq-se.svg` | web | svg | 827 | `263828411ed327d70dbf295e5b596ed2daadccf95ecb16188d8d83fd8e939775` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/flags/4x3/bq-se.svg |
| `npm/flag-icons/7.8.0/flags/4x3/fo.svg` | web | svg | 555 | `ec85991b8a9255cae6ea4241413ae3bd836d8afd985cc3a6cc5f91a37a00a1b4` | MIT | 7.8.0 | https://registry.npmjs.org/flag-icons/-/flag-icons-7.8.0.tgz#package/flags/4x3/fo.svg |

### npm-flatpickr

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/flatpickr/4.6.13/dist/flatpickr.css` | web | css | 19,119 | `59fb50e64df2da2a59276044916e40f4f0ed46850941439e61672b15bd44d07e` | MIT | 4.6.13 | https://registry.npmjs.org/flatpickr/-/flatpickr-4.6.13.tgz#package/dist/flatpickr.css |
| `npm/flatpickr/4.6.13/dist/l10n/ar.js` | web | js | 1,928 | `ae0584eb50898ce251667bdcb3eae30f9ea1eb009af6b87773f1a9fb87bae90b` | MIT | 4.6.13 | https://registry.npmjs.org/flatpickr/-/flatpickr-4.6.13.tgz#package/dist/l10n/ar.js |
| `npm/flatpickr/4.6.13/dist/l10n/id.js` | web | js | 1,648 | `72f1c2a479adf44a8a7ec05e0c73ae8c8951e7067c5b2decf7475ad4bdec1a47` | MIT | 4.6.13 | https://registry.npmjs.org/flatpickr/-/flatpickr-4.6.13.tgz#package/dist/l10n/id.js |
| `npm/flatpickr/4.6.13/dist/themes/airbnb.css` | web | css | 21,436 | `2e667bc2789c175181a4a37186139446bb535d797bbe08e536d17255c8d9b079` | MIT | 4.6.13 | https://registry.npmjs.org/flatpickr/-/flatpickr-4.6.13.tgz#package/dist/themes/airbnb.css |
| `npm/flatpickr/4.6.13/dist/themes/confetti.css` | web | css | 19,308 | `78fac4ebabd5d782a9aaae0aa663750bb930f0948fbcd7f4d9a5c841edebae61` | MIT | 4.6.13 | https://registry.npmjs.org/flatpickr/-/flatpickr-4.6.13.tgz#package/dist/themes/confetti.css |

### npm-flickity

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/flickity/3.0.0/dist/flickity.css` | web | css | 2,746 | `0e9423b7fe2728f61f0a67b6acbc12e499bc200cd75c26946a8e9cfff3de7c4d` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/dist/flickity.css |
| `npm/flickity/3.0.0/dist/flickity.min.css` | web | css | 2,045 | `213822a69075a8b0326776c8cf004734eb9080e608537dfc92a8aa34be27fc4d` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/dist/flickity.min.css |
| `npm/flickity/3.0.0/dist/flickity.pkgd.js` | web | js | 95,083 | `455914ebe87260aa40df08b70b73c4d4ce1fedb684aa972a946e89323d8558a3` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/dist/flickity.pkgd.js |
| `npm/flickity/3.0.0/dist/flickity.pkgd.min.js` | web | js | 44,784 | `2bc5dfca5a298a30ab4bb2b7009945dc0d5f50d9ccf1af66d1ca3b565e90924c` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/dist/flickity.pkgd.min.js |
| `npm/flickity/3.0.0/sandbox/adaptive-height.html` | web | html | 2,851 | `e8bd350a7976d22dfd72c1ee90b412796e502e9016d1f3b1261798dba816d63e` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/adaptive-height.html |
| `npm/flickity/3.0.0/sandbox/basic.html` | web | html | 4,682 | `0f8b2bf65bd30022ef6ba437a67ff37e85f511f4dd6831a9d13d013a84608eb7` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/basic.html |
| `npm/flickity/3.0.0/sandbox/group-cells.html` | web | html | 2,290 | `10a947c61cfdf0443f729a2d94accb851f86b8e9eaaeec30a64bfef02a33b234` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/group-cells.html |
| `npm/flickity/3.0.0/sandbox/media.html` | web | html | 5,217 | `2d244d68dfa9f95d6ebcdb8043df7204868696fdb4c811bd88f7895314981c94` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/media.html |
| `npm/flickity/3.0.0/sandbox/right-to-left.html` | web | html | 1,686 | `915967a209bde103b877882304d8343f60c97dc796526180fcd41e56c993a88c` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/right-to-left.html |
| `npm/flickity/3.0.0/sandbox/sandbox.css` | web | css | 1,709 | `8c0ffa5606eceffb224c6bd4d560c7b1b2622b2ea950e1aee29bd53558c8d7a8` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/sandbox.css |
| `npm/flickity/3.0.0/sandbox/tricky-drag.html` | web | html | 2,002 | `9d9667ed7a97cfcfd2aa087576e0a9bf93be3350db11ab81159e902e5245b402` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/flickity/-/flickity-3.0.0.tgz#package/sandbox/tricky-drag.html |

### npm-font-awesome

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/font-awesome/4.7.0/css/font-awesome.css` | web | css | 37,414 | `36e0a7e08bee65774168528938072c536437669c1b7458ac77976ec788e4439c` | (OFL-1.1 AND MIT) | 4.7.0 | https://registry.npmjs.org/font-awesome/-/font-awesome-4.7.0.tgz#package/css/font-awesome.css |
| `npm/font-awesome/4.7.0/css/font-awesome.css.map` | web | sourcemap | 21,778 | `3a758e98c9dd41b5a1474eb9fb6ad76ae5bf855af6a6c28c0a0af0b340c9860f` | (OFL-1.1 AND MIT) | 4.7.0 | https://registry.npmjs.org/font-awesome/-/font-awesome-4.7.0.tgz#package/css/font-awesome.css.map |
| `npm/font-awesome/4.7.0/css/font-awesome.min.css` | web | css | 31,000 | `799aeb25cc0373fdee0e1b1db7ad6c2f6a0e058dfadaa3379689f583213190bd` | (OFL-1.1 AND MIT) | 4.7.0 | https://registry.npmjs.org/font-awesome/-/font-awesome-4.7.0.tgz#package/css/font-awesome.min.css |
| `npm/font-awesome/4.7.0/fonts/FontAwesome.otf` | web | font | 134,808 | `444dd4366615ffc4a16d012b2fa90137065d3ccb410fa6fd5e4ddd7b5e4ffcd5` | (OFL-1.1 AND MIT) | 4.7.0 | https://registry.npmjs.org/font-awesome/-/font-awesome-4.7.0.tgz#package/fonts/FontAwesome.otf |
| `npm/font-awesome/4.7.0/fonts/fontawesome-webfont.svg` | web | svg | 444,379 | `ad6157926c1622ba4e1d03d478f1541368524bfc46f51e42fe0d945f7ef323e4` | (OFL-1.1 AND MIT) | 4.7.0 | https://registry.npmjs.org/font-awesome/-/font-awesome-4.7.0.tgz#package/fonts/fontawesome-webfont.svg |
| `npm/font-awesome/4.7.0/fonts/fontawesome-webfont.ttf` | web | font | 165,548 | `aa58f33f239a0fb02f5c7a6c45c043d7a9ac9a093335806694ecd6d4edc0d6a8` | (OFL-1.1 AND MIT) | 4.7.0 | https://registry.npmjs.org/font-awesome/-/font-awesome-4.7.0.tgz#package/fonts/fontawesome-webfont.ttf |

### npm-foundation-sites

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/foundation-sites/6.9.0/customizer/complete.json` | web | json | 791 | `bafaee83dde42adcf688b0c6db9e13c09da0027b93af0a963239905f13d7ac8c` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/customizer/complete.json |
| `npm/foundation-sites/6.9.0/dist/css/foundation-float.css` | web | css | 131,534 | `700b996a1326c49ace820a9054c28572f5ae9e8f4c1b907c4fee3cc812d594f8` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/css/foundation-float.css |
| `npm/foundation-sites/6.9.0/dist/css/foundation-rtl.css` | web | css | 161,472 | `ac5a8ae79af1ca1494f2cfed0e03942ae6c3e25c2674d7ad38be54e9974e3ae5` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/css/foundation-rtl.css |
| `npm/foundation-sites/6.9.0/dist/css/foundation.min.css` | web | css | 131,304 | `c500decbe33468e54180f1b6238850d810e85dcdfbea7f87f56bcb17051a51e4` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/css/foundation.min.css |
| `npm/foundation-sites/6.9.0/dist/js/plugins/foundation.equalizer.js` | web | js | 23,908 | `4f098556de1f7fb1b59a42bcbcc2b5088b59ca47f3b30b4533a1ed8a989d703e` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/js/plugins/foundation.equalizer.js |
| `npm/foundation-sites/6.9.0/dist/js/plugins/foundation.slider.js` | web | js | 52,291 | `4855f227a5e610bbdfcd6228a7ed130f64278121086cfcf4357bffcd54789149` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/js/plugins/foundation.slider.js |
| `npm/foundation-sites/6.9.0/dist/js/plugins/foundation.sticky.js` | web | js | 42,254 | `7de8dbbdaf62cf8234ec3a17eeaa8f14233e73fc192beb47a972c8321dc4c613` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/js/plugins/foundation.sticky.js |
| `npm/foundation-sites/6.9.0/dist/js/plugins/foundation.sticky.js.map` | web | sourcemap | 55,679 | `97aaf6f27aa50fe6c7033c0ce4f150be007a0b2994cc497d2e45337e59753716` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/dist/js/plugins/foundation.sticky.js.map |
| `npm/foundation-sites/6.9.0/docs/assets/img/icons/docked-expand-button.svg` | web | svg | 1,207 | `4280ced6cd1ccfea651edf1f33e52b023015761ae22fbfb15ca9eb7f055d2099` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/assets/img/icons/docked-expand-button.svg |
| `npm/foundation-sites/6.9.0/docs/assets/img/icons/facebook-icon.svg` | web | svg | 665 | `6a15b87863dc710576dbf5f22a3639aa889b724451fefa7c3d1aacbcd5d15c3c` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/assets/img/icons/facebook-icon.svg |
| `npm/foundation-sites/6.9.0/docs/assets/img/icons/logo-meteor.svg` | web | svg | 797 | `8de0801269a2fd936a88f4c0c804bff41419527c868409c0417f86d83307d099` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/assets/img/icons/logo-meteor.svg |
| `npm/foundation-sites/6.9.0/docs/layout/default.html` | web | html | 4,309 | `04aebccd7dd9e7755d775c988ca9892030e71c97493eb669add8ea6a8ccbea66` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/layout/default.html |
| `npm/foundation-sites/6.9.0/docs/partials/footer-contact.html` | web | html | 3,032 | `aec40fe65f14ad3ac26a451530cb0fd336a2e4dc0c09facdbe87ecd6a76e4e63` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/partials/footer-contact.html |
| `npm/foundation-sites/6.9.0/docs/partials/off-canvi.html` | web | html | 4,359 | `9e3bfc728c9637da520f5344850ffe52f3f56cd34326bf32c4c4196a81a79133` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/partials/off-canvi.html |
| `npm/foundation-sites/6.9.0/docs/partials/search-bar.html` | web | html | 1,646 | `b50ce8cc8f4e224c3b1b801a0fa49c9cd29c612ca746d89093fdf0155cae7fcd` | MIT | 6.9.0 | https://registry.npmjs.org/foundation-sites/-/foundation-sites-6.9.0.tgz#package/docs/partials/search-bar.html |

### npm-fp-ts

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/fp-ts/2.16.11/lib/Eq.js` | web | js | 6,380 | `3dd7a6057708d1385e345213cb3f1636cd9d72b803182f5592f9f18408793e78` | MIT | 2.16.11 | https://registry.npmjs.org/fp-ts/-/fp-ts-2.16.11.tgz#package/lib/Eq.js |
| `npm/fp-ts/2.16.11/lib/IO.js` | web | js | 10,105 | `b3433892f0617bf736b75654fae74d3ada7c6e863440b5d42d67efcda1f106ff` | MIT | 2.16.11 | https://registry.npmjs.org/fp-ts/-/fp-ts-2.16.11.tgz#package/lib/IO.js |

### npm-frappe-charts

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/frappe-charts/2.3.0/dist/frappe-charts.esm.js` | web | js | 109,973 | `4f2ad34aab2c513dd6fe46a4510b02a9b11f20f8229b9164f94347d213d720a8` | MIT | 2.3.0 | https://registry.npmjs.org/frappe-charts/-/frappe-charts-2.3.0.tgz#package/dist/frappe-charts.esm.js |
| `npm/frappe-charts/2.3.0/dist/frappe-charts.esm.js.map` | web | sourcemap | 286,668 | `c42700dae2d29ddc52a4d6f6495a75381bda54ea96ac06e55c7c0f495cf943d7` | MIT | 2.3.0 | https://registry.npmjs.org/frappe-charts/-/frappe-charts-2.3.0.tgz#package/dist/frappe-charts.esm.js.map |
| `npm/frappe-charts/2.3.0/dist/frappe-charts.min.css` | web | css | 5,778 | `a2576205c45b42387a268e2dde1edff8c037ae98fab565c7c417d09ced698668` | MIT | 2.3.0 | https://registry.npmjs.org/frappe-charts/-/frappe-charts-2.3.0.tgz#package/dist/frappe-charts.min.css |
| `npm/frappe-charts/2.3.0/src/css/chartsCss.js` | web | js | 1,730 | `fd1355a9cc9e53c20f36ce1f26573837aff1ba67e2bd838e83fb86db479aa226` | MIT | 2.3.0 | https://registry.npmjs.org/frappe-charts/-/frappe-charts-2.3.0.tgz#package/src/css/chartsCss.js |

### npm-github-markdown-css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/github-markdown-css/5.9.0/github-markdown-dark-colorblind.css` | web | css | 22,230 | `8e5a13543152e2d718a4e981cfe5792b6869ce1d77691d49c7b61e4c9b17a1f3` | MIT | 5.9.0 | https://registry.npmjs.org/github-markdown-css/-/github-markdown-css-5.9.0.tgz#package/github-markdown-dark-colorblind.css |
| `npm/github-markdown-css/5.9.0/github-markdown-dark.css` | web | css | 22,219 | `b45ead2db01f5856c4eb378f21f47da63f6b0ecf3be5d06385472164b7283df6` | MIT | 5.9.0 | https://registry.npmjs.org/github-markdown-css/-/github-markdown-css-5.9.0.tgz#package/github-markdown-dark.css |
| `npm/github-markdown-css/5.9.0/github-markdown-light-colorblind.css` | web | css | 22,230 | `6f5ef0c68cd861dc8ead2de603403074ba6c034c793500b22a4c553faa03c833` | MIT | 5.9.0 | https://registry.npmjs.org/github-markdown-css/-/github-markdown-css-5.9.0.tgz#package/github-markdown-light-colorblind.css |

### npm-glightbox

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/glightbox/3.3.1/dist/css/glightbox.css` | web | css | 17,372 | `f610e11d92a58d4b7962bc085bf2fb360f5008ed15edd13318ef5dbe00770267` | MIT | 3.3.1 | https://registry.npmjs.org/glightbox/-/glightbox-3.3.1.tgz#package/dist/css/glightbox.css |
| `npm/glightbox/3.3.1/dist/css/glightbox.min.css` | web | css | 13,749 | `6d3f62d4d17969f9c70e9438cf671004725019e868123f2ebc295a006f8d5d2d` | MIT | 3.3.1 | https://registry.npmjs.org/glightbox/-/glightbox-3.3.1.tgz#package/dist/css/glightbox.min.css |
| `npm/glightbox/3.3.1/dist/js/glightbox.js` | web | js | 109,549 | `91d8c7ce3391bb981573e09a31ec85550ee40b0b99de55f540f76a9ef96c93d4` | MIT | 3.3.1 | https://registry.npmjs.org/glightbox/-/glightbox-3.3.1.tgz#package/dist/js/glightbox.js |
| `npm/glightbox/3.3.1/dist/js/glightbox.min.js` | web | js | 56,343 | `c67c59cdf980793b0216c9de9c6ebf688418838822af1e50b09439e3aa289ff3` | MIT | 3.3.1 | https://registry.npmjs.org/glightbox/-/glightbox-3.3.1.tgz#package/dist/js/glightbox.min.js |
| `npm/glightbox/3.3.1/src/postcss/glightbox.css` | web | css | 12,931 | `277f2e31c06e73884bd4d64a816b91458527823fe9cd412d4719c082aca3a56c` | MIT | 3.3.1 | https://registry.npmjs.org/glightbox/-/glightbox-3.3.1.tgz#package/src/postcss/glightbox.css |

### npm-gridstack

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/gridstack/14.1.1/dist/gridstack.css` | web | css | 10,560 | `d2d7f5441e098520593e24668983e2c8ffaa937fbc37775c0bf1b382d6d56f34` | MIT | 14.1.1 | https://registry.npmjs.org/gridstack/-/gridstack-14.1.1.tgz#package/dist/gridstack.css |
| `npm/gridstack/14.1.1/dist/gridstack.min.css` | web | css | 6,138 | `74efc82159c5e8d28cb2cebd9f912be9d728bb07fa83896a6b62f4a843207126` | MIT | 14.1.1 | https://registry.npmjs.org/gridstack/-/gridstack-14.1.1.tgz#package/dist/gridstack.min.css |
| `npm/gridstack/14.1.1/dist/types.js` | web | js | 1,164 | `2fc746e429f8ef459f1175739b61a70b44e33f4903e80c02a492cc640f66d398` | MIT | 14.1.1 | https://registry.npmjs.org/gridstack/-/gridstack-14.1.1.tgz#package/dist/types.js |
| `npm/gridstack/14.1.1/dist/utils.js` | web | js | 27,948 | `641f43e2e43ef1643fb3cf066a57fa705433e0cbbda64cb4b69bf4290f410657` | MIT | 14.1.1 | https://registry.npmjs.org/gridstack/-/gridstack-14.1.1.tgz#package/dist/utils.js |

### npm-gsap

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/gsap/3.15.1/dist/EasePack.min.js.map` | web | sourcemap | 9,011 | `8ed3f322e385c5244a7a30778b90dc181b8cb904f25f073cd01f7581bd28b168` | Standard 'no charge' license: https://gsap.com/standard-license. | 3.15.1 | https://registry.npmjs.org/gsap/-/gsap-3.15.1.tgz#package/dist/EasePack.min.js.map |
| `npm/gsap/3.15.1/dist/EaselPlugin.min.js` | web | js | 4,826 | `e8dac2dd3861f834f4644c5ce4e3d625c4780b5a8378ab13ba971948f2ce4e68` | Standard 'no charge' license: https://gsap.com/standard-license. | 3.15.1 | https://registry.npmjs.org/gsap/-/gsap-3.15.1.tgz#package/dist/EaselPlugin.min.js |
| `npm/gsap/3.15.1/dist/MorphSVGPlugin.min.js` | web | js | 21,195 | `94274c58a52c17643cedcd08144e3d8dc5b05dde975c39abf7069f9ee5884fe3` | Standard 'no charge' license: https://gsap.com/standard-license. | 3.15.1 | https://registry.npmjs.org/gsap/-/gsap-3.15.1.tgz#package/dist/MorphSVGPlugin.min.js |
| `npm/gsap/3.15.1/dist/PhysicsPropsPlugin.min.js` | web | js | 1,989 | `c1f21f6a8bc0e090b054237569fbb633179f2889953a400bd51ca24bb5cfaa7e` | Standard 'no charge' license: https://gsap.com/standard-license. | 3.15.1 | https://registry.npmjs.org/gsap/-/gsap-3.15.1.tgz#package/dist/PhysicsPropsPlugin.min.js |

### npm-hammerjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/hammerjs/2.0.10/src/input/singletouch.js` | web | js | 1,701 | `a9b39a9823dbf0c0df53f37ecdc06156c8eca72bfd8b50995a678c482eaddff7` | MIT | 2.0.10 | https://registry.npmjs.org/hammerjs/-/hammerjs-2.0.10.tgz#package/src/input/singletouch.js |
| `npm/hammerjs/2.0.10/src/recognizers/tap.js` | web | js | 3,669 | `3209c3e8e37ce2eb0388d713ac578ae5fce53f87185ec106bcd068963788ad4d` | MIT | 2.0.10 | https://registry.npmjs.org/hammerjs/-/hammerjs-2.0.10.tgz#package/src/recognizers/tap.js |

### npm-handlebars

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/handlebars/4.7.10/lib/handlebars/base.js` | web | js | 2,504 | `4b102e57f522f8da9086b808d39f3f70b501fcfded4d3ec2972e81e335813d2e` | MIT | 4.7.10 | https://registry.npmjs.org/handlebars/-/handlebars-4.7.10.tgz#package/lib/handlebars/base.js |
| `npm/handlebars/4.7.10/lib/handlebars/compiler/whitespace-control.js` | web | js | 6,771 | `924d1285020b5f62d89b9ba3f161ae0828ac47f3fff9f1f1c73659d5bf3653e0` | MIT | 4.7.10 | https://registry.npmjs.org/handlebars/-/handlebars-4.7.10.tgz#package/lib/handlebars/compiler/whitespace-control.js |

### npm-handsontable

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/handsontable/19.0.0/dist/manifest.json` | web | json | 61,170 | `59a39b6498369317974b4639c4e73b361e087e52ed3d1c7c6a5b629e224a6180` | SEE LICENSE IN LICENSE.txt | 19.0.0 | https://registry.npmjs.org/handsontable/-/handsontable-19.0.0.tgz#package/dist/manifest.json |
| `npm/handsontable/19.0.0/dist/themes/static/variables/colors/classic.min.js` | web | js | 3,153 | `0f1cfec5f6f9c6b7538156968b3bb55fecd61710869a71c3e8b7932020cb1f20` | SEE LICENSE IN LICENSE.txt | 19.0.0 | https://registry.npmjs.org/handsontable/-/handsontable-19.0.0.tgz#package/dist/themes/static/variables/colors/classic.min.js |
| `npm/handsontable/19.0.0/dist/themes/static/variables/colors/shadcn.js` | web | js | 5,682 | `4053a1fc0fbe01ad95af8ecdaab85fcd8b5c352f58487479c5d46891bd762acd` | SEE LICENSE IN LICENSE.txt | 19.0.0 | https://registry.npmjs.org/handsontable/-/handsontable-19.0.0.tgz#package/dist/themes/static/variables/colors/shadcn.js |
| `npm/handsontable/19.0.0/styles/handsontable.css` | web | css | 192,561 | `f6724da09e6927100d103f144f0facd8d4b018100350a172029d0fb00fbff623` | SEE LICENSE IN LICENSE.txt | 19.0.0 | https://registry.npmjs.org/handsontable/-/handsontable-19.0.0.tgz#package/styles/handsontable.css |
| `npm/handsontable/19.0.0/styles/ht-theme-classic.min.css` | web | css | 44,350 | `ce1b1c07900310f6c4099df5f95658e8a0e6c77fbfd9bcd3d9a4db20bf0cfef2` | SEE LICENSE IN LICENSE.txt | 19.0.0 | https://registry.npmjs.org/handsontable/-/handsontable-19.0.0.tgz#package/styles/ht-theme-classic.min.css |
| `npm/handsontable/19.0.0/styles/ht-theme-main.css` | web | css | 46,180 | `6d6ee3a859c32cf81dbb35b19897ff484aa767c23122b04777d5823ff59b8bea` | SEE LICENSE IN LICENSE.txt | 19.0.0 | https://registry.npmjs.org/handsontable/-/handsontable-19.0.0.tgz#package/styles/ht-theme-main.css |

### npm-hash-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/hash-wasm/4.13.0/biome.json` | web | json | 690 | `3cbc171826935fd5e39d5d74a2251cf7f0e902cd08d2170cb0c53bdb9764a38f` | MIT | 4.13.0 | https://registry.npmjs.org/hash-wasm/-/hash-wasm-4.13.0.tgz#package/biome.json |
| `npm/hash-wasm/4.13.0/dist/blake3.umd.min.js` | web | js | 21,722 | `a474fa8dfc7fb5db92ca5f2534bef28bcac02a19c5b622cd27852444f50ff9dc` | MIT | 4.13.0 | https://registry.npmjs.org/hash-wasm/-/hash-wasm-4.13.0.tgz#package/dist/blake3.umd.min.js |
| `npm/hash-wasm/4.13.0/dist/index.umd.js` | web | js | 283,877 | `e17882b2e4c8d67d696fb331273d2715e10fbb0d76fd8b8bf9a8153259479c8c` | MIT | 4.13.0 | https://registry.npmjs.org/hash-wasm/-/hash-wasm-4.13.0.tgz#package/dist/index.umd.js |

### npm-heroicons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/heroicons/2.2.0/20/solid/academic-cap.svg` | web | svg | 1,066 | `5708e70472dc35ee3f2a682cd6bcaf317efd906230fb4577de542f21507b195a` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/20/solid/academic-cap.svg |
| `npm/heroicons/2.2.0/20/solid/archive-box-x-mark.svg` | web | svg | 534 | `0c54d64c8341e94607b2003c69bf081dde5d80e1203c943745789563b5d417a1` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/20/solid/archive-box-x-mark.svg |
| `npm/heroicons/2.2.0/24/outline/chat-bubble-oval-left-ellipsis.svg` | web | svg | 640 | `2af4c6aadebb788d57952f99e4d7e504ea38f8bb99d6158418aa6ca2f95e673a` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/24/outline/chat-bubble-oval-left-ellipsis.svg |
| `npm/heroicons/2.2.0/24/outline/inbox.svg` | web | svg | 584 | `b8403f003a21d927fd0be3217626f53bd47fdaa1e6b519586aba963325cba9f5` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/24/outline/inbox.svg |
| `npm/heroicons/2.2.0/24/solid/cpu-chip.svg` | web | svg | 787 | `74147850b76d732df2602de5fd293d575e0e9ee9a55e3cdf8c617f8b7924bdcc` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/24/solid/cpu-chip.svg |
| `npm/heroicons/2.2.0/24/solid/phone-arrow-down-left.svg` | web | svg | 716 | `2310164054df1222cd7c879e051fd961021d28dbb8b6ea41dc2dec20ee356af1` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/24/solid/phone-arrow-down-left.svg |
| `npm/heroicons/2.2.0/24/solid/wallet.svg` | web | svg | 520 | `d2821968852037ceff32d890dbed8cca6ec728988f688c10b5d85f35e7c1939d` | MIT | 2.2.0 | https://registry.npmjs.org/heroicons/-/heroicons-2.2.0.tgz#package/24/solid/wallet.svg |

### npm-highcharts

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/highcharts/13.1.1/css/highcharts.css` | web | css | 30,325 | `03251d5e9670970333468997a796890bf9a64abd566a97d0579089b14347a48b` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/css/highcharts.css |
| `npm/highcharts/13.1.1/css/stocktools/gui.css` | web | css | 6,942 | `8a3aa7debbf3cfe613a286bda6b74e00d8cb14ceb6bea0e66de296afc74f0748` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/css/stocktools/gui.css |
| `npm/highcharts/13.1.1/css/themes/dark-unica.css` | web | css | 2,031 | `d683564e65682c16c1fec49e75c9a4dec19bad2ee5d93953489933ddd5c1dcf2` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/css/themes/dark-unica.css |
| `npm/highcharts/13.1.1/es-modules/Data/Converters/CSVConverter.js` | web | js | 12,564 | `fa86181bfe57e15b77f2afeccc37a386dbf4288b349e7f21650e418f0a64c7e3` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/es-modules/Data/Converters/CSVConverter.js |
| `npm/highcharts/13.1.1/esm/indicators/ao.js` | web | js | 2,085 | `706e74391aa4c6e83b0e2911939da2286ac685808a77052a91769d853bb09e69` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/esm/indicators/ao.js |
| `npm/highcharts/13.1.1/gfx/stock-icons/fullscreen.svg` | web | svg | 994 | `99212b26a3edba51f8bd56a1e315c20ee3c1f58dd349b23bec26e8ec1e473701` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/gfx/stock-icons/fullscreen.svg |
| `npm/highcharts/13.1.1/gfx/stock-icons/panning.svg` | web | svg | 1,306 | `7b21d7937dbaca825fa0d244a54503aa286ef055e6cde14e45bd28149629446a` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/gfx/stock-icons/panning.svg |
| `npm/highcharts/13.1.1/gfx/stock-icons/parallel-channel.svg` | web | svg | 1,150 | `c7109816724159e73b90444834f1044194da7bb38292e61c4823ac3265256874` | https://www.highcharts.com/license | 13.1.1 | https://registry.npmjs.org/highcharts/-/highcharts-13.1.1.tgz#package/gfx/stock-icons/parallel-channel.svg |

### npm-highlight.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/highlight.js/11.12.0/es/languages/freedesktop.js` | web | js | 1,881 | `9770448d894c5425535772a1ddb38e963e197c71f884cfd70faea366800413ac` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/es/languages/freedesktop.js |
| `npm/highlight.js/11.12.0/es/languages/nsis.js` | web | js | 10,703 | `5e2130b0ea5d819c5699140e01c27abf88b6d0a0af235b40f23286679c115d59` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/es/languages/nsis.js |
| `npm/highlight.js/11.12.0/lib/languages/thrift.js` | web | js | 1,429 | `b658de7cd2bfec8e9ca53097657b95a03f0c6db987ac588996682c9a7b48d982` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/lib/languages/thrift.js |
| `npm/highlight.js/11.12.0/styles/base16/cupcake.min.css` | web | css | 1,400 | `a77a54e5d821032ac0f966b437da0950c5ed26dd613d4d711da739eb2ccbe525` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/styles/base16/cupcake.min.css |
| `npm/highlight.js/11.12.0/styles/base16/default-light.min.css` | web | css | 1,406 | `cec366ce16e89d95f93ae1059465b4d445335345583bb0d981476504b760e649` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/styles/base16/default-light.min.css |
| `npm/highlight.js/11.12.0/styles/base16/eighties.min.css` | web | css | 1,380 | `f6b9bdd7f9555d45f261af1a3ed4f4eacbddb80ba697d56364dd895df9706de1` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/styles/base16/eighties.min.css |
| `npm/highlight.js/11.12.0/types/index.d.ts` | web | source | 9,537 | `fe8192c4ea5a409aca0bd1ec9a9474890e5480ee67604be88a653173dcdcb006` | BSD-3-Clause | 11.12.0 | https://registry.npmjs.org/highlight.js/-/highlight.js-11.12.0.tgz#package/types/index.d.ts |

### npm-hls.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/hls.js/1.7.5/dist/hls.js.d.ts` | web | source | 203,024 | `9b914d5e7abbb7d41e668e337edd67f3a697d97a84e2e6006f3fb894bdfda737` | Apache-2.0 | 1.7.5 | https://registry.npmjs.org/hls.js/-/hls.js-1.7.5.tgz#package/dist/hls.js.d.ts |
| `npm/hls.js/1.7.5/dist/hls.js.map` | web | sourcemap | 3,519,674 | `e3125cb2bab95b8a5271de6f2087fc82c9b37d7a72ab4ff3de2509353031cbbf` | Apache-2.0 | 1.7.5 | https://registry.npmjs.org/hls.js/-/hls.js-1.7.5.tgz#package/dist/hls.js.map |
| `npm/hls.js/1.7.5/dist/hls.light.js` | web | js | 1,083,591 | `2558a86af3555235d253f3d73a9af8a7668ad00297dfb9b20fa2754a7f4af0dc` | Apache-2.0 | 1.7.5 | https://registry.npmjs.org/hls.js/-/hls.js-1.7.5.tgz#package/dist/hls.light.js |
| `npm/hls.js/1.7.5/dist/hls.light.min.mjs` | web | js | 374,807 | `963b9f6d1ada1a71db6b57eaa548c1b71f48a4c249940b2a0b487b1f668c98ba` | Apache-2.0 | 1.7.5 | https://registry.npmjs.org/hls.js/-/hls.js-1.7.5.tgz#package/dist/hls.light.min.mjs |
| `npm/hls.js/1.7.5/dist/hls.min.mjs` | web | js | 597,972 | `64d469ad9bb075166d42348a6b71e41239835bbb0c30af7e47ec492203adb849` | Apache-2.0 | 1.7.5 | https://registry.npmjs.org/hls.js/-/hls.js-1.7.5.tgz#package/dist/hls.min.mjs |

### npm-hover.css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/hover.css/2.3.2/Gruntfile.js` | web | js | 2,200 | `5fb2db0c9f9515b0c0008217e757904765fe441799b8a2b8e0660a00389c4b40` | unspecified in package.json | 2.3.2 | https://registry.npmjs.org/hover.css/-/hover.css-2.3.2.tgz#package/Gruntfile.js |
| `npm/hover.css/2.3.2/css/demo-page.css` | web | css | 10,153 | `55accfbfd0ce5865fbee1faaeb04eddb706b8f50503d472ff90c44d0af12b79a` | unspecified in package.json | 2.3.2 | https://registry.npmjs.org/hover.css/-/hover.css-2.3.2.tgz#package/css/demo-page.css |
| `npm/hover.css/2.3.2/css/hover-min.css` | web | css | 95,290 | `a95d1a64e8be459dfb23a538ca150311f9dec901557b113da4b78b1e255ce91e` | unspecified in package.json | 2.3.2 | https://registry.npmjs.org/hover.css/-/hover.css-2.3.2.tgz#package/css/hover-min.css |
| `npm/hover.css/2.3.2/css/hover.css` | web | css | 118,849 | `cf5078923f440eaa39761279a1e0a9e7ebd7246b1468ac30ab58b4e78f97cab9` | unspecified in package.json | 2.3.2 | https://registry.npmjs.org/hover.css/-/hover.css-2.3.2.tgz#package/css/hover.css |
| `npm/hover.css/2.3.2/index.html` | web | html | 20,010 | `38a89a7e6fe022f32035b63c1be0c868b4e5145e7de1ec7d4e67471f91cbc678` | unspecified in package.json | 2.3.2 | https://registry.npmjs.org/hover.css/-/hover.css-2.3.2.tgz#package/index.html |

### npm-howler

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/howler/2.2.4/dist/howler.core.min.js` | web | js | 26,924 | `e7b836445d8c44bddc99b7678fa336a9d5c5ede27cc709c5fae8b1748ba7431b` | MIT | 2.2.4 | https://registry.npmjs.org/howler/-/howler-2.2.4.tgz#package/dist/howler.core.min.js |
| `npm/howler/2.2.4/dist/howler.min.js` | web | js | 36,173 | `736c339444c88baad593e24afdf1d6e8f574019b4e37a110ecb453ff745ffd41` | MIT | 2.2.4 | https://registry.npmjs.org/howler/-/howler-2.2.4.tgz#package/dist/howler.min.js |

### npm-html2canvas

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/html2canvas/1.4.1/dist/html2canvas.esm.js` | web | js | 410,432 | `c3b0b8b257996d79b5e362d2aee2411ff74fd23e984e9900f5ba005ea4753d64` | MIT | 1.4.1 | https://registry.npmjs.org/html2canvas/-/html2canvas-1.4.1.tgz#package/dist/html2canvas.esm.js |
| `npm/html2canvas/1.4.1/dist/lib/css/property-descriptors/word-break.js` | web | js | 846 | `da0ee4637bc8c50915db4f96927050cdd82bbd5f18baa7f957f576a7d40af295` | MIT | 1.4.1 | https://registry.npmjs.org/html2canvas/-/html2canvas-1.4.1.tgz#package/dist/lib/css/property-descriptors/word-break.js |

### npm-htmx.org

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/htmx.org/2.0.11/dist/ext/client-side-templates.js` | web | js | 4,512 | `cb05c652bae6f5baf41770c39c368ad8daecfe8540637e7f35fd6cccff17494b` | 0BSD | 2.0.11 | https://registry.npmjs.org/htmx.org/-/htmx.org-2.0.11.tgz#package/dist/ext/client-side-templates.js |
| `npm/htmx.org/2.0.11/dist/ext/debug.js` | web | js | 551 | `f21a0c88e1f63a58384ee59fe7ee809661663b90b9559a3fd7eaf84e35eddd21` | 0BSD | 2.0.11 | https://registry.npmjs.org/htmx.org/-/htmx.org-2.0.11.tgz#package/dist/ext/debug.js |
| `npm/htmx.org/2.0.11/dist/ext/path-params.js` | web | js | 700 | `d9f57adf92d6700224fbff82d10c2676f1c728609adbdaa0293ba1e7f62b4ffb` | 0BSD | 2.0.11 | https://registry.npmjs.org/htmx.org/-/htmx.org-2.0.11.tgz#package/dist/ext/path-params.js |
| `npm/htmx.org/2.0.11/dist/htmx.esm.d.ts` | web | source | 7,688 | `bdd6a73baa16cc0e10e892e3d7a7ebe9119d1d6761c6c6b8b42a4f98b53a338a` | 0BSD | 2.0.11 | https://registry.npmjs.org/htmx.org/-/htmx.org-2.0.11.tgz#package/dist/htmx.esm.d.ts |
| `npm/htmx.org/2.0.11/editors/jetbrains/htmx.web-types.json` | web | json | 60,476 | `ce7793ca6ca42ce45eabc91003aed246789cec627b0392fbb203a83c61db3684` | 0BSD | 2.0.11 | https://registry.npmjs.org/htmx.org/-/htmx.org-2.0.11.tgz#package/editors/jetbrains/htmx.web-types.json |

### npm-hyperapp

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/hyperapp/2.0.22/index.d.ts` | web | source | 8,393 | `28d6ccf9dfb5f5c5085fc10a08729f1529d4a2cfa48586a9798709127b2d133f` | MIT | 2.0.22 | https://registry.npmjs.org/hyperapp/-/hyperapp-2.0.22.tgz#package/index.d.ts |
| `npm/hyperapp/2.0.22/index.js` | web | js | 10,273 | `975dd5b1b45f27e2897d658ca58e8d4f0c71567feff6df22048ff2ff205fc9ea` | MIT | 2.0.22 | https://registry.npmjs.org/hyperapp/-/hyperapp-2.0.22.tgz#package/index.js |

### npm-i18n-iso-countries

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/i18n-iso-countries/7.14.0/index.js` | web | js | 9,519 | `5df623251c0f7a74b167c0a65e113ff53e90eb0858fce3072cf79d70e9e13734` | MIT | 7.14.0 | https://registry.npmjs.org/i18n-iso-countries/-/i18n-iso-countries-7.14.0.tgz#package/index.js |
| `npm/i18n-iso-countries/7.14.0/langs/es.json` | web | json | 6,259 | `be537177022e360ce5e684ee2a7f71d9e975da3782bb7a70464b98a93f1d52b2` | MIT | 7.14.0 | https://registry.npmjs.org/i18n-iso-countries/-/i18n-iso-countries-7.14.0.tgz#package/langs/es.json |
| `npm/i18n-iso-countries/7.14.0/langs/ha.json` | web | json | 6,100 | `d0d2f7e5f80031938f54ec421f275846c788a7deae94a691dabf797c06fefe7a` | MIT | 7.14.0 | https://registry.npmjs.org/i18n-iso-countries/-/i18n-iso-countries-7.14.0.tgz#package/langs/ha.json |
| `npm/i18n-iso-countries/7.14.0/langs/ps.json` | web | json | 7,747 | `29a6573acf277f923c82f2461a35ede54dcbcc1eb7282a6933cc489e64b1a44c` | MIT | 7.14.0 | https://registry.npmjs.org/i18n-iso-countries/-/i18n-iso-countries-7.14.0.tgz#package/langs/ps.json |
| `npm/i18n-iso-countries/7.14.0/langs/ur.json` | web | json | 7,894 | `9111dd45f60774cd8ab534bc2704f348eac09b96c3bcc4f1038bd93d53e136fe` | MIT | 7.14.0 | https://registry.npmjs.org/i18n-iso-countries/-/i18n-iso-countries-7.14.0.tgz#package/langs/ur.json |

### npm-idb

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/idb/8.0.4/build/index.cjs` | web | js | 11,653 | `14c54dff63a37ef60d8af264781f72152f371c24a990ae86c480b002ad41edc6` | ISC | 8.0.4 | https://registry.npmjs.org/idb/-/idb-8.0.4.tgz#package/build/index.cjs |
| `npm/idb/8.0.4/build/umd.js` | web | js | 3,672 | `84a1b83a821969a36592964874997757d8bde798dc1b89a5891391bd29e5c08c` | ISC | 8.0.4 | https://registry.npmjs.org/idb/-/idb-8.0.4.tgz#package/build/umd.js |

### npm-imagesloaded

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/imagesloaded/5.0.0/imagesloaded.js` | web | js | 9,537 | `ff12ff4eb080ba7e9716294209c4bc04b51903a8b93053aa008333818f7b5625` | MIT | 5.0.0 | https://registry.npmjs.org/imagesloaded/-/imagesloaded-5.0.0.tgz#package/imagesloaded.js |
| `npm/imagesloaded/5.0.0/imagesloaded.pkgd.min.js` | web | js | 5,485 | `86dacb15f649eafe6e74e1bede434b20d20a87682fa0aab01211d87d34cc2027` | MIT | 5.0.0 | https://registry.npmjs.org/imagesloaded/-/imagesloaded-5.0.0.tgz#package/imagesloaded.pkgd.min.js |

### npm-immer

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/immer/11.2.14/dist/cjs/immer.cjs.development.js` | web | js | 57,663 | `7c1bfaebe4c816921d3b5976c74402442c982cc12070228da631dc320c0f1da9` | MIT | 11.2.14 | https://registry.npmjs.org/immer/-/immer-11.2.14.tgz#package/dist/cjs/immer.cjs.development.js |
| `npm/immer/11.2.14/dist/immer.legacy-esm.js` | web | js | 57,752 | `98bc833efa24c0e6e1889e6e49f34493a37db5567a88f73b62b845e1e09d27b7` | MIT | 11.2.14 | https://registry.npmjs.org/immer/-/immer-11.2.14.tgz#package/dist/immer.legacy-esm.js |
| `npm/immer/11.2.14/dist/immer.legacy-esm.js.map` | web | sourcemap | 136,272 | `590bb613c0b81da40e535a5a5709e1a761cd8be820904f39048334a9ead8934f` | MIT | 11.2.14 | https://registry.npmjs.org/immer/-/immer-11.2.14.tgz#package/dist/immer.legacy-esm.js.map |
| `npm/immer/11.2.14/dist/immer.production.mjs` | web | js | 17,787 | `e299680f75273662fd6a0bda63734ebba00b1e01b9375caf836bfc64a115db74` | MIT | 11.2.14 | https://registry.npmjs.org/immer/-/immer-11.2.14.tgz#package/dist/immer.production.mjs |

### npm-immutable

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/immutable/5.2.1/dist/immutable.js` | web | js | 212,332 | `fd8fcb5eb4c462e850ceaf5864a79aa948f567c559d793a3d4fc026936db0b1f` | MIT | 5.2.1 | https://registry.npmjs.org/immutable/-/immutable-5.2.1.tgz#package/dist/immutable.js |
| `npm/immutable/5.2.1/dist/immutable.min.js` | web | js | 68,718 | `ee1d9d3ea3ef82ee4efeb9fda2beac0aed71b8ac675d09ba0968bb2ba6a01950` | MIT | 5.2.1 | https://registry.npmjs.org/immutable/-/immutable-5.2.1.tgz#package/dist/immutable.min.js |

### npm-inferno

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/inferno/10.0.1/dist/core/implementation.d.ts` | web | source | 2,835 | `307a08c1287ce9a75a3bef318d8b68cdf2febc9a97d4c9f4b8320c9eead4108e` | MIT | 10.0.1 | https://registry.npmjs.org/inferno/-/inferno-10.0.1.tgz#package/dist/core/implementation.d.ts |
| `npm/inferno/10.0.1/dist/index.dev.mjs` | web | js | 109,560 | `bca9b1dd8e01f8c24bfc4d3e7191f7bc1c70b94bc7c671b3f5e57c0f54283e06` | MIT | 10.0.1 | https://registry.npmjs.org/inferno/-/inferno-10.0.1.tgz#package/dist/index.dev.mjs |
| `npm/inferno/10.0.1/dist/inferno.js` | web | js | 122,472 | `fa3cd159fd6c7f31d982ed1ff549350261174d75e35329271e57445e53ce12ec` | MIT | 10.0.1 | https://registry.npmjs.org/inferno/-/inferno-10.0.1.tgz#package/dist/inferno.js |
| `npm/inferno/10.0.1/dist/inferno.min.js` | web | js | 26,335 | `09a756015b763f556fed4a6ba097987c0be9c13bf3621ac53bdd2eed3c60f430` | MIT | 10.0.1 | https://registry.npmjs.org/inferno/-/inferno-10.0.1.tgz#package/dist/inferno.min.js |

### npm-interactjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/interactjs/1.10.29/dist/interact.js` | web | js | 256,708 | `ee8f57ac6132e98d51c6413967f5a78b4b384d0b9176d2eeeca70f5e0d05d94f` | MIT | 1.10.29 | https://registry.npmjs.org/interactjs/-/interactjs-1.10.29.tgz#package/dist/interact.js |
| `npm/interactjs/1.10.29/dist/interact.min.js` | web | js | 99,341 | `23253ceb2b0c9769261937425c21e54a2933ddb53d931d02a595de479dc71dc4` | MIT | 1.10.29 | https://registry.npmjs.org/interactjs/-/interactjs-1.10.29.tgz#package/dist/interact.min.js |

### npm-ionicons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ionicons/8.1.1/dist/cheatsheet.html` | web | html | 882,790 | `c1262f7d00c48a77381bcb5400152069d357ac9447062fd2341edf6cad6f57f4` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/cheatsheet.html |
| `npm/ionicons/8.1.1/dist/collection/components/icon/icon.css` | web | css | 3,188 | `087428680000bfd2c6e89bb45407f91fb64d13c9df80258dc1a966eeb8cf52e6` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/collection/components/icon/icon.css |
| `npm/ionicons/8.1.1/dist/collection/components/icon/request.js` | web | js | 3,240 | `f0232f8f974cade2ca6e99b7bdf8944dc4e025034c77e94659ce4af6f31fa040` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/collection/components/icon/request.js |
| `npm/ionicons/8.1.1/dist/collection/components/icon/svg/today.svg` | web | svg | 533 | `bebf13bef955c8fe13d0d40f2780255137ebae0545b92ea1010d896c12ae618a` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/collection/components/icon/svg/today.svg |
| `npm/ionicons/8.1.1/dist/esm/ion-icon.entry.js` | web | js | 14,966 | `63aa933b8f1990f5ac23fb5afc72c8f2a4ef0a31078100c24ad41fcfd2facf9b` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/esm/ion-icon.entry.js |
| `npm/ionicons/8.1.1/dist/ionicons.json` | web | json | 170,736 | `b9d6a7d1b05efea950da7a766e0d2944b57b3888f4c7986ab80eb01473c939b7` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/ionicons.json |
| `npm/ionicons/8.1.1/dist/ionicons.web-types.json` | web | json | 144,892 | `a5f0eb25b4c0ade15228ba7f4ef247c5d9ee926ccff112c84e89c4efb772c9e8` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/ionicons.web-types.json |
| `npm/ionicons/8.1.1/dist/ionicons/p-BrA1SDbb.js` | web | js | 1,642 | `73651b659d3da3426b30d2331598dc69a9eef5f0acad072beb83c533a094f15c` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/ionicons/p-BrA1SDbb.js |
| `npm/ionicons/8.1.1/dist/ionicons/svg/document-attach.svg` | web | svg | 731 | `df05e5b98c3ad34b3314e3aba0b383dba7496c1cde59af02c3fb9c349179fac5` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/ionicons/svg/document-attach.svg |
| `npm/ionicons/8.1.1/dist/ionicons/svg/flame-sharp.svg` | web | svg | 539 | `d7b3a563a305e1196435ee9639753275337f0f8ebd5c2df666db89b56a2f37ce` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/ionicons/svg/flame-sharp.svg |
| `npm/ionicons/8.1.1/dist/svg/settings-outline.svg` | web | svg | 1,296 | `3d133d253f3182bce6656c130c5d8f5771ff4550241db4f371f9aaa169692ea8` | MIT | 8.1.1 | https://registry.npmjs.org/ionicons/-/ionicons-8.1.1.tgz#package/dist/svg/settings-outline.svg |

### npm-isotope-layout

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/isotope-layout/3.0.6/dist/isotope.pkgd.js` | web | js | 91,398 | `699713f69dbd2387b7c3b57204bcdc3d86d3ac350718a7ad65a5293e0d2c53eb` | GPL-3.0 | 3.0.6 | https://registry.npmjs.org/isotope-layout/-/isotope-layout-3.0.6.tgz#package/dist/isotope.pkgd.js |
| `npm/isotope-layout/3.0.6/dist/isotope.pkgd.min.js` | web | js | 35,445 | `081ae9baaacc857c1c2cb51de6dbd0e1eb811c2761ef01a50df373f2f6eefe22` | GPL-3.0 | 3.0.6 | https://registry.npmjs.org/isotope-layout/-/isotope-layout-3.0.6.tgz#package/dist/isotope.pkgd.min.js |

### npm-joi

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/joi/18.3.2/lib/compile.js` | web | js | 8,040 | `11534bd13144314e9834742d46f051ff5ca0213f31af3975c5fe31933c253173` | BSD-3-Clause | 18.3.2 | https://registry.npmjs.org/joi/-/joi-18.3.2.tgz#package/lib/compile.js |
| `npm/joi/18.3.2/lib/messages.js` | web | js | 5,965 | `d422c8b9ed4f16378498d70e14811a31e31d52e0be1c992fd2b3aab95bc6a849` | BSD-3-Clause | 18.3.2 | https://registry.npmjs.org/joi/-/joi-18.3.2.tgz#package/lib/messages.js |

### npm-jolt-physics

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/jolt-physics/1.1.2/dist/jolt-physics.wasm-compat.js` | web | js | 3,235,858 | `c2555fa7fdc09ab079f8cdbe6faf8f2a2fea0c7fa8d078fc486101aea6e06b7e` | MIT | 1.1.2 | https://registry.npmjs.org/jolt-physics/-/jolt-physics-1.1.2.tgz#package/dist/jolt-physics.wasm-compat.js |

### npm-jotai

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/jotai/3.1.0/dist/vanilla/utils/atomWithDefault.js` | web | js | 749 | `cedee821ca9f747303fcadc6ace0e0d1b861e502de22d4a5eeefb4d023a28988` | MIT | 3.1.0 | https://registry.npmjs.org/jotai/-/jotai-3.1.0.tgz#package/dist/vanilla/utils/atomWithDefault.js |
| `npm/jotai/3.1.0/dist/vanilla/utils/splitAtom.js` | web | js | 6,678 | `6e2a47997f19ffcc2c5b025b3835b32bbf6762e8303e5d4e9d256dbfd171e208` | MIT | 3.1.0 | https://registry.npmjs.org/jotai/-/jotai-3.1.0.tgz#package/dist/vanilla/utils/splitAtom.js |

### npm-jquery

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/jquery/4.1.0/dist/jquery.slim.js` | web | js | 185,132 | `eb0fc212f80e74b01272afdc5fa6803dcbb84c8fe678ce1222b7bb0c468e758a` | MIT | 4.1.0 | https://registry.npmjs.org/jquery/-/jquery-4.1.0.tgz#package/dist/jquery.slim.js |
| `npm/jquery/4.1.0/dist/jquery.slim.min.js` | web | js | 56,030 | `d33ade10d3d44102886c604a189e96176f3d8d9cfd4b763add35110d04c28677` | MIT | 4.1.0 | https://registry.npmjs.org/jquery/-/jquery-4.1.0.tgz#package/dist/jquery.slim.min.js |
| `npm/jquery/4.1.0/dist/jquery.slim.min.map` | web | sourcemap | 116,354 | `4e8166e0078b20576ce1d1c6992b3d09da15b5bcb36730a7c97ef7e425d3004a` | MIT | 4.1.0 | https://registry.npmjs.org/jquery/-/jquery-4.1.0.tgz#package/dist/jquery.slim.min.map |
| `npm/jquery/4.1.0/src/css/isAutoPx.js` | web | js | 1,621 | `8c5e710c81e18ac0f5c2b5784c1bdc8ec5f7be1ad4d3cd9b1669e5dc629fca91` | MIT | 4.1.0 | https://registry.npmjs.org/jquery/-/jquery-4.1.0.tgz#package/src/css/isAutoPx.js |

### npm-jquery-ui

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/jquery-ui/1.14.2/dist/jquery-ui.js` | web | js | 522,385 | `cca6e2f08d89e40f7f02d5c45ea7ea64ddb732dd70a5573210360217f3d260ac` | MIT | 1.14.2 | https://registry.npmjs.org/jquery-ui/-/jquery-ui-1.14.2.tgz#package/dist/jquery-ui.js |
| `npm/jquery-ui/1.14.2/dist/jquery-ui.min.js` | web | js | 254,580 | `99b95259f6d8cdaabf7fee1a93232113a5c42c2a2ee236e480fbfe2503c44763` | MIT | 1.14.2 | https://registry.npmjs.org/jquery-ui/-/jquery-ui-1.14.2.tgz#package/dist/jquery-ui.min.js |
| `npm/jquery-ui/1.14.2/dist/themes/flick/jquery-ui.min.css` | web | css | 30,577 | `6fbaf159dbe3ee6b622f5a8e9a0afef8cd2edfedb10ba79223d38958cdc77661` | MIT | 1.14.2 | https://registry.npmjs.org/jquery-ui/-/jquery-ui-1.14.2.tgz#package/dist/themes/flick/jquery-ui.min.css |
| `npm/jquery-ui/1.14.2/dist/themes/pepper-grinder/jquery-ui.min.css` | web | css | 30,975 | `700001033ad6ffa780b6648a414fe581488c1b5c01d711f1cb0e44a0a097c0e4` | MIT | 1.14.2 | https://registry.npmjs.org/jquery-ui/-/jquery-ui-1.14.2.tgz#package/dist/themes/pepper-grinder/jquery-ui.min.css |
| `npm/jquery-ui/1.14.2/dist/themes/ui-lightness/theme.css` | web | css | 17,961 | `5d6a5f12c9e6a50b6ca73656bbd2a95fcf3706d594b074e072d9eaccfa72a3a0` | MIT | 1.14.2 | https://registry.npmjs.org/jquery-ui/-/jquery-ui-1.14.2.tgz#package/dist/themes/ui-lightness/theme.css |
| `npm/jquery-ui/1.14.2/ui/i18n/datepicker-de-AT.js` | web | js | 1,227 | `f61a6f8c03de2d089ad03f00b148976740f3885ec1e27a0406d057206689ba07` | MIT | 1.14.2 | https://registry.npmjs.org/jquery-ui/-/jquery-ui-1.14.2.tgz#package/ui/i18n/datepicker-de-AT.js |

### npm-jspdf

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/jspdf/4.2.1/dist/jspdf.es.min.js` | web | js | 343,605 | `761b3a84ae6acc087802bc60672a4092cd1d5b17c809621da37ea26c9224cb83` | MIT | 4.2.1 | https://registry.npmjs.org/jspdf/-/jspdf-4.2.1.tgz#package/dist/jspdf.es.min.js |
| `npm/jspdf/4.2.1/dist/jspdf.umd.js` | web | js | 1,204,344 | `c75a285514652d5a75f0813a6bb5e6d447d7bec2308a9f68cc95584fa5bf68a1` | MIT | 4.2.1 | https://registry.npmjs.org/jspdf/-/jspdf-4.2.1.tgz#package/dist/jspdf.umd.js |

### npm-jszip

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/jszip/3.10.2/lib/stream/DataWorker.js` | web | js | 2,748 | `8203f14e856d33aa9afc272a576f169b29980e8da0ee0f633e6e5f23cfa48a3e` | (MIT OR GPL-3.0-or-later) | 3.10.2 | https://registry.npmjs.org/jszip/-/jszip-3.10.2.tgz#package/lib/stream/DataWorker.js |
| `npm/jszip/3.10.2/lib/zipEntry.js` | web | js | 11,314 | `105b8cec00daa3852f92371b3898d6eab52eeb984113ba8958d09bce701e34df` | (MIT OR GPL-3.0-or-later) | 3.10.2 | https://registry.npmjs.org/jszip/-/jszip-3.10.2.tgz#package/lib/zipEntry.js |

### npm-katex

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/katex/0.19.1/contrib/auto-render/index.html` | web | html | 1,978 | `1279c9291eba3f7ff3c60281286fa6f84a43c5468417fd43f962344e02dbe33e` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/contrib/auto-render/index.html |
| `npm/katex/0.19.1/contrib/copy-tex/index.html` | web | html | 1,046 | `e93e2bdcb997eba6074b92baf384c6c93c3fd9ee8580764f37783b29f1ebe01e` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/contrib/copy-tex/index.html |
| `npm/katex/0.19.1/dist/contrib/auto-render.mjs` | web | js | 6,929 | `e0410e8ce6c38869bf2f703fcc3b8d192308b5f3b34264625d605d742b1309e0` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/contrib/auto-render.mjs |
| `npm/katex/0.19.1/dist/contrib/mhchem.mjs` | web | js | 75,445 | `d590d100ede9335bda7648d029db5510877205538af36b53d56cd8bac1de79c1` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/contrib/mhchem.mjs |
| `npm/katex/0.19.1/dist/fonts/KaTeX_Script-Regular.ttf` | web | font | 16,648 | `1c67f068fea8bb09bf099c088b1cf64bd27516a6e07f4684344873564bb66a67` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/fonts/KaTeX_Script-Regular.ttf |
| `npm/katex/0.19.1/dist/fonts/KaTeX_Size4-Regular.ttf` | web | font | 10,364 | `c647367d1dd4e162468717d020e1fc0f1dc5c26ebfdffbe55261713bf88c5877` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/fonts/KaTeX_Size4-Regular.ttf |
| `npm/katex/0.19.1/dist/katex-swap.css` | web | css | 33,064 | `ebf7a67571427ce2d6efdb0dd2e04307f42563442edbbe9f8b6333bb70bacfb4` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/katex-swap.css |
| `npm/katex/0.19.1/dist/katex-swap.min.css` | web | css | 24,773 | `bb6da34e175803db5fcc5cb9eadc74c6188fca652de8d6c1d3d9aafb403e8366` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/katex-swap.min.css |
| `npm/katex/0.19.1/dist/katex.css` | web | css | 33,084 | `042b367bf8d89aef200f567f27aba119ec4204f9594e697609951e1295362ce8` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/katex.css |
| `npm/katex/0.19.1/dist/katex.js` | web | js | 621,475 | `8f4f4efac9e80863b0ef9946c004928ad3bd33bbbeabcc8531c605c82a1bb545` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/dist/katex.js |
| `npm/katex/0.19.1/types/contrib/auto-render.d.mts` | web | source | 550 | `11fa2a1351e15c0bf4696ca1c4b20c7d3927929791af454d9a005e9bc6a53e2c` | MIT | 0.19.1 | https://registry.npmjs.org/katex/-/katex-0.19.1.tgz#package/types/contrib/auto-render.d.mts |

### npm-knockout

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/knockout/3.5.3/build/output/knockout-latest.debug.js` | web | js | 321,589 | `12b6d014897f2e1d55024f72df7480ef449402f2cc3cf10686082e949f000c86` | MIT | 3.5.3 | https://registry.npmjs.org/knockout/-/knockout-3.5.3.tgz#package/build/output/knockout-latest.debug.js |
| `npm/knockout/3.5.3/build/output/knockout-latest.js` | web | js | 68,705 | `07885e55bd3eb047aa4fece214c0360ded1f181ca4aba798f4b46909a9f58d89` | MIT | 3.5.3 | https://registry.npmjs.org/knockout/-/knockout-3.5.3.tgz#package/build/output/knockout-latest.js |
| `npm/knockout/3.5.3/build/types/knockout.d.ts` | web | source | 40,442 | `0f22fd80c5337207663ca46ba231044f497db70794103f0235bb5ad98ed64ba0` | MIT | 3.5.3 | https://registry.npmjs.org/knockout/-/knockout-3.5.3.tgz#package/build/types/knockout.d.ts |

### npm-konva

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/konva/10.14.0/lib/shapes/Arc.js` | web | js | 4,878 | `337dfc9fb9133f1d98a01a734d231d8eda54d08a2486d0174022c08ece9b579b` | MIT | 10.14.0 | https://registry.npmjs.org/konva/-/konva-10.14.0.tgz#package/lib/shapes/Arc.js |
| `npm/konva/10.14.0/lib/shapes/Image.js` | web | js | 8,306 | `bccdcb923153b6ba968ac4990f608ff5d36d80be546d535425690a74675fa5a5` | MIT | 10.14.0 | https://registry.npmjs.org/konva/-/konva-10.14.0.tgz#package/lib/shapes/Image.js |

### npm-lazysizes

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lazysizes/5.3.2/plugins/aspectratio/ls.aspectratio.js` | web | js | 5,190 | `3a217a6dbab2bb3cdaa1bd3465897bb5b6e2bd923c0d2c64d455cb7920fd4af7` | MIT | 5.3.2 | https://registry.npmjs.org/lazysizes/-/lazysizes-5.3.2.tgz#package/plugins/aspectratio/ls.aspectratio.js |
| `npm/lazysizes/5.3.2/plugins/custommedia/ls.custommedia.js` | web | js | 2,280 | `0658f6fd74c9134b5c501fb18d84eda482801dc89a7049be07050ee11a520cca` | MIT | 5.3.2 | https://registry.npmjs.org/lazysizes/-/lazysizes-5.3.2.tgz#package/plugins/custommedia/ls.custommedia.js |

### npm-leaflet

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/leaflet/1.9.4/dist/leaflet-src.esm.js` | web | js | 424,589 | `39ee93464f11fe3847137e50c0dc8189f706c460e36989ea7871bf7d540f3306` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/dist/leaflet-src.esm.js |
| `npm/leaflet/1.9.4/dist/leaflet-src.js` | web | js | 450,229 | `b4fa27bd78a8487450b75fb8ced591e66cffd4a1b55f7c87373557a6b3f680ba` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/dist/leaflet-src.js |
| `npm/leaflet/1.9.4/dist/leaflet.css` | web | css | 14,806 | `a7837102824184820dfa198d1ebcd109ff6d0ff9a2672a074b9a1b4d147d04c6` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/dist/leaflet.css |
| `npm/leaflet/1.9.4/dist/leaflet.js` | web | js | 147,552 | `db49d009c841f5ca34a888c96511ae936fd9f5533e90d8b2c4d57596f4e5641a` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/dist/leaflet.js |
| `npm/leaflet/1.9.4/dist/leaflet.js.map` | web | sourcemap | 225,544 | `600a10dc5cd110de0699510d322afcbe01c7ca90b4c5f48adc20314c70aac753` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/dist/leaflet.js.map |
| `npm/leaflet/1.9.4/src/images/logo.svg` | web | svg | 8,061 | `b01f2dde7facd10628fe061e1e1cb3db1afcf991f449e021ed1ba1c76d272268` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/src/images/logo.svg |
| `npm/leaflet/1.9.4/src/images/marker.svg` | web | svg | 1,358 | `fe7cc47307ae36cd44c6f3215fec731bd81e5979fceb3828cc3d1ea0391a0e80` | BSD-2-Clause | 1.9.4 | https://registry.npmjs.org/leaflet/-/leaflet-1.9.4.tgz#package/src/images/marker.svg |

### npm-libheif-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/libheif-js/1.23.7/libheif-wasm/libheif-bundle.js` | web | js | 2,035,428 | `b69c1ec3b286129c1902ccbec9722d2690aa8e1744114c755238cc00393761aa` | LGPL-3.0 | 1.23.7 | https://registry.npmjs.org/libheif-js/-/libheif-js-1.23.7.tgz#package/libheif-wasm/libheif-bundle.js |
| `npm/libheif-js/1.23.7/libheif-wasm/libheif.wasm` | web | wasm | 1,456,884 | `9bf5bc3831018db9c8a44772afe4bdd4580d958564284178de141985606e3ede` | LGPL-3.0 | 1.23.7 | https://registry.npmjs.org/libheif-js/-/libheif-js-1.23.7.tgz#package/libheif-wasm/libheif.wasm |
| `npm/libheif-js/1.23.7/libheif/libheif.js` | web | js | 3,223,848 | `7fbdcc89c4cc527cb55e8befc9c5178fc5bef6500536dd9df7fcefa1b669663c` | LGPL-3.0 | 1.23.7 | https://registry.npmjs.org/libheif-js/-/libheif-js-1.23.7.tgz#package/libheif/libheif.js |

### npm-libphonenumber-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/libphonenumber-js/1.13.18/build/parseIncompletePhoneNumber.js` | web | js | 4,307 | `64e0b0a2de120d11c49bba3d62524e02a1148b4a03d2c8f10d123b0ac6f54b9d` | MIT | 1.13.18 | https://registry.npmjs.org/libphonenumber-js/-/libphonenumber-js-1.13.18.tgz#package/build/parseIncompletePhoneNumber.js |
| `npm/libphonenumber-js/1.13.18/max/metadata/metadata.max.json` | web | json | 156,676 | `55cfb4362ace856becff5a52c4404d15be4771c67fa788cdfb5411b1490a2eb2` | MIT | 1.13.18 | https://registry.npmjs.org/libphonenumber-js/-/libphonenumber-js-1.13.18.tgz#package/max/metadata/metadata.max.json |
| `npm/libphonenumber-js/1.13.18/metadata.mobile.json` | web | json | 98,842 | `21e21b2f692fc74f3d3a9dff2b202f203b3d7529c000c509b07b834c305a1507` | MIT | 1.13.18 | https://registry.npmjs.org/libphonenumber-js/-/libphonenumber-js-1.13.18.tgz#package/metadata.mobile.json |
| `npm/libphonenumber-js/1.13.18/min/exports/PhoneNumberMatcher.js` | web | js | 537 | `1450486e05fa7fb829d3581cd1f0a3291d173a3b405e054a0811601f1e74ed4a` | MIT | 1.13.18 | https://registry.npmjs.org/libphonenumber-js/-/libphonenumber-js-1.13.18.tgz#package/min/exports/PhoneNumberMatcher.js |
| `npm/libphonenumber-js/1.13.18/min/metadata/metadata.min.json` | web | json | 83,365 | `780ac095127009a775914feb549703a77ebcca2264eea6f86c40aaf7d13c836b` | MIT | 1.13.18 | https://registry.npmjs.org/libphonenumber-js/-/libphonenumber-js-1.13.18.tgz#package/min/metadata/metadata.min.json |
| `npm/libphonenumber-js/1.13.18/mobile/examples/examples.mobile.json` | web | json | 4,064 | `ec37ae84a131432e00c6176c4dae85e0651965c4c7a79d0590a4ef8953b1074f` | MIT | 1.13.18 | https://registry.npmjs.org/libphonenumber-js/-/libphonenumber-js-1.13.18.tgz#package/mobile/examples/examples.mobile.json |

### npm-libsodium-wrappers

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/libsodium-wrappers/0.8.4/dist/modules-esm/libsodium-wrappers.mjs` | web | js | 122,024 | `1fd8ab3f39ed0bd1c12252190b557a367981c89e565be6e032895ad30283dcbf` | ISC | 0.8.4 | https://registry.npmjs.org/libsodium-wrappers/-/libsodium-wrappers-0.8.4.tgz#package/dist/modules-esm/libsodium-wrappers.mjs |
| `npm/libsodium-wrappers/0.8.4/dist/modules/libsodium-wrappers.js` | web | js | 121,435 | `d015a93315140974698318d94274ff63c6d22530d8b0e3f3770d9bfeadc7eb60` | ISC | 0.8.4 | https://registry.npmjs.org/libsodium-wrappers/-/libsodium-wrappers-0.8.4.tgz#package/dist/modules/libsodium-wrappers.js |

### npm-lightgallery

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lightgallery/3.0.0/css/lg-transitions.css` | web | css | 17,654 | `e163dd6b016894b3d0e05c4e8365f0d0443a881abb9954cea45a91c6e4cba7a6` | (GPL-3.0-only OR LicenseRef-Commercial) | 3.0.0 | https://registry.npmjs.org/lightgallery/-/lightgallery-3.0.0.tgz#package/css/lg-transitions.css |
| `npm/lightgallery/3.0.0/css/lg-zoom.css` | web | css | 3,730 | `95d4f675e49359b6b0c0b1bd2685a55efbc0467ab0d6f0962cbb391937ba370a` | (GPL-3.0-only OR LicenseRef-Commercial) | 3.0.0 | https://registry.npmjs.org/lightgallery/-/lightgallery-3.0.0.tgz#package/css/lg-zoom.css |
| `npm/lightgallery/3.0.0/css/lg-zoom.css.map` | web | sourcemap | 657 | `e02037387646304770956dcdb85f22f4ed2e0b2f052d71c09cde961bdfcbb766` | (GPL-3.0-only OR LicenseRef-Commercial) | 3.0.0 | https://registry.npmjs.org/lightgallery/-/lightgallery-3.0.0.tgz#package/css/lg-zoom.css.map |
| `npm/lightgallery/3.0.0/css/lightgallery.css` | web | css | 12,516 | `86050ad1fd8ed4966c675ca12447b73aeae11edcee39a71b76d01024bbcb35bb` | (GPL-3.0-only OR LicenseRef-Commercial) | 3.0.0 | https://registry.npmjs.org/lightgallery/-/lightgallery-3.0.0.tgz#package/css/lightgallery.css |
| `npm/lightgallery/3.0.0/plugins/rotate/lg-rotate.es5.js` | web | js | 10,252 | `6d856a38d603826f02a1bd0c474962d3e2ad66f7e69d3d590bec75e74d095697` | (GPL-3.0-only OR LicenseRef-Commercial) | 3.0.0 | https://registry.npmjs.org/lightgallery/-/lightgallery-3.0.0.tgz#package/plugins/rotate/lg-rotate.es5.js |
| `npm/lightgallery/3.0.0/plugins/thumbnail/lg-thumbnail.umd.js` | web | js | 29,729 | `89cb9d97fa43a8a88b668810564354fd0fc64d1b397ac7fc24784777fd18d91f` | (GPL-3.0-only OR LicenseRef-Commercial) | 3.0.0 | https://registry.npmjs.org/lightgallery/-/lightgallery-3.0.0.tgz#package/plugins/thumbnail/lg-thumbnail.umd.js |

### npm-liquidjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/liquidjs/10.31.0/dist/liquid.browser.mjs` | web | js | 193,241 | `23e697d50587fb82ff144a98ebcdddebe2b6bf3d6a1ce5bcbf1634367f39a075` | MIT | 10.31.0 | https://registry.npmjs.org/liquidjs/-/liquidjs-10.31.0.tgz#package/dist/liquid.browser.mjs |
| `npm/liquidjs/10.31.0/dist/liquid.node.js` | web | js | 189,751 | `7f44ddd06ce4a80183d1146ce6803f73d07d457a54061b3e344d6e3abf16e871` | MIT | 10.31.0 | https://registry.npmjs.org/liquidjs/-/liquidjs-10.31.0.tgz#package/dist/liquid.node.js |

### npm-lit

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lit/3.3.3/decorators.js` | web | js | 598 | `e6517416e51579f9defe1dd9b77aec9c410c5b01eee9bcbf25304f780982542b` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit/-/lit-3.3.3.tgz#package/decorators.js |
| `npm/lit/3.3.3/development/decorators.d.ts` | web | source | 724 | `f0380f581cb015778c0fe51e95b5b7f6dae237280654558469b2486c1572268a` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit/-/lit-3.3.3.tgz#package/development/decorators.d.ts |
| `npm/lit/3.3.3/development/index.all.js` | web | js | 1,557 | `6531189f9e78ed39222e2fb191bb11132fd3b43b539dd87d7c14d6d623d3a2cc` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit/-/lit-3.3.3.tgz#package/development/index.all.js |
| `npm/lit/3.3.3/development/index.all.js.map` | web | sourcemap | 2,516 | `78116b32ff526bd2fd55f06a8f416f7b67fd95441db8de33c74148c7854417d0` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit/-/lit-3.3.3.tgz#package/development/index.all.js.map |
| `npm/lit/3.3.3/logo.svg` | web | svg | 1,143 | `0807a1010280783812381ab3c9469a8f4a14c7e8de764261961166aede662fbd` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit/-/lit-3.3.3.tgz#package/logo.svg |
| `npm/lit/3.3.3/polyfill-support.js` | web | js | 3,797 | `6b8237b1b71b6da20b296c0ee9c94512a8907e3e789facb3a44e7d5710d88e55` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit/-/lit-3.3.3.tgz#package/polyfill-support.js |

### npm-lit-element

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lit-element/4.2.2/development/lit-element.js` | web | js | 8,663 | `b71eaa43d6ab3f9fc9eb935c030aeb44f9deee481c4c28bde7b0c9e6ff623eb9` | BSD-3-Clause | 4.2.2 | https://registry.npmjs.org/lit-element/-/lit-element-4.2.2.tgz#package/development/lit-element.js |
| `npm/lit-element/4.2.2/development/polyfill-support.d.ts` | web | source | 1,130 | `0ffc2a06e8a3ec97c9ace580ca4dce101659b786752987a1f67d3fa0c6cbf420` | BSD-3-Clause | 4.2.2 | https://registry.npmjs.org/lit-element/-/lit-element-4.2.2.tgz#package/development/polyfill-support.d.ts |
| `npm/lit-element/4.2.2/development/polyfill-support.js` | web | js | 2,729 | `32a51f682373bd1813716a6ad7de5010d7eb501741f54c7ef4768488748b99a2` | BSD-3-Clause | 4.2.2 | https://registry.npmjs.org/lit-element/-/lit-element-4.2.2.tgz#package/development/polyfill-support.js |
| `npm/lit-element/4.2.2/development/polyfill-support.js.map` | web | sourcemap | 4,235 | `ed0151def18aa83297d05929adc7555860351b7852292517bba86fdc3831fbe1` | BSD-3-Clause | 4.2.2 | https://registry.npmjs.org/lit-element/-/lit-element-4.2.2.tgz#package/development/polyfill-support.js.map |
| `npm/lit-element/4.2.2/lit-element.js` | web | js | 1,124 | `ee09e38303bb39c36959a961fb0a52663c798ee44493914472c3a61e84e55e3c` | BSD-3-Clause | 4.2.2 | https://registry.npmjs.org/lit-element/-/lit-element-4.2.2.tgz#package/lit-element.js |

### npm-lit-html

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lit-html/3.3.3/development/directive.js.map` | web | sourcemap | 4,806 | `a1942e7eec35da254698cb870c82b5eb358d3518f5e75990b06a71ad80d2fbe3` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit-html/-/lit-html-3.3.3.tgz#package/development/directive.js.map |
| `npm/lit-html/3.3.3/development/directives/cache.js` | web | js | 3,766 | `6b2f89ff074b6f6af86884bc21327feb7d59536cc5fda7d61ea642a72752dc8f` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit-html/-/lit-html-3.3.3.tgz#package/development/directives/cache.js |
| `npm/lit-html/3.3.3/development/directives/style-map.d.ts` | web | source | 2,146 | `12d3b2316802b73691b04b2ef5ff84ea59ddd58b9f0f653a7f6779d9606f6988` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit-html/-/lit-html-3.3.3.tgz#package/development/directives/style-map.d.ts |
| `npm/lit-html/3.3.3/node/development/directives/live.js` | web | js | 3,025 | `eea1407fc0b7960dc5b93b4f23a3cd52eeaa58243e565da377ec6fb0b3ee512f` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit-html/-/lit-html-3.3.3.tgz#package/node/development/directives/live.js |
| `npm/lit-html/3.3.3/private-ssr-support.js` | web | js | 1,122 | `65c1f3bb9851c1716ba01690f6f96d6fdccc3d6cd62db066738cefc1eb0febed` | BSD-3-Clause | 3.3.3 | https://registry.npmjs.org/lit-html/-/lit-html-3.3.3.tgz#package/private-ssr-support.js |

### npm-localforage

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/localforage/1.10.0/build/es5src/drivers/indexeddb.js` | web | js | 38,291 | `0a8f3303462d604a6e6c2c528c170cbb51a10fcb1cffa13fd4fde74bfcbfccf6` | Apache-2.0 | 1.10.0 | https://registry.npmjs.org/localforage/-/localforage-1.10.0.tgz#package/build/es5src/drivers/indexeddb.js |
| `npm/localforage/1.10.0/build/es5src/drivers/localstorage.js` | web | js | 12,385 | `020cfb88313a46dfd2da54d32f86e1ed2b2bcfededaebc771f2dd93abd14106d` | Apache-2.0 | 1.10.0 | https://registry.npmjs.org/localforage/-/localforage-1.10.0.tgz#package/build/es5src/drivers/localstorage.js |
| `npm/localforage/1.10.0/contribute.json` | web | json | 969 | `498c7ab1a6c4f3d460194ef0c8892bcaae6c7b30f85134f21d69821f3da761e8` | Apache-2.0 | 1.10.0 | https://registry.npmjs.org/localforage/-/localforage-1.10.0.tgz#package/contribute.json |

### npm-locomotive-scroll

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/locomotive-scroll/5.1.2/dist/locomotive-scroll.cjs` | web | js | 41,713 | `70495ecbd6e977b4e517a183af9a6dbcc1decbde7fbb770d945aa527d8f7dae6` | MIT | 5.1.2 | https://registry.npmjs.org/locomotive-scroll/-/locomotive-scroll-5.1.2.tgz#package/dist/locomotive-scroll.cjs |
| `npm/locomotive-scroll/5.1.2/dist/locomotive-scroll.mjs` | web | js | 40,641 | `b450469c3f39153bae111b966dc54dbba69e10cc1efe1fa6921c066f94816048` | MIT | 5.1.2 | https://registry.npmjs.org/locomotive-scroll/-/locomotive-scroll-5.1.2.tgz#package/dist/locomotive-scroll.mjs |

### npm-lodash

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lodash/4.18.1/_baseMap.js` | web | js | 668 | `7787722e7cd97155c5cf3e6d09ce7c2599fab924424d527b0b4705306ff04dae` | MIT | 4.18.1 | https://registry.npmjs.org/lodash/-/lodash-4.18.1.tgz#package/_baseMap.js |
| `npm/lodash/4.18.1/forOwnRight.js` | web | js | 866 | `3525a6fb0dc96ff7d8cac1f15bf86277729fb9b92e44ee5e3651753d58fa3765` | MIT | 4.18.1 | https://registry.npmjs.org/lodash/-/lodash-4.18.1.tgz#package/forOwnRight.js |
| `npm/lodash/4.18.1/orderBy.js` | web | js | 1,620 | `0d2d6dd259a70e40b806f82f6b82c5defcc7b5a7b21810d4a483ae8f61b52962` | MIT | 4.18.1 | https://registry.npmjs.org/lodash/-/lodash-4.18.1.tgz#package/orderBy.js |

### npm-lodash-es

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lodash-es/4.18.1/_baseMap.js` | web | js | 666 | `47e4f68c3c160e099028bac2a6c8df64e4285a8a29235ac8a7f44f2c06b54d52` | MIT | 4.18.1 | https://registry.npmjs.org/lodash-es/-/lodash-es-4.18.1.tgz#package/_baseMap.js |
| `npm/lodash-es/4.18.1/forOwnRight.js` | web | js | 864 | `dd45eeb010ecc6abdf26fe28cb1ef40b18d99e31d46e7d0780005e079dc464e5` | MIT | 4.18.1 | https://registry.npmjs.org/lodash-es/-/lodash-es-4.18.1.tgz#package/forOwnRight.js |
| `npm/lodash-es/4.18.1/orderBy.js` | web | js | 1,618 | `748bf0a440c4fc0200e6ef7158c10c695bf3451ed952242b3556fbf954550fa5` | MIT | 4.18.1 | https://registry.npmjs.org/lodash-es/-/lodash-es-4.18.1.tgz#package/orderBy.js |

### npm-lokijs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lokijs/1.5.12/build/loki-indexed-adapter.min.js` | web | js | 8,683 | `fd69dae484dec755f8912a645e232b57d34864376dfc1e9ff526350c344221b6` | MIT | 1.5.12 | https://registry.npmjs.org/lokijs/-/lokijs-1.5.12.tgz#package/build/loki-indexed-adapter.min.js |
| `npm/lokijs/1.5.12/build/lokijs.min.js` | web | js | 104,702 | `0b2130d8d2dcb62940c4cbb376f46649f93f4dfd26d29554a569f64982f00d27` | MIT | 1.5.12 | https://registry.npmjs.org/lokijs/-/lokijs-1.5.12.tgz#package/build/lokijs.min.js |

### npm-lottie-web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lottie-web/5.13.0/build/player/esm/lottie_svg.min.js` | web | js | 482,230 | `ffee8a09ac987fb6279c19f9ac4053b7e769dc98f1f82f8909e4f42455f01610` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/build/player/esm/lottie_svg.min.js |
| `npm/lottie-web/5.13.0/build/player/lottie_worker.min.js` | web | js | 316,362 | `edb4bed9afce580a254e81a630d04d669e2ea62035dfd3b727049f21c7148c51` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/build/player/lottie_worker.min.js |
| `npm/lottie-web/5.13.0/docs/json/effects/group.json` | web | json | 960 | `a753f4a143fdce7472cda4a9ca49be7d5e67dabd4c25a8b690021af223096926` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/docs/json/effects/group.json |
| `npm/lottie-web/5.13.0/docs/json/effects/tint.json` | web | json | 946 | `382f62d217df05b67236a0e04fc6766e4469933471bb6633aa6a97c108d0b136` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/docs/json/effects/tint.json |
| `npm/lottie-web/5.13.0/docs/json/helpers/blendMode.json` | web | json | 1,090 | `fb1f7317e02cd1e766e899d2779a1b445520fc67ba12d10a147103f784e336b3` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/docs/json/helpers/blendMode.json |
| `npm/lottie-web/5.13.0/docs/json/properties/multiDimensional.json` | web | json | 522 | `b0f964e3536e89f9880622726a96070dc3cf5cba87827fcdc39572baee1f82a9` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/docs/json/properties/multiDimensional.json |
| `npm/lottie-web/5.13.0/player/index.html` | web | html | 3,070 | `4dab3c6cc9989cf24f88e89250613eaa7741b8cd62b7ee58e9f4726bb0cf4f87` | MIT | 5.13.0 | https://registry.npmjs.org/lottie-web/-/lottie-web-5.13.0.tgz#package/player/index.html |

### npm-lucide-static

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lucide-static/1.91.0/dist/esm/icons/arrow-up-narrow-wide.mjs` | web | js | 674 | `c6aad850eebc29d82f361512196729a634397699207a02be4157244e114d6586` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/dist/esm/icons/arrow-up-narrow-wide.mjs |
| `npm/lucide-static/1.91.0/dist/esm/icons/mailbox.mjs` | web | js | 730 | `173e0ad4245681a220957f02403dc3c2deb8ba481a1521172ce8689b22d3bbfd` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/dist/esm/icons/mailbox.mjs |
| `npm/lucide-static/1.91.0/dist/esm/icons/rugby-ball.mjs.map` | web | sourcemap | 4,455 | `dd698b7b08d84495b3fc9fab1562daab8384abfb9f1010440475e5274a642e77` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/dist/esm/icons/rugby-ball.mjs.map |
| `npm/lucide-static/1.91.0/dist/esm/icons/server-plus.mjs` | web | js | 764 | `63794c13fc92747fdd0411f58884829fe0f9d1fdd1e3974584bd42fdd4e16832` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/dist/esm/icons/server-plus.mjs |
| `npm/lucide-static/1.91.0/font/codepoints.json` | web | json | 63,655 | `f719744b34262b644415fbff5c2e7ea45e7447b36f1c59eeb571144468a35774` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/codepoints.json |
| `npm/lucide-static/1.91.0/font/index.html` | web | html | 239,645 | `d90ba8555b22f59923108534962bacb8c9cf70b4d13fbc7c412cbfcfe5d5529d` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/index.html |
| `npm/lucide-static/1.91.0/font/info.json` | web | json | 352,295 | `1b6b563e29b814aef016f141ab6411e56228e72e4525a83f96212f8269c97c20` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/info.json |
| `npm/lucide-static/1.91.0/font/lucide.css` | web | css | 124,053 | `5fbb3b32a5d439d62504776d5e79d44f7f8fa64cef7c2afdba2cde543971ef03` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/lucide.css |
| `npm/lucide-static/1.91.0/font/lucide.ttf` | web | font | 1,067,620 | `dd1ecd3bee213ecdeda05957203fb51c32106c5385cc7436434873f9a5643301` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/lucide.ttf |
| `npm/lucide-static/1.91.0/font/symbol.html` | web | html | 568,124 | `4394fa297ec565e555d00a7a8873bc6ab1805c740cb29d16c138242e4ad3630b` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/symbol.html |
| `npm/lucide-static/1.91.0/font/unicode.html` | web | html | 319,906 | `d4eadad27fc6e96d9a468b75a8f61f70ced2e1503e37f6042294f9ee85223ea1` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/font/unicode.html |
| `npm/lucide-static/1.91.0/icon-nodes.json` | web | json | 911,596 | `703219ddefb785a1ced8400cd0453da5eeafbb61d7f4c49abf621651bd65228b` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/icon-nodes.json |
| `npm/lucide-static/1.91.0/icons/germ.svg` | web | svg | 727 | `6ea533e16e47c2288d0265cc93976d367bd381fb6d90b8347a1e4f572fe37dd5` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/icons/germ.svg |
| `npm/lucide-static/1.91.0/icons/receipt-turkish-lira.svg` | web | svg | 815 | `c53a43f1752253b312692d781f228b7ba108c1830eaed45b9ef588f7ca8c7a8c` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/icons/receipt-turkish-lira.svg |
| `npm/lucide-static/1.91.0/icons/webcam-off.svg` | web | svg | 567 | `882e2f448aa4b2763f44098442139af862d255366676550d5cdc87c8f6c5615a` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/icons/webcam-off.svg |
| `npm/lucide-static/1.91.0/tags.json` | web | json | 613,661 | `303eb97a0c0c233eea350e0d13500fca63a1e9a99587cbc2964fd933a62df99c` | ISC | 1.91.0 | https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz#package/tags.json |

### npm-luxon

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/luxon/3.7.2/build/amd/luxon.js` | web | js | 318,802 | `771bc5948727f3485000ea7a7dc1c00ab7076031cc7a2fcce3031f7471ffef4d` | MIT | 3.7.2 | https://registry.npmjs.org/luxon/-/luxon-3.7.2.tgz#package/build/amd/luxon.js |
| `npm/luxon/3.7.2/build/es6/luxon.mjs` | web | js | 262,085 | `b495ad5cabea3439d04387e6622f2c3fa81d319424d9d76d9e7f874ac5a0807a` | MIT | 3.7.2 | https://registry.npmjs.org/luxon/-/luxon-3.7.2.tgz#package/build/es6/luxon.mjs |
| `npm/luxon/3.7.2/build/global/luxon.js` | web | js | 318,818 | `30983bcc0e67d1c9dd7772070b6b9173a980f705bdaa4924cddaf51e56a34045` | MIT | 3.7.2 | https://registry.npmjs.org/luxon/-/luxon-3.7.2.tgz#package/build/global/luxon.js |
| `npm/luxon/3.7.2/build/global/luxon.js.map` | web | sourcemap | 547,664 | `9bb94b91119723a1546e96c45d805655b795433bb828029ce0c287e997fe0d13` | MIT | 3.7.2 | https://registry.npmjs.org/luxon/-/luxon-3.7.2.tgz#package/build/global/luxon.js.map |

### npm-lz4-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/lz4-wasm/0.9.2/lz4_wasm_bg.js` | web | js | 3,327 | `83db973947eb543a3a64865abbb5c54e4b6c8624b68af76a684ed0749feb8458` | MIT | 0.9.2 | https://registry.npmjs.org/lz4-wasm/-/lz4-wasm-0.9.2.tgz#package/lz4_wasm_bg.js |
| `npm/lz4-wasm/0.9.2/lz4_wasm_bg.wasm` | web | wasm | 25,404 | `c858f9884d964ec49294b0c09d3330d6b0a640da850dbeb5f9c491e1a3dd58cb` | MIT | 0.9.2 | https://registry.npmjs.org/lz4-wasm/-/lz4-wasm-0.9.2.tgz#package/lz4_wasm_bg.wasm |

### npm-mapbox-gl

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mapbox-gl/3.37.0/dist/esm/debug.js` | web | js | 44,501 | `fd6d981d64f9be40294306b065f1790155dd0befde6fba66bc21b390b9ae3a23` | SEE LICENSE IN LICENSE.txt | 3.37.0 | https://registry.npmjs.org/mapbox-gl/-/mapbox-gl-3.37.0.tgz#package/dist/esm/debug.js |
| `npm/mapbox-gl/3.37.0/dist/esm/mapbox-gl.d.ts` | web | source | 1,209,594 | `66020416f312129e1f2e30930e42d3b572f3f1f7ffc6563e6c6d4a432f787272` | SEE LICENSE IN LICENSE.txt | 3.37.0 | https://registry.npmjs.org/mapbox-gl/-/mapbox-gl-3.37.0.tgz#package/dist/esm/mapbox-gl.d.ts |
| `npm/mapbox-gl/3.37.0/dist/esm/raster_array.main.js` | web | js | 19,241 | `0c48b8f85388c024a21998f489269391b8f084e8c8e3a1b23fa7dfd7114c1234` | SEE LICENSE IN LICENSE.txt | 3.37.0 | https://registry.npmjs.org/mapbox-gl/-/mapbox-gl-3.37.0.tgz#package/dist/esm/raster_array.main.js |
| `npm/mapbox-gl/3.37.0/dist/esm/raster_array.main.js.map` | web | sourcemap | 98,621 | `3839312028112428fecc06a9ec60b7ab530f4b90f50d2d552a9ee4bbf474e617` | SEE LICENSE IN LICENSE.txt | 3.37.0 | https://registry.npmjs.org/mapbox-gl/-/mapbox-gl-3.37.0.tgz#package/dist/esm/raster_array.main.js.map |
| `npm/mapbox-gl/3.37.0/dist/mapbox-gl-csp-worker.js` | web | js | 1,022,931 | `66cc867b26d2bd5ad9a83a2eac50481e3835ba8de14bca110f97d18b74e4c706` | SEE LICENSE IN LICENSE.txt | 3.37.0 | https://registry.npmjs.org/mapbox-gl/-/mapbox-gl-3.37.0.tgz#package/dist/mapbox-gl-csp-worker.js |
| `npm/mapbox-gl/3.37.0/dist/mapbox-gl.css` | web | css | 42,103 | `32723a8bfa013ae061e05ca5d680b3cf2e93dc4d6a3a09c1edab57973ffeb23b` | SEE LICENSE IN LICENSE.txt | 3.37.0 | https://registry.npmjs.org/mapbox-gl/-/mapbox-gl-3.37.0.tgz#package/dist/mapbox-gl.css |

### npm-maplibre-gl

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/maplibre-gl/6.22.0/dist/maplibre-gl-dev.mjs` | web | js | 2,602,842 | `6d75c1f17f8de8a1672a4ffce6b2a770ab7fe4be10f126d2ba8eb2f25468e562` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/dist/maplibre-gl-dev.mjs |
| `npm/maplibre-gl/6.22.0/dist/maplibre-gl-worker-dev.mjs` | web | js | 1,305,020 | `70dc11eed37fb5e0066dabb4fccc1fa68ca969f04c1019bcf9ec38c34071fded` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/dist/maplibre-gl-worker-dev.mjs |
| `npm/maplibre-gl/6.22.0/dist/maplibre-gl-worker.mjs` | web | js | 524,620 | `14531afed0d916ee11ae33d6be255a0ed815e705f4215cf7bf742c871290f850` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/dist/maplibre-gl-worker.mjs |
| `npm/maplibre-gl/6.22.0/dist/maplibre-gl.css` | web | css | 71,387 | `6ab12996c35314b14b2d5fdb0a151bc40c20a94a3b8ef02128c8e82202ce6cf2` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/dist/maplibre-gl.css |
| `npm/maplibre-gl/6.22.0/dist/maplibre-gl.d.ts` | web | source | 746,943 | `c303a1346bd91e3b8b3d8d23148e1f7f3782fc4969b0a598c925e17feb04f44d` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/dist/maplibre-gl.d.ts |
| `npm/maplibre-gl/6.22.0/dist/maplibre-gl.mjs.map` | web | sourcemap | 5,870,007 | `b1aeeee5eac9016b5a433faddb3f107b1dbb163822cf5699cf6993cff3dd189a` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/dist/maplibre-gl.mjs.map |
| `npm/maplibre-gl/6.22.0/src/css/maplibre-gl.css` | web | css | 23,631 | `e6b14a2819a4e86abf54c9f84bc332c3b9313340c23fd619669645b1e71668c7` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/src/css/maplibre-gl.css |
| `npm/maplibre-gl/6.22.0/src/css/svg/maplibregl-ctrl-globe.svg` | web | svg | 1,836 | `0ad98deaff1f36f80e7c9f7b42a9e18e6eded583732acd21ee7c6091ea873ca4` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/src/css/svg/maplibregl-ctrl-globe.svg |
| `npm/maplibre-gl/6.22.0/src/css/svg/maplibregl-ctrl-logo.svg` | web | svg | 12,772 | `871a92fe7139cdd472b96c3fe153469bda75ea959565d312c83334621babd027` | BSD-3-Clause | 6.22.0 | https://registry.npmjs.org/maplibre-gl/-/maplibre-gl-6.22.0.tgz#package/src/css/svg/maplibregl-ctrl-logo.svg |

### npm-markdown-it

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/markdown-it/15.0.3/dist/browser/markdown-it.esm.min.mjs` | web | js | 124,681 | `d5432491790141da046b1197353705db03264f40b5727f3b4b591f5aba193e30` | MIT | 15.0.3 | https://registry.npmjs.org/markdown-it/-/markdown-it-15.0.3.tgz#package/dist/browser/markdown-it.esm.min.mjs |
| `npm/markdown-it/15.0.3/dist/markdown-it.cjs.js` | web | js | 163,118 | `88823633efcb1a1f15f93553d7736d9f08275ea9ba38a21cf36bc5bf087bb496` | MIT | 15.0.3 | https://registry.npmjs.org/markdown-it/-/markdown-it-15.0.3.tgz#package/dist/markdown-it.cjs.js |

### npm-marked

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/marked/18.4.1/lib/marked.esm.js` | web | js | 58,868 | `3a488bed1b0b13e29306b669ce92ad8cbaac56671d755231b3768affb1507e89` | MIT | 18.4.1 | https://registry.npmjs.org/marked/-/marked-18.4.1.tgz#package/lib/marked.esm.js |
| `npm/marked/18.4.1/lib/marked.umd.js` | web | js | 59,748 | `37cbf86d5a315ddec5bfdbe48e4faa381d58f15bd1fc8d2b304d7dd72adff6bb` | MIT | 18.4.1 | https://registry.npmjs.org/marked/-/marked-18.4.1.tgz#package/lib/marked.umd.js |

### npm-masonry-layout

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/masonry-layout/4.2.2/dist/masonry.pkgd.js` | web | js | 63,316 | `07bb5de5c318bfe347f442c177a822aa0ec07eb610e073c6f47474c064d0f825` | MIT | 4.2.2 | https://registry.npmjs.org/masonry-layout/-/masonry-layout-4.2.2.tgz#package/dist/masonry.pkgd.js |
| `npm/masonry-layout/4.2.2/dist/masonry.pkgd.min.js` | web | js | 24,103 | `367d6afdfc741fb48d2d9310e47c3924b693459a74c882c0fc545ec5ed7d55d2` | MIT | 4.2.2 | https://registry.npmjs.org/masonry-layout/-/masonry-layout-4.2.2.tgz#package/dist/masonry.pkgd.min.js |

### npm-materialize-css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/materialize-css/1.0.0/dist/css/materialize.css` | web | css | 179,245 | `d7710a11746cca787772698d1757655babafa02d52655696f786c81d9409a0c5` | MIT | 1.0.0 | https://registry.npmjs.org/materialize-css/-/materialize-css-1.0.0.tgz#package/dist/css/materialize.css |
| `npm/materialize-css/1.0.0/dist/css/materialize.min.css` | web | css | 141,841 | `3b079a3ff21ceabb15fa5cac7f24b887e2cceac470b8eddeb9361fafa335db88` | MIT | 1.0.0 | https://registry.npmjs.org/materialize-css/-/materialize-css-1.0.0.tgz#package/dist/css/materialize.min.css |
| `npm/materialize-css/1.0.0/dist/js/materialize.js` | web | js | 370,999 | `e830d95fbec1ad89c098af5adcddedbcd3edc93224d6ad70f625be501b68b776` | MIT | 1.0.0 | https://registry.npmjs.org/materialize-css/-/materialize-css-1.0.0.tgz#package/dist/js/materialize.js |
| `npm/materialize-css/1.0.0/dist/js/materialize.min.js` | web | js | 181,109 | `53f7070cc4c81c278c72f7a106fd71434e766cf49b26d6ee8b0e1003d7132b3d` | MIT | 1.0.0 | https://registry.npmjs.org/materialize-css/-/materialize-css-1.0.0.tgz#package/dist/js/materialize.min.js |
| `npm/materialize-css/1.0.0/extras/noUiSlider/nouislider.css` | web | css | 7,521 | `b2c96c61eaf255a4b76ba41684f89a587a8ab7aaabe4de9f325478920d06b16c` | MIT | 1.0.0 | https://registry.npmjs.org/materialize-css/-/materialize-css-1.0.0.tgz#package/extras/noUiSlider/nouislider.css |

### npm-mathjax

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mathjax/4.1.3/input/tex/extensions/autoload.js` | web | js | 3,331 | `8da941fdea660944fc6a4434823dce9cf369b88cb6c0ab50b00700b7a92dbf0c` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/input/tex/extensions/autoload.js |
| `npm/mathjax/4.1.3/input/tex/extensions/unicode.js` | web | js | 3,586 | `bf1ddc9fe506f782c0e9271c0c52c4b258f9e4eac3d2905274d0c5d239e2a2b3` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/input/tex/extensions/unicode.js |
| `npm/mathjax/4.1.3/node-main.js` | web | js | 177,434 | `3c198443a479bfb1df27b9012dbd859a3431c95484279334c0eabb49bd537f48` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/node-main.js |
| `npm/mathjax/4.1.3/sre/mathmaps/af.json` | web | json | 267,392 | `b906ca6e91517ac8d6f87c304223839c9998daf2d29ac8d79ce5fa967c23dc77` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/sre/mathmaps/af.json |
| `npm/mathjax/4.1.3/sre/mathmaps/da.json` | web | json | 247,368 | `92b82e15916673ebdcbdd6927aa491a18cf4780432733e534e1071b98b176dae` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/sre/mathmaps/da.json |
| `npm/mathjax/4.1.3/sre/mathmaps/euro.json` | web | json | 12,781 | `564c10b1ecae3d161a50fbf13965b9d326d24d8c5e172152a16253f6334375ac` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/sre/mathmaps/euro.json |
| `npm/mathjax/4.1.3/sre/mathmaps/hi.json` | web | json | 394,568 | `debdb8fc8b1c56a7f1ac4f96bc566af9456632b58df556b3331debdf0c2c723d` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/sre/mathmaps/hi.json |
| `npm/mathjax/4.1.3/sre/mathmaps/nn.json` | web | json | 262,158 | `8481c038bfbf609f53053cb26f86c1de4c6eafebe1a80f909004b3a201b07166` | Apache-2.0 | 4.1.3 | https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz#package/sre/mathmaps/nn.json |

### npm-mathjax-full

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mathjax-full/3.2.2/components/src/input/tex/extensions/html/lib/html.js` | web | js | 569 | `eebbc2380677a38ba2cae5509905c13350dafd7626765601876730b3a9469e18` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/components/src/input/tex/extensions/html/lib/html.js |
| `npm/mathjax-full/3.2.2/components/src/output/chtml/fonts/tex/copy.json` | web | json | 932 | `286ac7a0b600f4bacc1ba3ca7f6f22bec135415ed3d2cc27d51a20b4d7b1c934` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/components/src/output/chtml/fonts/tex/copy.json |
| `npm/mathjax-full/3.2.2/es5/input/mml/extensions/mml3.sef.json` | web | json | 199,492 | `38acbd5de4dd0260eaa657ac35baa6ccc26dacc3cec8a1085612f0f577447663` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/es5/input/mml/extensions/mml3.sef.json |
| `npm/mathjax-full/3.2.2/es5/sre/mathmaps/de.json` | web | json | 329,805 | `89e72d1b94ea8e0b781cd341bb2fc66d8d5a99dc5fb7ac04684d3e31c600d60e` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/es5/sre/mathmaps/de.json |
| `npm/mathjax-full/3.2.2/es5/sre/mathmaps/hi.json` | web | json | 440,548 | `6ef6f35d83590cc0c10de8dd3367f91f2da6546177033005aef102071030acff` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/es5/sre/mathmaps/hi.json |
| `npm/mathjax-full/3.2.2/es5/sre/mathmaps/nb.json` | web | json | 307,312 | `6713463f2f1f781d8cdf13c97377e5687cb8e2e9060ccc03d49e04c15a1059be` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/es5/sre/mathmaps/nb.json |
| `npm/mathjax-full/3.2.2/js/output/chtml/fonts/tex/smallop.js.map` | web | sourcemap | 520 | `c775fe76e8f527f5560e144e5a3f1ab227eedb73d4208fd344fe21407c3c5ef9` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/js/output/chtml/fonts/tex/smallop.js.map |
| `npm/mathjax-full/3.2.2/js/output/common/fonts/tex/fraktur.js` | web | js | 1,410 | `8ce26887d8b399c483ab977421fc7287072ff7b592f25fda73a76abe935821bb` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/js/output/common/fonts/tex/fraktur.js |
| `npm/mathjax-full/3.2.2/js/output/svg/Wrappers/mfrac.js` | web | js | 5,223 | `785e6a7580477e4c063074328a20adc315a64b068680d13ccd9985388fbebb77` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/js/output/svg/Wrappers/mfrac.js |
| `npm/mathjax-full/3.2.2/js/output/svg/Wrappers/mtable.d.ts` | web | source | 1,722 | `5e3d263c4593c4eea79cfbc8bcc2c94a0220e6108dcc278afc7c86dac0ccf4c6` | Apache-2.0 | 3.2.2 | https://registry.npmjs.org/mathjax-full/-/mathjax-full-3.2.2.tgz#package/js/output/svg/Wrappers/mtable.d.ts |

### npm-matter-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/matter-js/0.20.0/build/matter.js` | web | js | 374,389 | `016f108075a42e8bb8f75c43cf5b6d9f07b1d88857975ed9d96b0ede921416ce` | MIT | 0.20.0 | https://registry.npmjs.org/matter-js/-/matter-js-0.20.0.tgz#package/build/matter.js |
| `npm/matter-js/0.20.0/build/matter.min.js` | web | js | 83,476 | `72d30be0f579eb02ce1e0b6f9d359a4f392e6837e5a26ba8be5dbee7f88e24ae` | MIT | 0.20.0 | https://registry.npmjs.org/matter-js/-/matter-js-0.20.0.tgz#package/build/matter.min.js |

### npm-mdb-ui-kit

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mdb-ui-kit/9.4.0/css/mdb.min.css` | web | css | 380,135 | `d12c3868616661868ac2911e41e463ae17449b7b128efd14b09a9b43aa1d7b71` | SEE LICENSE IN <License.txt> | 9.4.0 | https://registry.npmjs.org/mdb-ui-kit/-/mdb-ui-kit-9.4.0.tgz#package/css/mdb.min.css |
| `npm/mdb-ui-kit/9.4.0/css/mdb.rtl.min.css` | web | css | 381,776 | `f3acb91a7f647a002434f15725b1d8082ebcd6fc0f80e3392f9959ad4e16c0bf` | SEE LICENSE IN <License.txt> | 9.4.0 | https://registry.npmjs.org/mdb-ui-kit/-/mdb-ui-kit-9.4.0.tgz#package/css/mdb.rtl.min.css |
| `npm/mdb-ui-kit/9.4.0/index.html` | web | html | 1,842 | `4aa7f325c2629b276b12fe20abf4d492965d192e23bc07117cb01acd9556f406` | SEE LICENSE IN <License.txt> | 9.4.0 | https://registry.npmjs.org/mdb-ui-kit/-/mdb-ui-kit-9.4.0.tgz#package/index.html |
| `npm/mdb-ui-kit/9.4.0/src/js/bootstrap/dist/tab.js` | web | js | 10,692 | `99c7ad214d1a1627d03e2e305cfd73898d5ade10935e8173856aa4e8e7f45d0e` | SEE LICENSE IN <License.txt> | 9.4.0 | https://registry.npmjs.org/mdb-ui-kit/-/mdb-ui-kit-9.4.0.tgz#package/src/js/bootstrap/dist/tab.js |
| `npm/mdb-ui-kit/9.4.0/src/js/bootstrap/dist/util/swipe.js` | web | js | 4,456 | `e2c085b5e1cef1e802e80475b68829df598315bab07f7df4aacc8a1315ee2a32` | SEE LICENSE IN <License.txt> | 9.4.0 | https://registry.npmjs.org/mdb-ui-kit/-/mdb-ui-kit-9.4.0.tgz#package/src/js/bootstrap/dist/util/swipe.js |

### npm-mediaelement

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mediaelement/7.1.0/build/demo.min.js` | web | js | 3,339 | `a2ed342dc7d69422dad35500e0bca4e864f6a8b7d4e15ae804fbf6e98db57c53` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/build/demo.min.js |
| `npm/mediaelement/7.1.0/build/index.html` | web | html | 13,939 | `a51c9d7cfc4a7ea7a9ed17be208db1455279a97658b5f613f9bd2e5c5233434a` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/build/index.html |
| `npm/mediaelement/7.1.0/build/mediaelementplayer.css` | web | css | 17,638 | `cc753f33f96fac13496a0b50b05b2fc1a0f3ebe1083cfddb1a2716dc75c083a8` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/build/mediaelementplayer.css |
| `npm/mediaelement/7.1.0/build/renderers/twitch.js` | web | js | 10,436 | `d1a36a22342f525b5ebb0f524b2f390c58dec26b3234d165c5e1743377803ee5` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/build/renderers/twitch.js |
| `npm/mediaelement/7.1.0/src/css/mediaelementplayer-legacy.css` | web | css | 14,673 | `a2d12a31b9799a09d05766611db75a3693e4d49f7f891f4cf3367c2c134414e7` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/src/css/mediaelementplayer-legacy.css |
| `npm/mediaelement/7.1.0/src/css/mediaelementplayer.css` | web | css | 15,127 | `8af1a2612c9bd9a315dd46c949f79355e6c4d3e321bec32f88c46dd7e447cd10` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/src/css/mediaelementplayer.css |
| `npm/mediaelement/7.1.0/src/css/mejs-controls.svg` | web | svg | 5,513 | `80fb1d6cbf33eea1e7e1ec60cb07674afacf2709e3c7c127463bfc0eab086039` | MIT | 7.1.0 | https://registry.npmjs.org/mediaelement/-/mediaelement-7.1.0.tgz#package/src/css/mejs-controls.svg |

### npm-meshoptimizer

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/meshoptimizer/1.3.0/benchmark.js` | web | js | 3,686 | `bcb8f5a5ae81a82c57f234bbff0e8d9b30207b67ca23155046c1e2c039b6af0f` | MIT | 1.3.0 | https://registry.npmjs.org/meshoptimizer/-/meshoptimizer-1.3.0.tgz#package/benchmark.js |
| `npm/meshoptimizer/1.3.0/meshopt_encoder.js` | web | js | 24,363 | `22c128be3e22b187e2d2661882fc62f51e995f409c0fe14c9f6358cfbaff1611` | MIT | 1.3.0 | https://registry.npmjs.org/meshoptimizer/-/meshoptimizer-1.3.0.tgz#package/meshopt_encoder.js |

### npm-milligram

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/milligram/1.4.1/dist/milligram.css` | web | css | 10,620 | `0e79dc73372d7747b20efa42310eed3f4b9826ead1d998175ec374a51d363bab` | MIT | 1.4.1 | https://registry.npmjs.org/milligram/-/milligram-1.4.1.tgz#package/dist/milligram.css |
| `npm/milligram/1.4.1/dist/milligram.min.css` | web | css | 9,014 | `6da4b12842121dd4805a28a93e4591baab8832380d211fff6bef82ca19d07483` | MIT | 1.4.1 | https://registry.npmjs.org/milligram/-/milligram-1.4.1.tgz#package/dist/milligram.min.css |
| `npm/milligram/1.4.1/example.html` | web | html | 12,904 | `d677b9f2188a2b962d7154f35630e3b854e14693d1a3ba776471fa43d08f12ce` | MIT | 1.4.1 | https://registry.npmjs.org/milligram/-/milligram-1.4.1.tgz#package/example.html |

### npm-mime-db

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mime-db/1.54.0/db.json` | web | json | 203,840 | `96b8a5746867c832ab56743c05e46e73c9facb04879677df0b356f20496cb6cd` | MIT | 1.54.0 | https://registry.npmjs.org/mime-db/-/mime-db-1.54.0.tgz#package/db.json |

### npm-mithril

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mithril/2.3.8/performance/test-perf.js` | web | js | 12,357 | `17c1816e8fefbfd152537f92c912b288477b6c8281fb9a83c0bd728ddee588c4` | MIT | 2.3.8 | https://registry.npmjs.org/mithril/-/mithril-2.3.8.tgz#package/performance/test-perf.js |
| `npm/mithril/2.3.8/querystring/build.js` | web | js | 672 | `fda8cfdf3b58b8f90df47baf5439198192cd1690b63e9375750dbfb2cdbe6bfc` | MIT | 2.3.8 | https://registry.npmjs.org/mithril/-/mithril-2.3.8.tgz#package/querystring/build.js |
| `npm/mithril/2.3.8/stream/stream.js` | web | js | 4,406 | `0c850e28a503ed0d2b19326f07c736ade50510cf514e80f05e5b4a0511aaca6c` | MIT | 2.3.8 | https://registry.npmjs.org/mithril/-/mithril-2.3.8.tgz#package/stream/stream.js |

### npm-mixpanel-browser

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mixpanel-browser/2.87.0/dist/mixpanel-browser.cdx.json` | web | json | 35,591 | `d664dc7c8c01cb8313dd3a46f1057a48959981848b89badee9f6a588f9ae6753` | Apache-2.0 | 2.87.0 | https://registry.npmjs.org/mixpanel-browser/-/mixpanel-browser-2.87.0.tgz#package/dist/mixpanel-browser.cdx.json |
| `npm/mixpanel-browser/2.87.0/dist/mixpanel-recorder.js` | web | js | 975,415 | `ea3642345fdcbb107e3da87f577d07fdf9546658c4cca5dcb3e98fcf4db7072d` | Apache-2.0 | 2.87.0 | https://registry.npmjs.org/mixpanel-browser/-/mixpanel-browser-2.87.0.tgz#package/dist/mixpanel-recorder.js |
| `npm/mixpanel-browser/2.87.0/dist/mixpanel-recorder.min.js.map` | web | sourcemap | 1,447,497 | `e1d9fbd1dfdb3bba49f8129382406841d5d539927183a9edef566c898b52fce5` | Apache-2.0 | 2.87.0 | https://registry.npmjs.org/mixpanel-browser/-/mixpanel-browser-2.87.0.tgz#package/dist/mixpanel-recorder.min.js.map |
| `npm/mixpanel-browser/2.87.0/dist/mixpanel.amd.js` | web | js | 1,418,406 | `ecf3105c6b777278231907a4d8771618eee4883daae8af8ca7c872cbb83bd313` | Apache-2.0 | 2.87.0 | https://registry.npmjs.org/mixpanel-browser/-/mixpanel-browser-2.87.0.tgz#package/dist/mixpanel.amd.js |
| `npm/mixpanel-browser/2.87.0/doc/typedoc.json` | web | json | 762 | `4705fc1a68c01386fe4271a1e4e868e7694127f30462fd43f297c2b9fd6d36d4` | Apache-2.0 | 2.87.0 | https://registry.npmjs.org/mixpanel-browser/-/mixpanel-browser-2.87.0.tgz#package/doc/typedoc.json |
| `npm/mixpanel-browser/2.87.0/logo.svg` | web | svg | 5,511 | `e2ded336b797fc03ce073af0769ee5c0d4d1692b52a331261dac62679f18088c` | Apache-2.0 | 2.87.0 | https://registry.npmjs.org/mixpanel-browser/-/mixpanel-browser-2.87.0.tgz#package/logo.svg |

### npm-mobx

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mobx/7.1.8/dist/mobx.esm.development.js` | web | js | 182,855 | `8f75f6a24d05b482e11c83371bb1c51dd0ebb759572ac7965e53dadeb71cf2c3` | MIT | 7.1.8 | https://registry.npmjs.org/mobx/-/mobx-7.1.8.tgz#package/dist/mobx.esm.development.js |
| `npm/mobx/7.1.8/dist/mobx.esm.js` | web | js | 185,802 | `a0b0964e6214f3cc25724a5b216101734ef3a5f6766411bc2831c83f3657690e` | MIT | 7.1.8 | https://registry.npmjs.org/mobx/-/mobx-7.1.8.tgz#package/dist/mobx.esm.js |
| `npm/mobx/7.1.8/dist/mobx.esm.js.map` | web | sourcemap | 460,875 | `d585e2e1d615b0b0d42be2111fc13fc0b82d22557ab9d2adf9a6c75f408e3463` | MIT | 7.1.8 | https://registry.npmjs.org/mobx/-/mobx-7.1.8.tgz#package/dist/mobx.esm.js.map |
| `npm/mobx/7.1.8/dist/mobx.umd.production.min.js` | web | js | 47,654 | `353fb797c63a8b29b537b8b67bbf078f3539dc446f51268583a01db224e12f7a` | MIT | 7.1.8 | https://registry.npmjs.org/mobx/-/mobx-7.1.8.tgz#package/dist/mobx.umd.production.min.js |

### npm-modern-normalize

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/modern-normalize/3.0.1/modern-normalize.css` | web | css | 3,338 | `b4ad31da9b1b17de182a08e4c39159496574d90a82464c6d5afeda7133f0e110` | MIT | 3.0.1 | https://registry.npmjs.org/modern-normalize/-/modern-normalize-3.0.1.tgz#package/modern-normalize.css |

### npm-moment

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/moment/2.31.0/locale/tzl.js` | web | js | 3,783 | `e1f86a0d437d5e2488307d0b4a7fa142d80688f2a11b0acdca8474a33457c801` | MIT | 2.31.0 | https://registry.npmjs.org/moment/-/moment-2.31.0.tgz#package/locale/tzl.js |
| `npm/moment/2.31.0/min/moment-with-locales.min.js.map` | web | sourcemap | 266,941 | `208e1ab0ad95b2018f216a096b6497e04a87f4326d98310614acc820c5caf790` | MIT | 2.31.0 | https://registry.npmjs.org/moment/-/moment-2.31.0.tgz#package/min/moment-with-locales.min.js.map |
| `npm/moment/2.31.0/moment.d.ts` | web | source | 23,915 | `738e3252e981562718a1df62293a6a5333829073f1be8ed9a34c2f56f2153359` | MIT | 2.31.0 | https://registry.npmjs.org/moment/-/moment-2.31.0.tgz#package/moment.d.ts |
| `npm/moment/2.31.0/src/locale/ar-sa.js` | web | js | 3,042 | `270c96fde1f824cee84a9ceab5570d2288aaacc821f288daf2ea2e71edb37f63` | MIT | 2.31.0 | https://registry.npmjs.org/moment/-/moment-2.31.0.tgz#package/src/locale/ar-sa.js |
| `npm/moment/2.31.0/src/locale/x-pseudo.js` | web | js | 2,372 | `00b1702f8921340461e01d0d48f78010d8cbf3cb4ab5fa368eccb2488ff1b479` | MIT | 2.31.0 | https://registry.npmjs.org/moment/-/moment-2.31.0.tgz#package/src/locale/x-pseudo.js |

### npm-moment-timezone

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/moment-timezone/0.6.6/builds/moment-timezone-with-data-10-year-range.min.js` | web | js | 43,612 | `daee7deda454111cd0307cd93a2dc05556887557a81aad125ef0b0e3c15e76fd` | MIT | 0.6.6 | https://registry.npmjs.org/moment-timezone/-/moment-timezone-0.6.6.tgz#package/builds/moment-timezone-with-data-10-year-range.min.js |
| `npm/moment-timezone/0.6.6/builds/moment-timezone-with-data.js` | web | js | 751,722 | `00b2470443bf518aeabdaaeba6aa6324fa1a0c6fc814b4e17c48b3f5092091cc` | MIT | 0.6.6 | https://registry.npmjs.org/moment-timezone/-/moment-timezone-0.6.6.tgz#package/builds/moment-timezone-with-data.js |
| `npm/moment-timezone/0.6.6/builds/moment-timezone.min.js` | web | js | 8,881 | `c797997accb31096efdc407e3ffd73d99894a82399e5bb4ab0bdd07853f56264` | MIT | 0.6.6 | https://registry.npmjs.org/moment-timezone/-/moment-timezone-0.6.6.tgz#package/builds/moment-timezone.min.js |
| `npm/moment-timezone/0.6.6/data/meta/latest.json` | web | json | 97,944 | `c5a7f9fd534aa66cb2b30eba54e4d9ccc013c724269fd99f693c21508718b31c` | MIT | 0.6.6 | https://registry.npmjs.org/moment-timezone/-/moment-timezone-0.6.6.tgz#package/data/meta/latest.json |
| `npm/moment-timezone/0.6.6/data/packed/latest.json` | web | json | 728,880 | `3103c5c0eaa879615da630b74e2373ad9b571e0eae992e0b2a3db6e4475de2ce` | MIT | 0.6.6 | https://registry.npmjs.org/moment-timezone/-/moment-timezone-0.6.6.tgz#package/data/packed/latest.json |
| `npm/moment-timezone/0.6.6/moment-timezone-utils.d.ts` | web | source | 2,531 | `0627232ad0561f75deed1293789e3bca5c0957a4bda211ab35c099330d9e50d3` | MIT | 0.6.6 | https://registry.npmjs.org/moment-timezone/-/moment-timezone-0.6.6.tgz#package/moment-timezone-utils.d.ts |

### npm-monaco-editor

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/monaco-editor/0.58.0/esm/metadata.d.ts` | web | source | 3,756 | `0539028c3cde312679e6e121c19eea2b4118ef6007c7542d96f2b6a4884f056f` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/metadata.d.ts |
| `npm/monaco-editor/0.58.0/esm/vs/base/browser/ui/codicons/codicon/codicon.ttf` | web | font | 154,520 | `64027d2f24db48f81abe77f68c82e6aa70ee50e4827e1b6c3dd2b99170100a14` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/base/browser/ui/codicons/codicon/codicon.ttf |
| `npm/monaco-editor/0.58.0/esm/vs/base/browser/ui/iconLabel/iconLabel.js` | web | js | 13,277 | `35cf16143e27da41c01d99ae79d72dfce582e21ea0e21f246a2dbedfd31f881d` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/base/browser/ui/iconLabel/iconLabel.js |
| `npm/monaco-editor/0.58.0/esm/vs/editor/browser/viewParts/glyphMargin/glyphMargin.css` | web | css | 969 | `42cb2658283487fee6b8a8b0808de696271a123b24f0d78521cfab71ec87d52f` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/editor/browser/viewParts/glyphMargin/glyphMargin.css |
| `npm/monaco-editor/0.58.0/esm/vs/editor/contrib/codelens/browser/codelensWidget.css` | web | css | 2,029 | `8a2105852378f4b8b8411a19ef13388b110e056f903aba6702b4140fb02ca5c0` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/editor/contrib/codelens/browser/codelensWidget.css |
| `npm/monaco-editor/0.58.0/esm/vs/editor/contrib/colorPicker/browser/colorPickerContribution.js` | web | js | 3,677 | `258f31548187f2c271bed67f8ac6d7b1869e2cbc2538ae1ab874eff1f299f4e3` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/editor/contrib/colorPicker/browser/colorPickerContribution.js |
| `npm/monaco-editor/0.58.0/esm/vs/editor/contrib/inlineCompletions/browser/controller/inlineCompletionContextKeys.js` | web | js | 2,839 | `6a73a9891ace792eb0b4ab5a6e11ba76fc2804d880927665540fd6e5fcc136ed` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/editor/contrib/inlineCompletions/browser/controller/inlineCompletionContextKeys.js |
| `npm/monaco-editor/0.58.0/esm/vs/editor/contrib/linkedEditing/browser/linkedEditing.css` | web | css | 541 | `0c525cc13d88522b14a61b8d4d0376182362ee46c85edd3cbed25bef48e72b70` | MIT | 0.58.0 | https://registry.npmjs.org/monaco-editor/-/monaco-editor-0.58.0.tgz#package/esm/vs/editor/contrib/linkedEditing/browser/linkedEditing.css |

### npm-mupdf

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mupdf/1.28.6/dist/mupdf-wasm.js` | web | js | 28,861 | `44048fd1374dc17677947d8434338d0620f9e2581ab5f371904a931388dc531b` | AGPL-3.0-or-later | 1.28.6 | https://registry.npmjs.org/mupdf/-/mupdf-1.28.6.tgz#package/dist/mupdf-wasm.js |
| `npm/mupdf/1.28.6/dist/mupdf.js` | web | js | 103,250 | `5d237eadcb9640584e0050f6f958e547887b7a54d80a04043e12be9420931076` | AGPL-3.0-or-later | 1.28.6 | https://registry.npmjs.org/mupdf/-/mupdf-1.28.6.tgz#package/dist/mupdf.js |

### npm-mustache

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/mustache/4.2.0/mustache.min.js` | web | js | 11,790 | `d7fd0603512461e8edbd81686bead2ab82df3389b9cca235dd9d5b408848e02a` | MIT | 4.2.0 | https://registry.npmjs.org/mustache/-/mustache-4.2.0.tgz#package/mustache.min.js |
| `npm/mustache/4.2.0/mustache.mjs` | web | js | 23,522 | `0f6041f042ef7d23dc6b229dfd7b6f7af75aa192a72a458d82471cd2c0ac61f2` | MIT | 4.2.0 | https://registry.npmjs.org/mustache/-/mustache-4.2.0.tgz#package/mustache.mjs |

### npm-muuri

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/muuri/0.9.5/dist/muuri.js` | web | js | 264,377 | `9c62f1bd6660687950af86595f38258c1a2c4dcae761587b61e12f29ddde70e1` | MIT | 0.9.5 | https://registry.npmjs.org/muuri/-/muuri-0.9.5.tgz#package/dist/muuri.js |
| `npm/muuri/0.9.5/dist/muuri.min.js` | web | js | 84,257 | `4333ab522268a1f6c25ab0c72a74cfab0c4d9860eb3eb61db7bc7aafceb8a43a` | MIT | 0.9.5 | https://registry.npmjs.org/muuri/-/muuri-0.9.5.tgz#package/dist/muuri.min.js |

### npm-nanoid

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/nanoid/6.0.2/index.browser.js` | web | js | 1,337 | `47e7ea55e3c72052a1265be2b7abb7f606e48025c4e9e5a2ebe0adeb30ccbc18` | MIT | 6.0.2 | https://registry.npmjs.org/nanoid/-/nanoid-6.0.2.tgz#package/index.browser.js |
| `npm/nanoid/6.0.2/index.js` | web | js | 3,247 | `6d92c5d40b3eecfeb072c3543be4e74e331d23984de552ec6eec6efb3f7eff19` | MIT | 6.0.2 | https://registry.npmjs.org/nanoid/-/nanoid-6.0.2.tgz#package/index.js |

### npm-normalize.css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/normalize.css/8.0.1/normalize.css` | web | css | 6,138 | `580818700724d42d7fcc4979b0197971fca1c6d2e0286769237a0ac897df5512` | MIT | 8.0.1 | https://registry.npmjs.org/normalize.css/-/normalize.css-8.0.1.tgz#package/normalize.css |

### npm-notyf

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/notyf/3.10.0/notyf.js` | web | js | 19,464 | `c200d86bd555f63d8e66019e920edf2cce1817fbcc9b58b11c0bc19844110413` | MIT | 3.10.0 | https://registry.npmjs.org/notyf/-/notyf-3.10.0.tgz#package/notyf.js |
| `npm/notyf/3.10.0/notyf.min.css` | web | css | 5,159 | `23092f64d442ff74b6e8ed605b08c120d9ab3d9e3362f3d7e33ffdf0e2961e44` | MIT | 3.10.0 | https://registry.npmjs.org/notyf/-/notyf-3.10.0.tgz#package/notyf.min.css |
| `npm/notyf/3.10.0/notyf.umd.js` | web | js | 21,176 | `4123992c2f3bcd2034f4128542bf8d5cfefc5f4964215597c7c1b98abec79a5d` | MIT | 3.10.0 | https://registry.npmjs.org/notyf/-/notyf-3.10.0.tgz#package/notyf.umd.js |

### npm-nprogress

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/nprogress/0.2.0/nprogress.css` | web | css | 1,458 | `9e8d1ce5c703383070a7ef614a657956f3e92b01c2a5b5735c77b1224ba933a5` | MIT | 0.2.0 | https://registry.npmjs.org/nprogress/-/nprogress-0.2.0.tgz#package/nprogress.css |
| `npm/nprogress/0.2.0/nprogress.js` | web | js | 11,565 | `6b9611076ec2701c0115c4f9105fdfdc4e2fcc8ab21eb491f3bf27b1e358c3ae` | MIT | 0.2.0 | https://registry.npmjs.org/nprogress/-/nprogress-0.2.0.tgz#package/nprogress.js |

### npm-nunjucks

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/nunjucks/3.2.4/browser/nunjucks-slim.js` | web | js | 107,216 | `7adff7af2555dfc070185e6aee485a8185f5bb82e6c002581f3a9e0eb505ec06` | BSD-2-Clause | 3.2.4 | https://registry.npmjs.org/nunjucks/-/nunjucks-3.2.4.tgz#package/browser/nunjucks-slim.js |
| `npm/nunjucks/3.2.4/browser/nunjucks.min.js` | web | js | 90,596 | `93769288b3eb63fff02d40406ba4d2d49f48b70f31576cdc330ee7f626856f3f` | BSD-2-Clause | 3.2.4 | https://registry.npmjs.org/nunjucks/-/nunjucks-3.2.4.tgz#package/browser/nunjucks.min.js |

### npm-ogv

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ogv/1.9.0/dist/ogv-decoder-video-av1-mt-wasm.wasm` | web | wasm | 422,253 | `2af7ed03ca87b0c26c3c6f851e76c937665961ef2ee908705166d25ebc68ed5f` | MIT | 1.9.0 | https://registry.npmjs.org/ogv/-/ogv-1.9.0.tgz#package/dist/ogv-decoder-video-av1-mt-wasm.wasm |
| `npm/ogv/1.9.0/dist/ogv-decoder-video-av1-simd-mt-wasm.wasm` | web | wasm | 487,062 | `73ab8a6ac3c2d5a72e11a3b904f1a535b81dfc676552a9f6aace0ee896716274` | MIT | 1.9.0 | https://registry.npmjs.org/ogv/-/ogv-1.9.0.tgz#package/dist/ogv-decoder-video-av1-simd-mt-wasm.wasm |
| `npm/ogv/1.9.0/dist/ogv-decoder-video-av1-wasm.js` | web | js | 8,524 | `c89f9ea2551585535908584a6adbf490aa9f7ca5dac19a5ed4bb30aafbed46ee` | MIT | 1.9.0 | https://registry.npmjs.org/ogv/-/ogv-1.9.0.tgz#package/dist/ogv-decoder-video-av1-wasm.js |
| `npm/ogv/1.9.0/dist/ogv-decoder-video-vp8-wasm.wasm` | web | wasm | 110,097 | `3175074b9bfd47317a550bbab287ca876ff66f71dfa5aa43ab1ab8897dc5252d` | MIT | 1.9.0 | https://registry.npmjs.org/ogv/-/ogv-1.9.0.tgz#package/dist/ogv-decoder-video-vp8-wasm.wasm |
| `npm/ogv/1.9.0/dist/ogv-decoder-video-vp9-simd-wasm.wasm` | web | wasm | 245,451 | `cbda2405504e14adfd2d2b7c18e4516c114c81f24cbd937e1f1376aafaa76fed` | MIT | 1.9.0 | https://registry.npmjs.org/ogv/-/ogv-1.9.0.tgz#package/dist/ogv-decoder-video-vp9-simd-wasm.wasm |
| `npm/ogv/1.9.0/dist/ogv-worker-audio.js` | web | js | 9,603 | `da00c90526f1248f0a5787bcdc44825f55161fe6e1bb32f134b2a5d58a37c439` | MIT | 1.9.0 | https://registry.npmjs.org/ogv/-/ogv-1.9.0.tgz#package/dist/ogv-worker-audio.js |

### npm-onnxruntime-web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/onnxruntime-web/1.31.1/dist/ort.wasm.min.mjs` | web | js | 53,725 | `c21d9c326d453a4a61398270c804d5979e118540597cb0c07f7b3d64e6098234` | MIT | 1.31.1 | https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-1.31.1.tgz#package/dist/ort.wasm.min.mjs |
| `npm/onnxruntime-web/1.31.1/lib/onnxjs/backends/webgl/texture-data-encoder.js` | web | js | 3,909 | `73eb14064e389fa01c0d0c133b32709ba89c5b3e246ffd79c29d3674af224bff` | MIT | 1.31.1 | https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-1.31.1.tgz#package/lib/onnxjs/backends/webgl/texture-data-encoder.js |
| `npm/onnxruntime-web/1.31.1/lib/onnxjs/backends/webgl/utils.js.map` | web | sourcemap | 2,596 | `50b6598e065b20339672092c9db3f0f8be35227c049fbe2e633d1eaa60bc82a9` | MIT | 1.31.1 | https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-1.31.1.tgz#package/lib/onnxjs/backends/webgl/utils.js.map |
| `npm/onnxruntime-web/1.31.1/lib/onnxjs/ort-schema/flatbuffers/onnxruntime/fbs/dimension.js` | web | js | 3,564 | `25356862d5cff4dc28d021bdafbac8106a03122de672078148631c932695041d` | MIT | 1.31.1 | https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-1.31.1.tgz#package/lib/onnxjs/ort-schema/flatbuffers/onnxruntime/fbs/dimension.js |

### npm-open-props

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/open-props/1.7.23/build/to-object.js` | web | js | 1,072 | `7471dd61b6289dc339e6b3fd35669206620b87783de10e8c315b976c72515489` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/build/to-object.js |
| `npm/open-props/1.7.23/build/to-tokens.js` | web | js | 622 | `a4cea9921380549a973d2b2114996c9e04491063eb196d6ee467f28d2b9b2abf` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/build/to-tokens.js |
| `npm/open-props/1.7.23/buttons.min.css` | web | css | 9,181 | `0df32ae2a066d72609ad51598f987e47301144e07100c67e0dd31012cfe06631` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/buttons.min.css |
| `npm/open-props/1.7.23/colors-oklch.min.css` | web | css | 768 | `9b83143921b4d890279e83841e1437fa5ba33e651ed0d6fca39f7a7e71da50c3` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/colors-oklch.min.css |
| `npm/open-props/1.7.23/open-props.figma-tokens.json` | web | json | 49,682 | `d5e183b13cbfe27d57343b2dec6ab13e2e36905fda194659007371bfa0478e99` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/open-props.figma-tokens.json |
| `npm/open-props/1.7.23/open-props.resolver.json` | web | json | 150,377 | `53772d74a3fe778e50ff44d2432ef3febc7234f1e58bc77568c4f1c8a0398b16` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/open-props.resolver.json |
| `npm/open-props/1.7.23/open-props.style-dictionary-tokens.json` | web | json | 39,204 | `2d53256821afd10b38d9014cd889aab469f3bdba20bc49b901f893f30b9a8913` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/open-props.style-dictionary-tokens.json |
| `npm/open-props/1.7.23/open-props.tokens.json` | web | json | 43,225 | `2c2f9fe8bd46ed5cd7749d576d45c58c7218bcdb59dfb74473daa32f355d42e5` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/open-props.tokens.json |
| `npm/open-props/1.7.23/src/props.media.css` | web | css | 2,578 | `d898e8904fb72caf3ffc08b1a5d8b06712ccbcafde0e59c8717647fa170280b1` | MIT | 1.7.23 | https://registry.npmjs.org/open-props/-/open-props-1.7.23.tgz#package/src/props.media.css |

### npm-opencascade.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/opencascade.js/1.1.1/.devcontainer/devcontainer.json` | web | json | 1,510 | `61272eb565b2e60e0e24f3b10a4aa154cbec28874bb0bc8d7a1f06aa77a8dab4` | LGPL-2.1-only | 1.1.1 | https://registry.npmjs.org/opencascade.js/-/opencascade.js-1.1.1.tgz#package/.devcontainer/devcontainer.json |
| `npm/opencascade.js/1.1.1/dist/opencascade.wasm.js` | web | js | 330,809 | `be54247b3805dfb18493ddc35b936521fe3bda8f95f462cf0a24604ba561168f` | LGPL-2.1-only | 1.1.1 | https://registry.npmjs.org/opencascade.js/-/opencascade.js-1.1.1.tgz#package/dist/opencascade.wasm.js |

### npm-owl.carousel

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/owl.carousel/2.3.4/dist/assets/owl.carousel.css` | web | css | 4,744 | `aaf08be6ae4ed211293a6d4280e2d052e1f332eb0066a0dc0192fd8a3a9f39d2` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/dist/assets/owl.carousel.css |
| `npm/owl.carousel/2.3.4/dist/assets/owl.theme.green.css` | web | css | 1,378 | `5e2f3cf669603452752f20e297045c15eb8260141452d09bc45f3f0f60f120fd` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/dist/assets/owl.theme.green.css |
| `npm/owl.carousel/2.3.4/docs/assets/js/foundation.min.js` | web | js | 90,270 | `bea8e6b3fa25dd55fc73e480a7494c5013d43e52acc65c689646fb0022ae9938` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/assets/js/foundation.min.js |
| `npm/owl.carousel/2.3.4/docs/assets/owlcarousel/assets/owl.theme.default.css` | web | css | 1,380 | `9d7055ec6af6954d2df80c0ab274b4e4362dcd9f35a184d74ba923ecb0501df3` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/assets/owlcarousel/assets/owl.theme.default.css |
| `npm/owl.carousel/2.3.4/docs/assets/vendors/highlight.js` | web | js | 30,174 | `394ba66c60363bad20e180f3f746e7568d6309c17132b3eceb6ed013da70139a` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/assets/vendors/highlight.js |
| `npm/owl.carousel/2.3.4/docs/assets/vendors/jquery.min.map` | web | sourcemap | 132,370 | `d5e886300d32d640f93ff6d79d36a24ca93cbedbd0f080b69d70282351c95f21` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/assets/vendors/jquery.min.map |
| `npm/owl.carousel/2.3.4/docs/demos/autowidth.html` | web | html | 7,208 | `9cd56ae062f4e0eab5b949f2939182c922a388b68eff878ca7a33786f416e9e9` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/demos/autowidth.html |
| `npm/owl.carousel/2.3.4/docs/demos/rtl.html` | web | html | 6,636 | `54b91f7f290e8ee81d8acd38b165d9c6fdc7a0a7a0c60a603ad1d4043c8432fb` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/demos/rtl.html |
| `npm/owl.carousel/2.3.4/docs/docs/api-classes.html` | web | html | 9,378 | `6afeeb5ab0138185fc8df639eb1e2944d0a813d400781644a7fc6e5262ad47a2` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/docs/api-classes.html |
| `npm/owl.carousel/2.3.4/docs/docs/api-options.html` | web | html | 17,058 | `66982679afc99416cb20c969eb8ad2d2f1e2c610afb9cb3fc010769fc2f49d3e` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs/docs/api-options.html |
| `npm/owl.carousel/2.3.4/docs_src/data/classes.json` | web | json | 2,025 | `1536932ed6c222aae200b74ec411c60a15dc746b5d627671b4defdb75cbccc31` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs_src/data/classes.json |
| `npm/owl.carousel/2.3.4/docs_src/data/events.json` | web | json | 4,549 | `4903ee2dd0ace0d428731e56bc2eed391544899f674af2b4e6f2227fd535ddd2` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs_src/data/events.json |
| `npm/owl.carousel/2.3.4/docs_src/data/features.json` | web | json | 1,152 | `12ef15eed54eba522d9abf7899abfe929c301b4e1f9044eed5915f52bbbdc370` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs_src/data/features.json |
| `npm/owl.carousel/2.3.4/docs_src/data/options.json` | web | json | 8,056 | `5dbf444e4b581d94680263dc8bc2a612906ef90979592a5a4221d33bc940085b` | SEE LICENSE IN https://github.com/OwlCarousel2/OwlCarousel2/blob/master/LICENSE | 2.3.4 | https://registry.npmjs.org/owl.carousel/-/owl.carousel-2.3.4.tgz#package/docs_src/data/options.json |

### npm-p5

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/p5/2.4.0/dist/strands/strands_FES.js` | web | js | 627 | `bfe46c0f3d7e9438135115d084014f37ba1ef5d39696d19d29875dadacd10e09` | LGPL-2.1 | 2.4.0 | https://registry.npmjs.org/p5/-/p5-2.4.0.tgz#package/dist/strands/strands_FES.js |
| `npm/p5/2.4.0/dist/utilities/time_date.js` | web | js | 7,830 | `efdd30dd10c379ceb456b71db19a823e9c579d4066f792310ad62b1c8c5f5025` | LGPL-2.1 | 2.4.0 | https://registry.npmjs.org/p5/-/p5-2.4.0.tgz#package/dist/utilities/time_date.js |
| `npm/p5/2.4.0/translations/en/translation.json` | web | json | 7,314 | `a4abb7929052d30ed2e72f2f7f154c3c52b5ea82b7618d00f62b12f9288a2eec` | LGPL-2.1 | 2.4.0 | https://registry.npmjs.org/p5/-/p5-2.4.0.tgz#package/translations/en/translation.json |
| `npm/p5/2.4.0/translations/es/translation.json` | web | json | 1,617 | `11df11e194a8418e4531751ebdcaf28d8e372b492e23b1d3cec7a4f8e32bfdf7` | LGPL-2.1 | 2.4.0 | https://registry.npmjs.org/p5/-/p5-2.4.0.tgz#package/translations/es/translation.json |
| `npm/p5/2.4.0/translations/hi/translation.json` | web | json | 14,901 | `afa7c3e65adf4fa4946162a0e01a3781db2447ccd08fac70b0feebbb5238e095` | LGPL-2.1 | 2.4.0 | https://registry.npmjs.org/p5/-/p5-2.4.0.tgz#package/translations/hi/translation.json |
| `npm/p5/2.4.0/translations/zh/translation.json` | web | json | 6,488 | `b36b208a68a179a52694f5b8c6a908e3ae3669a7cbbb4a1cbb00744b043f0bab` | LGPL-2.1 | 2.4.0 | https://registry.npmjs.org/p5/-/p5-2.4.0.tgz#package/translations/zh/translation.json |

### npm-pako

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pako/3.0.3/dist/browser/pako.esm.min.mjs` | web | js | 45,588 | `847b2a6c53bff2a90f961f405a5d6c2186ebb650c96792849006c825c798f76e` | (MIT AND Zlib) | 3.0.3 | https://registry.npmjs.org/pako/-/pako-3.0.3.tgz#package/dist/browser/pako.esm.min.mjs |
| `npm/pako/3.0.3/dist/browser/pako_deflate.umd.min.js.map` | web | sourcemap | 181,431 | `6a00f860313a87e962c4e7cac49ae547169fb08ce526193ef3d7397b5e67a48c` | (MIT AND Zlib) | 3.0.3 | https://registry.npmjs.org/pako/-/pako-3.0.3.tgz#package/dist/browser/pako_deflate.umd.min.js.map |
| `npm/pako/3.0.3/dist/browser/pako_inflate.umd.min.js` | web | js | 32,553 | `04a895459e5b456d4883d55f14e2e414864ee023b90b1ce51c759cf7b7ade73b` | (MIT AND Zlib) | 3.0.3 | https://registry.npmjs.org/pako/-/pako-3.0.3.tgz#package/dist/browser/pako_inflate.umd.min.js |

### npm-papaparse

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/papaparse/5.7.1/papaparse.js` | web | js | 51,775 | `1dd8f1e130eff02124dbdd0ce6542f57b1878af9bd71ce65c7c05f2ac787051e` | MIT | 5.7.1 | https://registry.npmjs.org/papaparse/-/papaparse-5.7.1.tgz#package/papaparse.js |
| `npm/papaparse/5.7.1/player/player.css` | web | css | 12,326 | `d05758ff5aad125b7ed8300a144fd8023a4d9796bf9875472b12053a5c89c0e6` | MIT | 5.7.1 | https://registry.npmjs.org/papaparse/-/papaparse-5.7.1.tgz#package/player/player.css |
| `npm/papaparse/5.7.1/player/player.html` | web | html | 2,967 | `6954c3b584e64ee3bd3001b231b977aa1cbc954da8ef3a98345c6eb50524dd97` | MIT | 5.7.1 | https://registry.npmjs.org/papaparse/-/papaparse-5.7.1.tgz#package/player/player.html |
| `npm/papaparse/5.7.1/player/player.js` | web | js | 4,050 | `fcad961e9914c7f8c7a6b1fd44c240c75f4cdcb38db0bd462b5b8a96f38ae346` | MIT | 5.7.1 | https://registry.npmjs.org/papaparse/-/papaparse-5.7.1.tgz#package/player/player.js |

### npm-paper

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/paper/0.17.0/dist/docs/assets/css/docs.css` | web | css | 8,542 | `fab22c35d35440be3a7dfacfcfe609dc369bb1a65b4ae8ba1138194b91d3a03c` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/assets/css/docs.css |
| `npm/paper/0.17.0/dist/docs/classes/ChangeFlag.html` | web | html | 6,312 | `cfab226b15d62f6f0cfe26de8694f1045393861779ffd8b69d6b5db966492db2` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/classes/ChangeFlag.html |
| `npm/paper/0.17.0/dist/docs/classes/EffectInstance.html` | web | html | 5,878 | `00db8ec8eb16d6ca5918cdabd6e25dd35d218731bd4040559bf8947bb0036913` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/classes/EffectInstance.html |
| `npm/paper/0.17.0/dist/docs/classes/PatternDefinition.html` | web | html | 7,399 | `5b1d8123931bfb9a4496463985ca2206799a21d4266e5a09bed2e08a5beddc4c` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/classes/PatternDefinition.html |
| `npm/paper/0.17.0/dist/docs/classes/Point.html` | web | html | 55,856 | `8e5df00d292d8157171d4e3ab51dd706a2c84489c26d27af2ead8a796d27f9fa` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/classes/Point.html |
| `npm/paper/0.17.0/dist/docs/classes/PointText.html` | web | html | 208,777 | `0497bda25c4c7cc93469e5305e738867e24e9e9d0f8c75d795069fe14ba62353` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/classes/PointText.html |
| `npm/paper/0.17.0/dist/docs/classes/StrokeProfileStop.html` | web | html | 7,739 | `cdedc57287a86a8da97a133f7e1619174f19ce255865265618d7fe3e1a8cd4c8` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/docs/classes/StrokeProfileStop.html |
| `npm/paper/0.17.0/dist/node/browser.js` | web | js | 546 | `8c9c3d0634ca2c895be3cff7e5aace7d97d67ccd7ee7a7aafe70f9ecdbdb3b01` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/node/browser.js |
| `npm/paper/0.17.0/dist/node/extend.js` | web | js | 6,223 | `b09e2bfd406ee9c3085e2ece543eb5b9b484a5829a3ccc1cddc7c5f7f7e49f9e` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/dist/node/extend.js |
| `npm/paper/0.17.0/examples/Node.js/in.json` | web | json | 84,190 | `53f78a710253795ea90508725189c5180fd3423ce30d131e7c34941f75dba449` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/examples/Node.js/in.json |
| `npm/paper/0.17.0/examples/Node.js/in.svg` | web | svg | 1,109 | `581650f909b6616d8301a93d472aecec8c1e5670f9e74c5140651554dcb1a9aa` | MIT | 0.17.0 | https://registry.npmjs.org/paper/-/paper-0.17.0.tgz#package/examples/Node.js/in.svg |

### npm-particles.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/particles.js/2.0.0/demo/css/style.css` | web | css | 2,585 | `8481889b78591f37224a5124b19a2160c98ec3ee33ad248c93c818c09a04a487` | MIT | 2.0.0 | https://registry.npmjs.org/particles.js/-/particles.js-2.0.0.tgz#package/demo/css/style.css |
| `npm/particles.js/2.0.0/demo/index.html` | web | html | 1,448 | `10b5f07c90d1c5eef9ff475ab8541fd40df670cf82d089180c3aa27642590714` | MIT | 2.0.0 | https://registry.npmjs.org/particles.js/-/particles.js-2.0.0.tgz#package/demo/index.html |
| `npm/particles.js/2.0.0/demo/js/lib/stats.js` | web | js | 3,560 | `6d066e878f6b68c5b02ad9d1c8fc83bafd8df70f5c4f7894d5b3a201693fe796` | MIT | 2.0.0 | https://registry.npmjs.org/particles.js/-/particles.js-2.0.0.tgz#package/demo/js/lib/stats.js |
| `npm/particles.js/2.0.0/demo/particles.json` | web | json | 2,137 | `05275ca9d8a1d84da84af852a6bdf9c545ff112291cdbfd94972095538dc472b` | MIT | 2.0.0 | https://registry.npmjs.org/particles.js/-/particles.js-2.0.0.tgz#package/demo/particles.json |
| `npm/particles.js/2.0.0/particles.js` | web | js | 43,009 | `89c8e085c3da89b31fd63bf88102068b931e58d1de9b64a2b29728ac28827d28` | MIT | 2.0.0 | https://registry.npmjs.org/particles.js/-/particles.js-2.0.0.tgz#package/particles.js |

### npm-pdf-lib

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pdf-lib/1.17.1/es/core/acroform/flags.js` | web | js | 7,361 | `a9ac6e322aee74ef6826e602ec417b6c49f7feb84d0c080454b44b778342a0a3` | MIT | 1.17.1 | https://registry.npmjs.org/pdf-lib/-/pdf-lib-1.17.1.tgz#package/es/core/acroform/flags.js |
| `npm/pdf-lib/1.17.1/es/core/writers/PDFStreamWriter.js` | web | js | 6,327 | `51f5ecb76baaf5d065dfccbbec42bb86c5f7e8e1d2fab832e2d4ef28aed96b41` | MIT | 1.17.1 | https://registry.npmjs.org/pdf-lib/-/pdf-lib-1.17.1.tgz#package/es/core/writers/PDFStreamWriter.js |

### npm-pdfjs-dist

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pdfjs-dist/6.5.438/build/pdf.sandbox.mjs` | web | js | 121,018 | `b5a57944dec988fe44210c8b1fa6f69d972e231dc0218a236ae22f1846b9bfa5` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/build/pdf.sandbox.mjs |
| `npm/pdfjs-dist/6.5.438/build/pdf.sandbox.mjs.map` | web | sourcemap | 15,528 | `0ee1e3abe92f206e83ade50162a2db4cd387b5526bb2c153a4304ed27f5286ac` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/build/pdf.sandbox.mjs.map |
| `npm/pdfjs-dist/6.5.438/build/pdf.worker.mjs` | web | js | 2,248,830 | `43710009ea26bfbcb615524946e46e3aaf8ad927514f5e465e8ff6d18044ffe9` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/build/pdf.worker.mjs |
| `npm/pdfjs-dist/6.5.438/legacy/build/pdf.worker.min.mjs` | web | js | 1,327,591 | `b4c8353ded0d88d2e2009574a29eb4e0c3ff7e942ecdf51ef5f71566a9667f31` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/legacy/build/pdf.worker.min.mjs |
| `npm/pdfjs-dist/6.5.438/legacy/web/images/comment-editButton.svg` | web | svg | 908 | `e79c41bf53a89ced9a3ad364a49943813189d06fd96174952e5fb2636938b70f` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/legacy/web/images/comment-editButton.svg |
| `npm/pdfjs-dist/6.5.438/standard_fonts/LiberationSans-Regular.ttf` | web | font | 139,512 | `f8ace1f892b2bd9dc1792ba7f097fa7588f84fed48321480e04de5390828221f` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/standard_fonts/LiberationSans-Regular.ttf |
| `npm/pdfjs-dist/6.5.438/types/web/text_highlighter.d.ts` | web | source | 2,165 | `df180533f2f1ba79735d3d0547ad025b1646641ddeb31d0177ae74932843bf1d` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/types/web/text_highlighter.d.ts |
| `npm/pdfjs-dist/6.5.438/wasm/qcms_bg.wasm` | web | wasm | 96,589 | `663d86126d5f5fcb1c61490f94353e2a8375660b8c5498ab3ebab5a34b08800e` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/wasm/qcms_bg.wasm |
| `npm/pdfjs-dist/6.5.438/wasm/quickjs-eval.wasm` | web | wasm | 469,105 | `7bcacc9f22cacf7e9b23866d2a6d1639693d40c7f144e41b7c69ed37ba9cbe8f` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/wasm/quickjs-eval.wasm |
| `npm/pdfjs-dist/6.5.438/web/images/findbarButton-next.svg` | web | svg | 578 | `3029879b7e1060d54c4edcfe0c93c8c3b8c1756fb794e5d4add64028b5f99fab` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/web/images/findbarButton-next.svg |
| `npm/pdfjs-dist/6.5.438/web/images/secondaryToolbarButton-scrollVertical.svg` | web | svg | 969 | `79871e2329cbb4dc2b6df94aae5f3074b3fdebffba46fe7d3ade9aff5726bfb0` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/web/images/secondaryToolbarButton-scrollVertical.svg |
| `npm/pdfjs-dist/6.5.438/web/pdf_viewer.css` | web | css | 168,800 | `d341eac2069f7f3c1f68d1edc297b665fd8a0e2a593e145b85200729823df2a2` | Apache-2.0 | 6.5.438 | https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz#package/web/pdf_viewer.css |

### npm-pdfmake

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pdfmake/0.3.16/build/standard-fonts/Symbol.js` | web | js | 3,687 | `72a00a2f5ea2d60fd538a7ae13ac55102239530ae6f6cb6fcc008003f8cd25cb` | MIT | 0.3.16 | https://registry.npmjs.org/pdfmake/-/pdfmake-0.3.16.tgz#package/build/standard-fonts/Symbol.js |
| `npm/pdfmake/0.3.16/fonts/Roboto/Roboto-Italic.ttf` | web | font | 162,900 | `0efc07ef597e416675d3bb82585d78f93558d76f7aa692f12ff1e857a81c3db4` | MIT | 0.3.16 | https://registry.npmjs.org/pdfmake/-/pdfmake-0.3.16.tgz#package/fonts/Roboto/Roboto-Italic.ttf |
| `npm/pdfmake/0.3.16/fonts/Roboto/Roboto-Medium.ttf` | web | font | 157,400 | `71f5e045584ffccfe28e89abc8b4d91841c824c9c9a8379009ef6711f22b462d` | MIT | 0.3.16 | https://registry.npmjs.org/pdfmake/-/pdfmake-0.3.16.tgz#package/fonts/Roboto/Roboto-Medium.ttf |
| `npm/pdfmake/0.3.16/js/browser-extensions/fonts/Roboto.js` | web | js | 1,254 | `307543ecc67c24fef8d3e23884bd73461d58b1483e52facf7081b7ea3cf67b26` | MIT | 0.3.16 | https://registry.npmjs.org/pdfmake/-/pdfmake-0.3.16.tgz#package/js/browser-extensions/fonts/Roboto.js |

### npm-peerjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/peerjs/1.5.5/dist/bundler.mjs` | web | js | 81,895 | `47971730b92adb935bd790c0f34bf304208bee8417d49fdf9251658d8aba15b1` | MIT | 1.5.5 | https://registry.npmjs.org/peerjs/-/peerjs-1.5.5.tgz#package/dist/bundler.mjs |
| `npm/peerjs/1.5.5/dist/peerjs.js` | web | js | 218,391 | `dea68753065f5fdf4451b8a0d192c2a1f7c2b385c39ef2359e0446f20fe3765f` | MIT | 1.5.5 | https://registry.npmjs.org/peerjs/-/peerjs-1.5.5.tgz#package/dist/peerjs.js |
| `npm/peerjs/1.5.5/dist/types.d.ts.map` | web | sourcemap | 10,784 | `b4fce0eddfafb5aa6ba2d36cae634832fed0d16ce77fe08f42fc0b7afde1c5c8` | MIT | 1.5.5 | https://registry.npmjs.org/peerjs/-/peerjs-1.5.5.tgz#package/dist/types.d.ts.map |

### npm-phaser

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/phaser/4.3.0/scripts/perf/gl-api.json` | web | json | 17,506 | `8e883786a68928466c28c4ee24b0c2129eaa6a1e4320f394c7ef474fec8edeb1` | MIT | 4.3.0 | https://registry.npmjs.org/phaser/-/phaser-4.3.0.tgz#package/scripts/perf/gl-api.json |
| `npm/phaser/4.3.0/scripts/tsgen/bin/Parser.js.map` | web | sourcemap | 21,345 | `2e0c1563ecc74973bcbce6a3587c04934ca6bf4522e596fd27b25d6d1728d329` | MIT | 4.3.0 | https://registry.npmjs.org/phaser/-/phaser-4.3.0.tgz#package/scripts/tsgen/bin/Parser.js.map |
| `npm/phaser/4.3.0/scripts/tsgen/jsdoc-tsd.conf.json` | web | json | 965 | `f3850b0e75f1eff85498572ca0980b16b1cb810e8b7a0e60ad707243e52cc950` | MIT | 4.3.0 | https://registry.npmjs.org/phaser/-/phaser-4.3.0.tgz#package/scripts/tsgen/jsdoc-tsd.conf.json |
| `npm/phaser/4.3.0/src/physics/matter-js/lib/geometry/Axes.js` | web | js | 1,673 | `b74d124e19d3db894409884f3c7c3ccb08eb5a740d35e6da8ec0ffe7776a1fe3` | MIT | 4.3.0 | https://registry.npmjs.org/phaser/-/phaser-4.3.0.tgz#package/src/physics/matter-js/lib/geometry/Axes.js |
| `npm/phaser/4.3.0/src/physics/matter-js/lib/render/Render.js` | web | js | 59,460 | `ff09d069cedda1dd327b3239f1fd84bd82546d634aa6781e69245618c1237906` | MIT | 4.3.0 | https://registry.npmjs.org/phaser/-/phaser-4.3.0.tgz#package/src/physics/matter-js/lib/render/Render.js |

### npm-photoswipe

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/photoswipe/5.4.4/dist/photoswipe.css` | web | css | 7,423 | `b0eaaae0b9de064d25e2f18517b9011a526d9b2142376e1c0febd096cebab9f3` | MIT | 5.4.4 | https://registry.npmjs.org/photoswipe/-/photoswipe-5.4.4.tgz#package/dist/photoswipe.css |
| `npm/photoswipe/5.4.4/dist/photoswipe.esm.js` | web | js | 189,114 | `8fb6d883c58b0df716d6cb15268058c273e4e6d0b8d17f6ea85b3ce78e417748` | MIT | 5.4.4 | https://registry.npmjs.org/photoswipe/-/photoswipe-5.4.4.tgz#package/dist/photoswipe.esm.js |
| `npm/photoswipe/5.4.4/dist/photoswipe.esm.js.map` | web | sourcemap | 379,188 | `9049aec3a24580998c6340023124aed4db8dd213b8fd9a8a793c63a83595a364` | MIT | 5.4.4 | https://registry.npmjs.org/photoswipe/-/photoswipe-5.4.4.tgz#package/dist/photoswipe.esm.js.map |
| `npm/photoswipe/5.4.4/dist/photoswipe.esm.min.js` | web | js | 54,270 | `542069771beb34dc461cdb9374da8af643c591ebf65d8ec36331dd9a0681ebd4` | MIT | 5.4.4 | https://registry.npmjs.org/photoswipe/-/photoswipe-5.4.4.tgz#package/dist/photoswipe.esm.min.js |

### npm-pikaday

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pikaday/1.8.2/css/pikaday.css` | web | css | 4,420 | `8c1e90dad6a7cf7aea83622e85032b766db7470604ea348dfa966cdf443bc7b2` | (0BSD OR MIT) | 1.8.2 | https://registry.npmjs.org/pikaday/-/pikaday-1.8.2.tgz#package/css/pikaday.css |
| `npm/pikaday/1.8.2/css/site.css` | web | css | 774 | `e5d8b0c78559ea54e453888deb259d143325fa87f9cfbe6c43ddeb29b9f8c171` | (0BSD OR MIT) | 1.8.2 | https://registry.npmjs.org/pikaday/-/pikaday-1.8.2.tgz#package/css/site.css |
| `npm/pikaday/1.8.2/css/theme.css` | web | css | 1,336 | `3fd473dc542628e27d39cce806c1cae5588ca1cc9682ea28b4de9a8e4712c79b` | (0BSD OR MIT) | 1.8.2 | https://registry.npmjs.org/pikaday/-/pikaday-1.8.2.tgz#package/css/theme.css |
| `npm/pikaday/1.8.2/pikaday.js` | web | js | 42,544 | `8ed889b78e8e965ae782fac78b03f0ae2fe49a130f4b1a85391e535cc984a1ac` | (0BSD OR MIT) | 1.8.2 | https://registry.npmjs.org/pikaday/-/pikaday-1.8.2.tgz#package/pikaday.js |
| `npm/pikaday/1.8.2/plugins/pikaday.jquery.js` | web | js | 1,531 | `32cbecf9122e3948dcc8c94cc045de93d0d2ed66807004b62570abe739681109` | (0BSD OR MIT) | 1.8.2 | https://registry.npmjs.org/pikaday/-/pikaday-1.8.2.tgz#package/plugins/pikaday.jquery.js |

### npm-pinia

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pinia/4.1.0/dist/pinia.d.ts` | web | source | 36,996 | `f3f9e8ef50eae6effc00fb17d849b5a06b5d681b9b5268bb2398b1854482ecac` | MIT | 4.1.0 | https://registry.npmjs.org/pinia/-/pinia-4.1.0.tgz#package/dist/pinia.d.ts |
| `npm/pinia/4.1.0/dist/pinia.iife.js` | web | js | 34,455 | `e24083be76016cfb7eac0d192424e7ccd38418c756c2ce8782c092a25aaac0df` | MIT | 4.1.0 | https://registry.npmjs.org/pinia/-/pinia-4.1.0.tgz#package/dist/pinia.iife.js |
| `npm/pinia/4.1.0/dist/pinia.iife.prod.js` | web | js | 5,558 | `af6603d692710c879ef45a509efc4a9c8267ce0efe5120a14dff264cb3082126` | MIT | 4.1.0 | https://registry.npmjs.org/pinia/-/pinia-4.1.0.tgz#package/dist/pinia.iife.prod.js |
| `npm/pinia/4.1.0/dist/pinia.js` | web | js | 52,714 | `fdce9619cce623739fa4186419bebb45b7f80fa6b3d8244f06eef1b46be588f0` | MIT | 4.1.0 | https://registry.npmjs.org/pinia/-/pinia-4.1.0.tgz#package/dist/pinia.js |

### npm-pixi.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pixi.js/8.23.0/lib/filters/defaults/alpha/AlphaFilter.js` | web | js | 2,428 | `7a5b288ae1afa6604c054ab7c9f7146e33475f23373704e542b7a47e8d0aa840` | MIT | 8.23.0 | https://registry.npmjs.org/pixi.js/-/pixi.js-8.23.0.tgz#package/lib/filters/defaults/alpha/AlphaFilter.js |
| `npm/pixi.js/8.23.0/lib/rendering/renderers/gl/context/GlContextSystem.js` | web | js | 9,866 | `07ffc827dd49e3aabdd98472579e95a512e1c80b54466796b3c886ca1946fe3c` | MIT | 8.23.0 | https://registry.npmjs.org/pixi.js/-/pixi.js-8.23.0.tgz#package/lib/rendering/renderers/gl/context/GlContextSystem.js |
| `npm/pixi.js/8.23.0/lib/unsafe-eval/uniforms/uniformSyncFunctions.js.map` | web | sourcemap | 25,109 | `710209a9a6fbb80c94d7424d2819bc6d5702ef306e38092891ca75414aecb4ef` | MIT | 8.23.0 | https://registry.npmjs.org/pixi.js/-/pixi.js-8.23.0.tgz#package/lib/unsafe-eval/uniforms/uniformSyncFunctions.js.map |
| `npm/pixi.js/8.23.0/transcoders/basis/basis_transcoder.wasm` | web | wasm | 447,033 | `3917fefc3fa2aa48c490b7c293b0274e5f79222edf9942e96deacce00bd4ca4b` | MIT | 8.23.0 | https://registry.npmjs.org/pixi.js/-/pixi.js-8.23.0.tgz#package/transcoders/basis/basis_transcoder.wasm |
| `npm/pixi.js/8.23.0/transcoders/ktx/libktx.wasm` | web | wasm | 713,727 | `f75f866eb60d67ca95ab836690ccfe53ad851d329b135a489e438da207baa44a` | MIT | 8.23.0 | https://registry.npmjs.org/pixi.js/-/pixi.js-8.23.0.tgz#package/transcoders/ktx/libktx.wasm |

### npm-plotly.js-dist-min

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/plotly.js-dist-min/4.3.1/plotly.min.js` | web | js | 4,821,291 | `367a0bf2901fce0962aa5eb7b2313b80b09e07fb14a2b19703218717bb21db4f` | MIT | 4.3.1 | https://registry.npmjs.org/plotly.js-dist-min/-/plotly.js-dist-min-4.3.1.tgz#package/plotly.min.js |
| `npm/plotly.js-dist-min/4.3.1/src/types/lib/common.d.ts` | web | source | 5,826 | `8b94879e741119f4cf0fd9fd3d337c48c53c2360fae91f404a6ac11d03cd200b` | MIT | 4.3.1 | https://registry.npmjs.org/plotly.js-dist-min/-/plotly.js-dist-min-4.3.1.tgz#package/src/types/lib/common.d.ts |

### npm-plyr

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/plyr/3.8.5/cspell.json` | web | json | 1,010 | `5118e31e2ec19647b3797ba7756df3635e585363b6dc48e646c9a5560ad3ab23` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/cspell.json |
| `npm/plyr/3.8.5/dist/plyr.css` | web | css | 32,612 | `b5b0b0d4a4042361e89378924d82120994b4f9e3193508e6c0f6d15754f80259` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/dist/plyr.css |
| `npm/plyr/3.8.5/dist/plyr.min.js.map` | web | sourcemap | 399,666 | `7252e3da37285d5b26357383a19d0924be1728b317722e04eeaec9df9614a1fc` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/dist/plyr.min.js.map |
| `npm/plyr/3.8.5/dist/plyr.min.mjs` | web | js | 113,792 | `29142fb0ebc4f0521e6dd30612374bae57322f1dff4b0703394217f7ddfe746b` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/dist/plyr.min.mjs |
| `npm/plyr/3.8.5/dist/plyr.polyfilled.js` | web | js | 213,858 | `5a43d095b93b2ba8b8915c71ee83ff4759f7f02f22b4c06c8a818d9ae31202b7` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/dist/plyr.polyfilled.js |
| `npm/plyr/3.8.5/dist/plyr.svg` | web | svg | 5,679 | `83469ecb0b22dfd7729d38cc2979d4be1f81deefe5aa4dae5a326a34b9ca7020` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/dist/plyr.svg |
| `npm/plyr/3.8.5/src/sprite/plyr-captions-on.svg` | web | svg | 924 | `9745b86390b28bb914de82679d6b5644d440416763dd7d3555d1121ab385bc86` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/src/sprite/plyr-captions-on.svg |
| `npm/plyr/3.8.5/src/sprite/plyr-muted.svg` | web | svg | 609 | `d4081f0bd7b055e65bce88a584d53d8091e3e80c28366fb245cdb82271fc8917` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/src/sprite/plyr-muted.svg |
| `npm/plyr/3.8.5/src/sprite/plyr-settings.svg` | web | svg | 1,242 | `ca51fcbda648d9f6e013e641eac3f2631312086270534dc297d2e68fdb2a747d` | MIT | 3.8.5 | https://registry.npmjs.org/plyr/-/plyr-3.8.5.tgz#package/src/sprite/plyr-settings.svg |

### npm-posthog-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/posthog-js/1.458.9/dist/integrity.json` | web | json | 4,826 | `10641958df5bf9bc22f002c50b2cc878d4b2c0e901945f25e8d96bffbf6e4b5f` | (Apache-2.0 AND MIT) | 1.458.9 | https://registry.npmjs.org/posthog-js/-/posthog-js-1.458.9.tgz#package/dist/integrity.json |
| `npm/posthog-js/1.458.9/lib/src/extensions/replay/external/flushed-size-tracker.js` | web | js | 1,426 | `d1502e926821e31151f1c5697354e7ebb51ca3ca1f4780e54545aeef9bc9386f` | (Apache-2.0 AND MIT) | 1.458.9 | https://registry.npmjs.org/posthog-js/-/posthog-js-1.458.9.tgz#package/lib/src/extensions/replay/external/flushed-size-tracker.js |
| `npm/posthog-js/1.458.9/lib/src/extensions/replay/external/lazy-loaded-session-recorder.js` | web | js | 194,040 | `2bce9c9aeab0c1d741c5fab33b06ece2c5b79e294e9ebf1fc5f38f23ba4ba69a` | (Apache-2.0 AND MIT) | 1.458.9 | https://registry.npmjs.org/posthog-js/-/posthog-js-1.458.9.tgz#package/lib/src/extensions/replay/external/lazy-loaded-session-recorder.js |
| `npm/posthog-js/1.458.9/lib/src/rate-limiter.js.map` | web | sourcemap | 4,894 | `d68dd256ba6d1fc3d9e3462c263514f1085dfd6ce43f9d24ff42d496f99f7517` | (Apache-2.0 AND MIT) | 1.458.9 | https://registry.npmjs.org/posthog-js/-/posthog-js-1.458.9.tgz#package/lib/src/rate-limiter.js.map |
| `npm/posthog-js/1.458.9/test-fixtures/json-ld-sanitization-v1.json` | web | json | 26,646 | `cb73e9b51106a0a4cfebbe044def19f4e96227daea209054dc3333092334d83b` | (Apache-2.0 AND MIT) | 1.458.9 | https://registry.npmjs.org/posthog-js/-/posthog-js-1.458.9.tgz#package/test-fixtures/json-ld-sanitization-v1.json |

### npm-pouchdb

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pouchdb/9.0.0/dist/pouchdb.indexeddb.js` | web | js | 154,831 | `41d5fad6ba0d96922d8794aec0869cd59323b0772a2b1f9009f772afec7b80b9` | Apache-2.0 | 9.0.0 | https://registry.npmjs.org/pouchdb/-/pouchdb-9.0.0.tgz#package/dist/pouchdb.indexeddb.js |
| `npm/pouchdb/9.0.0/dist/pouchdb.min.js` | web | js | 138,618 | `17ed174bf4d3230e7bd0fd13a0eb92163f68ac0fa38a71946662bd45b58d8fcb` | Apache-2.0 | 9.0.0 | https://registry.npmjs.org/pouchdb/-/pouchdb-9.0.0.tgz#package/dist/pouchdb.min.js |
| `npm/pouchdb/9.0.0/dist/pouchdb.min.js.map` | web | sourcemap | 213,468 | `38c654d49d41e8ad6feb3ab1c4877e9594400edbe80029298bf28bf3c8875270` | Apache-2.0 | 9.0.0 | https://registry.npmjs.org/pouchdb/-/pouchdb-9.0.0.tgz#package/dist/pouchdb.min.js.map |

### npm-preact

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/preact/11.3.0/debug/dist/debug.mjs.map` | web | sourcemap | 44,173 | `ed124a8e630c5097b37b5fda1a0030ba710c2f9c0caff5940829405481f21cd0` | MIT | 11.3.0 | https://registry.npmjs.org/preact/-/preact-11.3.0.tgz#package/debug/dist/debug.mjs.map |
| `npm/preact/11.3.0/debug/src/index.d.ts` | web | source | 919 | `e62c7fab2aea5247a9ae905aa07df7faf40e4230018af9e5854c108fdc884257` | MIT | 11.3.0 | https://registry.npmjs.org/preact/-/preact-11.3.0.tgz#package/debug/src/index.d.ts |
| `npm/preact/11.3.0/dist/preact.mjs` | web | js | 12,064 | `948b322c19f2fe6f0e9a8ba7f893fe5336666f2c731809f108dcefe4f8b84911` | MIT | 11.3.0 | https://registry.npmjs.org/preact/-/preact-11.3.0.tgz#package/dist/preact.mjs |
| `npm/preact/11.3.0/jsx-runtime/dist/jsxRuntime.mjs` | web | js | 1,626 | `4761ad0e33728d1488ad98a194fe8c6a93cf940fec80e49995c82dc013d081cd` | MIT | 11.3.0 | https://registry.npmjs.org/preact/-/preact-11.3.0.tgz#package/jsx-runtime/dist/jsxRuntime.mjs |
| `npm/preact/11.3.0/test-utils/dist/testUtils.mjs` | web | js | 960 | `5a7ddb8f814f34c65a5902b733b1452e55cd7e06dc258b100b4e84e238ba0fe0` | MIT | 11.3.0 | https://registry.npmjs.org/preact/-/preact-11.3.0.tgz#package/test-utils/dist/testUtils.mjs |

### npm-prettier

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/prettier/3.10.2/plugins/acorn.js` | web | js | 158,224 | `7a12253e1ea06118ec4ee58f618eae9715c569923a020da9633144aca46aa586` | MIT | 3.10.2 | https://registry.npmjs.org/prettier/-/prettier-3.10.2.tgz#package/plugins/acorn.js |
| `npm/prettier/3.10.2/plugins/yaml.mjs` | web | js | 143,300 | `9284a02083dd0a9cb0360da4baccff904845d6a595dad9f1c9cc20364395feac` | MIT | 3.10.2 | https://registry.npmjs.org/prettier/-/prettier-3.10.2.tgz#package/plugins/yaml.mjs |

### npm-prismjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/prismjs/1.30.0/components.json` | web | json | 33,941 | `fdbfb02831a85a2f233cb8b2254fe8dd283fa780533820ed8ccc888c09982554` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/components.json |
| `npm/prismjs/1.30.0/components/prism-haml.min.js` | web | js | 2,229 | `55de80ecf1f06f5c2c00f2713ddbd5726f63a0f9035cbcacac485307267b4dc7` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/components/prism-haml.min.js |
| `npm/prismjs/1.30.0/components/prism-javascript.min.js` | web | js | 4,611 | `0345ea83e12b7b974e953c79a64dea35a40308309449db70b82020fb688ac321` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/components/prism-javascript.min.js |
| `npm/prismjs/1.30.0/components/prism-log.min.js` | web | js | 2,503 | `2962d13dc50aa6d34bcbc0c444fb157711de0fb172503c7bbbbbb71c2ceb68ad` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/components/prism-log.min.js |
| `npm/prismjs/1.30.0/themes/prism-funky.css` | web | css | 2,495 | `02081bdf34dcac52c3786149c03d30d598567c66fbe3b9aab69937eb8688c2ac` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/themes/prism-funky.css |
| `npm/prismjs/1.30.0/themes/prism-okaidia.min.css` | web | css | 1,380 | `cf31d510ed313a8566d08e9b4fdbf94a0a51b35718372bc4bc75d6ff5c8282a5` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/themes/prism-okaidia.min.css |
| `npm/prismjs/1.30.0/themes/prism-twilight.css` | web | css | 3,620 | `bc5dc2713d5953fa6dd6ac3c30851a3efb1edd61aeed96ab6491c266a3a741cf` | MIT | 1.30.0 | https://registry.npmjs.org/prismjs/-/prismjs-1.30.0.tgz#package/themes/prism-twilight.css |

### npm-pug

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pug/3.0.4/lib/index.js` | web | js | 12,912 | `64c658975d3c51363f2692e4770c0f801066b429183afa6159873c1703a1ae66` | MIT | 3.0.4 | https://registry.npmjs.org/pug/-/pug-3.0.4.tgz#package/lib/index.js |

### npm-pusher-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pusher-js/8.6.0/dist/web/pusher-with-encryption.js` | web | js | 206,978 | `fa265fff1f70e1686bd51f5909698dee51a60580533ca937c98a222c5f79db72` | MIT | 8.6.0 | https://registry.npmjs.org/pusher-js/-/pusher-js-8.6.0.tgz#package/dist/web/pusher-with-encryption.js |
| `npm/pusher-js/8.6.0/dist/worker/pusher-with-encryption.worker.js` | web | js | 193,837 | `33a8b569f991b26d5b782be1381e37457c342410bf8e03b803aa4d0492bb2925` | MIT | 8.6.0 | https://registry.npmjs.org/pusher-js/-/pusher-js-8.6.0.tgz#package/dist/worker/pusher-with-encryption.worker.js |
| `npm/pusher-js/8.6.0/dist/worker/pusher.worker.min.js.map` | web | sourcemap | 248,614 | `94607b6a00461312f0d2000361f21143a0792733b91dfee48eac036abbb0c571` | MIT | 8.6.0 | https://registry.npmjs.org/pusher-js/-/pusher-js-8.6.0.tgz#package/dist/worker/pusher.worker.min.js.map |

### npm-pyodide

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/pyodide/314.0.8/console-v2.html` | web | html | 17,073 | `77a31e268337325d77bdf98932c3a5ffafce297a88790c8f1cfd98a47449e6a7` | MPL-2.0 | 314.0.8 | https://registry.npmjs.org/pyodide/-/pyodide-314.0.8.tgz#package/console-v2.html |
| `npm/pyodide/314.0.8/console.html` | web | html | 10,037 | `e7be5fc9db7c510c9287c5e25c4d63141ed8ad6707404136aec299699e42a6bd` | MPL-2.0 | 314.0.8 | https://registry.npmjs.org/pyodide/-/pyodide-314.0.8.tgz#package/console.html |
| `npm/pyodide/314.0.8/pyodide-lock.json` | web | json | 119,077 | `5dc2fc119108bc148c7457dc86e7675b5c87e1cafd420b9c34c1eaef7b36c010` | MPL-2.0 | 314.0.8 | https://registry.npmjs.org/pyodide/-/pyodide-314.0.8.tgz#package/pyodide-lock.json |
| `npm/pyodide/314.0.8/pyodide.asm.mjs` | web | js | 1,250,259 | `22514b8be6980e28a02c8b1d6387ce8dfe666fc4edf8d547cff5dce29ff4d972` | MPL-2.0 | 314.0.8 | https://registry.npmjs.org/pyodide/-/pyodide-314.0.8.tgz#package/pyodide.asm.mjs |
| `npm/pyodide/314.0.8/pyodide.js` | web | js | 18,726 | `d4e1e0f06c29162eadf0c3f323c746884242b257d1faa94760442a4ac929e9a1` | MPL-2.0 | 314.0.8 | https://registry.npmjs.org/pyodide/-/pyodide-314.0.8.tgz#package/pyodide.js |

### npm-quasar

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/quasar/2.36.0/dist/api/Notify.json` | web | json | 15,073 | `b1ca1ea09623e73c029b29d6ae7258eb3631be252d75324ec304bc0475835e16` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/api/Notify.json |
| `npm/quasar/2.36.0/dist/api/QIcon.json` | web | json | 1,406 | `9caa36cfca19470444e701f8a67de25183af28797d37d741a2cbcbf6b387ca6e` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/api/QIcon.json |
| `npm/quasar/2.36.0/dist/api/QPullToRefresh.json` | web | json | 2,264 | `32ed152729fc54d1c838e9c8291d295f63deff3d9a07a4d959b0374eaac28c48` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/api/QPullToRefresh.json |
| `npm/quasar/2.36.0/dist/api/QScrollObserver.json` | web | json | 2,402 | `62a29404df8ac3661df193c7e37f6f82aa3cb53c8f0ae41f22b74bf16d9225eb` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/api/QScrollObserver.json |
| `npm/quasar/2.36.0/dist/lang/gn.umd.prod.js` | web | js | 3,314 | `7654f47b82a530797426dc3b74b3bd944ae11f4457fcee28423376124d54c29f` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/lang/gn.umd.prod.js |
| `npm/quasar/2.36.0/dist/lang/ko-KR.umd.prod.js` | web | js | 3,195 | `c7fca78db2ce78c7b88bb3263c965e80f32f11d79450acb32f1d3137494db2e6` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/lang/ko-KR.umd.prod.js |
| `npm/quasar/2.36.0/dist/quasar.addon.prod.css` | web | css | 66,549 | `5f9cdfc54ae6fd8e6ee167f0b42b6f3bc9101c722f46343671215bd85774ea2c` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/quasar.addon.prod.css |
| `npm/quasar/2.36.0/dist/quasar.addon.rtl.css` | web | css | 146,862 | `ae169b6a4d92f94ec4661c70a8cb5b9c852a2850ecdd5a7271beff9c9245b375` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/quasar.addon.rtl.css |
| `npm/quasar/2.36.0/dist/quasar.rtl.css` | web | css | 317,313 | `b0dbde20f4447c5bc59138a394b7aa19e094867ea5ff64488ea5e848b1140152` | MIT | 2.36.0 | https://registry.npmjs.org/quasar/-/quasar-2.36.0.tgz#package/dist/quasar.rtl.css |

### npm-quickjs-emscripten

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/quickjs-emscripten/0.32.0/dist/index.js` | web | js | 3,314 | `20df8520dfd41a66644aff7c6011ef531b8a600624422a07bb8e837e72b47b6b` | MIT | 0.32.0 | https://registry.npmjs.org/quickjs-emscripten/-/quickjs-emscripten-0.32.0.tgz#package/dist/index.js |
| `npm/quickjs-emscripten/0.32.0/dist/variants.js` | web | js | 2,372 | `89ee7fed9230bf707f7a4dbe68e8d8e86ec10ad7051462b790b41a392521b865` | MIT | 0.32.0 | https://registry.npmjs.org/quickjs-emscripten/-/quickjs-emscripten-0.32.0.tgz#package/dist/variants.js |

### npm-quill

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/quill/2.0.3/assets/icons/list-ordered.svg` | web | svg | 764 | `14a184228fe93fb48210d5ea28cfaf76b8eeb5413b03383e36bd91c6e9b4549c` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/assets/icons/list-ordered.svg |
| `npm/quill/2.0.3/assets/icons/strike.svg` | web | svg | 543 | `71b73a71a8571b607af8ea9934462e2dd4b3ad4b0da66f2dea90758b5c6f804d` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/assets/icons/strike.svg |
| `npm/quill/2.0.3/assets/icons/superscript.svg` | web | svg | 567 | `e537ea2e4866b1289551949d53bd48c78fdbbaa72b66b9ff7025db8b9de740f8` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/assets/icons/superscript.svg |
| `npm/quill/2.0.3/assets/icons/table-border-top.svg` | web | svg | 2,137 | `7c6b8eab1549a414636c7662a320d345f09b94f802594b1d42ed92fff2fdb925` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/assets/icons/table-border-top.svg |
| `npm/quill/2.0.3/dist/quill.bubble.css` | web | css | 25,216 | `aecf8dff9eaa4ea0cd68041366fbbe2ab98c7e84f5ee43906bb3073bfb03646b` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/dist/quill.bubble.css |
| `npm/quill/2.0.3/dist/quill.core.css` | web | css | 10,229 | `1ad491e90881eaae64cdbbc87e82613c98350907e89c00e77faa4316d92098e5` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/dist/quill.core.css |
| `npm/quill/2.0.3/dist/quill.core.js` | web | js | 156,411 | `6a2e72f1fcdfb6a0996ae275fee8580e912ade8a6df92bd788dae8d2f6fbbbc6` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/dist/quill.core.js |
| `npm/quill/2.0.3/dist/quill.js` | web | js | 209,274 | `f6157c72ac9b3f51cdead426335688a027b12405d9d6a4daadd38a676b2d7ff2` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/dist/quill.js |
| `npm/quill/2.0.3/dist/quill.js.map` | web | sourcemap | 879,120 | `a508052334c1c1171d529da80b19948f0521c5cc1db341833908a25a10a2722f` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/dist/quill.js.map |
| `npm/quill/2.0.3/dist/quill.snow.css` | web | css | 24,606 | `1c7948cd13aa92fac6390319bc1e5e461823da171519d3a768db56164f871636` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/dist/quill.snow.css |
| `npm/quill/2.0.3/modules/table.d.ts` | web | source | 764 | `00927296df8278aaef207982d8137d63b032421a424789a1b1209c929946c01f` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/modules/table.d.ts |
| `npm/quill/2.0.3/themes/bubble.js` | web | js | 4,090 | `182f5746361110c6ba73ed75cca44493577942813b79f8736c2265f983e12f30` | BSD-3-Clause | 2.0.3 | https://registry.npmjs.org/quill/-/quill-2.0.3.tgz#package/themes/bubble.js |

### npm-ramda

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/ramda/0.32.0/es/fromPairs.js` | web | js | 705 | `bc2fb19a260ac1c5c0603d5582c0605acfb69365884b7759fcac88d8dac8a7d8` | MIT | 0.32.0 | https://registry.npmjs.org/ramda/-/ramda-0.32.0.tgz#package/es/fromPairs.js |
| `npm/ramda/0.32.0/es/internal/_concat.js` | web | js | 693 | `46025aeab6f4beddb9aee0680f64d5db70db79ad3be5c556f97dc1ac94a23114` | MIT | 0.32.0 | https://registry.npmjs.org/ramda/-/ramda-0.32.0.tgz#package/es/internal/_concat.js |

### npm-raphael

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/raphael/2.3.0/dev/banner.txt` | web | text | 1,755 | `d59af90ad5e4fcc32e3b7303caca7a5708820c4bbafecc136065a6e8545aef3d` | MIT | 2.3.0 | https://registry.npmjs.org/raphael/-/raphael-2.3.0.tgz#package/dev/banner.txt |
| `npm/raphael/2.3.0/dev/raphael.vml.js` | web | js | 37,317 | `2f1e997e9470f85f446e30589031e7e1fdf10165a02b9f526a548ae20b2ece60` | MIT | 2.3.0 | https://registry.npmjs.org/raphael/-/raphael-2.3.0.tgz#package/dev/raphael.vml.js |
| `npm/raphael/2.3.0/dev/raphaelTest.html` | web | html | 1,355 | `5ea4d5117afe5d3a3a47b387783e82db6d22e02f6140000dc3741985c32b30dc` | MIT | 2.3.0 | https://registry.npmjs.org/raphael/-/raphael-2.3.0.tgz#package/dev/raphaelTest.html |
| `npm/raphael/2.3.0/raphael.js` | web | js | 310,628 | `954565f043033763d4d13da63cc37d8f3cb19323b01627366351c97d3e65abc2` | MIT | 2.3.0 | https://registry.npmjs.org/raphael/-/raphael-2.3.0.tgz#package/raphael.js |

### npm-react

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/react/19.3.1/cjs/react-jsx-runtime.development.js` | web | js | 13,032 | `706e324b21fcd94fb728da71b374694d0727d0baee4126011cea583f54e09106` | MIT | 19.3.1 | https://registry.npmjs.org/react/-/react-19.3.1.tgz#package/cjs/react-jsx-runtime.development.js |
| `npm/react/19.3.1/cjs/react-jsx-runtime.react-server.development.js` | web | js | 14,005 | `cde93bd719461c3a4c4bd5f68ed5a854525a79930f70071c893c6455deff54a7` | MIT | 19.3.1 | https://registry.npmjs.org/react/-/react-19.3.1.tgz#package/cjs/react-jsx-runtime.react-server.development.js |
| `npm/react/19.3.1/cjs/react-jsx-runtime.react-server.production.js` | web | js | 1,312 | `44bdd0dbbf51d5d49ac46ece12e919151c7f27b7f5b174790c4ca6aef0b6a1eb` | MIT | 19.3.1 | https://registry.npmjs.org/react/-/react-19.3.1.tgz#package/cjs/react-jsx-runtime.react-server.production.js |

### npm-react-dom

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/react-dom/19.3.1/cjs/react-dom-server-legacy.browser.production.js` | web | js | 258,822 | `a470866a7a27a7f4fa69ef04e9bfdea0514fc9defdcc48bda43516b9ae2dfadd` | MIT | 19.3.1 | https://registry.npmjs.org/react-dom/-/react-dom-19.3.1.tgz#package/cjs/react-dom-server-legacy.browser.production.js |
| `npm/react-dom/19.3.1/cjs/react-dom.react-server.development.js` | web | js | 14,614 | `fc134d9b2fcad99d247fd5e584ab20a43e2d43eebf8548b5c0a17bf5b2cf2a52` | MIT | 19.3.1 | https://registry.npmjs.org/react-dom/-/react-dom-19.3.1.tgz#package/cjs/react-dom.react-server.development.js |
| `npm/react-dom/19.3.1/cjs/react-dom.react-server.production.js` | web | js | 5,227 | `1ac216fb7bc5f859f899da95e258f27531206f5d310d0b74ee872e37e6da00a3` | MIT | 19.3.1 | https://registry.npmjs.org/react-dom/-/react-dom-19.3.1.tgz#package/cjs/react-dom.react-server.production.js |

### npm-react-router

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/react-router/8.5.4/dist/development/lib/rsc/server.ssr.js` | web | js | 15,647 | `90e05181a4cb1f4fe09ae6b01327712b7483cac24c075317ed9d0e18f7cf1895` | MIT | 8.5.4 | https://registry.npmjs.org/react-router/-/react-router-8.5.4.tgz#package/dist/development/lib/rsc/server.ssr.js |
| `npm/react-router/8.5.4/dist/development/lib/server-runtime/sessions/memoryStorage.d.ts` | web | source | 1,023 | `3577ed7b31230b61853621687544cebd56197e3eebfda051f969cf1b2d8314d2` | MIT | 8.5.4 | https://registry.npmjs.org/react-router/-/react-router-8.5.4.tgz#package/dist/development/lib/server-runtime/sessions/memoryStorage.d.ts |
| `npm/react-router/8.5.4/dist/development/vendor/turbo-stream-v2/flatten.js` | web | js | 5,983 | `aa6e322cb3d896644377c9904b8fe10e6c92a3bcadbbc55a4149d6c7b30bfab1` | MIT | 8.5.4 | https://registry.npmjs.org/react-router/-/react-router-8.5.4.tgz#package/dist/development/vendor/turbo-stream-v2/flatten.js |
| `npm/react-router/8.5.4/dist/production/lib/server-runtime/sessions.js` | web | js | 4,013 | `3ebb29b583acb91485d7d567c790744c121cd6a1b77c4ceb2c6dbf32ae7bde6e` | MIT | 8.5.4 | https://registry.npmjs.org/react-router/-/react-router-8.5.4.tgz#package/dist/production/lib/server-runtime/sessions.js |

### npm-react-router-dom

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/react-router-dom/7.18.7/dist/index.js` | web | js | 1,656 | `7014a97c22ddd79a12158f722af2f6c7b4c2047cc4d1751df1c008a404affcc8` | MIT | 7.18.7 | https://registry.npmjs.org/react-router-dom/-/react-router-dom-7.18.7.tgz#package/dist/index.js |

### npm-recoil

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/recoil/0.7.7/es/index.js` | web | js | 275,377 | `803761c59bc7c5eca7356fe16db8cd8dd6cad4189b1060a79137274b4ac2b8d5` | MIT | 0.7.7 | https://registry.npmjs.org/recoil/-/recoil-0.7.7.tgz#package/es/index.js |
| `npm/recoil/0.7.7/es/index.mjs` | web | js | 140,700 | `2f7b81bac7f2ca89733b531606b44b987abd80d6c0cdb52a9b1b412d7fbdf0f1` | MIT | 0.7.7 | https://registry.npmjs.org/recoil/-/recoil-0.7.7.tgz#package/es/index.mjs |

### npm-redux

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/redux/5.0.1/dist/cjs/redux.cjs` | web | js | 18,093 | `8ae851d683f75019909b043af90d55312ef8eaa870902779a2512193fb2717b2` | MIT | 5.0.1 | https://registry.npmjs.org/redux/-/redux-5.0.1.tgz#package/dist/cjs/redux.cjs |
| `npm/redux/5.0.1/dist/cjs/redux.cjs.map` | web | sourcemap | 49,307 | `7344181ab9bb5c1e998962ba2699cb53fb8a5c31ea3bdcaf9c1f83a47c269ccf` | MIT | 5.0.1 | https://registry.npmjs.org/redux/-/redux-5.0.1.tgz#package/dist/cjs/redux.cjs.map |
| `npm/redux/5.0.1/dist/redux.browser.mjs` | web | js | 3,366 | `74d4f330fcf7a7fecb7a83cc4b4b65d685cf99f189bd4eecf50e07ee5897e58c` | MIT | 5.0.1 | https://registry.npmjs.org/redux/-/redux-5.0.1.tgz#package/dist/redux.browser.mjs |
| `npm/redux/5.0.1/dist/redux.mjs` | web | js | 16,765 | `b26e875f0fd94e379996f23ccd99fc500268c739dd9c462aa794234001e30a91` | MIT | 5.0.1 | https://registry.npmjs.org/redux/-/redux-5.0.1.tgz#package/dist/redux.mjs |

### npm-regenerator-runtime

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/regenerator-runtime/0.14.1/runtime.js` | web | js | 25,307 | `7beda998b3fd277f3548e12b277bafc3037d243421f007032d38dffee412224c` | MIT | 0.14.1 | https://registry.npmjs.org/regenerator-runtime/-/regenerator-runtime-0.14.1.tgz#package/runtime.js |

### npm-remixicon

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/remixicon/4.9.1/fonts/remixicon.css` | web | css | 157,554 | `50be2f9339fa2de9ad9a0832100219a909fd5401c6c07612c02c937827f9319c` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/fonts/remixicon.css |
| `npm/remixicon/4.9.1/fonts/remixicon.glyph.json` | web | json | 4,607,158 | `d898aecc9cfb44916f318cf5dea292c459b62c1e6fdadbae823b986e6a2e0cd6` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/fonts/remixicon.glyph.json |
| `npm/remixicon/4.9.1/fonts/remixicon.ttf` | web | font | 613,136 | `cdff268662c834fbe023a8d34f77e2842c50025b093bc827c9b71adefc81b256` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/fonts/remixicon.ttf |
| `npm/remixicon/4.9.1/icons/Business/creative-commons-zero-line.svg` | web | svg | 1,080 | `e19386a7dae9fab175b05035c8389d2d2a28bd32ca630b5fdc15809acb0f0947` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/Business/creative-commons-zero-line.svg |
| `npm/remixicon/4.9.1/icons/Design/pantone-fill.svg` | web | svg | 757 | `1ff6c1227a65d772b049f52ba313838320ca9f08eaa9b458ee8a2bd0863bb06f` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/Design/pantone-fill.svg |
| `npm/remixicon/4.9.1/icons/Finance/coupon-5-line.svg` | web | svg | 896 | `a21332e61a017b55c4068d68ba120d281c9a60421ac57d4054881b48941ac484` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/Finance/coupon-5-line.svg |
| `npm/remixicon/4.9.1/icons/Logos/vk-fill.svg` | web | svg | 828 | `28400b71a1840c10fb960ed5c97361ea23283044080c6c473f793e48ab7b0f97` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/Logos/vk-fill.svg |
| `npm/remixicon/4.9.1/icons/Map/rocket-2-line.svg` | web | svg | 758 | `7d0d3c3d63498d9c8996f187c763bfe0e2a71b1f6590145f645be789b569907b` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/Map/rocket-2-line.svg |
| `npm/remixicon/4.9.1/icons/Media/rewind-start-mini-line.svg` | web | svg | 1,005 | `2b6603b29f91f65e4f9c762079071882b642beb0787ba6333c167430aca9943e` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/Media/rewind-start-mini-line.svg |
| `npm/remixicon/4.9.1/icons/System/eye-line.svg` | web | svg | 763 | `0101daab7743cbeecf16406e5c449c26eff56be4d5b94d5dcd4d1a36d49e77f0` | Apache-2.0 | 4.9.1 | https://registry.npmjs.org/remixicon/-/remixicon-4.9.1.tgz#package/icons/System/eye-line.svg |

### npm-roughjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/roughjs/4.6.6/bin/fillers/dot-filler.js` | web | js | 1,469 | `f2fcacd553a9ec5e8e7ca13ffa071bb69bc58562b4eafbf822a5bddc49a9dfa9` | MIT | 4.6.6 | https://registry.npmjs.org/roughjs/-/roughjs-4.6.6.tgz#package/bin/fillers/dot-filler.js |
| `npm/roughjs/4.6.6/bin/fillers/scan-line-hachure.js` | web | js | 554 | `fb81b8eeccea1f677148887cfa7ddf47c720d783b8433d2eb4a1fe7d5cac37bc` | MIT | 4.6.6 | https://registry.npmjs.org/roughjs/-/roughjs-4.6.6.tgz#package/bin/fillers/scan-line-hachure.js |

### npm-rxjs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/rxjs/7.8.2/dist/cjs/internal/operators/bufferWhen.js` | web | js | 1,347 | `c5f54c5a9b57d5096d56d15c5b3e48aa56ffb3ee49268b21548e7409234b46e8` | Apache-2.0 | 7.8.2 | https://registry.npmjs.org/rxjs/-/rxjs-7.8.2.tgz#package/dist/cjs/internal/operators/bufferWhen.js |
| `npm/rxjs/7.8.2/dist/cjs/internal/scheduled/scheduleArray.js` | web | js | 695 | `ee0da2cea7d367f0482fd710257051cab4c502883aa50ca852bc3125bdd8c613` | Apache-2.0 | 7.8.2 | https://registry.npmjs.org/rxjs/-/rxjs-7.8.2.tgz#package/dist/cjs/internal/scheduled/scheduleArray.js |
| `npm/rxjs/7.8.2/dist/cjs/internal/testing/HotObservable.js.map` | web | sourcemap | 1,299 | `6195b26e73f39c56a223f747316bfc7bcfb5f51be1968f96f9ea53da8c5afb6b` | Apache-2.0 | 7.8.2 | https://registry.npmjs.org/rxjs/-/rxjs-7.8.2.tgz#package/dist/cjs/internal/testing/HotObservable.js.map |
| `npm/rxjs/7.8.2/dist/esm5/internal/testing/HotObservable.js` | web | js | 1,741 | `ff2ab0d6925eb744e4d4fdbb73444216a666f626eae3016b19736ec2eab81ea5` | Apache-2.0 | 7.8.2 | https://registry.npmjs.org/rxjs/-/rxjs-7.8.2.tgz#package/dist/esm5/internal/testing/HotObservable.js |
| `npm/rxjs/7.8.2/dist/types/internal/Notification.d.ts` | web | source | 8,878 | `40c96d03a1fdc7223379b68fc28a885475269f61606258e311176cad8e398cf4` | Apache-2.0 | 7.8.2 | https://registry.npmjs.org/rxjs/-/rxjs-7.8.2.tgz#package/dist/types/internal/Notification.d.ts |

### npm-sanitize.css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/sanitize.css/13.0.0/reduce-motion.css` | web | css | 708 | `f2dd91b44c7d39525e66f3f20f801d08ff24b1f9c4b16f5497aecd4bc718ce92` | CC0-1.0 | 13.0.0 | https://registry.npmjs.org/sanitize.css/-/sanitize.css-13.0.0.tgz#package/reduce-motion.css |
| `npm/sanitize.css/13.0.0/sanitize.css` | web | css | 7,381 | `f930cd99480777b331041876c6fa9110403c60adab0516c478373b4a39b7c34e` | CC0-1.0 | 13.0.0 | https://registry.npmjs.org/sanitize.css/-/sanitize.css-13.0.0.tgz#package/sanitize.css |
| `npm/sanitize.css/13.0.0/typography.css` | web | css | 1,153 | `3db9c04a808cad4a0efc143a1636453450bd5a1fb6e605acdb86b3807e9ac3ea` | CC0-1.0 | 13.0.0 | https://registry.npmjs.org/sanitize.css/-/sanitize.css-13.0.0.tgz#package/typography.css |

### npm-scrollreveal

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/scrollreveal/4.0.9/dist/scrollreveal.js` | web | js | 44,641 | `9950165233dd7f4d3d8cbc26f01991de31105bd4c7bc52dfaed9e5e4d24e3e0d` | GPL-3.0 | 4.0.9 | https://registry.npmjs.org/scrollreveal/-/scrollreveal-4.0.9.tgz#package/dist/scrollreveal.js |
| `npm/scrollreveal/4.0.9/dist/scrollreveal.min.js` | web | js | 16,613 | `60775a98b5cb201122711b1cbb88207b781dcc94961afbd682060c8826300a0d` | GPL-3.0 | 4.0.9 | https://registry.npmjs.org/scrollreveal/-/scrollreveal-4.0.9.tgz#package/dist/scrollreveal.min.js |

### npm-select2

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/select2/4.2.0/dist/css/select2.css` | web | css | 18,506 | `6bd9ed4bbb5c9e0bf548b393af9a58ff77d721c54b5858723145346480d87ef3` | MIT | 4.2.0 | https://registry.npmjs.org/select2/-/select2-4.2.0.tgz#package/dist/css/select2.css |
| `npm/select2/4.2.0/dist/css/select2.min.css` | web | css | 16,478 | `bc90534ad9dccf334329047777c8dcb681a67102f0f1300b72eae1af62acc3f9` | MIT | 4.2.0 | https://registry.npmjs.org/select2/-/select2-4.2.0.tgz#package/dist/css/select2.min.css |
| `npm/select2/4.2.0/dist/js/i18n/fr.js` | web | js | 1,014 | `f70852bb237c3b2faa4da547a6e32497c7a19831108df1538ca6a1eecd6c2ab7` | MIT | 4.2.0 | https://registry.npmjs.org/select2/-/select2-4.2.0.tgz#package/dist/js/i18n/fr.js |
| `npm/select2/4.2.0/dist/js/i18n/mk.js` | web | js | 1,037 | `fa3048f5cd811eb07ab5899a403cccee534a7dd432c6e58b22429ccc36b32633` | MIT | 4.2.0 | https://registry.npmjs.org/select2/-/select2-4.2.0.tgz#package/dist/js/i18n/mk.js |

### npm-selectize

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/selectize/0.12.6/dist/css/selectize.bootstrap2.css` | web | css | 15,702 | `61733be545b8f3076247fc23e32361b38f67b3718852c49802ca4746785f100e` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/dist/css/selectize.bootstrap2.css |
| `npm/selectize/0.12.6/dist/css/selectize.bootstrap3.css` | web | css | 10,947 | `f71739141151dd39e7231fc6f5211b74c9b4056c863510c7d572137c04eeb7c4` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/dist/css/selectize.bootstrap3.css |
| `npm/selectize/0.12.6/dist/css/selectize.legacy.css` | web | css | 11,296 | `34b8f6f212e681b4029d92f4430902124fe3874bf38876bf3023513fde3a7d8a` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/dist/css/selectize.legacy.css |
| `npm/selectize/0.12.6/dist/js/selectize.js` | web | js | 89,452 | `3e412849ec3ed9da70537e34e8653b5099c2cc689ffaab2e19a6a5fe6161dc47` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/dist/js/selectize.js |
| `npm/selectize/0.12.6/dist/js/standalone/selectize.js` | web | js | 106,428 | `e35d85c53ed21d7937f4061835ef3ee9819002166194a86d843c36677aa9fc1d` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/dist/js/standalone/selectize.js |
| `npm/selectize/0.12.6/examples/basic.html` | web | html | 21,803 | `0c8ee0ee1b91b1b6532bfd5a19b908861580dc4613ba890154c6ea05a2fc661f` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/examples/basic.html |
| `npm/selectize/0.12.6/examples/contacts.html` | web | html | 5,968 | `2001b2a37866248d4b772ccd961eb2620d883d2fc7de26a86d9a7785666cfa5c` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/examples/contacts.html |
| `npm/selectize/0.12.6/examples/lock.html` | web | html | 2,558 | `38c6d0715f97c29b5eb6d423c5d6840f0c8a6a2e030ad47128baa3a46a729328` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/examples/lock.html |
| `npm/selectize/0.12.6/examples/required.html` | web | html | 1,725 | `38f2f65b4e3cd83d60880e1057de1cecce5265676e81d09974d47e8ae234b2a9` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/examples/required.html |
| `npm/selectize/0.12.6/selectize.jquery.json` | web | json | 943 | `ffe102f78cb6089ff93cc207cabf7a868684fb72816c815c26eaa34258468e6e` | Apache-2.0 | 0.12.6 | https://registry.npmjs.org/selectize/-/selectize-0.12.6.tgz#package/selectize.jquery.json |

### npm-semantic-ui-css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/semantic-ui-css/2.5.0/components/checkbox.js` | web | js | 26,081 | `b04b556d23885bf92f3f0094e54563c84f258d6cc78964984a42e13277f80f53` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/components/checkbox.js |
| `npm/semantic-ui-css/2.5.0/components/container.css` | web | css | 2,952 | `c3695bae39fc2db989e31d29c2633bc1bba3522eff0ad992167d19ae60220e30` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/components/container.css |
| `npm/semantic-ui-css/2.5.0/components/dimmer.min.css` | web | css | 3,029 | `c57f28937ce960c4079835de2be9ecbb9f18405092711a872e0b0554d03c8a8a` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/components/dimmer.min.css |
| `npm/semantic-ui-css/2.5.0/components/icon.min.css` | web | css | 66,495 | `198a39d195102fe94be14e568ab30649cca66db31ac597282933df7b9038c05d` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/components/icon.min.css |
| `npm/semantic-ui-css/2.5.0/components/popup.min.js` | web | js | 18,619 | `b87c7f53435b12ca40a7656430ac91870a67f234c34c51eec17394915d2ffa33` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/components/popup.min.js |
| `npm/semantic-ui-css/2.5.0/themes/default/assets/fonts/brand-icons.svg` | web | svg | 507,628 | `6519a15b08294be395ed914c40236ba604214cb1163b5311a9875f1df5eed86d` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/themes/default/assets/fonts/brand-icons.svg |
| `npm/semantic-ui-css/2.5.0/themes/default/assets/fonts/icons.svg` | web | svg | 390,837 | `282a64fb600cdac6ff790bd01f92dd671d10a98278cccf52fb22479a18ab6934` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/themes/default/assets/fonts/icons.svg |
| `npm/semantic-ui-css/2.5.0/themes/default/assets/fonts/icons.ttf` | web | font | 105,784 | `cb7f81f542f5c418a3bbb9ad3f9fbe784151d13b04cec50ecedec6013324a3da` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/themes/default/assets/fonts/icons.ttf |
| `npm/semantic-ui-css/2.5.0/themes/default/assets/fonts/outline-icons.svg` | web | svg | 107,201 | `ae8fd02a7bb87479fe46a541e2ea5af7e342393e8ef88d351cdaf10ce71ce601` | MIT | 2.5.0 | https://registry.npmjs.org/semantic-ui-css/-/semantic-ui-css-2.5.0.tgz#package/themes/default/assets/fonts/outline-icons.svg |

### npm-shaka-player

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/shaka-player/5.3.8/dist/controls.css` | web | css | 45,102 | `1e42aa8ffde412f1042c482fd27fe478d63076fd7892e913cba762b768e47b54` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/dist/controls.css |
| `npm/shaka-player/5.3.8/dist/controls.modern.css` | web | css | 37,565 | `0364d8d6fb82890ce3ffbc8608e54b72107c015f31f1ccb55d11467dfa41585b` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/dist/controls.modern.css |
| `npm/shaka-player/5.3.8/dist/shaka-player.ui.debug.map` | web | sourcemap | 3,998,746 | `94480678061990fa87b31cf2d674f2a876f2922a298ab17608ae66a0460f4055` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/dist/shaka-player.ui.debug.map |
| `npm/shaka-player/5.3.8/index.html` | web | html | 875 | `35e669cf6fffaf143e6a058dbb7fef4fa762d4ad690f1ecd6930de2a0c367c27` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/index.html |
| `npm/shaka-player/5.3.8/lib/device/hisense.js` | web | js | 2,360 | `3e0a544ffe7683db8ac90b6cf9ffaa6a593de6defe7c607b26fb112c0a536522` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/lib/device/hisense.js |
| `npm/shaka-player/5.3.8/lib/util/multi_map.js` | web | js | 2,115 | `2ca00e2c5c2e834dc613c761f1d7f7f9fc5174adff1895c2e84245806ae6d74e` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/lib/util/multi_map.js |
| `npm/shaka-player/5.3.8/support.html` | web | html | 2,811 | `e24f4d5fd3a31529627e3d3302f87600b10d8b2f6f50eb664dc6d1a0ceada354` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/support.html |
| `npm/shaka-player/5.3.8/ui/locales/da.json` | web | json | 4,201 | `b29d8f64461235ede4a2b362cf5fd4ec68d5dd06297c14b6e9a2cf1f8496b36a` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/ui/locales/da.json |
| `npm/shaka-player/5.3.8/ui/locales/dashboard.html` | web | html | 50,811 | `3239b58cedb355142257c134c0ed041aa743c33797e69812a8202ba713691d6a` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/ui/locales/dashboard.html |
| `npm/shaka-player/5.3.8/ui/locales/lt.json` | web | json | 4,300 | `748592f853a53f1346e2ea5578f58245f2477e85de3b4e05b60a233bcef715b8` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/ui/locales/lt.json |
| `npm/shaka-player/5.3.8/ui/locales/ru.json` | web | json | 5,900 | `491667856dd49684fcce79ed1bf12a8f1ee7f91fff79320a62ccf63482c2bea8` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/ui/locales/ru.json |
| `npm/shaka-player/5.3.8/ui/locales/tr.json` | web | json | 4,071 | `0a342968ade212ba298dbc75b302c67eff8a20295663d3bfe130ef319750dd04` | Apache-2.0 | 5.3.8 | https://registry.npmjs.org/shaka-player/-/shaka-player-5.3.8.tgz#package/ui/locales/tr.json |

### npm-shiki

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/shiki/4.6.1/dist/bundle-full.mjs` | web | js | 1,597 | `cb79b6d0c4ed2ecdccf89af3c2d62bef7c48c78fa63065202cf6cc4c1a7ca675` | MIT | 4.6.1 | https://registry.npmjs.org/shiki/-/shiki-4.6.1.tgz#package/dist/bundle-full.mjs |
| `npm/shiki/4.6.1/dist/langs-bundle-full-CSdmXkDy.mjs` | web | js | 26,133 | `5fa4437dcec0e0f5a534b0b9e3f0c0e882ee1d4330e2862b095b26467bde1897` | MIT | 4.6.1 | https://registry.npmjs.org/shiki/-/shiki-4.6.1.tgz#package/dist/langs-bundle-full-CSdmXkDy.mjs |
| `npm/shiki/4.6.1/dist/onig.wasm` | web | wasm | 466,610 | `fd885c2d12e5951e59d761ebd4a006e06254b1491fd6f530c92b69fb4d8d77d9` | MIT | 4.6.1 | https://registry.npmjs.org/shiki/-/shiki-4.6.1.tgz#package/dist/onig.wasm |

### npm-showdown

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/showdown/2.1.0/dist/showdown.js` | web | js | 159,755 | `bc97235c81dd34b4c2d6b1b14e71eb54ce57144c4e55e7b2694e473947a7ac0b` | MIT | 2.1.0 | https://registry.npmjs.org/showdown/-/showdown-2.1.0.tgz#package/dist/showdown.js |
| `npm/showdown/2.1.0/dist/showdown.min.js` | web | js | 75,209 | `88eb6fbbe0c270ddf3384aee0c9620d070e090a26e07c67421ae36c903b5d649` | MIT | 2.1.0 | https://registry.npmjs.org/showdown/-/showdown-2.1.0.tgz#package/dist/showdown.min.js |

### npm-sigma

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/sigma/4.1.0/dist/colors-2b1720c5.cjs.prod.js` | web | js | 18,397 | `ad7eaab4c10b0600568991225b0a51df906a9a654c7701c7c62729eb0354c1be` | MIT | 4.1.0 | https://registry.npmjs.org/sigma/-/sigma-4.1.0.tgz#package/dist/colors-2b1720c5.cjs.prod.js |
| `npm/sigma/4.1.0/dist/data-26b0c4b9.cjs.dev.js` | web | js | 2,125 | `19ea17e679cf3aeabe97ac18e0102fe46514690d5709a32c32a66ef7974ee1e5` | MIT | 4.1.0 | https://registry.npmjs.org/sigma/-/sigma-4.1.0.tgz#package/dist/data-26b0c4b9.cjs.dev.js |

### npm-simple-icons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/simple-icons/16.41.0/.jsonschema.json` | web | json | 4,295 | `c022e554f67a0b2a15fb3bc1001dc8d0d9737470cdd27b6ec55df2ff6d10f02d` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/.jsonschema.json |
| `npm/simple-icons/16.41.0/data/simple-icons.json` | web | json | 458,870 | `7d4b504fb45ca5c8b810bac26a9fc2c8a3c43eb9be2414405a51da7fa5f4937f` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/data/simple-icons.json |
| `npm/simple-icons/16.41.0/icons/bitcomet.svg` | web | svg | 1,898 | `7c8d1a7242594cc618603b5cc57952530535cc4a61f4029abf3e9c43597d5b80` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/bitcomet.svg |
| `npm/simple-icons/16.41.0/icons/drooble.svg` | web | svg | 514 | `159b1de56b2b233db85a2f521e0acdfc1084845aaed56cedf49b5e54e2e224a7` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/drooble.svg |
| `npm/simple-icons/16.41.0/icons/harbor.svg` | web | svg | 928 | `a671a26678a77b1d2015c918c4000bbf570dc8cc38be0425cd0320ceaab64112` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/harbor.svg |
| `npm/simple-icons/16.41.0/icons/igdb.svg` | web | svg | 2,002 | `d905c33c9f762e8465c171ae54de1370b86c19ede83fe1d7cc4cf28eb1e2ce61` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/igdb.svg |
| `npm/simple-icons/16.41.0/icons/namesilo.svg` | web | svg | 679 | `5c55a2900b9f1f95834fd289dd30ea0377fad51aa2771f5d34fbcb18f1b22222` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/namesilo.svg |
| `npm/simple-icons/16.41.0/icons/powers.svg` | web | svg | 572 | `43908b46089d319321519793d2d0e3be9b7add56367acd9d9bd6e3c63d5ee761` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/powers.svg |
| `npm/simple-icons/16.41.0/icons/rsocket.svg` | web | svg | 2,242 | `e4f3633ffedc70496dd79adcbf0e1015b1b6b92318241b09e83adcc923c09f02` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/icons/rsocket.svg |
| `npm/simple-icons/16.41.0/index.js` | web | js | 5,266,233 | `bfcad2efbcfc89e0a49013bca0c79cb98d8811e4c0d44d9fc3f9b3df27e02112` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/index.js |
| `npm/simple-icons/16.41.0/sdk.js` | web | js | 3,059 | `582c741206181a2097d7fac7e79e952fc13d263e1c830dc2d378f67757d24756` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/sdk.js |
| `npm/simple-icons/16.41.0/sdk.mjs` | web | js | 7,364 | `74c12cbb94a49c3a10551a75623742c4a8aa08241cb40c7de21a8a2ca1ea14e1` | CC0-1.0 | 16.41.0 | https://registry.npmjs.org/simple-icons/-/simple-icons-16.41.0.tgz#package/sdk.mjs |

### npm-simple-peer

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/simple-peer/9.11.1/index.js` | web | js | 33,562 | `998fe9c7ff592d9a396591dca90878ce429d0bbe44aec467f3befeca067b1c52` | MIT | 9.11.1 | https://registry.npmjs.org/simple-peer/-/simple-peer-9.11.1.tgz#package/index.js |
| `npm/simple-peer/9.11.1/simplepeer.min.js` | web | js | 99,448 | `de8330796ae774276491ac796aed42ea0141cdef43e46e90dedd2499a5d1b3e1` | MIT | 9.11.1 | https://registry.npmjs.org/simple-peer/-/simple-peer-9.11.1.tgz#package/simplepeer.min.js |

### npm-slick-carousel

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/slick-carousel/2.0.0/index.html` | web | html | 9,577 | `c6e35644922c92cb9455a592f860f56ea7198f197044999e4fedbd4849368efb` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/index.html |
| `npm/slick-carousel/2.0.0/slick.jquery.json` | web | json | 964 | `4812b778a193b42de88819f9740f7d6f5848e73661e08473e6ef8debaefe5996` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/slick.jquery.json |
| `npm/slick-carousel/2.0.0/slick/fonts/slick.ttf` | web | font | 1,892 | `37bc99cfdbbc046193a26396787374d00e7b10d3a758a36045c07bd8886360d2` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/slick/fonts/slick.ttf |
| `npm/slick-carousel/2.0.0/slick/slick-theme.css` | web | css | 2,800 | `f0e8629a17717e2fd45988ed508c4387a2848c3f0d173aebe86936f0994a6141` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/slick/slick-theme.css |
| `npm/slick-carousel/2.0.0/slick/slick.css` | web | css | 1,456 | `0dfad9cf1d2622733cf9ed95e529947a997803309600906322c50a2e10da035f` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/slick/slick.css |
| `npm/slick-carousel/2.0.0/slick/slick.js` | web | js | 90,298 | `e0f9a98f5206213d95cd4ebd7d491083b179b3be6d786d7783e1055c5402edfd` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/slick/slick.js |
| `npm/slick-carousel/2.0.0/slick/slick.min.js` | web | js | 43,449 | `26560df683d14d64b1083b17471de0a219ebcabfcccc2dc177f6d6a3163335a6` | MIT | 2.0.0 | https://registry.npmjs.org/slick-carousel/-/slick-carousel-2.0.0.tgz#package/slick/slick.min.js |

### npm-snapsvg

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/snapsvg/0.5.1/demos/animated-game/index.html` | web | html | 95,864 | `6d79a2d6443047dcdba7d3cf6413cf04f02b58d9b173e287b1743e14ad7c1d67` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/demos/animated-game/index.html |
| `npm/snapsvg/0.5.1/demos/snap-ad/site/assets/fonts/SourceSansPro-Semibold.ttf` | web | font | 149,636 | `ad9bf535fc18d27ba929b766058bf5381649bc3d9092232c00e069f420054232` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/demos/snap-ad/site/assets/fonts/SourceSansPro-Semibold.ttf |
| `npm/snapsvg/0.5.1/demos/snap-ad/site/css/screen.css` | web | css | 2,091 | `760ac7185435e619550c9e5844b08dd3b180c445be43f81444ea11c2c44f714b` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/demos/snap-ad/site/css/screen.css |
| `npm/snapsvg/0.5.1/demos/snap-ad/src/index.html` | web | html | 10,015 | `0b855b693341102b3ebed7a16ffb18eee420168992a666b10575c1b9016f800a` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/demos/snap-ad/src/index.html |
| `npm/snapsvg/0.5.1/demos/snap-mascot/crocodile-2.html` | web | html | 27,328 | `aae3c023028f467456d40a3a31c25675ff367a896d52b5aadf0635f25e60dd99` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/demos/snap-mascot/crocodile-2.html |
| `npm/snapsvg/0.5.1/demos/tutorial/4.html` | web | html | 6,855 | `cb619ff41508ebf9e47136c6c91d7704b4717f0ad7daa2c87d6614135b51f85e` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/demos/tutorial/4.html |
| `npm/snapsvg/0.5.1/dist/snap.svg-min.js` | web | js | 82,374 | `a08f9e973fac226fa3a67f05fea12ca4aa0abde4dce6e29e14734d55ec5ee9df` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/dist/snap.svg-min.js |
| `npm/snapsvg/0.5.1/dist/snap.svg.js` | web | js | 282,606 | `32eec082fbf34e6be6570758f678602d437bef68f618cf481863502e018876ec` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/dist/snap.svg.js |
| `npm/snapsvg/0.5.1/doc/css/dr.css` | web | css | 2,615 | `427cd5b5801d12f02c5a5cc278e3090e321fd283a321525bee0285b574ed706a` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/doc/css/dr.css |
| `npm/snapsvg/0.5.1/doc/css/main.css` | web | css | 201,447 | `e530f5aa805dd72b01546df154392633584f4c077263c64a395a5e5c393b5f3a` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/doc/css/main.css |
| `npm/snapsvg/0.5.1/dr.json` | web | json | 1,921 | `92ef4e12ef0d51081c935d8065f7d74de618080f221ca511479fe8bba218ed32` | Apache-2.0 | 0.5.1 | https://registry.npmjs.org/snapsvg/-/snapsvg-0.5.1.tgz#package/dr.json |

### npm-socket.io

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/socket.io/4.8.4/dist/broadcast-operator.d.ts` | web | source | 10,610 | `bf4f6b0d2ae8d11dc940c20891f9a4a558be906a530b9d9a8ff1032afa1962cd` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io/-/socket.io-4.8.4.tgz#package/dist/broadcast-operator.d.ts |
| `npm/socket.io/4.8.4/dist/client.js` | web | js | 8,332 | `a16344be016268121d072219c829be32120c54054b4e68f19d4edb981258c1b4` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io/-/socket.io-4.8.4.tgz#package/dist/client.js |
| `npm/socket.io/4.8.4/dist/index.js` | web | js | 29,036 | `1012c78a94721e00d85b674934560c3420abfeebfbd2943599d45d3da6d3358c` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io/-/socket.io-4.8.4.tgz#package/dist/index.js |
| `npm/socket.io/4.8.4/dist/typed-events.js` | web | js | 2,590 | `b8d8c4c0e326eb8c8a337111156331cc1098c29de36cfa82a327dab8eab672c4` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io/-/socket.io-4.8.4.tgz#package/dist/typed-events.js |

### npm-socket.io-client

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/socket.io-client/4.8.4/build/cjs/index.d.ts` | web | source | 1,100 | `6429bd3f4344763f33df67b3eba311eb1dab6c5b73702db8150a14ac8e50219b` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io-client/-/socket.io-client-4.8.4.tgz#package/build/cjs/index.d.ts |
| `npm/socket.io-client/4.8.4/build/esm/socket.js` | web | js | 25,551 | `778fe1104b05b1a19a36b67b82cedebf517fb34bc82941e499809ec171d4ca4d` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io-client/-/socket.io-client-4.8.4.tgz#package/build/esm/socket.js |
| `npm/socket.io-client/4.8.4/dist/socket.io.esm.min.js` | web | js | 40,759 | `771c3872e7d9bf81020615fda67ef0fd2aa61fcaf1990100714a46fa2c39f8a1` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io-client/-/socket.io-client-4.8.4.tgz#package/dist/socket.io.esm.min.js |
| `npm/socket.io-client/4.8.4/dist/socket.io.js` | web | js | 153,519 | `e135466dffd976ef028000a211a6dfd4dda0f5a91af760f122585131f4ee9936` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io-client/-/socket.io-client-4.8.4.tgz#package/dist/socket.io.js |
| `npm/socket.io-client/4.8.4/dist/socket.io.msgpack.min.js.map` | web | sourcemap | 205,108 | `77165466ad50ee0f502d4a123d2d6fdabf82ec21529533abef5a1a64326b98d5` | MIT | 4.8.4 | https://registry.npmjs.org/socket.io-client/-/socket.io-client-4.8.4.tgz#package/dist/socket.io.msgpack.min.js.map |

### npm-sockjs-client

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/sockjs-client/1.6.1/dist/sockjs.js` | web | js | 147,992 | `be53b2eb8aa5b9fb35b307d8217ff6f1a1b6701c97a97eab96115864ed814876` | MIT | 1.6.1 | https://registry.npmjs.org/sockjs-client/-/sockjs-client-1.6.1.tgz#package/dist/sockjs.js |
| `npm/sockjs-client/1.6.1/dist/sockjs.js.map` | web | sourcemap | 170,282 | `8c0f41bdb995bd088f8192116b05f8ec8608e2fce24ba97bc326e887d4bb39c0` | MIT | 1.6.1 | https://registry.npmjs.org/sockjs-client/-/sockjs-client-1.6.1.tgz#package/dist/sockjs.js.map |
| `npm/sockjs-client/1.6.1/lib/transport/lib/sender-receiver.js` | web | js | 1,175 | `c955c9ac97ee27d5f86d22473166cabbcc39be190319ea3c1a7a68685af7b1c2` | MIT | 1.6.1 | https://registry.npmjs.org/sockjs-client/-/sockjs-client-1.6.1.tgz#package/lib/transport/lib/sender-receiver.js |

### npm-solid-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/solid-js/2.0.5/diagnostics.json` | web | json | 37,939 | `ddf8abccbff21d9d288ba86a74ba85a90f63a07475f053fc81165bd5d493ca8f` | MIT | 2.0.5 | https://registry.npmjs.org/solid-js/-/solid-js-2.0.5.tgz#package/diagnostics.json |
| `npm/solid-js/2.0.5/dist/refresh.js` | web | js | 864 | `a527721e18607ec8656307f82779b3c1d7f0409dad48e92f8645c63dc6a487f3` | MIT | 2.0.5 | https://registry.npmjs.org/solid-js/-/solid-js-2.0.5.tgz#package/dist/refresh.js |
| `npm/solid-js/2.0.5/dist/solid.js` | web | js | 53,576 | `7a4f63d0b6f73bba8d1fe30297b5609804dea64d26842b719cdf5840246c72f3` | MIT | 2.0.5 | https://registry.npmjs.org/solid-js/-/solid-js-2.0.5.tgz#package/dist/solid.js |
| `npm/solid-js/2.0.5/dist/solid.observe.js` | web | js | 54,906 | `80cde503998933f245ba2521fced9dc8f69ce1a9ba63d919c66a0dd2f366f6a4` | MIT | 2.0.5 | https://registry.npmjs.org/solid-js/-/solid-js-2.0.5.tgz#package/dist/solid.observe.js |
| `npm/solid-js/2.0.5/types/recovery.d.ts` | web | source | 1,459 | `a6e1cfddf1a479eb371949828fd97227f7b656120e50cdf240f8badd6b44ce75` | MIT | 2.0.5 | https://registry.npmjs.org/solid-js/-/solid-js-2.0.5.tgz#package/types/recovery.d.ts |

### npm-sortablejs

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/sortablejs/1.15.7/src/PluginManager.js` | web | js | 2,875 | `290e35a158f87b66a97f9370e0d565a48ca96b662e497a4ce798a8d613f7b61c` | MIT | 1.15.7 | https://registry.npmjs.org/sortablejs/-/sortablejs-1.15.7.tgz#package/src/PluginManager.js |
| `npm/sortablejs/1.15.7/src/Sortable.js` | web | js | 53,531 | `65891aef61701174f9145153a9d4165d79fdb28c3b7924b68fefb13f4255c656` | MIT | 1.15.7 | https://registry.npmjs.org/sortablejs/-/sortablejs-1.15.7.tgz#package/src/Sortable.js |

### npm-spectre.css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/spectre.css/0.5.9/.csscomb.json` | web | json | 767 | `6c593a43e37c77d10e9d6d522f81f2735cc75a6dabc60333ed272058bcb96e15` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/.csscomb.json |
| `npm/spectre.css/0.5.9/dist/spectre-exp.css` | web | css | 27,587 | `5bcabb6c9a379b041f31091a22a565b1a4ae532c3406c37e971d8b49ade1abcd` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/dist/spectre-exp.css |
| `npm/spectre.css/0.5.9/dist/spectre-exp.min.css` | web | css | 23,711 | `c53fc919da515cc21b389888f6d7a95f69303b518a7f735c11534473f4e2eec7` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/dist/spectre-exp.min.css |
| `npm/spectre.css/0.5.9/dist/spectre.css` | web | css | 62,359 | `c7f773ca3363bc5bd54b2849c0e37435c9e1afbb353fc1d79e16d422907fb924` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/dist/spectre.css |
| `npm/spectre.css/0.5.9/docs/components/avatars.html` | web | html | 21,575 | `72ef92b8a5b950570ab324ba4d8fe449ed4b6e7926ca58c4cd3266fcd2c6167b` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/components/avatars.html |
| `npm/spectre.css/0.5.9/docs/components/modals.html` | web | html | 25,373 | `c6a2fea65c160c3f8225a78049efde8bdc79398b90ca2987434d99dd735cd445` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/components/modals.html |
| `npm/spectre.css/0.5.9/docs/components/pagination.html` | web | html | 22,597 | `14b796688bba2b2700c6df8a67717b02418ec81f9816705a5e499a2d7bb1b677` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/components/pagination.html |
| `npm/spectre.css/0.5.9/docs/components/steps.html` | web | html | 18,390 | `2a2b1c6204488329aa56d4557ef403ef5faaecae8920d78210f62c38365cd69d` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/components/steps.html |
| `npm/spectre.css/0.5.9/docs/elements/buttons.html` | web | html | 28,237 | `ebaf8fbae080794a833810d52498c76c27f79ef378ba0aae79b46b477c149fef` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/elements/buttons.html |
| `npm/spectre.css/0.5.9/docs/elements/forms.html` | web | html | 74,093 | `71952a22311b6160158d2269f6ea2212ea3998292c7925c7cc0c5004207cb290` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/elements/forms.html |
| `npm/spectre.css/0.5.9/docs/elements/typography.html` | web | html | 32,049 | `0a846cc6f12ab493987177bc0e7d6d2f469d42c8b0a3c49e0421cf66d8ece90a` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/elements/typography.html |
| `npm/spectre.css/0.5.9/docs/experimentals/autocomplete.html` | web | html | 22,565 | `2c2cc9bd941d99c17712fb74a509b94a0a8ff42bf5695dcd115ec40a282a9159` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/experimentals/autocomplete.html |
| `npm/spectre.css/0.5.9/docs/experimentals/carousels.html` | web | html | 28,922 | `bafeae66e5df472c6fe655be889b6f06bbe3a54be46e4195ab5377aab80acd72` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/experimentals/carousels.html |
| `npm/spectre.css/0.5.9/docs/experimentals/filters.html` | web | html | 24,697 | `f314cbbae6225bf4e7ac88656c9eb6c6a216bb5cce1a7c5ee691ad1b06714054` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/experimentals/filters.html |
| `npm/spectre.css/0.5.9/docs/experimentals/progress.html` | web | html | 15,495 | `5e049289eb5866889f0028e777dac2fd9c6bfd7a3c4feea0973491a2ab1802aa` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/experimentals/progress.html |
| `npm/spectre.css/0.5.9/docs/getting-started/browsers.html` | web | html | 15,324 | `204f462d83067e49e8a9849e4018aba2073e29b6b118d70ae620a2633672f9b1` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/getting-started/browsers.html |
| `npm/spectre.css/0.5.9/docs/getting-started/installation.html` | web | html | 17,958 | `14024ab474845217f2fd3c9c0b89a44f43574bbf56771ddab95c6d04f95e25cf` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/getting-started/installation.html |
| `npm/spectre.css/0.5.9/docs/img/spectre-logo.svg` | web | svg | 2,701 | `26aeafe008a121bb2fcaa429b4c95719fab703b0016add4e53294f81555dc479` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/img/spectre-logo.svg |
| `npm/spectre.css/0.5.9/docs/utilities/colors.html` | web | html | 22,881 | `74f3955b2cb908676bde87c5740518369393ec5e5a3bc5d396d8e90816540e27` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/utilities/colors.html |
| `npm/spectre.css/0.5.9/docs/utilities/loading.html` | web | html | 15,206 | `9f8a96e46877b411c344e6c9a75daf02210f3363baf3f3dbed2dc5fcf324bd7b` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/utilities/loading.html |
| `npm/spectre.css/0.5.9/docs/utilities/position.html` | web | html | 20,685 | `0015c2532e6ba4626265d2129a2319759cc4a34329a6f9a89e3a15dcd1af2c9d` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/utilities/position.html |
| `npm/spectre.css/0.5.9/docs/utilities/shapes.html` | web | html | 15,126 | `b80d890075375dacc68afe5b02259496fa7feaa62662a142b2376d9259b65390` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/docs/utilities/shapes.html |
| `npm/spectre.css/0.5.9/gulpfile.js` | web | js | 1,408 | `6608c0ec0a481df4b792dbd622be045d109899b21d943efd159602694bacdad5` | MIT | 0.5.9 | https://registry.npmjs.org/spectre.css/-/spectre.css-0.5.9.tgz#package/gulpfile.js |

### npm-sql.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/sql.js/1.17.0/.devcontainer/devcontainer.json` | web | json | 856 | `8e879fa7aab1ece02ec2a86302c5696a4474a4bf80563c8e8f3aaeb5f6183de8` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/.devcontainer/devcontainer.json |
| `npm/sql.js/1.17.0/.jsdoc.config.json` | web | json | 1,097 | `5fa6edcd767011ef42f9c312636b56498f58216b89714dad625626cd25705cbe` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/.jsdoc.config.json |
| `npm/sql.js/1.17.0/dist/sql-wasm-browser.wasm` | web | wasm | 688,280 | `6918fd54c1192011b85af0365a819411285bb5579b9ae6a7308778a1750a2765` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/dist/sql-wasm-browser.wasm |
| `npm/sql.js/1.17.0/dist/sql-wasm-debug.js` | web | js | 293,973 | `16206de3b7d807cad7a3c478836b3e77ae1476852e25fe3b0bb50f9779f3995a` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/dist/sql-wasm-debug.js |
| `npm/sql.js/1.17.0/dist/sql-wasm-debug.wasm` | web | wasm | 770,636 | `63bdbac8c164b610163bc7bef41d8bd96b07688e98b58fb3463e9e21eb558f1d` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/dist/sql-wasm-debug.wasm |
| `npm/sql.js/1.17.0/dist/sql-wasm.js` | web | js | 63,692 | `d6a9cc234ef1104c49d5c3756bc5c85e312213e9d072fdcdb4523089a51d0fcd` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/dist/sql-wasm.js |
| `npm/sql.js/1.17.0/dist/worker.sql-wasm-inline-debug.js` | web | js | 1,324,924 | `823ec03eb5920105b53f484623c248f8fa542eb8898e3fa5a281a13b94aa7b96` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/dist/worker.sql-wasm-inline-debug.js |
| `npm/sql.js/1.17.0/logo.svg` | web | svg | 890 | `541db52680ae32a347d85e5ccac36d18bdf09e4a17481b4fb4e16258b0054788` | MIT | 1.17.0 | https://registry.npmjs.org/sql.js/-/sql.js-1.17.0.tgz#package/logo.svg |

### npm-superstruct

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/superstruct/2.0.2/dist/index.cjs` | web | js | 36,814 | `107dc3858898df2e02b7fd53e85ff513f8cbe95b3f292dcd89b1ad753ff2e9d3` | MIT | 2.0.2 | https://registry.npmjs.org/superstruct/-/superstruct-2.0.2.tgz#package/dist/index.cjs |
| `npm/superstruct/2.0.2/dist/index.mjs` | web | js | 31,329 | `d1d31ea7721f405a4572437cbc658b6d3db2d730e51c6a24e2102909e602b0d1` | MIT | 2.0.2 | https://registry.npmjs.org/superstruct/-/superstruct-2.0.2.tgz#package/dist/index.mjs |

### npm-svelte

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/svelte/5.61.0/elements.d.ts` | web | source | 87,464 | `3baf173da044584922324809506333fc05692d05fadf1f97f38815b35cc4a026` | MIT | 5.61.0 | https://registry.npmjs.org/svelte/-/svelte-5.61.0.tgz#package/elements.d.ts |
| `npm/svelte/5.61.0/src/compiler/phases/2-analyze/css/css-prune.js` | web | js | 35,732 | `2ab03465618b78f0b0f5d7e68a20d0f9ae754e849623d89f43f7646d1549c69d` | MIT | 5.61.0 | https://registry.npmjs.org/svelte/-/svelte-5.61.0.tgz#package/src/compiler/phases/2-analyze/css/css-prune.js |
| `npm/svelte/5.61.0/src/compiler/phases/2-analyze/css/css-warn.js` | web | js | 1,325 | `2a3f274ff2b5e11454aa54f59d0d087e4a156e19bd1a306f326fe5249fa2fea2` | MIT | 5.61.0 | https://registry.npmjs.org/svelte/-/svelte-5.61.0.tgz#package/src/compiler/phases/2-analyze/css/css-warn.js |
| `npm/svelte/5.61.0/src/compiler/phases/3-transform/css/index.js` | web | js | 15,281 | `ae028ce9b6ec3dd06fb30320a377393d9ccf2f139c420bf04d8ba75080975dd1` | MIT | 5.61.0 | https://registry.npmjs.org/svelte/-/svelte-5.61.0.tgz#package/src/compiler/phases/3-transform/css/index.js |
| `npm/svelte/5.61.0/types/index.d.ts.map` | web | sourcemap | 11,563 | `a4468710506be85b950ad44e5b48ef8eb85a3ecac0d4b85f216fcab3164200a5` | MIT | 5.61.0 | https://registry.npmjs.org/svelte/-/svelte-5.61.0.tgz#package/types/index.d.ts.map |

### npm-sweetalert2

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/sweetalert2/11.26.26/dist/sweetalert2.all.min.js` | web | js | 78,995 | `69b14d2b66bed32148742a10dad05301ea0b227798a85b596393dc7f66fc43c0` | MIT | 11.26.26 | https://registry.npmjs.org/sweetalert2/-/sweetalert2-11.26.26.tgz#package/dist/sweetalert2.all.min.js |
| `npm/sweetalert2/11.26.26/dist/sweetalert2.css` | web | css | 34,575 | `7f20ccdf3442d4576f1347c6b523777b1c09a2a1cfb20f7576bad4fec17394cb` | MIT | 11.26.26 | https://registry.npmjs.org/sweetalert2/-/sweetalert2-11.26.26.tgz#package/dist/sweetalert2.css |
| `npm/sweetalert2/11.26.26/dist/sweetalert2.min.css` | web | css | 30,251 | `a1173e56fd474be04ddbefa81bd75cc465627ef2f5db261792e7d25fb7871743` | MIT | 11.26.26 | https://registry.npmjs.org/sweetalert2/-/sweetalert2-11.26.26.tgz#package/dist/sweetalert2.min.css |
| `npm/sweetalert2/11.26.26/dist/sweetalert2.min.js` | web | js | 48,488 | `f4bfbd113bc52f347ce8b0d474f07733d726975f435a465c58a58d48b4ceccd3` | MIT | 11.26.26 | https://registry.npmjs.org/sweetalert2/-/sweetalert2-11.26.26.tgz#package/dist/sweetalert2.min.js |
| `npm/sweetalert2/11.26.26/themes/bootstrap-5.css` | web | css | 5,268 | `7f15849514403490059982e7c1de57faae87a1c80303b91d8194b8a47b15ec32` | MIT | 11.26.26 | https://registry.npmjs.org/sweetalert2/-/sweetalert2-11.26.26.tgz#package/themes/bootstrap-5.css |

### npm-swiper

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/swiper/14.5.0/modules/controller.min.mjs` | web | js | 3,011 | `226e636a8ae48148ab7fc97285947e56737aeb1d84e4ad999d945405662df4be` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/modules/controller.min.mjs |
| `npm/swiper/14.5.0/modules/manipulation.min.mjs.map` | web | sourcemap | 3,852 | `435dbcc4c3691452d429c8c23d32afb74bf46a3171366666f7c2b62c5b6fdb2a` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/modules/manipulation.min.mjs.map |
| `npm/swiper/14.5.0/modules/pagination-element.css` | web | css | 6,693 | `c1a349c4a852c94974793a5cbcb29f44959f637f08861858c45fe2c6a298858b` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/modules/pagination-element.css |
| `npm/swiper/14.5.0/modules/pagination.css` | web | css | 5,266 | `b89add4a532643d9689243c14f4f19704dd7ecde6fcc2d81b70f5cd137a039f8` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/modules/pagination.css |
| `npm/swiper/14.5.0/shared/update-swiper.min.mjs` | web | js | 6,644 | `526aa774aafda94b5cf16417d683017c27a25b458f70744eeaa55a56ecb7f59c` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/shared/update-swiper.min.mjs |
| `npm/swiper/14.5.0/swiper-element-bundle.min.js` | web | js | 187,108 | `182585f0c33c6c36ffa8178f9cb3443818829eed626dc3bc4e175f4c244a0888` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/swiper-element-bundle.min.js |
| `npm/swiper/14.5.0/swiper.css` | web | css | 5,962 | `3fac3ba68f45c5434e68641a5300336a1b8348d4d7880f3052035a26b0432b82` | MIT | 14.5.0 | https://registry.npmjs.org/swiper/-/swiper-14.5.0.tgz#package/swiper.css |

### npm-tabulator-tables

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tabulator-tables/6.7.1/dist/css/tabulator_bootstrap3.min.css` | web | css | 32,378 | `d11edd9d9f4d172956aa58e72f26048f75e03e93198544d48335e8adb240adec` | MIT | 6.7.1 | https://registry.npmjs.org/tabulator-tables/-/tabulator-tables-6.7.1.tgz#package/dist/css/tabulator_bootstrap3.min.css |
| `npm/tabulator-tables/6.7.1/dist/css/tabulator_bootstrap4.css` | web | css | 45,881 | `f4b8364dee4b816a0f15ba900b12d35ba92da042b2a3825898d6973cade00b3d` | MIT | 6.7.1 | https://registry.npmjs.org/tabulator-tables/-/tabulator-tables-6.7.1.tgz#package/dist/css/tabulator_bootstrap4.css |
| `npm/tabulator-tables/6.7.1/dist/css/tabulator_midnight.css` | web | css | 35,341 | `2697edc01decaa3383d19a890eba3b05963b05ac32c8999ab307c132f5fb29e1` | MIT | 6.7.1 | https://registry.npmjs.org/tabulator-tables/-/tabulator-tables-6.7.1.tgz#package/dist/css/tabulator_midnight.css |
| `npm/tabulator-tables/6.7.1/dist/css/tabulator_modern.css.map` | web | sourcemap | 50,299 | `e0b53fe78e7955c77cdcb8bf5b78b3675eee1d8c94508adf63edd2fe3e63364b` | MIT | 6.7.1 | https://registry.npmjs.org/tabulator-tables/-/tabulator-tables-6.7.1.tgz#package/dist/css/tabulator_modern.css.map |
| `npm/tabulator-tables/6.7.1/dist/js/tabulator.js` | web | js | 789,739 | `339e2d0276f26471e3a056560d59590d64c423fcfdb1802855ac5fd02cddefce` | MIT | 6.7.1 | https://registry.npmjs.org/tabulator-tables/-/tabulator-tables-6.7.1.tgz#package/dist/js/tabulator.js |
| `npm/tabulator-tables/6.7.1/dist/js/tabulator_esm.js` | web | js | 763,459 | `f0fbbdb36389653e516742b392b30f0ac7ff1b38e4080d92cf720ebbd50786ce` | MIT | 6.7.1 | https://registry.npmjs.org/tabulator-tables/-/tabulator-tables-6.7.1.tgz#package/dist/js/tabulator_esm.js |

### npm-tachyons

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tachyons/4.12.0/css/tachyons.css` | web | css | 114,984 | `e24dd3551dab4c568876e42c086a4b0a960d22a4446bd4c0a5fd47cda142e021` | MIT | 4.12.0 | https://registry.npmjs.org/tachyons/-/tachyons-4.12.0.tgz#package/css/tachyons.css |
| `npm/tachyons/4.12.0/css/tachyons.min.css` | web | css | 73,972 | `32011fe62d5aef8955ce14fed51ea605b58251e51ac42f2c41368de4663e0a82` | MIT | 4.12.0 | https://registry.npmjs.org/tachyons/-/tachyons-4.12.0.tgz#package/css/tachyons.min.css |
| `npm/tachyons/4.12.0/src/_overflow.css` | web | css | 2,354 | `1e199cb0d2536d7a4d32d01ddede5d8c0bd004f9cdd7d8929d17b49203333aae` | MIT | 4.12.0 | https://registry.npmjs.org/tachyons/-/tachyons-4.12.0.tgz#package/src/_overflow.css |

### npm-tailwindcss

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tailwindcss/4.3.5/dist/chunk-3IIMCCN4.mjs` | web | js | 3,657 | `cbd2c195fb7339b2e174f39853384092f8edaf15b08c549ce3aac2ba14ff6d62` | MIT | 4.3.5 | https://registry.npmjs.org/tailwindcss/-/tailwindcss-4.3.5.tgz#package/dist/chunk-3IIMCCN4.mjs |
| `npm/tailwindcss/4.3.5/dist/lib.js` | web | js | 293,875 | `46e41ee8516e86565216fd217dcefe6f72a6f1c996972657838e1a7a5505e03b` | MIT | 4.3.5 | https://registry.npmjs.org/tailwindcss/-/tailwindcss-4.3.5.tgz#package/dist/lib.js |
| `npm/tailwindcss/4.3.5/dist/lib.mjs` | web | js | 257,192 | `9a0dc742f5553543b0af49e300f789334822f94c80ddd314d5e691f601969be9` | MIT | 4.3.5 | https://registry.npmjs.org/tailwindcss/-/tailwindcss-4.3.5.tgz#package/dist/lib.mjs |
| `npm/tailwindcss/4.3.5/index.css` | web | css | 29,786 | `175f88737ecb7e033059eac4a3b22a3b5f971d5a05d9fd50811610a0714633b2` | MIT | 4.3.5 | https://registry.npmjs.org/tailwindcss/-/tailwindcss-4.3.5.tgz#package/index.css |
| `npm/tailwindcss/4.3.5/preflight.css` | web | css | 8,489 | `ace8310eed6dc5568a56fc16e1d695cf58da7528d81d66d81649e93cce644df6` | MIT | 4.3.5 | https://registry.npmjs.org/tailwindcss/-/tailwindcss-4.3.5.tgz#package/preflight.css |
| `npm/tailwindcss/4.3.5/theme.css` | web | css | 19,586 | `443d7af364200f8ec8352dc78e39485a118a1840d498c97967bf0ae402b39167` | MIT | 4.3.5 | https://registry.npmjs.org/tailwindcss/-/tailwindcss-4.3.5.tgz#package/theme.css |

### npm-tesseract.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tesseract.js/7.0.0/examples/browser/basic-efficient.html` | web | html | 874 | `2b60ee641b1961509f6b2719b18185d146816812ddac554ff29f6af5ac9da05c` | Apache-2.0 | 7.0.0 | https://registry.npmjs.org/tesseract.js/-/tesseract.js-7.0.0.tgz#package/examples/browser/basic-efficient.html |
| `npm/tesseract.js/7.0.0/examples/browser/basic-scheduler.html` | web | html | 1,463 | `9dc798b250d12c4eb4af6938ac68be894573c5c008a45a43278b136c674b32d9` | Apache-2.0 | 7.0.0 | https://registry.npmjs.org/tesseract.js/-/tesseract.js-7.0.0.tgz#package/examples/browser/basic-scheduler.html |
| `npm/tesseract.js/7.0.0/examples/browser/download-pdf.html` | web | html | 1,916 | `69885a3b50b5ddfdc1ac37ec860d80c1fc1eae18c0ff3c2148021fd97aa65418` | Apache-2.0 | 7.0.0 | https://registry.npmjs.org/tesseract.js/-/tesseract.js-7.0.0.tgz#package/examples/browser/download-pdf.html |
| `npm/tesseract.js/7.0.0/examples/browser/image-processing.html` | web | html | 1,486 | `47a027da4938f1f908bc44333c01abc5a48f4bd231b3658095ea00857c9f6a40` | Apache-2.0 | 7.0.0 | https://registry.npmjs.org/tesseract.js/-/tesseract.js-7.0.0.tgz#package/examples/browser/image-processing.html |
| `npm/tesseract.js/7.0.0/src/worker-script/browser/getCore.js` | web | js | 2,682 | `1b02ae0477af3201147c7ba4ac8f19248940b8e185a38f1f1e9f97a017280412` | Apache-2.0 | 7.0.0 | https://registry.npmjs.org/tesseract.js/-/tesseract.js-7.0.0.tgz#package/src/worker-script/browser/getCore.js |
| `npm/tesseract.js/7.0.0/src/worker/browser/index.js` | web | js | 633 | `0886ce2448b0634a83eb15fbf2feb9db9d140ab1c68c5c87f5ecf4b82c40cec6` | Apache-2.0 | 7.0.0 | https://registry.npmjs.org/tesseract.js/-/tesseract.js-7.0.0.tgz#package/src/worker/browser/index.js |

### npm-tesseract.js-core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tesseract.js-core/6.1.2/tesseract-core-lstm.js` | web | js | 124,747 | `48a3ee8e00924cb8c7f0cc0d099b1318fea120af56b3ee8fb3a70dd2311806c2` | Apache-2.0 | 6.1.2 | https://registry.npmjs.org/tesseract.js-core/-/tesseract.js-core-6.1.2.tgz#package/tesseract-core-lstm.js |
| `npm/tesseract.js-core/6.1.2/tesseract-core-lstm.wasm` | web | wasm | 2,871,085 | `220e2e87551edccb85519796a170469f8ab2a8055216789e3b8b1ada18b7bc2b` | Apache-2.0 | 6.1.2 | https://registry.npmjs.org/tesseract.js-core/-/tesseract.js-core-6.1.2.tgz#package/tesseract-core-lstm.wasm |
| `npm/tesseract.js-core/6.1.2/tesseract-core-simd-lstm.wasm.js` | web | js | 3,954,569 | `9d7c43fb206dc9f48475228b46bf35f888fa9e6259da2e67d5a75c77049f2dc7` | Apache-2.0 | 6.1.2 | https://registry.npmjs.org/tesseract.js-core/-/tesseract.js-core-6.1.2.tgz#package/tesseract-core-simd-lstm.wasm.js |
| `npm/tesseract.js-core/6.1.2/tesseract-core.wasm` | web | wasm | 3,468,788 | `740f7e466a2f026e1f1e54a2e0d9957e386d8166110d1290224abd3d08986106` | Apache-2.0 | 6.1.2 | https://registry.npmjs.org/tesseract.js-core/-/tesseract.js-core-6.1.2.tgz#package/tesseract-core.wasm |

### npm-three

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/three/0.187.0/build/three.cjs` | web | js | 631 | `b326d5a8b9639e18e3d8debae1c331eaaf426ec703bf218c5ab72b9d6bfa1e94` | MIT | 0.187.0 | https://registry.npmjs.org/three/-/three-0.187.0.tgz#package/build/three.cjs |
| `npm/three/0.187.0/build/three.webgpu.js` | web | js | 1,350,894 | `eafead3154ec06093f3108bddceab360f048a6fcebd7c085d5aae0ab5404bd25` | MIT | 0.187.0 | https://registry.npmjs.org/three/-/three-0.187.0.tgz#package/build/three.webgpu.js |
| `npm/three/0.187.0/examples/jsm/libs/basis/basis_transcoder.wasm` | web | wasm | 527,333 | `6cf17dc889352c42e9acf8897107978d127005fe3386c36a0e3845e27967630a` | MIT | 0.187.0 | https://registry.npmjs.org/three/-/three-0.187.0.tgz#package/examples/jsm/libs/basis/basis_transcoder.wasm |
| `npm/three/0.187.0/examples/jsm/libs/draco/draco_decoder.wasm` | web | wasm | 285,747 | `c55a594e8ffd18426d36b27fea9618af3df5e173640a3e56d46f09d76f0574f2` | MIT | 0.187.0 | https://registry.npmjs.org/three/-/three-0.187.0.tgz#package/examples/jsm/libs/draco/draco_decoder.wasm |
| `npm/three/0.187.0/examples/jsm/libs/draco/gltf/draco_decoder.wasm` | web | wasm | 192,420 | `a680d927bed9cb864ddbd63521868891af2bfbe755092761b4837487618df8ac` | MIT | 0.187.0 | https://registry.npmjs.org/three/-/three-0.187.0.tgz#package/examples/jsm/libs/draco/gltf/draco_decoder.wasm |
| `npm/three/0.187.0/examples/jsm/tsl/lighting/data/AmbientLightDataNode.js` | web | js | 1,055 | `8cfab42184c74daeb48abfdb416fa6f0ff002cdb224900ce44a64ebf3961fdf4` | MIT | 0.187.0 | https://registry.npmjs.org/three/-/three-0.187.0.tgz#package/examples/jsm/tsl/lighting/data/AmbientLightDataNode.js |

### npm-tinymce

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tinymce/8.11.1/icons/default/icons.js` | web | js | 114,460 | `21c85dd8848db6cc3c788a3db715d52d7c909b498ecc66cf7fc1719c025dbbb1` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/icons/default/icons.js |
| `npm/tinymce/8.11.1/icons/default/icons.min.js` | web | js | 112,552 | `8b3e1a9efb34d0416541dbb8bc282ca96325ca238af14b34b9084c72ec987f37` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/icons/default/icons.min.js |
| `npm/tinymce/8.11.1/plugins/emoticons/plugin.js` | web | js | 29,349 | `88dc8ac3a08030ffe3ebc7d417f88c16a07a37138e4ab305bd84c5eb2d80b710` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/plugins/emoticons/plugin.js |
| `npm/tinymce/8.11.1/skins/content/tinymce-5-dark/content.min.css` | web | css | 1,473 | `594677b662a41739e2eef429c8ea24fccfda327ebe6ce6277c174da453d0fcce` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/skins/content/tinymce-5-dark/content.min.css |
| `npm/tinymce/8.11.1/skins/content/writer/content.css` | web | css | 1,985 | `98741e209d66d56772425a01b0676401d3867203269fa546ed346e76b2a8c55c` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/skins/content/writer/content.css |
| `npm/tinymce/8.11.1/skins/ui/tinymce-5-dark/content.inline.min.css` | web | css | 57,949 | `17de5083cf3b487d0eee1e9533af381d03ba6bb712f9d6643083dbe8fc869304` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/skins/ui/tinymce-5-dark/content.inline.min.css |
| `npm/tinymce/8.11.1/tinymce.d.ts` | web | source | 132,633 | `96bce4f3378b68e74c7c3bfba1f7c296bb0be79fd5ba62d761f310855efbeebe` | SEE LICENSE IN license.md | 8.11.1 | https://registry.npmjs.org/tinymce/-/tinymce-8.11.1.tgz#package/tinymce.d.ts |

### npm-tippy.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tippy.js/6.3.7/dist/backdrop.css` | web | css | 1,812 | `792a608a961d43946979d9bc63b445e2474eb983c7ee6b15d7049592c279651e` | MIT | 6.3.7 | https://registry.npmjs.org/tippy.js/-/tippy.js-6.3.7.tgz#package/dist/backdrop.css |
| `npm/tippy.js/6.3.7/dist/border.css` | web | css | 1,031 | `bd2dc7de7b0177047251280a8331b7d97ed750ea00004e69981fc7de517da995` | MIT | 6.3.7 | https://registry.npmjs.org/tippy.js/-/tippy.js-6.3.7.tgz#package/dist/border.css |
| `npm/tippy.js/6.3.7/dist/svg-arrow.css` | web | css | 899 | `dae0a578310913080e0e0f0c7f233ecf9949e9cc39046f11663def6abe99cece` | MIT | 6.3.7 | https://registry.npmjs.org/tippy.js/-/tippy.js-6.3.7.tgz#package/dist/svg-arrow.css |
| `npm/tippy.js/6.3.7/dist/tippy-bundle.umd.js` | web | js | 79,783 | `532a8591a3844361e3ac607e4a142b621400a0a01c5b74f53b5af9e0b0804c48` | MIT | 6.3.7 | https://registry.npmjs.org/tippy.js/-/tippy.js-6.3.7.tgz#package/dist/tippy-bundle.umd.js |
| `npm/tippy.js/6.3.7/headless/dist/tippy-headless.cjs.js.map` | web | sourcemap | 154,627 | `ade4779bf8cd5a7bf8a28a8603088ac40208fd72062217f624556a0a5cbebeb8` | MIT | 6.3.7 | https://registry.npmjs.org/tippy.js/-/tippy.js-6.3.7.tgz#package/headless/dist/tippy-headless.cjs.js.map |
| `npm/tippy.js/6.3.7/headless/dist/tippy-headless.umd.min.js` | web | js | 22,836 | `29e3d2aace2a43e9fd26d72de3a464d949c2a6a44721e4daabe7b7d6ac37255d` | MIT | 6.3.7 | https://registry.npmjs.org/tippy.js/-/tippy.js-6.3.7.tgz#package/headless/dist/tippy-headless.umd.min.js |

### npm-toastify-js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/toastify-js/1.12.0/example/script.css` | web | css | 1,657 | `a1d1666897a049392243055962300951ecb1682885e8bb856711e02da46602b3` | MIT | 1.12.0 | https://registry.npmjs.org/toastify-js/-/toastify-js-1.12.0.tgz#package/example/script.css |
| `npm/toastify-js/1.12.0/example/script.js` | web | js | 1,454 | `eac016e956f0b4eb5155512c282276267f88443a240eba12e0f7c16168d91708` | MIT | 1.12.0 | https://registry.npmjs.org/toastify-js/-/toastify-js-1.12.0.tgz#package/example/script.js |
| `npm/toastify-js/1.12.0/index.html` | web | html | 2,511 | `005bc9c6a31ba8fdf5dbba77448587848bb434a864aa4dc74fcb24482eda9aa3` | MIT | 1.12.0 | https://registry.npmjs.org/toastify-js/-/toastify-js-1.12.0.tgz#package/index.html |
| `npm/toastify-js/1.12.0/src/toastify.css` | web | css | 1,560 | `dd168487b6e8ca4141ec79f407deace9c18ee7dcbd50a06f968fb009e3c89fec` | MIT | 1.12.0 | https://registry.npmjs.org/toastify-js/-/toastify-js-1.12.0.tgz#package/src/toastify.css |
| `npm/toastify-js/1.12.0/src/toastify.js` | web | js | 15,130 | `42dd6d2bfdd7153d1a702b2b45e468b7c85eec7426bb1e72938397d9a5db396e` | MIT | 1.12.0 | https://registry.npmjs.org/toastify-js/-/toastify-js-1.12.0.tgz#package/src/toastify.js |

### npm-tone

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tone/15.1.22/build/esm/component/dynamics/Limiter.js` | web | js | 1,851 | `7f7aadd53eb8d5647e7c736d67fc9de37b396466f2e858aba33f86d4965e4451` | MIT | 15.1.22 | https://registry.npmjs.org/tone/-/tone-15.1.22.tgz#package/build/esm/component/dynamics/Limiter.js |
| `npm/tone/15.1.22/build/esm/component/envelope/FrequencyEnvelope.js` | web | js | 2,861 | `bcb3c78ef9ed27bf954876fec98236b73f82501d92b77cf61585d91bac4e6e01` | MIT | 15.1.22 | https://registry.npmjs.org/tone/-/tone-15.1.22.tgz#package/build/esm/component/envelope/FrequencyEnvelope.js |
| `npm/tone/15.1.22/build/esm/source/oscillator/PWMOscillator.js.map` | web | sourcemap | 3,070 | `8ecda997a5b15f60ebcdf5863048506b7e45b475c8e545f0d6726f0abeac2926` | MIT | 15.1.22 | https://registry.npmjs.org/tone/-/tone-15.1.22.tgz#package/build/esm/source/oscillator/PWMOscillator.js.map |

### npm-topojson-client

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/topojson-client/3.1.0/dist/topojson-client.js` | web | js | 14,779 | `9dc9161c138b4102f0b3cd200c29c51c5983742bcf4784a8f4704b38b04eb264` | ISC | 3.1.0 | https://registry.npmjs.org/topojson-client/-/topojson-client-3.1.0.tgz#package/dist/topojson-client.js |
| `npm/topojson-client/3.1.0/dist/topojson-client.min.js` | web | js | 7,169 | `25cd02ae486cc5063e0215a4e4cfb15de83700c87ac48bac4d57dc6aaf3ebb89` | ISC | 3.1.0 | https://registry.npmjs.org/topojson-client/-/topojson-client-3.1.0.tgz#package/dist/topojson-client.min.js |

### npm-tree-sitter-wasms

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-bash.wasm` | web | wasm | 1,400,214 | `807dcdb1380a59befb112ed8fbd3d3872c7fadaf5903a769282b50973b30696d` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-bash.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-cpp.wasm` | web | wasm | 4,662,978 | `f6afdf53bfd6de76557bb7edb624a3a3869e14d9a83b78433f93617ecee42527` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-cpp.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-css.wasm` | web | wasm | 98,133 | `5fc615467b1b98420ed7517e5bf9e1f88468132dd903d842dfb13714f6a1cb0c` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-css.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-dart.wasm` | web | wasm | 984,666 | `7f5364e4256cf7e55efd01dd52421ef2663caa8061b82659b7e4bf61064545ec` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-dart.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-html.wasm` | web | wasm | 18,468 | `11b3405c1543fb012f5ed7f8ee73125076dce8b168301e1e787e4c717da6b456` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-html.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-java.wasm` | web | wasm | 430,239 | `637aac4415fb39a211a4f4292d63c66b5ce9c32fa2cd35464af4f681d91b9a1f` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-java.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-javascript.wasm` | web | wasm | 647,334 | `63812b9e275d26851264734868d27a1656bd44a2ef6eb3e85e6b03728c595ab5` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-javascript.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-json.wasm` | web | wasm | 5,961 | `fdb5219abe058369e16897aaa11eecf47ef4f546752c3ddbac339cdd89e1e667` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-json.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-rescript.wasm` | web | wasm | 677,948 | `ae18d46336768b6c0eea07eb0b003408848766b3b67df1d807b40cbd93017bda` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-rescript.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-ruby.wasm` | web | wasm | 2,106,447 | `93a5022855314cdb45458c7bb026a24a0ebc3a5ff6439e542e881f14dfa13a39` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-ruby.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-scala.wasm` | web | wasm | 215,264 | `160cfbb8ff7220886e99ed9699abceb6d837b4cd28993b9282c7f445a0554abd` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-scala.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-systemrdl.wasm` | web | wasm | 82,495 | `09129542bbea6d19aa33b54f93bae2b41128144970be13ce09af6697146c4527` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-systemrdl.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-tsx.wasm` | web | wasm | 2,411,272 | `6aa3b2c70e76f5d48eafef1093e9c4de383e13f2fdde2f4e9b98a378f6a8f1b6` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-tsx.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-typescript.wasm` | web | wasm | 2,342,690 | `8515404dceed38e1ed86aa34b09fcf3379fff1b4ff9dd3967bcd6d1eb5ac3d8f` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-typescript.wasm |
| `npm/tree-sitter-wasms/0.1.13/out/tree-sitter-zig.wasm` | web | wasm | 690,754 | `59cc4531aa661e2de4c5bc04e4045b6bdd5d2bfa75045cbda5f673102d140eef` | Unlicense | 0.1.13 | https://registry.npmjs.org/tree-sitter-wasms/-/tree-sitter-wasms-0.1.13.tgz#package/out/tree-sitter-zig.wasm |

### npm-tslib

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tslib/2.9.1/CopyrightNotice.txt` | web | text | 822 | `da16ddb65f8ca390998fb99223d0112498b56b45784d00afd77ff8ce1ac4de8b` | 0BSD | 2.9.1 | https://registry.npmjs.org/tslib/-/tslib-2.9.1.tgz#package/CopyrightNotice.txt |
| `npm/tslib/2.9.1/tslib.es6.js` | web | js | 19,710 | `41e3426dec3004b8d683fe1ed78ea82c3504f6426d0b705f62811b918298d865` | 0BSD | 2.9.1 | https://registry.npmjs.org/tslib/-/tslib-2.9.1.tgz#package/tslib.es6.js |
| `npm/tslib/2.9.1/tslib.js` | web | js | 23,913 | `26d4007ca82663612bdef5321614b21865cfe4fc299bd339d3680f5134de550d` | 0BSD | 2.9.1 | https://registry.npmjs.org/tslib/-/tslib-2.9.1.tgz#package/tslib.js |

### npm-tsparticles

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/tsparticles/4.6.0/cjs/bundle.js` | web | js | 1,213 | `4c1bd0653381480ce28afc4550876c4eeaa6ab17ec2a6ce23846329276644723` | MIT | 4.6.0 | https://registry.npmjs.org/tsparticles/-/tsparticles-4.6.0.tgz#package/cjs/bundle.js |
| `npm/tsparticles/4.6.0/cjs/index.lazy.js` | web | js | 2,198 | `a60e538b92df5898dfb6e6a266ba54d515496951bdf181497c69de421fe59d32` | MIT | 4.6.0 | https://registry.npmjs.org/tsparticles/-/tsparticles-4.6.0.tgz#package/cjs/index.lazy.js |
| `npm/tsparticles/4.6.0/report.html` | web | html | 332,864 | `43e2d1803e75c422aa2976fafd03da26ab38c114b3f6eff2bec883a31a530895` | MIT | 4.6.0 | https://registry.npmjs.org/tsparticles/-/tsparticles-4.6.0.tgz#package/report.html |

### npm-turndown

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/turndown/7.2.5/lib/turndown.cjs.js` | web | js | 24,717 | `000a200ee2596d8681c5053955ab67becf99114a45ce005986eaafcdc0fb2e86` | MIT | 7.2.5 | https://registry.npmjs.org/turndown/-/turndown-7.2.5.tgz#package/lib/turndown.cjs.js |
| `npm/turndown/7.2.5/lib/turndown.es.js` | web | js | 24,707 | `9aa33a4b589874a810a4757502255112b54a8dab4af41c04b4ded035e642f7ee` | MIT | 7.2.5 | https://registry.npmjs.org/turndown/-/turndown-7.2.5.tgz#package/lib/turndown.es.js |

### npm-two.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/two.js/0.8.26/build/two.js` | web | js | 560,305 | `380796ecadb331de41db7391bbd3612f3c35d61b69efde19ecd73da9157510e0` | MIT | 0.8.26 | https://registry.npmjs.org/two.js/-/two.js-0.8.26.tgz#package/build/two.js |
| `npm/two.js/0.8.26/build/two.module.js` | web | js | 538,676 | `8cc5fc4dc3288dc5bbeee4c86b630144becbf96ee64a80441be14cd125525739` | MIT | 0.8.26 | https://registry.npmjs.org/two.js/-/two.js-0.8.26.tgz#package/build/two.module.js |

### npm-typed.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/typed.js/3.0.0/dist/typed.cjs` | web | js | 10,476 | `5e7057d9cc715c0ee9d0c3dad68bfae89f3f30e8658e86180167494a8996a485` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/typed.js/-/typed.js-3.0.0.tgz#package/dist/typed.cjs |
| `npm/typed.js/3.0.0/dist/typed.module.js` | web | js | 10,490 | `6d88f222b59b58051e9904571f29169ebaced51d521ebda51bee0b4718c95f47` | GPL-3.0 | 3.0.0 | https://registry.npmjs.org/typed.js/-/typed.js-3.0.0.tgz#package/dist/typed.module.js |

### npm-typescript

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/typescript/7.0.2/dist/ast/clone.d.ts.map` | web | sourcemap | 692 | `84875a418ffb545f7521ab58b227d3c57092b23f8d77f0069587544c781a1be2` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/typescript/-/typescript-7.0.2.tgz#package/dist/ast/clone.d.ts.map |
| `npm/typescript/7.0.2/dist/enums/outerExpressionKinds.js` | web | js | 1,541 | `824746b3ef02f47933fdd6f70fd0218dd140b20cbbeb23e35a8a84000b577457` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/typescript/-/typescript-7.0.2.tgz#package/dist/enums/outerExpressionKinds.js |
| `npm/typescript/7.0.2/dist/enums/scriptTarget.enum.js` | web | js | 939 | `857f909600dab4899500cc1fc266bf0fd92fda871c885440b0cf9c6eba539d16` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/typescript/-/typescript-7.0.2.tgz#package/dist/enums/scriptTarget.enum.js |
| `npm/typescript/7.0.2/vendor/vscode-jsonrpc/lib/common/messageBuffer.js` | web | js | 5,699 | `27beae232413871d20551178d3342ee0bc927e8b05862883c75ce021291f11cc` | Apache-2.0 | 7.0.2 | https://registry.npmjs.org/typescript/-/typescript-7.0.2.tgz#package/vendor/vscode-jsonrpc/lib/common/messageBuffer.js |

### npm-uikit

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/uikit/3.25.33/dist/css/uikit-core.css` | web | css | 380,942 | `e8bde70ad696b5202d87d3469df23ce2d9c4a42988ac9b1e8cfc1bed7be9ea87` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/dist/css/uikit-core.css |
| `npm/uikit/3.25.33/dist/css/uikit-core.min.css` | web | css | 268,152 | `d7741943b3f41da196fa91d1fe26dd30f539602546ad4a78b2ff7d1056e6570b` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/dist/css/uikit-core.min.css |
| `npm/uikit/3.25.33/dist/css/uikit-rtl.min.css` | web | css | 283,945 | `caeb89ddedb35a7c21f31cdad72990e9968bb9bd4b3b27d22cd88c966bdea755` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/dist/css/uikit-rtl.min.css |
| `npm/uikit/3.25.33/dist/js/components/slider-parallax.min.js` | web | js | 9,085 | `63629506c6854f80ebf488ba75532f9d76f3b7c8b6b95d0780f5ea1cc7ae46a9` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/dist/js/components/slider-parallax.min.js |
| `npm/uikit/3.25.33/dist/js/uikit-icons.js` | web | js | 76,071 | `0e6e8634e044a2a3bb1b291ce97da859ccca1add3bb761cddb10de624e18a283` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/dist/js/uikit-icons.js |
| `npm/uikit/3.25.33/src/images/icons/android.svg` | web | svg | 517 | `6227d159fc9d2c15728fcb42a8e97780828ac36d7aaa588e89c6e4c244d756c7` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/src/images/icons/android.svg |
| `npm/uikit/3.25.33/src/images/icons/info.svg` | web | svg | 548 | `2dde0cf5795e627b0056171acc80824d8a6c4ca1b17dcb47bedfd10db4e11af5` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/src/images/icons/info.svg |
| `npm/uikit/3.25.33/src/images/icons/settings.svg` | web | svg | 607 | `06f04ad9b29d1cce763aa97d979a0d499e18402bc9a97846215b0cb39498660c` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/src/images/icons/settings.svg |
| `npm/uikit/3.25.33/src/images/icons/signal.svg` | web | svg | 1,576 | `1d24955298202f1580b78bd147370c6b3e2e8d11ed6ce7e2d90f9348ef1c02d0` | MIT | 3.25.33 | https://registry.npmjs.org/uikit/-/uikit-3.25.33.tgz#package/src/images/icons/signal.svg |

### npm-underscore

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/underscore/1.13.8/cjs/_baseIteratee.js` | web | js | 804 | `de5181ad02ea5d9e7ffdddf3e5b1720a5f4b0f58c98f3135e1b005bd6ab28cc5` | MIT | 1.13.8 | https://registry.npmjs.org/underscore/-/underscore-1.13.8.tgz#package/cjs/_baseIteratee.js |
| `npm/underscore/1.13.8/cjs/isDataView.js` | web | js | 670 | `ed174ba619f0b552d8a961e4f6951b4ce123bd6a4529b3eea26928bc048c2ef9` | MIT | 1.13.8 | https://registry.npmjs.org/underscore/-/underscore-1.13.8.tgz#package/cjs/isDataView.js |
| `npm/underscore/1.13.8/cjs/underscore.js` | web | js | 802 | `5858a979cbaea7714181369e1255b3d51dd564d0fc2fccff46c49dcd52f3d750` | MIT | 1.13.8 | https://registry.npmjs.org/underscore/-/underscore-1.13.8.tgz#package/cjs/underscore.js |
| `npm/underscore/1.13.8/underscore-esm.js.map` | web | sourcemap | 62,822 | `57dc5a07b999700c0e42facbb12ca9bb43595ef09ddc81da9fd5799f7395e4af` | MIT | 1.13.8 | https://registry.npmjs.org/underscore/-/underscore-1.13.8.tgz#package/underscore-esm.js.map |

### npm-unicode-emoji-json

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/unicode-emoji-json/0.9.0/data-by-emoji.json` | web | json | 387,444 | `2ebd44d5c66459b48aadbb34ad21161850da6c9b74036dce9097b2bfad9b2c23` | MIT | 0.9.0 | https://registry.npmjs.org/unicode-emoji-json/-/unicode-emoji-json-0.9.0.tgz#package/data-by-emoji.json |
| `npm/unicode-emoji-json/0.9.0/data-by-group.json` | web | json | 422,110 | `aa1fbede396c174a29af35e9dbb1f5a0e5de9b746c0b5a4bf1652562caf385ee` | MIT | 0.9.0 | https://registry.npmjs.org/unicode-emoji-json/-/unicode-emoji-json-0.9.0.tgz#package/data-by-group.json |
| `npm/unicode-emoji-json/0.9.0/data-ordered-emoji.json` | web | json | 23,224 | `c5f95dabf613be12058d024fcae8985106139e4129a38ebe75029ed5dd8a0408` | MIT | 0.9.0 | https://registry.npmjs.org/unicode-emoji-json/-/unicode-emoji-json-0.9.0.tgz#package/data-ordered-emoji.json |

### npm-uplot

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/uplot/1.6.32/dist/uPlot.esm.js` | web | js | 145,423 | `5dd9b3281aa64b461b42d9945f6adb2649d346502b12281a9ae0d46599a80eba` | MIT | 1.6.32 | https://registry.npmjs.org/uplot/-/uplot-1.6.32.tgz#package/dist/uPlot.esm.js |
| `npm/uplot/1.6.32/dist/uPlot.iife.js` | web | js | 150,232 | `1b71fc5e6b5b572922ed9941ed21d067207c8e5ecac0d35de66fd65d9686e791` | MIT | 1.6.32 | https://registry.npmjs.org/uplot/-/uplot-1.6.32.tgz#package/dist/uPlot.iife.js |
| `npm/uplot/1.6.32/dist/uPlot.min.css` | web | css | 1,857 | `df630c6a8d6f8eeaff264b50f73ce5b114f646ffd9a0bb74f049b0a00135fa04` | MIT | 1.6.32 | https://registry.npmjs.org/uplot/-/uplot-1.6.32.tgz#package/dist/uPlot.min.css |

### npm-us-atlas

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/us-atlas/3.0.1/counties-10m.json` | web | json | 842,143 | `145aaf5d1433352a6a1d8e86b5f149c7c653f9171baf14aaf75ee66575def1b0` | ISC | 3.0.1 | https://registry.npmjs.org/us-atlas/-/us-atlas-3.0.1.tgz#package/counties-10m.json |
| `npm/us-atlas/3.0.1/counties-albers-10m.json` | web | json | 795,405 | `a674dfa31b625e92635f32684a61ae135b05a91507f17f2d5164833237fecf46` | ISC | 3.0.1 | https://registry.npmjs.org/us-atlas/-/us-atlas-3.0.1.tgz#package/counties-albers-10m.json |
| `npm/us-atlas/3.0.1/nation-10m.json` | web | json | 80,238 | `8ca8af2285b3c25268850d49adbe15de186d388dd20340ccbac72f83e35b6fe8` | ISC | 3.0.1 | https://registry.npmjs.org/us-atlas/-/us-atlas-3.0.1.tgz#package/nation-10m.json |
| `npm/us-atlas/3.0.1/nation-albers-10m.json` | web | json | 49,880 | `11a53d19ce7514a98780eea17dca6bc07dd64a3c294d4214cf773832d7eeea59` | ISC | 3.0.1 | https://registry.npmjs.org/us-atlas/-/us-atlas-3.0.1.tgz#package/nation-albers-10m.json |

### npm-uuid

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/uuid/14.0.3/dist/v1.js` | web | js | 2,776 | `d9b4e9be4baa72c35dcabe41be85dec482db18592278f5acc96b38d277be1e5d` | MIT | 14.0.3 | https://registry.npmjs.org/uuid/-/uuid-14.0.3.tgz#package/dist/v1.js |
| `npm/uuid/14.0.3/dist/v4.js` | web | js | 926 | `eb4b917bb2bfcb3e723fedf3c5d0256b83578a9285e85ebf4c60caa953aa3d39` | MIT | 14.0.3 | https://registry.npmjs.org/uuid/-/uuid-14.0.3.tgz#package/dist/v4.js |

### npm-validator

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/validator/13.15.35/es/lib/isIBAN.js` | web | js | 6,455 | `7744526902ba0a8b7921d5da4150a25115e87edabe8d4a8ad774a40aec0788e5` | MIT | 13.15.35 | https://registry.npmjs.org/validator/-/validator-13.15.35.tgz#package/es/lib/isIBAN.js |
| `npm/validator/13.15.35/lib/isBase58.js` | web | js | 562 | `2c39ddd3568cb770b3722ffd4d83d2ae85d2264acfe1f398602d5ca1dde3faad` | MIT | 13.15.35 | https://registry.npmjs.org/validator/-/validator-13.15.35.tgz#package/lib/isBase58.js |

### npm-valtio

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/valtio/2.3.2/esm/vanilla.mjs` | web | js | 9,007 | `a0cb3a68d03d20e04605cb8c15ea98e2be1fd6714920cae112a0368c638fa76b` | MIT | 2.3.2 | https://registry.npmjs.org/valtio/-/valtio-2.3.2.tgz#package/esm/vanilla.mjs |
| `npm/valtio/2.3.2/esm/vanilla/utils.mjs` | web | js | 17,381 | `4ab4148ad75434f217d379a50dd973bf845140c244841d65587ff907a5495557` | MIT | 2.3.2 | https://registry.npmjs.org/valtio/-/valtio-2.3.2.tgz#package/esm/vanilla/utils.mjs |

### npm-vega

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vega/6.4.2/build/vega-schema.json` | web | json | 420,062 | `6fc0d0a574b26ebf650e94c6b25b60ef35a7bdc1f73f572ed74cfa7392901651` | BSD-3-Clause | 6.4.2 | https://registry.npmjs.org/vega/-/vega-6.4.2.tgz#package/build/vega-schema.json |
| `npm/vega/6.4.2/build/vega.js` | web | js | 1,412,921 | `578a401adcfcc901f3d2aab807d7536498f212048ac9675ecc1b7fdc68ab9dc1` | BSD-3-Clause | 6.4.2 | https://registry.npmjs.org/vega/-/vega-6.4.2.tgz#package/build/vega.js |
| `npm/vega/6.4.2/build/vega.min.js` | web | js | 520,846 | `6852e423775065a4c1c71d11345e455eaeda4a7b7b9f59d1764e5984504ed5f3` | BSD-3-Clause | 6.4.2 | https://registry.npmjs.org/vega/-/vega-6.4.2.tgz#package/build/vega.min.js |

### npm-vega-embed

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vega-embed/7.5.0/build/embed.js` | web | js | 111,619 | `dc94ccb663e44bf31107eca37fd74ab050169b2129bae17a279b004aca1f89f8` | BSD-3-Clause | 7.5.0 | https://registry.npmjs.org/vega-embed/-/vega-embed-7.5.0.tgz#package/build/embed.js |
| `npm/vega-embed/7.5.0/build/vega-embed.min.js` | web | js | 67,111 | `e538a3555ac7481a8ece148524edc28928392021defe73a27933295066e1fe2b` | BSD-3-Clause | 7.5.0 | https://registry.npmjs.org/vega-embed/-/vega-embed-7.5.0.tgz#package/build/vega-embed.min.js |

### npm-vega-lite

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vega-lite/6.5.0/build/index.js` | web | js | 770,452 | `2bc9fb5d80f2593820ebba65b6a56f1a507112a7881df5e1ac6ac1dc1bcc8033` | BSD-3-Clause | 6.5.0 | https://registry.npmjs.org/vega-lite/-/vega-lite-6.5.0.tgz#package/build/index.js |
| `npm/vega-lite/6.5.0/build/vega-lite-schema.json` | web | json | 1,913,555 | `86a215814e105262c19c986703d5dd1cb7ef476d6b710d717085071e1d83ebba` | BSD-3-Clause | 6.5.0 | https://registry.npmjs.org/vega-lite/-/vega-lite-6.5.0.tgz#package/build/vega-lite-schema.json |
| `npm/vega-lite/6.5.0/build/vega-lite.min.js` | web | js | 257,954 | `83e215e84e308ee8688fa6503ba0f1cf8a3c05c0d61df2841a0b92bf86809e00` | BSD-3-Clause | 6.5.0 | https://registry.npmjs.org/vega-lite/-/vega-lite-6.5.0.tgz#package/build/vega-lite.min.js |

### npm-video.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/video.js/10.9.0/dist/default/errors/codes.js` | web | js | 1,260 | `5b4ea720e906f1cd23fd0d3ee7a9133dc4c6f92abc2e859c43eeef2321e48bcb` | Apache-2.0 | 10.9.0 | https://registry.npmjs.org/video.js/-/video.js-10.9.0.tgz#package/dist/default/errors/codes.js |
| `npm/video.js/10.9.0/dist/default/videojs.js` | web | js | 2,205 | `d260e4e9543af8e2976a885df65e56f32bb53ab2eae9d91c774747a74e9c303a` | Apache-2.0 | 10.9.0 | https://registry.npmjs.org/video.js/-/video.js-10.9.0.tgz#package/dist/default/videojs.js |
| `npm/video.js/10.9.0/dist/dev/errors/codes.js` | web | js | 1,294 | `679c2d4ae1a53405d2ab686e33d2cb0529c44890c8387e43a73b6f7b7d38018a` | Apache-2.0 | 10.9.0 | https://registry.npmjs.org/video.js/-/video.js-10.9.0.tgz#package/dist/dev/errors/codes.js |
| `npm/video.js/10.9.0/dist/dev/errors/codes.js.map` | web | sourcemap | 2,072 | `b32641ad1ce343c51ea01d236a3571532deb2588dead5cc5077a0e8d8d13e9ad` | Apache-2.0 | 10.9.0 | https://registry.npmjs.org/video.js/-/video.js-10.9.0.tgz#package/dist/dev/errors/codes.js.map |
| `npm/video.js/10.9.0/dist/dev/videojs.d.ts` | web | source | 2,673 | `7775d25174114f546faeaabd82d6a0f6a0b8a12041b66728b430b4aed9a56f6b` | Apache-2.0 | 10.9.0 | https://registry.npmjs.org/video.js/-/video.js-10.9.0.tgz#package/dist/dev/videojs.d.ts |

### npm-vis-network

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vis-network/10.1.7/dist/dist/vis-network.css` | web | css | 225,634 | `2aa029043b3d18a5f569d57376bfcaf35e89ae1d7a6c15603c527607d8bbd5d6` | (Apache-2.0 OR MIT) | 10.1.7 | https://registry.npmjs.org/vis-network/-/vis-network-10.1.7.tgz#package/dist/dist/vis-network.css |
| `npm/vis-network/10.1.7/dist/dist/vis-network.min.css` | web | css | 220,163 | `2e82d445ad5878ea881652470ce632601f8f55f1b99e6ebecdff8614600e6d0e` | (Apache-2.0 OR MIT) | 10.1.7 | https://registry.npmjs.org/vis-network/-/vis-network-10.1.7.tgz#package/dist/dist/vis-network.min.css |
| `npm/vis-network/10.1.7/dist/types/network/modules/components/edges/util/bezier-edge-base.d.ts.map` | web | sourcemap | 1,021 | `24b33376398abc956e3ede24f4e36f09243756ff6242ad00ca9ee3c2816c233e` | (Apache-2.0 OR MIT) | 10.1.7 | https://registry.npmjs.org/vis-network/-/vis-network-10.1.7.tgz#package/dist/types/network/modules/components/edges/util/bezier-edge-base.d.ts.map |
| `npm/vis-network/10.1.7/dist/vis-network.mjs` | web | js | 1,325,990 | `5ff7532a5888863b1d257da5cb71ae0d6eafba71a67f5782433cadcd586753ce` | (Apache-2.0 OR MIT) | 10.1.7 | https://registry.npmjs.org/vis-network/-/vis-network-10.1.7.tgz#package/dist/vis-network.mjs |
| `npm/vis-network/10.1.7/esnext/esm/vis-network.min.js` | web | js | 259,957 | `72254841cdc50524865c77f2699a0c6bdd04be9fc1d102f72d27f337c18b120b` | (Apache-2.0 OR MIT) | 10.1.7 | https://registry.npmjs.org/vis-network/-/vis-network-10.1.7.tgz#package/esnext/esm/vis-network.min.js |
| `npm/vis-network/10.1.7/styles/vis-network.min.css` | web | css | 220,211 | `a074f8f4c748b7ccb375a2ae58d2de1881b25a26d0e419a9e750e7d860ad18e2` | (Apache-2.0 OR MIT) | 10.1.7 | https://registry.npmjs.org/vis-network/-/vis-network-10.1.7.tgz#package/styles/vis-network.min.css |

### npm-vis-timeline

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vis-timeline/8.6.0/dist/vis-timeline-graph2d.css` | web | css | 26,066 | `c59b69abdd0e298d975163cacec16f316ea27889f0d8ba5c676203a4413afe13` | (Apache-2.0 OR MIT) | 8.6.0 | https://registry.npmjs.org/vis-timeline/-/vis-timeline-8.6.0.tgz#package/dist/vis-timeline-graph2d.css |
| `npm/vis-timeline/8.6.0/dist/vis-timeline-graph2d.min.css` | web | css | 19,780 | `43689b3d6a6342da896e7ea9d78873d8d370d7b9805850f7e9508e918dde5a8a` | (Apache-2.0 OR MIT) | 8.6.0 | https://registry.npmjs.org/vis-timeline/-/vis-timeline-8.6.0.tgz#package/dist/vis-timeline-graph2d.min.css |
| `npm/vis-timeline/8.6.0/dist/vis-timeline-graph2d.min.js` | web | js | 535,198 | `a889bcb112ed9559b114eeb3b3b813f91f2dfca8163be5280feafb3298eead08` | (Apache-2.0 OR MIT) | 8.6.0 | https://registry.npmjs.org/vis-timeline/-/vis-timeline-8.6.0.tgz#package/dist/vis-timeline-graph2d.min.js |
| `npm/vis-timeline/8.6.0/peer/esm/vis-timeline-graph2d.min.js` | web | js | 427,925 | `0c3bf75768c268a73ffb5639864f55ba54ac0c033a37bfe9efb947117eae967d` | (Apache-2.0 OR MIT) | 8.6.0 | https://registry.npmjs.org/vis-timeline/-/vis-timeline-8.6.0.tgz#package/peer/esm/vis-timeline-graph2d.min.js |
| `npm/vis-timeline/8.6.0/standalone/esm/vis-timeline-graph2d.mjs.map` | web | sourcemap | 2,776,842 | `50335e882e4f1c38e51845993fe4fb7246d6c193344a9312aede660367ee98ad` | (Apache-2.0 OR MIT) | 8.6.0 | https://registry.npmjs.org/vis-timeline/-/vis-timeline-8.6.0.tgz#package/standalone/esm/vis-timeline-graph2d.mjs.map |
| `npm/vis-timeline/8.6.0/styles/vis-timeline-graph2d.min.css` | web | css | 19,837 | `67273f3f1bfc5fee585494e8b8818d7cad98c229737488bc56f140547badc1f5` | (Apache-2.0 OR MIT) | 8.6.0 | https://registry.npmjs.org/vis-timeline/-/vis-timeline-8.6.0.tgz#package/styles/vis-timeline-graph2d.min.css |

### npm-vscode-oniguruma

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vscode-oniguruma/2.0.1/release/main.js` | web | js | 20,469 | `d49f2bfcbffca8732aac82fb84db5aab2521bcf0acb612f27454dc75cab85b82` | MIT | 2.0.1 | https://registry.npmjs.org/vscode-oniguruma/-/vscode-oniguruma-2.0.1.tgz#package/release/main.js |
| `npm/vscode-oniguruma/2.0.1/release/onig.wasm` | web | wasm | 473,151 | `76ebc1f0d87b2e7449a45ff3cd1a1546a9f05f54bdac44ee03e8a2b8348897be` | MIT | 2.0.1 | https://registry.npmjs.org/vscode-oniguruma/-/vscode-oniguruma-2.0.1.tgz#package/release/onig.wasm |

### npm-vue

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vue/3.5.47/dist/vue.cjs.js` | web | js | 2,296 | `afbce4a291705d989df6429344bf8e5b55a8bf61f54b24865c2c7ea81411ebd0` | MIT | 3.5.47 | https://registry.npmjs.org/vue/-/vue-3.5.47.tgz#package/dist/vue.cjs.js |
| `npm/vue/3.5.47/dist/vue.esm-browser.js` | web | js | 581,284 | `ff16c928dae5fc003075fcbb43cf733dcff5efd5bca637f7c6eb37f546254d60` | MIT | 3.5.47 | https://registry.npmjs.org/vue/-/vue-3.5.47.tgz#package/dist/vue.esm-browser.js |
| `npm/vue/3.5.47/dist/vue.global.prod.js` | web | js | 174,794 | `1b419f3d6630a59dedf1151e1f391cdb368fbf54eb1e0d6fac6a7261e948e96f` | MIT | 3.5.47 | https://registry.npmjs.org/vue/-/vue-3.5.47.tgz#package/dist/vue.global.prod.js |
| `npm/vue/3.5.47/jsx-runtime/index.d.ts` | web | source | 848 | `318d19118bf6bf8d088441c948990f53cafc79ed581b78f3d41a0f7a3f5f145c` | MIT | 3.5.47 | https://registry.npmjs.org/vue/-/vue-3.5.47.tgz#package/jsx-runtime/index.d.ts |

### npm-vue-router

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vue-router/5.7.1/dist/options-4b769866.d.mts` | web | source | 111,082 | `64b69cca36d8016790ac1df8678efc9a898a4a35470dc01f721a012f475c165a` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/dist/options-4b769866.d.mts |
| `npm/vue-router/5.7.1/dist/unplugin/index.cjs` | web | js | 1,372 | `e2188adf6fef22346a6fa20fed07653bad9674d7eb7bddea3925325445a173d2` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/dist/unplugin/index.cjs |
| `npm/vue-router/5.7.1/dist/vue-router.cjs` | web | js | 126,125 | `b3ffc6ebfbb6b57a66eb8297fd15fd4b455edae9587867c11f9f14a531c4892c` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/dist/vue-router.cjs |
| `npm/vue-router/5.7.1/dist/vue-router.global.js` | web | js | 120,679 | `96231112f1eaf4d6bd8d6490efe939daca2b5b25e4c61814acba42c044a2f909` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/dist/vue-router.global.js |
| `npm/vue-router/5.7.1/route.schema.json` | web | json | 699 | `2cedb4104050d881bcc0af9015c4b674883dbac5807a62fbb082cbeeb9ced3a3` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/route.schema.json |
| `npm/vue-router/5.7.1/vetur/attributes.json` | web | json | 1,847 | `57961d463bfacc1006bd816b25a7b29ffa5a7879875064d78abbc8c54de59824` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/vetur/attributes.json |
| `npm/vue-router/5.7.1/vetur/tags.json` | web | json | 679 | `9167820a9f12f3a0679acbbb3bae91d5e1b4fed7b65843b3378c72da7f963cc7` | MIT | 5.7.1 | https://registry.npmjs.org/vue-router/-/vue-router-5.7.1.tgz#package/vetur/tags.json |

### npm-vuetify

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vuetify/4.4.0/dist/json/attributes.json` | web | json | 992,617 | `00af06c93cf5c0e79fd7b023d77f4ee2a2d920bf68f15f35983390718d958572` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/dist/json/attributes.json |
| `npm/vuetify/4.4.0/dist/json/importMap.json` | web | json | 19,388 | `5a9ca967147012e2fec84865edee9661e324471ecabb0f942620b8a27ab2d60f` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/dist/json/importMap.json |
| `npm/vuetify/4.4.0/dist/json/tags.json` | web | json | 110,580 | `1fbfc47b0f46c8394be27a5f9a42327038d170b7e0580173ea16035020f87e5a` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/dist/json/tags.json |
| `npm/vuetify/4.4.0/dist/json/web-types.json` | web | json | 2,969,319 | `9f8495de4df31e19a603f8d1d9b5c552df8903002c859611ac76ffc22dc60469` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/dist/json/web-types.json |
| `npm/vuetify/4.4.0/lib/components/VProgressLinear/waves.js` | web | js | 1,837 | `2ad3339a9d0c3485fe586a28e59241816aa948bfec22733d35902e26e958125a` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/lib/components/VProgressLinear/waves.js |
| `npm/vuetify/4.4.0/lib/components/VStepper/VStepper.css` | web | css | 1,924 | `b4f7078927b4c17902c77192a06b822abb7d56475686f5dfd4a835c56aa1c07d` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/lib/components/VStepper/VStepper.css |
| `npm/vuetify/4.4.0/lib/components/VSwitch/VSwitch.css` | web | css | 11,428 | `fd65cb376172c7ab4592e078ffd360a447df00921f903937501c323cc2ea6f9b` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/lib/components/VSwitch/VSwitch.css |
| `npm/vuetify/4.4.0/lib/components/VVideo/VVideo.css` | web | css | 4,875 | `7a89a185ac8571a048761844403346ed025169388b4ab58c36ed03a707ee3870` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/lib/components/VVideo/VVideo.css |
| `npm/vuetify/4.4.0/lib/locale/sr-Cyrl.js` | web | js | 6,993 | `5c015cfd27e18f47cad62e5e86bfd676154ca56290d41c653a35cd50281f1943` | MIT | 4.4.0 | https://registry.npmjs.org/vuetify/-/vuetify-4.4.0.tgz#package/lib/locale/sr-Cyrl.js |

### npm-vuex

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/vuex/4.1.0/dist/vuex.cjs.js` | web | js | 43,941 | `9992c4f6be2d3cbc6ca8d291e78252bba702b2400adb8311e1631c117dc45069` | MIT | 4.1.0 | https://registry.npmjs.org/vuex/-/vuex-4.1.0.tgz#package/dist/vuex.cjs.js |
| `npm/vuex/4.1.0/dist/vuex.esm-browser.js` | web | js | 42,747 | `7a59be66156f309d3ebe2bb3c5224591f7e46e253b08dbc44840ce1168931194` | MIT | 4.1.0 | https://registry.npmjs.org/vuex/-/vuex-4.1.0.tgz#package/dist/vuex.esm-browser.js |
| `npm/vuex/4.1.0/dist/vuex.global.js` | web | js | 45,907 | `a643dcac86efa61d168a3675e91db616f40c76a558da5661b9b4f5643ff864e5` | MIT | 4.1.0 | https://registry.npmjs.org/vuex/-/vuex-4.1.0.tgz#package/dist/vuex.global.js |
| `npm/vuex/4.1.0/types/helpers.d.ts` | web | source | 2,951 | `326f97f48d4e3ded9a4d4a19e60f6e065934b118ba7a9d4ab0b9ac264f19e623` | MIT | 4.1.0 | https://registry.npmjs.org/vuex/-/vuex-4.1.0.tgz#package/types/helpers.d.ts |

### npm-wabt

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/wabt/1.0.39/index.js` | web | js | 690,700 | `cecf06ab5c65c3b7c05bafe601bbba61a45e4939889c5c51351e8817ac06f48d` | Apache-2.0 | 1.0.39 | https://registry.npmjs.org/wabt/-/wabt-1.0.39.tgz#package/index.js |

### npm-wasm-feature-detect

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/wasm-feature-detect/1.10.1/dist/esm/index.js` | web | js | 3,655 | `7c19797ce38b9f2c85317143497c1aab83095d7f58e7a0c04df608887b9159ce` | Apache-2.0 | 1.10.1 | https://registry.npmjs.org/wasm-feature-detect/-/wasm-feature-detect-1.10.1.tgz#package/dist/esm/index.js |
| `npm/wasm-feature-detect/1.10.1/dist/umd/index.js` | web | js | 3,893 | `d688979e97927d842e77ae79c07859a00f1fc5eea315314e4f0e0d9011003bb3` | Apache-2.0 | 1.10.1 | https://registry.npmjs.org/wasm-feature-detect/-/wasm-feature-detect-1.10.1.tgz#package/dist/umd/index.js |

### npm-wasm-vips

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/wasm-vips/0.0.20/lib/vips-heif.wasm` | web | wasm | 3,572,049 | `4fec007c584a40b2960217a8ebd0242c470ecf34209d1e312b454ed1b3a52ad3` | MIT | 0.0.20 | https://registry.npmjs.org/wasm-vips/-/wasm-vips-0.0.20.tgz#package/lib/vips-heif.wasm |
| `npm/wasm-vips/0.0.20/lib/vips-jxl.wasm` | web | wasm | 1,762,450 | `4f90280eae1125ab2d0d6758829f5b8ab251c0a8c53eabd7cbc5d88d84e19151` | MIT | 0.0.20 | https://registry.npmjs.org/wasm-vips/-/wasm-vips-0.0.20.tgz#package/lib/vips-jxl.wasm |
| `npm/wasm-vips/0.0.20/lib/vips-node.mjs` | web | js | 99,578 | `babae4e9fd276491aa46a56c50a69396bde1053e16ab9ae6051ae5dd73bccf4a` | MIT | 0.0.20 | https://registry.npmjs.org/wasm-vips/-/wasm-vips-0.0.20.tgz#package/lib/vips-node.mjs |
| `npm/wasm-vips/0.0.20/lib/vips-resvg.wasm` | web | wasm | 1,193,277 | `5aeb905604eb855492b04794019c2956549a07fad2721690b7740735bca4fa67` | MIT | 0.0.20 | https://registry.npmjs.org/wasm-vips/-/wasm-vips-0.0.20.tgz#package/lib/vips-resvg.wasm |
| `npm/wasm-vips/0.0.20/lib/vips.js` | web | js | 96,215 | `13b18e4a6416df095bbc26e2b5a0a0f5f1eb4e2ef1035a46730aee1691302d89` | MIT | 0.0.20 | https://registry.npmjs.org/wasm-vips/-/wasm-vips-0.0.20.tgz#package/lib/vips.js |
| `npm/wasm-vips/0.0.20/lib/vips.wasm` | web | wasm | 4,932,574 | `a057b101e3f3796146fb7bcacb63903d3b42dc783d187deeaecdca2dfc9b4349` | MIT | 0.0.20 | https://registry.npmjs.org/wasm-vips/-/wasm-vips-0.0.20.tgz#package/lib/vips.wasm |

### npm-water.css

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/water.css/2.1.1/out/dark.min.css` | web | css | 9,995 | `143f43e9b74155943810e2ea24213460db431e5d8127bd60282a133460675c24` | MIT | 2.1.1 | https://registry.npmjs.org/water.css/-/water.css-2.1.1.tgz#package/out/dark.min.css |
| `npm/water.css/2.1.1/out/water.css` | web | css | 32,368 | `47073611dda0977c57c95d5bbda291084a589e5c7af197fa4d09822657249a0e` | MIT | 2.1.1 | https://registry.npmjs.org/water.css/-/water.css-2.1.1.tgz#package/out/water.css |
| `npm/water.css/2.1.1/out/water.min.css` | web | css | 22,668 | `4124fdd16cf3e0f12be4a95c95068e0ac8dcd34153c9ff3a5ab8f8d68a99078c` | MIT | 2.1.1 | https://registry.npmjs.org/water.css/-/water.css-2.1.1.tgz#package/out/water.min.css |

### npm-wavesurfer.js

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/wavesurfer.js/8.1.2/dist/plugins/minimap.esm.js` | web | js | 57,353 | `b23a564035f3095284c6dd278783947edf6f172d00266068d74db73e231b24cd` | BSD-3-Clause | 8.1.2 | https://registry.npmjs.org/wavesurfer.js/-/wavesurfer.js-8.1.2.tgz#package/dist/plugins/minimap.esm.js |
| `npm/wavesurfer.js/8.1.2/dist/renderer.js` | web | js | 40,912 | `ef5c5e0a2719d5d7e70a30b8391ebcf39992923c45a5b1c3d63c5e06ee6dcd41` | BSD-3-Clause | 8.1.2 | https://registry.npmjs.org/wavesurfer.js/-/wavesurfer.js-8.1.2.tgz#package/dist/renderer.js |

### npm-web-tree-sitter

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/web-tree-sitter/0.27.2/debug/web-tree-sitter.cjs` | web | js | 218,381 | `63e4dcc044d1d5cf6ee1cb7059323dbdadcdc3aeb3a41640e0e2f03bb90c1fb8` | MIT | 0.27.2 | https://registry.npmjs.org/web-tree-sitter/-/web-tree-sitter-0.27.2.tgz#package/debug/web-tree-sitter.cjs |
| `npm/web-tree-sitter/0.27.2/debug/web-tree-sitter.wasm` | web | wasm | 841,945 | `7d05323bc5229339f0db9b45eda22b903a529cbd970ec45419b554915c7c0869` | MIT | 0.27.2 | https://registry.npmjs.org/web-tree-sitter/-/web-tree-sitter-0.27.2.tgz#package/debug/web-tree-sitter.wasm |
| `npm/web-tree-sitter/0.27.2/web-tree-sitter.cjs` | web | js | 167,510 | `63dfddbe48b8063e660fd9448c21f1604a021de7e8cb610ca357ecad7e3fc248` | MIT | 0.27.2 | https://registry.npmjs.org/web-tree-sitter/-/web-tree-sitter-0.27.2.tgz#package/web-tree-sitter.cjs |
| `npm/web-tree-sitter/0.27.2/web-tree-sitter.wasm` | web | wasm | 210,688 | `488beeff7adb7fd7e21e97cc29a43dc6d031977755eda892d6d96c7f456cfdec` | MIT | 0.27.2 | https://registry.npmjs.org/web-tree-sitter/-/web-tree-sitter-0.27.2.tgz#package/web-tree-sitter.wasm |

### npm-web-vitals

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/web-vitals/6.2.3/dist/modules/attribution/onFCP.js.map` | web | sourcemap | 2,124 | `2607e3cef96d0fcda2650612ef72a1dd968295d7aeb183933b51aa195a28a73c` | Apache-2.0 | 6.2.3 | https://registry.npmjs.org/web-vitals/-/web-vitals-6.2.3.tgz#package/dist/modules/attribution/onFCP.js.map |
| `npm/web-vitals/6.2.3/dist/modules/lib/getNavigationEntry.js` | web | js | 1,411 | `2bf3d9fe067c4752357738e6b594976f3b42b4582cc06ff6bab2e8aa88db5ecd` | Apache-2.0 | 6.2.3 | https://registry.npmjs.org/web-vitals/-/web-vitals-6.2.3.tgz#package/dist/modules/lib/getNavigationEntry.js |
| `npm/web-vitals/6.2.3/dist/modules/types/ttfb.js` | web | js | 638 | `40418ea067c3f88c7418db153b9cc4c8b9ef6786b52eba68a692c04b77c280c4` | Apache-2.0 | 6.2.3 | https://registry.npmjs.org/web-vitals/-/web-vitals-6.2.3.tgz#package/dist/modules/types/ttfb.js |

### npm-webtorrent

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/webtorrent/3.0.21/dist/sw.min.js.map` | web | sourcemap | 4,781 | `821b253483008fe4946285888afb96317fd28f994837f5b51acfc0ac1939dac1` | MIT | 3.0.21 | https://registry.npmjs.org/webtorrent/-/webtorrent-3.0.21.tgz#package/dist/sw.min.js.map |
| `npm/webtorrent/3.0.21/lib/peer.js` | web | js | 10,485 | `1db5101dc482ea97155944e251f66c8a4e660b49d6a3caa0a6a7685e83392c79` | MIT | 3.0.21 | https://registry.npmjs.org/webtorrent/-/webtorrent-3.0.21.tgz#package/lib/peer.js |
| `npm/webtorrent/3.0.21/lib/server.js` | web | js | 12,759 | `cd3497ad25c10fcb76bbe3045111281b890590e9cbb09fd8f3d1d83173ce1412` | MIT | 3.0.21 | https://registry.npmjs.org/webtorrent/-/webtorrent-3.0.21.tgz#package/lib/server.js |

### npm-whatwg-fetch

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/whatwg-fetch/3.6.20/dist/fetch.umd.js` | web | js | 19,815 | `8c006dece7b95b63787c3ae297593c6bad9386cb8054697d18104177a5f52c87` | MIT | 3.6.20 | https://registry.npmjs.org/whatwg-fetch/-/whatwg-fetch-3.6.20.tgz#package/dist/fetch.umd.js |
| `npm/whatwg-fetch/3.6.20/fetch.js` | web | js | 18,007 | `5edbcbfbde9540d067d6bbbc9f2747afc4e6323b2a5d38eeaf394bc7261c5447` | MIT | 3.6.20 | https://registry.npmjs.org/whatwg-fetch/-/whatwg-fetch-3.6.20.tgz#package/fetch.js |

### npm-workbox-core

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/workbox-core/7.4.1/build/workbox-core.dev.js` | web | js | 37,847 | `b8b7e4daa5543471fef04f2aa0e3647932001d2fb4ae113503a1d8944577a806` | MIT | 7.4.1 | https://registry.npmjs.org/workbox-core/-/workbox-core-7.4.1.tgz#package/build/workbox-core.dev.js |
| `npm/workbox-core/7.4.1/build/workbox-core.dev.js.map` | web | sourcemap | 66,658 | `6b1bf2183b50c9608d949a56e13beb66c85c65d9382a1a38a3712825f046aa62` | MIT | 7.4.1 | https://registry.npmjs.org/workbox-core/-/workbox-core-7.4.1.tgz#package/build/workbox-core.dev.js.map |
| `npm/workbox-core/7.4.1/build/workbox-core.prod.js` | web | js | 3,126 | `e5fe645c1c2019c0e32b5a863a03b484db2311d17df443704c025babc0bb1f4f` | MIT | 7.4.1 | https://registry.npmjs.org/workbox-core/-/workbox-core-7.4.1.tgz#package/build/workbox-core.prod.js |

### npm-workbox-sw

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/workbox-sw/7.4.1/build/workbox-sw.js` | web | js | 1,345 | `a6e365b56c060e7cfb7f38bd4eaea77859ca1f20a632631af4dc72a42ccdb466` | MIT | 7.4.1 | https://registry.npmjs.org/workbox-sw/-/workbox-sw-7.4.1.tgz#package/build/workbox-sw.js |
| `npm/workbox-sw/7.4.1/build/workbox-sw.js.map` | web | sourcemap | 8,264 | `d82273ce70151f44258a92500451e74d6247cf6ae660e56ba4bf80c13b6510db` | MIT | 7.4.1 | https://registry.npmjs.org/workbox-sw/-/workbox-sw-7.4.1.tgz#package/build/workbox-sw.js.map |
| `npm/workbox-sw/7.4.1/controllers/WorkboxSW.mjs` | web | js | 5,625 | `3b3669b1486330a32a568e40ae5d4523f0ff90da95311645ca12a33d0e3a91f2` | MIT | 7.4.1 | https://registry.npmjs.org/workbox-sw/-/workbox-sw-7.4.1.tgz#package/controllers/WorkboxSW.mjs |

### npm-world-atlas

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/world-atlas/2.0.2/countries-110m.json` | web | json | 107,761 | `2516c915867c7baf18ddec727aec46c315541a07cfb3d79a6559b05d5e94eee8` | ISC | 2.0.2 | https://registry.npmjs.org/world-atlas/-/world-atlas-2.0.2.tgz#package/countries-110m.json |
| `npm/world-atlas/2.0.2/land-10m.json` | web | json | 3,086,715 | `9b9f584709c119d63fbadf484ce425260497697b7166be7a2fe360e8c0b171a8` | ISC | 2.0.2 | https://registry.npmjs.org/world-atlas/-/world-atlas-2.0.2.tgz#package/land-10m.json |
| `npm/world-atlas/2.0.2/land-110m.json` | web | json | 55,207 | `ead5f68119c49a9250902e7da303bcb209341bbb8fefe7369a439b48b704658a` | ISC | 2.0.2 | https://registry.npmjs.org/world-atlas/-/world-atlas-2.0.2.tgz#package/land-110m.json |
| `npm/world-atlas/2.0.2/land-50m.json` | web | json | 545,534 | `619477ff690c086885e45cb91707d783805561bd75ae8e437b7d4694b0204e0f` | ISC | 2.0.2 | https://registry.npmjs.org/world-atlas/-/world-atlas-2.0.2.tgz#package/land-50m.json |

### npm-xlsx

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/xlsx/0.18.5/dist/xlsx.core.min.map` | web | sourcemap | 679,438 | `049708d2b2f2b5683761d8b27f4a07b672981e740b0d0b82329fbecc57542672` | Apache-2.0 | 0.18.5 | https://registry.npmjs.org/xlsx/-/xlsx-0.18.5.tgz#package/dist/xlsx.core.min.map |
| `npm/xlsx/0.18.5/dist/xlsx.extendscript.js` | web | js | 842,998 | `0c5aa86d97dc5216e8f47bfd65e3ff695c676da22091fa15124536c061e430d3` | Apache-2.0 | 0.18.5 | https://registry.npmjs.org/xlsx/-/xlsx-0.18.5.tgz#package/dist/xlsx.extendscript.js |
| `npm/xlsx/0.18.5/dist/xlsx.zahl.js` | web | js | 52,828 | `b1b0c61fb9dc2811ff8e566322d6843456f0ba548d11af615776e036d1e7531e` | Apache-2.0 | 0.18.5 | https://registry.npmjs.org/xlsx/-/xlsx-0.18.5.tgz#package/dist/xlsx.zahl.js |

### npm-xstate

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/xstate/5.33.5/dist/StateMachine-bb15559f.development.cjs.js` | web | js | 19,244 | `d248e948078ec85b1bc876512a4d16b9f9fc9200555c5ed9f4e1749ba262663f` | MIT | 5.33.5 | https://registry.npmjs.org/xstate/-/xstate-5.33.5.tgz#package/dist/StateMachine-bb15559f.development.cjs.js |
| `npm/xstate/5.33.5/dist/xstate-dev.development.esm.js` | web | js | 1,109 | `fb0cb0a70707f7776cfe9dcd69c04394f990fb0d4604276e986adbd8158f3e2b` | MIT | 5.33.5 | https://registry.npmjs.org/xstate/-/xstate-5.33.5.tgz#package/dist/xstate-dev.development.esm.js |

### npm-yoga-wasm-web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/yoga-wasm-web/0.3.3/dist/browser.js` | web | js | 1,728 | `d7b03127d0585d463b0556fd129ae6434431f7a3fe8ea3236e9156b90b790c56` | MIT | 0.3.3 | https://registry.npmjs.org/yoga-wasm-web/-/yoga-wasm-web-0.3.3.tgz#package/dist/browser.js |
| `npm/yoga-wasm-web/0.3.3/dist/index.js` | web | js | 24,595 | `08ea82ed962bb761a8cfe517c26090718f50bc4d2021a13413362bd4ff917856` | MIT | 0.3.3 | https://registry.npmjs.org/yoga-wasm-web/-/yoga-wasm-web-0.3.3.tgz#package/dist/index.js |
| `npm/yoga-wasm-web/0.3.3/dist/yoga.wasm` | web | wasm | 88,658 | `47fb4f81d274932184cd19c75ed34f902d13f0519301590789a37f7077977e27` | MIT | 0.3.3 | https://registry.npmjs.org/yoga-wasm-web/-/yoga-wasm-web-0.3.3.tgz#package/dist/yoga.wasm |

### npm-yup

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/yup/1.7.1/index.esm.js` | web | js | 79,832 | `1e99ae60b443f028adf059973ff1ad04222f12acd9b3c291fd2f790bd4688d5a` | MIT | 1.7.1 | https://registry.npmjs.org/yup/-/yup-1.7.1.tgz#package/index.esm.js |
| `npm/yup/1.7.1/index.js` | web | js | 80,609 | `7a3c2a5d6803466ebc73eecf6875f84b4c61cc1889f357a5bf09df0bb7a8b30f` | MIT | 1.7.1 | https://registry.npmjs.org/yup/-/yup-1.7.1.tgz#package/index.js |

### npm-zod

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/zod/4.6.7/v4/locales/be.cjs` | web | js | 8,174 | `d7f97046fd97f51a879d124f860fb094a92a7404c88cc0db5b95f2e81823036f` | MIT | 4.6.7 | https://registry.npmjs.org/zod/-/zod-4.6.7.tgz#package/v4/locales/be.cjs |
| `npm/zod/4.6.7/v4/locales/tk.js` | web | js | 4,458 | `445abfed18c5a9d79143b02c9cf9c171b41fb5dff8ffc2cb59b7aef7203e5a7f` | MIT | 4.6.7 | https://registry.npmjs.org/zod/-/zod-4.6.7.tgz#package/v4/locales/tk.js |
| `npm/zod/4.6.7/v4/locales/yo.cjs` | web | js | 6,023 | `8ab657a1e641acc9f57b886b7b2ed47a96ed9a7677426a3047f14edec5041bb8` | MIT | 4.6.7 | https://registry.npmjs.org/zod/-/zod-4.6.7.tgz#package/v4/locales/yo.cjs |

### npm-zustand

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/zustand/5.1.0/esm/vanilla.mjs` | web | js | 1,001 | `27f48c11ca4de834f68c505b695d5e2db1c1ebface7303c0e920ab3957260357` | MIT | 5.1.0 | https://registry.npmjs.org/zustand/-/zustand-5.1.0.tgz#package/esm/vanilla.mjs |
| `npm/zustand/5.1.0/esm/vanilla/shallow.mjs` | web | js | 1,652 | `506820c9294ebcc8851b95fe167ee3a80c66607fdf606e963fb6a997a650556b` | MIT | 5.1.0 | https://registry.npmjs.org/zustand/-/zustand-5.1.0.tgz#package/esm/vanilla/shallow.mjs |

### npm-zxing-wasm

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `npm/zxing-wasm/3.1.9/dist/cjs/writer/index.js` | web | js | 22,175 | `5ef722ade4fe64b600c3d91deb0eda7f2bea8eea05e316d37fc367ddbecf2a60` | MIT | 3.1.9 | https://registry.npmjs.org/zxing-wasm/-/zxing-wasm-3.1.9.tgz#package/dist/cjs/writer/index.js |
| `npm/zxing-wasm/3.1.9/dist/full/zxing_full.wasm` | web | wasm | 1,442,702 | `b1215b88eeb3959f694d88b3f294e1b1e2328caa01045dbd5800729870154715` | MIT | 3.1.9 | https://registry.npmjs.org/zxing-wasm/-/zxing-wasm-3.1.9.tgz#package/dist/full/zxing_full.wasm |
| `npm/zxing-wasm/3.1.9/dist/iife/full/index.js` | web | js | 48,625 | `7f84cb573c1c8d4261cf63c0a3f3db64f010bc0a0e02bbe7f26b4b6673d5a6e7` | MIT | 3.1.9 | https://registry.npmjs.org/zxing-wasm/-/zxing-wasm-3.1.9.tgz#package/dist/iife/full/index.js |
| `npm/zxing-wasm/3.1.9/dist/reader/zxing_reader.wasm` | web | wasm | 958,792 | `98354cd653ca45dd875673c34ab4b0e995672f3eda758d6ab79a1ed8b77811f1` | MIT | 3.1.9 | https://registry.npmjs.org/zxing-wasm/-/zxing-wasm-3.1.9.tgz#package/dist/reader/zxing_reader.wasm |
| `npm/zxing-wasm/3.1.9/dist/writer/zxing_writer.wasm` | web | wasm | 554,550 | `360244f0ae18bbdb285f89f76e93ae4cc9c1983c1accec73e2b2bbea59a4486c` | MIT | 3.1.9 | https://registry.npmjs.org/zxing-wasm/-/zxing-wasm-3.1.9.tgz#package/dist/writer/zxing_writer.wasm |

### silesia

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `silesia/dickens` | dev | text | 10,192,446 | `b24c37886142e11d0ee687db6ab06f936207aa7f2ea1fd1d9a36763c7a507e6a` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/dickens.zip#dickens |
| `silesia/mozilla` | dev | binary | 51,220,480 | `657fc3764b0c75ac9de9623125705831ebbfbe08fed248df73bc2dc66e2a963b` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/mozilla.zip#mozilla |
| `silesia/mr` | heldout | binary | 9,970,564 | `68637ed52e3e4860174ed2dc0840ac77d5f1a60abbcb13770d5754e3774d53e6` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/mr.zip#mr |
| `silesia/nci` | dev | text | 33,553,445 | `fc63a31770947b8c2062d3b19ca94c00485a232bb91b502021948fee983e1635` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/nci.zip#nci |
| `silesia/ooffice` | heldout | binary | 6,152,192 | `e7ee013880d34dd5208283d0d3d91b07f442e067454276095ded14f322a656eb` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/ooffice.zip#ooffice |
| `silesia/osdb` | dev | binary | 10,085,684 | `60f027179302ca3ad87c58ac90b6be72ec23588aaa7a3b7fe8ecc0f11def3fa3` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/osdb.zip#osdb |
| `silesia/reymont` | heldout | text | 6,627,202 | `0eac0114a3dfe6e2ee1f345a0f79d653cb26c3bc9f0ed79238af4933422b7578` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/reymont.zip#reymont |
| `silesia/samba` | dev | source | 21,606,400 | `93ba07bc44d8267789c1d911992f40b089ffa2140b4a160fac11ccae9a40e7b2` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/samba.zip#samba |
| `silesia/sao` | dev | binary | 7,251,944 | `c2d0ea2cc59d4c21b7fe43a71499342a00cbe530a1d5548770e91ecd6214adcc` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/sao.zip#sao |
| `silesia/webster` | heldout | text | 41,458,703 | `6a68f69b26daf09f9dd84f7470368553194a0b294fcfa80f1604efb11143a383` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/webster.zip#webster |
| `silesia/x-ray` | dev | binary | 8,474,240 | `7de9fce1405dc44ae5e6813ed21cd5751e761bd4265655a005d39b9685d1c9ad` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/x-ray.zip#x-ray |
| `silesia/xml` | dev | xml | 5,345,280 | `0e82e54e695c1938e4193448022543845b33020c8be6bf3bf3ead2224903e08c` | Silesia Corpus (free research use; components under their own licenses) | Silesia corpus (per-file zips from MiloszKrajewski/SilesiaCorpus mirror; sizes match the original) | https://raw.githubusercontent.com/MiloszKrajewski/SilesiaCorpus/master/xml.zip#xml |

### synthetic

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `synthetic/base64-random-256k` | dev | synthetic | 262,144 | `d0b7137d744987e3960b017f2e0bf698cdcf5485792471b6e1a3e9f63f0b7562` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `base64-random-256k` |
| `synthetic/counter-u32-1m` | heldout | synthetic | 1,048,576 | `21b9bf484e8bb6ca346d2cd113f24594cadb15c31c3e6ea4bd99897b1e728282` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `counter-u32-1m` |
| `synthetic/empty` | dev | tiny | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `empty` |
| `synthetic/json-512k` | heldout | synthetic | 524,288 | `a891d28ecbb50aacaf18a496ae11dd4824ad6f058973833ee4b310a2ddf10f1b` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `json-512k` |
| `synthetic/one-byte` | heldout | tiny | 1 | `559aead08264d5795d3909718cdd05abd49572e84fe55590eef31a88a08fdffd` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `one-byte` |
| `synthetic/random-1k` | dev | incompressible | 1,024 | `92f4c2eb8cd72e57e6b825278cd71fc91fc2f8ecec8dbd405f6175b69929d629` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `random-1k` |
| `synthetic/random-1m` | dev | incompressible | 1,048,576 | `0ab768f2e82ea7ba27c49b77fa82ba86037a8d349b137d19efa612520822d5cb` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `random-1m` |
| `synthetic/random-64k` | heldout | incompressible | 65,536 | `fb15043273db20009c53796ebdc0f0e9aca922900e9542c0ca755fdb4f926585` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `random-64k` |
| `synthetic/repeat-a-1m` | dev | repetitive | 1,048,576 | `9bc1b2a288b26af7257a36277ae3816a7d4f16e89c1e7e77d0a5c48bad62b360` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `repeat-a-1m` |
| `synthetic/repeat-pattern61-1m` | heldout | repetitive | 1,048,576 | `7ad47dd63add239df4568738455360501f3bb609d3d95340180752701d0f4ae3` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `repeat-pattern61-1m` |
| `synthetic/skewed-bytes-256k` | heldout | synthetic | 262,144 | `4582508c5a888891b16a0ced22e79272c7556bb56bf4483d6a6a9d2699b199d5` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `skewed-bytes-256k` |
| `synthetic/small-json-1k` | heldout | synthetic | 1,024 | `6c410199ceda748bc2a9a0dbd25a1eda43572cc88fe7efd4c54b37224f3ef0c4` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `small-json-1k` |
| `synthetic/small-text-2k` | dev | synthetic | 2,048 | `2786e9e741b992c538f42bbfde7951ecb32c88834045e162c5a68b7be57a220e` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `small-text-2k` |
| `synthetic/sparse-1m` | dev | repetitive | 1,048,576 | `45a115aa877a2921c40ef96d885f2909ffbac202da62d6bfdf2af43fe90b3ed3` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `sparse-1m` |
| `synthetic/text-256k` | dev | synthetic | 262,144 | `6b5188d004ed1d97e57403ac07fc8ccf1d570112417087e60fc568012c65a2cc` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `text-256k` |
| `synthetic/tiny-text-200` | heldout | tiny | 200 | `e8f6330260362a51a6a2a4c69c289f07daf9b5974591a0c8c22779a03d773e6a` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `tiny-text-200` |
| `synthetic/tiny-text-31` | dev | tiny | 31 | `4cd54e2327f719baef7d2ffc160e0d0485ee81c920352a2d6608895422f80689` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `tiny-text-31` |
| `synthetic/zeros-4m` | dev | repetitive | 4,194,304 | `bb9f8df61474d25e71fa00722318cd387396ca1736605e1248821cc0de3d3af8` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `zeros-4m` |
| `synthetic/zlib-json-256k` | dev | incompressible | 54,961 | `696dacf58309c57fda6c9ebad34cf6466a28780584aa9013b48993cec282751c` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `zlib-json-256k` |
| `synthetic/zlib-text-512k` | heldout | incompressible | 148,950 | `d280e7ae6f5dcd08363d95135bc6425c617aa30483a77d622164dca136794470` | CC0-1.0 (generated by krapfli-bench with fixed seed) |  | generator `zlib-text-512k` |

### web

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `web/css/animate-4.1.1.min.css` | heldout | css | 71,750 | `5fbaeb9f8e25d7e0143bae61d4b1802c16ce7390b96ceb2d498b0d96ff4c853f` | Hippocratic-2.1 | animate.css 4.1.1 | https://cdn.jsdelivr.net/npm/animate.css@4.1.1/animate.min.css |
| `web/css/bootstrap-5.3.2.css` | dev | css | 280,813 | `5978588e5287e9749f8210b05b26c7b2d50705cfc7e7a6b07d6dc1d5fa52a90c` | MIT | bootstrap 5.3.2 | https://cdn.jsdelivr.net/npm/bootstrap@5.3.2/dist/css/bootstrap.css |
| `web/css/bootstrap-5.3.2.min.css` | dev | css | 232,948 | `3017df4a76db5f01c2b99b603d88b03106df13bcfe18e67b7c13c2341d3a67df` | MIT | bootstrap 5.3.2 | https://cdn.jsdelivr.net/npm/bootstrap@5.3.2/dist/css/bootstrap.min.css |
| `web/css/bulma-0.9.4.css` | heldout | css | 245,486 | `4780d2ab5bfcb54e7d1c9ccbc74d5a6fb3ca893c095db7536fa3462f1668de3b` | MIT | bulma 0.9.4 | https://cdn.jsdelivr.net/npm/bulma@0.9.4/css/bulma.css |
| `web/css/bulma-0.9.4.min.css` | heldout | css | 207,302 | `ad3a5d3b41d7042369ade00772eead0763e9839d79568fb91ad612b2734bcfef` | MIT | bulma 0.9.4 | https://cdn.jsdelivr.net/npm/bulma@0.9.4/css/bulma.min.css |
| `web/css/fontawesome-6.5.1.all.css` | dev | css | 140,798 | `b11c01424cba6c9b882cb71f7e8b9598fc6bbd03519f53f717e70b53f67af723` | CC BY 4.0 (icons), MIT (code) | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/css/all.css |
| `web/css/fontawesome-6.5.1.all.min.css` | dev | css | 102,641 | `c22cfb6520a7fdbb738632834019acf47c78b1279462c0eb4cb83bae83ecb5a7` | CC BY 4.0 (icons), MIT (code) | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/css/all.min.css |
| `web/css/foundation-6.8.1.min.css` | heldout | css | 136,326 | `4aaadf3d1b99da01265e079e57fe08e78a4f1c469fac62d2c8579b456f122a78` | MIT | foundation-sites 6.8.1 | https://cdn.jsdelivr.net/npm/foundation-sites@6.8.1/dist/css/foundation.min.css |
| `web/css/github-markdown-5.5.0.css` | dev | css | 28,316 | `f8748ea5a2067260000e2fe0bb4810893220720cd8132f9bd38e16d437943d91` | MIT | github-markdown-css 5.5.0 | https://cdn.jsdelivr.net/npm/github-markdown-css@5.5.0/github-markdown.css |
| `web/css/highlightjs-11.9.0.github.min.css` | dev | css | 1,309 | `3a9a5def8b9c311e5ae43abde85c63133185eed4f0d9f67fea4b00a8308cf066` | BSD-3-Clause | highlight.js 11.9.0 | https://cdn.jsdelivr.net/npm/highlight.js@11.9.0/styles/github.min.css |
| `web/css/leaflet-1.9.4.css` | heldout | css | 14,806 | `a7837102824184820dfa198d1ebcd109ff6d0ff9a2672a074b9a1b4d147d04c6` | BSD-2-Clause | leaflet 1.9.4 | https://cdn.jsdelivr.net/npm/leaflet@1.9.4/dist/leaflet.css |
| `web/css/normalize-8.0.1.css` | dev | css | 6,138 | `580818700724d42d7fcc4979b0197971fca1c6d2e0286769237a0ac897df5512` | MIT | normalize.css 8.0.1 | https://cdn.jsdelivr.net/npm/normalize.css@8.0.1/normalize.css |
| `web/css/pure-3.0.0.min.css` | heldout | css | 15,721 | `01757dff5e174cd963090a7bbb79f4d95222600202abca1c5e4735d6bbcc952c` | BSD-3-Clause | purecss 3.0.0 | https://cdn.jsdelivr.net/npm/purecss@3.0.0/build/pure-min.css |
| `web/css/tailwind-2.2.19.css` | heldout | css | 3,642,321 | `de305d923dde1f8559e7734bb1f01970af3a76efc844b94ca3c8488fea8da3f7` | MIT | tailwindcss 2.2.19 | https://cdn.jsdelivr.net/npm/tailwindcss@2.2.19/dist/tailwind.css |
| `web/css/tailwind-2.2.19.min.css` | heldout | css | 2,934,019 | `b6ad97402eddb903e7a5d7a73ee47a679204efbdda4521a391cbad9df509b932` | MIT | tailwindcss 2.2.19 | https://cdn.jsdelivr.net/npm/tailwindcss@2.2.19/dist/tailwind.min.css |
| `web/font/DejaVuSans-2.37.ttf` | heldout | font | 757,076 | `7da195a74c55bef988d0d48f9508bd5d849425c1770dba5d7bfc6ce9ed848954` | Bitstream Vera / public domain changes | dejavu-fonts-ttf 2.37.3 | https://cdn.jsdelivr.net/npm/dejavu-fonts-ttf@2.37.3/ttf/DejaVuSans.ttf |
| `web/font/DejaVuSerif-2.37.ttf` | heldout | font | 380,132 | `42d1edeb7952f31b1f96d767ed7030b08a39e0c372b0071641518864e2bffb51` | Bitstream Vera / public domain changes | dejavu-fonts-ttf 2.37.3 | https://cdn.jsdelivr.net/npm/dejavu-fonts-ttf@2.37.3/ttf/DejaVuSerif.ttf |
| `web/font/bootstrap-icons-1.11.3.woff` | heldout | font | 176,032 | `bb1de989b83970f6f4e54de1cd974c5cba55b73582da5e1b225a6d0edf029483` | MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/font/fonts/bootstrap-icons.woff |
| `web/font/bootstrap-icons-1.11.3.woff2` | heldout | font | 130,396 | `476adf42b40325098fcfa8b36ab3e769186bb4f6ce6a249753e2e1a9c22bf99e` | MIT (code), icons MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/font/fonts/bootstrap-icons.woff2 |
| `web/font/fa-solid-900-6.5.1.ttf` | dev | font | 419,720 | `fbbf06d7437aa30f3cd44c968380193545a8fc3eadfb7ad897bbb101eefec5a2` | OFL-1.1 | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/webfonts/fa-solid-900.ttf |
| `web/font/fa-solid-900-6.5.1.woff2` | dev | font | 156,496 | `9fc85f3a4544ab0d570c7f8f9bbb88db8d92c359b2707580ea8b07c75673eae2` | OFL-1.1 | fontawesome-free 6.5.1 | https://cdn.jsdelivr.net/npm/@fortawesome/fontawesome-free@6.5.1/webfonts/fa-solid-900.woff2 |
| `web/html/rfc7932-brotli.html` | dev | html | 419,498 | `8d66190a784704db205a6f8fafd9838bddd7cb54edf739ebcdc2fc52bbb45962` | IETF Trust (RFC text, redistribution allowed) | RFC 7932 | https://www.rfc-editor.org/rfc/rfc7932.html |
| `web/html/rfc8446-tls13.html` | heldout | html | 419,115 | `370ed8c0e6da22c8b8f4ad0230b6c12e6ec8ae807eca034220070828f25684fb` | IETF Trust | RFC 8446 | https://www.rfc-editor.org/rfc/rfc8446.html |
| `web/html/rfc9110-http-semantics.html` | dev | html | 1,187,554 | `d431760660ea44e130f6e919dab216df2d0b3a490567a98089267523368fe1e5` | IETF Trust | RFC 9110 | https://www.rfc-editor.org/rfc/rfc9110.html |
| `web/html/rfc9113-http2.html` | heldout | html | 444,603 | `df5a65a455e7060a7e23a361f7bd7ce7bca2685d246b687623ce2c7068d80d42` | IETF Trust | RFC 9113 | https://www.rfc-editor.org/rfc/rfc9113.html |
| `web/html/w3c-html401-rec-19991224.html` | dev | html | 54,609 | `1a9393902a9a1926c3aa34add33304b49e09a96439451f7957dd72b69d51c9e9` | W3C Document License | HTML 4.01 REC | https://www.w3.org/TR/1999/REC-html401-19991224/cover.html |
| `web/html/w3c-html5-rec-20141028-single-page.html` | heldout | html | 5,957,216 | `c31880c9bf3b94a13ee8338e3e87f05d585a3c87a9dcfa3f4cacc9d58588bdcc` | W3C Document License | HTML5 REC 2014-10-28 | https://www.w3.org/TR/2014/REC-html5-20141028/single-page.html |
| `web/html/wikipedia-Brotli-1180095248.html` | dev | html | 208,554 | `bb9e030c4cdab16569ef03a4978896ffdb8b273badf270a71bfeda3c444ae824` | CC BY-SA 4.0 (Wikipedia) | oldid 1180095248 | https://en.wikipedia.org/w/index.php?title=Brotli&oldid=1180095248 |
| `web/html/wikipedia-Einstein-1192295214.html` | heldout | html | 1,669,541 | `bffab9500ba9019d44beb382e656070361622474dc9ed7341dfbadd87fbf3149` | CC BY-SA 4.0 (Wikipedia) | oldid 1192295214 | https://en.wikipedia.org/w/index.php?title=Albert_Einstein&oldid=1192295214 |
| `web/html/wikipedia-Rust-1192796759.html` | dev | html | 930,388 | `1265b0ac2e6f072a3b3bb18d56fd38cd2fc55b2d49bcb3140cda63657e72a0f0` | CC BY-SA 4.0 (Wikipedia) | oldid 1192796759 | https://en.wikipedia.org/w/index.php?title=Rust_(programming_language)&oldid=1192796759 |
| `web/html/wikipedia-Tokyo-1192475684.html` | heldout | html | 1,421,427 | `d6d9d202b1e7fe55811f5e13a7b85c0cfab09d1f1d51e7bcbbb6e000e34407ca` | CC BY-SA 4.0 (Wikipedia) | oldid 1192475684 | https://en.wikipedia.org/w/index.php?title=Tokyo&oldid=1192475684 |
| `web/image/pillow-hopper.bmp` | dev | binary | 49,290 | `f1a94f3add0a2e54365dc94b51da099bd0de8289b955fc8304a8627b7b0d6aea` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.bmp |
| `web/image/pillow-hopper.jpg` | dev | binary | 6,412 | `ffe89a0ab0e94114e10777e7313d7fa83d634e34ebc2ea7479085cffa504c920` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.jpg |
| `web/image/pillow-hopper.png` | dev | binary | 30,605 | `dbdcb9a9f8ec2c54ff99e99636059bbd57194ed84e2cca5e53853aef293faf42` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.png |
| `web/image/pillow-hopper.tif` | dev | binary | 49,597 | `eec7740ad708ec31de3f64e9106de1123508d801ee96056eed30b0900d5ee1e1` | HPND (Pillow) | Pillow 10.2.0 | https://cdn.jsdelivr.net/gh/python-pillow/Pillow@10.2.0/Tests/images/hopper.tif |
| `web/js/alpine-3.13.5.min.js` | heldout | js | 43,838 | `ca057831ef9be3d8ee47e14078089fd2381dc7820b4bb7fbdb85a490f5b8f68c` | MIT | alpinejs 3.13.5 | https://cdn.jsdelivr.net/npm/alpinejs@3.13.5/dist/cdn.min.js |
| `web/js/angular-1.8.3.js` | heldout | js | 1,377,909 | `fdca889e76f55fdee7ab661920f37ce19233563bf7f4ac8120f8ebc2ac768768` | MIT | angular 1.8.3 | https://cdn.jsdelivr.net/npm/angular@1.8.3/angular.js |
| `web/js/angular-1.8.3.min.js` | heldout | js | 177,368 | `396dc1a03d6cc02e9c51a80246e0db53c5c8df9bd07287e3b51bce4a29dab355` | MIT | angular 1.8.3 | https://cdn.jsdelivr.net/npm/angular@1.8.3/angular.min.js |
| `web/js/axios-1.6.5.min.js` | heldout | js | 33,655 | `ad11a265acf7060a7d86dabc6ae0f3b32f135f096a6e35be748a001393d71541` | MIT | axios 1.6.5 | https://cdn.jsdelivr.net/npm/axios@1.6.5/dist/axios.min.js |
| `web/js/chart-4.4.1.umd.js` | heldout | js | 205,125 | `74401d738dd3e03ee5dfb3b6841210fe2c4ead8a960c4011ca4ba0b78a9fd8f3` | MIT | chart.js 4.4.1 | https://cdn.jsdelivr.net/npm/chart.js@4.4.1/dist/chart.umd.js |
| `web/js/d3-7.9.0.min.js` | dev | js | 279,706 | `f2094bbf6141b359722c4fe454eb6c4b0f0e42cc10cc7af921fc158fceb86539` | ISC | d3 7.9.0 | https://cdn.jsdelivr.net/npm/d3@7.9.0/dist/d3.min.js |
| `web/js/htmx-1.9.10.min.js` | heldout | js | 47,755 | `b3bdcf5c741897a53648b1207fff0469a0d61901429ba1f6e88f98ebd84e669e` | BSD-2-Clause | htmx 1.9.10 | https://cdn.jsdelivr.net/npm/htmx.org@1.9.10/dist/htmx.min.js |
| `web/js/jquery-3.7.1.js` | dev | js | 285,314 | `78a85aca2f0b110c29e0d2b137e09f0a1fb7a8e554b499f740d6744dc8962cfe` | MIT | jquery 3.7.1 | https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.js |
| `web/js/jquery-3.7.1.min.js` | dev | js | 87,533 | `fc9a93dd241f6b045cbff0481cf4e1901becd0e12fb45166a8f17f95823f0b1a` | MIT | jquery 3.7.1 | https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.js |
| `web/js/jquery-3.7.1.min.js.map` | dev | json | 134,755 | `cf74d51c62d299189989130ebb423b30453532fdc8988d8e2b71b1b9165a80b8` | MIT | jquery 3.7.1 sourcemap | https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.map |
| `web/js/lodash-4.17.21.js` | dev | js | 544,098 | `4c04561befdf653aef017a42ac5addf68ea943cdfca6bdee5ce04e04e8139f54` | MIT | lodash 4.17.21 | https://cdn.jsdelivr.net/npm/lodash@4.17.21/lodash.js |
| `web/js/lodash-4.17.21.min.js` | dev | js | 73,015 | `a9705dfc47c0763380d851ab1801be6f76019f6b67e40e9b873f8b4a0603f7a9` | MIT | lodash 4.17.21 | https://cdn.jsdelivr.net/npm/lodash@4.17.21/lodash.min.js |
| `web/js/marked-11.1.1.min.js` | dev | js | 35,141 | `f33a2d78362bde001670e3a29b01fd0dc16a7f9194d042a775af89270ab38b74` | MIT | marked 11.1.1 | https://cdn.jsdelivr.net/npm/marked@11.1.1/marked.min.js |
| `web/js/moment-2.30.1.js` | heldout | js | 176,435 | `7dc0a51c32dae143f2eade235145dfd6a7756388c0f0bf409fa373dd6c233629` | MIT | moment 2.30.1 | https://cdn.jsdelivr.net/npm/moment@2.30.1/moment.js |
| `web/js/moment-2.30.1.min.js` | heldout | js | 58,890 | `845c524969edd5b3af9aa6d8718d29fe92e8dbe25b955214a8e064a05a9a5027` | MIT | moment 2.30.1 | https://cdn.jsdelivr.net/npm/moment@2.30.1/min/moment.min.js |
| `web/js/plotly-2.29.1.min.js` | heldout | js | 3,618,851 | `84400fe2eb2b2b9f0cba130d450d5a1bc6fca83bb5c51529a981598ece579d9b` | MIT | plotly.js 2.29.1 | https://cdn.jsdelivr.net/npm/plotly.js-dist-min@2.29.1/plotly.min.js |
| `web/js/preact-10.19.3.min.js` | dev | js | 11,051 | `0151058efb28beb28bade5c6df5718ac9339b04f3afec5350627cdf5f2ef7153` | MIT | preact 10.19.3 | https://cdn.jsdelivr.net/npm/preact@10.19.3/dist/preact.min.js |
| `web/js/react-18.3.1.production.min.js` | dev | js | 10,751 | `d949f1c3687aedadcedac85261865f29b17cd273997e7f6b2bfc53b2f9d4c4dd` | MIT | react 18.3.1 | https://cdn.jsdelivr.net/npm/react@18.3.1/umd/react.production.min.js |
| `web/js/react-dom-18.3.1.development.js` | dev | js | 1,080,227 | `f9044a5e9c39db8bb1a204dff924e526ec0a621e695bb69de1035811be8709e4` | MIT | react-dom 18.3.1 | https://cdn.jsdelivr.net/npm/react-dom@18.3.1/umd/react-dom.development.js |
| `web/js/react-dom-18.3.1.production.min.js` | dev | js | 131,835 | `35f4f974f4b2bcd44da73963347f8952e341f83909e4498227d4e26b98f66f0d` | MIT | react-dom 18.3.1 | https://cdn.jsdelivr.net/npm/react-dom@18.3.1/umd/react-dom.production.min.js |
| `web/js/rxjs-7.8.1.umd.min.js` | heldout | js | 88,037 | `6508e15edacb9eb2c00b8d3fb8fe3022bef1ca1cdb705519524093d4659b3c23` | Apache-2.0 | rxjs 7.8.1 | https://cdn.jsdelivr.net/npm/rxjs@7.8.1/dist/bundles/rxjs.umd.min.js |
| `web/js/three-0.160.0.min.js` | heldout | js | 1,283,807 | `b2350ed1fdef4cbb22daffb337187e86f09652198f0d3a35a613d9ebe97b30f6` | MIT | three 0.160.0 (cjs build) | https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.cjs |
| `web/js/three-0.160.0.module.js` | heldout | js | 1,272,972 | `76dea8151bc9352aef3528b4262e249b2604f62543828328db978d060d61a495` | MIT | three 0.160.0 | https://cdn.jsdelivr.net/npm/three@0.160.0/build/three.module.js |
| `web/js/typescript-5.3.3.js` | heldout | js | 9,020,119 | `a465a98e2fcb650a7b0d7ec63f3e15bc0eeb7e447e043bfa72c4109015d5e7c5` | Apache-2.0 | typescript 5.3.3 | https://cdn.jsdelivr.net/npm/typescript@5.3.3/lib/typescript.js |
| `web/js/vue-3.4.15.global.js` | dev | js | 517,474 | `fba0605e02708808ef97633e9e25e83784631b31f1b415851831e7356b389e7a` | MIT | vue 3.4.15 | https://cdn.jsdelivr.net/npm/vue@3.4.15/dist/vue.global.js |
| `web/js/vue-3.4.15.global.prod.js` | dev | js | 147,177 | `1aea8b723b68d845b83479badcb9b328a3c28dcdc3815b3327a821065d7970ea` | MIT | vue 3.4.15 | https://cdn.jsdelivr.net/npm/vue@3.4.15/dist/vue.global.prod.js |
| `web/json/cldr-en-numbers.json` | dev | json | 7,912 | `02576c13ca29e89e1f80731c3ecf7e5f04cbacfaa7d460ca70d06e043c4d66fb` | Unicode-3.0 | cldr-numbers-full 44.1.0 | https://cdn.jsdelivr.net/npm/cldr-numbers-full@44.1.0/main/en/numbers.json |
| `web/json/cldr-ja-dates.json` | heldout | json | 18,193 | `cbcf55d80f5c85c1784949748dae02ab7f9fa600bcb46b173ca7cdae8274e5fc` | Unicode-3.0 | cldr-dates-full 44.1.0 | https://cdn.jsdelivr.net/npm/cldr-dates-full@44.1.0/main/ja/ca-gregorian.json |
| `web/json/countries-mledoze.json` | dev | json | 1,245,358 | `96ec86aa63749ffa1e94be88781b0bcd309e4284d6bc06a0095594398a5e3d0f` | ODbL-1.0 | mledoze/countries v5.0 | https://cdn.jsdelivr.net/gh/mledoze/countries@v5.0/countries.json |
| `web/json/emoji-datasource-15.1.0.json` | heldout | json | 1,309,008 | `443fca4c62ed78bd37f6e878ae983d923685e2aeaeb388a72e7f12bdd34f2e1c` | MIT | emoji-datasource 15.1.0 | https://cdn.jsdelivr.net/npm/emoji-datasource@15.1.0/emoji.json |
| `web/json/tsconfig-schema.json` | heldout | json | 471,414 | `71ad60f305bfc680085c45e4b2fe2bad01dd8a9994ac7eb55f10b53dc37209bc` | Apache-2.0 | schemastore 9da00c2c | https://cdn.jsdelivr.net/gh/SchemaStore/schemastore@9da00c2cd21b6e56e386db06d98abacf894e7e65/src/schemas/json/tsconfig.json |
| `web/json/vega-airports.csv` | dev | text | 210,365 | `903c7169e6d558eefb95295fe2947ec8503135fbb855ea5c737cf4a90ea603ad` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/airports.csv |
| `web/json/vega-cars.json` | dev | json | 100,492 | `f686a53678b21f4231e2f6a5ba7ce5761d9d39204fccdea1caa29fb8c460e319` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/cars.json |
| `web/json/vega-flights-5k.json` | dev | json | 444,692 | `f0d901b06fea0b57e595880245916d59456bf3817acaff4a028b69813e0f8e79` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/flights-5k.json |
| `web/json/vega-movies.json` | dev | json | 1,399,981 | `e63c499759e3b07b49563e036f55290f87feb56def8703ec049ca305ab1523d3` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/movies.json |
| `web/json/vega-stocks.csv` | dev | text | 12,245 | `f9953ac6693e587476b4ebf2f0b00d9bb95371ca8c39da4cc6155077b3e417cd` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/stocks.csv |
| `web/json/vega-us-10m.json` | dev | json | 642,361 | `1f20340f18e02998937e1b086405ca6a16e6529e50af75d397452b695180164d` | BSD-3-Clause (vega-datasets) | vega-datasets 2.8.0 | https://cdn.jsdelivr.net/npm/vega-datasets@2.8.0/data/us-10m.json |
| `web/json/vuejs-core-3.4.15-package.json` | dev | json | 4,966 | `fd182e1ea66e5265d87c99603149a3c739df78b3f5705b77d8e4a4be04518adc` | MIT | vuejs/core 3.4.15 package.json | https://cdn.jsdelivr.net/gh/vuejs/core@v3.4.15/package.json |
| `web/json/world-atlas-2.0.2-countries-50m.json` | dev | json | 756,420 | `04342cdc1e3016bcd7db1630de95684d67b79fe3c8c460321e87aef469502394` | ISC (Natural Earth public domain) | world-atlas 2.0.2 | https://cdn.jsdelivr.net/npm/world-atlas@2.0.2/countries-50m.json |
| `web/json/world-atlas-2.0.2-land-110m.json` | dev | json | 55,207 | `ead5f68119c49a9250902e7da303bcb209341bbb8fefe7369a439b48b704658a` | ISC (Natural Earth public domain) | world-atlas 2.0.2 | https://cdn.jsdelivr.net/npm/world-atlas@2.0.2/land-110m.json |
| `web/src/cmake-3.28.1-Makefile.sh` | heldout | source | 65,899 | `a65b01d507fc785d7324b0df526ede5088bc161e1f67aba6ed0053367291c2ee` | BSD-3-Clause | CMake v3.28.1 | https://cdn.jsdelivr.net/gh/Kitware/CMake@v3.28.1/bootstrap |
| `web/src/cpython-3.12.1-unicodeobject.c` | dev | source | 456,830 | `282214a17d25ca312ca350e41c17b869f83e5c131275a5f19e70dfad3c011315` | PSF-2.0 | cpython v3.12.1 | https://cdn.jsdelivr.net/gh/python/cpython@v3.12.1/Objects/unicodeobject.c |
| `web/src/django-5.0.1-query.py` | dev | source | 105,466 | `b155ace14f5d92be0f9b88599ae1008ff69273299cab437404d51bfd74db33f2` | BSD-3-Clause | django 5.0.1 | https://cdn.jsdelivr.net/gh/django/django@5.0.1/django/db/models/query.py |
| `web/src/git-2.43.0-builtin-log.c` | heldout | source | 70,060 | `e578a50c82ae1c96636f25a540e9d412ae7ab402c27cf4c92b031c5da65d8700` | GPL-2.0-only | git v2.43.0 | https://cdn.jsdelivr.net/gh/git/git@v2.43.0/builtin/log.c |
| `web/src/go-1.21.5-net-http-server.go` | dev | source | 113,366 | `3298941b4a6e5e0b201bd35d3038ed32e653a24b0702e29a332269b383360402` | BSD-3-Clause | go 1.21.5 | https://cdn.jsdelivr.net/gh/golang/go@go1.21.5/src/net/http/server.go |
| `web/src/kubernetes-1.29.0-types.go` | heldout | source | 385,047 | `4b652af4400ec23f5be3bf476bfd41a4cbddc2126cf3802d06d5766edd738e16` | Apache-2.0 | kubernetes v1.29.0 | https://cdn.jsdelivr.net/gh/kubernetes/kubernetes@v1.29.0/staging/src/k8s.io/api/core/v1/types.go |
| `web/src/linux-6.7-sched-core.c` | dev | source | 314,127 | `b264bebb06317d58a201ed76cfa88b843f22581b4152bdaa06114aee471e64ab` | GPL-2.0-only | linux v6.7 | https://cdn.jsdelivr.net/gh/torvalds/linux@v6.7/kernel/sched/core.c |
| `web/src/nginx-1.25.3-ngx_http_core_module.c` | heldout | source | 146,003 | `11ca716bd02929103f54012cbc7a83afd1dd52daf6ec9398c0c82df5d267bdc9` | BSD-2-Clause | nginx 1.25.3 | https://cdn.jsdelivr.net/gh/nginx/nginx@release-1.25.3/src/http/ngx_http_core_module.c |
| `web/src/react-18.3.1-ReactFiberWorkLoop.new.js` | dev | source | 110,152 | `b30a78307fca132010ed30087a38d9b096b62a85343731e96f367ed679cd3b9e` | MIT | react v18.3.1 | https://cdn.jsdelivr.net/gh/facebook/react@v18.3.1/packages/react-reconciler/src/ReactFiberWorkLoop.new.js |
| `web/src/redis-7.2.4-server.c` | dev | source | 293,793 | `d3c10b575cfc0c11c316153a41cd3cbe47dcaa7579ee35cde79527a3e80c8f28` | BSD-3-Clause | redis 7.2.4 | https://cdn.jsdelivr.net/gh/redis/redis@7.2.4/src/server.c |
| `web/src/rust-1.75.0-str-mod.rs` | dev | source | 88,734 | `4f80b4f9c59d86742e48567a463b74c9d1c9df4487e45b750833f6600deec4d3` | MIT OR Apache-2.0 | rust 1.75.0 | https://cdn.jsdelivr.net/gh/rust-lang/rust@1.75.0/library/core/src/str/mod.rs |
| `web/src/spring-boot-3.2.1-SpringApplication.java` | heldout | source | 67,137 | `76173d6ad96a6794026d8b63ad97cf33999d187e7ca79cc876292c5477ba4bf1` | Apache-2.0 | spring-boot v3.2.1 | https://cdn.jsdelivr.net/gh/spring-projects/spring-boot@v3.2.1/spring-boot-project/spring-boot/src/main/java/org/springframework/boot/SpringApplication.java |
| `web/src/spring-boot-3.2.1-dependencies.gradle` | heldout | source | 34,204 | `88444230cd44573bceabc4ada69e343598c3fe0b88d067359760873bf05c20ff` | Apache-2.0 | spring-boot v3.2.1 | https://cdn.jsdelivr.net/gh/spring-projects/spring-boot@v3.2.1/spring-boot-project/spring-boot-dependencies/build.gradle |
| `web/src/tokio-1.35.1-runtime-builder.rs` | heldout | source | 47,556 | `ac68c8613d1f812472c7395eca24533ebfd369f63ffa0fcb1fbc6435eb4d0409` | MIT | tokio 1.35.1 | https://cdn.jsdelivr.net/gh/tokio-rs/tokio@tokio-1.35.1/tokio/src/runtime/builder.rs |
| `web/src/typescript-5.3.3-checker.ts` | heldout | source | 2,922,154 | `fcf33a0b86da70771200bae4905880961e0328d58731e6011d2087caaf211264` | Apache-2.0 | TypeScript v5.3.3 | https://cdn.jsdelivr.net/gh/microsoft/TypeScript@v5.3.3/src/compiler/checker.ts |
| `web/svg/bootstrap-icons-gear-fill.svg` | heldout | svg | 811 | `dca7ce68ef3e4ff59217393da7c8946ac8be1925d3e4d6adea1d2638fab85db8` | MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/icons/gear-fill.svg |
| `web/svg/bootstrap-icons-github.svg` | heldout | svg | 708 | `419c5de58f4bfeb06ed2e15e475965bd39cfb040d1c8627eed00bcba5f59ae96` | MIT | bootstrap-icons 1.11.3 | https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/icons/github.svg |
| `web/svg/feather-sprite-4.29.1.svg` | heldout | svg | 60,319 | `5478cc25083cf305daf4269e62b28684db722b4c5d778ef30aac1221afa1c68f` | MIT | feather-icons 4.29.1 | https://cdn.jsdelivr.net/npm/feather-icons@4.29.1/dist/feather-sprite.svg |
| `web/svg/ghostscript-tiger.svg` | dev | svg | 68,630 | `5211e169283f43ab8ad7ea7998d917d5fbb3c568ac85c1a0217e86792822684d` | GPL / public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/f/fd/Ghostscript_Tiger.svg |
| `web/svg/mdi-rocket-launch-7.4.47.svg` | dev | svg | 785 | `9d74afce10d849ebca9831c1005329b8ed7d6e6ce475e662ef612ac5f61de723` | Apache-2.0 | @mdi/svg 7.4.47 | https://cdn.jsdelivr.net/npm/@mdi/svg@7.4.47/svg/rocket-launch.svg |
| `web/svg/mdi-sprite-7.4.47-account.svg` | dev | svg | 357 | `7d26790a8e0cb4f7ed7c0d6e5dab486eba1afdb484b92b614fc752f3fda93fb3` | Apache-2.0 | @mdi/svg 7.4.47 | https://cdn.jsdelivr.net/npm/@mdi/svg@7.4.47/svg/account-circle.svg |
| `web/svg/usa-states.svg` | dev | svg | 58,766 | `2279580797b53481b29fc168145129db926c21f91d4bc6d82c04e9801bdf932f` | public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/1/1a/Blank_US_Map_%28states_only%29.svg |
| `web/svg/world-map-blank-borderless.svg` | dev | svg | 392,928 | `5bafe606c8706bf10e896af15e6bd0f68b2100ad50413a032600a2121700cd86` | CC BY-SA / public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/e/ec/World_map_blank_without_borders.svg |
| `web/svg/world-map-low-res.svg` | heldout | svg | 84,823 | `697f94bdc76a095a6f000014436e3a847324d2fc20358ffd795ba40eaf190de6` | CC BY-SA / public domain (Wikimedia Commons) | commons file | https://upload.wikimedia.org/wikipedia/commons/8/80/World_map_-_low_resolution.svg |
| `web/text/Blocks-15.1.0.txt` | dev | text | 10,995 | `443ee0524a775bf021777c296f5b591b5611c8aef6bc922887d27b0bc13892b5` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/Blocks.txt |
| `web/text/PropList-15.1.0.txt` | dev | text | 136,397 | `05672956317b6296bc2ec3d6cef1f6452b57ff4f2efc6dc55b0a19277d5fcfd1` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/PropList.txt |
| `web/text/Scripts-15.1.0.txt` | dev | text | 184,280 | `0eacb65169ae6eb1d399cd70826b3da15fff19f6f586eecf819b70c83b1d9b32` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/Scripts.txt |
| `web/text/UnicodeData-15.1.0.txt` | dev | text | 1,914,200 | `2fc713e6a31a87c4850a37fe2caffa4218180fadb5de86b43a143ddb4581fb86` | Unicode-3.0 | UCD 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/UnicodeData.txt |
| `web/wasm/brotli-wasm-2.0.1_bg.wasm` | dev | wasm | 1,379,304 | `4e52ed8a8acdcaaa2314651a94db757c15498323bc368267c2c2ddab3dd3fdae` | MIT/Apache-2.0 | brotli-wasm 2.0.1 | https://cdn.jsdelivr.net/npm/brotli-wasm@2.0.1/pkg.web/brotli_wasm_bg.wasm |
| `web/wasm/draco-decoder-0.160.0.wasm` | heldout | wasm | 285,747 | `c55a594e8ffd18426d36b27fea9618af3df5e173640a3e56d46f09d76f0574f2` | Apache-2.0 | three 0.160.0 draco | https://cdn.jsdelivr.net/npm/three@0.160.0/examples/jsm/libs/draco/draco_decoder.wasm |
| `web/wasm/esbuild-0.19.11.wasm` | heldout | wasm | 11,449,260 | `dfb063fc449aa6644c45de214e973295ec41722544a89b28662ef8f595ec3f1b` | MIT | esbuild-wasm 0.19.11 | https://cdn.jsdelivr.net/npm/esbuild-wasm@0.19.11/esbuild.wasm |
| `web/wasm/ffmpeg-core-0.12.6.wasm` | heldout | wasm | 32,129,114 | `2390efa7fb66e7e42dbae15427571a5ffc96b829480904c30f471f0a78967f61` | GPL-2.0-or-later (ffmpeg core) | @ffmpeg/core 0.12.6 | https://cdn.jsdelivr.net/npm/@ffmpeg/core@0.12.6/dist/umd/ffmpeg-core.wasm |
| `web/wasm/pyodide-0.25.0.asm.wasm` | dev | wasm | 9,002,149 | `3694754429c57aff83cf3f8592d83085e8e5edd7ed52e97fbb9ff9065d698ef4` | MPL-2.0 | pyodide 0.25.0 | https://cdn.jsdelivr.net/npm/pyodide@0.25.0/pyodide.asm.wasm |
| `web/wasm/sql-wasm-1.10.2.wasm` | dev | wasm | 654,690 | `4c1c978826062f7b1bb6cc811503863b01415175d0e6dd9ce8a30a81a02c0afb` | MIT | sql.js 1.10.2 | https://cdn.jsdelivr.net/npm/sql.js@1.10.2/dist/sql-wasm.wasm |
| `web/wasm/swc-wasm-web-1.3.101.wasm` | heldout | wasm | 19,192,780 | `e76bb768f58ec206283b6c4e97ab605fbff96d5832755e0f74270da9aaa28077` | Apache-2.0 | @swc/wasm-web 1.3.101 | https://cdn.jsdelivr.net/npm/@swc/wasm-web@1.3.101/wasm-web_bg.wasm |
| `web/xml/XMLSchema-2001.xsd` | dev | xml | 87,677 | `e767a159c179bd6e4dc2bac2a63a62f50cbd027ec19d6b5cc9eb1c2f33e0cb2e` | W3C Software and Document License | XMLSchema 2001 | https://www.w3.org/2001/XMLSchema.xsd |
| `web/xml/android-strings.xml` | heldout | xml | 483,491 | `eb266bd24db3d64da089a206ece7a195921684af0ab298dd913af2562dbd742c` | Apache-2.0 | AOSP android-14.0.0_r1 | https://cdn.jsdelivr.net/gh/android/platform_frameworks_base@android-14.0.0_r1/core/res/res/values/strings.xml |
| `web/xml/cldr-de-44.xml` | dev | xml | 559,067 | `92d3b7016a5748ff15e2b191df299cfa2bba4ac1460160add75762c9fb78fa95` | Unicode-3.0 | cldr release-44 | https://cdn.jsdelivr.net/gh/unicode-org/cldr@release-44/common/main/de.xml |
| `web/xml/cldr-en-44.xml` | dev | xml | 428,697 | `a3704931c207230fc5571b076f9a2e2eaf0d4d649519c8752fa303791d3b8d4b` | Unicode-3.0 | cldr release-44 | https://cdn.jsdelivr.net/gh/unicode-org/cldr@release-44/common/main/en.xml |
| `web/xml/cldr-ja-44.xml` | dev | xml | 512,699 | `47a21cb797ab7ebb89193e6a28284b35665660e783281e4867865b887545be05` | Unicode-3.0 | cldr release-44 | https://cdn.jsdelivr.net/gh/unicode-org/cldr@release-44/common/main/ja.xml |
| `web/xml/rec-xml-20081126.xml` | heldout | xml | 211,502 | `9f54011039f9a0e5f5629f4312c1e106ebe897707759a1d9ddee9dacf2fcc17a` | W3C Document License | REC-xml 20081126 | https://www.w3.org/TR/2008/REC-xml-20081126/REC-xml-20081126.xml |
| `web/xml/xhtml1-strict.dtd` | heldout | xml | 25,472 | `c477851fac23a922dcfdbde97d2f8c3cdc6dbf3e5abc298b31b6601369e71d40` | W3C Software and Document License | XHTML 1.0 strict DTD | https://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd |

### xml-maven-poms

| id | split | category | bytes | sha256 | license | version | source |
|---|---|---|---:|---|---|---|---|
| `xml/maven-poms/com/fasterxml/jackson/jackson-bom/2.16.1/jackson-bom-2.16.1.pom` | web | xml | 18,229 | `69d8bf9b2a7d42c9cf1d70ad82be42f6ac6fd788918a6e1d75792ecdcc117a0b` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/com/fasterxml/jackson/jackson-bom/2.16.1/jackson-bom-2.16.1.pom |
| `xml/maven-poms/com/google/code/gson/gson-parent/2.10.1/gson-parent-2.10.1.pom` | web | xml | 12,522 | `4248e0882426c615182385d6086c3ef3262e769957189e29306280b85482b833` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/com/google/code/gson/gson-parent/2.10.1/gson-parent-2.10.1.pom |
| `xml/maven-poms/com/google/guava/guava-parent/33.0.0-jre/guava-parent-33.0.0-jre.pom` | web | xml | 18,651 | `040cc88c680b413d70ba9fc8371b36093021b10996aa3598621de767d418229a` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/com/google/guava/guava-parent/33.0.0-jre/guava-parent-33.0.0-jre.pom |
| `xml/maven-poms/com/google/guava/guava/33.0.0-jre/guava-33.0.0-jre.pom` | web | xml | 12,547 | `fd70b14c441986c22e6d22ced2576787756be4918b145a8abd223e3a80b6e32d` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/com/google/guava/guava/33.0.0-jre/guava-33.0.0-jre.pom |
| `xml/maven-poms/com/google/protobuf/protobuf-java/3.25.2/protobuf-java-3.25.2.pom` | web | xml | 1,554 | `aa9f978e532dc0d5faf90d00d640c52078d2f1d3aeac2bd86ac77ec481f67b11` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/com/google/protobuf/protobuf-java/3.25.2/protobuf-java-3.25.2.pom |
| `xml/maven-poms/com/squareup/okio/okio/3.7.0/okio-3.7.0.pom` | web | xml | 1,685 | `1f628c45283bdbab8ce03c07a6cfb76a478b8ddae180bd8f34abac273e48776e` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/com/squareup/okio/okio/3.7.0/okio-3.7.0.pom |
| `xml/maven-poms/io/grpc/grpc-bom/1.61.0/grpc-bom-1.61.0.pom` | web | xml | 6,137 | `08041cd416424d4e8e50c21709b7b63a95ad292d94580fcc404b37d847ca4e86` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/io/grpc/grpc-bom/1.61.0/grpc-bom-1.61.0.pom |
| `xml/maven-poms/io/netty/netty-bom/4.1.106.Final/netty-bom-4.1.106.Final.pom` | web | xml | 13,741 | `d0c56a4fbaeb5c2e2d462d5cdaad2009aeb21a93bcb6ce7521a438a63bc13f6f` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/io/netty/netty-bom/4.1.106.Final/netty-bom-4.1.106.Final.pom |
| `xml/maven-poms/io/netty/netty-parent/4.1.106.Final/netty-parent-4.1.106.Final.pom` | web | xml | 85,174 | `795f1cecd0441c64afaf2e6f10dfb21c246d448f6c4357051edea68e9c3eb365` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/io/netty/netty-parent/4.1.106.Final/netty-parent-4.1.106.Final.pom |
| `xml/maven-poms/junit/junit/4.13.2/junit-4.13.2.pom` | web | xml | 27,018 | `569b6977ee4603c965c1c46c3058fa6e969291b0160eb6964dd092cd89eadd94` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/junit/junit/4.13.2/junit-4.13.2.pom |
| `xml/maven-poms/org/apache/camel/camel-parent/4.3.0/camel-parent-4.3.0.pom` | web | xml | 122,947 | `e94f66442546b54f7f713956802bc047589ac876ceafac2bdf41f2ee245ec2cf` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/camel/camel-parent/4.3.0/camel-parent-4.3.0.pom |
| `xml/maven-poms/org/apache/commons/commons-parent/65/commons-parent-65.pom` | web | xml | 77,926 | `6cf3495fc2e6ac913a2b7f2e03fb5908fb3f229fb06d3358dc45678d5af3e36e` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/commons/commons-parent/65/commons-parent-65.pom |
| `xml/maven-poms/org/apache/flink/flink-parent/1.18.1/flink-parent-1.18.1.pom` | web | xml | 75,208 | `17177c36dca2a9602794e91378236ca57022eae94dd5c9f30400d52b18b7425a` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/flink/flink-parent/1.18.1/flink-parent-1.18.1.pom |
| `xml/maven-poms/org/apache/hadoop/hadoop-project/3.3.6/hadoop-project-3.3.6.pom` | web | xml | 94,176 | `cb7539dbfa84a2a2089a060d25328a2e1f9f45f9e7615e7e155d3fd293480fd9` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/hadoop/hadoop-project/3.3.6/hadoop-project-3.3.6.pom |
| `xml/maven-poms/org/apache/httpcomponents/httpclient/4.5.14/httpclient-4.5.14.pom` | web | xml | 6,623 | `f18355af4cf80a8a4ef04ebd742a47e90a7eaf080c725b2095dbc4fc5dbdefb7` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/httpcomponents/httpclient/4.5.14/httpclient-4.5.14.pom |
| `xml/maven-poms/org/apache/httpcomponents/httpcomponents-client/4.5.14/httpcomponents-client-4.5.14.pom` | web | xml | 15,277 | `5bad1de4f101447659f89d089868ccbad64a68cc503d2d65410b51f6904aa061` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/httpcomponents/httpcomponents-client/4.5.14/httpcomponents-client-4.5.14.pom |
| `xml/maven-poms/org/apache/kafka/kafka-clients/3.6.1/kafka-clients-3.6.1.pom` | web | xml | 1,775 | `503e54099d4669705b6c2b11d0459bd578a01c8143812af3331c21af0bec61f9` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/kafka/kafka-clients/3.6.1/kafka-clients-3.6.1.pom |
| `xml/maven-poms/org/apache/logging/log4j/log4j-bom/2.22.1/log4j-bom-2.22.1.pom` | web | xml | 12,429 | `9f152371e36b8b2ea6eb2c9bd1882760069f36180a6f28177e6a48c2814c0f23` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/logging/log4j/log4j-bom/2.22.1/log4j-bom-2.22.1.pom |
| `xml/maven-poms/org/apache/logging/log4j/log4j/2.22.1/log4j-2.22.1.pom` | web | xml | 36,965 | `ed989b6fb09a256ebd4cfdcc219688ba1c3d6de4b4f3b514542d16563dc29097` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/logging/log4j/log4j/2.22.1/log4j-2.22.1.pom |
| `xml/maven-poms/org/apache/lucene/lucene-core/9.9.2/lucene-core-9.9.2.pom` | web | xml | 2,150 | `f321e75019dcf6983a0a299b65e0825721fe495ca9b9709bf8f228e43c97e9b8` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/lucene/lucene-core/9.9.2/lucene-core-9.9.2.pom |
| `xml/maven-poms/org/apache/maven/maven/3.9.6/maven-3.9.6.pom` | web | xml | 29,434 | `ba0bf325c52954058e9a7029e40273a1fe06be4a50530f6a4eba46c558a1e4ac` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/maven/maven/3.9.6/maven-3.9.6.pom |
| `xml/maven-poms/org/apache/maven/plugins/maven-compiler-plugin/3.12.1/maven-compiler-plugin-3.12.1.pom` | web | xml | 9,682 | `9aa23e44a843062fc1c65ac3b7b7628b13fa5c19511e9ed169c0754804aea853` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/maven/plugins/maven-compiler-plugin/3.12.1/maven-compiler-plugin-3.12.1.pom |
| `xml/maven-poms/org/apache/maven/plugins/maven-surefire-plugin/3.2.5/maven-surefire-plugin-3.2.5.pom` | web | xml | 5,319 | `284c61ddc929bbc9eeba3c8c11213f1f0f7bf0f8aa558067e0f9be3b90c8ddc0` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/maven/plugins/maven-surefire-plugin/3.2.5/maven-surefire-plugin-3.2.5.pom |
| `xml/maven-poms/org/apache/spark/spark-parent_2.13/3.5.0/spark-parent_2.13-3.5.0.pom` | web | xml | 136,280 | `43b365d7bacfaca123fdb9fcc64a8c28318521f8987cebeed0eb450817c4bea5` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/spark/spark-parent_2.13/3.5.0/spark-parent_2.13-3.5.0.pom |
| `xml/maven-poms/org/apache/tomcat/embed/tomcat-embed-core/10.1.18/tomcat-embed-core-10.1.18.pom` | web | xml | 1,780 | `4cfa0d8ab05996914c71facacad4a4da500b6f4351399f5b0c7ac5e2154e2334` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/tomcat/embed/tomcat-embed-core/10.1.18/tomcat-embed-core-10.1.18.pom |
| `xml/maven-poms/org/apache/zookeeper/zookeeper/3.9.1/zookeeper-3.9.1.pom` | web | xml | 11,762 | `c4377e0b02d1c1e506592f710937263658e0cdc876c9a2355f5072b0325e086e` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/apache/zookeeper/zookeeper/3.9.1/zookeeper-3.9.1.pom |
| `xml/maven-poms/org/assertj/assertj-core/3.25.1/assertj-core-3.25.1.pom` | web | xml | 3,822 | `671b44453fcd515dbad7bc52f253fba3cd8907ea437ca6c99b1543d221b6dc27` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/assertj/assertj-core/3.25.1/assertj-core-3.25.1.pom |
| `xml/maven-poms/org/eclipse/jetty/jetty-project/11.0.19/jetty-project-11.0.19.pom` | web | xml | 101,196 | `28489b183b2bb7fa0f602a528f3b028ed83ddeec917bf6a5d16ab78655f29163` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/eclipse/jetty/jetty-project/11.0.19/jetty-project-11.0.19.pom |
| `xml/maven-poms/org/jetbrains/kotlin/kotlin-reflect/1.9.22/kotlin-reflect-1.9.22.pom` | web | xml | 1,376 | `c712e358df7b9318b68f5463971b088673837fc0ca4285d1c382c8102edd6b5f` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/jetbrains/kotlin/kotlin-reflect/1.9.22/kotlin-reflect-1.9.22.pom |
| `xml/maven-poms/org/jetbrains/kotlin/kotlin-stdlib/1.9.22/kotlin-stdlib-1.9.22.pom` | web | xml | 2,847 | `cce2f15285ec8078a37746b57308a054042dd5cc25420c43f73b7857c2468f03` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/jetbrains/kotlin/kotlin-stdlib/1.9.22/kotlin-stdlib-1.9.22.pom |
| `xml/maven-poms/org/sonatype/oss/oss-parent/9/oss-parent-9.pom` | web | xml | 6,569 | `fb40265f982548212ff82e362e59732b2187ec6f0d80182885c14ef1f982827a` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/sonatype/oss/oss-parent/9/oss-parent-9.pom |
| `xml/maven-poms/org/springframework/boot/spring-boot-dependencies/3.2.2/spring-boot-dependencies-3.2.2.pom` | web | xml | 110,774 | `9fab45c3d08470e56b42b6fbf864796dfe2bba343d68cddb020741bfd9205560` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/springframework/boot/spring-boot-dependencies/3.2.2/spring-boot-dependencies-3.2.2.pom |
| `xml/maven-poms/org/springframework/boot/spring-boot-starter-parent/3.2.2/spring-boot-starter-parent-3.2.2.pom` | web | xml | 12,834 | `64d30c72376aacfc5566ba4c8519b91937f41e4823bcd398114dc82b4cfe766a` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/springframework/boot/spring-boot-starter-parent/3.2.2/spring-boot-starter-parent-3.2.2.pom |
| `xml/maven-poms/org/springframework/boot/spring-boot-starter-web/3.2.2/spring-boot-starter-web-3.2.2.pom` | web | xml | 2,931 | `7546baba724d78270e54677bdca68c23b9d49bd608eea4b8be190ba21a286e65` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/springframework/boot/spring-boot-starter-web/3.2.2/spring-boot-starter-web-3.2.2.pom |
| `xml/maven-poms/org/springframework/spring-context/6.1.3/spring-context-6.1.3.pom` | web | xml | 2,769 | `9dab1ce82ecab1cf2b63e06ac8ed57dd0384930788c7e420e5475486f27f6589` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/springframework/spring-context/6.1.3/spring-context-6.1.3.pom |
| `xml/maven-poms/org/springframework/spring-core/6.1.3/spring-core-6.1.3.pom` | web | xml | 2,015 | `e218e29adafcc0512596aa2e4458e8394521d6131491fce63ac7ecc3ed1bbdab` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/springframework/spring-core/6.1.3/spring-core-6.1.3.pom |
| `xml/maven-poms/org/springframework/spring-framework-bom/6.1.3/spring-framework-bom-6.1.3.pom` | web | xml | 5,806 | `a7e6bf5b51181c8086de5d622fb33dcdd63f0febd28ed348a8b7a9707745b92f` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/springframework/spring-framework-bom/6.1.3/spring-framework-bom-6.1.3.pom |
| `xml/maven-poms/org/testng/testng/7.9.0/testng-7.9.0.pom` | web | xml | 2,914 | `1d5e2179e0352be4a99b3d7b6b7bb8728211af007360faf9266681cde8e63412` | Apache-2.0 (POM files from Maven Central) | maven-central | https://repo1.maven.org/maven2/org/testng/testng/7.9.0/testng-7.9.0.pom |
