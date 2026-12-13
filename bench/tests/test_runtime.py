# SPDX-License-Identifier: MIT
from __future__ import annotations

import sys
from pathlib import Path

import pytest

from krapfli_bench import cache, encoders
from krapfli_bench.measure import run_measured


def test_run_measured_reports_exit_code_and_cpu() -> None:
    code = "import sys; x = sum(i * i for i in range(8_000_000)); sys.exit(3)"
    st = run_measured([sys.executable, "-c", code])
    assert st.returncode == 3
    assert not st.ok
    assert st.cpu_s > 0.05
    assert st.wall_s >= st.cpu_s * 0.5
    assert st.max_rss_bytes > 1 << 20


def test_run_measured_peak_rss_tracks_allocation() -> None:
    code = "b = bytearray(200 * 1024 * 1024); b[::4096] = b'x' * len(b[::4096])"
    st = run_measured([sys.executable, "-c", code])
    assert st.ok
    assert st.max_rss_bytes > 150 * 1024 * 1024


def test_run_measured_timeout() -> None:
    st = run_measured([sys.executable, "-c", "import time; time.sleep(30)"], timeout_s=0.3)
    assert not st.ok
    assert "timeout" in st.stderr
    assert st.wall_s < 10


def test_run_measured_capture_stdout() -> None:
    st = run_measured([sys.executable, "-c", "print('hi')"], capture_stdout=True)
    assert st.stdout.strip() == "hi"


def test_cache_roundtrip(tmp_path: Path) -> None:
    k = cache.cache_key("a" * 64, "enc", "v1")
    assert k != cache.cache_key("a" * 64, "enc", "v2")
    assert k != cache.cache_key("b" * 64, "enc", "v1")
    assert cache.load(k, tmp_path) is None
    cache.store(k, {"x": 1}, tmp_path)
    assert cache.load(k, tmp_path) == {"x": 1}


def test_cmd_encoder_template_and_version(tmp_path: Path) -> None:
    enc = encoders.CmdEncoder("t", "{brotli} -q 5 -o {out} {in}")
    argv = enc.argv(Path("/a/in"), Path("/b/out"), 10)
    assert argv[1:] == ["-q", "5", "-o", "/b/out", "/a/in"]
    assert enc.version() == encoders.CmdEncoder("t", "{brotli} -q 5 -o {out} {in}").version()
    assert enc.version() != encoders.CmdEncoder("t", "{brotli} -q 6 -o {out} {in}").version()
    assert (
        encoders.CmdEncoder("t", "x", extra_version="1").version()
        != encoders.CmdEncoder("t", "x", extra_version="2").version()
    )


def test_resolve_encoders(tmp_path: Path) -> None:
    got = encoders.resolve_encoders(
        ["ref-q11", "cmd:mine=/bin/cp {in} {out}", "cmd:/bin/cp {in} {out}"]
    )
    assert [g.name for g in got][:2] == ["ref-q11", "mine"]
    assert got[2].name.startswith("cmd-")
    ef = tmp_path / "e.toml"
    ef.write_text('[encoders.zz]\ncmd = "/bin/cp {in} {out}"\ndescription = "d"\n')
    got = encoders.resolve_encoders(["zz"], ef)
    assert got[0].name == "zz"
    with pytest.raises(SystemExit):
        encoders.resolve_encoders(["definitely-not-an-encoder"], ef)


def test_ref_q11_variants_differ_only_in_window_flag() -> None:
    built = encoders.builtin_encoders()
    assert "-w 22" in encoders.REF_Q11_TEMPLATE
    assert "-w" not in encoders.REF_Q11_CLI_TEMPLATE
    assert "-q 11" in encoders.REF_Q11_CLI_TEMPLATE
    assert "library default window" in built["ref-q11"].description
    assert "stock CLI" in built["ref-q11-cli"].description
