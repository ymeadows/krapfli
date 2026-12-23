# vite-plugin-krapfli

Vite plugin (also usable from plain Rollup) that precompresses build output to `.br` files with
[krapfli](https://github.com/ymeadows/krapfli). It is a thin wrapper over the
[`krapfli`](../node) Node package, which does the caching, parallelism, and safe file handling.

## Install

```sh
npm install --save-dev vite-plugin-krapfli
```

This also installs the `krapfli` package with its binary for Linux or macOS (x64 or arm64).

## Use

```js
// vite.config.js
import { defineConfig } from 'vite';
import krapfli from 'vite-plugin-krapfli';

export default defineConfig({
  plugins: [krapfli({ effort: 5 })],
});
```

- Runs only for `vite build` (`apply: 'build'`), in `closeBundle`, after every file, including the
  `public` directory, is on disk.
- Compresses `build.outDir` (override with `outDir`).
- Skips SSR builds unless you pass `ssr: true`.
- Logs one summary line through Vite's logger.
- Works with Vite 5 and newer. Tested with Vite 8. Vite 5.4 was also checked by hand.

All options of the Node package are accepted (`effort`, `minSize`, `include`, `concurrency`,
`threads`, `cacheDir`, `binary`). The cache defaults to `node_modules/.cache/krapfli` under the Vite
root. Extra options: `enabled` (set `false` to turn the plugin off), `ssr`, and `outDir`.

## HTML that the server changes

Do not compress HTML that your server edits in each response, for example to fill in a CSP nonce. It
cannot edit a `.br` file, so visitors would get the unfilled placeholder. Leave `html` out:

```js
krapfli({ include: ['js', 'css', 'svg'] })
```

The plugin warns about this when Vite's `html.cspNonce` is set and HTML files were compressed.

## Plain Rollup

```js
// rollup.config.js
import krapfli from 'vite-plugin-krapfli';

export default {
  input: 'src/main.js',
  output: { dir: 'dist' },
  plugins: [krapfli()],
};
```

Rollup calls `closeBundle` after writing. The plugin remembers each `output.dir` (or the folder of
`output.file`) from `writeBundle` and compresses it. Files that other tools copy into the directory
after Rollup finishes are not seen; use `krapfli-dir` for those.

## Tests

```sh
npm test
```

Runs Vite and Rollup builds of a tiny project with the real binary at effort 1.
