# webpack and Next.js

`krapfli-webpack-plugin` supports webpack 5. See [README.md](README.md) for installing the binary and
the packages (not published yet, so install from a checkout).

```js
// webpack.config.js
const KrapfliWebpackPlugin = require('krapfli-webpack-plugin');

module.exports = {
  mode: 'production',
  plugins: [new KrapfliWebpackPlugin({ effort: 5 })],
};
```

The plugin is CommonJS, so `require` works on every supported Node version. From ESM use
`import KrapfliWebpackPlugin from 'krapfli-webpack-plugin'`.

## Behavior

- Runs in the `afterEmit` hook, after webpack has written files to `output.path`, and compresses that
  directory (override with `outDir`).
- Does nothing if the compilation has errors.
- Does nothing in watch mode or under a dev server (which writes to memory) unless you pass `watch: true`.
- Logs one summary line through webpack's infrastructure logger.
- Options are the same as the Node package, plus `enabled`, `watch`, and `outDir`. The cache defaults
  to `node_modules/.cache/krapfli` under webpack's `context`.

Files that other tools copy into `output.path` after webpack finishes are not seen. Use `krapfli-dir`
as a post-build step for those.

## Next.js static export

With `output: 'export'`, Next.js runs webpack (or its own bundler) into `.next` and then writes the
static site to `out/`. A webpack plugin added through `next.config.js` only sees the `.next`
compilation, not `out/`. Compress `out/` with `krapfli-dir` after the build:

```json
{
  "scripts": {
    "build": "next build",
    "postbuild": "krapfli-dir out --effort 5"
  }
}
```

`npm run build` runs `postbuild` automatically. Your host must then serve the `.br` files: see
[serving.md](serving.md). The same post-build approach works for other webpack-based tools (Create
React App eject, Angular CLI output, Vue CLI) and for tools that do not use webpack at all.
Check your framework's documentation for the name of its output directory.
