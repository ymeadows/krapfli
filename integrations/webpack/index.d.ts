// SPDX-License-Identifier: MIT
import type { CompressDirectoryOptions } from 'krapfli';

declare namespace KrapfliWebpackPlugin {
  interface Options extends CompressDirectoryOptions {
    /** Set to `false` to turn the plugin off. */
    enabled?: boolean;
    /** Also run on rebuilds in watch mode. Default `false`. */
    watch?: boolean;
    /** Directory to compress. Default: webpack's `output.path`. */
    outDir?: string;
  }
}

declare class KrapfliWebpackPlugin {
  constructor(options?: KrapfliWebpackPlugin.Options);
  options: KrapfliWebpackPlugin.Options;
  apply(compiler: import('webpack').Compiler): void;
}

export = KrapfliWebpackPlugin;
