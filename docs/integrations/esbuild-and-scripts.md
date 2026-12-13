# esbuild, package scripts, and shell recipes

esbuild has no post-build plugin hook that sees the final directory, and many projects build with a
script. For all of these, run a post-build step on the output directory.

## `krapfli-dir` as a post-build step

```json
{
  "scripts": {
    "build": "esbuild src/main.js --bundle --minify --outdir=dist && krapfli-dir dist --effort 5"
  }
}
```

Or from a script, with the Node API:

```js
import * as esbuild from 'esbuild';
import { compressDirectory, formatSummary } from 'krapfli';

await esbuild.build({ entryPoints: ['src/main.js'], bundle: true, minify: true, outdir: 'dist' });
console.log(formatSummary(await compressDirectory('dist', { effort: 5 })));
```

`krapfli-dir` takes the options in [integrations/node/README.md](../../integrations/node/README.md).
It exits 1 on failure, so `&&` chains stop the build.

## Rspack, Rsbuild, Parcel, Bun, and Gulp

There is no krapfli plugin for these tools. Run the build, then compress its output directory
as a post-build step, either with `krapfli -r --if-smaller --force DIR` (see the next section) or
with `krapfli-dir DIR` from an npm script, a Gulp task, or a Bun script. For example, in
`package.json`: `"build": "rsbuild build && krapfli-dir dist"`. The webpack plugin in this
repository has not been tested with Rspack, so do not assume it works there even though Rspack
aims to be webpack-compatible. None of these tools has been tried with krapfli in this repository;
the post-build commands themselves do not depend on the build tool.

## Plain shell recipes

The simplest recipe needs no wrapper. krapfli walks the directory itself, compresses files in
parallel, skips files that would not shrink, and exits 1 if any file failed:

```sh
krapfli -r --if-smaller --min-size 1K --force dist
```

It compresses every file under `dist` (except existing `.br` files; symbolic links are not
followed).

Which flag to use on repeat builds:

- `--force` (above) is the correct default. It recompresses every file and replaces each
  existing `.br`, so no `.br` is ever left stale after its input changed. Use it whenever an
  input can change while keeping its name (`dist/app.js`, `dist/index.html`).
- `--skip-existing` keeps every `.br` that already exists and compresses only the files that
  have none, so a repeat run is fast. It checks only that the `.br` exists, not that it is
  newer than its input, so it is correct only when an existing `.br` cannot be stale: when
  every file name contains a content hash (`app.3f9a2c.js`, so changed content means a new
  name), or to resume a run that was interrupted or partly failed with the inputs unchanged:

  ```sh
  krapfli -r --if-smaller --min-size 1K --skip-existing dist
  ```

- Neither flag removes a `.br` whose input was deleted. Clean the output directory before the
  build (esbuild, Vite, and webpack can do this) if that matters.
- For a per-file freshness check, use the Makefile recipe below (Make compares modification
  times) or `krapfli-dir`, which caches by content. Add `--json --quiet` for one JSON object per file on standard output; see
[docs/CLI.md](../CLI.md). To choose files by extension, let `find` pick them. These recipes use `-print0` and `xargs -0` so file names
with spaces, quotes, or newlines are handled safely. `find` prints paths that start with the directory
you gave it (for example `dist/-x.js`), and the recipes also pass `--` before the input, so a name
that begins with a dash is never read as an option.

Sequential:

```sh
find dist -type f \( -name '*.js' -o -name '*.css' -o -name '*.html' -o -name '*.svg' -o -name '*.json' -o -name '*.wasm' \) \
  -size +1023c -print0 |
  xargs -0 -n 1 sh -c 'krapfli --effort 5 --threads 1 -f -o "$1.br" -- "$1"' sh
```

Parallel, four processes at a time (`-P`). Keep `--threads 1` so the processes do not oversubscribe the machine:

```sh
find dist -type f \( -name '*.js' -o -name '*.css' -o -name '*.html' -o -name '*.svg' -o -name '*.json' -o -name '*.wasm' \) \
  -size +1023c -print0 |
  xargs -0 -n 1 -P 4 sh -c 'krapfli --effort 5 --threads 1 -f -o "$1.br" -- "$1"' sh
```

The file name is passed as `$1` and always quoted, never spliced into the command string. Give
`find` a directory path such as `dist` or `./dist`.

Notes on these recipes:

- They do not cache, so every run recompresses everything. Use `krapfli-dir` when you want a cache.
- They write `.br` even when it would not be smaller than the original. krapfli never exceeds
  `brotli -q 11`, but a tiny or already-compressed file can still end up larger than its input.
  Add `--if-smaller` to skip those files, or use `krapfli-dir`.
- `-f` replaces an existing `.br`. krapfli never replaces its input. Use `--skip-existing`
  instead of `-f` only under the conditions above.

## Makefile

```make
ASSETS := $(shell find dist -type f \( -name '*.js' -o -name '*.css' -o -name '*.html' \) -size +1023c)
BR := $(ASSETS:=.br)

dist/%.br: dist/%
	krapfli --effort 5 --threads 1 -f -o $@ -- $<

compress: $(BR)
```

Run it with `make -j4 compress`. Make is incremental: it only recompresses files that changed
since their `.br` was written. This recipe does not handle file names with spaces, because Make
does not. Use `krapfli-dir` or the `xargs -0` recipe for those.

## Rust, Go, or Python builds

Anything that can run a command can run `krapfli` directly. For a one-off file:

```sh
krapfli --effort 5 -o dist/app.wasm.br dist/app.wasm
```
