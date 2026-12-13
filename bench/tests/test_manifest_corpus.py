# SPDX-License-Identifier: MIT
from __future__ import annotations

import bz2
import gzip
import io
import lzma
import tarfile
import zipfile
from pathlib import Path

import pytest

from krapfli_bench import corpus, manifest, synthetic
from krapfli_bench.paths import manifest_path


def test_manifest_roundtrip() -> None:
    e = manifest.FileEntry(
        id="a/b.txt",
        category="text",
        split="dev",
        corpus="x",
        license='MIT "quoted"',
        url="https://example.com/b.txt",
        note="line\twith tab",
        sha256="ab" * 32,
        size=10,
    )
    m = manifest.Manifest(entries=(e,), meta={"schema": "1"})
    again = manifest.loads(manifest.dumps(m))
    assert again.entries == (e,)
    assert again.meta == {"schema": "1"}


def test_manifest_rejects_bad_split_and_duplicates() -> None:
    bad = '[[file]]\nid="a"\ncategory="c"\nsplit="train"\ncorpus="x"\nlicense="l"\n'
    with pytest.raises(ValueError, match="split"):
        manifest.loads(bad)
    dup = '[[file]]\nid="a"\ncategory="c"\nsplit="dev"\ncorpus="x"\nlicense="l"\n' * 2
    with pytest.raises(ValueError, match="duplicate"):
        manifest.loads(dup)


def test_select_filters() -> None:
    def mk(
        i: str, split: str, size: int, large: bool = False, cat: str = "text"
    ) -> manifest.FileEntry:
        return manifest.FileEntry(i, cat, split, "c", "l", sha256="0" * 64, size=size, large=large)

    m = manifest.Manifest(
        (
            mk("a", "dev", 5),
            mk("b", "heldout", 7),
            mk("c", "dev", 99, large=True),
            mk("d", "dev", 3, cat="js"),
        )
    )
    assert [e.id for e in m.select(split="dev")] == ["a", "c", "d"]
    assert [e.id for e in m.select(split="dev", include_large=False)] == ["a", "d"]
    assert [e.id for e in m.select(split="all", max_size=6)] == ["a", "d"]
    assert [e.id for e in m.select(categories=["js"])] == ["d"]


def test_select_web_split_is_opt_in() -> None:
    def mk(i: str, split: str) -> manifest.FileEntry:
        return manifest.FileEntry(i, "js", split, "c", "l", sha256="0" * 64, size=1000)

    m = manifest.Manifest((mk("a", "dev"), mk("b", "heldout"), mk("w", "web")))
    assert [e.id for e in m.select(split="web")] == ["w"]
    assert [e.id for e in m.select(split="all")] == ["a", "b"]
    assert [e.id for e in m.select(split="every")] == ["a", "b", "w"]
    assert [e.id for e in m.select()] == ["a", "b", "w"]
    assert manifest.loads(manifest.dumps(m)).entries == m.entries


def test_synthetic_is_deterministic_and_sized() -> None:
    for name in synthetic.GENERATORS:
        assert synthetic.generate(name) == synthetic.generate(name)
    assert synthetic.generate("empty") == b""
    assert len(synthetic.generate("one-byte")) == 1
    assert len(synthetic.generate("random-1k")) == 1024
    assert len(synthetic.generate("repeat-a-1m")) == 1 << 20
    with pytest.raises(KeyError):
        synthetic.generate("nope")


def test_stream_is_platform_independent() -> None:
    # Pinned value guards against accidental changes to the generator (which would
    # invalidate the manifest checksums).
    assert synthetic.Stream("x").bytes(8).hex() == "3549372440f3505b"
    assert len(synthetic.Stream("x").bytes(100)) == 100


def test_manifest_synthetic_checksums_match_generators() -> None:
    man = manifest.load(manifest_path())
    synth = [e for e in man.entries if e.generator]
    assert synth, "manifest should contain synthetic entries"
    for e in synth:
        data = synthetic.generate(e.generator)
        assert corpus.sha256_bytes(data) == e.sha256, e.id
        assert len(data) == e.size, e.id


def test_real_manifest_invariants() -> None:
    man = manifest.load(manifest_path())
    assert all(e.pinned for e in man.entries)
    # The `web` split is a separate, much larger corpus; the dev/heldout ratio is about the
    # classic corpus only.
    classic = [e for e in man.entries if e.split in ("dev", "heldout")]
    dev = [e for e in classic if e.split == "dev"]
    held = [e for e in classic if e.split == "heldout"]
    assert 0.55 <= len(dev) / len(classic) <= 0.65
    assert {e.category for e in held} <= {e.category for e in dev} | {"synthetic"}

    def lib(e: manifest.FileEntry) -> str | None:
        if e.corpus != "web" or not e.version:
            return None
        return e.version.split()[0]

    dev_libs = {lib(e) for e in dev} - {None}
    held_libs = {lib(e) for e in held} - {None}
    # Documents (RFCs, Wikipedia revisions, Commons files) are distinct works, not libraries.
    shared = (dev_libs & held_libs) - {"RFC", "oldid", "commons"}
    assert not shared, f"libraries appear in both splits: {shared}"


def test_extract_member_zip_and_tar(tmp_path: Path) -> None:
    z = tmp_path / "a.zip"
    with zipfile.ZipFile(z, "w") as zf:
        zf.writestr("one", b"111")
    assert corpus.extract_member(z, "zip", "one") == b"111"
    t = tmp_path / "a.tar.gz"
    with tarfile.open(t, "w:gz") as tf:
        info = tarfile.TarInfo("./two")
        info.size = 3
        tf.addfile(info, io.BytesIO(b"222"))
    assert corpus.extract_member(t, "tar", "two") == b"222"
    with pytest.raises(KeyError):
        corpus.extract_member(t, "tar", "missing")


def _tar(path: Path, mode: str, members: list[tarfile.TarInfo], payloads: list[bytes]) -> None:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as tf:
        for info, data in zip(members, payloads, strict=True):
            tf.addfile(info, io.BytesIO(data) if info.isreg() else None)
    raw = buf.getvalue()
    if mode == "w:gz":
        path.write_bytes(gzip.compress(raw))
    elif mode == "w:bz2":
        path.write_bytes(bz2.compress(raw))
    else:
        path.write_bytes(lzma.compress(raw))


def _reg(name: str, size: int) -> tarfile.TarInfo:
    info = tarfile.TarInfo(name)
    info.size = size
    return info


def test_extract_member_tgz_ignores_links_and_enforces_caps(tmp_path: Path) -> None:
    link = tarfile.TarInfo("package/link.js")
    link.type = tarfile.SYMTYPE
    link.linkname = "/etc/passwd"
    hard = tarfile.TarInfo("package/hard.js")
    hard.type = tarfile.LNKTYPE
    hard.linkname = "package/dist/a.js"
    dev = tarfile.TarInfo("package/dev.js")
    dev.type = tarfile.CHRTYPE
    t = tmp_path / "pkg.tgz"
    _tar(
        t,
        "w:gz",
        [
            _reg("package/dist/a.js", 5),
            link,
            hard,
            dev,
            _reg("../../escape.js", 3),
            _reg("package/big.js", 50),
        ],
        [b"hello", b"", b"", b"", b"abc", b"x" * 50],
    )
    assert corpus.archive_kind("https://registry.npmjs.org/p/-/p-1.0.0.tgz") == "tar"
    assert corpus.extract_member(t, "tar", "package/dist/a.js") == b"hello"
    for name in ("package/link.js", "package/hard.js", "package/dev.js", "package/nope.js"):
        with pytest.raises(KeyError):
            corpus.extract_member(t, "tar", name)
    with pytest.raises(ValueError, match="cap"):
        corpus.extract_member(t, "tar", "package/big.js", max_size=10)
    # Nothing was written next to the archive or outside it.
    assert sorted(p.name for p in tmp_path.iterdir()) == ["pkg.tgz"]
    assert not (tmp_path.parent / "escape.js").exists()


def test_extract_member_bz2_and_xz(tmp_path: Path) -> None:
    for mode, ext in (("w:bz2", "tar.bz2"), ("w:xz", "tar.xz")):
        t = tmp_path / f"a.{ext}"
        _tar(t, mode, [_reg("d/x.html", 4)], [b"<hi>"])
        assert corpus.archive_kind(f"https://x/a.{ext}") == "tar"
        assert corpus.extract_member(t, "tar", "d/x.html") == b"<hi>"


def test_archive_kind() -> None:
    assert corpus.archive_kind("https://x/y.zip") == "zip"
    assert corpus.archive_kind("https://x/y.tar.gz") == "tar"
    assert corpus.archive_kind("https://x/y.tgz") == "tar"
    with pytest.raises(ValueError, match="unsupported"):
        corpus.archive_kind("https://x/y.rar")


def test_fetch_one_generated_and_verify(tmp_path: Path) -> None:
    data = synthetic.generate("tiny-text-31")
    e = manifest.FileEntry(
        "synthetic/tiny",
        "tiny",
        "dev",
        "synthetic",
        "CC0",
        generator="tiny-text-31",
        sha256=corpus.sha256_bytes(data),
        size=len(data),
    )
    res = corpus.fetch_one(e, tmp_path)
    assert res.status == "ok"
    assert corpus.fetch_one(e, tmp_path).status == "cached"
    assert corpus.verify([e], tmp_path) == []
    (tmp_path / e.id).write_bytes(b"corrupt")
    assert corpus.verify([e], tmp_path)[0][1].startswith("size")
    # fetch repairs a corrupted file
    assert corpus.fetch_one(e, tmp_path).status == "ok"
    wrong = manifest.FileEntry(
        "synthetic/tiny2",
        "tiny",
        "dev",
        "synthetic",
        "CC0",
        generator="tiny-text-31",
        sha256="0" * 64,
        size=len(data),
    )
    assert corpus.fetch_one(wrong, tmp_path).status == "mismatch"
