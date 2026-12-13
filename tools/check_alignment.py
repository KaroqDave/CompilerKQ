#!/usr/bin/env python3
"""Checks that programs built by kqcc keep the stack aligned at every call.

The x86-64 ABI wants `rsp` to be a multiple of 16 at each `call`, which makes
it 8 more than a multiple of 16 when the called function starts. Code that
kqcc generates does not care, so a mistake here stays invisible to the test
suite until a program calls into a C library, where it crashes.

This tool compiles each given C file with kqcc, runs the program one
instruction at a time under gdb, and checks `rsp` whenever a function starts.

    tools/check_alignment.py tests/run/calls.c tests/run/stack_arguments.c

It recognises the start of a function by the first instructions kqcc emits
for one, `push rbp` and `mov rbp, rsp`. Stepping is slow, a few thousand
instructions per second, so use programs that finish quickly.

The file plays two parts: run directly, it is the driver; gdb then loads it
again as the script that does the stepping.
"""

import os
import sys

try:
    import gdb
except ImportError:
    gdb = None

# `push rbp` and `mov rbp, rsp`, as kqcc encodes them.
FUNCTION_START = b"\x55\x48\x89\xe5"

MAX_STEPS = int(os.environ.get("KQCC_ALIGNMENT_MAX_STEPS", "200000"))


def step_through_program():
    """Runs inside gdb, on the program gdb was started with."""
    gdb.execute("set pagination off")
    gdb.execute("starti", to_string=True)
    inferior = gdb.selected_inferior()
    entries = misaligned = steps = 0
    exit_event = None

    def exited(event):
        nonlocal exit_event
        exit_event = event

    gdb.events.exited.connect(exited)
    while steps < MAX_STEPS and exit_event is None:
        pc = int(gdb.parse_and_eval("$pc"))
        if bytes(inferior.read_memory(pc, 4)) == FUNCTION_START:
            entries += 1
            rsp = int(gdb.parse_and_eval("$rsp"))
            if rsp % 16 != 8:
                misaligned += 1
                print(f"misaligned: function at {pc:#x} starts with rsp = {rsp:#x}")
        gdb.execute("stepi", to_string=True)
        steps += 1
    finished = hasattr(exit_event, "exit_code")
    print(f"RESULT entries={entries} misaligned={misaligned} steps={steps} finished={int(finished)}")


def main():
    import argparse
    import re
    import shutil
    import subprocess
    import tempfile

    repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    parser = argparse.ArgumentParser(
        description="Check stack alignment at every function entry of programs built by kqcc."
    )
    parser.add_argument("sources", nargs="+", metavar="file.c")
    parser.add_argument(
        "--kqcc",
        default=os.path.join(repo, "target", "release", "kqcc"),
        help="the compiler to test (default: target/release/kqcc)",
    )
    args = parser.parse_args()
    if not os.path.isfile(args.kqcc):
        parser.error(f"{args.kqcc} does not exist; build it with: cargo build --release")
    if shutil.which("gdb") is None:
        parser.error("gdb is not installed")

    failed = False
    with tempfile.TemporaryDirectory(prefix="kqcc-alignment-") as work:
        exe = os.path.join(work, "program")
        for source in args.sources:
            compiled = subprocess.run([args.kqcc, source, "-o", exe], capture_output=True, text=True)
            if compiled.returncode != 0:
                print(f"{source}: kqcc failed:\n{compiled.stderr}", end="")
                failed = True
                continue
            # -nx: do not load the user's gdb configuration.
            stepped = subprocess.run(
                ["gdb", "-nx", "-q", "-batch", "-x", os.path.abspath(__file__), exe],
                capture_output=True,
                text=True,
            )
            result = re.search(
                r"RESULT entries=(\d+) misaligned=(\d+) steps=(\d+) finished=(\d)", stepped.stdout
            )
            if stepped.returncode != 0 or result is None:
                print(f"{source}: gdb failed:\n{stepped.stdout}{stepped.stderr}", end="")
                failed = True
                continue
            entries, misaligned, steps, finished = map(int, result.groups())
            for line in stepped.stdout.splitlines():
                if line.startswith("misaligned:"):
                    print(f"{source}: {line}")
            note = "" if finished else f", stopped after {steps} instructions"
            print(f"{source}: {entries} function entries, {misaligned} misaligned{note}")
            failed = failed or not finished or entries == 0 or misaligned > 0
    return 1 if failed else 0


if gdb is not None:
    step_through_program()
elif __name__ == "__main__":
    sys.exit(main())
