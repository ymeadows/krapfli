// SPDX-License-Identifier: MIT
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { test } from 'node:test';
import { build } from 'vite';
import { rollup } from 'rollup';
import krapfli from '../index.js';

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

function logger(lines) {
  const keep = (m) => { lines.push(m); };
  return { info: keep, warn: keep, warnOnce: keep, error: keep, clearScreen() {}, hasErrorLogged: () => false, hasWarned: false };
}

function project() {
  const root = fs.mkdtempSync(path.join(fs.realpathSync(process.env.TMPDIR || '/tmp'), 'krapfli-vite-'));
  fs.mkdirSync(path.join(root, 'public'));
  fs.writeFileSync(path.join(root, 'index.html'), `<!doctype html><html><body><script type="module" src="/main.js"></script></body></html>`);
  fs.writeFileSync(path.join(root, 'main.js'), `console.log(${JSON.stringify(words(600))});\n`);
  fs.writeFileSync(path.join(root, 'public', 'extra.json'), JSON.stringify({ text: words(500, 3) }));
  return root;
}

const pluginOptions = (root, extra = {}) => ({ effort: 1, concurrency: 1, cacheDir: path.join(root, '.krapfli-cache'), ...extra });

function allFiles(dir) {
  return fs.readdirSync(dir, { recursive: true }).map(String);
}

function assertBrMatches(dir, rel) {
  const decoded = zlib.brotliDecompressSync(fs.readFileSync(path.join(dir, `${rel}.br`)));
  assert.ok(decoded.equals(fs.readFileSync(path.join(dir, rel))), `${rel}.br decodes to ${rel}`);
}

test('vite build compresses bundle files and the public dir, honoring outDir, and logs one line', async () => {
  const root = project();
  const lines = [];
  await build({
    root,
    logLevel: 'info',
    customLogger: logger(lines),
    build: { outDir: 'out dir' },
    plugins: [krapfli(pluginOptions(root))],
  });
  const out = path.join(root, 'out dir');
  const files = allFiles(out);
  const js = files.find((f) => f.endsWith('.js'));
  assert.ok(js, 'a js file was emitted');
  assertBrMatches(out, js);
  assertBrMatches(out, 'extra.json'); // came from the public dir
  assert.equal(files.some((f) => f.endsWith('.tmp')), false);
  assert.equal(fs.existsSync(path.join(root, 'dist')), false);
  const summaries = lines.filter((l) => l.includes('krapfli:'));
  assert.equal(summaries.length, 1, `one summary line, got ${JSON.stringify(summaries)}`);
});

test('source maps are not compressed by default', async () => {
  const root = project();
  await build({ root, logLevel: 'silent', build: { sourcemap: true }, plugins: [krapfli(pluginOptions(root))] });
  const files = allFiles(path.join(root, 'dist'));
  assert.ok(files.some((f) => f.endsWith('.js.map')), 'a source map was emitted');
  assert.ok(files.some((f) => f.endsWith('.js.br')));
  assert.deepEqual(files.filter((f) => f.endsWith('.map.br')), []);
});

test('warns when HTML with a CSP nonce placeholder is compressed, and only then', async () => {
  const warnings = async (cspNonce, extra) => {
    const root = project();
    const lines = [];
    const customLogger = { ...logger([]), warn: (m) => { lines.push(m); } };
    await build({ root, customLogger, html: { cspNonce }, plugins: [krapfli(pluginOptions(root, { minSize: 1, ...extra }))] });
    return lines.filter((l) => l.includes('cspNonce'));
  };
  assert.equal((await warnings('NONCE', {})).length, 1);
  assert.deepEqual(await warnings('NONCE', { include: ['js'] }), []);
  assert.deepEqual(await warnings(undefined, {}), []);
});

test('second vite build hits the cache', async () => {
  const root = project();
  const lines = [];
  for (let i = 0; i < 2; i++) {
    await build({ root, customLogger: logger(lines), plugins: [krapfli(pluginOptions(root))] });
  }
  const summaries = lines.filter((l) => l.includes('krapfli:'));
  assert.match(summaries[0], /0 cache hits/);
  assert.doesNotMatch(summaries[1], /, 0 cache hits/);
});

test('SSR builds are skipped by default and compressed with ssr: true', async () => {
  const root = project();
  fs.writeFileSync(path.join(root, 'server.js'), `export default ${JSON.stringify(words(600, 5))};\n`);
  const run = (ssr) => build({
    root,
    logLevel: 'silent',
    build: { ssr: 'server.js', outDir: ssr ? 'ssr-on' : 'ssr-off', copyPublicDir: false },
    plugins: [krapfli(pluginOptions(root, ssr ? { ssr: true } : {}))],
  });
  await run(false);
  assert.equal(allFiles(path.join(root, 'ssr-off')).some((f) => f.endsWith('.br')), false);
  await run(true);
  assert.equal(allFiles(path.join(root, 'ssr-on')).some((f) => f.endsWith('.br')), true);
});

test('enabled: false does nothing', async () => {
  const root = project();
  await build({ root, logLevel: 'silent', plugins: [krapfli(pluginOptions(root, { enabled: false }))] });
  assert.equal(allFiles(path.join(root, 'dist')).some((f) => f.endsWith('.br')), false);
});

test('plain Rollup: output.dir is compressed', async () => {
  const root = project();
  const bundle = await rollup({ input: path.join(root, 'main.js'), plugins: [krapfli(pluginOptions(root))] });
  await bundle.write({ dir: path.join(root, 'rollup-out') });
  await bundle.close();
  const out = path.join(root, 'rollup-out');
  assertBrMatches(out, 'main.js');
});
