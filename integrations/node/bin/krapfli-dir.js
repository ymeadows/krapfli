#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// krapfli-dir: precompress a build directory to .br files.

import { parseArgs } from 'node:util';
import { compressDirectory, formatSummary, DEFAULT_INCLUDE, DEFAULT_EFFORT, DEFAULT_MIN_SIZE, DEFAULT_CACHE_DIR, KrapfliError } from '../index.js';

const HELP = `Usage: krapfli-dir [options] DIR [DIR...]

Compress compressible files under each DIR to FILE.br using krapfli. Symlinks are skipped.
Files are only written when the .br is smaller.

Options:
  --effort N         krapfli effort preset (default ${DEFAULT_EFFORT})
  --min-size BYTES   skip files smaller than this (default ${DEFAULT_MIN_SIZE})
  --concurrency N    krapfli processes at once (default: half the cores)
  --include LIST     comma-separated extensions (default: ${DEFAULT_INCLUDE.join(',')})
  --cache-dir DIR    cache directory (default: ${DEFAULT_CACHE_DIR})
  --no-cache         disable the cache
  --no-verify        skip decoding each .br against its input (UNSAFE with untrusted caches)
  --binary PATH      krapfli binary (default: $KRAPFLI_BIN, the bundled binary, then PATH)
  --quiet            print nothing on success
  -h, --help         show this help
Exit codes: 0 success, 1 runtime error, 2 usage error.
`;

let parsed;
try {
  parsed = parseArgs({
    allowPositionals: true,
    options: {
      effort: { type: 'string' },
      'min-size': { type: 'string' },
      concurrency: { type: 'string' },
      include: { type: 'string' },
      'cache-dir': { type: 'string' },
      'no-cache': { type: 'boolean' },
      'no-verify': { type: 'boolean' },
      binary: { type: 'string' },
      quiet: { type: 'boolean' },
      help: { type: 'boolean', short: 'h' },
    },
  });
} catch (err) {
  process.stderr.write(`krapfli-dir: ${err.message}\n\n${HELP}`);
  process.exit(2);
}

const { values, positionals } = parsed;
if (values.help) {
  process.stdout.write(HELP);
  process.exit(0);
}
if (positionals.length === 0) {
  process.stderr.write(`krapfli-dir: missing DIR\n\n${HELP}`);
  process.exit(2);
}

function intOption(name, min) {
  if (values[name] === undefined) return undefined;
  const n = Number(values[name]);
  if (!Number.isInteger(n) || n < min) {
    process.stderr.write(`krapfli-dir: --${name} must be an integer >= ${min}\n`);
    process.exit(2);
  }
  return n;
}

const options = {
  effort: intOption('effort', 1),
  minSize: intOption('min-size', 0),
  concurrency: intOption('concurrency', 1),
  binary: values.binary,
  verify: !values['no-verify'],
  cacheDir: values['no-cache'] ? false : values['cache-dir'],
  include: values.include ? values.include.split(',').map((s) => s.trim()).filter(Boolean) : undefined,
};

try {
  for (const dir of positionals) {
    const summary = await compressDirectory(dir, options);
    if (!values.quiet) process.stdout.write(`${formatSummary(summary)} (${dir})\n`);
  }
} catch (err) {
  process.stderr.write(`krapfli-dir: ${err instanceof KrapfliError ? err.message : (err?.stack ?? err)}\n`);
  process.exit(1);
}
