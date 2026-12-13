# Snapshot 6, dev split, effort 10, files up to 4 MiB

- Result sets: exp6-dev-e10-small
- Split: dev; created: 2026-12-13T00:35:48+00:00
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
| `ref-q11-cli` | 95 | 0 | 35,034,840 | 6,569,542 | 6,569,542 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/bib) | 0.0% (0/95; 95 equal, 0 worse) |
| `ref-q11` | 95 | 0 | 35,034,840 | 6,569,542 | 6,569,521 | +0.000% | +0.567% | +0.000% | -0.010% (calgary/progp) | 23.2% (22/95; 70 equal, 3 worse) |
| `krapfli6-e10` | 95 | 0 | 35,034,840 | 6,569,542 | 6,389,754 | +2.737% | +3.669% | +2.312% | +0.000% (synthetic/zeros-4m) | 96.8% (92/95; 3 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 30.546 | 30.129 | - | - | 1.15 | 57.3 | 113.9 | 6.0 |
| `ref-q11` | 30.486 | 30.147 | - | - | 1.15 | 57.7 | 113.9 | 6.0 |
| `krapfli6-e10` | 1291.5 | 1283.1 | - | - | 0.03 | 1108.1 | 114.8 | 6.0 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11` | `krapfli6-e10` |
|---|---|---|---|
| binary | 7 | +0.000% (+0.000%) | +8.606% (+5.047%) |
| css | 7 | +0.004% (+0.005%) | +2.965% (+2.459%) |
| font | 2 | +0.000% (+0.000%) | +1.975% (+2.049%) |
| html | 6 | +0.000% (+0.000%) | +2.688% (+2.167%) |
| incompressible | 3 | +0.000% (+0.000%) | +0.000% (+0.000%) |
| js | 12 | +0.000% (+0.000%) | +1.633% (+1.672%) |
| json | 10 | +0.000% (+0.000%) | +3.755% (+3.457%) |
| repetitive | 3 | +0.000% (+0.000%) | +12.335% (+7.143%) |
| source | 11 | +0.001% (+0.000%) | +1.415% (+1.427%) |
| svg | 5 | +0.001% (+0.000%) | +2.946% (+5.972%) |
| synthetic | 3 | +0.000% (+0.000%) | +0.602% (+2.376%) |
| text | 18 | +0.000% (+0.000%) | +2.382% (+2.439%) |
| tiny | 2 | +5.263% (+26.389%) | +5.263% (+26.389%) |
| wasm | 2 | +0.000% (+0.000%) | +6.829% (+6.074%) |
| xml | 4 | +0.000% (+0.000%) | +3.728% (+3.737%) |

| category | `ref-q11-cli` bytes | `ref-q11` bytes | `krapfli6-e10` bytes |
|---|---|---|---|
| binary | 216,768 | 216,768 | 198,114 |
| css | 91,926 | 91,922 | 89,200 |
| font | 302,077 | 302,077 | 296,110 |
| html | 386,164 | 386,163 | 375,783 |
| incompressible | 1,104,578 | 1,104,574 | 1,104,574 |
| js | 650,530 | 650,529 | 639,909 |
| json | 683,845 | 683,844 | 658,169 |
| repetitive | 38,372 | 38,372 | 33,639 |
| source | 317,978 | 317,975 | 313,479 |
| svg | 124,998 | 124,997 | 121,315 |
| synthetic | 263,080 | 263,080 | 261,496 |
| text | 1,527,603 | 1,527,599 | 1,491,219 |
| tiny | 38 | 36 | 36 |
| wasm | 733,755 | 733,755 | 683,647 |
| xml | 127,830 | 127,830 | 123,064 |

## Per-file results

Bytes per encoder; for non-baseline encoders the gain over the baseline follows in parentheses.

| file | category | original | `ref-q11-cli` | `ref-q11` | `krapfli6-e10` |
|---|---|---|---|---|---|
| `calgary/obj1` | binary | 21,504 | 9,341 | 9,341 (+0.000%) | 9,096 (+2.623%) |
| `calgary/pic` | binary | 513,216 | 40,939 | 40,939 (+0.000%) | 38,470 (+6.031%) |
| `canterbury/kennedy.xls` | binary | 1,029,744 | 61,498 | 61,498 (+0.000%) | 50,757 (+17.466%) |
| `web/image/pillow-hopper.bmp` | binary | 49,290 | 34,644 | 34,645 (-0.003%) | 31,358 (+9.485%) |
| `web/image/pillow-hopper.jpg` | binary | 6,412 | 6,329 | 6,329 (+0.000%) | 6,291 (+0.600%) |
| `web/image/pillow-hopper.png` | binary | 30,605 | 30,594 | 30,593 (+0.003%) | 30,406 (+0.614%) |
| `web/image/pillow-hopper.tif` | binary | 49,597 | 33,423 | 33,423 (+0.000%) | 31,736 (+5.047%) |
| `web/css/bootstrap-5.3.2.css` | css | 280,813 | 24,533 | 24,533 (+0.000%) | 23,508 (+4.178%) |
| `web/css/bootstrap-5.3.2.min.css` | css | 232,948 | 22,695 | 22,695 (+0.000%) | 21,952 (+3.274%) |
| `web/css/fontawesome-6.5.1.all.css` | css | 140,798 | 19,643 | 19,643 (+0.000%) | 19,160 (+2.459%) |
| `web/css/fontawesome-6.5.1.all.min.css` | css | 102,641 | 18,861 | 18,860 (+0.005%) | 18,517 (+1.824%) |
| `web/css/github-markdown-5.5.0.css` | css | 28,316 | 4,316 | 4,315 (+0.023%) | 4,234 (+1.900%) |
| `web/css/highlightjs-11.9.0.github.min.css` | css | 1,309 | 479 | 478 (+0.209%) | 469 (+2.088%) |
| `web/css/normalize-8.0.1.css` | css | 6,138 | 1,399 | 1,398 (+0.071%) | 1,360 (+2.788%) |
| `web/font/fa-solid-900-6.5.1.ttf` | font | 419,720 | 145,576 | 145,576 (+0.000%) | 139,609 (+4.099%) |
| `web/font/fa-solid-900-6.5.1.woff2` | font | 156,496 | 156,501 | 156,501 (+0.000%) | 156,501 (+0.000%) |
| `canterbury/cp.html` | html | 24,603 | 6,895 | 6,894 (+0.015%) | 6,774 (+1.755%) |
| `web/html/rfc7932-brotli.html` | html | 419,498 | 89,577 | 89,577 (+0.000%) | 86,574 (+3.352%) |
| `web/html/rfc9110-http-semantics.html` | html | 1,187,554 | 152,518 | 152,518 (+0.000%) | 149,657 (+1.876%) |
| `web/html/w3c-html401-rec-19991224.html` | html | 54,609 | 7,858 | 7,858 (+0.000%) | 7,682 (+2.240%) |
| `web/html/wikipedia-Brotli-1180095248.html` | html | 208,554 | 29,997 | 29,997 (+0.000%) | 29,369 (+2.094%) |
| `web/html/wikipedia-Rust-1192796759.html` | html | 930,388 | 99,319 | 99,319 (+0.000%) | 95,727 (+3.617%) |
| `synthetic/random-1k` | incompressible | 1,024 | 1,029 | 1,028 (+0.097%) | 1,028 (+0.097%) |
| `synthetic/random-1m` | incompressible | 1,048,576 | 1,048,584 | 1,048,581 (+0.000%) | 1,048,581 (+0.000%) |
| `synthetic/zlib-json-256k` | incompressible | 54,961 | 54,965 | 54,965 (+0.000%) | 54,965 (+0.000%) |
| `web/js/d3-7.9.0.min.js` | js | 279,706 | 77,652 | 77,652 (+0.000%) | 75,779 (+2.412%) |
| `web/js/jquery-3.7.1.js` | js | 285,314 | 69,545 | 69,545 (+0.000%) | 68,604 (+1.353%) |
| `web/js/jquery-3.7.1.min.js` | js | 87,533 | 27,446 | 27,445 (+0.004%) | 27,017 (+1.563%) |
| `web/js/lodash-4.17.21.js` | js | 544,098 | 74,460 | 74,460 (+0.000%) | 73,314 (+1.539%) |
| `web/js/lodash-4.17.21.min.js` | js | 73,015 | 23,089 | 23,089 (+0.000%) | 22,480 (+2.638%) |
| `web/js/marked-11.1.1.min.js` | js | 35,141 | 9,815 | 9,815 (+0.000%) | 9,655 (+1.630%) |
| `web/js/preact-10.19.3.min.js` | js | 11,051 | 4,161 | 4,161 (+0.000%) | 4,068 (+2.235%) |
| `web/js/react-18.3.1.production.min.js` | js | 10,751 | 3,763 | 3,763 (+0.000%) | 3,676 (+2.312%) |
| `web/js/react-dom-18.3.1.development.js` | js | 1,080,227 | 180,984 | 180,984 (+0.000%) | 178,517 (+1.363%) |
| `web/js/react-dom-18.3.1.production.min.js` | js | 131,835 | 37,180 | 37,180 (+0.000%) | 36,426 (+2.028%) |
| `web/js/vue-3.4.15.global.js` | js | 517,474 | 94,624 | 94,624 (+0.000%) | 93,381 (+1.314%) |
| `web/js/vue-3.4.15.global.prod.js` | js | 147,177 | 47,811 | 47,811 (+0.000%) | 46,992 (+1.713%) |
| `web/js/jquery-3.7.1.min.js.map` | json | 134,755 | 48,646 | 48,646 (+0.000%) | 48,016 (+1.295%) |
| `web/json/cldr-en-numbers.json` | json | 7,912 | 980 | 980 (+0.000%) | 911 (+7.041%) |
| `web/json/countries-mledoze.json` | json | 1,245,358 | 94,756 | 94,756 (+0.000%) | 92,084 (+2.820%) |
| `web/json/vega-cars.json` | json | 100,492 | 6,584 | 6,584 (+0.000%) | 6,368 (+3.281%) |
| `web/json/vega-flights-5k.json` | json | 444,692 | 37,802 | 37,802 (+0.000%) | 35,528 (+6.016%) |
| `web/json/vega-movies.json` | json | 1,399,981 | 121,751 | 121,751 (+0.000%) | 117,327 (+3.634%) |
| `web/json/vega-us-10m.json` | json | 642,361 | 148,571 | 148,571 (+0.000%) | 140,317 (+5.556%) |
| `web/json/vuejs-core-3.4.15-package.json` | json | 4,966 | 1,427 | 1,426 (+0.070%) | 1,404 (+1.612%) |
| `web/json/world-atlas-2.0.2-countries-50m.json` | json | 756,420 | 205,190 | 205,190 (+0.000%) | 199,231 (+2.904%) |
| `web/json/world-atlas-2.0.2-land-110m.json` | json | 55,207 | 18,138 | 18,138 (+0.000%) | 16,983 (+6.368%) |
| `synthetic/repeat-a-1m` | repetitive | 1,048,576 | 14 | 14 (+0.000%) | 13 (+7.143%) |
| `synthetic/sparse-1m` | repetitive | 1,048,576 | 38,344 | 38,344 (+0.000%) | 33,612 (+12.341%) |
| `synthetic/zeros-4m` | repetitive | 4,194,304 | 14 | 14 (+0.000%) | 14 (+0.000%) |
| `calgary/progl` | source | 71,646 | 14,003 | 14,003 (+0.000%) | 13,761 (+1.728%) |
| `calgary/progp` | source | 49,379 | 9,879 | 9,880 (-0.010%) | 9,696 (+1.852%) |
| `canterbury/fields.c` | source | 11,150 | 2,717 | 2,717 (+0.000%) | 2,678 (+1.435%) |
| `canterbury/grammar.lsp` | source | 3,721 | 1,125 | 1,124 (+0.089%) | 1,098 (+2.400%) |
| `web/src/cpython-3.12.1-unicodeobject.c` | source | 456,830 | 68,858 | 68,858 (+0.000%) | 67,876 (+1.426%) |
| `web/src/django-5.0.1-query.py` | source | 105,466 | 20,245 | 20,244 (+0.005%) | 19,993 (+1.245%) |
| `web/src/go-1.21.5-net-http-server.go` | source | 113,366 | 30,577 | 30,576 (+0.003%) | 30,176 (+1.311%) |
| `web/src/linux-6.7-sched-core.c` | source | 314,127 | 72,796 | 72,796 (+0.000%) | 71,765 (+1.416%) |
| `web/src/react-18.3.1-ReactFiberWorkLoop.new.js` | source | 110,152 | 22,628 | 22,628 (+0.000%) | 22,305 (+1.427%) |
| `web/src/redis-7.2.4-server.c` | source | 293,793 | 62,758 | 62,758 (+0.000%) | 61,953 (+1.283%) |
| `web/src/rust-1.75.0-str-mod.rs` | source | 88,734 | 12,392 | 12,391 (+0.008%) | 12,178 (+1.727%) |
| `web/svg/ghostscript-tiger.svg` | svg | 68,630 | 19,659 | 19,658 (+0.005%) | 18,485 (+5.972%) |
| `web/svg/mdi-rocket-launch-7.4.47.svg` | svg | 785 | 404 | 404 (+0.000%) | 378 (+6.436%) |
| `web/svg/mdi-sprite-7.4.47-account.svg` | svg | 357 | 209 | 208 (+0.478%) | 188 (+10.048%) |
| `web/svg/usa-states.svg` | svg | 58,766 | 14,509 | 14,510 (-0.007%) | 14,032 (+3.288%) |
| `web/svg/world-map-blank-borderless.svg` | svg | 392,928 | 90,217 | 90,217 (+0.000%) | 88,232 (+2.200%) |
| `synthetic/base64-random-256k` | synthetic | 262,144 | 196,629 | 196,629 (+0.000%) | 196,628 (+0.001%) |
| `synthetic/small-text-2k` | synthetic | 2,048 | 741 | 741 (+0.000%) | 719 (+2.969%) |
| `synthetic/text-256k` | synthetic | 262,144 | 65,710 | 65,710 (+0.000%) | 64,149 (+2.376%) |
| `calgary/bib` | text | 111,261 | 28,380 | 28,380 (+0.000%) | 27,615 (+2.696%) |
| `calgary/book2` | text | 610,856 | 165,262 | 165,262 (+0.000%) | 162,983 (+1.379%) |
| `calgary/news` | text | 377,109 | 112,968 | 112,968 (+0.000%) | 111,175 (+1.587%) |
| `calgary/paper1` | text | 53,161 | 15,457 | 15,457 (+0.000%) | 15,214 (+1.572%) |
| `calgary/paper2` | text | 82,199 | 24,851 | 24,850 (+0.004%) | 24,432 (+1.686%) |
| `calgary/trans` | text | 93,695 | 15,403 | 15,402 (+0.006%) | 14,887 (+3.350%) |
| `canterbury-large/world192.txt` | text | 2,473,400 | 474,913 | 474,913 (+0.000%) | 464,545 (+2.183%) |
| `canterbury/alice29.txt` | text | 152,089 | 46,487 | 46,487 (+0.000%) | 45,593 (+1.923%) |
| `canterbury/asyoulik.txt` | text | 125,179 | 42,713 | 42,712 (+0.002%) | 41,948 (+1.791%) |
| `canterbury/lcet10.txt` | text | 426,754 | 113,416 | 113,416 (+0.000%) | 111,341 (+1.830%) |
| `canterbury/plrabn12.txt` | text | 481,861 | 163,267 | 163,267 (+0.000%) | 160,691 (+1.578%) |
| `canterbury/xargs.1` | text | 4,227 | 1,464 | 1,464 (+0.000%) | 1,400 (+4.372%) |
| `web/json/vega-airports.csv` | text | 210,365 | 74,976 | 74,976 (+0.000%) | 72,128 (+3.799%) |
| `web/json/vega-stocks.csv` | text | 12,245 | 2,113 | 2,113 (+0.000%) | 1,797 (+14.955%) |
| `web/text/Blocks-15.1.0.txt` | text | 10,995 | 3,510 | 3,509 (+0.028%) | 3,408 (+2.906%) |
| `web/text/PropList-15.1.0.txt` | text | 136,397 | 21,348 | 21,348 (+0.000%) | 20,756 (+2.773%) |
| `web/text/Scripts-15.1.0.txt` | text | 184,280 | 34,922 | 34,922 (+0.000%) | 33,880 (+2.984%) |
| `web/text/UnicodeData-15.1.0.txt` | text | 1,914,200 | 186,153 | 186,153 (+0.000%) | 177,426 (+4.688%) |
| `synthetic/empty` | tiny | 0 | 2 | 1 (+50.000%) | 1 (+50.000%) |
| `synthetic/tiny-text-31` | tiny | 31 | 36 | 35 (+2.778%) | 35 (+2.778%) |
| `web/wasm/brotli-wasm-2.0.1_bg.wasm` | wasm | 1,379,304 | 456,869 | 456,869 (+0.000%) | 415,062 (+9.151%) |
| `web/wasm/sql-wasm-1.10.2.wasm` | wasm | 654,690 | 276,886 | 276,886 (+0.000%) | 268,585 (+2.998%) |
| `web/xml/XMLSchema-2001.xsd` | xml | 87,677 | 7,902 | 7,902 (+0.000%) | 7,759 (+1.810%) |
| `web/xml/cldr-de-44.xml` | xml | 559,067 | 40,197 | 40,197 (+0.000%) | 38,684 (+3.764%) |
| `web/xml/cldr-en-44.xml` | xml | 428,697 | 35,879 | 35,879 (+0.000%) | 34,396 (+4.133%) |
| `web/xml/cldr-ja-44.xml` | xml | 512,699 | 43,852 | 43,852 (+0.000%) | 42,225 (+3.710%) |

