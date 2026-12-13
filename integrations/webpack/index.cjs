// SPDX-License-Identifier: MIT
'use strict';
// krapfli-webpack-plugin: precompress emitted assets to .br files with krapfli.
// CommonJS so `require()` works in webpack.config.js on every supported Node version.
// The ESM-only `krapfli` package is loaded with a dynamic import.

const path = require('node:path');

const PLUGIN_NAME = 'KrapfliWebpackPlugin';

class KrapfliWebpackPlugin {
  /** @param {object} [options] see `Options` in index.d.ts */
  constructor(options = {}) {
    this.options = options;
  }

  apply(compiler) {
    const { enabled = true, watch = false, outDir, ...compressOptions } = this.options;
    if (!enabled) return;
    const logger = compiler.getInfrastructureLogger('krapfli');

    compiler.hooks.afterEmit.tapPromise(PLUGIN_NAME, async (compilation) => {
      // Dev servers write to memory and watch rebuilds are frequent: skip unless asked.
      if (compiler.watchMode && !watch) return;
      if (compilation.errors.length > 0) return;
      const dir = path.resolve(compiler.context, outDir ?? compiler.outputPath);
      const { compressDirectory, formatSummary, DEFAULT_CACHE_DIR } = await import('krapfli');
      const cacheDir = compressOptions.cacheDir === undefined
        ? path.resolve(compiler.context, DEFAULT_CACHE_DIR)
        : compressOptions.cacheDir;
      const summary = await compressDirectory(dir, { ...compressOptions, cacheDir });
      logger.info(`${formatSummary(summary)} (${path.relative(compiler.context, dir) || '.'})`);
    });
  }
}

module.exports = KrapfliWebpackPlugin;
module.exports.default = KrapfliWebpackPlugin;
module.exports.KrapfliWebpackPlugin = KrapfliWebpackPlugin;
