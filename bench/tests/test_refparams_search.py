# SPDX-License-Identifier: MIT
from __future__ import annotations

from collections.abc import Sequence
from dataclasses import replace

import pytest

from krapfli_bench import refparams as rp
from krapfli_bench import search
from krapfli_bench.refparams import Config
from krapfli_bench.refrun import CandResult


def test_window_helpers() -> None:
    assert rp.window_bytes(10) == 1008
    assert rp.min_sufficient_lgwin(0) == 10
    assert rp.min_sufficient_lgwin(1008) == 10
    assert rp.min_sufficient_lgwin(1009) == 11
    assert rp.min_sufficient_lgwin(10**9) == 24
    assert rp.wbits_header_bits(16) == 1
    assert rp.wbits_header_bits(17) == 7
    assert rp.wbits_header_bits(10) == 7
    assert rp.wbits_header_bits(22) == 4
    assert rp.ceil_log2(1) == 0
    assert rp.ceil_log2(2) == 1
    assert rp.ceil_log2(5) == 3
    assert rp.ceil_log2(1 << 20) == 20


def test_valid_ndirect() -> None:
    assert rp.valid_ndirect(0) == list(range(16))
    assert rp.valid_ndirect(3) == [8 * k for k in range(16)]
    assert max(rp.valid_ndirect(3)) == 120


def test_config_args_and_json() -> None:
    c = Config(
        quality=9,
        lgwin=18,
        lgblock=20,
        mode=2,
        size_hint=7,
        disable_lcm=True,
        npostfix=1,
        ndirect=4,
    )
    a = c.args(100)
    assert a[:4] == ["-q", "9", "--lgwin", "18"]
    assert "--lgblock" in a and "--mode" in a and "font" in a
    assert a[a.index("--size-hint") + 1] == "7"
    assert "--disable-lcm" in a
    assert Config.from_json(c.to_json()) == c
    assert Config().args(10) == ["-q", "11", "--lgwin", "22"]


def test_canonical_rules() -> None:
    n = 100_000
    # text == generic
    assert search.canonical(Config(mode=1), n) == search.canonical(Config(mode=0), n)
    # font mode ignores explicit distance params
    assert search.canonical(Config(mode=2, npostfix=3, ndirect=24), n).npostfix == 0
    # below q4 distance params and lgblock are ignored
    c = search.canonical(Config(quality=2, npostfix=2, ndirect=8, lgblock=20, mode=2), n)
    assert (c.npostfix, c.ndirect, c.lgblock, c.mode) == (0, 0, 0, 0)
    # q10/q11 ignore size_hint
    assert search.canonical(Config(size_hint=5), n).size_hint == 0
    # q9 buckets the hint into small/large classes relative to 1 MiB
    small = search.canonical(Config(quality=9, size_hint=0), n)
    assert small.size_hint == 1
    big = search.canonical(Config(quality=9, size_hint=0), 5 << 20)
    assert big.size_hint == rp.SIZE_HINT_LARGE_CLASS
    assert search.canonical(Config(quality=9, size_hint=1 << 30), n).size_hint == big.size_hint
    # lcm is unavailable below q5
    assert not search.canonical(Config(quality=4, disable_lcm=True), n).disable_lcm
    assert search.canonical(Config(quality=5, disable_lcm=True), n).disable_lcm
    # idempotent
    for cfg in (Config(), Config(quality=7, mode=1, lgblock=0), Config(quality=1)):
        once = search.canonical(cfg, n)
        assert search.canonical(once, n) == once


def test_effective_lgblock() -> None:
    big = 50 << 20
    assert search.effective_lgblock(Config(quality=11, lgwin=22), big) == 18
    assert search.effective_lgblock(Config(quality=11, lgwin=17), big) == 17
    assert search.effective_lgblock(Config(quality=11, lgwin=16), big) == 16
    assert search.effective_lgblock(Config(quality=6, lgwin=22), big) == 16
    assert search.effective_lgblock(Config(quality=11, lgblock=24), big) == 24
    # blocks bigger than the input are equivalent
    assert search.effective_lgblock(Config(quality=11, lgblock=24), 100_000) == 17
    assert search.effective_lgblock(Config(quality=11, lgblock=24), 10) == 16


def test_candidate_lists() -> None:
    n = 100_000  # w_min = 17
    w = search.lgwin_candidates(n, "quick")
    assert 22 in w and 18 in w
    assert 16 in w  # a cheaper-header, slightly smaller window is tried
    assert all(10 <= x <= 24 for x in w)
    full = search.lgwin_candidates(n, "full")
    assert set(w) <= set(full) | {22}
    assert set(range(10, 17)) <= set(full)
    tiny = search.lgwin_candidates(100, "quick")
    assert 16 in tiny  # 1-bit header
    huge = search.lgwin_candidates(60 << 20, "quick")
    assert 24 in huge and max(huge) == 24
    lb = search.lgblock_candidates(100_000, "quick")
    assert lb[0] == 0 and lb[-1] == 17
    assert search.lgblock_candidates(10, "quick") == [0, 16]
    assert len(search.distance_pairs("full")) == 64
    assert len(search.distance_pairs("quick")) == 20
    assert (3, 24) in search.distance_pairs("full")


def fake_evaluator(
    n: int, cost: dict[str, int] | None = None
) -> tuple[search.Evaluate, list[Config]]:
    """Deterministic fake encoder: size depends on the config; records what was run."""
    ran: list[Config] = []

    def size_of(c: Config) -> int:
        s = 10_000
        s -= 40 * (c.quality == 11) + 10 * (c.quality == 10)
        s += 30 * abs(c.lgwin - 18)
        s += 5 * abs((c.lgblock or 18) - 16)
        s -= 25 * (c.mode == 2)
        s += 100 * c.disable_lcm
        s -= 3 * (c.npostfix == 2) + 2 * (c.ndirect >> 2 == 3)
        return s

    def evaluate(configs: Sequence[Config]) -> list[CandResult]:
        out: list[CandResult] = []
        for c in configs:
            ran.append(c)
            canon = search.canonical(c, n)
            size = size_of(canon)
            sha = f"h{size_of(canon)}-{canon.label()}"
            out.append(CandResult(c, True, size, sha, 0.01, 0.01, 1))
        return out

    del cost
    return evaluate, ran


@pytest.mark.parametrize("grid", ["quick", "full"])
def test_search_finds_optimum_and_never_reruns(grid: str) -> None:
    n = 100_000
    evaluate, ran = fake_evaluator(n)
    out = search.run_search(n, grid, evaluate)
    best = out.best.config
    assert best.quality == 11 and best.mode == 2 and not best.disable_lcm
    assert best.lgwin == 18
    assert best.lgblock == 16
    assert len(ran) == len(set(ran)), "no configuration may be evaluated twice"
    assert all(search.canonical(c, n) == c for c in ran), "only canonical configs are run"
    # The result is never worse than the stock configuration.
    stock = next(r for r in out.results if r.config == search.canonical(Config(), n))
    assert out.best.size <= stock.size
    assert out.evaluated == len(out.results)
    assert out.total_cpu_s == pytest.approx(0.01 * len(out.results))
    assert out.stages[0][0] == "quality-sweep"


def test_search_quick_is_cheaper_than_full() -> None:
    n = 100_000
    q_eval, q_ran = fake_evaluator(n)
    f_eval, f_ran = fake_evaluator(n)
    search.run_search(n, "quick", q_eval)
    search.run_search(n, "full", f_eval)
    assert len(q_ran) < len(f_ran)


def test_search_tolerates_failed_candidates() -> None:
    n = 1000

    def evaluate(configs: Sequence[Config]) -> list[CandResult]:
        res: list[CandResult] = []
        for c in configs:
            if c.quality == 11 and c.mode == 2:
                res.append(CandResult(c, False, 0, "", 0.0, 0.0, 0, "boom"))
            else:
                res.append(CandResult(c, True, 500 + c.lgwin, f"{c.label()}", 0.0, 0.0, 0))
        return res

    out = search.run_search(n, "quick", evaluate)
    assert out.best.ok


def test_search_all_failed() -> None:
    def evaluate(configs: Sequence[Config]) -> list[CandResult]:
        return [CandResult(c, False, 0, "", 0.0, 0.0, 0, "x") for c in configs]

    with pytest.raises(RuntimeError):
        search.run_search(10, "quick", evaluate)


def test_duplicate_outputs_counted() -> None:
    def evaluate(configs: Sequence[Config]) -> list[CandResult]:
        return [CandResult(c, True, 100, "same", 0.0, 0.0, 0) for c in configs]

    out = search.run_search(10, "quick", evaluate)
    assert out.unique_outputs == 1
    assert out.duplicate_outputs == out.evaluated - 1


def test_bad_grid() -> None:
    with pytest.raises(ValueError, match="grid"):
        search.run_search(10, "huge", lambda cs: [])


def test_distance_refinement_covers_all_steps() -> None:
    best = replace(Config(), npostfix=2, ndirect=8)
    cfgs = search.distance_refinement(best)
    assert {c.ndirect for c in cfgs if c.npostfix == 2} == {k << 2 for k in range(16)}
    assert {c.npostfix for c in cfgs if c.ndirect >> c.npostfix == 2} == {0, 1, 2, 3}


def test_label_roundtrip() -> None:
    for c in (
        Config(),
        Config(
            quality=0,
            lgwin=10,
            lgblock=16,
            mode=2,
            size_hint=1 << 20,
            disable_lcm=True,
            npostfix=3,
            ndirect=120,
        ),
        Config(quality=5, mode=1, npostfix=1, ndirect=14),
    ):
        assert Config.from_label(c.label()) == c
    with pytest.raises(ValueError, match="bad config label"):
        Config.from_label("nonsense")
