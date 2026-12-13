#!/usr/bin/env python3
"""Compare fresh C-to-object builds, with optional startup and multi-file runs."""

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


def measure(outputs, invocations, cwd=None, timeout=None):
    # A previous object must never hide a missing output, including in a batch.
    for output in outputs:
        output.unlink(missing_ok=True)
    start = time.perf_counter_ns()
    for cmd in invocations:
        subprocess.run(cmd, cwd=cwd, check=True, timeout=timeout)
    elapsed = time.perf_counter_ns() - start
    for output in outputs:
        if not output.is_file() or not output.stat().st_size:
            raise SystemExit(f"missing or empty object: {output}")
    return elapsed / 1_000_000


def startup(command, timeout=None):
    start = time.perf_counter_ns()
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                   timeout=timeout)
    return (time.perf_counter_ns() - start) / 1_000_000


def sample(cases, runs):
    # A subprocess timeout can add polling sleeps to short runs.
    # Bound the warm-up only and use blocking waits for measurements.
    for case in cases.values():
        case(timeout=120)
    samples = {name: [] for name in cases}
    order = list(cases)
    for _ in range(runs):
        for name in order:
            samples[name].append(cases[name]())
        order = order[1:] + order[:1]
    return samples


def report(samples):
    print("compiler    median ms     min ms     max ms   time / kqcc")
    baseline = statistics.median(samples["kqcc"])
    for compiler, times in samples.items():
        median = statistics.median(times)
        print(f"{compiler:9} {median:11.3f} {min(times):10.3f} {max(times):10.3f}"
              f" {median / baseline:12.2f}")


def benchmark(root, name, sources, check, compilers, link_flags, runs, jobs=None):
    size = sum(path.stat().st_size for path, _ in sources)
    print(f"\n{name} (C files: {len(sources)}, {size:,} bytes)", flush=True)
    cases = {}
    builds = {}
    for compiler, command in compilers.items():
        work = root / name / compiler
        work.mkdir(parents=True)
        commands = real.compile_commands(command, sources, work)
        cases[compiler] = functools.partial(measure, commands.keys(), commands.values())
        builds[work] = functools.partial(real.link, extra=link_flags.get(compiler, []))

    # A single invocation cannot apply different -D options to each source.
    flags = sources[0][1]
    if jobs and len(sources) > 1 and all(opts == flags for _, opts in sources):
        for count in (1, jobs) if jobs != 1 else (1,):
            label = f"kqcc-j{count}"
            work = root / name / label
            work.mkdir()
            outputs = [work / (path.stem + ".o") for path, _ in sources]
            batch = [*compilers["kqcc"], f"-j{count}", "-c", *flags, *(p for p, _ in sources)]
            cases[label] = functools.partial(measure, outputs, [batch], work)
            builds[work] = real.link

    samples = sample(cases, runs)
    check(builds)
    report(samples)


def frontend_inputs(root):
    # Repeat the same installed headers in independent translation units.
    headers = "#include <stdio.h>\n#include <stdlib.h>\n#include <stdint.h>\n#include <string.h>\n"
    sources = []
    names = [f"part{i}" for i in range(8)]
    for i, name in enumerate(names):
        source = root / f"{name}.c"
        source.write_text(headers + f'int {name}(void) {{ return {i} + strlen("{name}"); }}\n')
        sources.append((source, []))
    main = root / "headers.c"
    declarations = "".join(f"int {name}(void);\n" for name in names)
    total = " + ".join(f"{name}()" for name in names)
    main.write_text(headers + declarations
                    + f'int main(void) {{ printf("%d\\n", {total}); return 0; }}\n')
    sources.append((main, []))

    macros = root / "macros.c"
    macros.write_text("#define MIX(x, n) ((x) * 33U + (n))\n"
                      "#define STEP(n) h = MIX(MIX(h, n), (n) + 1U)\n"
                      "int main(void) { unsigned h = 1;\n"
                      + "".join(f"STEP({i});\n" for i in range(1024))
                      + "return h >> 24; }\n")
    return [("headers", sources, check_program), ("macros", [(macros, [])], check_program)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kqcc", type=Path, default=REPO / "target/release/kqcc")
    parser.add_argument("--runs", type=positive, default=5, help="timed rounds (default: 5)")
    parser.add_argument("--functions", type=positive, default=3000,
                        help="functions in the generated file (default: 3000)")
    parser.add_argument("--extended", action="store_true",
                        help="also measure startup, headers, macros and native multi-file builds")
    parser.add_argument("--jobs", type=positive, default=4,
                        help="worker limit for extended multi-file builds (default: 4)")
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
    versions = {}
    for compiler, command in compilers.items():
        flag = "-v" if compiler == "tcc" else "--version"
        versions[compiler] = [command[0], flag]
        version = subprocess.check_output(versions[compiler], stderr=subprocess.STDOUT,
                                          text=True, timeout=10)
        first_line = version.strip().partition("\n")[0]
        print(f"{' '.join(command)} -c: {first_line}")
    print(f"Runs per case: 1 warm-up, {args.runs} timed")
    if args.extended:
        print("\nstartup (fresh process, version query)")
        report(sample({k: functools.partial(startup, v) for k, v in versions.items()}, args.runs))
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
        if args.extended:
            programs.extend(frontend_inputs(root))
        for name, sources, check in programs:
            benchmark(root, name, sources, check, compilers, link_flags, args.runs,
                      args.jobs if args.extended else None)


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error)) from error
