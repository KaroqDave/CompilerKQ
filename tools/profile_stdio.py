#!/usr/bin/env python3
"""Profile stdio and compare experimental kqcc builds on the same input."""

import argparse
import functools
import statistics
import subprocess
import tempfile
from pathlib import Path

import benchmark
import real_programs as real

STDIO = real.REPO / "tests/run/stdio.c"
STAGES = ("preprocessing", "header lookup", "header read", "line scanning and tokenisation",
          "directives", "macro expansion", "system declarations", "parsing (includes on-demand lexing)",
          "machine code", "object/ELF generation", "output write")


def stage_totals(reports):
    totals = dict.fromkeys(STAGES, 0.0)
    for report in reports:
        fields = {}
        for line in report.splitlines():
            label, _, value = line.strip().partition(": ")
            if label in totals:
                fields[label] = float(value)
        for label in totals:
            if label not in fields:
                raise SystemExit(f"missing --stats stage: {label}")
            totals[label] += fields[label]
    return totals


def profile(compiler, sources, work, runs):
    commands = real.compile_commands([compiler, "--stats"], sources, work)

    def collect(timeout=None):
        reports = []
        for output, command in commands.items():
            output.unlink(missing_ok=True)
            result = subprocess.run(command, check=True, stderr=subprocess.PIPE,
                                    text=True, timeout=timeout)
            reports.append(result.stderr)
        return stage_totals(reports)

    collect(timeout=120)
    samples = [collect() for _ in range(runs)]
    return {stage: statistics.median(row[stage] for row in samples) for stage in STAGES}


def compare(work, compiler, trials, runs):
    commands = {"kqcc": [compiler], "tcc": ["tcc", "-w"]}
    for name, path in trials:
        if name in commands:
            raise SystemExit(f"duplicate compiler: {name}")
        commands[name] = [path]
    startup = benchmark.sample({
        "kqcc": functools.partial(benchmark.startup, [compiler, "--version"]),
        "tcc": functools.partial(benchmark.startup, ["tcc", "-v"]),
    }, runs)
    print("Startup (version query)")
    benchmark.report(startup)

    cases = {}
    builds = {}
    reference = None
    for i, (name, command) in enumerate(commands.items()):
        directory = work / str(i)
        directory.mkdir()
        output = directory / "stdio.o"
        invocation = [*command, "-c", STDIO, "-o", output]
        if name != "tcc":
            # Benchmark shortcuts are only comparable if they preserve the result.
            pp = subprocess.run([*command, "-E", STDIO], capture_output=True, check=True)
            obj = subprocess.run(invocation, capture_output=True, check=True)
            actual = pp.stdout, pp.stderr, obj.stderr, output.read_bytes()
            if reference is None:
                reference = actual
            elif actual != reference:
                raise SystemExit(f"{name}: preprocessing, diagnostics or object differs from kqcc")
        cases[name] = functools.partial(benchmark.measure, [output], [invocation])
        builds[directory] = real.link

    samples = benchmark.sample(cases, runs)
    benchmark.check_program(builds)
    print("\nstdio (fresh objects, no --stats)")
    benchmark.report(samples)
    if trials:
        print("\nTrial            paired median ms saved    faster rounds")
        savings = {name: [base - trial for base, trial in zip(samples["kqcc"], samples[name])]
                   for name, _ in trials}
        for name in sorted(savings, key=lambda n: statistics.median(savings[n]), reverse=True):
            values = savings[name]
            print(f"{name:16} {statistics.median(values):22.3f} {sum(v > 0 for v in values):10}/{runs}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kqcc", type=Path, default=real.REPO / "target/release/kqcc")
    parser.add_argument("--trial", action="append", nargs=2, metavar=("NAME", "BINARY"), default=[])
    parser.add_argument("--lua-src", type=Path)
    parser.add_argument("--sqlite-src", type=Path)
    parser.add_argument("--runs", type=benchmark.positive, default=8, help="rounds per stage profile")
    parser.add_argument("--stdio-runs", type=benchmark.positive, default=100,
                        help="rounds for startup and uninstrumented stdio builds")
    args = parser.parse_args()
    inputs = {"stdio": [(STDIO, [])]}
    if args.lua_src:
        inputs["Lua"] = real.lua_sources(args.lua_src.resolve())
    if args.sqlite_src:
        inputs["SQLite"] = real.sqlite_sources(args.sqlite_src.resolve())
    with tempfile.TemporaryDirectory(prefix="kqcc-profile-") as directory:
        work = Path(directory)
        compare(work, args.kqcc, args.trial, args.stdio_runs)
        print(f"\nMedian ms per build with --stats ({args.runs} rounds)", flush=True)
        profiles = [profile(args.kqcc, sources, work, args.runs) for sources in inputs.values()]
        print("stage".ljust(36), *(name.rjust(10) for name in inputs))
        for stage in STAGES:
            print(stage.ljust(36), *(f"{p[stage]:10.3f}" for p in profiles))


if __name__ == "__main__":
    main()
