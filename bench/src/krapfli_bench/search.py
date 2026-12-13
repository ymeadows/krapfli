# SPDX-License-Identifier: MIT
"""Best-of-many parameter search over the legal parameters of the unmodified encoder.

The search is pure logic over an ``evaluate`` callback so it can be unit tested without
running any encoder. It works in stages:

1. Quality sweep (0..11) and one-at-a-time variation of every parameter around the stock
   configuration (quality 11, lgwin 22).
2. Combination of the per-parameter winners, plus runner-up variants.
3. Hill climbing from the best configuration until no single-parameter change helps
   (one round for the quick grid, several for the full grid).

Candidates that are known to be equivalent (see ``canonical``) are never run twice, and
candidates that produce identical output bytes are counted as duplicates.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass, field, replace
from itertools import product

from .refparams import (
    MAX_LGBLOCK,
    MAX_LGWIN,
    MAX_QUALITY_FOR_HINT_EFFECT,
    MIN_LGBLOCK,
    MIN_LGWIN,
    MIN_QUALITY_FOR_BLOCK_SPLIT,
    MIN_QUALITY_FOR_CONTEXT_MODELING,
    MIN_QUALITY_FOR_HINT_EFFECT,
    MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS,
    SIZE_HINT_LARGE_CLASS,
    Config,
    ceil_log2,
    min_sufficient_lgwin,
    valid_ndirect,
)
from .refrun import CandResult

GRIDS = ("quick", "full")

Evaluate = Callable[[Sequence[Config]], list[CandResult]]


def effective_lgblock(cfg: Config, n: int) -> int:
    """The input block bits the encoder will actually use (see ``ComputeLgBlock``)."""
    if cfg.quality < MIN_QUALITY_FOR_BLOCK_SPLIT:
        return 0  # fixed by quality; the parameter is ignored
    if cfg.lgblock == 0:
        eff = 16
        if cfg.quality >= 9 and cfg.lgwin > 16:
            eff = min(18, cfg.lgwin)
    else:
        eff = min(MAX_LGBLOCK, max(MIN_LGBLOCK, cfg.lgblock))
    # Blocks larger than the (rounded up) input hold the whole input and behave identically.
    return min(eff, MAX_LGBLOCK, max(MIN_LGBLOCK, ceil_log2(n)))


def canonical(cfg: Config, n: int) -> Config:
    """Map a configuration to a representative of its known-equivalence class.

    Only equivalences that follow from the encoder source and that
    ``krapfli-bench params-study`` confirmed empirically are applied (see bench/PARAMS.md):

    * ``mode=text`` produces the same bytes as ``mode=generic`` at every quality.
    * NPOSTFIX/NDIRECT are ignored below quality 4, and font mode forces 1/12.
    * Literal context modeling is not available below quality 5.
    * SIZE_HINT only selects between two tunings (below/above 1 MiB) for qualities 4..9.
    * Input block size is ignored below quality 4, and blocks larger than the input are
      equivalent; the default block size is min(18, lgwin) at q>=9.
    """
    q = cfg.quality
    mode = 0 if cfg.mode == 1 else cfg.mode
    npf, nd = cfg.npostfix, cfg.ndirect
    if q < MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS or mode == 2:
        npf, nd = 0, 0
    if q < MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS:
        mode = 0
    lcm = cfg.disable_lcm and q >= MIN_QUALITY_FOR_CONTEXT_MODELING
    hint = 0
    if MIN_QUALITY_FOR_HINT_EFFECT <= q <= MAX_QUALITY_FOR_HINT_EFFECT:
        eff = cfg.size_hint if cfg.size_hint else n
        hint = SIZE_HINT_LARGE_CLASS if eff >= SIZE_HINT_LARGE_CLASS else 1
    return replace(
        cfg,
        mode=mode,
        npostfix=npf,
        ndirect=nd,
        disable_lcm=lcm,
        size_hint=hint,
        lgblock=effective_lgblock(cfg, n),
    )


def lgwin_candidates(n: int, grid: str) -> list[int]:
    """Window sizes worth trying for an ``n`` byte input.

    ``w_min`` is the smallest window that covers the whole input. Every window >= ``w_min``
    yields the same payload and differs only in the stream header (1 bit for 16, 4 bits for
    18..24, 7 bits for 10..15 and 17), so only the cheapest header among them is tried, plus
    the stock 22. Windows below ``w_min`` limit the match distances; they usually lose but
    occasionally win a few bytes, so a band below ``w_min`` is searched (all of 10..w_min-1
    for the full grid).
    """
    w_min = min_sufficient_lgwin(n)
    cands = {22, 16 if w_min <= 16 else max(18, w_min)}
    lo = MIN_LGWIN if grid == "full" else max(MIN_LGWIN, w_min - 4)
    cands.update(range(lo, w_min))
    if grid == "quick":
        cands.update(w for w in (16, 17, 18) if w < w_min)
    return sorted(w for w in cands if MIN_LGWIN <= w <= MAX_LGWIN)


def lgblock_candidates(n: int, grid: str) -> list[int]:
    """Input block sizes (0 = encoder default). Blocks larger than the input are equivalent."""
    del grid
    top = min(MAX_LGBLOCK, max(MIN_LGBLOCK, ceil_log2(n)))
    return [0, *range(MIN_LGBLOCK, top + 1)]


def distance_pairs(grid: str) -> list[tuple[int, int]]:
    pairs: list[tuple[int, int]] = []
    for npf in range(4):
        nds = valid_ndirect(npf)
        if grid == "quick":
            nds = [d for d in nds if (d >> npf) in (0, 2, 4, 8, 12)]
        pairs.extend((npf, nd) for nd in nds)
    return pairs


@dataclass
class SearchOutcome:
    best: CandResult
    evaluated: int = 0  # distinct configurations actually run
    unique_outputs: int = 0
    duplicate_outputs: int = 0
    total_wall_s: float = 0.0
    total_cpu_s: float = 0.0
    results: list[CandResult] = field(default_factory=list[CandResult])
    stages: list[tuple[str, int]] = field(default_factory=list[tuple[str, int]])


class _State:
    def __init__(self, evaluate: Evaluate, n: int) -> None:
        self.evaluate = evaluate
        self.n = n
        self.by_config: dict[Config, CandResult] = {}
        self.hashes: dict[str, Config] = {}
        self.duplicates = 0
        self.stages: list[tuple[str, int]] = []

    def run(self, stage: str, configs: Sequence[Config]) -> None:
        todo: list[Config] = []
        seen: set[Config] = set()
        for c in configs:
            cc = canonical(c, self.n)
            if cc not in self.by_config and cc not in seen:
                seen.add(cc)
                todo.append(cc)
        self.stages.append((stage, len(todo)))
        if not todo:
            return
        for res in self.evaluate(todo):
            self.by_config[res.config] = res
            if res.ok:
                if res.sha256 in self.hashes:
                    self.duplicates += 1
                else:
                    self.hashes[res.sha256] = res.config

    def size(self, cfg: Config) -> int | None:
        r = self.by_config.get(canonical(cfg, self.n))
        return r.size if r is not None and r.ok else None

    def best(self) -> CandResult:
        ok = [r for r in self.by_config.values() if r.ok]
        if not ok:
            raise RuntimeError("no candidate configuration succeeded")
        return min(ok, key=lambda r: (r.size, r.config))


DIMENSIONS = ("quality", "lgwin", "lgblock", "mode", "size_hint", "lcm", "distance")


def _variants(
    base: Config, n: int, grid: str, dims: Sequence[str] = DIMENSIONS
) -> dict[str, list[Config]]:
    all_variants: dict[str, list[Config]] = {
        "quality": [replace(base, quality=q) for q in (11, 10, 9)],
        "lgwin": [replace(base, lgwin=w) for w in lgwin_candidates(n, grid)],
        "lgblock": [replace(base, lgblock=b) for b in lgblock_candidates(n, grid)],
        "mode": [replace(base, mode=m) for m in (0, 2)],
        "size_hint": [replace(base, size_hint=h) for h in (0, 1, SIZE_HINT_LARGE_CLASS)],
        "lcm": [replace(base, disable_lcm=d) for d in (False, True)],
        "distance": [replace(base, npostfix=p, ndirect=d) for p, d in distance_pairs(grid)],
    }
    return {d: all_variants[d] for d in dims}


def _apply(dim: str, cfg: Config, value: Config) -> Config:
    """Copy the ``dim`` field(s) of ``value`` onto ``cfg``."""
    if dim == "quality":
        return replace(cfg, quality=value.quality)
    if dim == "lgwin":
        return replace(cfg, lgwin=value.lgwin)
    if dim == "lgblock":
        return replace(cfg, lgblock=value.lgblock)
    if dim == "mode":
        return replace(cfg, mode=value.mode)
    if dim == "size_hint":
        return replace(cfg, size_hint=value.size_hint)
    if dim == "lcm":
        return replace(cfg, disable_lcm=value.disable_lcm)
    return replace(cfg, npostfix=value.npostfix, ndirect=value.ndirect)


def distance_refinement(best: Config) -> list[Config]:
    """All NDIRECT steps for the best NPOSTFIX, and all NPOSTFIX for the best NDIRECT step."""
    k = best.ndirect >> best.npostfix
    cfgs = [replace(best, ndirect=kk << best.npostfix) for kk in range(16)]
    cfgs += [replace(best, npostfix=p, ndirect=k << p) for p in range(4)]
    return cfgs


def run_search(n: int, grid: str, evaluate: Evaluate, base: Config | None = None) -> SearchOutcome:
    if grid not in GRIDS:
        raise ValueError(f"grid must be one of {GRIDS}")
    base = base or Config()
    st = _State(evaluate, n)

    # Stage 1: quality sweep plus one-at-a-time variation around the base.
    st.run("quality-sweep", [replace(base, quality=q) for q in range(0, 12)])
    variants = _variants(base, n, grid)
    st.run("one-at-a-time", [c for vs in variants.values() for c in vs])

    # Stage 2: combine the per-dimension winners.
    base_size = st.size(base)
    improving: dict[str, list[Config]] = {}
    for dim, vs in variants.items():
        scored = sorted(
            ((s, c) for c in vs if (s := st.size(c)) is not None), key=lambda t: (t[0], t[1])
        )
        winners = [c for s, c in scored if base_size is not None and s < base_size]
        if winners:
            improving[dim] = winners[:2]
    combo = base
    for dim, ws in improving.items():
        combo = _apply(dim, combo, ws[0])
    combos: list[Config] = [combo]
    if grid == "quick":
        for dim, ws in improving.items():
            if len(ws) > 1:
                combos.append(_apply(dim, combo, ws[1]))
    else:
        dims = list(improving)
        for picks in product(*[improving[d] for d in dims]):
            cfg = base
            for d, pick in zip(dims, picks, strict=True):
                cfg = _apply(d, cfg, pick)
            combos.append(cfg)
    # The combined configuration at every quality: low qualities occasionally win on tiny
    # inputs and q9/q10 occasionally beat q11 with tuned parameters.
    combos += [replace(combo, quality=q) for q in range(0, 12)]
    st.run("combine", combos)

    # Stage 3: hill climb around the best configuration.
    rounds = 1 if grid == "quick" else 4
    for r in range(rounds):
        before = st.best()
        if grid == "quick":
            around = _variants(before.config, n, grid, ("lgblock", "lgwin", "mode", "lcm"))
            st.run(f"climb-{r + 1}", [c for vs in around.values() for c in vs])
            st.run(f"distance-refine-{r + 1}", distance_refinement(st.best().config))
        else:
            around = _variants(before.config, n, grid)
            st.run(f"climb-{r + 1}", [c for vs in around.values() for c in vs])
        if st.best().size >= before.size:
            break

    best = st.best()
    results = list(st.by_config.values())
    return SearchOutcome(
        best=best,
        evaluated=len(results),
        unique_outputs=len(st.hashes),
        duplicate_outputs=st.duplicates,
        total_wall_s=sum(r.wall_s for r in results),
        total_cpu_s=sum(r.cpu_s for r in results),
        results=results,
        stages=st.stages,
    )
