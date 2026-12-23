// SPDX-License-Identifier: MIT
// vite-plugin-krapfli: precompress build output to .br files with krapfli.
// Runs in `closeBundle`, which Vite and Rollup both call after every file is on disk.

import path from 'node:path';
import { compressDirectory, formatSummary, DEFAULT_CACHE_DIR } from 'krapfli';

/**
 * @param {import('./index.js').KrapfliPluginOptions} [options]
 * @returns {import('vite').Plugin}
 */
export default function krapfli(options = {}) {
  const { ssr = false, enabled = true, outDir: outDirOption, ...compressOptions } = options;
  let config; // set by Vite only
  const rollupDirs = new Set(); // set by plain Rollup, through writeBundle

  return {
    name: 'vite-plugin-krapfli',
    apply: 'build',
    enforce: 'post',

    configResolved(resolved) {
      config = resolved;
    },

    // Plain Rollup has no configResolved, so remember where the bundle was written.
    writeBundle(outputOptions) {
      const target = outputOptions.dir ?? (outputOptions.file ? path.dirname(outputOptions.file) : null);
      if (target) rollupDirs.add(path.resolve(target));
    },

    async closeBundle() {
      if (!enabled) return;
      // Vite 6+ builds each environment separately, so prefer the per-environment config.
      const viteConfig = this.environment?.config ?? config;
      let dirs;
      if (viteConfig) {
        if (viteConfig.build.ssr && !ssr) return;
        if (viteConfig.build.write === false) return;
        dirs = [path.resolve(config?.root ?? viteConfig.root, outDirOption ?? viteConfig.build.outDir)];
      } else {
        dirs = outDirOption ? [path.resolve(outDirOption)] : [...rollupDirs];
        if (dirs.length === 0) return;
      }
      const root = config?.root ?? process.cwd();
      const cacheDir = compressOptions.cacheDir === undefined
        ? path.resolve(root, DEFAULT_CACHE_DIR)
        : compressOptions.cacheDir;
      for (const dir of dirs) {
        const summary = await compressDirectory(dir, { ...compressOptions, cacheDir });
        const rel = path.relative(root, dir);
        const shown = rel.startsWith('..') || path.isAbsolute(rel) ? dir : rel || '.';
        const line = `${formatSummary(summary)} (${shown})`;
        if (config) config.logger.info(line);
        else if (typeof this.info === 'function') this.info(line);
        else console.log(line);
        // Vite writes `html.cspNonce` into the HTML as a placeholder that the server replaces in
        // every response, which it cannot do inside a compressed file.
        if (config?.html?.cspNonce && summary.results.some((r) => r.status === 'compressed' && /\.html?$/i.test(r.input))) {
          config.logger.warn(
            'krapfli: compressed HTML files, but `html.cspNonce` is set. A server cannot replace the nonce placeholder ' +
            'in a .br file, so the Content Security Policy would block the scripts. Leave html out of the `include` option.',
          );
        }
      }
      rollupDirs.clear();
    },
  };
}
