# krapfli (Node API and `krapfli-dir`)

Precompress build output to `.br` files with [krapfli](https://github.com/ymeadows/krapfli),
an ultra-high-effort Brotli encoder. The output is standard Brotli, so every browser, CDN, and
`brotli -d` reads it. krapfli is slow by design (roughly 4x to 12x the CPU of `brotli -q 11` at
efforts 1 to 5), so this package caches results and runs several files at once.

> **Not published yet.** These packages are not on the npm registry. Use them from a checkout
> of the repository, as described below.

## Prerequisites

Node 20 or newer and the `krapfli` binary:

```sh
cargo install --locked --git https://github.com/ymeadows/krapfli krapfli-cli
```

A prebuilt binary from GitHub Releases works too, once releases are published. The package
looks for the binary in this order: the `binary` option, the `KRAPFLI_BIN` environment
variable, then `krapfli` on `PATH`. If none is found it throws an error with these install
instructions.

## Install from a checkout

```sh
git clone https://github.com/ymeadows/krapfli
npm install --save-dev /path/to/krapfli/integrations/node
```

## Command line

```sh
npx krapfli-dir dist --effort 5
```

```
krapfli-dir [options] DIR [DIR...]
  --effort N         krapfli effort preset (default 5)
  --min-size BYTES   skip files smaller than this (default 1024)
  --concurrency N    krapfli processes at once (default: half the cores)
  --include LIST     comma-separated extensions
  --cache-dir DIR    cache directory (default node_modules/.cache/krapfli)
  --no-cache         disable the cache
  --no-verify        skip verifying each .br against its input (UNSAFE with untrusted caches)
  --binary PATH      krapfli binary
  --quiet            print nothing on success
```

Exit codes: 0 success, 1 runtime error (for example a missing binary), 2 usage error.

## API

```js
import { compressDirectory, compressFiles, compressFile, findBinary, formatSummary } from 'krapfli';

const summary = await compressDirectory('dist', { effort: 5 });
console.log(formatSummary(summary));
// krapfli: 12 files, 1.2 MB to 980.0 KB (-18.3%), 10 cache hits, 2 skipped
```

- `findBinary({ binary })` returns the executable path or throws `KrapfliError` (code `KRAPFLI_NOT_FOUND`).
- `compressFile(input, output, options)` compresses one file. `output` must end in `.br`.
- `compressFiles(files, options)` compresses `file` to `file.br` for each regular file in the list.
  No extension filter applies, because an explicit list is trusted.
- `compressDirectory(dir, options)` walks `dir` and compresses files whose extension matches `include`.

Options:

| Option | Default | Meaning |
| --- | --- | --- |
| `effort` | `5` | krapfli effort preset. |
| `minSize` | `1024` | Skip files smaller than this many bytes. |
| `include` | js, mjs, cjs, css, html, htm, svg, json, xml, txt, wasm, map, ttf, otf, eot, ico, webmanifest | Extensions, or a function that receives the relative path and returns a boolean. Directory walks only. |
| `concurrency` | half the cores, at least 1 | Maximum krapfli processes at once. |
| `threads` | `1` | `--threads` for each process, so processes do not oversubscribe the machine. |
| `cacheDir` | `node_modules/.cache/krapfli` | Cache directory, relative to the working directory. `false` disables the cache. |
| `verify` | `true` | Decode each `.br` and require it to equal the input before it is written. `false` is unsafe with a cache that untrusted code can write to. |
| `binary` | none | Path to the executable. |

The summary has `files` (written), `considered`, `skipped`, `bytesBefore`, `bytesAfter`
(both over written files only), `cacheHits`, and per-file `results`. See `index.d.ts`.

## Behavior and safety

- **Cache.** The key is the SHA-256 of the input bytes plus the `encoder_fingerprint` reported by
  `krapfli --version --json` plus the effort. The fingerprint changes whenever krapfli's output
  may change, not only on releases. Thread count is not part of the key because krapfli output does not depend on it.
  Entries are written atomically. A read-only or missing cache directory never fails a build.
- **The cache is not trusted.** The cache directory (default `node_modules/.cache/krapfli`) can be
  written by anything that runs in your project or restores a shared CI cache. With `verify` on
  (the default), every `.br` is checked before it is written to your build output: it is decoded
  with `zlib.brotliDecompressSync`, capped at the input's length so a decompression bomb cannot
  exhaust memory, and compared byte for byte with the source. A cache entry that fails is treated
  as a miss, recompressed, and overwritten. Entries are opened with `O_NOFOLLOW`, must be regular
  files (checked on the opened descriptor), and are rejected if larger than the input plus 25%
  and 4 KB. Cache files are written with exclusive temp names and renamed into place, so a planted
  symlink is replaced and never written through. The cache directory is created with mode 0700.
- **Binary output is verified too.** If the output of the binary fails the same check, the
  build throws a `KrapfliError` with code `KRAPFLI_VERIFY_FAILED` and writes nothing: the
  executable found via `binary`, `KRAPFLI_BIN`, or `PATH` is not behaving like krapfli. The binary
  itself is still trusted to run, so keep it out of locations others can write.
- **`verify: false` is unsafe with untrusted caches.** It skips decoding and trusts any entry
  that passes the file-type and size checks. Use it only when the cache directory is private to
  the build. Verification costs about 1 ms per 300 KB file on a cache hit (measured at effort 1)
  and is under 5% of a cache miss.
- **Only smaller.** A `.br` is written only when it is smaller than the input. If it would not be, no
  file is written and a stale `file.br` from an earlier build is removed.
- **Atomic writes.** Output goes to a temp file in the same directory and is renamed into place, so a
  crash never leaves a truncated `.br`. Nothing that does not end in `.br` is ever written or overwritten.
- **Untrusted names.** krapfli is run with an argument array (never a shell). File contents go over
  standard input and the result comes back over standard output, so a file name never reaches the
  krapfli command line. Names with spaces, quotes, and leading dashes are fine.
- **Symlinks.** Directory walks never follow symbolic links, to files or directories, and symlinked
  files are skipped. Files are opened with `O_NOFOLLOW` where the platform has it. The package assumes
  the directory is not being modified by an untrusted process while it runs.
- **Memory.** Each file is held in memory while it is compressed, together with its result.

## Tests

```sh
npm test
```

The tests run the real binary on tiny fixtures at effort 1. They use `KRAPFLI_BIN`, or
`target/release/krapfli` in the checkout, and need no network.
