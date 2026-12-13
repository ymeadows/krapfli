# SPDX-License-Identifier: MIT
from __future__ import annotations

from typing import Any

import pytest

from krapfli_bench import report


def test_improvement_pct() -> None:
    assert report.improvement_pct(100, 90) == pytest.approx(10.0)
    assert report.improvement_pct(100, 110) == pytest.approx(-10.0)
    assert report.improvement_pct(0, 5) == 0.0


def test_compare_basic() -> None:
    c = report.compare([("a", 100, 90), ("b", 200, 200), ("c", 50, 60)])
    assert c is not None
    assert c.files == 3
    assert (c.improved, c.equal, c.worse) == (1, 1, 1)
    assert c.baseline_bytes == 350
    assert c.new_bytes == 350
    assert c.aggregate_pct == pytest.approx(0.0)
    assert c.mean_pct == pytest.approx((10.0 + 0.0 - 20.0) / 3)
    assert c.median_pct == pytest.approx(0.0)
    assert c.worst_file == "c"
    assert c.worst_pct == pytest.approx(-20.0)
    assert c.best_file == "a"
    assert c.improved_share == pytest.approx(100 / 3)


def test_compare_empty() -> None:
    assert report.compare([]) is None


def _rec(
    file: str, enc: str, orig: int, comp: int, cat: str = "text", ok: bool = True
) -> dict[str, Any]:
    return {
        "file": file,
        "encoder": enc,
        "category": cat,
        "split": "dev",
        "corpus": "x",
        "original_bytes": orig,
        "compressed_bytes": comp,
        "ok": ok,
        "roundtrip_ok": ok,
        "compress_wall_s": 1.0,
        "compress_cpu_s": 0.9,
        "compress_max_rss_bytes": 1 << 20,
        "decompress_best_wall_s": 0.01,
        "decompress_max_rss_bytes": 1 << 20,
        "extra": {},
    }


def test_render_contains_expected_sections() -> None:
    recs = [
        _rec("f1", "base", 1000, 400),
        _rec("f1", "best", 1000, 390),
        _rec("f2", "base", 500, 100, cat="js"),
        _rec("f2", "best", 500, 101, cat="js"),
        _rec("f3", "base", 500, 100, cat="js"),
        _rec("f3", "best", 500, 0, cat="js", ok=False),
    ]
    meta = {
        "names": ["t"],
        "encoders": {"base": {"version": "v1", "description": "d"}, "best": {"version": "v2"}},
        "machine": {},
        "decoder": {},
        "jobs": [2],
    }
    md = report.render(recs, meta, "base", "T")
    assert "# T" in md
    assert "## Aggregate results" in md
    assert "## Per-category results" in md
    assert "## Per-file results" in md
    assert "## Failures" in md
    # Only f1 and f2 are comparable for `best`: 500 -> 491 bytes.
    assert "+1.800%" in md or "+1.8" in md
    assert "-1.000%" in md  # worst case is f2


def test_render_unknown_baseline() -> None:
    with pytest.raises(SystemExit):
        report.render([_rec("f", "a", 1, 1)], {"encoders": {}}, "nope")


def test_select_sections_and_offset() -> None:
    text = (
        "# T\n\nintro\n\n## Aggregate results\n\nA\n\n## Per-file results\n\nB\n\n## Failures\n\nC"
    )
    only_agg = report.select_sections(text, {"aggregate"})
    assert "A" in only_agg and "B" not in only_agg and "intro" not in only_agg
    both = report.select_sections(text, {"header", "failures"}, heading_offset=1)
    assert both.startswith("## T")
    assert "### Failures" in both and "Per-file" not in both
    assert report.select_sections(text, None) == text
