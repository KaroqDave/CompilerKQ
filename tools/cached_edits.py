#!/usr/bin/env python3
"""Compares incremental builds with clean ones after random edits.

Each project is a few sources and headers that change a little before every
build: constants, macros, struct layouts, declarations, blank lines, mistakes,
or a return to an earlier version. The options change as well. kqcc must
produce the same objects, dependency files, messages and exit status with a
cache as without one.

    tools/cached_edits.py
    tools/cached_edits.py --seed 7 --count 20 --builds 200
    tools/cached_edits.py --kqcc target/debug/kqcc

Some builds first damage files of the cache: they flip or cut bytes, exchange
two files or delete one. Others run several builds at once that share the
cache, next to one that cleans it. Neither may ever change a result.
"""

import argparse
import os
import random
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

OPTIONS = [
    [], [], [], ["-Wall", "-Wextra"], ["-Wall", "-Werror"], ["-w"], ["-g"], ["-DEXTRA=1"],
    ["-DEXTRA=2", "-DLATE"], ["-MMD"], ["-MD", "-MP"], ["-std=gnu11"], ["-include", "extra.h"],
    ["-Iother"], ["-j", "1"],
]


class Project:
    """Sources as lists of lines, so that an edit replaces whole lines."""

    def __init__(self, rng):
        self.rng = rng
        self.number = 0
        self.files = {"extra.h": ["#define FORCED 1"], "other/late.h": ["#define LATE_VALUE 5"]}
        for h in range(3):
            lines = [f"#ifndef H{h}", f"#define H{h}"]
            if h and rng.random() < 0.7:
                lines.append(f'#include "h{h - 1}.h"')
            lines += [self.declaration() for _ in range(rng.randrange(2, 7))]
            self.files[f"h{h}.h"] = lines + ["#endif"]
        for s in range(3):
            lines = self.files[f"s{s}.c"] = ["#include <stdio.h>"] if rng.random() < 0.5 else []
            lines += [f'#include "h{h}.h"' for h in range(3)]
            for _ in range(rng.randrange(2, 8)):
                lines.append(self.function(f"s{s}.c"))

    def name(self):
        self.number += 1
        return f"n{self.number}"

    def pick(self, kind, source):
        """A name that the headers or the source itself declare."""
        found = [line.split("/*")[1].split()[1] for name, lines in self.files.items()
                 if name == source or name.startswith("h")
                 for line in lines if f"/* {kind} " in line]
        # Without one, something that is valid in its place.
        none = {"value": "7", "macro": "-", "call": "+", "struct": "{ int a; }", "type": "int"}
        return self.rng.choice(found or [none[kind]])

    def declaration(self):
        rng, name, n = self.rng, self.name(), self.rng.randrange(100)
        return rng.choice([
            f"#define {name} {n} /* value {name} */",
            f"#define {name}(x) ((x) * {n} + (x)) /* macro {name} */",
            f"static inline int {name}(int x) {{ return x + {n}; }} /* call {name} */",
            f"static int {name}(int x) {{ int y; return x * {n}; }} /* call {name} */",
            f"struct {name} {{ {rng.choice(['char', 'int', 'long'])} a; int b[{n % 5 + 1}]; }}; /* struct {name} */",
            f"extern int {name}(int); /* call {name} */",
            f"enum {{ {name} = {n} }}; /* value {name} */",
            f"static const int {name} = {n}; /* value {name} */",
            f"typedef {rng.choice(['int', 'long', 'unsigned char'])} {name}; /* type {name} */",
        ])

    def expression(self, source):
        rng = self.rng
        return rng.choice([
            str(rng.randrange(1000)), "x", "x++", "__LINE__", "sizeof(__FILE__)",
            self.pick("value", source),
            f"{self.pick('macro', source)}(x)", f"{self.pick('call', source)}(x)",
            f"(int)sizeof(struct {self.pick('struct', source)})",
            f"({self.pick('type', source)})x",
            f'"{self.name()}"[x & 1]',
        ])

    def function(self, source):
        rng, name = self.rng, self.name()
        linkage = rng.choice(["", "", "static ", "static inline "])
        a, b, c = (self.expression(source) for _ in range(3))
        body = rng.choice([
            f"return {a} + {b};",
            f"for (int i = {a}; i < 9; i++) x += {b}; return {c};",
            f"static int kept = 3; kept += {b}; return kept;",
            f"switch (x) {{ case 1: return {a}; default: break; }} return {b};",
            f"int unused; if (x = {a}) return {b}; return 0;",
            f"if (x) return {a};",
            f"static void *to[] = {{&&one, &&two}}; goto *to[x & 1]; one: return {a}; two: return {b};",
            f"_Atomic int shared = {rng.randrange(9)}; shared += {b}; return shared;",
        ])
        return f"{linkage}int {name}(int x) {{ {body} }} /* call {name} */"

    def edit(self):
        rng = self.rng
        name = rng.choice(list(self.files))
        lines = self.files[name]
        at = rng.randrange(len(lines) + 1)
        inside = range(2, len(lines) - 1) if name.startswith("h") else range(len(lines))
        kind = rng.randrange(12)
        if kind < 3 and inside:
            i = rng.choice(inside)
            digits = [j for j, c in enumerate(lines[i]) if c.isdigit() and lines[i][j - 1] in " +*"]
            if digits:
                j = rng.choice(digits)
                lines[i] = lines[i][:j] + str(rng.randrange(1, 10)) + lines[i][j + 1:]
        elif kind < 5:
            new = self.function(name) if name.endswith(".c") else self.declaration()
            # A new function usually goes last, where it sees the others.
            lines.insert(rng.choice([at, len(lines)]) if name.endswith(".c") else max(0, len(lines) - 1), new)
        elif kind == 5 and len(inside) > 1:
            del lines[rng.choice(inside)]
        elif kind == 6:
            lines.insert(at, rng.choice(["", "", "/* note */", "// note", "#pragma once", "#warning edited"]))
        elif kind == 7 and len(inside) > 1:
            i, j = rng.sample(inside, 2)
            lines[i], lines[j] = lines[j], lines[i]
        elif kind == 8:
            lines.append(rng.choice(["int broken(", "#if EXTRA == 2\nint more;\n#endif",
                                     '#ifdef LATE\n#include <late.h>\n#endif', "int again; int again;"]))
        elif kind == 9 and inside:
            i = rng.choice(inside)
            lines[i] = lines[i].replace("int", rng.choice(["long", "char"]), 1)
        # Otherwise only the time of the file changes.
        return name

    def write(self, work, names):
        for name in names:
            path = os.path.join(work, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", newline="\n") as f:
                f.write("\n".join(self.files[name]) + "\n")


def damage(rng, cache):
    files = [os.path.join(d, f) for d, _, names in os.walk(cache) for f in names]
    if not files:
        return
    for path in rng.sample(files, min(len(files), rng.randrange(1, 4))):
        with open(path, "rb") as f:
            data = bytearray(f.read())
        kind = rng.randrange(6)
        if kind == 0:
            os.remove(path)
            continue
        if kind == 1:
            data = data[:rng.randrange(len(data) + 1)]
        elif kind == 2:
            data += rng.randbytes(rng.randrange(1, 40))
        elif kind == 3:
            with open(rng.choice([f for f in files if os.path.exists(f)]), "rb") as f:
                data = f.read()
        elif data:
            for _ in range(rng.choice([1, 1, 8])):
                data[rng.randrange(len(data))] ^= 1 << rng.randrange(8)
        with open(path, "wb") as f:
            f.write(data)


def run(kqcc, work, args):
    result = subprocess.run([kqcc, *args], cwd=work, capture_output=True, timeout=60)
    return result.returncode, result.stdout, result.stderr


def outputs(work, names):
    found = {}
    for name in names:
        try:
            with open(os.path.join(work, name), "rb") as f:
                found[name] = f.read()
            os.remove(os.path.join(work, name))
        except FileNotFoundError:
            found[name] = None
    return found


def check(kqcc, seed, builds, keep):
    """Returns how many builds succeeded, and whether one differed."""
    rng = random.Random(seed)
    project = Project(rng)
    versions = []
    good = None
    compiled = 0
    with tempfile.TemporaryDirectory(prefix="kqcc-edits-") as work:
        project.write(work, project.files)
        sources = [name for name in project.files if name.endswith(".c")]
        for number in range(builds):
            # Mistakes would add up if most were not taken back.
            broken = good is not None and good is not versions[-1]
            if rng.random() < (0.7 if broken else 0.1):
                old = good if broken else rng.choice(versions[-20:] or [project.files])
                project.files = {n: list(ls) for n, ls in old.items()}
                project.write(work, project.files)
            else:
                project.write(work, {project.edit() for _ in range(rng.choice([0, 1, 1, 1, 2, 4]))})
            versions.append({name: list(lines) for name, lines in project.files.items()})
            options = rng.choice(OPTIONS)
            chosen = rng.sample(sources, rng.randrange(1, 4))
            steps = ["edit"]
            if rng.random() < 0.25:
                damage(rng, os.path.join(work, "cache"))
                steps.append("damage")

            if rng.random() < 0.15:
                steps.append("parallel")
                jobs = [(s, f"{s}.{i}.o") for s in chosen for i in range(3)]
                plain = [["-c", s, "-o", o, *options] for s, o in jobs]
                names = [o for _, o in jobs] + [o[:-2] + ".d" for _, o in jobs]
                clean = [run(kqcc, work, args) for args in plain], outputs(work, names)
                cached = [["--incremental", "cache", *args] for args in plain]
                with ThreadPoolExecutor() as pool:
                    results = [pool.submit(run, kqcc, work, args) for args in cached]
                    if os.path.isdir(os.path.join(work, "cache")):
                        cleaning = pool.submit(run, kqcc, work, ["--cache-clean", "cache"])
                        if cleaning.result()[0]:
                            steps.append(f"cleaning failed: {cleaning.result()[2]!r}")
                    warm = [r.result() for r in results], outputs(work, names)
            else:
                args = ["-c", *chosen, *options]
                names = [s[:-2] + end for s in chosen for end in (".o", ".d")]
                clean = run(kqcc, work, args), outputs(work, names)
                cache = ["--incremental", "cache"]
                if rng.random() < 0.1:
                    cache += ["--cache-limit", rng.choice(["1", "20K", "1G"])]
                warm = run(kqcc, work, [*cache, *args]), outputs(work, names)
            crashed = b"panicked" in repr(warm).encode()
            if clean != warm or crashed or len(steps) > 1 and "failed" in steps[-1]:
                kept = os.path.join(keep, f"edits-seed{seed}-{number}")
                shutil.copytree(work, kept, dirs_exist_ok=True)
                print(f"seed {seed}, build {number} ({', '.join(steps)}, {options}): differs; kept as {kept}")
                print(f"  clean: {repr(clean[0])[:400]}\n  cached: {repr(warm[0])[:400]}")
                return compiled, True
            statuses = warm[0] if "parallel" in steps else [warm[0]]
            if all(status[0] == 0 for status in statuses):
                compiled += 1
                good = versions[-1]
    return compiled, False


def main():
    parser = argparse.ArgumentParser(description="Compare incremental builds with clean ones.")
    parser.add_argument("--kqcc", default=os.path.join(REPO, "target", "release", "kqcc"),
                        help="the compiler to test (default: target/release/kqcc)")
    parser.add_argument("--seed", type=int, default=0, help="first project (default: 0)")
    parser.add_argument("--count", type=int, default=20, help="number of projects (default: 20)")
    parser.add_argument("--builds", type=int, default=50, help="builds of each (default: 50)")
    parser.add_argument("--keep", default="kqcc-failures", metavar="DIR",
                        help="where to keep projects that differ (default: kqcc-failures)")
    parser.add_argument("-j", dest="jobs", type=int, default=os.cpu_count(),
                        help="projects to check at once")
    args = parser.parse_args()
    args.kqcc = os.path.abspath(args.kqcc)
    if not os.path.exists(args.kqcc):
        parser.error(f"{args.kqcc} does not exist; build it with: cargo build --release")
    seeds = range(args.seed, args.seed + args.count)
    with ThreadPoolExecutor(args.jobs) as pool:
        results = list(pool.map(lambda s: check(args.kqcc, s, args.builds, args.keep), seeds))
    compiled, bad = map(sum, zip(*results))
    print(f"{args.count * args.builds} builds of {args.count} projects, {compiled} without errors, "
          f"{bad} projects differ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
