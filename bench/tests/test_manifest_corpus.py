from __future__ import annotations

import io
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
    dev = [e for e in man.entries if e.split == "dev"]
    held = [e for e in man.entries if e.split == "heldout"]
    assert 0.55 <= len(dev) / len(man.entries) <= 0.65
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


def test_archive_kind() -> None:
    assert corpus.archive_kind("https://x/y.zip") == "zip"
    assert corpus.archive_kind("https://x/y.tar.gz") == "tar"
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
