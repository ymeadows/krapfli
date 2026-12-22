// SPDX-License-Identifier: MIT
export interface BinaryOptions {
  /** Path to the krapfli executable. Overrides KRAPFLI_BIN, the bundled binary, and PATH. */
  binary?: string;
}

export interface CompressOptions extends BinaryOptions {
  /** krapfli effort preset. Default 5. */
  effort?: number;
  /** Threads for each krapfli process. Default 1. */
  threads?: number;
  /**
   * Cache directory. Default `node_modules/.cache/krapfli` under the current working
   * directory. Pass `false` to disable the cache.
   */
  cacheDir?: string | false | null;
  /**
   * Decode every `.br` (from the cache or from the binary) and require it to match the input
   * byte for byte before it is written. Default `true`. A cache entry that fails is treated as
   * a miss and replaced; fresh binary output that fails throws `KRAPFLI_VERIFY_FAILED`.
   * Setting `false` skips the check and trusts the cache: UNSAFE if anything untrusted can write
   * to the cache directory (a restored shared CI cache, a compromised dev dependency), because
   * it could then choose the bytes you ship.
   */
  verify?: boolean;
}

export interface CompressFilesOptions extends CompressOptions {
  /** Skip files smaller than this many bytes. Default 1024. */
  minSize?: number;
  /** Maximum krapfli processes at once. Default: half the cores, at least 1. */
  concurrency?: number;
}

export interface CompressDirectoryOptions extends CompressFilesOptions {
  /**
   * Extensions to compress (with or without the dot, case-insensitive), or a predicate
   * that receives the path relative to the directory, with `/` separators.
   * Default: see `DEFAULT_INCLUDE`.
   */
  include?: readonly string[] | ((relativePath: string) => boolean);
}

export interface FileResult {
  input: string;
  output: string;
  /** `compressed` means the `.br` was written; the other status means it was not smaller. */
  status: 'compressed' | 'skipped-not-smaller';
  cacheHit: boolean;
  bytesBefore: number;
  /** Size of the `.br` written, or 0 when none was written. */
  bytesAfter: number;
}

export interface Summary {
  /** Number of `.br` files written. */
  files: number;
  /** Files looked at, including skipped ones. */
  considered: number;
  /** Files that got no `.br` (too small, not a regular file, or not smaller). */
  skipped: number;
  /** Total input bytes of the files written. */
  bytesBefore: number;
  /** Total bytes of the `.br` files written. */
  bytesAfter: number;
  cacheHits: number;
  results: FileResult[];
  /** Absolute directory, set by `compressDirectory`. */
  root?: string;
}

export class KrapfliError extends Error {
  code:
    | 'KRAPFLI_NOT_FOUND'
    | 'KRAPFLI_BAD_BINARY'
    | 'KRAPFLI_FAILED'
    | 'KRAPFLI_BAD_OUTPUT'
    | 'KRAPFLI_BAD_INPUT'
    | 'KRAPFLI_VERIFY_FAILED';
}

export const DEFAULT_INCLUDE: readonly string[];
export const DEFAULT_MIN_SIZE: number;
export const DEFAULT_EFFORT: number;
export const DEFAULT_CACHE_DIR: string;
export const INSTALL_HELP: string;

/** The binary installed by the platform package, or null when there is none. */
export function bundledBinary(resolve?: (id: string) => string): string | null;
/** Locate the binary: `binary` option, then KRAPFLI_BIN, then the bundled binary, then PATH. Throws KrapfliError. */
export function findBinary(options?: BinaryOptions): string;
/** Output of `krapfli --version`. */
export function getVersion(binary: string): Promise<string>;
/** `encoder_fingerprint` from `krapfli --version --json` (the plain version text for older binaries). */
export function getFingerprint(binary: string): Promise<string>;
export function defaultConcurrency(): number;
export function compressFile(input: string, output: string, options?: CompressOptions): Promise<FileResult>;
export function compressFiles(files: readonly string[], options?: CompressFilesOptions): Promise<Summary>;
export function compressDirectory(dir: string, options?: CompressDirectoryOptions): Promise<Summary>;
export function formatSummary(summary: Summary): string;
