# Vite

`vite-plugin-krapfli` precompresses the build output. It is a thin wrapper over the Node package.
See [README.md](README.md) for installation.

```js
// vite.config.js
import { defineConfig } from 'vite';
import krapfli from 'vite-plugin-krapfli';

export default defineConfig({
  plugins: [krapfli({ effort: 5 })],
});
```

## Behavior

- Runs only for `vite build` (`apply: 'build'`).
- Runs in `closeBundle`, after all files are on disk. That includes files copied from the `public`
  directory, which a `generateBundle`-time plugin cannot see.
- Compresses `build.outDir`, resolved against the Vite root. Override with the `outDir` option.
- Skips SSR builds (`build.ssr`). Pass `ssr: true` to compress them too.
- Logs one line, for example `krapfli: 12 files, 1.2 MB to 980.0 KB (-18.3%), 10 cache hits, 2 skipped (dist)`.
- Needs Vite 5 or newer. The automated tests run Vite 8. Vite 5.4 was checked by hand with a one-off build.

## Options

All options of the Node package: `effort` (default 5), `minSize`, `include`, `concurrency`,
`threads`, `cacheDir` (default `node_modules/.cache/krapfli` under the Vite root, `false` to
disable), `binary`. Plus `enabled`, `ssr`, and `outDir`.

```js
krapfli({
  effort: 5,
  include: ['js', 'css', 'html', 'svg', 'wasm'],
  minSize: 2048,
})
```

Source maps are not compressed by default. See [serving.md](serving.md#files-to-leave-uncompressed).

## HTML that the server changes

Do not compress HTML that your server edits in each response, for example to fill in a CSP nonce. It
cannot edit a `.br` file, so visitors would get the unfilled placeholder. Leave `html` out:

```js
krapfli({ include: ['js', 'css', 'svg'] })
```

The plugin warns about this when Vite's `html.cspNonce` is set and HTML files were compressed.

## Tips

- Cache the cache directory in CI. See [ci.md](ci.md).
- Compress only in CI or release builds: `krapfli({ enabled: !!process.env.CI })`.
- If a Vite-based tool already writes `.br` files, do not stack two compressors. See
  [astro-sveltekit-others.md](astro-sveltekit-others.md).
- Then configure your server: [serving.md](serving.md).
