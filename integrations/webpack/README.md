# krapfli-webpack-plugin

webpack 5 plugin that precompresses emitted files to `.br` with
[krapfli](https://github.com/ymeadows/krapfli). It wraps the [`krapfli`](../node) Node package,
which does the caching, parallelism, and safe file handling.

> **Not published yet.** Use it from a checkout of the repository, as described below.

## Install

Install the `krapfli` binary (`cargo install --locked --git https://github.com/ymeadows/krapfli krapfli-cli`),
then add both packages from a checkout, in one command:

```sh
npm install --save-dev /path/to/krapfli/integrations/node /path/to/krapfli/integrations/webpack
```

## Use

```js
// webpack.config.js
const KrapfliWebpackPlugin = require('krapfli-webpack-plugin');

module.exports = {
  mode: 'production',
  plugins: [new KrapfliWebpackPlugin({ effort: 5 })],
};
```

The plugin runs in the `afterEmit` hook and compresses `output.path` (override with `outDir`). It does
nothing when the compilation has errors, and in watch mode or under a dev server unless you pass
`watch: true`. It logs one summary line through webpack's infrastructure logger, which webpack shows at its default `info` level.

Options are those of the Node package (`effort`, `minSize`, `include`, `concurrency`, `threads`,
`cacheDir`, `binary`) plus `enabled`, `watch`, and `outDir`. The cache defaults to
`node_modules/.cache/krapfli` under webpack's `context`.

## Next.js static export

Next.js writes its static export to `out/` after webpack finishes, so this plugin cannot see those
files. Run `krapfli-dir` after the build instead:

```json
{ "scripts": { "build": "next build", "postbuild": "krapfli-dir out --effort 5" } }
```

The same applies to other webpack-based tools that copy files after the webpack run.

## Tests

```sh
npm test
```

Runs real webpack builds of a tiny project with the real binary at effort 1.
