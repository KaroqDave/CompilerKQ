#!/usr/bin/env python3
"""Compare wall time to compile C sources to object files, one process per file."""

import argparse
import functools
import platform
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

import random_programs
import real_programs as real

REPO = Path(__file__).resolve().parents[1]


def positive(value):
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("must be positive")
    return number


def tcc_link_flags():
    # Some tcc builds emit overlapping unwind entries and call runtime
    # helpers (e.g. __floatundidf) that gcc's own runtime doesn't provide.
    paths = subprocess.check_output(["tcc", "-print-search-dirs"], stderr=subprocess.STDOUT,
                                    text=True, timeout=10)
    runtime = [line.strip() for line in paths.splitlines() if line.strip().endswith("/libtcc1.a")]
    return ["-Wl,--no-eh-frame-hdr", *runtime]


def check_program(builds):
    expected = None
    for work, linker in builds.items():
        exe = work / "program"
        linker(exe, list(work.glob("*.o")))
        result = subprocess.run([exe], cwd=work, stdout=subprocess.PIPE, timeout=30)
        if result.returncode < 0:
            raise SystemExit(f"{exe} died from signal {-result.returncode}")
        actual = result.returncode, result.stdout
        if expected is None:
            expected = actual
        elif actual != expected:
            raise SystemExit(f"{exe}: expected {expected!r} from gcc, got {actual!r}")


def measure(commands, timeout=None):
    # A previous object must never hide a missing output.
    for output in commands:
        output.unlink(missing_ok=True)
    start = time.perf_counter_ns()
    for cmd in commands.values():
        subprocess.run(cmd, check=True, timeout=timeout)
    elapsed = time.perf_counter_ns() - start
    for output in commands:
        if not output.is_file() or not output.stat().st_size:
            raise SystemExit(f"missing or empty object: {output}")
    return elapsed / 1_000_000


def benchmark(root, name, sources, check, compilers, link_flags, runs):
    size = sum(path.stat().st_size for path, _ in sources)
    print(f"\n{name} (C files: {len(sources)}, {size:,} bytes)", flush=True)
    commands = {}
    builds = {}
    samples = {}
    for compiler, command in compilers.items():
        work = root / name / compiler
        work.mkdir(parents=True)
        commands[compiler] = real.compile_commands(command, sources, work)
        builds[work] = functools.partial(real.link, extra=link_flags.get(compiler, []))
        samples[compiler] = []
        # A subprocess timeout can add polling sleeps to short runs.
        # Bound the warm-up only and use blocking waits for measurements.
        measure(commands[compiler], timeout=120)

    # Spread the first and last positions across compilers.
    order = list(compilers)
    for _ in range(runs):
        for compiler in order:
            samples[compiler].append(measure(commands[compiler]))
        order = order[1:] + order[:1]

    check(builds)
    print("compiler   median ms     min ms     max ms   time / kqcc")
    baseline = statistics.median(samples["kqcc"])
    for compiler, times in samples.items():
        median = statistics.median(times)
        print(f"{compiler:8} {median:11.3f} {min(times):10.3f} {max(times):10.3f}"
              f" {median / baseline:12.2f}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kqcc", type=Path, default=REPO / "target/release/kqcc")
    parser.add_argument("--runs", type=positive, default=5, help="timed rounds (default: 5)")
    parser.add_argument("--functions", type=positive, default=3000,
                        help="functions in the generated file (default: 3000)")
    parser.add_argument("--lua-src", type=Path, help="also build Lua (directory with lua.c)")
    parser.add_argument("--sqlite-src", type=Path, help="also build SQLite (directory with sqlite3.c)")
    args = parser.parse_args()
    compilers = {
        "gcc": ["gcc", "-std=c11", "-O0", "-w"],
        "kqcc": [str(args.kqcc.resolve())],
        "clang": ["clang", "-std=c11", "-O0", "-w"],
        "tcc": ["tcc", "-w"],
    }
    for command in compilers.values():
        if not shutil.which(command[0]):
            parser.error(f"compiler not found or not executable: {command[0]}")

    extra = []
    if args.lua_src:
        extra.append(("lua", real.lua_sources(args.lua_src.resolve()), real.check_lua))
    if args.sqlite_src:
        extra.append(("sqlite", real.sqlite_sources(args.sqlite_src.resolve()), real.check_sqlite))

    print(f"{platform.system()} {platform.release()} {platform.machine()}, "
          f"Python {platform.python_version()}")
    with open("/proc/cpuinfo") as info:
        for line in info:
            if line.startswith("model name"):
                print(line.split(":", 1)[1].strip())
                break
    for compiler, command in compilers.items():
        flag = "-v" if compiler == "tcc" else "--version"
        version = subprocess.check_output([command[0], flag], stderr=subprocess.STDOUT,
                                          text=True, timeout=10)
        first_line = version.strip().partition("\n")[0]
        print(f"{' '.join(command)} -c: {first_line}")
    print(f"Serial builds per compiler: 1 warm-up, {args.runs} timed")
    link_flags = {"tcc": tcc_link_flags()}
    with tempfile.TemporaryDirectory(prefix="kqcc-bench-") as directory:
        root = Path(directory)
        generated = root / "generated.c"
        generated.write_text(random_programs.program(1, args.functions), encoding="utf-8")
        tests = REPO / "tests/run"
        programs = [
            ("return_42", [(tests / "return_42.c", [])], check_program),
            ("stdio", [(tests / "stdio.c", [])], check_program),
            (f"generated-{args.functions}", [(generated, [])], check_program),
            *extra,
        ]
        for name, sources, check in programs:
            benchmark(root, name, sources, check, compilers, link_flags, args.runs)


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error)) from error
