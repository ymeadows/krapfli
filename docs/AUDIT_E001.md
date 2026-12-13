# Audit of experiment E-001 (krapfli versus Brotli quality 11)

> **Status.** This audit describes the tree as of December 11, 2026 (snapshot 1 of the encoder). It
> is kept as written and is not updated. Later changes that affect its findings:
>
> - Baseline label (finding 1): from E-002 on, the experiment log uses stock `brotli -q 11` (smallest
>   covering window, capped at 24 bits) as the primary baseline and labels the 22-bit library
>   default separately (`docs/development/EXPERIMENTS.md`).
> - Effort 10 over the full set was later measured in E-002 and later experiments, so the "only
>   sampled" caveat of finding 6 no longer applies.
> - The default effort is now 5.
> - Not rechecked against the current tree: finding 3 (7 bytes larger than stock on random inputs
>   above 4 MiB) and finding 7 (22-bit window header on tiny inputs). Later work added a stock
>   fallback and window derivation (`crates/krapfli-cli/src/window.rs`), which may have changed both.
>   The README Limitations section lists the known remaining cases.
>
> Script and output paths under `/private/tmp` (now shown as `<scratch>`) were session scratch
> files. They are not in the repository.

Auditor: independent skeptical re-run, December 11, 2026. Scripts and raw outputs live in
`<scratch>/audit/` (comp.py, dec.js, dec.py, rs/, go/, edge.py, speed.js,
tuned.py, comp.csv, e10.csv, edge.json). Nothing in `bench/` or krapfli's own decoder was used.

## Verdict: PARTIALLY CONFIRMED (the central size claim is confirmed; the labels and one secondary claim need correction)

Confirmed on my own runs:

- krapfli-snap1 at `--effort 1 --threads 1` produces valid RFC 7932 streams that are smaller than Google Brotli quality 11 in aggregate: 6,476,933 bytes versus 6,569,507 (1.409%) over the 94 dev-split files up to 4 MB (30,840,536 input bytes, input hashes match the manifest). Every number in the claimed table that I could recompute (bytes, 1.409%, median 1.170%, 87 improved, 7 equal, 0 worse) reproduces exactly, per file.
- All 94 outputs decode bit-exactly in five independent decoders. No decoder rejected or mis-decoded anything.
- Output is deterministic, window header is 22 bits (no large-window flag), no file is larger than the baseline.

Problems and caveats (none overturn the size result):

1. **Mislabeled baseline.** The report calls `ref-q11` "quality 11, lgwin 22 (stock defaults)". The stock CLI at `-q 11` (default window, also `-w 0`) totals **6,569,528** bytes, not 6,569,507. The 6,569,507 figure matches `-q 11 -w 24` byte for byte on all 94 files. So the team's baseline is really the lgwin 24 baseline. This is the stronger baseline (smaller by 21 bytes in total; 25 files differ, 22 smaller at w24, 3 larger by 1 byte), so it does not flatter krapfli. It is a documentation error and should be corrected. Against stock `-q 11`: 6,476,933 vs 6,569,528 = 1.4095%, median 1.2185%, 91 improved, 3 equal, 0 worse.
2. **Aggregate is dominated by a few categories and the baseline is untuned.** Against a per-file best of 18 stock-library settings (mode 0/1/2 times lgblock 0/16/18/20/22/24, quality 11, lgwin 24) the stock total drops to 6,554,117 (0.234% better than default). krapfli e1 is still 1.178% smaller than that and is not larger on any of the 94 files. So the claim survives a tuned baseline, but the headline gain overstates the gain versus a tuned reference by about 0.23 points.
3. **"Never larger than baseline" is false outside the dev corpus.** On incompressible inputs above 4 MiB krapfli is 7 bytes larger than stock q11 (4,194,319 vs 4,194,312 for 2^22 - 1 bytes of random; 4,194,320 vs 4,194,313 for 2^22; 4,194,321 vs 4,194,314 for 2^22 + 1). Negligible (0.0002%) but real, and the "0 worse" statement holds only for the dev split files tested (the files above 4 MB were excluded by the task).
4. **Tiny inputs and incompressible inputs are not gains.** Seven dev files are equal (not improved): empty, tiny-text-31, random-1k, random-1m, zlib-json-256k, base64-random-256k, fa-solid-900 woff2. Against the w24 baseline all seven are exactly equal. Against stock `-q 11`, four of them (empty, tiny-text-31, random-1k, random-1m) are 1 to 3 bytes smaller only because stock's default-window output is 1 to 3 bytes larger there; that is a framing difference, not compression.
5. **Six dev outputs are larger than the input** (empty to 1 byte, tiny-text-31 to 35, random-1k to 1028, random-1m to 1,048,581, zlib-json-256k to 54,965, woff2 to 156,501). This is normal for Brotli (uncompressed meta-block framing, 4 to 5 bytes) and equal to the baseline.
6. **Gain at effort 10 (secondary claim, only sampled).** On 20 varied files under 1 MB, `--effort 10 --lgwin 22` gives 1,145,830 bytes versus 1,169,521 for `-q 11 -w 24` (2.026% on this sample), consistent with the claimed 2.166% on the full set, but I did not run all 94 files at effort 10. I did not verify the claimed per-category effort 10 numbers.
7. **Window header.** All krapfli outputs, including 1 byte inputs, declare WBITS=22 (a 4 MiB ring buffer for a decoder). Stock uses smaller windows for small inputs (WBITS 10 to 22). This costs no bytes, but small-file decode memory is higher than necessary. Not a conformance problem.
8. **Decode speed.** The "70 versus 134 MB/s" concern is not reproduced. In-process timing shows krapfli e1 output decodes at essentially the same speed as the baseline (see below): +0.56% total time over the 10 largest files versus stock, +0.68% versus the w24 baseline, with per-file ratios from 0.82 to 1.04. This is consistent with the team's own suspicion that the 2x figure came from the harness (cached baseline times, process start-up). The requirement of at most 10% regression is met on this sample (the worst single file is +4.3%, world192.txt, near the noise level of this shared machine, roughly +/-3%).

## Method and commands

Machine: macOS arm64, shared; at most 3 parallel jobs. Dev split from `corpus/manifest.toml` (`split = "dev"`, 106 files), filtered to size <= 4,000,000 bytes = 94 files, 30,840,536 bytes (same as claimed). SHA-256 of every input checked against the manifest (0 mismatches).

For each file (comp.py):

- `krapfli-snap1 --effort 1 --threads 1 --force -o OUT IN`, run twice, outputs compared byte for byte (94 of 94 identical).
- Stock reference CLI `third_party/build/ref/brotli -q 11 -f -o OUT IN`, and the system `/opt/homebrew/bin/brotli -q 11` (version 1.2.1). Both are version 1.2.1 and produce byte-identical files (94 of 94).
- Same two with `-w 24`, and the reference with `-w 0`.
- Effort 10: `krapfli-snap1 --effort 10 --lgwin 22 --threads 1`, twice each, on 20 files under 1 MB (one or two per category, listed below).

Decoders (each compares the decoded bytes to the original file):

- (a) system `brotli -d -c FILE | cmp - ORIG`
- (b) Node v24 `zlib.brotliDecompressSync` (dec.js)
- (c) Python `brotli` 1.2.1 via `uv run --with brotli python dec.py` (dec.py)
- (d) Rust `brotli-decompressor` 5.0.3 crate, tiny cargo project (rs/)
- (e) Go `github.com/andybalholm/brotli` v1.3.0 (go/)

Header check (hdr.py) parses WBITS from the first bytes and flags the large-window marker (RFC 7932 sec. 9.1). Trailing-data check: appending one byte to a krapfli stream makes the system decoder report `corrupt input`, so decoders detect extra bytes, and every unmodified krapfli stream decodes cleanly in all decoders, so nothing is appended.

Tuned-baseline check (tuned.py): Python `brotli.compress(data, quality=11, mode=m, lgwin=24, lgblock=b)` for m in 0,1,2 and b in 0,16,18,20,22,24, best per file. Default library settings reproduce the CLI w24 sizes on all 94 files.

Speed (speed.js): Node `zlib.brotliDecompressSync`, 20 timed decodes per file per stream after one warm-up, minimum taken, then a second reversed-order pass to reduce order bias, minimum over both. Load average about 3 to 4 during the run.

Edge cases (edge.py): krapfli e1, then decode with all five decoders, then `--recompress` of the krapfli output and decode again.

## Recomputed aggregate (94 files, effort 1)

| baseline | baseline bytes | krapfli e1 bytes | aggregate gain | median per-file gain | mean per-file gain | improved / equal / worse |
|---|---:|---:|---:|---:|---:|---|
| claimed `ref-q11` (matches my `-q 11 -w 24` exactly) | 6,569,507 | 6,476,933 | 1.409% | 1.170% | 1.690% | 87 / 7 / 0 |
| stock `-q 11` (ref CLI and system CLI, identical) | 6,569,528 | 6,476,933 | 1.4095% | 1.2185% | 2.263% | 91 / 3 / 0 |
| `-q 11 -w 0` | 6,569,528 | 6,476,933 | same as stock | same | same | same |
| best of 18 tuned stock settings | 6,554,117 | 6,476,933 | 1.178% | not computed | not computed | krapfli larger on 0 files |

Claimed per-file krapfli-e1 sizes (from `exp1-dev-small.csv`) equal my sizes on all 94 files, so the encoder output reproduces exactly with the snapshot binary. There is no discrepancy in the krapfli column, only in the baseline label. The mean gain of 2.263% versus stock is larger than 1.690% versus w24 because tiny files (empty, 31 bytes, random-1k) gain 1 to 3 bytes only against stock's less compact small-file streams, which is a large percentage of a tiny file and not a real compression gain.

Per category aggregate gain versus the w24 baseline (effort 1): binary 4.721%, repetitive 4.833%, wasm 3.234%, xml 1.849%, css 1.806%, svg 1.536%, json 1.476%, font 1.423%, html 1.395%, text 1.393%, js 0.940%, source 0.901%, synthetic 0.295%, incompressible 0.000%, tiny 0.000%.

## Decoder matrix

| decoder | effort 1, 94 files | effort 10, 20 files | edge cases (15) | edge cases recompressed (15) |
|---|---|---|---|---|
| system brotli 1.2.1 CLI | 94/94 ok | 20/20 ok | 15/15 ok | 15/15 ok |
| Node v24 zlib | 94/94 ok | 20/20 ok | 15/15 ok | 15/15 ok |
| Python brotli 1.2.1 | 94/94 ok | 20/20 ok | 15/15 ok | 15/15 ok |
| Rust brotli-decompressor 5.0.3 | 94/94 ok | 20/20 ok | 15/15 ok | 15/15 ok |
| Go andybalholm/brotli 1.3.0 | 94/94 ok | 20/20 ok | 15/15 ok | 15/15 ok |

No decoder rejected or mis-decoded any file. The effort 10 outputs were also deterministic (20 of 20 identical across two runs).

## Stream-level conformance

- WBITS in the first byte(s): all 94 effort 1 outputs declare 22; effort 10 outputs declare 22 (19) and 16 (1, the 1 KiB random file); all 15 edge outputs declare 22. No stream declares more than 24 bits and no large-window marker is present. Stock q11 at default uses 10 to 22; `-w 24` uses 24 on all files. Maximum window is 16 MiB - 16, so any standard decoder accepts it.
- Deterministic: yes, 94 of 94 (effort 1) and 20 of 20 (effort 10) byte-identical across two runs with `--threads 1`.
- Not stored and nothing appended: compressed sizes are smaller than input for every compressible file, equal to the baseline for incompressible ones (framing overhead 4 to 5 bytes), and trailing bytes would be rejected by decoders, none were.
- Never larger than the baseline on the dev files: true against both stock `-q 11` and `-q 11 -w 24`. False beyond the dev set for random inputs of 4 MiB or more (item 3 above).

## Robustness probes

| case | input bytes | krapfli e1 bytes | stock q11 bytes | --recompress bytes | decode ok (4 decoders + system CLI) | recompress decode ok |
|---|---:|---:|---:|---:|---|---|
| empty | 0 | 1 | 2 | 1 | yes | yes |
| one_byte | 1 | 5 | 6 | 5 | yes | yes |
| one_byte_zero | 1 | 5 | 6 | 5 | yes | yes |
| ones_64k | 65536 | 13 | 13 | 13 | yes | yes |
| random_1MiB | 1048576 | 1048581 | 1048584 | 1048581 | yes | yes |
| rand_2p16 | 65536 | 65540 | 65541 | 65540 | yes | yes |
| rand_2p22m1 | 4194303 | 4194319 | 4194312 | 4194319 | yes | yes |
| rand_2p22 | 4194304 | 4194320 | 4194313 | 4194320 | yes | yes |
| rand_2p22p1 | 4194305 | 4194321 | 4194314 | 4194321 | yes | yes |
| text_2p16 | 65536 | 2272 | 2273 | 2272 | yes | yes |
| text_2p22m1 | 4194303 | 80671 | 87093 | 80670 | yes | yes |
| text_2p22 | 4194304 | 80671 | 87093 | 80670 | yes | yes |
| text_2p22p1 | 4194305 | 80671 | 87093 | 80670 | yes | yes |
| zero_runs | 4168495 | 933 | 933 | 933 | yes | yes |
| zeros_8MiB | 8388608 | 14 | 14 | 14 | yes | yes |

Notes: the 2^22 text cases are synthetic repetitive text, so the 7.4% gain there (80,671 vs 87,093) is not representative of real data. `--recompress` of krapfli's own output decodes identically in all cases (and shrinks the 4 MiB text cases by 1 byte). Zero-run and zeros inputs match the baseline. Stock q11 numbers above are the default window; at `-w 24` they are identical except random_1MiB, where w24 gives 1,048,581 (equal to krapfli).

## Decompression speed (in-process, Node, minimum of at least 20 decodes)

| file | orig bytes | stock q11 ms | q11 -w 24 ms | krapfli e1 ms | ratio vs stock | ratio vs w24 |
|---|---:|---:|---:|---:|---:|---:|
| canterbury-large/world192.txt | 2473400 | 2.940 | 2.944 | 3.066 | 1.043 | 1.042 |
| web/text/UnicodeData-15.1.0.txt | 1914200 | 1.673 | 1.671 | 1.663 | 0.994 | 0.995 |
| web/json/vega-movies.json | 1399981 | 0.809 | 0.808 | 0.838 | 1.036 | 1.036 |
| web/wasm/brotli-wasm-2.0.1_bg.wasm | 1379304 | 3.602 | 3.574 | 3.566 | 0.990 | 0.998 |
| web/json/countries-mledoze.json | 1245358 | 0.603 | 0.602 | 0.605 | 1.002 | 1.004 |
| web/html/rfc9110-http-semantics.html | 1187554 | 0.973 | 0.982 | 0.990 | 1.018 | 1.009 |
| web/js/react-dom-18.3.1.development.js | 1080227 | 1.031 | 1.040 | 1.047 | 1.015 | 1.007 |
| synthetic/sparse-1m | 1048576 | 0.395 | 0.391 | 0.322 | 0.816 | 0.824 |
| synthetic/repeat-a-1m | 1048576 | 0.382 | 0.383 | 0.384 | 1.004 | 1.002 |
| synthetic/random-1m | 1048576 | 0.060 | 0.057 | 0.056 | 0.935 | 0.981 |

Total time over these 10 files: krapfli e1 is 1.0056 times the stock q11 stream and 1.0068 times the w24 stream (geometric mean of per-file ratios versus stock 0.983). Ratios above 1 on world192, vega-movies, rfc9110 and react-dom are 1.5% to 4.3%; ratios below 1 on sparse-1m (0.82) reflect krapfli's smaller stream on that synthetic file. The wasm file shows no slowdown. A further sample of six effort 1 and effort 10 streams under 1 MB (same method) showed effort 1 within -1.6% to +1.3% of the w24 baseline and effort 10 within -0.8% to +11.3% (bootstrap-5.3.2.min.css 0.163 ms versus 0.147 ms, a sub-millisecond measurement near the noise floor; the other five effort 10 files within -0.8% to +3.0%). Conclusion: no evidence of a decode-speed regression beyond 10% in aggregate. The effort 10 css result is worth a closer look with a quieter machine and larger repetition counts.

## Effort 10 sample (20 files under 1 MB, `--effort 10 --lgwin 22`)

| file | orig | q11 -w 24 | krapfli e10 lgwin 22 | gain % |
|---|---:|---:|---:|---:|
| calgary/obj1 | 21504 | 9341 | 9164 | 1.895 |
| web/css/bootstrap-5.3.2.min.css | 232948 | 22695 | 22044 | 2.868 |
| web/font/fa-solid-900-6.5.1.ttf | 419720 | 145576 | 140179 | 3.707 |
| canterbury/cp.html | 24603 | 6894 | 6813 | 1.175 |
| synthetic/random-1k | 1024 | 1028 | 1028 | 0.000 |
| web/js/react-18.3.1.production.min.js | 10751 | 3763 | 3701 | 1.648 |
| web/js/jquery-3.7.1.min.js.map | 134755 | 48646 | 48150 | 1.020 |
| canterbury/fields.c | 11150 | 2717 | 2693 | 0.883 |
| web/svg/ghostscript-tiger.svg | 68630 | 19658 | 18729 | 4.726 |
| synthetic/small-text-2k | 2048 | 741 | 725 | 2.159 |
| canterbury/alice29.txt | 152089 | 46487 | 45712 | 1.667 |
| web/wasm/sql-wasm-1.10.2.wasm | 654690 | 276886 | 268912 | 2.880 |
| web/xml/cldr-en-44.xml | 428697 | 35879 | 34579 | 3.623 |
| web/image/pillow-hopper.png | 30605 | 30593 | 30453 | 0.458 |
| web/css/fontawesome-6.5.1.all.css | 140798 | 19643 | 19227 | 2.118 |
| web/font/fa-solid-900-6.5.1.woff2 | 156496 | 156501 | 156501 | 0.000 |
| web/html/w3c-html401-rec-19991224.html | 54609 | 7858 | 7707 | 1.922 |
| synthetic/zlib-json-256k | 54961 | 54965 | 54965 | 0.000 |
| web/js/lodash-4.17.21.js | 544098 | 74460 | 73538 | 1.238 |
| web/json/world-atlas-2.0.2-countries-50m.json | 756420 | 205190 | 201010 | 2.037 |

Total: 1,145,830 versus 1,169,521 for w24 (2.026% smaller), versus stock q11 1,169,525. On the two incompressible files krapfli is equal to the baseline.

## Full per-file table (effort 1, `--threads 1`)

Sizes in bytes. "stock q11" is `-q 11` with default window; "q11 -w 24" is the baseline the team actually used.

| file | cat | orig | stock q11 (w22) | q11 -w 24 | krapfli e1 | gain vs w24 % | gain vs w22 % |
|---|---|---:|---:|---:|---:|---:|---:|
| canterbury/alice29.txt | text | 152089 | 46487 | 46487 | 45838 | 1.396 | 1.396 |
| canterbury/asyoulik.txt | text | 125179 | 42713 | 42712 | 42215 | 1.164 | 1.166 |
| canterbury/cp.html | html | 24603 | 6895 | 6894 | 6833 | 0.885 | 0.899 |
| canterbury/fields.c | source | 11150 | 2717 | 2717 | 2694 | 0.847 | 0.847 |
| canterbury/grammar.lsp | source | 3721 | 1125 | 1124 | 1113 | 0.979 | 1.067 |
| canterbury/kennedy.xls | binary | 1029744 | 61498 | 61498 | 55984 | 8.966 | 8.966 |
| canterbury/lcet10.txt | text | 426754 | 113416 | 113416 | 111956 | 1.287 | 1.287 |
| canterbury/plrabn12.txt | text | 481861 | 163267 | 163267 | 161518 | 1.071 | 1.071 |
| canterbury/xargs.1 | text | 4227 | 1464 | 1464 | 1420 | 3.005 | 3.005 |
| canterbury-large/world192.txt | text | 2473400 | 474913 | 474913 | 468412 | 1.369 | 1.369 |
| calgary/bib | text | 111261 | 28380 | 28380 | 28006 | 1.318 | 1.318 |
| calgary/book2 | text | 610856 | 165262 | 165262 | 163736 | 0.923 | 0.923 |
| calgary/news | text | 377109 | 112968 | 112968 | 111646 | 1.170 | 1.170 |
| calgary/obj1 | binary | 21504 | 9341 | 9341 | 9268 | 0.782 | 0.782 |
| calgary/paper1 | text | 53161 | 15457 | 15457 | 15323 | 0.867 | 0.867 |
| calgary/paper2 | text | 82199 | 24851 | 24850 | 24596 | 1.022 | 1.026 |
| calgary/pic | binary | 513216 | 40939 | 40939 | 39079 | 4.543 | 4.543 |
| calgary/progl | source | 71646 | 14003 | 14003 | 13842 | 1.150 | 1.150 |
| calgary/progp | source | 49379 | 9879 | 9880 | 9770 | 1.113 | 1.103 |
| calgary/trans | text | 93695 | 15403 | 15402 | 15206 | 1.273 | 1.279 |
| web/js/react-18.3.1.production.min.js | js | 10751 | 3763 | 3763 | 3715 | 1.276 | 1.276 |
| web/js/react-dom-18.3.1.production.min.js | js | 131835 | 37180 | 37180 | 36766 | 1.114 | 1.114 |
| web/js/react-dom-18.3.1.development.js | js | 1080227 | 180984 | 180984 | 179333 | 0.912 | 0.912 |
| web/js/vue-3.4.15.global.prod.js | js | 147177 | 47811 | 47811 | 47342 | 0.981 | 0.981 |
| web/js/vue-3.4.15.global.js | js | 517474 | 94624 | 94624 | 93893 | 0.773 | 0.773 |
| web/js/lodash-4.17.21.min.js | js | 73015 | 23089 | 23089 | 22802 | 1.243 | 1.243 |
| web/js/lodash-4.17.21.js | js | 544098 | 74460 | 74460 | 73764 | 0.935 | 0.935 |
| web/js/jquery-3.7.1.min.js | js | 87533 | 27446 | 27445 | 27175 | 0.984 | 0.987 |
| web/js/jquery-3.7.1.js | js | 285314 | 69545 | 69545 | 68928 | 0.887 | 0.887 |
| web/js/d3-7.9.0.min.js | js | 279706 | 77652 | 77652 | 76850 | 1.033 | 1.033 |
| web/js/preact-10.19.3.min.js | js | 11051 | 4161 | 4161 | 4108 | 1.274 | 1.274 |
| web/js/marked-11.1.1.min.js | js | 35141 | 9815 | 9815 | 9736 | 0.805 | 0.805 |
| web/js/jquery-3.7.1.min.js.map | json | 134755 | 48646 | 48646 | 48418 | 0.469 | 0.469 |
| web/css/bootstrap-5.3.2.min.css | css | 232948 | 22695 | 22695 | 22311 | 1.692 | 1.692 |
| web/css/bootstrap-5.3.2.css | css | 280813 | 24533 | 24533 | 23846 | 2.800 | 2.800 |
| web/css/fontawesome-6.5.1.all.min.css | css | 102641 | 18861 | 18860 | 18650 | 1.113 | 1.119 |
| web/css/fontawesome-6.5.1.all.css | css | 140798 | 19643 | 19643 | 19327 | 1.609 | 1.609 |
| web/css/normalize-8.0.1.css | css | 6138 | 1399 | 1398 | 1380 | 1.288 | 1.358 |
| web/css/github-markdown-5.5.0.css | css | 28316 | 4316 | 4315 | 4271 | 1.020 | 1.043 |
| web/css/highlightjs-11.9.0.github.min.css | css | 1309 | 479 | 478 | 477 | 0.209 | 0.418 |
| web/font/fa-solid-900-6.5.1.ttf | font | 419720 | 145576 | 145576 | 141277 | 2.953 | 2.953 |
| web/font/fa-solid-900-6.5.1.woff2 | font | 156496 | 156501 | 156501 | 156501 | 0.000 | 0.000 |
| web/json/vega-cars.json | json | 100492 | 6584 | 6584 | 6493 | 1.382 | 1.382 |
| web/json/vega-movies.json | json | 1399981 | 121751 | 121751 | 119026 | 2.238 | 2.238 |
| web/json/vega-us-10m.json | json | 642361 | 148571 | 148571 | 145870 | 1.818 | 1.818 |
| web/json/vega-flights-5k.json | json | 444692 | 37802 | 37802 | 37261 | 1.431 | 1.431 |
| web/json/vega-stocks.csv | text | 12245 | 2113 | 2113 | 1942 | 8.093 | 8.093 |
| web/json/vega-airports.csv | text | 210365 | 74976 | 74976 | 73315 | 2.215 | 2.215 |
| web/json/world-atlas-2.0.2-countries-50m.json | json | 756420 | 205190 | 205190 | 202921 | 1.106 | 1.106 |
| web/json/world-atlas-2.0.2-land-110m.json | json | 55207 | 18138 | 18138 | 17910 | 1.257 | 1.257 |
| web/json/countries-mledoze.json | json | 1245358 | 94756 | 94756 | 93489 | 1.337 | 1.337 |
| web/json/vuejs-core-3.4.15-package.json | json | 4966 | 1427 | 1426 | 1417 | 0.631 | 0.701 |
| web/json/cldr-en-numbers.json | json | 7912 | 980 | 980 | 945 | 3.571 | 3.571 |
| web/text/UnicodeData-15.1.0.txt | text | 1914200 | 186153 | 186153 | 182102 | 2.176 | 2.176 |
| web/text/Blocks-15.1.0.txt | text | 10995 | 3510 | 3509 | 3458 | 1.453 | 1.481 |
| web/text/Scripts-15.1.0.txt | text | 184280 | 34922 | 34922 | 34489 | 1.240 | 1.240 |
| web/xml/cldr-en-44.xml | xml | 428697 | 35879 | 35879 | 35046 | 2.322 | 2.322 |
| web/xml/cldr-ja-44.xml | xml | 512699 | 43852 | 43852 | 43174 | 1.546 | 1.546 |
| web/xml/cldr-de-44.xml | xml | 559067 | 40197 | 40197 | 39444 | 1.873 | 1.873 |
| web/xml/XMLSchema-2001.xsd | xml | 87677 | 7902 | 7902 | 7802 | 1.266 | 1.266 |
| web/svg/ghostscript-tiger.svg | svg | 68630 | 19659 | 19658 | 19102 | 2.828 | 2.833 |
| web/svg/mdi-sprite-7.4.47-account.svg | svg | 357 | 209 | 208 | 190 | 8.654 | 9.091 |
| web/svg/usa-states.svg | svg | 58766 | 14509 | 14510 | 14258 | 1.737 | 1.730 |
| web/wasm/sql-wasm-1.10.2.wasm | wasm | 654690 | 276886 | 276886 | 272290 | 1.660 | 1.660 |
| web/wasm/brotli-wasm-2.0.1_bg.wasm | wasm | 1379304 | 456869 | 456869 | 437734 | 4.188 | 4.188 |
| web/src/cpython-3.12.1-unicodeobject.c | source | 456830 | 68858 | 68858 | 68302 | 0.807 | 0.807 |
| web/src/redis-7.2.4-server.c | source | 293793 | 62758 | 62758 | 62222 | 0.854 | 0.854 |
| web/src/rust-1.75.0-str-mod.rs | source | 88734 | 12392 | 12391 | 12246 | 1.170 | 1.178 |
| web/src/go-1.21.5-net-http-server.go | source | 113366 | 30577 | 30576 | 30329 | 0.808 | 0.811 |
| web/src/django-5.0.1-query.py | source | 105466 | 20245 | 20244 | 20071 | 0.855 | 0.859 |
| web/src/linux-6.7-sched-core.c | source | 314127 | 72796 | 72796 | 72071 | 0.996 | 0.996 |
| web/html/rfc7932-brotli.html | html | 419498 | 89577 | 89577 | 87902 | 1.870 | 1.870 |
| web/html/rfc9110-http-semantics.html | html | 1187554 | 152518 | 152518 | 151127 | 0.912 | 0.912 |
| web/html/w3c-html401-rec-19991224.html | html | 54609 | 7858 | 7858 | 7755 | 1.311 | 1.311 |
| web/html/wikipedia-Brotli-1180095248.html | html | 208554 | 29997 | 29997 | 29671 | 1.087 | 1.087 |
| web/html/wikipedia-Rust-1192796759.html | html | 930388 | 99319 | 99319 | 97487 | 1.845 | 1.845 |
| web/image/pillow-hopper.jpg | binary | 6412 | 6329 | 6329 | 6316 | 0.205 | 0.205 |
| web/image/pillow-hopper.png | binary | 30605 | 30594 | 30593 | 30451 | 0.464 | 0.467 |
| web/image/pillow-hopper.bmp | binary | 49290 | 34644 | 34645 | 32247 | 6.922 | 6.919 |
| web/image/pillow-hopper.tif | binary | 49597 | 33423 | 33423 | 33189 | 0.700 | 0.700 |
| web/svg/mdi-rocket-launch-7.4.47.svg | svg | 785 | 404 | 404 | 390 | 3.465 | 3.465 |
| web/svg/world-map-blank-borderless.svg | svg | 392928 | 90217 | 90217 | 89137 | 1.197 | 1.197 |
| web/text/PropList-15.1.0.txt | text | 136397 | 21348 | 21348 | 21149 | 0.932 | 0.932 |
| web/src/react-18.3.1-ReactFiberWorkLoop.new.js | source | 110152 | 22628 | 22628 | 22451 | 0.782 | 0.782 |
| synthetic/empty | tiny | 0 | 2 | 1 | 1 | 0.000 | 50.000 |
| synthetic/tiny-text-31 | tiny | 31 | 36 | 35 | 35 | 0.000 | 2.778 |
| synthetic/small-text-2k | synthetic | 2048 | 741 | 741 | 726 | 2.024 | 2.024 |
| synthetic/text-256k | synthetic | 262144 | 65710 | 65710 | 64948 | 1.160 | 1.160 |
| synthetic/repeat-a-1m | repetitive | 1048576 | 14 | 14 | 13 | 7.143 | 7.143 |
| synthetic/sparse-1m | repetitive | 1048576 | 38344 | 38344 | 36491 | 4.833 | 4.833 |
| synthetic/base64-random-256k | synthetic | 262144 | 196629 | 196629 | 196629 | 0.000 | 0.000 |
| synthetic/random-1k | incompressible | 1024 | 1029 | 1028 | 1028 | 0.000 | 0.097 |
| synthetic/random-1m | incompressible | 1048576 | 1048584 | 1048581 | 1048581 | 0.000 | 0.000 |
| synthetic/zlib-json-256k | incompressible | 54961 | 54965 | 54965 | 54965 | 0.000 | 0.000 |

## What I did not verify

- The held-out split and files above 4 MB.
- The effort 10 claim on all 94 files (only a 20 file sample).
- The CPU cost claims (145 s and 2,464 s); I did not measure compression CPU.
- Whether krapfli would beat a tuned baseline at lgwin 24 with large window flags (not standard RFC 7932).
