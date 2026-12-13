# Snapshot 6, heldout split, efforts 1 and 5

- Result sets: exp6-heldout-e1e5
- Split: heldout; created: 2026-12-13T01:08:02+00:00
- Machine: macOS-26.7.3-arm64-arm-64bit-Mach-O (Apple M5, 10 cores); jobs: [6]
- Decoder: brotli 1.2.1 (sha256 2f1cf2a053ea...)
- Baseline: `ref-q11-cli`. Improvement is percent smaller than the baseline; positive is better, negative is worse.

## Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11-cli` | `11bcf754b6e6195f` | Unmodified Google Brotli v1.2.1 CLI, quality 11, stock CLI window rule (no --lgwin: size-derived window, at most 24) |
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `krapfli6-e1` | `97afffaa0b0d266e` | krapfli snapshot 6 (commit aea09e6), effort 1 |
| `krapfli6-e5` | `074fe9d5b0468498` | krapfli snapshot 6, effort 5 |

## Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 72 | 0 | 178,553,132 | 35,188,443 | 35,188,443 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/book1) | 0.0% (0/72; 72 equal, 0 worse) |
| `ref-q11` | 72 | 0 | 178,553,132 | 35,188,443 | 35,722,764 | -1.518% | +0.080% | +0.000% | -4.273% (silesia/webster) | 13.9% (10/72; 44 equal, 18 worse) |
| `krapfli6-e1` | 72 | 0 | 178,553,132 | 35,188,443 | 34,202,443 | +2.802% | +3.606% | +1.421% | +0.000% (synthetic/random-64k) | 94.4% (68/72; 4 equal, 0 worse) |
| `krapfli6-e5` | 72 | 0 | 178,553,132 | 35,188,443 | 33,830,366 | +3.859% | +4.137% | +1.816% | +0.000% (synthetic/skewed-bytes-256k) | 95.8% (69/72; 3 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 225.6 | 224.7 | - | - | 0.79 | 370.7 | 362.8 | 20.4 |
| `ref-q11` | 212.8 | 212.1 | - | - | 0.84 | 153.7 | 377.0 | 8.5 |
| `krapfli6-e1` | 964.0 | 960.5 | - | - | 0.19 | 708.3 | 370.6 | 20.3 |
| `krapfli6-e5` | 2684.1 | 2676.3 | - | - | 0.07 | 852.8 | 371.6 | 19.5 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11` | `krapfli6-e1` | `krapfli6-e5` |
|---|---|---|---|---|
| binary | 6 | -0.064% (-0.005%) | +0.925% (+1.886%) | +4.499% (+4.048%) |
| css | 8 | +0.001% (+0.000%) | +4.368% (+2.803%) | +5.793% (+3.698%) |
| font | 4 | +0.000% (+0.000%) | +0.879% (+0.745%) | +1.126% (+0.933%) |
| html | 5 | -0.347% (+0.000%) | +1.692% (+1.475%) | +2.006% (+1.750%) |
| incompressible | 2 | +0.000% (+0.001%) | +0.000% (+0.000%) | +0.000% (+0.001%) |
| js | 13 | -0.367% (+0.000%) | +1.229% (+1.278%) | +1.653% (+1.559%) |
| json | 3 | +0.001% (+0.000%) | +2.795% (+3.187%) | +3.517% (+3.909%) |
| repetitive | 1 | +0.000% (+0.000%) | +9.459% (+9.459%) | +9.459% (+9.459%) |
| source | 9 | -0.000% (+0.000%) | +0.802% (+1.110%) | +1.029% (+1.322%) |
| svg | 4 | +0.003% (+0.002%) | +3.634% (+5.302%) | +4.492% (+5.943%) |
| synthetic | 4 | -1.187% (+0.000%) | +54.145% (+3.014%) | +54.824% (+3.443%) |
| text | 4 | -3.335% (-0.137%) | +0.924% (+0.880%) | +1.237% (+1.191%) |
| tiny | 2 | +0.806% (+8.333%) | +9.677% (+12.994%) | +10.484% (+13.418%) |
| wasm | 4 | -1.191% (-0.933%) | +3.351% (+3.223%) | +4.292% (+4.073%) |
| xml | 3 | +0.000% (+0.000%) | +1.457% (+1.415%) | +1.735% (+1.682%) |

| category | `ref-q11-cli` bytes | `ref-q11` bytes | `krapfli6-e1` bytes | `krapfli6-e5` bytes |
|---|---|---|---|---|
| binary | 5,471,191 | 5,474,672 | 5,420,568 | 5,225,034 |
| css | 222,269 | 222,267 | 212,561 | 209,394 |
| font | 783,937 | 783,937 | 777,047 | 775,113 |
| html | 1,157,075 | 1,161,087 | 1,137,496 | 1,133,868 |
| incompressible | 214,496 | 214,495 | 214,496 | 214,495 |
| js | 2,790,231 | 2,800,479 | 2,755,931 | 2,744,099 |
| json | 117,298 | 117,297 | 114,019 | 113,173 |
| repetitive | 74 | 74 | 67 | 67 |
| source | 548,117 | 548,118 | 543,723 | 542,479 |
| svg | 36,216 | 36,215 | 34,900 | 34,589 |
| synthetic | 637,107 | 644,667 | 292,147 | 287,820 |
| text | 10,906,395 | 11,270,175 | 10,805,674 | 10,771,470 |
| tiny | 124 | 123 | 112 | 111 |
| wasm | 12,195,774 | 12,341,019 | 11,787,139 | 11,672,391 |
| xml | 108,139 | 108,139 | 106,563 | 106,263 |

## Per-file results

Bytes per encoder; for non-baseline encoders the gain over the baseline follows in parentheses.

| file | category | original | `ref-q11-cli` | `ref-q11` | `krapfli6-e1` | `krapfli6-e5` |
|---|---|---|---|---|---|---|
| `calgary/geo` | binary | 102,400 | 52,915 | 52,915 (+0.000%) | 52,386 (+1.000%) | 52,385 (+1.002%) |
| `calgary/obj2` | binary | 246,814 | 65,203 | 65,203 (+0.000%) | 63,883 (+2.024%) | 63,472 (+2.655%) |
| `canterbury/ptt5` | binary | 513,216 | 40,939 | 40,939 (+0.000%) | 38,789 (+5.252%) | 38,659 (+5.569%) |
| `canterbury/sum` | binary | 38,240 | 10,143 | 10,144 (-0.010%) | 9,792 (+3.461%) | 9,591 (+5.442%) |
| `silesia/mr` | binary | 9,970,564 | 2,823,136 | 2,825,713 (-0.091%) | 2,820,168 (+0.105%) | 2,637,536 (+6.574%) |
| `silesia/ooffice` | binary | 6,152,192 | 2,478,855 | 2,479,758 (-0.036%) | 2,435,550 (+1.747%) | 2,423,391 (+2.237%) |
| `web/css/animate-4.1.1.min.css` | css | 71,750 | 4,220 | 4,219 (+0.024%) | 4,127 (+2.204%) | 4,101 (+2.820%) |
| `web/css/bulma-0.9.4.css` | css | 245,486 | 21,886 | 21,886 (+0.000%) | 21,178 (+3.235%) | 21,049 (+3.824%) |
| `web/css/bulma-0.9.4.min.css` | css | 207,302 | 21,000 | 21,000 (+0.000%) | 20,380 (+2.952%) | 20,163 (+3.986%) |
| `web/css/foundation-6.8.1.min.css` | css | 136,326 | 14,282 | 14,282 (+0.000%) | 13,903 (+2.654%) | 13,772 (+3.571%) |
| `web/css/leaflet-1.9.4.css` | css | 14,806 | 2,967 | 2,967 (+0.000%) | 2,936 (+1.045%) | 2,929 (+1.281%) |
| `web/css/pure-3.0.0.min.css` | css | 15,721 | 3,062 | 3,061 (+0.033%) | 3,015 (+1.535%) | 2,992 (+2.286%) |
| `web/css/tailwind-2.2.19.css` | css | 3,642,321 | 82,049 | 82,049 (+0.000%) | 77,272 (+5.822%) | 75,923 (+7.466%) |
| `web/css/tailwind-2.2.19.min.css` | css | 2,934,019 | 72,803 | 72,803 (+0.000%) | 69,750 (+4.194%) | 68,465 (+5.959%) |
| `web/font/DejaVuSans-2.37.ttf` | font | 757,076 | 306,594 | 306,594 (+0.000%) | 302,312 (+1.397%) | 301,190 (+1.763%) |
| `web/font/DejaVuSerif-2.37.ttf` | font | 380,132 | 172,561 | 172,561 (+0.000%) | 170,117 (+1.416%) | 169,323 (+1.876%) |
| `web/font/bootstrap-icons-1.11.3.woff` | font | 176,032 | 174,381 | 174,381 (+0.000%) | 174,217 (+0.094%) | 174,199 (+0.104%) |
| `web/font/bootstrap-icons-1.11.3.woff2` | font | 130,396 | 130,401 | 130,401 (+0.000%) | 130,401 (+0.000%) | 130,401 (+0.000%) |
| `web/html/rfc8446-tls13.html` | html | 419,115 | 76,128 | 76,128 (+0.000%) | 75,085 (+1.370%) | 74,922 (+1.584%) |
| `web/html/rfc9113-http2.html` | html | 444,603 | 62,783 | 62,783 (+0.000%) | 61,920 (+1.375%) | 61,725 (+1.685%) |
| `web/html/w3c-html5-rec-20141028-single-page.html` | html | 5,957,216 | 676,236 | 680,248 (-0.593%) | 666,261 (+1.475%) | 664,405 (+1.750%) |
| `web/html/wikipedia-Einstein-1192295214.html` | html | 1,669,541 | 193,078 | 193,078 (+0.000%) | 188,860 (+2.185%) | 188,085 (+2.586%) |
| `web/html/wikipedia-Tokyo-1192475684.html` | html | 1,421,427 | 148,850 | 148,850 (+0.000%) | 145,370 (+2.338%) | 144,731 (+2.767%) |
| `synthetic/random-64k` | incompressible | 65,536 | 65,541 | 65,540 (+0.002%) | 65,541 (+0.000%) | 65,540 (+0.002%) |
| `synthetic/zlib-text-512k` | incompressible | 148,950 | 148,955 | 148,955 (+0.000%) | 148,955 (+0.000%) | 148,955 (+0.000%) |
| `web/js/alpine-3.13.5.min.js` | js | 43,838 | 14,326 | 14,327 (-0.007%) | 14,147 (+1.249%) | 14,099 (+1.585%) |
| `web/js/angular-1.8.3.js` | js | 1,377,909 | 261,662 | 261,662 (+0.000%) | 259,327 (+0.892%) | 258,715 (+1.126%) |
| `web/js/angular-1.8.3.min.js` | js | 177,368 | 54,206 | 54,206 (+0.000%) | 53,620 (+1.081%) | 53,489 (+1.323%) |
| `web/js/axios-1.6.5.min.js` | js | 33,655 | 11,232 | 11,233 (-0.009%) | 11,105 (+1.131%) | 11,079 (+1.362%) |
| `web/js/chart-4.4.1.umd.js` | js | 205,125 | 60,078 | 60,078 (+0.000%) | 59,361 (+1.193%) | 59,227 (+1.416%) |
| `web/js/htmx-1.9.10.min.js` | js | 47,755 | 14,027 | 14,028 (-0.007%) | 13,846 (+1.290%) | 13,814 (+1.519%) |
| `web/js/moment-2.30.1.js` | js | 176,435 | 30,897 | 30,897 (+0.000%) | 30,502 (+1.278%) | 30,395 (+1.625%) |
| `web/js/moment-2.30.1.min.js` | js | 58,890 | 17,003 | 17,004 (-0.006%) | 16,783 (+1.294%) | 16,738 (+1.559%) |
| `web/js/plotly-2.29.1.min.js` | js | 3,618,851 | 844,186 | 844,186 (+0.000%) | 832,710 (+1.359%) | 826,594 (+2.084%) |
| `web/js/rxjs-7.8.1.umd.min.js` | js | 88,037 | 21,861 | 21,860 (+0.005%) | 21,531 (+1.510%) | 21,456 (+1.853%) |
| `web/js/three-0.160.0.min.js` | js | 1,283,807 | 201,775 | 201,775 (+0.000%) | 198,897 (+1.426%) | 198,305 (+1.720%) |
| `web/js/three-0.160.0.module.js` | js | 1,272,972 | 200,866 | 200,866 (+0.000%) | 197,611 (+1.620%) | 196,864 (+1.992%) |
| `web/js/typescript-5.3.3.js` | js | 9,020,119 | 1,058,112 | 1,068,357 (-0.968%) | 1,046,491 (+1.098%) | 1,043,324 (+1.398%) |
| `web/json/cldr-ja-dates.json` | json | 18,193 | 1,663 | 1,662 (+0.060%) | 1,610 (+3.187%) | 1,598 (+3.909%) |
| `web/json/emoji-datasource-15.1.0.json` | json | 1,309,008 | 67,258 | 67,258 (+0.000%) | 64,791 (+3.668%) | 64,089 (+4.712%) |
| `web/json/tsconfig-schema.json` | json | 471,414 | 48,377 | 48,377 (+0.000%) | 47,618 (+1.569%) | 47,486 (+1.842%) |
| `synthetic/repeat-pattern61-1m` | repetitive | 1,048,576 | 74 | 74 (+0.000%) | 67 (+9.459%) | 67 (+9.459%) |
| `calgary/progc` | source | 39,611 | 11,619 | 11,619 (+0.000%) | 11,503 (+0.998%) | 11,475 (+1.239%) |
| `web/src/cmake-3.28.1-Makefile.sh` | source | 65,899 | 13,159 | 13,159 (+0.000%) | 13,013 (+1.110%) | 12,977 (+1.383%) |
| `web/src/git-2.43.0-builtin-log.c` | source | 70,060 | 16,501 | 16,500 (+0.006%) | 16,315 (+1.127%) | 16,273 (+1.382%) |
| `web/src/kubernetes-1.29.0-types.go` | source | 385,047 | 61,713 | 61,713 (+0.000%) | 61,082 (+1.022%) | 60,900 (+1.317%) |
| `web/src/nginx-1.25.3-ngx_http_core_module.c` | source | 146,003 | 19,442 | 19,442 (+0.000%) | 19,221 (+1.137%) | 19,185 (+1.322%) |
| `web/src/spring-boot-3.2.1-SpringApplication.java` | source | 67,137 | 12,763 | 12,763 (+0.000%) | 12,655 (+0.846%) | 12,610 (+1.199%) |
| `web/src/spring-boot-3.2.1-dependencies.gradle` | source | 34,204 | 6,118 | 6,119 (-0.016%) | 5,985 (+2.174%) | 5,960 (+2.583%) |
| `web/src/tokio-1.35.1-runtime-builder.rs` | source | 47,556 | 8,587 | 8,588 (-0.012%) | 8,480 (+1.246%) | 8,466 (+1.409%) |
| `web/src/typescript-5.3.3-checker.ts` | source | 2,922,154 | 398,215 | 398,215 (+0.000%) | 395,469 (+0.690%) | 394,633 (+0.900%) |
| `web/svg/bootstrap-icons-gear-fill.svg` | svg | 811 | 345 | 344 (+0.290%) | 322 (+6.667%) | 322 (+6.667%) |
| `web/svg/bootstrap-icons-github.svg` | svg | 708 | 374 | 374 (+0.000%) | 350 (+6.417%) | 349 (+6.684%) |
| `web/svg/feather-sprite-4.29.1.svg` | svg | 60,319 | 9,153 | 9,154 (-0.011%) | 8,987 (+1.814%) | 8,949 (+2.229%) |
| `web/svg/world-map-low-res.svg` | svg | 84,823 | 26,344 | 26,343 (+0.004%) | 25,241 (+4.187%) | 24,969 (+5.219%) |
| `synthetic/counter-u32-1m` | synthetic | 1,048,576 | 363,274 | 370,835 (-2.081%) | 20,305 (+94.411%) | 16,743 (+95.391%) |
| `synthetic/json-512k` | synthetic | 524,288 | 89,202 | 89,202 (+0.000%) | 87,223 (+2.219%) | 86,458 (+3.076%) |
| `synthetic/skewed-bytes-256k` | synthetic | 262,144 | 184,316 | 184,316 (+0.000%) | 184,316 (+0.000%) | 184,316 (+0.000%) |
| `synthetic/small-json-1k` | synthetic | 1,024 | 315 | 314 (+0.317%) | 303 (+3.810%) | 303 (+3.810%) |
| `calgary/book1` | text | 768,771 | 256,323 | 256,323 (+0.000%) | 253,699 (+1.024%) | 252,749 (+1.394%) |
| `canterbury-large/bible.txt` | text | 4,047,392 | 889,339 | 889,339 (+0.000%) | 882,300 (+0.791%) | 879,408 (+1.117%) |
| `silesia/reymont` | text | 6,627,202 | 1,332,158 | 1,335,805 (-0.274%) | 1,322,723 (+0.708%) | 1,317,468 (+1.103%) |
| `silesia/webster` | text | 41,458,703 | 8,428,575 | 8,788,708 (-4.273%) | 8,346,952 (+0.968%) | 8,321,845 (+1.266%) |
| `synthetic/one-byte` | tiny | 1 | 6 | 5 (+16.667%) | 5 (+16.667%) | 5 (+16.667%) |
| `synthetic/tiny-text-200` | tiny | 200 | 118 | 118 (+0.000%) | 107 (+9.322%) | 106 (+10.169%) |
| `web/wasm/draco-decoder-0.160.0.wasm` | wasm | 285,747 | 66,140 | 66,140 (+0.000%) | 64,548 (+2.407%) | 64,342 (+2.718%) |
| `web/wasm/esbuild-0.19.11.wasm` | wasm | 11,449,260 | 2,216,933 | 2,239,496 (-1.018%) | 2,143,873 (+3.296%) | 2,124,805 (+4.156%) |
| `web/wasm/ffmpeg-core-0.12.6.wasm` | wasm | 32,129,114 | 7,160,955 | 7,260,282 (-1.387%) | 6,935,411 (+3.150%) | 6,875,175 (+3.991%) |
| `web/wasm/swc-wasm-web-1.3.101.wasm` | wasm | 19,192,780 | 2,751,746 | 2,775,101 (-0.849%) | 2,643,307 (+3.941%) | 2,608,069 (+5.221%) |
| `web/xml/android-strings.xml` | xml | 483,491 | 59,236 | 59,236 (+0.000%) | 58,334 (+1.523%) | 58,175 (+1.791%) |
| `web/xml/rec-xml-20081126.xml` | xml | 211,502 | 43,392 | 43,392 (+0.000%) | 42,796 (+1.374%) | 42,662 (+1.682%) |
| `web/xml/xhtml1-strict.dtd` | xml | 25,472 | 5,511 | 5,511 (+0.000%) | 5,433 (+1.415%) | 5,426 (+1.542%) |

