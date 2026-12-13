# Build-tool integrations

krapfli compresses one file per invocation and is slow by design (roughly 4x to 12x the CPU of
`brotli -q 11` at efforts 1 to 5). It fits assets that are compressed once and served many times. The
integrations in [`integrations/`](../../integrations) therefore do three things for you: they run
several krapfli processes in parallel, they cache results by content, and they skip files that
would not get smaller.

Effort 5 is the recommended trade. Effort 1 is the fastest preset. Effort 10 costs over three times
the CPU of effort 5 for a small extra gain.

## Index

| Guide | Use it for |
| --- | --- |
| [vite.md](vite.md) | Vite builds (`vite-plugin-krapfli`) |
| [rollup.md](rollup.md) | Plain Rollup builds (same plugin) |
| [webpack.md](webpack.md) | webpack 5, including Next.js static export |
| [esbuild-and-scripts.md](esbuild-and-scripts.md) | esbuild, `package.json` scripts, Makefiles, shell recipes |
| [astro-sveltekit-others.md](astro-sveltekit-others.md) | Astro, SvelteKit, and other Vite-based tools |
| [ci.md](ci.md) | GitHub Actions with caching |
| [serving.md](serving.md) | Serving the `.br` files correctly |

## 1. Install the binary

```sh
cargo install --locked --git https://github.com/ymeadows/krapfli krapfli-cli
```

This needs a Rust toolchain and a C compiler. A prebuilt binary from GitHub Releases will also work
once releases are published. Put it on `PATH`, or point the `KRAPFLI_BIN` environment variable at it.
The Node packages find it in that order: the `binary` option, `KRAPFLI_BIN`, then `PATH`.

## 2. Install the npm packages (from a checkout)

The npm packages are **not published yet**. Until they are, use them from a checkout:

```sh
git clone https://github.com/ymeadows/krapfli
npm install --save-dev /path/to/krapfli/integrations/node          # krapfli, krapfli-dir
npm install --save-dev /path/to/krapfli/integrations/node /path/to/krapfli/integrations/vite     # Vite plugin
npm install --save-dev /path/to/krapfli/integrations/node /path/to/krapfli/integrations/webpack  # webpack plugin
```

Install the Node package in the same command as a plugin, because the plugins depend on `krapfli` and
that package is not on the registry. The `krapfli-dir` command then runs as `npx krapfli-dir`.

## What every integration does

- Compresses files with these extensions by default: js, mjs, cjs, css, html, htm, svg, json, xml,
  txt, wasm, map, ttf, otf, eot, ico, webmanifest.
- Skips files under 1024 bytes.
- Writes `file.br` next to `file`, only when it is smaller than the original. A stale `file.br` from
  an earlier build is removed in that case.
- Runs up to half the cores in parallel, each krapfli process with `--threads 1`.
- Caches in `node_modules/.cache/krapfli`, keyed on the SHA-256 of the file, the krapfli version, and the effort.
- Verifies every `.br` before it is written: it is decoded and must equal the input byte for byte.
  A cache entry that fails (poisoned, corrupt, a decompression bomb, a symlink) is treated as a miss
  and replaced. Output from the binary that fails verification stops the build with
  `KRAPFLI_VERIFY_FAILED`. See "Cache trust" below.
- Never follows symbolic links, never overwrites a file that does not end in `.br`, and writes through
  a temp file plus rename.

Cache trust: the cache directory is a plain folder of `.br` files, and anyone who can write to it
(a compromised dev dependency, a restored shared CI cache) could otherwise choose bytes that ship
in your build. The packages therefore trust nothing in it. Entries are opened without following
symlinks, must be regular files of plausible size, and are decoded (with output capped at the input
size) and compared to the source before use. The `verify: false` option (`--no-verify` on
`krapfli-dir`) skips this for speed and is unsafe with any cache that untrusted code can write to.
Verification costs about 1 ms per 300 KB file on a cache hit and is lost in the noise on a miss.

See [integrations/node/README.md](../../integrations/node/README.md) for the full option list.

Compressing alone does nothing for visitors. Your server must send the `.br` file, as described in
[serving.md](serving.md).
