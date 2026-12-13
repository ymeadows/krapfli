# Snapshot 6, heldout split, effort 10, files up to 4 MiB

- Result sets: exp6-heldout-e10-small
- Split: heldout; created: 2026-12-13T00:55:46+00:00
- Machine: macOS-26.7.3-arm64-arm-64bit-Mach-O (Apple M5, 10 cores); jobs: [6]
- Decoder: brotli 1.2.1 (sha256 2f1cf2a053ea...)
- Baseline: `ref-q11-cli`. Improvement is percent smaller than the baseline; positive is better, negative is worse.

## Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11-cli` | `11bcf754b6e6195f` | Unmodified Google Brotli v1.2.1 CLI, quality 11, stock CLI window rule (no --lgwin: size-derived window, at most 24) |
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `krapfli6-e10` | `a3d442adc1039049` | krapfli snapshot 6, effort 10 |

## Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 63 | 0 | 36,595,982 | 6,261,737 | 6,261,737 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/book1) | 0.0% (0/63; 63 equal, 0 worse) |
| `ref-q11` | 63 | 0 | 36,595,982 | 6,261,737 | 6,269,296 | -0.121% | +0.242% | +0.000% | -2.081% (synthetic/counter-u32-1m) | 15.9% (10/63; 44 equal, 9 worse) |
| `krapfli6-e10` | 63 | 0 | 36,595,982 | 6,261,737 | 5,794,475 | +7.462% | +4.638% | +1.935% | +0.000% (synthetic/zlib-text-512k) | 96.8% (61/63; 2 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 40.013 | 39.827 | - | - | 0.91 | 65.9 | 170.5 | 6.6 |
| `ref-q11` | 39.556 | 39.357 | - | - | 0.93 | 70.6 | 170.3 | 6.6 |
| `krapfli6-e10` | 1627.9 | 1622.7 | - | - | 0.02 | 267.3 | 175.6 | 7.1 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11` | `krapfli6-e10` |
|---|---|---|---|
| binary | 4 | -0.001% (+0.000%) | +3.417% (+4.320%) |
| css | 8 | +0.001% (+0.000%) | +9.017% (+4.375%) |
| font | 4 | +0.000% (+0.000%) | +1.232% (+1.039%) |
| html | 4 | +0.000% (+0.000%) | +2.561% (+2.304%) |
| incompressible | 2 | +0.000% (+0.001%) | +0.000% (+0.001%) |
| js | 12 | -0.000% (+0.000%) | +1.984% (+1.652%) |
| json | 3 | +0.001% (+0.000%) | +3.963% (+4.330%) |
| repetitive | 1 | +0.000% (+0.000%) | +9.459% (+9.459%) |
| source | 9 | -0.000% (+0.000%) | +1.055% (+1.368%) |
| svg | 4 | +0.003% (+0.002%) | +4.774% (+6.032%) |
| synthetic | 4 | -1.187% (+0.000%) | +55.674% (+3.679%) |
| text | 2 | +0.000% (+0.000%) | +1.247% (+1.349%) |
| tiny | 2 | +0.806% (+8.333%) | +10.484% (+13.418%) |
| wasm | 1 | +0.000% (+0.000%) | +2.974% (+2.974%) |
| xml | 3 | +0.000% (+0.000%) | +1.816% (+1.738%) |

| category | `ref-q11-cli` bytes | `ref-q11` bytes | `krapfli6-e10` bytes |
|---|---|---|---|
| binary | 169,200 | 169,201 | 163,418 |
| css | 222,269 | 222,267 | 202,227 |
| font | 783,937 | 783,937 | 774,282 |
| html | 480,839 | 480,839 | 468,526 |
| incompressible | 214,496 | 214,495 | 214,495 |
| js | 1,732,119 | 1,732,122 | 1,697,755 |
| json | 117,298 | 117,297 | 112,650 |
| repetitive | 74 | 74 | 67 |
| source | 548,117 | 548,118 | 542,335 |
| svg | 36,216 | 36,215 | 34,487 |
| synthetic | 637,107 | 644,667 | 282,404 |
| text | 1,145,662 | 1,145,662 | 1,131,370 |
| tiny | 124 | 123 | 111 |
| wasm | 66,140 | 66,140 | 64,173 |
| xml | 108,139 | 108,139 | 106,175 |

## Per-file results

Bytes per encoder; for non-baseline encoders the gain over the baseline follows in parentheses.

| file | category | original | `ref-q11-cli` | `ref-q11` | `krapfli6-e10` |
|---|---|---|---|---|---|
| `calgary/geo` | binary | 102,400 | 52,915 | 52,915 (+0.000%) | 52,190 (+1.370%) |
| `calgary/obj2` | binary | 246,814 | 65,203 | 65,203 (+0.000%) | 63,176 (+3.109%) |
| `canterbury/ptt5` | binary | 513,216 | 40,939 | 40,939 (+0.000%) | 38,470 (+6.031%) |
| `canterbury/sum` | binary | 38,240 | 10,143 | 10,144 (-0.010%) | 9,582 (+5.531%) |
| `web/css/animate-4.1.1.min.css` | css | 71,750 | 4,220 | 4,219 (+0.024%) | 4,061 (+3.768%) |
| `web/css/bulma-0.9.4.css` | css | 245,486 | 21,886 | 21,886 (+0.000%) | 20,858 (+4.697%) |
| `web/css/bulma-0.9.4.min.css` | css | 207,302 | 21,000 | 21,000 (+0.000%) | 20,021 (+4.662%) |
| `web/css/foundation-6.8.1.min.css` | css | 136,326 | 14,282 | 14,282 (+0.000%) | 13,698 (+4.089%) |
| `web/css/leaflet-1.9.4.css` | css | 14,806 | 2,967 | 2,967 (+0.000%) | 2,929 (+1.281%) |
| `web/css/pure-3.0.0.min.css` | css | 15,721 | 3,062 | 3,061 (+0.033%) | 2,983 (+2.580%) |
| `web/css/tailwind-2.2.19.css` | css | 3,642,321 | 82,049 | 82,049 (+0.000%) | 72,353 (+11.817%) |
| `web/css/tailwind-2.2.19.min.css` | css | 2,934,019 | 72,803 | 72,803 (+0.000%) | 65,324 (+10.273%) |
| `web/font/DejaVuSans-2.37.ttf` | font | 757,076 | 306,594 | 306,594 (+0.000%) | 300,713 (+1.918%) |
| `web/font/DejaVuSerif-2.37.ttf` | font | 380,132 | 172,561 | 172,561 (+0.000%) | 169,065 (+2.026%) |
| `web/font/bootstrap-icons-1.11.3.woff` | font | 176,032 | 174,381 | 174,381 (+0.000%) | 174,103 (+0.159%) |
| `web/font/bootstrap-icons-1.11.3.woff2` | font | 130,396 | 130,401 | 130,401 (+0.000%) | 130,401 (+0.000%) |
| `web/html/rfc8446-tls13.html` | html | 419,115 | 76,128 | 76,128 (+0.000%) | 74,920 (+1.587%) |
| `web/html/rfc9113-http2.html` | html | 444,603 | 62,783 | 62,783 (+0.000%) | 61,657 (+1.793%) |
| `web/html/wikipedia-Einstein-1192295214.html` | html | 1,669,541 | 193,078 | 193,078 (+0.000%) | 187,643 (+2.815%) |
| `web/html/wikipedia-Tokyo-1192475684.html` | html | 1,421,427 | 148,850 | 148,850 (+0.000%) | 144,306 (+3.053%) |
| `synthetic/random-64k` | incompressible | 65,536 | 65,541 | 65,540 (+0.002%) | 65,540 (+0.002%) |
| `synthetic/zlib-text-512k` | incompressible | 148,950 | 148,955 | 148,955 (+0.000%) | 148,955 (+0.000%) |
| `web/js/alpine-3.13.5.min.js` | js | 43,838 | 14,326 | 14,327 (-0.007%) | 14,087 (+1.668%) |
| `web/js/angular-1.8.3.js` | js | 1,377,909 | 261,662 | 261,662 (+0.000%) | 258,318 (+1.278%) |
| `web/js/angular-1.8.3.min.js` | js | 177,368 | 54,206 | 54,206 (+0.000%) | 53,425 (+1.441%) |
| `web/js/axios-1.6.5.min.js` | js | 33,655 | 11,232 | 11,233 (-0.009%) | 11,069 (+1.451%) |
| `web/js/chart-4.4.1.umd.js` | js | 205,125 | 60,078 | 60,078 (+0.000%) | 59,167 (+1.516%) |
| `web/js/htmx-1.9.10.min.js` | js | 47,755 | 14,027 | 14,028 (-0.007%) | 13,809 (+1.554%) |
| `web/js/moment-2.30.1.js` | js | 176,435 | 30,897 | 30,897 (+0.000%) | 30,376 (+1.686%) |
| `web/js/moment-2.30.1.min.js` | js | 58,890 | 17,003 | 17,004 (-0.006%) | 16,725 (+1.635%) |
| `web/js/plotly-2.29.1.min.js` | js | 3,618,851 | 844,186 | 844,186 (+0.000%) | 824,796 (+2.297%) |
| `web/js/rxjs-7.8.1.umd.min.js` | js | 88,037 | 21,861 | 21,860 (+0.005%) | 21,382 (+2.191%) |
| `web/js/three-0.160.0.min.js` | js | 1,283,807 | 201,775 | 201,775 (+0.000%) | 197,870 (+1.935%) |
| `web/js/three-0.160.0.module.js` | js | 1,272,972 | 200,866 | 200,866 (+0.000%) | 196,731 (+2.059%) |
| `web/json/cldr-ja-dates.json` | json | 18,193 | 1,663 | 1,662 (+0.060%) | 1,591 (+4.330%) |
| `web/json/emoji-datasource-15.1.0.json` | json | 1,309,008 | 67,258 | 67,258 (+0.000%) | 63,672 (+5.332%) |
| `web/json/tsconfig-schema.json` | json | 471,414 | 48,377 | 48,377 (+0.000%) | 47,387 (+2.046%) |
| `synthetic/repeat-pattern61-1m` | repetitive | 1,048,576 | 74 | 74 (+0.000%) | 67 (+9.459%) |
| `calgary/progc` | source | 39,611 | 11,619 | 11,619 (+0.000%) | 11,473 (+1.257%) |
| `web/src/cmake-3.28.1-Makefile.sh` | source | 65,899 | 13,159 | 13,159 (+0.000%) | 12,966 (+1.467%) |
| `web/src/git-2.43.0-builtin-log.c` | source | 70,060 | 16,501 | 16,500 (+0.006%) | 16,270 (+1.400%) |
| `web/src/kubernetes-1.29.0-types.go` | source | 385,047 | 61,713 | 61,713 (+0.000%) | 60,894 (+1.327%) |
| `web/src/nginx-1.25.3-ngx_http_core_module.c` | source | 146,003 | 19,442 | 19,442 (+0.000%) | 19,176 (+1.368%) |
| `web/src/spring-boot-3.2.1-SpringApplication.java` | source | 67,137 | 12,763 | 12,763 (+0.000%) | 12,610 (+1.199%) |
| `web/src/spring-boot-3.2.1-dependencies.gradle` | source | 34,204 | 6,118 | 6,119 (-0.016%) | 5,954 (+2.681%) |
| `web/src/tokio-1.35.1-runtime-builder.rs` | source | 47,556 | 8,587 | 8,588 (-0.012%) | 8,462 (+1.456%) |
| `web/src/typescript-5.3.3-checker.ts` | source | 2,922,154 | 398,215 | 398,215 (+0.000%) | 394,530 (+0.925%) |
| `web/svg/bootstrap-icons-gear-fill.svg` | svg | 811 | 345 | 344 (+0.290%) | 318 (+7.826%) |
| `web/svg/bootstrap-icons-github.svg` | svg | 708 | 374 | 374 (+0.000%) | 349 (+6.684%) |
| `web/svg/feather-sprite-4.29.1.svg` | svg | 60,319 | 9,153 | 9,154 (-0.011%) | 8,893 (+2.841%) |
| `web/svg/world-map-low-res.svg` | svg | 84,823 | 26,344 | 26,343 (+0.004%) | 24,927 (+5.379%) |
| `synthetic/counter-u32-1m` | synthetic | 1,048,576 | 363,274 | 370,835 (-2.081%) | 11,488 (+96.838%) |
| `synthetic/json-512k` | synthetic | 524,288 | 89,202 | 89,202 (+0.000%) | 86,319 (+3.232%) |
| `synthetic/skewed-bytes-256k` | synthetic | 262,144 | 184,316 | 184,316 (+0.000%) | 184,295 (+0.011%) |
| `synthetic/small-json-1k` | synthetic | 1,024 | 315 | 314 (+0.317%) | 302 (+4.127%) |
| `calgary/book1` | text | 768,771 | 256,323 | 256,323 (+0.000%) | 252,392 (+1.534%) |
| `canterbury-large/bible.txt` | text | 4,047,392 | 889,339 | 889,339 (+0.000%) | 878,978 (+1.165%) |
| `synthetic/one-byte` | tiny | 1 | 6 | 5 (+16.667%) | 5 (+16.667%) |
| `synthetic/tiny-text-200` | tiny | 200 | 118 | 118 (+0.000%) | 106 (+10.169%) |
| `web/wasm/draco-decoder-0.160.0.wasm` | wasm | 285,747 | 66,140 | 66,140 (+0.000%) | 64,173 (+2.974%) |
| `web/xml/android-strings.xml` | xml | 483,491 | 59,236 | 59,236 (+0.000%) | 58,115 (+1.892%) |
| `web/xml/rec-xml-20081126.xml` | xml | 211,502 | 43,392 | 43,392 (+0.000%) | 42,638 (+1.738%) |
| `web/xml/xhtml1-strict.dtd` | xml | 25,472 | 5,511 | 5,511 (+0.000%) | 5,422 (+1.615%) |

