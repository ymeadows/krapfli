// SPDX-License-Identifier: MIT
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { createRequire } from 'node:module';
import { test } from 'node:test';
import webpack from 'webpack';

const require = createRequire(import.meta.url);
const KrapfliWebpackPlugin = require('../index.cjs');

const BIN = process.env.KRAPFLI_BIN || new URL('../../../target/release/krapfli', import.meta.url).pathname;
if (!fs.existsSync(BIN)) throw new Error(`krapfli binary not found at ${BIN}; build it or set KRAPFLI_BIN`);
process.env.KRAPFLI_BIN = BIN;

function words(n, seed = 1) {
  const w = ['alpha', 'beta', 'gamma', 'delta', 'function', 'return', 'const', 'value'];
  let x = seed;
  const out = [];
  for (let i = 0; i < n; i++) {
    x = (x * 1103515245 + 12345) & 0x7fffffff;
    out.push(`${w[x % w.length]}${(x >> 8) % 90}`);
  }
  return out.join(' ');
}

function project() {
  const root = fs.mkdtempSync(path.join(fs.realpathSync(process.env.TMPDIR || '/tmp'), 'krapfli-webpack-'));
  fs.writeFileSync(path.join(root, 'entry.js'), `console.log(${JSON.stringify(words(600))});\n`);
  return root;
}

function run(config) {
  return new Promise((resolve, reject) => {
    const compiler = webpack(config);
    compiler.run((err, stats) => {
      compiler.close(() => {
        if (err) return reject(err);
        if (stats.hasErrors()) return reject(new Error(stats.toString({ all: false, errors: true })));
        resolve({ stats, compiler });
      });
    });
  });
}

const baseConfig = (root, plugin, extra = {}) => ({
  context: root,
  mode: 'production',
  entry: './entry.js',
  output: { path: path.join(root, 'out dir'), filename: 'bundle.js' },
  infrastructureLogging: { level: 'info', stream: extra.stream },
  plugins: [plugin],
  ...extra.config,
});

const opts = (root, extra = {}) => ({ effort: 1, concurrency: 1, cacheDir: path.join(root, '.cache'), ...extra });

test('webpack emits bundle.js.br in output.path that decodes to bundle.js', async () => {
  const root = project();
  const chunks = [];
  const stream = { write: (s) => { chunks.push(String(s)); return true; } };
  await run(baseConfig(root, new KrapfliWebpackPlugin(opts(root)), { stream }));
  const out = path.join(root, 'out dir');
  const decoded = zlib.brotliDecompressSync(fs.readFileSync(path.join(out, 'bundle.js.br')));
  assert.ok(decoded.equals(fs.readFileSync(path.join(out, 'bundle.js'))));
  assert.equal(fs.readdirSync(out).some((f) => f.endsWith('.tmp')), false);
  assert.equal(chunks.filter((c) => c.includes('krapfli:')).length, 1);
});

test('second webpack run hits the cache', async () => {
  const root = project();
  const chunks = [];
  const stream = { write: (s) => { chunks.push(String(s)); return true; } };
  for (let i = 0; i < 2; i++) await run(baseConfig(root, new KrapfliWebpackPlugin(opts(root)), { stream }));
  const lines = chunks.filter((c) => c.includes('krapfli:'));
  assert.equal(lines.length, 2);
  assert.match(lines[0], /0 cache hits/);
  assert.doesNotMatch(lines[1], /, 0 cache hits/);
});

test('enabled: false and compile errors do nothing', async () => {
  const root = project();
  await run(baseConfig(root, new KrapfliWebpackPlugin(opts(root, { enabled: false }))));
  assert.equal(fs.existsSync(path.join(root, 'out dir', 'bundle.js.br')), false);
  fs.writeFileSync(path.join(root, 'bad.js'), 'import "./missing-module";\n');
  await assert.rejects(run(baseConfig(root, new KrapfliWebpackPlugin(opts(root)), { config: { entry: './bad.js', output: { path: path.join(root, 'bad-out') } } })));
  assert.equal(fs.existsSync(path.join(root, 'bad-out', 'main.js.br')), false);
});
