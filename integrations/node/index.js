// SPDX-License-Identifier: MIT
// krapfli: Node API for precompressing build output with the krapfli Brotli encoder.
// Zero runtime dependencies. File names are never interpolated into a shell, and file
// contents travel over stdin/stdout, so names (including leading dashes) never reach the
// krapfli command line.

import { execFile } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import zlib from 'node:zlib';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';

export const INSTALL_HELP =
  'The npm package bundles a binary for Linux and macOS (x64 and arm64) as an optional dependency, ' +
  'so check that npm was not run with --omit=optional. On other platforms, install krapfli another way ' +
  '(see https://github.com/ymeadows/krapfli#install), then put it on PATH, set the KRAPFLI_BIN ' +
  'environment variable, or pass the `binary` option.';

// No source maps: a `.map.br` slips past deploy steps and server rules that match only `*.map`,
// which would publish the source. Add 'map' to `include` to compress them.
export const DEFAULT_INCLUDE = [
  'js', 'mjs', 'cjs', 'css', 'html', 'htm', 'svg', 'json', 'xml', 'txt',
  'wasm', 'ttf', 'otf', 'eot', 'ico', 'webmanifest',
];
export const DEFAULT_MIN_SIZE = 1024;
export const DEFAULT_EFFORT = 5;
export const DEFAULT_CACHE_DIR = path.join('node_modules', '.cache', 'krapfli');

export class KrapfliError extends Error {
  /** @param {string} message @param {string} code @param {ErrorOptions} [options] */
  constructor(message, code, options) {
    super(message, options);
    this.name = 'KrapfliError';
    this.code = code;
  }
}

/** Half the cores, at least 1. */
export function defaultConcurrency() {
  return Math.max(1, Math.floor(os.availableParallelism() / 2));
}

function isExecutable(file) {
  try {
    fs.accessSync(file, fs.constants.X_OK);
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}

function searchPath(name) {
  const dirs = (process.env.PATH ?? '').split(path.delimiter).filter(Boolean);
  const exts = process.platform === 'win32'
    ? (process.env.PATHEXT ?? '.EXE;.CMD').split(';').concat('')
    : [''];
  for (const dir of dirs) {
    // npm scripts put node_modules/.bin on PATH. Its `krapfli` is this package's own launcher,
    // which has nothing to run when no bundled binary is installed.
    if (path.basename(dir) === '.bin' && path.basename(path.dirname(dir)) === 'node_modules') continue;
    for (const ext of exts) {
      const candidate = path.join(dir, name + ext);
      if (isExecutable(candidate)) return candidate;
    }
  }
  return null;
}

/**
 * The binary from the platform package (`@ymeadows/krapfli-<platform>-<arch>`) that npm installs
 * as an optional dependency, or null when there is none for this platform.
 * @param {(id: string) => string} [resolve]
 * @returns {string | null}
 */
export function bundledBinary(resolve = createRequire(import.meta.url).resolve) {
  try {
    const manifest = resolve(`@ymeadows/krapfli-${process.platform}-${process.arch}/package.json`);
    const file = path.join(path.dirname(manifest), 'bin', 'krapfli');
    return isExecutable(file) ? file : null;
  } catch {
    return null;
  }
}

/**
 * Locate the krapfli binary: the `binary` option, then KRAPFLI_BIN, then the bundled binary
 * (the version the lockfile pins), then PATH.
 * @param {{binary?: string}} [options]
 * @returns {string}
 */
export function findBinary(options = {}) {
  const explicit = options.binary || process.env.KRAPFLI_BIN;
  if (explicit) {
    if (!isExecutable(explicit)) {
      const source = options.binary ? 'the `binary` option' : 'KRAPFLI_BIN';
      throw new KrapfliError(
        `krapfli binary not found or not executable: ${explicit} (from ${source}). ${INSTALL_HELP}`,
        'KRAPFLI_NOT_FOUND',
      );
    }
    return path.resolve(explicit);
  }
  const found = bundledBinary() ?? searchPath('krapfli');
  if (!found) {
    throw new KrapfliError(`krapfli binary not found: none is bundled for this platform or on PATH. ${INSTALL_HELP}`, 'KRAPFLI_NOT_FOUND');
  }
  return found;
}

const versionCache = new Map();

/** Output of `krapfli --version`, for example `krapfli 0.1.0`. Memoized per binary path. */
export function getVersion(binary) {
  let p = versionCache.get(binary);
  if (!p) {
    p = new Promise((resolve, reject) => {
      execFile(binary, ['--version'], { encoding: 'utf8', timeout: 30_000 }, (err, stdout) => {
        const text = String(stdout ?? '').trim();
        if (err || !text) {
          reject(new KrapfliError(`could not run \`${binary} --version\`: ${err?.message ?? 'empty output'}`, 'KRAPFLI_BAD_BINARY', { cause: err }));
        } else {
          resolve(text);
        }
      });
    });
    p.catch(() => versionCache.delete(binary));
    versionCache.set(binary, p);
  }
  return p;
}

const fingerprintCache = new Map();

/**
 * The encoder fingerprint from `krapfli --version --json`: it changes whenever the compressed
 * bytes may change, so it is the cache key component for the binary. Binaries that predate
 * `--version --json` print plain text instead, which is used as is. Memoized per binary path.
 */
export function getFingerprint(binary) {
  let p = fingerprintCache.get(binary);
  if (!p) {
    p = new Promise((resolve, reject) => {
      execFile(binary, ['--version', '--json'], { encoding: 'utf8', timeout: 30_000 }, (err, stdout) => {
        const text = String(stdout ?? '').trim();
        if (err || !text) {
          reject(new KrapfliError(`could not run \`${binary} --version --json\`: ${err?.message ?? 'empty output'}`, 'KRAPFLI_BAD_BINARY', { cause: err }));
          return;
        }
        try {
          const info = JSON.parse(text);
          resolve(typeof info.encoder_fingerprint === 'string' ? info.encoder_fingerprint : text);
        } catch {
          resolve(text);
        }
      });
    });
    p.catch(() => fingerprintCache.delete(binary));
    fingerprintCache.set(binary, p);
  }
  return p;
}

function validateEffort(effort) {
  if (!Number.isInteger(effort) || effort < 1) {
    throw new TypeError(`effort must be a positive integer, got ${String(effort)}`);
  }
  return effort;
}

function resolveCacheDir(cacheDir) {
  if (cacheDir === false || cacheDir === null) return null;
  return path.resolve(cacheDir ?? DEFAULT_CACHE_DIR);
}

// `fingerprint` is the encoder fingerprint (see getFingerprint). Output does not depend on
// --threads, so the thread count is not part of the key.
function cacheKey(data, fingerprint, effort) {
  return createHash('sha256')
    .update(`krapfli-cache-v2\0${fingerprint}\0${effort}\0`)
    .update(data)
    .digest('hex');
}

// Write through an exclusive temp file (`wx` is O_CREAT|O_EXCL, which never follows a symlink
// and never reuses an existing name) and rename into place. The rename replaces whatever is at
// `dest`, including a symlink, instead of writing through it.
async function writeAtomic(dest, data, mode = 0o644) {
  const tmp = path.join(path.dirname(dest), `.${path.basename(dest)}.${process.pid}.${randomBytes(8).toString('hex')}.tmp`);
  try {
    await fsp.writeFile(tmp, data, { flag: 'wx', mode });
    await fsp.rename(tmp, dest);
  } catch (err) {
    await fsp.rm(tmp, { force: true });
    throw err;
  }
}

/**
 * True when `compressed` is a valid Brotli stream that decodes to exactly `data`. The decoder
 * is capped at `data.length` bytes, so a decompression bomb cannot use more memory than the
 * input itself.
 */
function brotliMatches(compressed, data) {
  try {
    const out = zlib.brotliDecompressSync(compressed, { maxOutputLength: Math.max(1, data.length) });
    return out.length === data.length && out.equals(data);
  } catch {
    return false;
  }
}

// Read a cache entry without trusting it: never follow a symlink, require a regular file on the
// opened descriptor (no stat/open race), and refuse anything larger than a plausible Brotli
// stream for `inputLength` bytes. Returns null on any problem.
async function readCacheEntry(cachePath, inputLength) {
  const maxSize = inputLength + (inputLength >> 2) + 4096;
  let fh;
  try {
    fh = await fsp.open(cachePath, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW ?? 0));
    const st = await fh.stat();
    if (!st.isFile() || st.size > maxSize) return null;
    const buf = Buffer.alloc(st.size);
    let off = 0;
    while (off < buf.length) {
      const { bytesRead } = await fh.read(buf, off, buf.length - off, off);
      if (bytesRead === 0) break;
      off += bytesRead;
    }
    return off === buf.length ? buf : null;
  } catch {
    return null;
  } finally {
    await fh?.close();
  }
}

function runKrapfli(binary, args, data) {
  return new Promise((resolve, reject) => {
    const child = execFile(
      binary,
      args,
      { encoding: 'buffer', maxBuffer: Math.max(data.length * 2, 1 << 20), windowsHide: true },
      (err, stdout, stderr) => {
        if (err) {
          const detail = Buffer.from(stderr ?? '').toString('utf8').trim();
          reject(new KrapfliError(`krapfli failed (${err.code ?? err.signal ?? 'error'}): ${detail || err.message}`, 'KRAPFLI_FAILED', { cause: err }));
        } else {
          resolve(stdout);
        }
      },
    );
    child.stdin.on('error', () => {}); // a failed child surfaces through the callback
    child.stdin.end(data);
  });
}

/**
 * @typedef {object} CompressOptions
 * @property {string} [binary]
 * @property {number} [effort]
 * @property {number} [threads]
 * @property {string | false | null} [cacheDir]
 * @property {boolean} [verify] Decode every `.br` and compare it to the input before it is
 *   used. Default true. `false` is unsafe with a cache that untrusted code can write to.
 */

/**
 * Compress `input` to `output` (which must end in `.br`). The result is written through a
 * temp file and renamed. Nothing is written when the `.br` would not be smaller; a stale
 * `output` is removed in that case.
 * @param {string} input
 * @param {string} output
 * @param {CompressOptions} [options]
 * @returns {Promise<object>} see `FileResult` in index.d.ts
 */
export async function compressFile(input, output, options = {}) {
  const binary = findBinary(options);
  const version = await getFingerprint(binary);
  return compressOne(path.resolve(input), path.resolve(output), { ...options, binary, version });
}

async function compressOne(input, output, opts) {
  if (!output.endsWith('.br')) {
    throw new KrapfliError(`refusing to write a file that does not end in .br: ${output}`, 'KRAPFLI_BAD_OUTPUT');
  }
  if (input === output) {
    throw new KrapfliError('input and output are the same file', 'KRAPFLI_BAD_OUTPUT');
  }
  const effort = validateEffort(opts.effort ?? DEFAULT_EFFORT);
  const threads = opts.threads ?? 1;
  const cacheDir = resolveCacheDir(opts.cacheDir);

  // Read once; hash and compress exactly these bytes. O_NOFOLLOW refuses a symlink swapped in late.
  const fh = await fsp.open(input, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW ?? 0));
  let data;
  try {
    data = await fh.readFile();
  } finally {
    await fh.close();
  }

  const key = cacheKey(data, opts.version, effort);
  const cachePath = cacheDir ? path.join(cacheDir, `${key}.br`) : null;

  const verify = opts.verify !== false;
  let compressed = null;
  let cacheHit = false;
  if (cachePath) {
    const entry = await readCacheEntry(cachePath, data.length);
    // A bad entry (wrong content, corrupt, bomb, symlink, wrong size) is treated as a miss and
    // overwritten below.
    if (entry && (!verify || brotliMatches(entry, data))) {
      compressed = entry;
      cacheHit = true;
    }
  }
  if (!compressed) {
    compressed = await runKrapfli(opts.binary, ['--effort', String(effort), '--threads', String(threads), '-c', '-'], data);
    if (verify && !brotliMatches(compressed, data)) {
      throw new KrapfliError(
        `the output of ${opts.binary} for ${input} is not valid Brotli of that file, so it is not behaving like krapfli; nothing was written`,
        'KRAPFLI_VERIFY_FAILED',
      );
    }
    if (cachePath) {
      try {
        await fsp.mkdir(cacheDir, { recursive: true, mode: 0o700 });
        await writeAtomic(cachePath, compressed, 0o600);
      } catch {
        // The cache is best effort. A read-only cache directory must not fail the build.
      }
    }
  }

  const base = { input, output, cacheHit, bytesBefore: data.length };
  if (compressed.length >= data.length) {
    await removeStale(output);
    return { ...base, status: 'skipped-not-smaller', bytesAfter: 0 };
  }
  await writeAtomic(output, compressed);
  return { ...base, status: 'compressed', bytesAfter: compressed.length };
}

async function removeStale(output) {
  try {
    const st = await fsp.lstat(output);
    if (st.isFile()) await fsp.rm(output);
  } catch {
    // nothing to remove
  }
}

function normalizeInclude(include) {
  if (typeof include === 'function') return include;
  const set = new Set((include ?? DEFAULT_INCLUDE).map((e) => String(e).replace(/^\./, '').toLowerCase()));
  return (file) => set.has(path.extname(file).slice(1).toLowerCase());
}

async function mapPool(items, concurrency, fn) {
  const results = new Array(items.length);
  let next = 0;
  let failure = null;
  const worker = async () => {
    while (failure === null) {
      const i = next++;
      if (i >= items.length) return;
      try {
        results[i] = await fn(items[i]);
      } catch (err) {
        failure ??= err;
      }
    }
  };
  const n = Math.max(1, Math.min(concurrency, items.length));
  await Promise.all(Array.from({ length: n }, worker));
  if (failure !== null) throw failure;
  return results;
}

function summarize(results, skipped) {
  const summary = { files: 0, considered: results.length + skipped, skipped, bytesBefore: 0, bytesAfter: 0, cacheHits: 0, results };
  for (const r of results) {
    if (r.cacheHit) summary.cacheHits++;
    if (r.status === 'compressed') {
      summary.files++;
      summary.bytesBefore += r.bytesBefore;
      summary.bytesAfter += r.bytesAfter;
    } else {
      summary.skipped++;
    }
  }
  return summary;
}

/**
 * Compress each regular file in `files` to `<file>.br`. Symlinks are skipped. Files under
 * `minSize` are skipped. No extension filter is applied: an explicit list is trusted.
 * @param {string[]} files
 * @param {object} [options] see `CompressFilesOptions` in index.d.ts
 */
export async function compressFiles(files, options = {}) {
  const binary = findBinary(options);
  const version = await getFingerprint(binary);
  const minSize = options.minSize ?? DEFAULT_MIN_SIZE;
  const concurrency = options.concurrency ?? defaultConcurrency();
  const opts = { ...options, binary, version };

  let skipped = 0;
  const todo = [];
  for (const file of files) {
    const abs = path.resolve(file);
    const st = await fsp.lstat(abs);
    if (!st.isFile() || st.size < minSize || abs.endsWith('.br')) {
      skipped++;
    } else {
      todo.push(abs);
    }
  }
  const results = await mapPool(todo, concurrency, (abs) => compressOne(abs, `${abs}.br`, opts));
  return summarize(results, skipped);
}

async function walk(dir, include, out) {
  const entries = await fsp.readdir(dir, { withFileTypes: true });
  entries.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  for (const entry of entries) {
    const full = path.join(dir, entry.name);
    // Dirent reports symlinks as neither file nor directory, so they are never followed.
    if (entry.isDirectory()) {
      await walk(full, include, out);
    } else if (entry.isFile() && !entry.name.endsWith('.br') && include(path.relative(out.root, full).split(path.sep).join('/'))) {
      out.files.push(full);
    }
  }
}

/**
 * Compress every matching regular file under `dir`. Symbolic links (to files or
 * directories) are never followed.
 * @param {string} dir
 * @param {object} [options] see `CompressDirectoryOptions` in index.d.ts
 */
export async function compressDirectory(dir, options = {}) {
  const root = path.resolve(dir);
  const st = await fsp.lstat(root);
  if (!st.isDirectory()) {
    throw new KrapfliError(`not a directory: ${root}`, 'KRAPFLI_BAD_INPUT');
  }
  const out = { root, files: [] };
  await walk(root, normalizeInclude(options.include), out);
  const summary = await compressFiles(out.files, options);
  summary.root = root;
  return summary;
}

const units = ['B', 'KB', 'MB', 'GB'];
function formatBytes(n) {
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${i === 0 ? v : v.toFixed(1)} ${units[i]}`;
}

/** One-line human summary, for example `krapfli: 12 files, 1.2 MB to 980.0 KB (-18.3%), 10 cache hits`. */
export function formatSummary(summary) {
  const pct = summary.bytesBefore > 0 ? ((summary.bytesAfter - summary.bytesBefore) / summary.bytesBefore) * 100 : 0;
  const sign = pct > 0 ? '+' : '';
  return (
    `krapfli: ${summary.files} file${summary.files === 1 ? '' : 's'}, ` +
    `${formatBytes(summary.bytesBefore)} to ${formatBytes(summary.bytesAfter)} (${sign}${pct.toFixed(1)}%), ` +
    `${summary.cacheHits} cache hit${summary.cacheHits === 1 ? '' : 's'}, ${summary.skipped} skipped`
  );
}
