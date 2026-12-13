# Rollup

The Vite plugin is a standard Rollup plugin in the `closeBundle` and `writeBundle` hooks, so it also
works from plain Rollup. This is covered by an automated test that runs a Rollup build.

```js
// rollup.config.js
import krapfli from 'vite-plugin-krapfli';

export default {
  input: 'src/main.js',
  output: { dir: 'dist' },
  plugins: [krapfli({ effort: 5 })],
};
```

Install it as described in [README.md](README.md); `vite` itself is an optional peer dependency and
is not needed for Rollup.

## How it finds the output

Rollup has no `build.outDir`. The plugin records each `output.dir` (or the folder containing
`output.file`) in `writeBundle`, then compresses those directories in `closeBundle`. You can pass
`outDir` to choose a directory yourself.

## Limits

- Only the directories Rollup wrote are compressed. Files copied in by another tool after Rollup
  finishes, such as a static assets folder copied by a shell script, are not seen. Run
  `krapfli-dir` after the copy instead ([esbuild-and-scripts.md](esbuild-and-scripts.md)).
- With `output.file`, the whole containing folder is scanned, not just the single file.
- In watch mode the plugin compresses after each write. Use `enabled: false` for development.
- The summary line goes through Rollup's `this.info`.
