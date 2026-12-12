# Benchmark report

- Result sets: exp1-heldout-small
- Split: heldout; created: 2026-12-12T00:32:05+00:00
- Machine: macOS-26.7.3-arm64-arm-64bit-Mach-O (Apple M5, 10 cores); jobs: [2]
- Decoder: brotli 1.2.1 (sha256 2f1cf2a053ea...)
- Baseline: `ref-q11`. Improvement is percent smaller than the baseline; positive is better, negative is worse.

## Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `krapfli-e1` | `d5cad8d5130c0331` | krapfli working tree, effort 1, single q11 lgwin 22 seed |
| `krapfli-e10-w22` | `008fd251d9ca4a08` | krapfli working tree, effort 10, windows capped at 22 bits |

## Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 62 | 0 | 32,548,590 | 5,379,957 | 5,379,957 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/book1) | 0.0% (0/62; 62 equal, 0 worse) |
| `krapfli-e1` | 62 | 0 | 32,548,590 | 5,379,957 | 4,962,003 | +7.769% | +3.178% | +1.027% | +0.000% (synthetic/one-byte) | 91.9% (57/62; 5 equal, 0 worse) |
| `krapfli-e10-w22` | 62 | 0 | 32,548,590 | 5,379,957 | 4,935,061 | +8.270% | +3.803% | +1.650% | +0.000% (synthetic/one-byte) | 91.9% (57/62; 5 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 30.765 | 30.364 | - | - | 1.06 | 68.9 | 169.6 | 6.3 |
| `krapfli-e1` | 99.070 | 112.4 | - | - | 0.33 | 318.8 | 167.2 | 6.3 |
| `krapfli-e10-w22` | 866.0 | 1718.0 | - | - | 0.04 | 721.6 | 164.7 | 6.3 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `krapfli-e1` | `krapfli-e10-w22` |
|---|---|---|---|
| binary | 4 | +1.973% (+1.767%) | +3.122% (+3.796%) |
| css | 8 | +4.150% (+1.846%) | +6.342% (+3.631%) |
| font | 4 | +0.531% (+0.451%) | +0.988% (+0.809%) |
| html | 4 | +1.439% (+1.265%) | +2.319% (+2.127%) |
| incompressible | 2 | +0.000% (+0.000%) | +0.000% (+0.000%) |
| js | 12 | +0.979% (+0.886%) | +1.701% (+1.337%) |
| json | 3 | +2.045% (+2.226%) | +3.446% (+3.008%) |
| repetitive | 1 | +6.757% (+6.757%) | +6.757% (+6.757%) |
| source | 9 | +0.674% (+0.864%) | +0.908% (+1.097%) |
| svg | 4 | +3.184% (+4.566%) | +4.178% (+4.872%) |
| synthetic | 4 | +56.703% (+2.272%) | +55.827% (+2.284%) |
| text | 1 | +0.965% (+0.965%) | +1.213% (+1.213%) |
| tiny | 2 | +5.691% (+2.966%) | +7.317% (+3.814%) |
| wasm | 1 | +1.202% (+1.202%) | +2.901% (+2.901%) |
| xml | 3 | +1.187% (+1.115%) | +1.558% (+1.484%) |

| category | `ref-q11` bytes | `krapfli-e1` bytes | `krapfli-e10-w22` bytes |
|---|---|---|---|
| binary | 169,201 | 165,862 | 163,919 |
| css | 222,267 | 213,042 | 208,171 |
| font | 783,937 | 779,771 | 776,190 |
| html | 480,839 | 473,920 | 469,686 |
| incompressible | 214,495 | 214,495 | 214,495 |
| js | 1,732,122 | 1,715,173 | 1,702,666 |
| json | 117,297 | 114,898 | 113,255 |
| repetitive | 74 | 69 | 69 |
| source | 548,118 | 544,421 | 543,139 |
| svg | 36,215 | 35,062 | 34,702 |
| synthetic | 644,667 | 279,124 | 284,766 |
| text | 256,323 | 253,850 | 253,214 |
| tiny | 123 | 116 | 114 |
| wasm | 66,140 | 65,345 | 64,221 |
| xml | 108,139 | 106,855 | 106,454 |

## Per-file results

Bytes per encoder; for non-baseline encoders the gain over the baseline follows in parentheses.

| file | category | original | `ref-q11` | `krapfli-e1` | `krapfli-e10-w22` |
|---|---|---|---|---|---|
| `calgary/geo` | binary | 102,400 | 52,915 | 52,432 (+0.913%) | 52,373 (+1.024%) |
| `calgary/obj2` | binary | 246,814 | 65,203 | 64,448 (+1.158%) | 63,229 (+3.027%) |
| `calgary/pic` | binary | 513,216 | 40,939 | 39,079 (+4.543%) | 38,636 (+5.625%) |
| `canterbury/sum` | binary | 38,240 | 10,144 | 9,903 (+2.376%) | 9,681 (+4.564%) |
| `web/css/animate-4.1.1.min.css` | css | 71,750 | 4,219 | 4,171 (+1.138%) | 4,104 (+2.726%) |
| `web/css/bulma-0.9.4.css` | css | 245,486 | 21,886 | 21,352 (+2.440%) | 21,069 (+3.733%) |
| `web/css/bulma-0.9.4.min.css` | css | 207,302 | 21,000 | 20,566 (+2.067%) | 20,127 (+4.157%) |
| `web/css/foundation-6.8.1.min.css` | css | 136,326 | 14,282 | 14,050 (+1.624%) | 13,778 (+3.529%) |
| `web/css/leaflet-1.9.4.css` | css | 14,806 | 2,967 | 2,946 (+0.708%) | 2,939 (+0.944%) |
| `web/css/pure-3.0.0.min.css` | css | 15,721 | 3,061 | 3,036 (+0.817%) | 3,007 (+1.764%) |
| `web/css/tailwind-2.2.19.css` | css | 3,642,321 | 82,049 | 77,549 (+5.485%) | 75,162 (+8.394%) |
| `web/css/tailwind-2.2.19.min.css` | css | 2,934,019 | 72,803 | 69,372 (+4.713%) | 67,985 (+6.618%) |
| `web/font/DejaVuSans-2.37.ttf` | font | 757,076 | 306,594 | 303,984 (+0.851%) | 301,859 (+1.544%) |
| `web/font/DejaVuSerif-2.37.ttf` | font | 380,132 | 172,561 | 171,095 (+0.850%) | 169,679 (+1.670%) |
| `web/font/bootstrap-icons-1.11.3.woff` | font | 176,032 | 174,381 | 174,291 (+0.052%) | 174,251 (+0.075%) |
| `web/font/bootstrap-icons-1.11.3.woff2` | font | 130,396 | 130,401 | 130,401 (+0.000%) | 130,401 (+0.000%) |
| `web/html/rfc8446-tls13.html` | html | 419,115 | 76,128 | 75,345 (+1.029%) | 75,058 (+1.406%) |
| `web/html/rfc9113-http2.html` | html | 444,603 | 62,783 | 62,143 (+1.019%) | 61,723 (+1.688%) |
| `web/html/wikipedia-Einstein-1192295214.html` | html | 1,669,541 | 193,078 | 190,180 (+1.501%) | 188,124 (+2.566%) |
| `web/html/wikipedia-Tokyo-1192475684.html` | html | 1,421,427 | 148,850 | 146,252 (+1.745%) | 144,781 (+2.734%) |
| `synthetic/random-64k` | incompressible | 65,536 | 65,540 | 65,540 (+0.000%) | 65,540 (+0.000%) |
| `synthetic/zlib-text-512k` | incompressible | 148,950 | 148,955 | 148,955 (+0.000%) | 148,955 (+0.000%) |
| `web/js/alpine-3.13.5.min.js` | js | 43,838 | 14,327 | 14,205 (+0.852%) | 14,135 (+1.340%) |
| `web/js/angular-1.8.3.js` | js | 1,377,909 | 261,662 | 259,697 (+0.751%) | 258,615 (+1.164%) |
| `web/js/angular-1.8.3.min.js` | js | 177,368 | 54,206 | 53,758 (+0.826%) | 53,521 (+1.264%) |
| `web/js/axios-1.6.5.min.js` | js | 33,655 | 11,233 | 11,143 (+0.801%) | 11,114 (+1.059%) |
| `web/js/chart-4.4.1.umd.js` | js | 205,125 | 60,078 | 59,540 (+0.896%) | 59,286 (+1.318%) |
| `web/js/htmx-1.9.10.min.js` | js | 47,755 | 14,028 | 13,905 (+0.877%) | 13,841 (+1.333%) |
| `web/js/moment-2.30.1.js` | js | 176,435 | 30,897 | 30,580 (+1.026%) | 30,462 (+1.408%) |
| `web/js/moment-2.30.1.min.js` | js | 58,890 | 17,004 | 16,878 (+0.741%) | 16,789 (+1.264%) |
| `web/js/plotly-2.29.1.min.js` | js | 3,618,851 | 844,186 | 835,998 (+0.970%) | 827,878 (+1.932%) |
| `web/js/rxjs-7.8.1.umd.min.js` | js | 88,037 | 21,860 | 21,633 (+1.038%) | 21,499 (+1.651%) |
| `web/js/three-0.160.0.min.js` | js | 1,283,807 | 201,775 | 199,537 (+1.109%) | 198,480 (+1.633%) |
| `web/js/three-0.160.0.module.js` | js | 1,272,972 | 200,866 | 198,299 (+1.278%) | 197,046 (+1.902%) |
| `web/json/cldr-ja-dates.json` | json | 18,193 | 1,662 | 1,625 (+2.226%) | 1,612 (+3.008%) |
| `web/json/emoji-datasource-15.1.0.json` | json | 1,309,008 | 67,258 | 65,539 (+2.556%) | 64,108 (+4.683%) |
| `web/json/tsconfig-schema.json` | json | 471,414 | 48,377 | 47,734 (+1.329%) | 47,535 (+1.740%) |
| `synthetic/repeat-pattern61-1m` | repetitive | 1,048,576 | 74 | 69 (+6.757%) | 69 (+6.757%) |
| `calgary/progc` | source | 39,611 | 11,619 | 11,541 (+0.671%) | 11,518 (+0.869%) |
| `web/src/cmake-3.28.1-Makefile.sh` | source | 65,899 | 13,159 | 13,050 (+0.828%) | 13,007 (+1.155%) |
| `web/src/git-2.43.0-builtin-log.c` | source | 70,060 | 16,500 | 16,344 (+0.945%) | 16,298 (+1.224%) |
| `web/src/kubernetes-1.29.0-types.go` | source | 385,047 | 61,713 | 61,180 (+0.864%) | 61,036 (+1.097%) |
| `web/src/nginx-1.25.3-ngx_http_core_module.c` | source | 146,003 | 19,442 | 19,267 (+0.900%) | 19,222 (+1.132%) |
| `web/src/spring-boot-3.2.1-SpringApplication.java` | source | 67,137 | 12,763 | 12,682 (+0.635%) | 12,658 (+0.823%) |
| `web/src/spring-boot-3.2.1-dependencies.gradle` | source | 34,204 | 6,119 | 6,023 (+1.569%) | 5,990 (+2.108%) |
| `web/src/tokio-1.35.1-runtime-builder.rs` | source | 47,556 | 8,588 | 8,509 (+0.920%) | 8,495 (+1.083%) |
| `web/src/typescript-5.3.3-checker.ts` | source | 2,922,154 | 398,215 | 395,825 (+0.600%) | 394,915 (+0.829%) |
| `web/svg/bootstrap-icons-gear-fill.svg` | svg | 811 | 344 | 325 (+5.523%) | 325 (+5.523%) |
| `web/svg/bootstrap-icons-github.svg` | svg | 708 | 374 | 354 (+5.348%) | 356 (+4.813%) |
| `web/svg/feather-sprite-4.29.1.svg` | svg | 60,319 | 9,154 | 9,037 (+1.278%) | 8,977 (+1.934%) |
| `web/svg/world-map-low-res.svg` | svg | 84,823 | 26,343 | 25,346 (+3.785%) | 25,044 (+4.931%) |
| `synthetic/counter-u32-1m` | synthetic | 1,048,576 | 370,835 | 7,080 (+98.091%) | 13,311 (+96.411%) |
| `synthetic/json-512k` | synthetic | 524,288 | 89,202 | 87,422 (+1.995%) | 86,831 (+2.658%) |
| `synthetic/skewed-bytes-256k` | synthetic | 262,144 | 184,316 | 184,316 (+0.000%) | 184,316 (+0.000%) |
| `synthetic/small-json-1k` | synthetic | 1,024 | 314 | 306 (+2.548%) | 308 (+1.911%) |
| `calgary/book1` | text | 768,771 | 256,323 | 253,850 (+0.965%) | 253,214 (+1.213%) |
| `synthetic/one-byte` | tiny | 1 | 5 | 5 (+0.000%) | 5 (+0.000%) |
| `synthetic/tiny-text-200` | tiny | 200 | 118 | 111 (+5.932%) | 109 (+7.627%) |
| `web/wasm/draco-decoder-0.160.0.wasm` | wasm | 285,747 | 66,140 | 65,345 (+1.202%) | 64,221 (+2.901%) |
| `web/xml/android-strings.xml` | xml | 483,491 | 59,236 | 58,492 (+1.256%) | 58,260 (+1.648%) |
| `web/xml/rec-xml-20081126.xml` | xml | 211,502 | 43,392 | 42,908 (+1.115%) | 42,748 (+1.484%) |
| `web/xml/xhtml1-strict.dtd` | xml | 25,472 | 5,511 | 5,455 (+1.016%) | 5,446 (+1.179%) |

