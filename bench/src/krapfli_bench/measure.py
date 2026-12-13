# SPDX-License-Identifier: MIT
"""Run a child process and measure wall time, CPU time and peak RSS via wait4."""

from __future__ import annotations

import contextlib
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

# ru_maxrss is reported in bytes on macOS and in kilobytes on Linux.
_RSS_UNIT = 1 if sys.platform == "darwin" else 1024


@dataclass(frozen=True)
class RunStats:
    returncode: int
    wall_s: float
    cpu_s: float  # user + sys of the child (and its reaped descendants)
    max_rss_bytes: int
    stdout: str
    stderr: str

    @property
    def ok(self) -> bool:
        return self.returncode == 0


def run_measured(
    argv: Sequence[str], timeout_s: float | None = None, capture_stdout: bool = False
) -> RunStats:
    """Run ``argv`` (no shell) and return resource usage as reported by wait4.

    A watchdog timer (not polling) enforces ``timeout_s`` so the measured wall time is exact.
    """
    with tempfile.TemporaryFile() as err, tempfile.TemporaryFile() as out:
        stdout_target = out if capture_stdout else subprocess.DEVNULL
        t0 = time.perf_counter()
        proc = subprocess.Popen(
            list(argv), stdin=subprocess.DEVNULL, stdout=stdout_target, stderr=err
        )
        timed_out = threading.Event()
        timer: threading.Timer | None = None
        if timeout_s is not None:

            def _kill() -> None:
                timed_out.set()
                with contextlib.suppress(ProcessLookupError):
                    os.kill(proc.pid, signal.SIGKILL)

            timer = threading.Timer(timeout_s, _kill)
            timer.start()
        _, status, ru = os.wait4(proc.pid, 0)
        wall = time.perf_counter() - t0
        if timer is not None:
            timer.cancel()
        proc.returncode = os.waitstatus_to_exitcode(status)
        err.seek(0)
        out.seek(0)
        stderr = err.read().decode("utf-8", "replace")[-2000:]
        if timed_out.is_set():
            stderr = f"timeout after {timeout_s}s; {stderr}"
        return RunStats(
            returncode=proc.returncode,
            wall_s=wall,
            cpu_s=ru.ru_utime + ru.ru_stime,
            max_rss_bytes=int(ru.ru_maxrss) * _RSS_UNIT,
            stdout=out.read().decode("utf-8", "replace") if capture_stdout else "",
            stderr=stderr,
        )


def tmp_path(directory: Path, suffix: str) -> Path:
    fd, name = tempfile.mkstemp(dir=directory, suffix=suffix)
    os.close(fd)
    return Path(name)
