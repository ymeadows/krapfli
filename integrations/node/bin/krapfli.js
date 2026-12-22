#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// krapfli: run the native binary that was installed with this package (or KRAPFLI_BIN).

import { spawn } from 'node:child_process';
import os from 'node:os';
import { bundledBinary, findBinary, INSTALL_HELP } from '../index.js';

let binary;
try {
  // PATH is not searched: a package manager's shim for this very script could be on it.
  binary = process.env.KRAPFLI_BIN ? findBinary() : bundledBinary();
  if (!binary) throw new Error(`no krapfli binary is bundled for ${process.platform}-${process.arch}. ${INSTALL_HELP}`);
} catch (e) {
  console.error(`krapfli: ${e.message}`);
  process.exit(1);
}

const child = spawn(binary, process.argv.slice(2), { stdio: 'inherit' });
// The binary removes its temporary files on a signal, so stay alive until it has exited. A
// terminal sends Ctrl-C to the child as well, and a second SIGINT would skip its cleanup, so
// SIGINT is not forwarded.
process.on('SIGINT', () => {});
for (const signal of ['SIGTERM', 'SIGHUP']) process.on(signal, () => child.kill(signal));
child.on('error', (e) => {
  console.error(`krapfli: could not run ${binary}: ${e.message}`);
  process.exitCode = 1;
});
child.on('exit', (code, signal) => {
  process.exitCode = code ?? 128 + (os.constants.signals[signal] ?? 0);
});
