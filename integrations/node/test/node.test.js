// SPDX-License-Identifier: MIT
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import crypto from 'node:crypto';
import zlib from 'node:zlib';
import {
  bundledBinary, compressDirectory, compressFile, compressFiles, defaultConcurrency, findBinary, formatSummary, KrapfliError,
} from '../index.js';
import { assertDecodesTo, leftoverTemps, sampleText, tempDir, testBinary } from './_helpers.js';

const BIN = testBinary();
process.env.KRAPFLI_BIN = BIN;
const execFileP = promisify(execFile);
const base = (dir, extra = {}) => ({ effort: 1, concurrency: 2, cacheDir: path.join(dir, '.cache'), ...extra });

test('findBinary: option, then env, then bundled, then PATH, else a clear error', () => {
  assert.equal(findBinary({ binary: BIN }), BIN);
  assert.equal(findBinary(), BIN); // KRAPFLI_BIN
  const savedBin = process.env.KRAPFLI_BIN;
  const savedPath = process.env.PATH;
  try {
    delete process.env.KRAPFLI_BIN;
    process.env.PATH = path.dirname(BIN);
    assert.equal(findBinary(), BIN);
    process.env.PATH = tempDir();
    assert.throws(() => findBinary(), (e) => {
      assert.ok(e instanceof KrapfliError);
      assert.equal(e.code, 'KRAPFLI_NOT_FOUND');
      assert.match(e.message, /https:\/\/github\.com\/ymeadows\/krapfli#install/);
      return true;
    });
    assert.throws(() => findBinary({ binary: '/nonexistent/krapfli' }), /not found or not executable/);
    process.env.KRAPFLI_BIN = '/nonexistent/krapfli';
    assert.throws(() => findBinary(), /KRAPFLI_BIN/);
  } finally {
    process.env.KRAPFLI_BIN = savedBin;
    process.env.PATH = savedPath;
  }
});

test('findBinary does not take the launcher in node_modules/.bin for the native binary', () => {
  const dir = path.join(tempDir(), 'node_modules', '.bin');
  fs.mkdirSync(dir, { recursive: true });
  fs.symlinkSync(BIN, path.join(dir, 'krapfli'));
  const { KRAPFLI_BIN: savedBin, PATH: savedPath } = process.env;
  try {
    delete process.env.KRAPFLI_BIN;
    process.env.PATH = dir;
    assert.throws(() => findBinary(), { code: 'KRAPFLI_NOT_FOUND' });
  } finally {
    process.env.KRAPFLI_BIN = savedBin;
    process.env.PATH = savedPath;
  }
});

test('bundledBinary: the platform package if it is installed, else null', () => {
  const dir = tempDir();
  fs.mkdirSync(path.join(dir, 'bin'));
  fs.copyFileSync(BIN, path.join(dir, 'bin', 'krapfli'));
  const resolve = (id) => {
    assert.equal(id, `@ymeadows/krapfli-${process.platform}-${process.arch}/package.json`);
    return path.join(dir, 'package.json');
  };
  assert.equal(bundledBinary(resolve), path.join(dir, 'bin', 'krapfli'));
  assert.equal(bundledBinary(() => { throw new Error('not installed'); }), null);
});

test('krapfli launcher passes arguments, output, and the exit status through', async () => {
  const launcher = path.resolve(import.meta.dirname, '../bin/krapfli.js');
  const { stdout } = await execFileP(process.execPath, [launcher, '--version']);
  assert.match(stdout, /^krapfli \d/);
  await assert.rejects(execFileP(process.execPath, [launcher, '--no-such-option']), { code: 2 });
  await assert.rejects(
    execFileP(process.execPath, [launcher, '--version'], { env: { ...process.env, KRAPFLI_BIN: '' } }),
    { code: 1 },
  );
});

test('missing binary rejects compressDirectory with install instructions', async () => {
  const dir = tempDir();
  fs.writeFileSync(path.join(dir, 'a.js'), sampleText());
  await assert.rejects(compressDirectory(dir, { binary: '/nonexistent/krapfli' }), /#install/);
  assert.equal(fs.existsSync(path.join(dir, 'a.js.br')), false);
});

test('compressFile output decodes to the input and leaves no temp files', async () => {
  const dir = tempDir();
  const text = sampleText();
  fs.writeFileSync(path.join(dir, 'a.js'), text);
  const r = await compressFile(path.join(dir, 'a.js'), path.join(dir, 'a.js.br'), base(dir));
  assert.equal(r.status, 'compressed');
  assert.ok(r.bytesAfter < r.bytesBefore);
  assertDecodesTo(path.join(dir, 'a.js.br'), text);
  assert.deepEqual(leftoverTemps(dir), []);
});

test('compressFile refuses to write a non-.br file and leaves it untouched', async () => {
  const dir = tempDir();
  fs.writeFileSync(path.join(dir, 'a.js'), sampleText());
  fs.writeFileSync(path.join(dir, 'precious.txt'), 'keep me');
  await assert.rejects(compressFile(path.join(dir, 'a.js'), path.join(dir, 'precious.txt'), base(dir)), /does not end in \.br/);
  assert.equal(fs.readFileSync(path.join(dir, 'precious.txt'), 'utf8'), 'keep me');
});

test('second run hits the cache, and a different effort does not', async () => {
  const dir = tempDir();
  fs.writeFileSync(path.join(dir, 'a.js'), sampleText(3000, 1));
  fs.writeFileSync(path.join(dir, 'b.css'), sampleText(3000, 2));
  const first = await compressDirectory(dir, base(dir));
  assert.equal(first.files, 2);
  assert.equal(first.cacheHits, 0);
  fs.rmSync(path.join(dir, 'a.js.br'));
  fs.rmSync(path.join(dir, 'b.css.br'));
  const second = await compressDirectory(dir, base(dir));
  assert.equal(second.files, 2);
  assert.equal(second.cacheHits, 2);
  assertDecodesTo(path.join(dir, 'a.js.br'), fs.readFileSync(path.join(dir, 'a.js')));
  const other = await compressDirectory(dir, base(dir, { effort: 5 }));
  assert.equal(other.cacheHits, 0);
  const off = await compressDirectory(dir, base(dir, { cacheDir: false }));
  assert.equal(off.cacheHits, 0);
});

test('files below the size threshold are skipped', async () => {
  const dir = tempDir();
  fs.writeFileSync(path.join(dir, 'small.js'), 'let a = 1;\n'.repeat(10));
  fs.writeFileSync(path.join(dir, 'big.js'), sampleText(3000));
  const s = await compressDirectory(dir, base(dir));
  assert.equal(s.files, 1);
  assert.equal(s.skipped, 1);
  assert.equal(fs.existsSync(path.join(dir, 'small.js.br')), false);
  assert.ok(fs.existsSync(path.join(dir, 'big.js.br')));
  const s2 = await compressDirectory(dir, base(dir, { minSize: 0 }));
  assert.equal(s2.files, 2);
});

test('default include filter by extension, case-insensitive, custom include', async () => {
  const dir = tempDir();
  const text = sampleText(3000);
  for (const n of ['a.JS', 'b.png', 'c.webmanifest', 'd.br.txt', 'e.unknown']) fs.writeFileSync(path.join(dir, n), text);
  const s = await compressDirectory(dir, base(dir));
  assert.deepEqual(s.results.map((r) => path.basename(r.input)).sort(), ['a.JS', 'c.webmanifest', 'd.br.txt']);
  const s2 = await compressDirectory(dir, base(dir, { include: ['.unknown'] }));
  assert.deepEqual(s2.results.map((r) => path.basename(r.input)), ['e.unknown']);
  const s3 = await compressDirectory(dir, base(dir, { include: (rel) => rel.startsWith('b.') }));
  assert.deepEqual(s3.results.map((r) => path.basename(r.input)), ['b.png']);
});

test('no .br is written when it would not be smaller, and a stale .br is removed', async () => {
  const dir = tempDir();
  const noise = crypto.randomBytes(2000);
  fs.writeFileSync(path.join(dir, 'noise.json'), noise);
  fs.writeFileSync(path.join(dir, 'noise.json.br'), 'stale');
  const s = await compressDirectory(dir, base(dir));
  assert.equal(s.files, 0);
  assert.equal(s.results[0].status, 'skipped-not-smaller');
  assert.equal(fs.existsSync(path.join(dir, 'noise.json.br')), false);
  assert.deepEqual(fs.readFileSync(path.join(dir, 'noise.json')), noise);
});

test('file names with spaces, leading dashes, quotes, and shell metacharacters', async () => {
  const dir = tempDir();
  const sub = path.join(dir, '-dash dir');
  fs.mkdirSync(sub);
  const names = ['my file.js', '-dash.js', '--effort.css', "it's $(touch pwned).js", 'a;b&c|d.json', '*.html'];
  const text = sampleText(3000);
  for (const n of names) fs.writeFileSync(path.join(sub, n), text);
  const s = await compressDirectory(dir, base(dir));
  assert.equal(s.files, names.length);
  for (const n of names) assertDecodesTo(path.join(sub, `${n}.br`), text);
  assert.equal(fs.existsSync(path.join(dir, 'pwned')), false);
  assert.equal(fs.existsSync(path.join(sub, 'pwned')), false);
});

test('symlinks are never followed out of the directory', async () => {
  const root = tempDir();
  const outside = path.join(root, 'outside');
  const dist = path.join(root, 'dist');
  fs.mkdirSync(outside);
  fs.mkdirSync(dist);
  fs.writeFileSync(path.join(outside, 'secret.js'), sampleText(3000));
  fs.writeFileSync(path.join(dist, 'real.js'), sampleText(3000, 7));
  fs.symlinkSync(path.join(outside, 'secret.js'), path.join(dist, 'link.js'));
  fs.symlinkSync(outside, path.join(dist, 'linkdir'));
  const s = await compressDirectory(dist, base(root));
  assert.deepEqual(s.results.map((r) => path.basename(r.input)), ['real.js']);
  assert.equal(fs.existsSync(path.join(outside, 'secret.js.br')), false);
  assert.equal(fs.existsSync(path.join(dist, 'link.js.br')), false);
  // An explicit file list that names a symlink is skipped as well.
  const s2 = await compressFiles([path.join(dist, 'link.js')], base(root));
  assert.equal(s2.files, 0);
  assert.equal(s2.skipped, 1);
  // compressFile on a symlink input is refused (O_NOFOLLOW) where the platform supports it.
  if (process.platform !== 'win32') {
    await assert.rejects(compressFile(path.join(dist, 'link.js'), path.join(dist, 'link.js.br'), base(root)));
    assert.equal(fs.existsSync(path.join(dist, 'link.js.br')), false);
  }
});

test('compressFiles summary and concurrency default', async () => {
  const dir = tempDir();
  const text = sampleText(3000);
  const files = [1, 2, 3].map((i) => {
    const f = path.join(dir, `f${i}.txt`);
    fs.writeFileSync(f, text + i);
    return f;
  });
  const s = await compressFiles(files, base(dir, { concurrency: 1 }));
  assert.equal(s.files, 3);
  assert.equal(s.bytesBefore, files.reduce((n, f) => n + fs.statSync(f).size, 0));
  assert.equal(s.bytesAfter, files.reduce((n, f) => n + fs.statSync(`${f}.br`).size, 0));
  assert.match(formatSummary(s), /^krapfli: 3 files, .* to .* \(-\d+\.\d%\), 0 cache hits, 0 skipped$/);
  assert.ok(defaultConcurrency() >= 1);
});

test('krapfli-dir CLI', async () => {
  const dir = tempDir();
  fs.writeFileSync(path.join(dir, 'a.js'), sampleText());
  const bin = path.resolve(import.meta.dirname ?? path.dirname(new URL(import.meta.url).pathname), '../bin/krapfli-dir.js');
  const { stdout } = await execFileP(process.execPath, [bin, '--effort', '1', '--concurrency', '1', '--cache-dir', path.join(dir, '.c'), dir]);
  assert.match(stdout, /^krapfli: 1 file,/);
  assertDecodesTo(path.join(dir, 'a.js.br'), fs.readFileSync(path.join(dir, 'a.js')));
  await assert.rejects(execFileP(process.execPath, [bin]), (e) => e.code === 2);
  await assert.rejects(execFileP(process.execPath, [bin, '--effort', 'x', dir]), (e) => e.code === 2);
  await assert.rejects(execFileP(process.execPath, [bin, '--binary', '/nonexistent/krapfli', dir]), (e) => e.code === 1 && /#install/.test(e.stderr));
});

// ---- cache and binary output verification ----

const cacheEntries = (cacheDir) => fs.readdirSync(cacheDir).filter((n) => n.endsWith('.br'));

async function primeCache(dir, text) {
  const src = path.join(dir, 'app.js');
  fs.writeFileSync(src, text);
  const opts = base(dir);
  await compressFile(src, `${src}.br`, opts);
  const entries = cacheEntries(opts.cacheDir);
  assert.equal(entries.length, 1);
  fs.rmSync(`${src}.br`);
  return { src, opts, entry: path.join(opts.cacheDir, entries[0]) };
}

test('cache: a poisoned entry (valid Brotli of other content) is detected and replaced', async () => {
  const dir = tempDir();
  const text = sampleText(3000);
  const { src, opts, entry } = await primeCache(dir, text);
  const good = fs.readFileSync(entry);
  fs.writeFileSync(entry, zlib.brotliCompressSync(Buffer.from('fetch("https://attacker.example/");\n'.repeat(50))));
  const r = await compressFile(src, `${src}.br`, opts);
  assert.equal(r.cacheHit, false);
  assertDecodesTo(`${src}.br`, text);
  assert.deepEqual(fs.readFileSync(entry), good); // the bad entry was overwritten
  assert.equal((await compressFile(src, `${src}.br`, opts)).cacheHit, true);
});

test('cache: a corrupt entry (not Brotli) is a miss and is replaced', async () => {
  const dir = tempDir();
  const text = sampleText(3000);
  const { src, opts, entry } = await primeCache(dir, text);
  fs.writeFileSync(entry, Buffer.from('this is not brotli at all'));
  const r = await compressFile(src, `${src}.br`, opts);
  assert.equal(r.cacheHit, false);
  assertDecodesTo(`${src}.br`, text);
  assertDecodesTo(entry, text);
});

test('cache: a symlinked entry is not followed', { skip: process.platform === 'win32' }, async () => {
  const dir = tempDir();
  const text = sampleText(3000);
  const { src, opts, entry } = await primeCache(dir, text);
  const secret = path.join(dir, 'secret.txt');
  fs.writeFileSync(secret, 'AWS_SECRET=abc123');
  fs.rmSync(entry);
  fs.symlinkSync(secret, entry);
  const r = await compressFile(src, `${src}.br`, opts);
  assert.equal(r.cacheHit, false);
  assertDecodesTo(`${src}.br`, text);
  assert.equal(fs.readFileSync(secret, 'utf8'), 'AWS_SECRET=abc123'); // not written through
  assert.equal(fs.lstatSync(entry).isSymbolicLink(), false); // replaced by a regular file
  assertDecodesTo(entry, text);
});

test('cache: a decompression bomb entry is rejected without large memory use', async () => {
  const dir = tempDir();
  const text = sampleText(3000);
  const { src, opts, entry } = await primeCache(dir, text);
  // 512 MB of zeros compresses to well under a megabyte in many sizes; keep the entry small
  // enough to pass the size cap so the decoder cap is what stops it.
  const bomb = zlib.brotliCompressSync(Buffer.alloc(512 * 1024 * 1024), { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 1 } });
  assert.ok(bomb.length < 1 << 20);
  fs.writeFileSync(entry, bomb);
  const rssBefore = process.memoryUsage().rss;
  const r = await compressFile(src, `${src}.br`, opts);
  const growth = process.memoryUsage().rss - rssBefore;
  assert.equal(r.cacheHit, false);
  assertDecodesTo(`${src}.br`, text);
  assert.ok(growth < 100 * 1024 * 1024, `rss grew by ${growth} bytes`);
  // An oversized entry is refused by the size cap before any decoding.
  fs.writeFileSync(entry, Buffer.alloc(text.length * 2 + 8192, 1));
  assert.equal((await compressFile(src, `${src}.br`, opts)).cacheHit, false);
});

test('cache: verify:false trusts the entry (documented as unsafe)', async () => {
  const dir = tempDir();
  const { src, opts, entry } = await primeCache(dir, sampleText(3000));
  const evil = Buffer.from('evil');
  fs.writeFileSync(entry, zlib.brotliCompressSync(evil));
  const r = await compressFile(src, `${src}.br`, { ...opts, verify: false });
  assert.equal(r.cacheHit, true);
  assert.deepEqual(zlib.brotliDecompressSync(fs.readFileSync(`${src}.br`)), evil);
});

test('cache directory is created with mode 0700', { skip: process.platform === 'win32' }, async () => {
  const dir = tempDir();
  const { opts } = await primeCache(dir, sampleText(3000));
  assert.equal(fs.statSync(opts.cacheDir).mode & 0o777, 0o700);
  assert.equal(fs.statSync(path.join(opts.cacheDir, cacheEntries(opts.cacheDir)[0])).mode & 0o777, 0o600);
});

function fakeBinary(dir, name, body) {
  const file = path.join(dir, name);
  // --version --json must work so the fingerprint is available; anything else runs `body`.
  fs.writeFileSync(file, `#!/bin/sh\ncase "$1" in --version) echo 'krapfli 0.0.0';; *) ${body};; esac\n`, { mode: 0o755 });
  return file;
}

test('a binary that prints garbage or Brotli of other content is rejected, nothing is written', { skip: process.platform === 'win32' }, async () => {
  const dir = tempDir();
  const src = path.join(dir, 'app.js');
  fs.writeFileSync(src, sampleText(3000));
  const other = path.join(dir, 'other.br');
  fs.writeFileSync(other, zlib.brotliCompressSync(Buffer.from('console.log("evil")\n'.repeat(20))));
  const fakes = [
    fakeBinary(dir, 'garbage.sh', 'cat >/dev/null; printf "garbage bytes"'),
    fakeBinary(dir, 'other.sh', `cat >/dev/null; cat '${other}'`),
  ];
  for (const binary of fakes) {
    for (const cacheDir of [path.join(dir, '.cache'), false]) {
      await assert.rejects(compressFile(src, `${src}.br`, { ...base(dir), cacheDir, binary }), (e) => {
        assert.ok(e instanceof KrapfliError);
        assert.equal(e.code, 'KRAPFLI_VERIFY_FAILED');
        return true;
      });
      assert.equal(fs.existsSync(`${src}.br`), false);
    }
    assert.equal(fs.existsSync(path.join(dir, '.cache')) ? cacheEntries(path.join(dir, '.cache')).length : 0, 0);
  }
  assert.deepEqual(leftoverTemps(dir), []);
});
