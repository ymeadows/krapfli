# Benchmark report

- Result sets: exp1-dev-small
- Split: dev; created: 2026-12-12T00:10:51+00:00
- Machine: macOS-26.7.3-arm64-arm-64bit-Mach-O (Apple M5, 10 cores); jobs: [5]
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
| `ref-q11` | 94 | 0 | 30,840,536 | 6,569,507 | 6,569,507 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/bib) | 0.0% (0/94; 94 equal, 0 worse) |
| `krapfli-e1` | 94 | 0 | 30,840,536 | 6,569,507 | 6,476,933 | +1.409% | +1.690% | +1.170% | +0.000% (synthetic/base64-random-256k) | 92.6% (87/94; 7 equal, 0 worse) |
| `krapfli-e10-w22` | 94 | 0 | 30,840,536 | 6,569,507 | 6,427,188 | +2.166% | +2.466% | +1.721% | +0.000% (synthetic/base64-random-256k) | 92.6% (87/94; 7 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 26.227 | 25.975 | - | - | 1.18 | 56.5 | 134.1 | 5.0 |
| `krapfli-e1` | 163.0 | 144.7 | - | - | 0.19 | 248.4 | 72.4 | 5.0 |
| `krapfli-e10-w22` | 1736.8 | 2464.4 | - | - | 0.02 | 502.3 | 69.9 | 5.0 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `krapfli-e1` | `krapfli-e10-w22` |
|---|---|---|---|
| binary | 7 | +4.721% (+0.782%) | +8.508% (+2.780%) |
| css | 7 | +1.806% (+1.288%) | +2.614% (+1.860%) |
| font | 2 | +1.423% (+1.477%) | +1.787% (+1.854%) |
| html | 6 | +1.395% (+1.199%) | +2.341% (+1.828%) |
| incompressible | 3 | +0.000% (+0.000%) | +0.000% (+0.000%) |
| js | 12 | +0.940% (+0.982%) | +1.342% (+1.391%) |
| json | 10 | +1.476% (+1.360%) | +2.663% (+2.592%) |
| repetitive | 2 | +4.833% (+5.988%) | +6.364% (+6.753%) |
| source | 11 | +0.901% (+0.855%) | +1.170% (+1.074%) |
| svg | 5 | +1.536% (+2.828%) | +2.315% (+2.970%) |
| synthetic | 3 | +0.295% (+1.160%) | +0.387% (+1.525%) |
| text | 18 | +1.393% (+1.280%) | +2.108% (+1.974%) |
| tiny | 2 | +0.000% (+0.000%) | +0.000% (+0.000%) |
| wasm | 2 | +3.234% (+2.924%) | +4.605% (+4.266%) |
| xml | 4 | +1.849% (+1.710%) | +3.149% (+3.105%) |

| category | `ref-q11` bytes | `krapfli-e1` bytes | `krapfli-e10-w22` bytes |
|---|---|---|---|
| binary | 216,768 | 206,534 | 198,326 |
| css | 91,922 | 90,262 | 89,519 |
| font | 302,077 | 297,778 | 296,680 |
| html | 386,163 | 380,775 | 377,123 |
| incompressible | 1,104,574 | 1,104,574 | 1,104,574 |
| js | 650,529 | 644,412 | 641,799 |
| json | 683,844 | 673,750 | 665,634 |
| repetitive | 38,358 | 36,504 | 35,917 |
| source | 317,975 | 315,111 | 314,254 |
| svg | 124,997 | 123,077 | 122,103 |
| synthetic | 263,080 | 262,303 | 262,062 |
| text | 1,527,599 | 1,506,327 | 1,495,395 |
| tiny | 36 | 36 | 36 |
| wasm | 733,755 | 710,024 | 699,962 |
| xml | 127,830 | 125,466 | 123,804 |

## Per-file results

Bytes per encoder; for non-baseline encoders the gain over the baseline follows in parentheses.

| file | category | original | `ref-q11` | `krapfli-e1` | `krapfli-e10-w22` |
|---|---|---|---|---|---|
| `calgary/obj1` | binary | 21,504 | 9,341 | 9,268 (+0.782%) | 9,164 (+1.895%) |
| `calgary/pic` | binary | 513,216 | 40,939 | 39,079 (+4.543%) | 38,636 (+5.625%) |
| `canterbury/kennedy.xls` | binary | 1,029,744 | 61,498 | 55,984 (+8.966%) | 49,271 (+19.882%) |
| `web/image/pillow-hopper.bmp` | binary | 49,290 | 34,645 | 32,247 (+6.922%) | 31,992 (+7.658%) |
| `web/image/pillow-hopper.jpg` | binary | 6,412 | 6,329 | 6,316 (+0.205%) | 6,316 (+0.205%) |
| `web/image/pillow-hopper.png` | binary | 30,605 | 30,593 | 30,451 (+0.464%) | 30,453 (+0.458%) |
| `web/image/pillow-hopper.tif` | binary | 49,597 | 33,423 | 33,189 (+0.700%) | 32,494 (+2.780%) |
| `web/css/bootstrap-5.3.2.css` | css | 280,813 | 24,533 | 23,846 (+2.800%) | 23,564 (+3.950%) |
| `web/css/bootstrap-5.3.2.min.css` | css | 232,948 | 22,695 | 22,311 (+1.692%) | 22,044 (+2.868%) |
| `web/css/fontawesome-6.5.1.all.css` | css | 140,798 | 19,643 | 19,327 (+1.609%) | 19,227 (+2.118%) |
| `web/css/fontawesome-6.5.1.all.min.css` | css | 102,641 | 18,860 | 18,650 (+1.113%) | 18,577 (+1.501%) |
| `web/css/github-markdown-5.5.0.css` | css | 28,316 | 4,315 | 4,271 (+1.020%) | 4,258 (+1.321%) |
| `web/css/highlightjs-11.9.0.github.min.css` | css | 1,309 | 478 | 477 (+0.209%) | 477 (+0.209%) |
| `web/css/normalize-8.0.1.css` | css | 6,138 | 1,398 | 1,380 (+1.288%) | 1,372 (+1.860%) |
| `web/font/fa-solid-900-6.5.1.ttf` | font | 419,720 | 145,576 | 141,277 (+2.953%) | 140,179 (+3.707%) |
| `web/font/fa-solid-900-6.5.1.woff2` | font | 156,496 | 156,501 | 156,501 (+0.000%) | 156,501 (+0.000%) |
| `canterbury/cp.html` | html | 24,603 | 6,894 | 6,833 (+0.885%) | 6,813 (+1.175%) |
| `web/html/rfc7932-brotli.html` | html | 419,498 | 89,577 | 87,902 (+1.870%) | 87,352 (+2.484%) |
| `web/html/rfc9110-http-semantics.html` | html | 1,187,554 | 152,518 | 151,127 (+0.912%) | 149,874 (+1.734%) |
| `web/html/w3c-html401-rec-19991224.html` | html | 54,609 | 7,858 | 7,755 (+1.311%) | 7,707 (+1.922%) |
| `web/html/wikipedia-Brotli-1180095248.html` | html | 208,554 | 29,997 | 29,671 (+1.087%) | 29,490 (+1.690%) |
| `web/html/wikipedia-Rust-1192796759.html` | html | 930,388 | 99,319 | 97,487 (+1.845%) | 95,887 (+3.456%) |
| `synthetic/random-1k` | incompressible | 1,024 | 1,028 | 1,028 (+0.000%) | 1,028 (+0.000%) |
| `synthetic/random-1m` | incompressible | 1,048,576 | 1,048,581 | 1,048,581 (+0.000%) | 1,048,581 (+0.000%) |
| `synthetic/zlib-json-256k` | incompressible | 54,961 | 54,965 | 54,965 (+0.000%) | 54,965 (+0.000%) |
| `web/js/d3-7.9.0.min.js` | js | 279,706 | 77,652 | 76,850 (+1.033%) | 76,385 (+1.632%) |
| `web/js/jquery-3.7.1.js` | js | 285,314 | 69,545 | 68,928 (+0.887%) | 68,696 (+1.221%) |
| `web/js/jquery-3.7.1.min.js` | js | 87,533 | 27,445 | 27,175 (+0.984%) | 27,067 (+1.377%) |
| `web/js/lodash-4.17.21.js` | js | 544,098 | 74,460 | 73,764 (+0.935%) | 73,538 (+1.238%) |
| `web/js/lodash-4.17.21.min.js` | js | 73,015 | 23,089 | 22,802 (+1.243%) | 22,593 (+2.148%) |
| `web/js/marked-11.1.1.min.js` | js | 35,141 | 9,815 | 9,736 (+0.805%) | 9,710 (+1.070%) |
| `web/js/preact-10.19.3.min.js` | js | 11,051 | 4,161 | 4,108 (+1.274%) | 4,087 (+1.778%) |
| `web/js/react-18.3.1.production.min.js` | js | 10,751 | 3,763 | 3,715 (+1.276%) | 3,701 (+1.648%) |
| `web/js/react-dom-18.3.1.development.js` | js | 1,080,227 | 180,984 | 179,333 (+0.912%) | 178,732 (+1.244%) |
| `web/js/react-dom-18.3.1.production.min.js` | js | 131,835 | 37,180 | 36,766 (+1.114%) | 36,545 (+1.708%) |
| `web/js/vue-3.4.15.global.js` | js | 517,474 | 94,624 | 93,893 (+0.773%) | 93,606 (+1.076%) |
| `web/js/vue-3.4.15.global.prod.js` | js | 147,177 | 47,811 | 47,342 (+0.981%) | 47,139 (+1.406%) |
| `web/js/jquery-3.7.1.min.js.map` | json | 134,755 | 48,646 | 48,418 (+0.469%) | 48,150 (+1.020%) |
| `web/json/cldr-en-numbers.json` | json | 7,912 | 980 | 945 (+3.571%) | 929 (+5.204%) |
| `web/json/countries-mledoze.json` | json | 1,245,358 | 94,756 | 93,489 (+1.337%) | 92,377 (+2.511%) |
| `web/json/vega-cars.json` | json | 100,492 | 6,584 | 6,493 (+1.382%) | 6,408 (+2.673%) |
| `web/json/vega-flights-5k.json` | json | 444,692 | 37,802 | 37,261 (+1.431%) | 36,773 (+2.722%) |
| `web/json/vega-movies.json` | json | 1,399,981 | 121,751 | 119,026 (+2.238%) | 117,880 (+3.179%) |
| `web/json/vega-us-10m.json` | json | 642,361 | 148,571 | 145,870 (+1.818%) | 142,995 (+3.753%) |
| `web/json/vuejs-core-3.4.15-package.json` | json | 4,966 | 1,426 | 1,417 (+0.631%) | 1,413 (+0.912%) |
| `web/json/world-atlas-2.0.2-countries-50m.json` | json | 756,420 | 205,190 | 202,921 (+1.106%) | 201,010 (+2.037%) |
| `web/json/world-atlas-2.0.2-land-110m.json` | json | 55,207 | 18,138 | 17,910 (+1.257%) | 17,699 (+2.420%) |
| `synthetic/repeat-a-1m` | repetitive | 1,048,576 | 14 | 13 (+7.143%) | 13 (+7.143%) |
| `synthetic/sparse-1m` | repetitive | 1,048,576 | 38,344 | 36,491 (+4.833%) | 35,904 (+6.363%) |
| `calgary/progl` | source | 71,646 | 14,003 | 13,842 (+1.150%) | 13,803 (+1.428%) |
| `calgary/progp` | source | 49,379 | 9,880 | 9,770 (+1.113%) | 9,720 (+1.619%) |
| `canterbury/fields.c` | source | 11,150 | 2,717 | 2,694 (+0.847%) | 2,693 (+0.883%) |
| `canterbury/grammar.lsp` | source | 3,721 | 1,124 | 1,113 (+0.979%) | 1,113 (+0.979%) |
| `web/src/cpython-3.12.1-unicodeobject.c` | source | 456,830 | 68,858 | 68,302 (+0.807%) | 68,025 (+1.210%) |
| `web/src/django-5.0.1-query.py` | source | 105,466 | 20,244 | 20,071 (+0.855%) | 20,040 (+1.008%) |
| `web/src/go-1.21.5-net-http-server.go` | source | 113,366 | 30,576 | 30,329 (+0.808%) | 30,261 (+1.030%) |
| `web/src/linux-6.7-sched-core.c` | source | 314,127 | 72,796 | 72,071 (+0.996%) | 71,888 (+1.247%) |
| `web/src/react-18.3.1-ReactFiberWorkLoop.new.js` | source | 110,152 | 22,628 | 22,451 (+0.782%) | 22,404 (+0.990%) |
| `web/src/redis-7.2.4-server.c` | source | 293,793 | 62,758 | 62,222 (+0.854%) | 62,084 (+1.074%) |
| `web/src/rust-1.75.0-str-mod.rs` | source | 88,734 | 12,391 | 12,246 (+1.170%) | 12,223 (+1.356%) |
| `web/svg/ghostscript-tiger.svg` | svg | 68,630 | 19,658 | 19,102 (+2.828%) | 18,729 (+4.726%) |
| `web/svg/mdi-rocket-launch-7.4.47.svg` | svg | 785 | 404 | 390 (+3.465%) | 392 (+2.970%) |
| `web/svg/mdi-sprite-7.4.47-account.svg` | svg | 357 | 208 | 190 (+8.654%) | 190 (+8.654%) |
| `web/svg/usa-states.svg` | svg | 58,766 | 14,510 | 14,258 (+1.737%) | 14,185 (+2.240%) |
| `web/svg/world-map-blank-borderless.svg` | svg | 392,928 | 90,217 | 89,137 (+1.197%) | 88,607 (+1.785%) |
| `synthetic/base64-random-256k` | synthetic | 262,144 | 196,629 | 196,629 (+0.000%) | 196,629 (+0.000%) |
| `synthetic/small-text-2k` | synthetic | 2,048 | 741 | 726 (+2.024%) | 725 (+2.159%) |
| `synthetic/text-256k` | synthetic | 262,144 | 65,710 | 64,948 (+1.160%) | 64,708 (+1.525%) |
| `calgary/bib` | text | 111,261 | 28,380 | 28,006 (+1.318%) | 27,823 (+1.963%) |
| `calgary/book2` | text | 610,856 | 165,262 | 163,736 (+0.923%) | 163,203 (+1.246%) |
| `calgary/news` | text | 377,109 | 112,968 | 111,646 (+1.170%) | 111,356 (+1.427%) |
| `calgary/paper1` | text | 53,161 | 15,457 | 15,323 (+0.867%) | 15,263 (+1.255%) |
| `calgary/paper2` | text | 82,199 | 24,850 | 24,596 (+1.022%) | 24,564 (+1.151%) |
| `calgary/trans` | text | 93,695 | 15,402 | 15,206 (+1.273%) | 14,998 (+2.623%) |
| `canterbury-large/world192.txt` | text | 2,473,400 | 474,913 | 468,412 (+1.369%) | 465,486 (+1.985%) |
| `canterbury/alice29.txt` | text | 152,089 | 46,487 | 45,838 (+1.396%) | 45,712 (+1.667%) |
| `canterbury/asyoulik.txt` | text | 125,179 | 42,712 | 42,215 (+1.164%) | 42,125 (+1.374%) |
| `canterbury/lcet10.txt` | text | 426,754 | 113,416 | 111,956 (+1.287%) | 111,670 (+1.539%) |
| `canterbury/plrabn12.txt` | text | 481,861 | 163,267 | 161,518 (+1.071%) | 161,085 (+1.336%) |
| `canterbury/xargs.1` | text | 4,227 | 1,464 | 1,420 (+3.005%) | 1,416 (+3.279%) |
| `web/json/vega-airports.csv` | text | 210,365 | 74,976 | 73,315 (+2.215%) | 72,592 (+3.180%) |
| `web/json/vega-stocks.csv` | text | 12,245 | 2,113 | 1,942 (+8.093%) | 1,826 (+13.583%) |
| `web/text/Blocks-15.1.0.txt` | text | 10,995 | 3,509 | 3,458 (+1.453%) | 3,429 (+2.280%) |
| `web/text/PropList-15.1.0.txt` | text | 136,397 | 21,348 | 21,149 (+0.932%) | 20,862 (+2.277%) |
| `web/text/Scripts-15.1.0.txt` | text | 184,280 | 34,922 | 34,489 (+1.240%) | 34,032 (+2.549%) |
| `web/text/UnicodeData-15.1.0.txt` | text | 1,914,200 | 186,153 | 182,102 (+2.176%) | 177,953 (+4.405%) |
| `synthetic/empty` | tiny | 0 | 1 | 1 (+0.000%) | 1 (+0.000%) |
| `synthetic/tiny-text-31` | tiny | 31 | 35 | 35 (+0.000%) | 35 (+0.000%) |
| `web/wasm/brotli-wasm-2.0.1_bg.wasm` | wasm | 1,379,304 | 456,869 | 437,734 (+4.188%) | 431,050 (+5.651%) |
| `web/wasm/sql-wasm-1.10.2.wasm` | wasm | 654,690 | 276,886 | 272,290 (+1.660%) | 268,912 (+2.880%) |
| `web/xml/XMLSchema-2001.xsd` | xml | 87,677 | 7,902 | 7,802 (+1.266%) | 7,783 (+1.506%) |
| `web/xml/cldr-de-44.xml` | xml | 559,067 | 40,197 | 39,444 (+1.873%) | 38,919 (+3.179%) |
| `web/xml/cldr-en-44.xml` | xml | 428,697 | 35,879 | 35,046 (+2.322%) | 34,579 (+3.623%) |
| `web/xml/cldr-ja-44.xml` | xml | 512,699 | 43,852 | 43,174 (+1.546%) | 42,523 (+3.031%) |

