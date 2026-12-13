// SPDX-License-Identifier: MIT
import type { Plugin } from 'vite';
import type { CompressDirectoryOptions } from 'krapfli';

export interface KrapfliPluginOptions extends CompressDirectoryOptions {
  /** Set to `false` to turn the plugin off, for example in a CI step that skips compression. */
  enabled?: boolean;
  /** Also compress SSR builds. Default `false`. */
  ssr?: boolean;
  /** Directory to compress. Default: Vite's `build.outDir`, or Rollup's `output.dir`. */
  outDir?: string;
}

export default function krapfli(options?: KrapfliPluginOptions): Plugin;
