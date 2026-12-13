#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Build the `web` corpus split. See `krapfli_bench/webcorpus.py` for the rules and usage.

cd bench
uv run python -I scripts/make_web_corpus.py resolve NAME [NAME@VERSION ...]
uv run python -I scripts/make_web_corpus.py build [--dry-run] [--top N]
"""

from krapfli_bench.webcorpus import main

if __name__ == "__main__":
    raise SystemExit(main())
