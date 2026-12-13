# SPDX-License-Identifier: MIT
from __future__ import annotations

import argparse
import hashlib
import io
import re
import tarfile
import tomllib
from pathlib import Path

import pytest

from krapfli_bench import corpus, manifest, webcorpus
from krapfli_bench.paths import corpus_dir, manifest_path


def _src(**kw: object) -> webcorpus.Source:
    base: dict[str, object] = {
        "key": "pkg",
        "corpus": "npm-pkg",
        "id_prefix": "npm/pkg/1.0.0",
        "version": "1.0.0",
        "url": "https://registry.npmjs.org/pkg/-/pkg-1.0.0.tgz",
        "npm": True,
    }
    base.update(kw)
    return webcorpus.Source(**base)  # type: ignore[arg-type]


def _write_tgz(
    path: Path, files: dict[str, bytes], extra: list[tarfile.TarInfo] | None = None
) -> None:
    with tarfile.open(path, "w:gz") as tf:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tf.addfile(info, io.BytesIO(data))
        for info in extra or []:
            tf.addfile(info)


def test_categorize() -> None:
    cat = webcorpus.categorize
    assert cat("dist/a.min.js") == "js"
    assert cat("a/b.d.ts") == "source"
    assert cat("a/b.ts") is None
    assert cat("a/b.js.map") == "sourcemap"
    assert cat("a/B.SVG") == "svg"
    assert cat("a/x.woff2") is None
    assert cat("a/x.png") is None
    assert cat("a/x.pom") == "xml"


def test_wanted_rules() -> None:
    src = _src()
    w = webcorpus.wanted
    assert w("dist/a.js", src) == "js"
    assert w("node_modules/x/a.js", src) is None
    assert w("test/a.js", src) is None
    assert w("lib/a.test.js", src) is None
    assert w("package.json", src) is None
    assert w("tsconfig.build.json", src) is None
    assert w("LICENSE.txt", src) is None
    assert w("docs/README.md", src) is None
    assert w("data/ok.json", src) == "json"
    assert w("dist/we ird.js", src) is None  # unsafe characters
    assert w("dist/../a.js", src) is None
    assert w("dist/é.js", src) is None
    assert w("dist/a.js", _src(kinds=["css"])) is None
    assert w("dist/a.css", _src(include=["dist/*"], exclude=["*.min.css"])) == "css"
    assert w("dist/a.min.css", _src(include=["dist/*"], exclude=["*.min.css"])) is None
    assert w("lib/a.css", _src(include=["dist/*"])) is None


def test_scan_reads_only_regular_files_and_records_license(tmp_path: Path) -> None:
    big = b"x" * 700
    link = tarfile.TarInfo("package/dist/link.js")
    link.type = tarfile.SYMTYPE
    link.linkname = "/etc/passwd"
    arch = tmp_path / "p.tgz"
    _write_tgz(
        arch,
        {
            "package/package.json": b'{"name": "pkg", "license": "MIT"}',
            "package/dist/a.js": big,
            "package/dist/tiny.js": b"x" * 100,
            "package/../../evil.js": big,
            "package/dist/b.css": b"a" * 600,
        },
        [link],
    )
    cands, lic = webcorpus.scan(_src(), arch)
    assert lic == "MIT"
    assert sorted(c.rel for c in cands) == ["dist/a.js", "dist/b.css"]
    assert all(
        c.sha256 == hashlib.sha256(b"x" * 700 if c.category == "js" else b"a" * 600).hexdigest()
        for c in cands
    )


def test_scan_license_variants(tmp_path: Path) -> None:
    arch = tmp_path / "p.tgz"
    _write_tgz(
        arch, {"package/package.json": b'{"licenses": [{"type": "MIT"}, {"type": "Apache-2.0"}]}'}
    )
    assert webcorpus.scan(_src(), arch)[1] == "MIT OR Apache-2.0"
    _write_tgz(arch, {"package/package.json": b'{"license": {"type": "ISC"}}'})
    assert webcorpus.scan(_src(), arch)[1] == "ISC"
    _write_tgz(arch, {"package/x.js": b"x" * 600})
    assert webcorpus.scan(_src(), arch)[1] == "unspecified in package.json"


def _cand(rel: str, cat: str, size: int, sha: str | None = None) -> webcorpus.Candidate:
    return webcorpus.Candidate(
        name=f"package/{rel}",
        rel=rel,
        category=cat,
        size=size,
        sha256=sha or hashlib.sha256(rel.encode()).hexdigest(),
        rank=webcorpus.rank_of(rel),
    )


def test_select_caps_dedupes_and_mixes() -> None:
    weights = {"js": 3, "css": 1}
    cands = [_cand(f"dist/{i}.js", "js", 1000) for i in range(20)]
    cands += [_cand(f"dist/{i}.css", "css", 1000) for i in range(20)]
    picks = webcorpus.select(cands, _src(max_files=8), weights, set(), set())
    assert len(picks) == 8
    assert sum(c.category == "js" for c in picks) == 6
    assert [c.rel for c in picks] == [
        c.rel for c in webcorpus.select(cands, _src(max_files=8), weights, set(), set())
    ]
    # byte cap
    assert len(webcorpus.select(cands, _src(max_bytes=2500), weights, set(), set())) == 2
    # global duplicates are skipped
    seen = {c.sha256 for c in cands if c.category == "js"}
    picks = webcorpus.select(cands, _src(max_files=5), weights, seen, set())
    assert {c.category for c in picks} == {"css"}
    # identical content inside one source is taken once
    same = [_cand(f"dist/{i}.js", "js", 1000, sha="a" * 64) for i in range(3)]
    assert len(webcorpus.select(same, _src(), weights, set(), set())) == 1


def test_trim_follows_weights_and_spreads_sources() -> None:
    weights = {"js": 3, "css": 1, "wasm": 1}
    a = _src(key="a", id_prefix="npm/a/1")
    b = _src(key="b", id_prefix="npm/b/1")
    chosen = [
        (a, [_cand(f"a{i}.js", "js", 10) for i in range(40)], "MIT"),
        (b, [_cand(f"b{i}.js", "js", 10) for i in range(8)] + [_cand("b.css", "css", 10)], "MIT"),
    ]
    out = webcorpus.trim(chosen, weights, 20)
    js = [len(p) for _, p, _ in out]
    n_js = sum(c.category == "js" for _, p, _ in out for c in p)
    n_css = sum(c.category == "css" for _, p, _ in out for c in p)
    # css has only one file; its unused share goes to js
    assert n_css == 1
    assert n_js == 19
    assert js[1] >= 8  # the big source is cut first


def test_trim_bytes_drops_largest() -> None:
    a = _src()
    chosen = [
        (a, [_cand("a.js", "js", 100), _cand("b.js", "js", 900), _cand("c.js", "js", 400)], "MIT")
    ]
    out = webcorpus.trim_bytes(chosen, 600)
    assert sorted(c.rel for c in out[0][1]) == ["a.js", "c.js"]


def test_fetch_one_reads_tgz_member_from_cached_archive(tmp_path: Path) -> None:
    data = b"console.log(1);\n" * 50
    url = "https://registry.npmjs.org/pkg/-/pkg-1.0.0.tgz"
    arch = corpus.archive_path(tmp_path, url)
    arch.parent.mkdir(parents=True)
    _write_tgz(arch, {"package/dist/a.js": data})
    e = manifest.FileEntry(
        id="npm/pkg/1.0.0/dist/a.js",
        category="js",
        split="web",
        corpus="npm-pkg",
        license="MIT",
        url=url,
        member="package/dist/a.js",
        version="1.0.0",
        sha256=hashlib.sha256(data).hexdigest(),
        size=len(data),
    )
    res = corpus.fetch_one(e, tmp_path)
    assert res.status == "ok"
    assert (tmp_path / e.id).read_bytes() == data
    assert corpus.fetch_one(e, tmp_path).status == "cached"
    assert corpus.verify([e], tmp_path) == []


def test_web_packages_toml_is_pinned() -> None:
    raw = tomllib.loads((corpus_dir() / "web-packages.toml").read_text(encoding="utf-8"))
    pkgs = raw["package"]
    assert len(pkgs) > 300
    names = [p["name"] for p in pkgs]
    assert len(names) == len(set(names))
    for p in pkgs:
        assert re.fullmatch(r"\d+\.\d+\.\d+([-+][0-9A-Za-z.+-]+)?", p["version"]), p
        assert p["integrity"].startswith("sha512-"), p
    for a in raw["archive"]:
        assert "latest" not in a["url"]
        assert a["version"] in a["url"]
        assert re.fullmatch(r"[0-9a-f]{64}", a["sha256"]), a["name"]
    for g in raw["pages"]:
        assert set(g["sha256"]) == set(g["files"]), g["name"]
    weights, sources, files, nbytes = webcorpus.load_config(corpus_dir() / "web-packages.toml")
    assert files > 0 and nbytes > 0
    assert sum(1 for s in sources if s.npm) == len(pkgs)
    assert all(s.url.startswith("https://registry.npmjs.org/") for s in sources if s.npm)
    assert set(weights) >= {"js", "css", "html", "wasm"}


def test_check_pins_requires_integrity_everywhere() -> None:
    _, sources, _, _ = webcorpus.load_config(corpus_dir() / "web-packages.toml")
    assert webcorpus.check_pins(sources) == []
    good = "0" * 64
    npm = _src(integrity="sha512-abc=")
    assert webcorpus.check_pins([npm]) == []
    assert webcorpus.check_pins([_src(integrity="")])
    arch = _src(npm=False, sha256=good)
    assert webcorpus.check_pins([arch]) == []
    for bad in ("", "abc", "A" * 64, good + "0"):
        assert webcorpus.check_pins([_src(npm=False, sha256=bad)]), bad
    url = "https://example.org/docs/"
    pages = _src(npm=False, url=url, pages=[url + "a.html", url + "b.html"])
    assert webcorpus.check_pins([pages])
    pages.page_sha256 = {"a.html": good}
    assert webcorpus.check_pins([pages])
    pages.page_sha256 = {"a.html": good, "b.html": good}
    assert webcorpus.check_pins([pages]) == []


def test_build_refuses_unpinned_unless_allowed(tmp_path: Path) -> None:
    cfg = tmp_path / "w.toml"
    cfg.write_text(
        '[[archive]]\nname = "x"\nversion = "1"\nlicense = "MIT"\n'
        'url = "https://example.invalid/x-1.tar.gz"\nsha256 = ""\n',
        encoding="utf-8",
    )

    ns = argparse.Namespace(
        config=str(cfg),
        dry_run=True,
        only=None,
        workers=1,
        top=0,
        strict=False,
        allow_unpinned=False,
    )
    assert webcorpus.build(ns) == 2


def test_fetch_page_verifies_sha256(tmp_path: Path) -> None:
    url = "https://example.org/docs/a.html"
    dest = corpus.archive_path(tmp_path, url)
    dest.parent.mkdir(parents=True)
    dest.write_bytes(b"<html></html>")
    good = hashlib.sha256(b"<html></html>").hexdigest()
    assert webcorpus.fetch_page(url, tmp_path, good) == b"<html></html>"
    with pytest.raises(RuntimeError, match="sha256 mismatch"):
        webcorpus.fetch_page(url, tmp_path, "0" * 64)
    assert not dest.exists()


def test_web_split_manifest_invariants() -> None:
    man = manifest.load(manifest_path())
    web = [e for e in man.entries if e.split == "web"]
    if not web:
        pytest.skip("no web entries pinned")
    assert len(web) > 1500
    assert all(e.pinned for e in web)
    assert len({e.sha256 for e in web}) == len(web)
    assert len({e.id.lower() for e in man.entries}) == len(man.entries)
    for e in web:
        assert 512 <= e.size <= 16 << 20, e.id
        assert e.license and e.version and e.url.startswith("https://"), e.id
        assert e.category not in ("font",) or e.id.endswith((".ttf", ".otf")), e.id
        assert not e.id.startswith(("/", "..")) and ".." not in e.id.split("/"), e.id
        if e.member:
            assert ".." not in e.member.split("/") and not e.member.startswith("/"), e.id
