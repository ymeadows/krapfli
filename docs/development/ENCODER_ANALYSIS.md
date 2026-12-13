# ENCODER_ANALYSIS: Google Brotli C encoder, quality 10/11 pipeline

Pinned revision: google/brotli v1.2.1, commit `db24a98aed38a16de78cc05ca15cdd8dc2a0d92d`,
vendored read-only at `third_party/brotli-upstream`. Every `file:line` below is relative to
`third_party/brotli-upstream/c/` at that commit. Line numbers were read from the files, not
recalled. Where this document estimates compression upside, the number is labeled
**(estimate)** and has not been measured yet; Phase 3 benchmarks will replace estimates
with measurements.

Foundation decision (Phase 2 brief): recorded as D-001 in `docs/development/EXPERIMENTS.md`. krapfli is
built on a Rust IR of a Brotli stream (commands, literals, block splits, context modes,
context maps, distance parameters, prefix codes), seeded from the C encoder's q11 output
and optimized by IR-to-IR passes measured in exact serialized bits. This analysis is
written to support that design: it identifies which parts of the q11 output are worth
keeping as a seed and which approximations krapfli's own passes should remove.

Corrections to common descriptions of the q11 encoder, all verified in source:

- `MAX_NUM_MATCHES_H10` is **128**, not 325 (`enc/hash.h:236-237`). 325 is
  `MAX_ZOPFLI_LEN_QUALITY_11` (`enc/quality.h:42`), the copy length above which the parser
  stops evaluating every length.
- The short-distance linear scan at q11 covers backward distances **1 to 63**
  (`enc/hash_to_binary_tree_inc.h:213-219`, loop condition `i > stop` excludes 64) and stops
  as soon as it finds a match of length 3 or more.
- `ShouldMergeBlock` exists only in the quality 0 fast path (`enc/compress_fragment.c:365`,
  `:675`). It plays no role at q10/q11.
- `DecideOverLiteralContextModeling` (`enc/encode.c:410-441`) is only called for qualities
  below 10 (`enc/encode.c:543-556`). At q10/q11 the literal context model is built by
  `BrotliBuildMetaBlock` with 64 contexts per block type and histogram clustering.
- Distance-cache candidates are tried from the best **5** queued start positions, and new
  (non-cache) matches only from the best **2** (`enc/backward_references_hq.c:450`, `:536`,
  `enc/quality.h:54-57`).
- One-shot `BrotliEncoderCompress` has no special q10/q11 path in this version; it simply
  drives `BrotliEncoderCompressStream` (`enc/encode.c:1271-1329`).

---

## 1. End-to-end q11 data flow (`enc/encode.c`)

### 1.1 Parameter setup

1. `BrotliEncoderInitParams` defaults: quality 11, lgwin 22, mode generic, lgblock 0,
   npostfix 0, ndirect 0, `size_hint` 0 (`enc/encode.c:680-696`). The CLI instead picks the
   smallest lgwin whose window covers the file, capped at 24 (`tools/brotli.c:1417-1426`,
   `DEFAULT_LGWIN 24` at `tools/brotli.c:113`).
2. `EnsureInitialized` (`enc/encode.c:624-678`) runs `SanitizeParams` (`enc/quality.h:59-72`),
   `ComputeLgBlock`, `ChooseDistanceParams`, and `RingBufferSetup`.
3. `ComputeLgBlock` (`enc/quality.h:75-92`): with lgblock unset, lgblock = 16, raised to
   `min(18, lgwin)` when quality >= 9 and lgwin > 16. So at q11 and lgwin >= 18 the input
   block is **2^18 = 256 KiB**. A user-supplied lgblock is clamped to 16..24
   (`BROTLI_MIN/MAX_INPUT_BLOCK_BITS`, `include/brotli/encode.h:37-39`).
4. Ring buffer: `ComputeRbBits = 1 + max(lgwin, lgblock)` (`enc/quality.h:99-101`), plus a
   tail of `1 << lgblock` bytes (`enc/ringbuffer.h` `RingBufferSetup`).
5. `MaxMetablockSize = 1 << min(RbBits, 24)` (`enc/quality.h:103-108`). lgwin 22 gives
   8 MiB; lgwin 24 gives 16 MiB (the format's MLEN limit is 2^24).
6. `ChooseDistanceParams` (`enc/encode.c:598-622`): at q >= 4 it uses the user's
   `BROTLI_PARAM_NPOSTFIX/NDIRECT` (default 0/0), or 1/12 in font mode, and falls back to
   0/0 if the pair is invalid. **The parser therefore costs distances with npostfix = 0 and
   ndirect = 0**; a better pair is only chosen later per meta-block (Section 1.5).
7. Hasher: `ChooseHasher` selects type 10 (binary tree, H10) for every quality above 9
   (`enc/quality.h:158-159`). `size_hint` does not affect the q11 hasher.
8. Initial distance cache is 4, 11, 15, 16 (`enc/encode.c:752-755`), per RFC 7932.

### 1.2 Input chunking and the stream loop

`BrotliEncoderCompressStream` (`enc/encode.c:1609-1697`) copies input into the ring buffer
until one input block (`1 << lgblock`) is buffered (`RemainingInputBlockSize`,
`enc/encode.c:53-58`), then calls `EncodeData`. `EncodeData` (`enc/encode.c:962-1196`):

1. `InitOrStitchToPreviousBlock` (`enc/encode.c:1080-1081`, `enc/hash.h:486-503`) inserts
   the previous block's last 127 positions into the binary tree, which could not be
   inserted earlier because the tree needs 128 bytes of lookahead
   (`enc/hash_to_binary_tree_inc.h:298-326`).
2. `ChooseContextMode` (`enc/encode.c:472-482`): at q >= 10, `CONTEXT_SIGNED` if the data
   since the last flush is less than 75% UTF-8 (`kMinUTF8Ratio = 0.75`,
   `enc/utf8_util.h:18`), else `CONTEXT_UTF8`. LSB6 and MSB6 are never chosen.
3. `ExtendLastCommand` (`enc/encode.c:1090-1092`, `:882-948`): if the previous chunk ended
   on a copy (`last_insert_len_ == 0`), greedily extends that copy into the new chunk while
   bytes keep matching at the last distance. This is the only way a copy crosses a chunk
   boundary.
4. Parse the chunk with `BrotliCreateHqZopfliBackwardReferences` (`enc/encode.c:1102-1109`).
   The parse sees only `num_bytes` = this chunk (at most 256 KiB at default settings);
   matches may point back anywhere in the window, but a copy cannot extend past the chunk
   end (`max_len = num_bytes - pos`, `enc/backward_references_hq.c:427`).
5. Meta-block emission decision (`enc/encode.c:1118-1143`). The chunk's commands are
   buffered (merged with the next chunk) unless any of: `is_last`, `force_flush`,
   `processed_bytes + InputBlockSize > MaxMetablockSize`,
   `num_literals >= MaxMetablockSize / 8`, or `num_commands >= MaxMetablockSize / 8`.
   (`should_flush` with `MAX_NUM_DELAYED_SYMBOLS` applies only below q4.) There is no
   entropy-based or cost-based boundary choice: **meta-block boundaries are purely size
   thresholds**, always on chunk boundaries.
6. On emission: trailing literals become an insert-only command (`InitInsertCommand`,
   `enc/encode.c:1146-1150`, `enc/command.h:137-143`), then `WriteMetaBlockInternal`.

### 1.3 State carried across chunks and meta-blocks

- `dist_cache_[4]` persists across chunks and meta-blocks; the Zopfli parse of each chunk
  starts from it (`enc/backward_references_hq.c:904`, `:923`).
- `saved_dist_cache_` is snapshotted after each emitted meta-block (`enc/encode.c:1191`)
  and restored if a meta-block is downgraded to uncompressed (`enc/encode.c:518`, `:588`).
- `last_insert_len_` carries pending literals into the first command of the next chunk
  (`enc/backward_references_hq.c:620-623`, `:646`).
- The H10 tree persists across chunks (reset only on 32-bit position wrap,
  `enc/encode.c:1137-1139`, `:1178-1180`).
- `prev_byte_`, `prev_byte2_` seed the literal context at the next meta-block start
  (`enc/encode.c:1181-1186`).
- **The Zopfli cost model does not carry over.** It is rebuilt for each chunk, first from a
  heuristic literal estimate and then from that same chunk's first-pass commands
  (`enc/backward_references_hq.c:908-929`).

### 1.4 Compressed versus uncompressed

`WriteMetaBlockInternal` (`enc/encode.c:484-596`):

- `ShouldCompress` (`enc/encode.c:443-469`): uncompressed if `bytes <= 2`, or if
  `num_commands < bytes/256 + 2` and literals exceed 99% of bytes and the order-0 entropy
  of every 13th byte exceeds 7.92 bits/byte.
- After full encoding, if `bytes + 4 < compressed_bytes` the meta-block is re-emitted
  uncompressed and the distance cache restored (`enc/encode.c:586-595`).
- An uncompressed meta-block cannot be ISLAST, so a final one costs an extra empty
  last meta-block (`enc/brotli_bit_stream.c:1319-1323`).

### 1.5 Per meta-block pipeline at q >= 10

`BrotliBuildMetaBlock` (`enc/metablock.c:126-287`), then `BrotliOptimizeHistograms`
(`enc/encode.c:569-574`), then `BrotliStoreMetaBlock` (`enc/encode.c:575-582`):

1. **Distance parameter search** (`enc/metablock.c:156-189`): for npostfix 0..3, walk
   `ndirect_msb` upward from the previous starting point while
   `ComputeDistanceCost` (one whole-meta-block distance histogram:
   `BrotliPopulationCostDistance + extra bits`, `enc/metablock.c:82-124`) keeps decreasing,
   break on the first increase, then restart the next npostfix at `(msb - 1) / 2`. Greedy
   and local; ignores block splits and the 4 distance contexts; the parse is not redone.
   Commands are re-prefix-encoded with the winner (`RecomputeDistancePrefixes`,
   `enc/metablock.c:58-80`).
2. **Block splitting** for literals, commands, distances (`BrotliSplitBlock`, Section 4).
3. **Context histograms**: literal histograms indexed by `(block_type << 6) + context`
   with the single meta-block context mode for every type (`enc/metablock.c:198-206`,
   `enc/histogram.c:68-82`); distance histograms by `(type << 2) + CommandDistanceContext`
   (`enc/histogram.c:87-94`, `enc/command.h:166-173`); command histograms per type, no
   context.
4. **Clustering** of literal and distance histograms to at most 256 each
   (`kMaxNumberOfHistograms`, `enc/metablock.c:138`, `:248-250`, `:279-284`). This produces
   the context maps (Section 5).
5. `BrotliOptimizeHistograms` rewrites counts for RLE friendliness (Section 6.3).
6. Serialization (Section 6).

---

## 2. The Zopfli parser (`enc/backward_references_hq.c`)

### 2.1 Top level: `BrotliCreateHqZopfliBackwardReferences` (lines 814-935)

1. **Match collection pass** (lines 842-901). For each position `i` with
   `i + 3 < num_bytes` (`HashTypeLengthH10() == 4`): call `FindAllMatchesH10` (Section 3),
   storing all matches in one growing array (`num_matches[i]`, `matches[]`, capacity grown
   by `MAX_NUM_MATCHES_H10 + shadow_matches` per position, lines 861-863). Compound
   (attached prefix) dictionary matches are merged in when present (lines 869-878). If the
   longest match exceeds `MAX_ZOPFLI_LEN_QUALITY_11` (325): keep only that one match, insert
   the copied range into the tree with the sparse `StoreRangeH10`, zero `num_matches` for
   the next `len - 1` positions and jump past them (lines 885-896).
2. **Two parse iterations** (lines 910-929), each from scratch with fresh nodes and the
   original `dist_cache`, `last_insert_len`, `num_literals`:
   - Iteration 0 cost model: `ZopfliCostModelSetFromLiteralCosts` (lines 209-235).
   - Iteration 1 cost model: `ZopfliCostModelSetFromCommands` (lines 149-207) built from
     iteration 0's commands.
   - Each iteration: `ZopfliIterate` (lines 649-687) then `BrotliZopfliCreateCommands`
     (lines 604-647). The iteration-1 commands are final; there is no third pass and no
     convergence test.

Contrast q10: `BrotliCreateZopfliBackwardReferences` (lines 797-812) does one pass with the
literal-estimate model only, `MaxZopfliCandidates = 1`, `MaxZopfliLen = 150`, and a 16-byte
linear scan.

### 2.2 Cost model

`ZopfliCostModel` (lines 85-100): `cost_cmd_[704]`, `cost_dist_[alphabet_size_limit]`
(64 symbols at npostfix 0 and ndirect 0), cumulative `literal_costs_[num_bytes + 2]`,
`min_cost_cmd_`. All floats.

- **Iteration 0** (`SetFromLiteralCosts`, lines 209-235): per-position literal costs from
  `BrotliEstimateBitCostsForLiterals` (`enc/literal_cost.c:129-174`), an adaptive order-0
  estimate over a sliding window of +/-2000 bytes (non-UTF-8) or a UTF-8-position-aware
  +/-495 window, with a +0.029 bias, a soft floor (`cost < 1 -> 0.5 + cost/2`), and for
  UTF-8 an extra 0.35 to 0.7 bits on the first 2000 bytes (`enc/literal_cost.c:105-123`).
  Command symbol cost is `log2(11 + code)` and distance symbol cost `log2(20 + code)`
  (lines 228-233), that is, cheaper for smaller codes, with no data dependence.
- **Iteration 1** (`SetFromCommands`, lines 149-207): three **single, global, order-0**
  histograms over the chunk (literals, 704 command codes, distance codes for commands with
  `cmd_prefix >= 128`). `SetCost` (lines 117-147): Shannon cost `log2(sum) - log2(count)`,
  floored at 1 bit; missing symbols cost `log2(sum + #missing) + 2` for commands and
  distances, `log2(sum) + 2` for literals. Cumulative literal costs use a compensated sum
  (lines 196-205).
- What the model ignores, all of which the real encoder uses: literal context modeling
  (64 contexts per block type), block splitting of all three categories, block-switch
  costs, distance contexts, prefix-code integer lengths, and header costs. It also costs
  distances with the parse-time npostfix/ndirect (0/0), not the pair later chosen.

### 2.3 Graph and node representation

`ZopfliNode` (`enc/backward_references_hq.h:37-63`): `length` (copy length in low 25 bits,
`len + 9 - len_code` in high 7 bits), `distance` (32 bits), `dcode_insert_length` (insert
length in low 27 bits, short code + 1 in high 5 bits), and a union of `cost` / `next` /
`shortcut`. Node `p` stores only the single cheapest command **ending** at `p`. Literal
runs are not graph edges; inserts are modeled by choosing a command start from the
`StartPosQueue`.

### 2.4 `ZopfliIterate` (lines 649-687)

For `i` with `i + 3 < num_bytes`: `UpdateNodes`, then skipping:

- If `UpdateNodes` returned a copy length `>= BROTLI_LONG_COPY_QUICK_STEP` (16384,
  `enc/quality.h:45`), or the position's single match is longer than 325, skip that many
  positions; skipped positions only get `EvaluateNode` (they may become insert starts) but
  emit no outgoing commands (lines 667-684).
- Copies never start in the last 3 bytes of a chunk (`i + 3 < num_bytes`, line 663).

### 2.5 `EvaluateNode` and `StartPosQueue` (lines 271-311, 393-411)

- `EvaluateNode` replaces `nodes[pos].cost` with a distance-cache `shortcut`
  (`ComputeDistanceShortcut`, lines 341-363) and pushes `pos` as a candidate command start
  only if `cost(pos) <= LiteralCost(0, pos)`, that is, `costdiff = cost - L(pos) <= 0`.
  Positions reached more expensively than an all-literal prefix are never start candidates.
- `StartPosQueue` holds **8** `PosData` entries (`q_[8]`, masks `& 7`) sorted by `costdiff`.
  A push always inserts the new entry and evicts the current worst (lines 292-306), so the
  queue is "newest plus best 7 so far". The queue is global for the chunk, not windowed.
- Each `PosData` carries the exact last-4-distance cache for the best path to that start,
  from `ComputeDistanceCache` (lines 372-389), which walks `shortcut` links. Distance code 0
  and dictionary references do not push the cache (lines 349-362, 635-640).

### 2.6 `UpdateNodes` (lines 414-585)

1. `EvaluateNode(pos)` first, so `pos` can be its own start (insert length 0).
2. **Lower-bound pruning** (`ComputeMinimumCopyLength`, lines 314-337, called at 441-446):
   `min_cost = best_start.cost + min_cost_cmd + L(best_start, pos)`; starting at length 2,
   while `nodes[pos+len].cost <= min_cost` increment `len`, adding 1 bit at each copy-length
   extra-bit boundary (10, 14, 22, 38, ...). Lengths below `min_len` are skipped for every
   start and every candidate. This is a valid lower bound within the model (it omits the
   nonnegative insert-extra and distance costs) relative to the queued starts.
3. For `k < min(5, queue size)` (`MaxZopfliCandidates`, `enc/quality.h:54-57`):
   `base_cost = costdiff(start) + insert_extra_bits + L(0, pos)`.
   - **Distance-cache candidates** for all 16 short codes (lines 460-531) using
     `kDistanceCacheIndex/Offset` (lines 35-40): last, 2nd, 3rd, 4th distance, then last
     +/-1, +/-2, +/-3, then second-last +/-1, +/-2, +/-3 (RFC 7932 section 4; these 16 are
     fixed by the format). A continuation-byte check at `best_len` prunes quickly. `best_len`
     is shared across the 16 codes, so code `j` is only evaluated for lengths longer than
     every earlier code achieved (assumes lower short codes are cheaper). Every length up to
     the full match length is evaluated, with no 325 cap. Command codes below 128 (implicit
     distance 0) are used automatically when `j == 0`, insert code < 8, copy code < 16
     (`enc/command.h:61-80`). Cache distances beyond the current window are skipped
     ("Word dictionary -> ignore", line 472); compound-dictionary distances are resolved
     through chunk tables (lines 490-507); the "gray area" is skipped (lines 508-511).
   - **Explicit matches only for `k < 2`** (line 536). Matches are sorted by increasing
     length; `len` starts at `min_len` and advances monotonically, so for each length only
     the first (shortest-length-bucket, usually nearest) match that reaches it is costed.
     Dictionary matches and matches longer than 325 are evaluated **only at their full
     length** (lines 564-568). Distance cost is `distnumextra + cost_dist[symbol]` under the
     parse-time distance params (lines 548-559).
4. Returns the longest copy length that improved any node (used for the 16384 skip).

### 2.7 Back-tracking and command creation

- `ComputeShortestPathFromNodes` (lines 587-601) starts from the **furthest reached node**,
  not from the node minimizing `cost + cost of trailing literals`. Trailing bytes become
  `last_insert_len`.
- `BrotliZopfliCreateCommands` (lines 604-647) emits `Command`s with the short code chosen
  during the parse and updates `dist_cache` (non-dictionary, nonzero codes only).

### 2.8 Max distance and dictionary distance rules

- Backward limit: `max_backward_limit = (1 << lgwin) - 16` (`common/constants.h:100-101`);
  `max_distance = min(cur_ix, max_backward_limit)` (line 424).
- Static dictionary references use `distance = dictionary_start + gap + 1 + word_id +
  (transform << NDBITS(len))` where `dictionary_start = min(pos + stream_offset,
  max_backward_limit)` (lines 425-426, `enc/hash_to_binary_tree_inc.h:257`), and are kept
  only if `distance <= params->dist.max_distance` (`enc/hash_to_binary_tree_inc.h:258`).
  Early in a stream `dictionary_start` is small, so dictionary references are cheaper.
- `gap` is the total size of attached compound dictionaries (lines 434, 721, 835);
  distances in `(dictionary_start, dictionary_start + gap]` address them.

### 2.9 What is approximated, in summary

| Approximation | Where |
|---|---|
| Single-label DP: one best arrival per position, although future cost depends on the distance cache | `UpdateZopfliNode` lines 260-269 |
| Command starts restricted to an 8-entry queue; cache tried from 5, explicit matches from 2 | lines 279-306, 450, 536 |
| Only starts with `costdiff <= 0` | line 401 |
| One distance per length (first match reaching it) | lines 540-580 |
| Matches > 325 and dictionary matches only at full length | lines 564-568 |
| Order-0, block-free, context-free cost model; 2 iterations | lines 149-235, 910 |
| Cost model rebuilt per 256 KiB chunk; copies cannot cross chunk end | lines 427, 908-929 |
| Path end = furthest reached node | lines 587-601 |
| Long-copy skipping (16384, and >325 single matches) | lines 667-684, 885-896 |

---

## 3. H10 binary-tree match finder (`enc/hash_to_binary_tree_inc.h`, `enc/hash.h`)

Configuration: `BUCKET_BITS 17`, `MAX_TREE_SEARCH_DEPTH 64`, `MAX_TREE_COMP_LENGTH 128`
(`enc/hash.h:227-235`), `MAX_NUM_MATCHES_H10 128` (`enc/hash.h:236-237`, comment:
"MAX_NUM_MATCHES == 64 + MAX_TREE_SEARCH_DEPTH").

Structure: 2^17 buckets keyed by a 4-byte multiplicative hash (lines 27-32); each bucket is
the root of a binary tree that is lexicographically sorted on the 128-byte sequence and a
max-heap on position (lines 11-16). `forest_` holds two `uint32` children per window
position, so memory is `8 << lgwin` bytes plus 512 KiB of buckets (lines 81-90).

### 3.1 `FindAllMatches` (lines 202-266)

1. **Linear scan** of backward distances 1..63 at q11 (16 otherwise), lines 213-239. It
   only checks 2-byte prefixes and stops once `best_len > 2`, so it yields at most two
   matches (one of length 2, then one of length >= 3).
2. **Tree search** `StoreAndFindMatches` (lines 114-193), only if `best_len < max_length`:
   one root-to-leaf walk that re-roots the tree at `cur_ix`. Each step computes the match
   length from `min(best_len_left, best_len_right)` and emits a match whenever the length
   strictly increases (lines 164-167). Stops at depth 64, at a distance beyond
   `max_backward`, or when the comparison reaches `max_comp_len = min(max_length, 128)`.
3. **Static dictionary** (lines 244-264): `BrotliFindAllStaticDictionaryMatches` with
   `minlen = max(4, best_len + 1)` and `maxlen = min(37, max_length)`; one match per length.

Bound: at most 2 + 64 + 34 matches per position, which is why the buffer is 128.

### 3.2 What H10 can miss

- **Depth 64**: candidates more than 64 steps down the bucket's tree are never visited.
- **128-byte prefix eviction**: when a walk reaches 128 matching bytes, the older node is
  spliced out of the tree and its children adopted (lines 168-174). Among sequences sharing
  a 128-byte prefix only the newest survives, so an older occurrence with a longer total
  match becomes unreachable. The reported length is not capped at 128 (lines 158-161).
- **One distance per length**: the walk reports, for each new length, the node it happened
  to visit; a nearer or cheaper-to-code occurrence of the same length is not guaranteed.
- **Short matches**: lengths 2 and 3 are found only within 63 bytes (or by hash-collision
  accident); there is no length-3 search at larger distances.
- **Block-tail non-insertion**: positions with fewer than 128 bytes of chunk lookahead are
  searched but not inserted (`should_reroot_tree`, lines 122-123) until
  `StitchToPreviousBlock` runs for the next chunk (lines 298-326). In the final chunk they
  are never inserted.
- **Sparse insertion after long copies**: `StoreRange` (lines 280-296) inserts the last 63
  positions of a range, and inserts every 8th position before that only if the range
  exceeds 575 bytes. For long matches of 326 to about 575 bytes the interior is **not
  inserted at all**, and for longer ones only one position in 8. Later matches into the
  interior of long copies are therefore missed or misaligned. Called from
  `enc/backward_references_hq.c:892-894`.
- Hash collisions in 17-bit buckets consume search depth.

### 3.3 Static dictionary enumeration (`enc/static_dict.c`, `enc/static_dict_lut.c`)

- Lookup table: words of length 4..24 bucketed by `Hash15` of their first 4 bytes, plus
  uppercase-first and uppercase-all variants for ASCII words, deduplicated against existing
  entries (`enc/static_dict_lut.c:45-166`, 31,704 entries, check at line 168).
- `BrotliFindAllStaticDictionaryMatchesFor` (`enc/static_dict.c:72-493`) probes one bucket
  for `data[0..4]`, one for `data[1..5]` after a `" "` or `"."` prefix, one for `data[2..6]`
  after `"e "`, `"s "`, `", "`, or `"\xC2\xA0"`, and one for `data[5..9]` after
  `" the "` or `".com/"`.
- Covered transforms: identity, omit-last-1..9 (via `kCutoffTransforms`,
  `enc/hash.h:59-63`, and `enc/static_dict.c:114-135`), many identity-plus-suffix, the
  uppercase-first/all families with suffixes, and the prefix families. Cross-checking every
  transform id the code emits (`id + N * n`, `id + n` at line 142, `t * n` at lines
  448-449, and the cutoff table) against the RFC transform table (`common/transform.c`):
  **113 of 121 transforms are generated; the 8 OMIT_FIRST transforms (ids 3, 11, 26, 34,
  39, 40, 54, 55) are never searched**, because every lookup requires the input's leading
  bytes to equal the word's first 4 bytes. Suffix matches are only generated for full-word
  matches; uppercase words are matched only in full (no omit-last).
- `AddMatch` keeps, per length, the minimum `(distance << 5) | len_code`
  (`enc/static_dict.c:20-24`): one candidate per length, the smallest word/transform index,
  not necessarily the cheapest after entropy coding.
- `BROTLI_MAX_STATIC_DICTIONARY_MATCH_LEN = 37` (`enc/static_dict.h:20`) is format-implied
  (24-byte word plus the longest prefix/suffix).
- In H10, dictionary matches are only kept if **longer than the best LZ match** at that
  position (`minlen = max(4, best_len + 1)`, `enc/hash_to_binary_tree_inc.h:248`).
- The lookup-throttling heuristic in `SearchInStaticDictionary`
  (`dict_num_matches < dict_num_lookups >> 7`, `enc/hash.h:178`) applies only to the q2 to
  q9 hashers, not to H10.
- The trie path (`enc/static_dict.c:76-91`) is compiled only with `BROTLI_EXPERIMENTAL`.

---

## 4. Block splitting (`enc/block_splitter.c`, `enc/block_splitter_inc.h`)

`BrotliSplitBlock` (`enc/block_splitter.c:123-196`) splits three independent symbol
streams: the concatenated literals, the command codes, and the distance codes of commands
with explicit distances.

Constants (`enc/block_splitter.c:24-37`):

| Category | symbols per initial histogram | max histograms | sampling stride | switch cost (bits) |
|---|---|---|---|---|
| Literal | 544 | 100 | 70 | 28.1 |
| Command | 530 | 50 | 40 | 13.5 |
| Distance | 544 | 50 (`kMaxCommandHistograms`) | 40 | 14.6 |

`kMinLengthForBlockSplitting = 128`; `kIterMulForRefining = 2`;
`kMinItersForRefining = 100`.

`SplitByteVector` (`enc/block_splitter_inc.h:403-485`):

1. `num_histograms = min(length / symbols_per_histogram + 1, max_histograms)`
   (lines 416-419). Streams under 128 symbols get one block (lines 427-438).
2. `InitialEntropyCodes` (lines 12-30): histogram `i` seeded from one stride at
   `length * i / n` plus a pseudo-random offset (`MyRand`, seed 7, multiplier 16807,
   `enc/block_splitter.c:75-79`).
3. `RefineEntropyCodes` (lines 46-61): `2 * length / stride + 100` random stride samples
   (rounded up to a multiple of n), added round-robin to histograms regardless of content.
4. **10 iterations at q11** (3 at q10; line 458) of `FindBlocks` then `RemapBlockIds` then
   `BuildBlockHistograms` (Lloyd-style refinement).
5. `FindBlocks` (lines 66-166): per-symbol cost `log2(total) - log2(count)`, with
   `log2(total) + 2` for unseen symbols (lines 93-105); a Viterbi-like DP where each
   histogram's cost relative to the current best is capped at the switch cost and a switch
   bit is recorded when the cap is hit (lines 115-145); traceback switches at marked
   positions (lines 147-164). For the first 2000 symbols the switch cost is scaled by
   `0.77 + 0.07 * i / 2000` (lines 121-135).
6. `ClusterBlocks` (lines 203-395): per-block histograms, batch clustering 64 blocks at a
   time (`HISTOGRAMS_PER_BATCH`, `enc/block_splitter.c:85`) with only beneficial merges, then
   a global `BrotliHistogramCombine` to at most 256 types with
   `max_num_pairs = min(64 * n, n * n / 2)` (lines 309-324), then reassignment of each block
   to its cheapest final cluster by `BrotliHistogramBitCostDistance`, ties preferring the
   previous block's cluster (lines 333-361). Cluster histograms are not recomputed and
   reassignment is not iterated.

There is no explicit minimum block length at q11 (the greedy splitters with 512/1024
minimums in `enc/metablock.c:561-576` are used only below q10).

Key approximations: the literal split is computed on **context-free** order-0 histograms
although literals are later coded with 64 contexts per type; the switch cost is a constant
rather than the actual block-type and block-length code cost; the three categories are
split independently and before clustering; nothing is re-split after clustering or after
the context map is known.

---

## 5. Clustering and context maps (`enc/cluster_inc.h`, `enc/cluster.c`, `enc/metablock.c`)

### 5.1 `BrotliHistogramCombine` (`enc/cluster_inc.h:70-155`)

Greedy agglomerative merging with a pair "queue" whose element 0 is the best pair and the
rest is unsorted (lines 14-68, 125-146). Pair cost:
`cost_combo - cost(a) - cost(b) + 0.5 * ClusterCostDiff(size_a, size_b)`
(`enc/cluster_inc.h:32-34`, `enc/cluster.c:30-35`), where `ClusterCostDiff` is the entropy
reduction of the symbol map. New pairs are pushed only if
`cost_combo < max(0, pairs[0].cost_diff) - p.cost_diff` (line 43-52), and at most
`max_num_pairs` are kept. Merging proceeds while the best pair improves cost; afterwards
merges are forced until `num_clusters <= max_clusters` (lines 97-105).

### 5.2 `BrotliClusterHistograms` (`enc/cluster_inc.h:251-323`)

1. First pass in batches of `max_input_histograms = 64` (line 258), all pairs within a
   batch (`pairs_capacity = 64 * 64 / 2`).
2. Second pass over all surviving clusters with `max_num_pairs = min(64 * n, n * n / 2)`
   (lines 301-311) and `max_histograms = 256`.
3. `BrotliHistogramRemap` (lines 174-201): each input histogram is moved to its cheapest
   cluster once, then cluster histograms are rebuilt. One iteration only.
4. `BrotliHistogramReindex` (lines 213-249): canonical first-occurrence numbering.

### 5.3 Context maps built in `BrotliBuildMetaBlock`

- Literal: `num_literal_types * 64` histograms (literal context multiplier
  `1 << BROTLI_LITERAL_CONTEXT_BITS`, `enc/metablock.c:198-206`) clustered to at most 256
  (`enc/metablock.c:248-250`). With `disable_literal_context_modeling` the map is replicated
  across contexts (lines 254-264).
- Distance: `num_distance_types * 4` histograms to at most 256 (lines 266-284).
- Commands: no context map; one histogram per block type.
- The literal context mode is the same for every block type (`enc/metablock.c:203-205`,
  `enc/brotli_bit_stream.c:994-996`), and only UTF8 or SIGNED is ever chosen.
- `BrotliPopulationCost` (Section 6.5) is the objective everywhere; the actual context-map
  serialization cost (MTF + RLE + Huffman) is approximated only by the 0.5 weighted
  `ClusterCostDiff` term.

---

## 6. Entropy coding and serialization

### 6.1 Huffman construction (`enc/entropy_encode.c:68-147`)

`BrotliCreateHuffmanTree`: classic two-queue Huffman on counts clamped below by
`count_limit`; if `BrotliSetDepth` exceeds `tree_limit`, `count_limit` doubles and it
retries. Tree limit 15 for data codes (`enc/brotli_bit_stream.c:389`) and 5 for the
code-length code (`enc/brotli_bit_stream.c:324-325`), both format maxima. This is a
heuristic length limiter, not optimal (package-merge would be), and it does not consider
header cost. Ties are broken by symbol index (lines 45-51).

### 6.2 Code-length serialization

- `BuildAndStoreHuffmanTree` (`enc/brotli_bit_stream.c:349-397`): 1 symbol -> simple code
  with 4 header bits plus `max_bits`; 2 to 4 symbols -> `StoreSimpleHuffmanTree`
  (lines 242-279), with the 4-symbol tree-select bit from the built depths; otherwise
  `BrotliStoreHuffmanTree` (lines 283-345).
- `BrotliWriteHuffmanTree` (`enc/entropy_encode.c:402-452`): trailing zeros dropped; RLE
  (codes 16/17) decided only for alphabets longer than 50 by `DecideOverRleUse`
  (lines 372-400: use RLE if total repeated length > 2x number of runs, with runs of
  >= 3 zeros or >= 4 nonzeros). The repetition writers special-case 7 nonzero and 11 zero
  repeats (lines 174-179, 210-215). No cost comparison against alternative encodings.
- Code-length code: Huffman with limit 5, stored in the fixed storage order with the
  static 2-4 bit code and `skip_some` 0/2/3 (`enc/brotli_bit_stream.c:165-218`).

### 6.3 `BrotliOptimizeHuffmanCountsForRle` (`enc/entropy_encode.c:241-370`)

Applied to every final histogram at q >= 4 (`enc/metablock.c:653-671`,
`enc/encode.c:569-574`). Skips histograms with fewer than 16 nonzero (or fewer than 28
nonzero after a small hole-filling step); otherwise replaces runs of similar counts by
their average (`streak_limit = 1240`, 24.8 fixed point, `limit + 420`, `+120` at stride 4).
This trades data bits for header bits **without measuring either**; the unmodified
histogram is never compared.

### 6.4 Context maps, block switches, meta-block header

- `EncodeContextMap` (`enc/brotli_bit_stream.c:683-734`): always move-to-front (IMTF bit
  always 1, line 732), zero-run coding with `RLEMAX = min(floor(log2(max zero run)), 6)`
  (lines 692, 626-673). The format allows RLEMAX up to 16 and IMTF off; neither is chosen
  by cost.
- `StoreTrivialContextMap` (lines 794-830) is used when a map is "trivial"; at q10/q11
  `literal_context_map_size` is never 0, so the clustered map is always written.
- Block switch codes (`BuildAndStoreBlockSplitCode`, lines 760-791): Huffman codes over
  `num_types + 2` type codes and 26 length codes. `NextBlockTypeCode` (lines 58-65) prefers
  code 1 (last + 1) over code 0 (second last) when both apply, without checking which is
  cheaper.
- npostfix (2 bits), ndirect >> npostfix (4 bits), then 2 bits of context mode per literal
  block type (lines 990-996).
- Final insert-only command: copy length code fixed by `GetLengthCode(insertlen, 4, FALSE)`
  (`enc/command.h:137-143`), although any copy code with the right insert code is valid
  because decoding stops at MLEN.

### 6.5 `StoreMetaBlock` vs `Trivial` vs `Fast`

- q0/q1: fragment compressors (`enc/encode.c:1025-1059`). q2: `BrotliStoreMetaBlockFast`
  (`enc/brotli_bit_stream.c:1212-1289`, static command/distance codes when
  `n_commands <= 128`). q3: `BrotliStoreMetaBlockTrivial` (lines 1168-1210, one histogram
  per category, no splits, `BrotliWriteBits(13, 0)` for empty split/params headers).
  q4 to q11: `BrotliStoreMetaBlock` (lines 947-1086).

### 6.6 Bit-cost estimators and where they differ from real cost

- `BrotliBitsEntropy` (`enc/bit_cost.c:18-44`): Shannon entropy, floored at 1 bit per
  symbol overall.
- `BrotliPopulationCost` (`enc/bit_cost_inc.h:12-125`): 0 or 1 symbol = 12 bits, 2 symbols
  = 20 + total, 3 symbols = 28 + 2*sum - max, 4 symbols = 37 + ..., else entropy of data
  plus an estimated code-length-code cost: depths rounded from `-log2 p` and capped at 15,
  zero runs via code 17 only (code 16 never modeled), `18 + 2 * max_depth` for the
  code-length-code header, plus entropy of the code-length symbols.
- Differences from real cost: integer Huffman lengths versus entropy (real is higher,
  especially for skewed small histograms); the fixed 12/20/28/37 constants ignore alphabet
  width (`max_bits` is 8 for literals, 10 for commands, 6 or more for distances); repeat
  code 16 ignored; `BrotliOptimizeHuffmanCountsForRle` not modeled; context-map and
  block-switch costs only approximated; the floating `FastLog2` table
  (`enc/fast_log.h:44-55`).

---

## 7. Complete table of density-for-speed/memory trade-offs

Value is at q11 unless noted. "Constraint" says what makes changing it unsafe or safe.
Upside numbers are **estimates** of the size reduction from removing the limit, relative to
q11 output, on typical web and text corpora.

| # | Name | file:line | q11 value | Limits | Constraint on raising or removing | Upside (estimate) |
|---|---|---|---|---|---|---|
| 1 | `MAX_ZOPFLI_LEN_QUALITY_11` / `MaxZopfliLen` | `enc/quality.h:41-51`; used `enc/backward_references_hq.c:428, 565-568, 669-673, 887` | 325 (150 at q10) | Above this, only the full match length is costed; match list truncated to one match; positions inside skipped | Safe format-wise; the HQ path hard-codes the q11 constant at line 887 separately from `MaxZopfliLen`; node `length` field is 25 bits (`enc/backward_references_hq.h:38-40`) | 0.05 to 0.3% |
| 2 | `MaxZopfliCandidates` | `enc/quality.h:54-57`, `enc/backward_references_hq.c:429, 450` | 5 (1 at q10) | Queue starts tried for distance-cache candidates | Cannot exceed queue size 8 without enlarging `StartPosQueue` | 0.05 to 0.2% |
| 3 | Explicit-match start limit `k >= 2` | `enc/backward_references_hq.c:536` | 2 | Queue starts tried for new matches | Safe; quadratic time | 0.05 to 0.3% |
| 4 | `StartPosQueue` size | `enc/backward_references_hq.c:279-310` | 8 (masks `& 7`) | Candidate command starts | Power-of-two masks hard-coded | 0.1 to 0.3% (with 2, 3) |
| 5 | Start eligibility `cost <= L(0,pos)` | `enc/backward_references_hq.c:401` | costdiff <= 0 | Which positions can start inserts | Safe to relax | < 0.05% |
| 6 | Single label per node | `enc/backward_references_hq.c:260-269, 524, 576` | 1 | Distance-cache-dependent future cost collapsed | Needs a new DP state design | 0.2 to 1% |
| 7 | `ComputeMinimumCopyLength` pruning | `enc/backward_references_hq.c:314-337, 441-446` | lower bound | Short lengths skipped | Valid bound within model; keep | 0 |
| 8 | Distance-cache `best_len` sharing | `enc/backward_references_hq.c:460, 517-529` | monotone | Short code j only for longer lengths than earlier codes | Safe | < 0.05% |
| 9 | One distance per length for explicit matches | `enc/backward_references_hq.c:540-580`; `enc/hash_to_binary_tree_inc.h:164-167` | 1 | Cheaper alternative distances for shorter lengths | Needs richer match lists | 0.1 to 0.4% |
| 10 | `BROTLI_LONG_COPY_QUICK_STEP` | `enc/quality.h:45`, `enc/backward_references_hq.c:667` | 16384 | Skips parsing inside very long copies | Safe | < 0.02% except pathological inputs |
| 11 | Zopfli iterations | `enc/backward_references_hq.c:910` | 2 | Cost-model refinement | Safe; linear time per pass | 0.1 to 0.5% alone |
| 12 | Cost model: order-0, no blocks, no contexts, parse-time distance params | `enc/backward_references_hq.c:149-235` | single histograms | Parse optimizes the wrong objective | Safe | 1 to 3% (with iteration to convergence) |
| 13 | Iteration-0 heuristic costs | `enc/backward_references_hq.c:228-233`; `enc/literal_cost.c:61, 105-123, 136, 165-169` | `log2(11+i)`, `log2(20+i)`, windows 495/2000 | First-pass parse quality | Safe | indirect |
| 14 | `SetCost` floors | `enc/backward_references_hq.c:134-145` | min 1 bit; missing `log2(sum)+2` | Symbol costs | Safe | small |
| 15 | Chunked parse (lgblock) | `enc/quality.h:75-92`; `enc/encode.c:1102-1109`; `enc/backward_references_hq.c:427, 663` | 256 KiB | Cost model scope; copies cannot cross chunk end; last 3 bytes cannot start copies | lgblock 16..24 allowed; ring buffer and node arrays scale | 0.1 to 0.5% |
| 16 | Path end = furthest node | `enc/backward_references_hq.c:591-592` | furthest | End-of-chunk command choice | Safe | < 0.01% |
| 17 | `MAX_TREE_SEARCH_DEPTH` | `enc/hash.h:229` | 64 | Candidates per bucket | `MAX_NUM_MATCHES_H10` must be `64 + depth` (`enc/hash.h:236-237`); buffers sized from it (`enc/backward_references_hq.c:716, 861-862`) | 0.05 to 0.3% |
| 18 | `MAX_TREE_COMP_LENGTH` | `enc/hash.h:230`; `enc/hash_to_binary_tree_inc.h:23-25, 120-123, 168-174` | 128 | Older equal-prefix sequences evicted; tail positions not inserted | Also the store lookahead (`store_end`) and stitch window; must stay well below the ring-buffer tail `1 << lgblock` | 0.05 to 0.5% (repetitive data more) |
| 19 | `MAX_NUM_MATCHES_H10` | `enc/hash.h:237` | 128 | Match buffer per position | Memory-safety bound, not a tuning knob | 0 directly |
| 20 | `BUCKET_BITS` (H10) | `enc/hash.h:228` | 17 | Hash collisions consume depth | Safe; memory `4 << bits` | < 0.05% |
| 21 | Linear short scan | `enc/hash_to_binary_tree_inc.h:213-239` | distances 1..63, stops at len >= 3 | Length 2/3 matches farther away | Safe | < 0.05% (length-3 copies rarely pay) |
| 22 | `StoreRange` sparse insertion | `enc/hash_to_binary_tree_inc.h:280-296`; `enc/backward_references_hq.c:892-894` | last 63 + every 8th if > 575 | Matches into interiors of long copies | Safe; time | 0.05 to 0.5% on repetitive data |
| 23 | Static dictionary: OMIT_FIRST transforms not searched | `enc/static_dict.c:93-334` | 8 of 121 missing | Dictionary coverage | Safe | < 0.02% |
| 24 | Dictionary min length `max(4, best_len+1)` | `enc/hash_to_binary_tree_inc.h:248` | longer than LZ only | Dictionary references that tie or are shorter | Safe | < 0.05% |
| 25 | One dictionary match per length (min id) | `enc/static_dict.c:20-24` | 1 | Cost-best transform per length | Safe | < 0.02% |
| 26 | Dictionary max length | `enc/static_dict.h:20` | 37 | none (format) | Format-implied | 0 |
| 27 | Meta-block flush thresholds | `enc/encode.c:1118-1143`; `enc/quality.h:103-108` | size, literals and commands >= MaxMetablockSize/8 | Meta-block boundaries | MLEN <= 2^24 (format) | 0.1 to 1% (boundary optimization) |
| 28 | `ChooseContextMode` | `enc/encode.c:472-482`; `enc/utf8_util.h:18` | UTF8 or SIGNED by 75% UTF-8 test | Literal context mode; LSB6/MSB6 never tried | Format allows a mode per block type | 0.1 to 1% (binary, mixed) |
| 29 | Distance param search | `enc/metablock.c:156-189` | greedy npostfix 0..3, ndirect walk, single histogram | npostfix/ndirect | ndirect <= 120, npostfix <= 3 (`common/constants.h:64-65`); parse not redone | 0 to 1% (binary/structured) |
| 30 | Block split histogram caps | `enc/block_splitter.c:24-25`, `enc/block_splitter.c:190` | 100 / 50 / 50 | Initial entropy codes | `block_id` is `uint8_t` and `FindBlocks` asserts <= 256 (`enc/block_splitter_inc.h:80`) | 0.1 to 0.5% |
| 31 | Block switch costs | `enc/block_splitter.c:26-28` | 28.1 / 13.5 / 14.6 bits | Number of blocks | Safe; should be true cost | 0.2 to 1% |
| 32 | Sampling stride and refine iterations | `enc/block_splitter.c:29-37`; `enc/block_splitter_inc.h:46-61` | 70/40/40; `2*len/stride + 100` | Seed histograms | Safe | small |
| 33 | `FindBlocks` iterations | `enc/block_splitter_inc.h:458` | 10 (3 at q10) | Split refinement | Safe | small |
| 34 | Prologue switch discount | `enc/block_splitter_inc.h:121-135` | first 2000 symbols | Early splits | Heuristic | small |
| 35 | Context-free literal split | `enc/block_splitter.c:143-147` | order-0 | Literal block boundaries | Safe | 0.3 to 1.5% |
| 36 | `kMinLengthForBlockSplitting` | `enc/block_splitter.c:35` | 128 symbols | Short streams unsplit | Safe | tiny |
| 37 | Block clustering batch | `enc/block_splitter.c:85-86`; `enc/block_splitter_inc.h:223-224, 309-310` | 64 per batch; pairs `min(64n, n^2/2)` | Merge candidates | Memory O(n^2) pairs | small |
| 38 | Block types | `common/constants.h:21`; `enc/block_splitter_inc.h:323` | 256 | Format | Hard format limit | 0 |
| 39 | Histogram clustering batch `max_input_histograms` | `enc/cluster_inc.h:258` | 64 | First-pass pairs | Memory, time | 0.05 to 0.3% |
| 40 | Second-pass pair cap | `enc/cluster_inc.h:301-302` | `min(64n, n^2/2)` | Merge candidates | Memory | small |
| 41 | `kMaxNumberOfHistograms` | `enc/metablock.c:138` | 256 | Literal/distance trees | Format (NTREES <= 256) | 0 |
| 42 | Remap iterations | `enc/cluster_inc.h:316-317` | 1 | Context to cluster assignment | Safe | 0.1 to 0.5% |
| 43 | `ClusterCostDiff` weight | `enc/cluster_inc.h:32` | 0.5 | Context-map cost proxy | Safe | small |
| 44 | Same context mode for all literal types | `enc/metablock.c:203-205` | 1 mode | Per-type modes | Format allows per type | 0.05 to 0.5% |
| 45 | Huffman length limiting | `enc/entropy_encode.c:80-146` | count_limit doubling | Code optimality under 15-bit limit | Max depth 15 (format) | < 0.05% |
| 46 | Header-cost-blind code lengths | `enc/brotli_bit_stream.c:389-396` | none | Joint data + header optimum | Safe | 0.1 to 0.5% (more on small files) |
| 47 | `BrotliOptimizeHuffmanCountsForRle` | `enc/entropy_encode.c:241-370`; `enc/metablock.c:653-671` | always at q >= 4 | Unmeasured count smoothing | Safe to replace with measured choice | 0.05 to 0.3% |
| 48 | RLE decision for code lengths | `enc/entropy_encode.c:372-400, 423-428` | heuristic, only length > 50 | 16/17 usage | Safe | 0.02 to 0.1% |
| 49 | Context map RLEMAX cap and IMTF | `enc/brotli_bit_stream.c:692, 732` | <= 6, MTF always | Context-map bits | Format allows RLEMAX <= 16, IMTF 0/1 | 0.01 to 0.1% |
| 50 | Block type code 0 vs 1 tie | `enc/brotli_bit_stream.c:58-65` | prefers 1 | Switch bits | Safe | tiny |
| 51 | Final insert-only command copy code | `enc/command.h:137-143`; `enc/encode.c:1146-1150` | copy code for length 4 | Last command symbol | Safe (copy ignored at MLEN) | tiny |
| 52 | `ShouldCompress` and uncompressed fallback | `enc/encode.c:443-469, 586-595` | 7.92 bits/byte sample; `bytes + 4` | Raw meta-blocks | Safe | tiny except incompressible regions |
| 53 | `ExtendLastCommand` | `enc/encode.c:882-948` | greedy | Cross-chunk copies | Safe | tiny |
| 54 | `BrotliPopulationCost` approximations | `enc/bit_cost_inc.h:12-125` | entropy plus fixed constants | Every split/cluster decision | Replace with exact cost | indirect, 0.2 to 1% |

---

## 8. Ranked optimization opportunities for krapfli

Ranked by expected value (estimated size reduction times confidence), given the IR design.
All upside figures are **estimates** to be verified in Phase 3+.

1. **Cost model that sees the real encoding, iterated to convergence on true bits.**
   The C parser prices literals, commands, and distances with single order-0 histograms
   per 256 KiB chunk and stops after 2 passes (`enc/backward_references_hq.c:149-207, 910`),
   while the encoder then codes literals with up to 256 trees selected by 64 contexts per
   block type. krapfli can price each literal as `-log2` of its probability in the
   clustered tree for its (block type, context) under the current IR, price commands and
   distances per block type and distance context, include extra bits and the distance
   params actually chosen, and loop parse -> split -> cluster -> codes -> parse until the
   serialized size stops dropping (keeping the best). Upside 1 to 3% on text and web
   assets (estimate).

2. **Block splitting by true cost, context-aware for literals.** The literal split is
   chosen on context-free histograms with a constant 28.1-bit switch cost and up to 100
   seed histograms (`enc/block_splitter.c:24-28, 143-147`), and nothing is re-split after
   clustering. krapfli can split with the per-context clustered models, use the actual
   block-type and length code costs, refine boundaries locally, and alternate with
   clustering. Upside 0.5 to 2% on heterogeneous inputs such as bundles and HTML with
   inline scripts (estimate).

3. **Context-map and histogram clustering with exact costs and more effort.** Clustering
   uses `BrotliPopulationCost` estimates, batch limits of 64, capped pair lists, a 0.5
   weighted proxy for map cost, and one remap pass (`enc/cluster_inc.h:32, 258, 301-317`).
   krapfli can run k-means style remap to a fixed point, evaluate the exact serialized
   size of (trees + context map) for each candidate cluster count, and try all four context
   modes per literal block type (only UTF8/SIGNED, one per meta-block, today:
   `enc/encode.c:472-482`, `enc/metablock.c:203-205`). Upside 0.3 to 1.5% (estimate).

4. **State-aware optimal parse.** The DP keeps one arrival per position although future
   costs depend on the last-4-distance cache, restricts command starts to an 8-entry queue,
   tries cache candidates from 5 starts and new matches from 2
   (`enc/backward_references_hq.c:279-306, 450, 536`). krapfli can keep k best labels per
   position (distinct caches), consider every reachable start for explicit matches, and
   cost all lengths of long matches. Upside 0.3 to 1% (estimate), more on data with many
   repeat distances (structured text, JSON, CSS).

5. **Parse scope and boundaries.** Each 256 KiB chunk restarts the cost model, copies cannot
   cross the chunk end, the last 3 bytes cannot start a copy, and the path ends at the
   furthest reached node (`enc/backward_references_hq.c:427, 587-601, 663`). krapfli's
   parser should run over a whole meta-block (or file) with the model learned from the
   previous pass. Upside 0.1 to 0.5% (estimate).

6. **Exhaustive match finding.** H10 misses candidates beyond depth 64, evicts older
   sequences sharing a 128-byte prefix, reports one distance per length, finds length 2/3
   only within 63 bytes, and inserts long-copy interiors sparsely or not at all
   (`enc/hash.h:229-230`, `enc/hash_to_binary_tree_inc.h:168-174, 213-239, 280-296`). A
   suffix array with LCP over the window (plus a rolling-window variant for > 16 MiB)
   gives, per position, the minimum distance for every length, which the parser can then
   price exactly. Upside 0.1 to 0.5% typical, potentially several percent on highly
   repetitive inputs where the 128-byte eviction and sparse insertion bite (estimate).

7. **Prefix-code and header optimization on exact bits.** Code lengths come from
   count-limit Huffman, `BrotliOptimizeHuffmanCountsForRle` smooths counts without
   measuring, RLE use is a threshold heuristic, the context map always uses MTF with
   RLEMAX <= 6 (`enc/entropy_encode.c:80-146, 241-370, 372-400`,
   `enc/brotli_bit_stream.c:692, 732`). krapfli can choose, per tree, code lengths that
   minimize data bits plus serialized header bits (optimal length-limited codes, then local
   search over lengths and over the 16/17 run encoding), and pick IMTF and RLEMAX by size.
   Upside 0.1 to 0.5%, larger on small files where headers dominate (estimate).

8. **Meta-block boundary optimization.** Boundaries are pure size thresholds on chunk
   edges (`enc/encode.c:1118-1143`). krapfli can search split points (and merges) by
   serialized size, including placing boundaries where statistics change or where an
   uncompressed meta-block is cheaper. Upside 0.1 to 1% (estimate).

9. **Joint distance-parameter choice.** npostfix/ndirect are chosen greedily on one
   unsplit histogram after parsing with 0/0 (`enc/metablock.c:156-189`,
   `enc/encode.c:598-622`). krapfli can evaluate all 4 x 16 valid pairs by exact size
   with a re-parse under each finalist. Upside 0 to 1%, mostly binary and fixed-record data
   (estimate).

10. **Exact static-dictionary enumeration.** The 8 OMIT_FIRST transforms are never
    searched, dictionary matches must beat the LZ length, and only the minimum index per
    length is kept (`enc/static_dict.c:20-24, 93-334`,
    `enc/hash_to_binary_tree_inc.h:248`). krapfli can enumerate all 121 transforms with a
    trie or suffix structure over transformed words and keep the cost-best candidate per
    length. Upside under 0.1% generally, possibly 0.2 to 1% on small English or HTML files
    (estimate).

11. **Window size selection.** lgwin affects the stream header and the dictionary distance
    base `min(pos, (1 << lgwin) - 16)` (`enc/encode.c:178-198`,
    `enc/backward_references_hq.c:425-426`). For inputs larger than the window, a smaller
    lgwin makes dictionary references cheaper but loses far matches; krapfli can choose by
    size. Large-window Brotli is excluded by the project requirements. Upside small
    (estimate).

12. **Small serialization details.** Pick block-type code 0 vs 1 by cost
    (`enc/brotli_bit_stream.c:58-65`), choose the cheapest command symbol for the final
    insert-only command (`enc/command.h:137-143`), and pick the cheapest end node of each
    parse. Upside well under 0.1% (estimate), but cheap and exact.

---

## Appendix: file inventory read for this analysis

`enc/quality.h`, `enc/params.h`, `enc/backward_references_hq.c` and `.h`, `enc/hash.h`,
`enc/hash_base.h`, `enc/hash_to_binary_tree_inc.h`, `enc/block_splitter.c` and `.h`,
`enc/block_splitter_inc.h`, `enc/metablock.c`, `enc/metablock.h`, `enc/metablock_inc.h`,
`enc/brotli_bit_stream.c`, `enc/block_encoder_inc.h`, `enc/entropy_encode.c` and `.h`,
`enc/histogram.c`, `enc/histogram.h`, `enc/histogram_inc.h`, `enc/cluster.c`, `enc/cluster.h`,
`enc/cluster_inc.h`, `enc/encode.c`, `enc/literal_cost.c`, `enc/bit_cost.c`, `enc/bit_cost.h`,
`enc/bit_cost_inc.h`, `enc/static_dict.c`, `enc/static_dict.h`, `enc/static_dict_lut.c`,
`enc/static_dict_lut.h`, `enc/command.h`, `enc/prefix.h`, `enc/encoder_dict.c` (dictionary
initialization, lines 1-120 and the cutoff/shared-dictionary sections), `enc/fast_log.h`,
`enc/ringbuffer.h`, `common/constants.h`, `common/transform.c`, and the CLI window choice in
`tools/brotli.c`. Verified against the pinned commit with `git log -1`.
