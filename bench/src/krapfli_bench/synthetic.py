# SPDX-License-Identifier: MIT
"""Deterministic synthetic corpus files.

All randomness comes from a SHA-256 counter-mode stream, so output does not depend on
the Python version or platform.
"""

from __future__ import annotations

import base64
import hashlib
import json
import struct
import zlib
from collections.abc import Callable

_WORDS = [
    "the",
    "of",
    "and",
    "to",
    "in",
    "is",
    "that",
    "for",
    "it",
    "as",
    "was",
    "with",
    "be",
    "by",
    "on",
    "not",
    "he",
    "this",
    "are",
    "or",
    "his",
    "from",
    "at",
    "which",
    "but",
    "have",
    "an",
    "had",
    "they",
    "you",
    "were",
    "their",
    "one",
    "all",
    "we",
    "can",
    "her",
    "has",
    "there",
    "been",
    "if",
    "more",
    "when",
    "will",
    "would",
    "who",
    "so",
    "no",
    "she",
    "other",
    "its",
    "may",
    "these",
    "two",
    "like",
    "him",
    "time",
    "into",
    "then",
    "do",
    "first",
    "any",
    "my",
    "now",
    "such",
    "out",
    "than",
    "only",
    "new",
    "some",
    "could",
    "these",
    "our",
    "me",
    "over",
    "also",
    "most",
    "system",
    "data",
    "file",
    "stream",
    "block",
    "window",
    "literal",
    "command",
    "distance",
    "symbol",
    "table",
    "entropy",
    "prefix",
    "code",
    "length",
    "match",
    "offset",
    "buffer",
    "encoder",
    "decoder",
    "context",
    "model",
    "cost",
    "search",
    "quality",
]


class Stream:
    """Deterministic byte/number stream."""

    def __init__(self, seed: str) -> None:
        self._seed = seed.encode()
        self._counter = 0
        self._buf = b""

    def bytes(self, n: int) -> bytes:
        while len(self._buf) < n:
            block = hashlib.sha256(self._seed + struct.pack(">Q", self._counter)).digest()
            self._counter += 1
            self._buf += block
        out, self._buf = self._buf[:n], self._buf[n:]
        return out

    def below(self, bound: int) -> int:
        """Uniform-ish integer in [0, bound) (modulo bias is irrelevant here)."""
        return int.from_bytes(self.bytes(4), "big") % bound


def _text(seed: str, n: int) -> bytes:
    s = Stream(seed)
    out = bytearray()
    sentence_len = 0
    while len(out) < n:
        # Zipf-like: squaring a uniform index biases toward the front of the list.
        r = s.below(len(_WORDS) * len(_WORDS))
        idx = int(r**0.5) % len(_WORDS)
        word = _WORDS[len(_WORDS) - 1 - idx] if s.below(7) == 0 else _WORDS[idx]
        if sentence_len == 0:
            word = word.capitalize()
        out += word.encode()
        sentence_len += 1
        if sentence_len > 6 + s.below(10):
            out += b".\n" if s.below(5) == 0 else b". "
            sentence_len = 0
        else:
            out += b" "
    return bytes(out[:n])


def _json_records(seed: str, n: int) -> bytes:
    s = Stream(seed)
    recs: list[str] = []
    size = 2
    i = 0
    while size < n:
        rec = {
            "id": i,
            "name": " ".join(_WORDS[s.below(len(_WORDS))] for _ in range(2)),
            "score": s.below(10000) / 100,
            "active": s.below(2) == 1,
            "tags": [_WORDS[s.below(len(_WORDS))] for _ in range(s.below(4))],
            "ts": 1700000000 + s.below(86400 * 365),
        }
        text = json.dumps(rec, separators=(",", ":"))
        recs.append(text)
        size += len(text) + 1
        i += 1
    return ("[" + ",\n".join(recs) + "]").encode()[:n]


def _sparse(seed: str, n: int) -> bytes:
    s = Stream(seed)
    buf = bytearray(n)
    for _ in range(n // 64):
        pos = s.below(n)
        buf[pos] = s.bytes(1)[0]
    return bytes(buf)


def _skewed(seed: str, n: int) -> bytes:
    s = Stream(seed)
    raw = s.bytes(n)
    # Roughly geometric distribution over byte values: low-entropy but not repetitive.
    return bytes((b * b) >> 10 for b in raw)


def _b64(seed: str, n: int) -> bytes:
    raw = Stream(seed).bytes(n * 3 // 4 + 3)
    return base64.b64encode(raw)[:n]


def _counter_u32(n: int) -> bytes:
    return b"".join(struct.pack("<I", i) for i in range(n // 4))


def _pattern_repeat(pattern: bytes, n: int) -> bytes:
    reps = n // len(pattern) + 1
    return (pattern * reps)[:n]


GENERATORS: dict[str, Callable[[], bytes]] = {
    "empty": lambda: b"",
    "one-byte": lambda: b"A",
    "tiny-text-31": lambda: b"hello, brotli world! 1234567890",
    "tiny-text-200": lambda: _text("tiny-text-200", 200),
    "small-text-2k": lambda: _text("small-text-2k", 2048),
    "small-json-1k": lambda: _json_records("small-json-1k", 1024),
    "text-256k": lambda: _text("text-256k", 256 * 1024),
    "json-512k": lambda: _json_records("json-512k", 512 * 1024),
    "repeat-a-1m": lambda: b"a" * (1 << 20),
    "repeat-pattern61-1m": lambda: _pattern_repeat(
        b"The quick brown fox jumps over the lazy dog. 0123456789 ABCDE\n", 1 << 20
    ),
    "zeros-4m": lambda: bytes(4 << 20),
    "counter-u32-1m": lambda: _counter_u32(1 << 20),
    "sparse-1m": lambda: _sparse("sparse-1m", 1 << 20),
    "skewed-bytes-256k": lambda: _skewed("skewed-bytes-256k", 256 * 1024),
    "base64-random-256k": lambda: _b64("base64-random-256k", 256 * 1024),
    "random-1k": lambda: Stream("random-1k").bytes(1024),
    "random-64k": lambda: Stream("random-64k").bytes(64 * 1024),
    "random-1m": lambda: Stream("random-1m").bytes(1 << 20),
    "zlib-text-512k": lambda: zlib.compress(_text("zlib-text-512k", 512 * 1024), 9),
    "zlib-json-256k": lambda: zlib.compress(_json_records("zlib-json-256k", 256 * 1024), 9),
}


def generate(name: str) -> bytes:
    try:
        return GENERATORS[name]()
    except KeyError:
        raise KeyError(f"unknown synthetic generator {name!r}") from None
