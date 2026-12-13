# SPDX-License-Identifier: MIT
"""Legal parameter configurations for the unmodified reference encoder (via refenc)."""

from __future__ import annotations

import re
from dataclasses import dataclass

MODE_NAMES = ("generic", "text", "font")
_LABEL_RE = re.compile(r"q(\d+)-w(\d+)-b(\d+)-m([gtf])-h(\d+)-l([01])-p(\d+)d(\d+)")
MIN_LGWIN = 10
MAX_LGWIN = 24
MIN_LGBLOCK = 16
MAX_LGBLOCK = 24
MAX_QUALITY = 11


def window_bytes(lgwin: int) -> int:
    """Maximum backward distance for a window of ``lgwin`` bits."""
    return (1 << lgwin) - 16


def min_sufficient_lgwin(n: int) -> int:
    """Smallest lgwin whose window covers an ``n`` byte input (24 if none does)."""
    for w in range(MIN_LGWIN, MAX_LGWIN + 1):
        if window_bytes(w) >= n:
            return w
    return MAX_LGWIN


def ceil_log2(n: int) -> int:
    return max(0, (max(n, 1) - 1).bit_length())


def wbits_header_bits(lgwin: int) -> int:
    """Number of stream-header bits used to signal ``lgwin`` (RFC 7932 section 9.1)."""
    if lgwin == 16:
        return 1
    if lgwin == 17 or lgwin < 16:
        return 7
    return 4


def valid_ndirect(npostfix: int) -> list[int]:
    """All legal NDIRECT values for an NPOSTFIX: multiples of 1<<npostfix up to 15<<npostfix."""
    return [k << npostfix for k in range(16)]


@dataclass(frozen=True, order=True)
class Config:
    """One refenc configuration. ``0`` means "leave at the encoder default" for lgblock."""

    quality: int = 11
    lgwin: int = 22
    lgblock: int = 0
    mode: int = 0
    size_hint: int = 0  # 0 = not set (the encoder then derives it from the input size)
    disable_lcm: bool = False
    npostfix: int = 0
    ndirect: int = 0

    def args(self, n: int) -> list[str]:
        a = ["-q", str(self.quality), "--lgwin", str(self.lgwin)]
        if self.lgblock:
            a += ["--lgblock", str(self.lgblock)]
        if self.mode:
            a += ["--mode", MODE_NAMES[self.mode]]
        if self.size_hint:
            a += ["--size-hint", str(self.size_hint)]
        if self.disable_lcm:
            a += ["--disable-lcm"]
        if self.npostfix:
            a += ["--npostfix", str(self.npostfix)]
        if self.ndirect:
            a += ["--ndirect", str(self.ndirect)]
        return a

    def label(self) -> str:
        return (
            f"q{self.quality}-w{self.lgwin}-b{self.lgblock}-m{MODE_NAMES[self.mode][0]}"
            f"-h{self.size_hint}-l{int(not self.disable_lcm)}"
            f"-p{self.npostfix}d{self.ndirect}"
        )

    @staticmethod
    def from_label(label: str) -> Config:
        """Inverse of ``label()``."""
        m = _LABEL_RE.fullmatch(label)
        if m is None:
            raise ValueError(f"bad config label {label!r}")
        q, w, b, mode, h, lcm, p, d = m.groups()
        return Config(
            quality=int(q),
            lgwin=int(w),
            lgblock=int(b),
            mode="gtf".index(mode),
            size_hint=int(h),
            disable_lcm=lcm == "0",
            npostfix=int(p),
            ndirect=int(d),
        )

    def to_json(self) -> dict[str, int | bool]:
        return {
            "quality": self.quality,
            "lgwin": self.lgwin,
            "lgblock": self.lgblock,
            "mode": self.mode,
            "size_hint": self.size_hint,
            "disable_lcm": self.disable_lcm,
            "npostfix": self.npostfix,
            "ndirect": self.ndirect,
        }

    @staticmethod
    def from_json(d: dict[str, int | bool]) -> Config:
        return Config(
            quality=int(d["quality"]),
            lgwin=int(d["lgwin"]),
            lgblock=int(d["lgblock"]),
            mode=int(d["mode"]),
            size_hint=int(d["size_hint"]),
            disable_lcm=bool(d["disable_lcm"]),
            npostfix=int(d["npostfix"]),
            ndirect=int(d["ndirect"]),
        )


SIZE_HINT_LARGE_CLASS = 1 << 20  # hints at or above this select the "large input" tuning
MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS = 4
MIN_QUALITY_FOR_CONTEXT_MODELING = 5
MIN_QUALITY_FOR_BLOCK_SPLIT = 4
MIN_QUALITY_FOR_HINT_EFFECT = 4
MAX_QUALITY_FOR_HINT_EFFECT = 9

BASE = Config()  # equivalent to `brotli -q 11 -w 22` (the library default window; the stock CLI
# without --lgwin derives the window from the file size instead, see ref-q11-cli)
