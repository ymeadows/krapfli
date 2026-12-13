# docs/development/MATH_SURVEY.md: Recent mathematical and algorithmic advances, assessed for krapfli

Prepared December 11, 2026. Scope: results published or announced from roughly mid-2025 through December 2026, checked against current sources (arXiv, conference proceedings, GitHub, lab and vendor announcements, Quanta, phys.org). Every citation below was located during this survey. Where I could only see an abstract or a secondary report, I say so. Where I could not verify a claim, I say that too.

## 0. Bottom line

Little of the recent "breakthrough" wave changes what krapfli should do. The headline results of 2025 and 2026 fall into three groups:

1. **Celebrated theory results** (directed SSSP below the sorting barrier, sublinear LZ77, new matrix multiplication bounds, AI-assisted proofs of famous conjectures). None of them touches a bottleneck krapfli has. Our parse graph is a DAG solvable in linear time, our window is only 16 MiB, and our hard problems are about modeling and combinatorial search over code tables, not asymptotic running time.
2. **Tooling that became real in this window.** These are the parts that matter: LLM-driven program search (AlphaEvolve became generally available on Google Cloud in July 2026; open-source equivalents exist), faster open-source MIP solvers (HiGHS 1.15 parallel branch-and-cut, NVIDIA cuOpt), and new Lean/Mathlib formalizations of prefix codes, Kraft's inequality and Huffman optimality, plus a fully verified Lean DEFLATE (lean-zip).
3. **Small, directly relevant engineering evidence** from the compression literature, for example a 2026 LZ77 codec paper that measured the gain from keeping several distance-cache states per position in an optimal parser.

No new result on length-limited Huffman codes, header-aware code construction, histogram clustering under entropy cost, or bounds for LZ77 with repeat-distance caches turned up. The useful parts are search tools, solver tools and proof libraries, not new theorems.

## 1. What the notable recent breakthroughs actually are

Before judging relevance, here is what the period's headline results are, as best I could verify.

| Result | Source | Status as verified here | Relevance |
|---|---|---|---|
| Directed SSSP in O(m log^(2/3) n), first to beat Dijkstra's O(m + n log n) on sparse directed graphs (Duan, Mao, Mao, Shu, Yin; STOC 2025 best paper) | https://arxiv.org/abs/2504.17033 ; Quanta, August 6, 2025: https://www.quantamagazine.org/new-method-is-the-fastest-way-to-find-the-best-routes-20250806/ | Peer reviewed | None (Section 2.1) |
| Follow-up: deterministic directed SSSP in O(m sqrt(log n) + sqrt(mn log n log log n)) (Duan, Mao, Shu, Yin; ICALP 2026) | https://arxiv.org/abs/2602.07868 ; https://drops.dagstuhl.de/storage/00lipics/lipics-vol374-icalp2026/LIPIcs.ICALP.2026.81/LIPIcs.ICALP.2026.81.pdf | Abstract read; listed in ICALP 2026 proceedings | None |
| AlphaEvolve (DeepMind, May 2025), then "Mathematical exploration and discovery at scale" (Georgiev, Gomez-Serrano, Tao, Wagner, November 2025): 67 problems, improved best known on 23, matched 36 | https://arxiv.org/abs/2506.13131 ; https://arxiv.org/abs/2511.02864 ; Quanta, April 13, 2026: https://www.quantamagazine.org/the-ai-revolution-in-math-has-arrived-20260413/ | Confirmed via Quanta and arXiv | Method relevant (Section 2.6) |
| AlphaEvolve generally available on Google Cloud (July 2026; private preview December 2025) | https://cloud.google.com/blog/products/ai-machine-learning/alphaevolve-is-available-for-everyone ; https://infoq.com/news/2026/07/alphaevolve-generally-available | Vendor announcement; InfoQ notes no independent benchmarks | Tool relevant |
| Matrix multiplication exponent omega < 2.371177 using AlphaEvolve as a refinement step (August 2026) | arXiv 2608.16884, reported by https://groundtruth.day/news/alphaevolve-tightened-the-matrix-multiplication-exponent.html | Secondary report only; I did not open the arXiv note | None |
| Nesterov accelerated gradient convergence question settled with ChatGPT assistance (Ryu, October 2025) | https://arxiv.org/abs/2510.23513 (per Quanta) | Reported by Quanta | None (continuous optimization; our problems are discrete) |
| AI-assisted resolution of roughly 100 Erdős problems (mostly literature search, some new proofs); OpenAI counterexample to the Erdős unit distance conjecture (May 2026) | Quanta, August 3, 2026: https://www.quantamagazine.org/how-ai-tore-through-a-mathematical-community-20260803/ ; https://arxiv.org/abs/2601.22401 | Reported by Quanta | None |
| Claimed AI-assisted results on the Jacobian conjecture, Navier-Stokes (with forcing), and the Riemann hypothesis (Lean-checked claim, November 2026) | phys.org, November 2026: https://phys.org/news/2026-11-ai-host-big-math-problems.html | Secondary press reports only. I did not verify any of these and treat them as unconfirmed | None regardless of truth |
| STOC 2026 best papers: QMA vs QCMA oracle separation; monotonicity testing lower bound | https://www.cs.columbia.edu/2026/the-theory-group-wins-big-at-stoc-2026/ | University announcements | None |

None of the famous results is about prefix codes, LZ77, or histogram clustering. The relevant material comes from narrower venues (ALENEX, SEA, DCC, cs.IT) and from tooling.

## 2. Candidate results by encoder subproblem

### 2.1 Optimal parsing (shortest path on the position DAG with state-dependent costs)

**Candidate A: "Breaking the Sorting Barrier for Directed SSSP" and its 2026 follow-up.**
- Citation: Duan et al., https://arxiv.org/abs/2504.17033 ; Duan, Mao, Shu, Yin, https://arxiv.org/abs/2602.07868
- What it shows: deterministic SSSP on general directed graphs with non-negative real weights in O(m log^(2/3) n), improved in 2026 to O(m sqrt(log n log log n)) on sparse graphs, in the comparison-addition setting.
- Why it might apply: optimal parsing is a shortest-path problem.
- Expected benefit: none. The parse graph is a DAG whose vertices (positions) are already in topological order, so single-source shortest path is a single forward DP pass in O(n + E), which is optimal. These algorithms target general graphs where a priority queue is needed; they never beat O(m) and they carry large constants. A 2025 experimental implementation (https://arxiv.org/pdf/2511.03007v3) compares the 2025 algorithm with Dijkstra on general graphs, not DAGs.
- The real difficulty is elsewhere. Costs depend on (a) the 4-entry distance cache, which turns the graph into a product of positions times cache states, and (b) adaptive entropy statistics that depend on the whole parse. Neither paper addresses state explosion or cost circularity.
- Verdict: **REJECT.** Wrong regime: a DAG in topological order is already linear time.

**Candidate B: multi-state bounded DP with distance-cache state (WZIP, 2026).**
- Citation: Y. (Cody) Wu, "WZIP and WLZ4: LZ77 Codecs with Match-Length-Dependent Sliding Windows," arXiv, October 2026, https://arxiv.org/abs/2610.14079 ; code at https://github.com/icodywu/WZIP/tree/v1.0.0 (license not stated in what I read).
- What it shows (from the HTML full text): each DP node stores price, back pointer, pending literal run and an offset cache in move-to-front order. Lower levels keep one path per position (the zstd/LZMA approach, which the paper notes is a heuristic). From level 12 it keeps three nodes per position, one per literal-run class, each with its own cache, and level 13 adds one parse/recount alternation over 128 KiB regions. Reported Silesia gains: +0.25% ratio for the three-state parser and +0.17% more for the extra pass, though the paper says these are not cleanly isolated. The author states it remains "a bounded dynamic program, not a bit-optimal parse."
- Why it applies: Brotli's insert-and-copy commands and its 4-entry distance cache (codes 0 to 15 refer to cache entries and small deltas) create exactly this state dependence. Google's Zopfli-style parser keeps one state per position and is known to stop after about two cost-model iterations.
- Expected benefit: small but real, on the order of 0.1% to 0.5%, plausibly more on data with many repeat distances (structured or tabular text). This is engineering evidence from a different format, not a theorem.
- Obstacles: the state space (position times cache contents) is large; one needs dominance pruning (keep a state only if no other state at the same position is both cheaper and has a "more useful" cache) and a beam width K. Costs are still approximate because the entropy model depends on the parse.
- Verdict: **EXPERIMENT** (top priority, see shortlist).

**Candidate C: Wu, "Lempel-Ziv Parsing with Match-Length-Dependent Windows: Universality and Limits."**
- Citation: https://arxiv.org/abs/2610.06530 (October 2026, submitted to IEEE Trans. Inf. Theory).
- What it shows: universality and redundancy analysis for LZ variants in which a match of length l may reference at most W(l) symbols back, so short matches get short distance fields.
- Why it might apply: Brotli's distance coding already makes short distances cheap, so the analysis has the same flavor.
- Obstacles: it describes a format change (decoder-side window rule) and, per the search summary of the paper, explicitly does not cover repeat-offset caches or adaptive prices. Brotli's decoder cannot be changed.
- Verdict: **REJECT** for direct use. The intuition (do not pay for long distances on short matches) is already captured by an exact cost model in the parser.

### 2.2 Match finding (all candidates per position, window up to 16 MiB)

**Candidate D: Ellert and Nalbach, "Practical and Space-Efficient LZ77 and LZ Pre-Compression via String Synchronizing Sets."**
- Citation: https://arxiv.org/abs/2609.30193 (September 2026, full version of an ALENEX 2027 paper).
- What it shows: LZ77 factorization without a suffix array, using string synchronizing sets. A 3-approximation runs 12 to 19 times faster than the classical LPF algorithm with 14 times less memory; the exact parallel algorithm is 1.4 to 2.9 times faster than parallel LPF with 9 times less memory on 32 threads.
- Why it might apply: it is the newest practical LZ77 construction result.
- Obstacles: it computes a greedy longest-previous-factor parse (or an approximation). An optimal parser needs, at every position, the full set of Pareto-optimal (length, distance) candidates, that is, for each achievable length the cheapest distance (by Brotli distance-code cost, including cache hits). That is a different and larger output. At 16 MiB, a plain suffix array plus LCP (for example libsais) builds in well under a second and fits easily in memory, so space and speed are not our constraints.
- Verdict: **REJECT.** Solves a problem we do not have (memory/speed for huge inputs) and not the one we do (exhaustive candidate enumeration).

**Candidate E: Dinklage, "Efficient Large-Scale Text Precompression via Approximate LZ77 Parsings," SEA 2026.**
- Citation: LIPIcs vol. 371, SEA 2026, paper 16, https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.SEA.2026.16 ; code https://github.com/pdinklag/alz
- What it shows: approximate LZ77 parsings using less space than the input, used as a precompressor for very large inputs.
- Verdict: **REJECT.** Targets inputs far beyond Brotli's window; approximation is the opposite of what an ultra-effort encoder wants.

**Candidates F: other 2026 string-index results.** "Constructing Suffixient Arrays Revisited" (https://arxiv.org/abs/2605.04258), "Compressed Inverse Suffix Arrays" (https://arxiv.org/abs/2607.17287), near-real-time online LPF and reversed LZ77 (https://arxiv.org/abs/2602.15311), and fully dynamic LZ77 (https://arxiv.org/abs/2502.12000).
- What they show: space-efficient or online/dynamic indexing for repetitive or streaming text.
- Verdict: **REJECT** for all. They optimize space or update time, and our 16 MiB offline setting can afford an uncompressed SA, LCP and inverse SA. The relevant algorithm for exhaustive candidates is classical: walk LCP intervals around each position's SA rank and keep, for each length, the candidate with minimum distance-code cost (the Ferragina, Nitto, Venturini bit-optimal framework, https://arxiv.org/abs/0802.0835). Nothing from 2025 or 2026 improves on that for our regime.

**Candidate G: "Optimized LZ77 Compression Using Match Expansion and Search Space Pruning" (Chanda, Baldota, Wu), DCC 2026.**
- Citation: listed in DBLP for DCC 2026 (https://dblp.org/db/conf/dcc/dcc2026.html, which blocked automated access during this survey; the listing came via search results).
- Status: I could not read the paper. Title suggests speed-oriented pruning, which is the opposite of krapfli's goal.
- Verdict: **REJECT pending reading**; low expected value.

### 2.3 Entropy coding (length-limited Huffman, joint code and header cost)

**Candidate H: "Massively Parallel Algorithms for Huffman Coding."**
- Citation: https://arxiv.org/abs/2610.09157 (October 2026).
- What it shows: near-linear total work parallel (PRAM/MPC) construction of unrestricted Huffman codes.
- Verdict: **REJECT.** Our alphabets have at most 704 symbols; construction time is negligible. It does not handle length limits or header cost.

**Candidate I: length-limited code construction in 2026 applications.** Package-merge (Larmore and Hirschberg, 1990) remains the method used in 2026 papers (for example https://arxiv.org/abs/2605.01086 and https://arxiv.org/abs/2607.18758, both of which merely use it).
- Verdict: no new algorithm found. Package-merge is already optimal for the length-limited problem without header cost.

**Joint optimization of code lengths with Brotli's header serialization.** I searched specifically for recent work that treats the code table and its serialized cost as one objective. Nothing from the survey window turned up; the closest work concerns compact storage of prefix codes (for example https://arxiv.org/abs/1410.3438, 2014), which is a different goal. This is therefore an open engineering problem, not something a new paper solves. Its structure suggests exact methods are feasible for small cases: the header cost is a function of the code-length sequence in symbol order (with run-length codes 16 and 17 and a second-level 18-symbol code-length code limited to length 5), while the payload cost is sum(count_i * len_i) subject to the Kraft equality and lengths at most 15. A local search over length vectors (moves that keep Kraft sum at 1, for example lengthen one symbol and shorten another, or flatten runs to create RLE-friendly sequences) with exact evaluation, seeded by package-merge, is the natural method. For alphabets of a few dozen used symbols an ILP or MaxSAT model can certify optimality, giving a measured gap for the heuristic.
- Verdict: **EXPERIMENT** (shortlist item 2), but credit it to classical methods, not to a recent result.

### 2.4 Clustering and partitioning (block splitting, histogram clustering, context maps)

**Candidates J: 2026 clustering papers.** "A Simple Algorithm for Clustering Discrete Distributions" (https://arxiv.org/abs/2604.23512, April 2026) gives a projection plus k-means method for Bernoulli and Gaussian mixtures under a separation condition. "Sparse clustering via the Deterministic Information Bottleneck algorithm" (https://arxiv.org/abs/2601.20628, January 2026) does feature-weighted DIB clustering.
- Why they might apply: Brotli histogram clustering is clustering of discrete distributions, and the classical agglomerative information bottleneck (merge the pair whose merge increases total entropy least) is essentially what Brotli's cluster.c does, with a header-cost term.
- Obstacles: neither paper optimizes our objective (total coded bits = sum over clusters of count times entropy plus per-histogram header cost, with a cap of 256 clusters and a context-map cost). Statistical recovery under separation assumptions says nothing about worst-case minimum coded size on a given file.
- Verdict: **REJECT.**

**Recent theory on Bregman/KL k-means.** I found no 2025 or 2026 approximation result for KL (Bregman) clustering of histograms; the known guarantees (for example O(log k) via k-means++-style seeding) are older and weaker than what local search achieves in practice.
- Verdict: nothing to adopt.

**What remains.** Block splitting with fixed histograms is a Viterbi-style DP (exact); the hard parts are the joint choice of histograms, block count, clustering and context map, which are non-convex and combinatorial. No new result found changes this. The best available lever is better search (Section 2.6): exact evaluation of total bits, plus local search moves (move one context or block type between clusters, split a cluster, swap) and periodic re-running of the block-split DP with the current cluster histograms. Small instances (for example one block type's 64-entry context map with at most 8 clusters) can be solved or bounded exactly via a set-partitioning formulation, which tells us how far the heuristic is from optimal.
- Verdict for the local-search plus exact-gap program: **EXPERIMENT** (shortlist item 3), again classical in origin.

### 2.5 Information-theoretic bounds on remaining headroom

- Wu 2026 (https://arxiv.org/abs/2610.06530): asymptotic universality and redundancy for a different family of parsers; per the paper it excludes repeat-offset caches and adaptive prices. Asymptotic redundancy results say nothing quantitative about a 100 KB web asset. **REJECT** for headroom estimation.
- "The Okinawa Lectures on Entropy" (Landsman, https://arxiv.org/abs/2608.14523, August 2026): large deviations and quantum entropies; no coding content in the abstract. **REJECT.**
- "The 2026 Algorithmic Information Theory Data Compression Challenge" (https://arxiv.org/abs/2606.17712): a benchmark, not a bound. Not evaluated further.

No recent result gives a usable headroom bound for the Brotli format. The honest way to estimate headroom is empirical: compute relaxed lower bounds for a fixed parse (for example, payload at ideal adaptive or static entropy with zero header cost, or per-context ideal coding) and compare with what krapfli emits. This shows how many bits are in headers versus payload versus parse choice, which tells us where to spend effort. **EXPERIMENT** (shortlist item 5).

### 2.6 Search: program search, solvers, local search

**Candidate K: AlphaEvolve and open-source analogs (OpenEvolve, ShinkaEvolve).**
- Citations: AlphaEvolve, https://arxiv.org/abs/2506.13131 ; scale study, https://arxiv.org/abs/2511.02864 ; GA on Google Cloud, https://infoq.com/news/2026/07/alphaevolve-generally-available ; ShinkaEvolve (ICLR 2026), https://www.alphaxiv.org/abs/2509.19349 ; OpenEvolve use example, https://arxiv.org/abs/2607.25335
- What they show: an LLM proposes code mutations, an automatic evaluator scores them, and an evolutionary database keeps the best. On 67 math construction problems AlphaEvolve beat the state of the art on 23. It works best when there is a cheap, exact, ungameable score.
- Why it applies: krapfli has exactly such a score: total compressed bytes on a fixed corpus, with a reference decoder round-trip as a hard validity gate. Good targets are self-contained heuristics with a clear interface: block-split cost and merge rules, histogram-merge ordering, context-map seeding, Huffman length tweaks, parser pruning rules.
- I found no published application of these systems to zstd, Brotli or DEFLATE heuristics (searches turned up only prompt compression). A related data point: the conjectures.io "DEFLATE" competition (September 28 to mid-October 2026) had participants build Rust LZ77 parsers with Lean proofs that tokens decode correctly; 648 proved parsers were accepted, packaged as verified-deflate (https://github.com/conjectures-io/conjectures-deflate ; https://docs.rs/verified-deflate/latest/verified_deflate/). I did not verify its rankings or how much the parsers improved ratio.
- Obstacles: overfitting to the training corpus (use a held-out corpus); evaluation noise and budget allocation effects are a documented problem ("Evolution or Illusion?", https://arxiv.org/abs/2609.19799 ; "LLM Evolutionary Search Strategies Should be Compared by Tokens," https://arxiv.org/abs/2610.23977); cost of LLM calls; evolved code must still meet krapfli's verification and reuse rules.
- Verdict: **EXPERIMENT** (shortlist item 4). This is the one item from the "AI breakthrough" wave with a plausible direct payoff.

**Candidate L: open-source MIP solver advances.**
- Citations: HiGHS deterministic parallel branch-and-bound, "Para-B&B" (https://arxiv.org/abs/2604.09556, February 2026; 2.17 times geometric-mean speedup on 8 threads over 80 MIPLIB instances); HiGHS 1.15 with new IPM (HiPO) and parallel branch-and-cut (newsletter https://highs.dev/assets/HiGHS_Newsletter_26_0.pdf ; GAMS review https://gams.com/blog/2026/01/the-year-2025-for-gams-solvers/); NVIDIA cuOpt open-sourced (https://blogs.nvidia.com/blog/cuopt-open-source), strongest on LP and MIP primal heuristics.
- Why it applies: small exact subproblems (optimal code lengths with header cost for a small alphabet; optimal clustering for a small context map) can be written as MIPs. Exact answers on small cases give the optimality gap of krapfli's heuristics.
- Obstacles: entropy objectives are nonlinear (need piecewise-linear modeling or enumerated columns); real instances (704-symbol alphabets, 256 clusters) are too large for exact solution. Constant-factor solver speedups do not change which instance sizes are tractable by much.
- Verdict: **EXPERIMENT**, as a measuring instrument rather than a production component (folded into shortlist items 2 and 3). I found no SAT Competition 2026 results relevant to this and did not evaluate MaxSAT solvers specifically.

**Candidate M: OpenZL (Meta, October 2025).**
- Citation: https://arxiv.org/abs/2510.03203 ; https://engineering.fb.com/2025/10/06/developer-tools/openzl-open-source-format-aware-compression-framework
- What it shows: format-aware compression as a DAG of codecs with a trained configuration and a universal decoder.
- Verdict: **REJECT.** Requires its own decoder; not RFC 7932 output.

### 2.7 Lean 4 and Mathlib formalization

**Candidate N: Mathlib InformationTheory/Coding (2026).**
- Citation: Mathlib PR #34108 "feat(InformationTheory/Coding): Kraft-McMillan inequality for uniquely decodable codes," merged by Bors February 17, 2026 (https://github.com/leanprover-community/mathlib4/pull/34108); proposal thread (https://leanprover-community.github.io/archive/stream/287929-mathlib4/topic/Kraft's.20Inequality.20and.20Converse.html). Mathlib master now contains `Mathlib/InformationTheory/Coding/{PrefixFree, UniquelyDecodable, Kraft, KraftMcMillan}.lean`, including `IsPrefixFree`, `IsPrefixFree.isUniquelyDecodable`, and `IsPrefixFree.finsetSum_one_div_card_pow_length_le_one` (verified by listing the repository on December 11, 2026).
- What it shows: Kraft's inequality for prefix-free sets of words over a finite alphabet, Kraft-McMillan for uniquely decodable codes, and the prefix-free implies uniquely decodable lemma.
- What is missing in Mathlib: the converse (constructing a prefix code from lengths satisfying Kraft) and canonical Huffman codes. The converse exists in Gershuni's standalone project (https://github.com/elazarg/kraft) and in cslib (below).
- Verdict: **ADOPT** if krapfli's proof stack is Lean 4. If the project's verification tool (the requirements mention Anneal) is not Lean, use these as reference proofs only.

**Candidate O: cslib Huffman formalization.**
- Citation: cslib-community/cslib-frontier PR #1917, "feat(Algorithms/Huffman): optimal prefix-free coding, Kraft converse, and O(n) two-queue construction," merged October 31, 2026 (https://github.com/cslib-community/cslib-frontier/pull/1917 ; repository Apache-2.0). The PR states the code was written by an AI agent and reviewed by another AI agent.
- What it shows: Huffman builds minimize weighted path length; extends to prefix-free and uniquely decodable codes; Kraft converse (`exists_isPrefixFree_iff_kraft_le_one`); van Leeuwen two-queue O(n) construction with comparison bounds. Binary codes only; reuses Mathlib's definitions.
- Limits: no length-limited codes, so it does not prove package-merge optimality for the 15-bit limit; krapfli's codes are deliberately non-Huffman when header cost matters, so "Huffman optimality" is not a property krapfli needs to prove. What krapfli needs is correctness (Kraft equality for a complete canonical code, prefix-freeness, decodability), which this covers.
- Verdict: **ADOPT** the Kraft converse and prefix-code lemmas (Apache-2.0 permits reuse with attribution).

**Candidate P: lean-zip, verified DEFLATE/zlib/gzip in Lean 4.**
- Citation: https://github.com/kim-em/lean-zip (Apache-2.0; blog post dated July 24, 2026; last push October 3, 2026).
- What it shows: a pure-Lean DEFLATE encoder and decoder with kernel-checked round-trip `inflate (deflateRaw data level) = .ok data` for all inputs and levels, about 32k lines of proof and over 1,100 theorems, including Huffman prefix-freeness and Kraft properties and correctness of greedy and lazy LZ77 matchers. Mostly written by supervised AI agents.
- Why it applies: Brotli's decoder shares DEFLATE's core concepts (canonical prefix codes from code lengths, LZ77 copy semantics with overlapping copies, bit readers). The proof architecture (spec decoder, then "encoder output decodes to input") is the template krapfli needs for an LZ77 round-trip and canonical-code proofs.
- Obstacles: Brotli adds context modeling, block switching, the distance cache, the static dictionary and transforms, and its code-length serialization differs. Reuse would be of lemmas and structure, not a drop-in.
- Verdict: **ADOPT** as the primary reference and lemma source for krapfli's proofs (if Lean is used).

**Candidate Q: verified-deflate (conjectures.io).** Rust crate whose LZ77 parsers come with Lean proofs about a model; its own PR says there is no refinement proof linking the Lean model to the Rust code (https://github.com/dmytro-yemelianov/deflated/pull/1). **EXPERIMENT** only as a reference for how to state a "token stream decodes to input" property for a Rust parser; it does not solve the Rust-to-proof gap.

## 3. Summary table

| # | Result | Subproblem | Verdict |
|---|---|---|---|
| A | Directed SSSP below sorting barrier (2025, 2026) | Parsing | REJECT: DAG is already linear |
| B | WZIP multi-state parser with offset cache (2026) | Parsing | EXPERIMENT |
| C | LZ with match-length-dependent windows, universality (2026) | Parsing/bounds | REJECT: format change, excludes caches |
| D | LZ77 via string synchronizing sets (ALENEX 2027) | Match finding | REJECT: greedy LPF, space not our constraint |
| E | Approximate LZ77 precompression (SEA 2026) | Match finding | REJECT |
| F | Suffixient arrays, compressed ISA, online LPF, dynamic LZ77 | Match finding | REJECT |
| G | DCC 2026 LZ77 pruning paper | Match finding | REJECT pending reading |
| H | Massively parallel Huffman (2026) | Entropy coding | REJECT |
| I | Package-merge (unchanged); header-aware code search | Entropy coding | EXPERIMENT (classical) |
| J | 2026 discrete-distribution and DIB clustering | Clustering | REJECT |
| K | AlphaEvolve GA, OpenEvolve, ShinkaEvolve | Search | EXPERIMENT |
| L | HiGHS 1.15 / Para-B&B, cuOpt | Exact subproblems | EXPERIMENT (as gap oracle) |
| M | OpenZL | Format | REJECT |
| N | Mathlib Kraft, Kraft-McMillan, PrefixFree (2026) | Proofs | ADOPT |
| O | cslib Huffman optimality and Kraft converse (October 2026) | Proofs | ADOPT |
| P | lean-zip verified DEFLATE (2026) | Proofs | ADOPT |
| Q | verified-deflate | Proofs | EXPERIMENT (reference) |
| - | Famous AI-assisted results (Erdős, unit distance, claimed RH/Navier-Stokes/Jacobian), STOC 2026 best papers, omega bound | none | REJECT: unrelated, and several unverified |

## 4. Prioritized shortlist of experiments

1. **Multi-state optimal parser.** Extend the Zopfli-style DP to keep K states per position keyed by the distance cache (and pending-literal class), with dominance pruning, and iterate the parse/recount loop to convergence instead of two passes. Measure gain versus K (1, 2, 4, 8, 16). Evidence: WZIP reports about 0.25% from three states in a related format. Acceptance: consistent gain on a held-out corpus.
2. **Header-aware code-length optimizer.** Seed with package-merge (limit 15), then local search over length vectors scored by exact Brotli bits (payload plus code-length-code header with RLE codes 16/17), including the simple-code and 2-to-4-symbol special forms. Use a HiGHS MIP on small alphabets to certify optimal solutions and report the heuristic's gap.
3. **Local search for clustering and context maps with exact gap measurement.** After Brotli-style agglomerative clustering, run move/swap/split local search on histogram-to-cluster and context-to-cluster assignments under exact total-bit cost, alternating with the exact block-split DP. On small instances (one block type, 64 contexts, at most 8 clusters) solve or bound exactly to quantify headroom.
4. **LLM-driven program search on isolated heuristics.** Run OpenEvolve or ShinkaEvolve (or AlphaEvolve on Google Cloud if budget allows) on one heuristic at a time (block-split merge rule, cluster-merge priority, parser pruning), with fitness = bytes on a training corpus, hard gate = reference decoder round-trip, and final acceptance only on a disjoint held-out corpus. Fix seeds and token budgets per the 2026 evaluation critiques.
5. **Headroom accounting before deep investment.** For a fixed parse, compute where the bits go (headers, context maps, block-switch commands, payload) and relaxed lower bounds (zero header cost, ideal per-context entropy). This bounds what experiments 2 and 3 can possibly gain and stops work on components with little headroom.
6. **Proof foundation reuse.** If krapfli's proofs are in Lean 4, import Mathlib's `InformationTheory/Coding` (Kraft, Kraft-McMillan, PrefixFree), port the Kraft converse from cslib (Apache-2.0), and follow lean-zip's (Apache-2.0) spec-decoder plus round-trip architecture for canonical prefix codes and LZ77 copies, adding Brotli's distance cache and context modeling on top.

None of these depends on a new theorem. The recent progress that helps krapfli is in search tooling (program search, MIP solvers) and in formal-proof libraries, not in algorithms or information theory.
