# SPDX-License-Identifier: MIT
"""Command-line entry point for ``krapfli-bench``."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence

from . import cli_corpus, cli_run, cli_study


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="krapfli-bench", description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)
    cli_corpus.add_parser(sub)
    cli_study.add_parser(sub)
    cli_run.add_parsers(sub)
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.cmd == "corpus":
        return cli_corpus.run(args)
    if args.cmd == "run":
        return cli_run.run(args)
    if args.cmd == "report":
        return cli_run.report(args)
    if args.cmd == "params-study":
        return cli_study.run(args)
    return 2


if __name__ == "__main__":
    sys.exit(main())
