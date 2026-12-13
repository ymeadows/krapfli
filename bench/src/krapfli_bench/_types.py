# SPDX-License-Identifier: MIT
"""Shared typing helpers."""

from __future__ import annotations

import argparse
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    # argparse does not export a public name for the sub-parsers action type.
    SubParsers = argparse._SubParsersAction[argparse.ArgumentParser]  # pyright: ignore[reportPrivateUsage]
else:
    SubParsers = Any

JsonDict = dict[str, Any]


def search_info(record: JsonDict) -> JsonDict:
    """The ``extra.search`` block of a result record (empty if absent)."""
    extra = record.get("extra")
    if isinstance(extra, dict):
        s = extra.get("search")  # pyright: ignore[reportUnknownVariableType, reportUnknownMemberType]
        if isinstance(s, dict):
            return s  # pyright: ignore[reportUnknownVariableType]
    return {}
