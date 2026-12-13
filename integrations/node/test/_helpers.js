// SPDX-License-Identifier: MIT
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));

/** The real binary: KRAPFLI_BIN, else the release build of this checkout. */
export function testBinary() {
  const bin = path.resolve(process.env.KRAPFLI_BIN || path.resolve(here, '../../../target/release/krapfli'));
  if (!fs.existsSync(bin)) {
    throw new Error(`krapfli binary not found at ${bin}. Build it with cargo or set KRAPFLI_BIN.`);
  }
  return bin;
}

export function tempDir(prefix = 'krapfli-test-') {
  return fs.mkdtempSync(path.join(os.tmpdir(), prefix));
}

/** Deterministic compressible text of roughly `size` bytes. */
export function sampleText(size = 3000, seed = 1) {
  const words = ['alpha', 'beta', 'gamma', 'delta', 'function', 'return', 'const', 'value', 'index', 'export'];
  let x = seed;
  let out = '';
  while (out.length < size) {
    x = (x * 1103515245 + 12345) & 0x7fffffff;
    out += `${words[x % words.length]}${(x >> 8) % 50} `;
  }
  return out;
}

export function assertDecodesTo(brPath, original) {
  const decoded = zlib.brotliDecompressSync(fs.readFileSync(brPath));
  if (!decoded.equals(Buffer.isBuffer(original) ? original : Buffer.from(original))) {
    throw new Error(`${brPath} does not decode to the original`);
  }
}

export function leftoverTemps(dir) {
  return fs.readdirSync(dir, { recursive: true }).filter((f) => String(f).endsWith('.tmp'));
}
