#!/usr/bin/env python3
"""Build unmodified Lua and SQLite sources with kqcc and gcc and compare runs.

    tools/real_programs.py lua-5.4.8/src sqlite-amalgamation-3500400
"""

import argparse
import itertools
import subprocess
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]

LUA = r"""
local function fib(n)
    if n < 2 then return n end
    return fib(n - 1) + fib(n - 2)
end
local values = {}
for i = 1, 200 do values[i] = string.format("item%03d", 201 - i) end
table.sort(values)
local co = coroutine.create(function()
    coroutine.yield(values[1])
    return values[200]
end)
local _, first = coroutine.resume(co)
local _, last = coroutine.resume(co)
local ok, msg = pcall(error, "caught")
assert(not ok and msg:match("caught"))
local f = assert(io.tmpfile())
f:write(first, last)
f:seek("set")
assert(f:read("a") == "item001item200")
f:close()
collectgarbage()
print(_VERSION, first, last, fib(17), math.sqrt(81), math.huge, utf8.len("café"))
"""

SHELL_FLAGS = ["-batch", "-bail", "-init", "/dev/null"]

CREATE = """
CREATE TABLE sales(id INTEGER PRIMARY KEY, category TEXT, amount REAL);
BEGIN;
WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<2000)
INSERT INTO sales SELECT i, printf('group%d', i%5), i/4.0 FROM seq;
CREATE INDEX categories ON sales(category);
COMMIT;
BEGIN;
DELETE FROM sales;
ROLLBACK;
"""

QUERY = """
SELECT sqlite_version(), count(*), sum(amount) FROM sales;
WITH totals AS (SELECT category, sum(amount) AS total FROM sales GROUP BY category)
SELECT category, total, rank() OVER (ORDER BY total DESC) FROM totals ORDER BY category;
SELECT a.id, b.category FROM sales a JOIN sales b ON a.id+1=b.id WHERE a.id<4 ORDER BY a.id;
SELECT json_extract('{"items":[17,42]}', '$.items[1]');
PRAGMA integrity_check;
"""


def require_sources(src, *names):
    for name in names:
        if not (src / name).is_file():
            raise SystemExit(f"missing source file {src / name}")


def lua_sources(src):
    require_sources(src, "lua.c", "luac.c")
    flags = ["-DLUA_USE_LINUX", "-DLUA_COMPAT_5_3"]
    return [(p, flags) for p in sorted(src.glob("*.c"))]


def sqlite_sources(src):
    require_sources(src, "sqlite3.c", "shell.c")
    # Use native 64-bit off_t. glibc's macro redirect to readdir64 uses
    # a different struct tag from the one used by the shell.
    return [(src / "sqlite3.c", []),
            (src / "shell.c", ["-D_DEFAULT_SOURCE", "-DSQLITE_DISABLE_LFS"])]


def compile_commands(compiler, sources, work):
    commands = {}
    for source, flags in sources:
        output = work / (source.stem + ".o")
        commands[output] = [*compiler, *flags, "-c", source, "-o", output]
    return commands


def link(output, objects, *flags, extra=()):
    subprocess.run(["gcc", "-no-pie", *objects, *flags, *extra, "-o", output],
                   check=True, timeout=60)


def run(exe, *args):
    return subprocess.check_output([exe, *args], cwd=exe.parent, timeout=30)


def check_lua(builds):
    executables = []
    for work, linker in builds.items():
        library = sorted(p for p in work.glob("*.o") if p.stem not in ("lua", "luac"))
        linker(work / "lua", [work / "lua.o", *library], "-Wl,-E", "-lm", "-ldl")
        linker(work / "luac", [work / "luac.o", *library], "-lm", "-ldl")
        (work / "test.lua").write_text(LUA, encoding="utf-8")
        run(work / "luac", "-o", "test.luac", "test.lua")
        executables.append(work / "lua")
    return compare(executables, ["test.lua", "test.luac"], lambda path: ["-E", path])


def check_sqlite(builds):
    executables = []
    for work, linker in builds.items():
        linker(work / "sqlite3", [work / "shell.o", work / "sqlite3.o"],
               "-lm", "-ldl", "-pthread")
        run(work / "sqlite3", *SHELL_FLAGS, "test.db", CREATE)
        executables.append(work / "sqlite3")
    return compare(executables, ["test.db"], lambda path: [*SHELL_FLAGS, path, QUERY])


def compare(executables, inputs, args):
    # Each build reads its own output files and those from every other compiler.
    expected = None
    for exe in executables:
        for producer in executables:
            for filename in inputs:
                path = producer.parent / filename
                output = run(exe, *args(path))
                if expected is None:
                    expected = output
                if not output or output != expected:
                    raise SystemExit(f"{exe} reading {path}: expected {expected!r}, got {output!r}")
    return expected.decode().rstrip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lua_src", type=Path)
    parser.add_argument("sqlite_src", type=Path)
    parser.add_argument("--kqcc", type=Path, default=REPO / "target/release/kqcc")
    args = parser.parse_args()
    programs = [
        ("lua", lua_sources(args.lua_src.resolve()), check_lua),
        ("sqlite", sqlite_sources(args.sqlite_src.resolve()), check_sqlite),
    ]
    kqcc = args.kqcc.resolve()

    def builtin_link(output, objects, *flags):
        # On modern glibc the dl and pthread entry points are in libc.
        subprocess.run([kqcc, *objects, "-lm", "-o", output], check=True, timeout=60)

    with tempfile.TemporaryDirectory(prefix="kqcc-real-") as directory:
        for name, sources, check in programs:
            root = Path(directory) / name
            gcc_dir, kqcc_dir = root / "gcc", root / "kqcc"
            gcc_dir.mkdir(parents=True)
            kqcc_dir.mkdir()
            gcc = ["gcc", "-std=c11", "-O0"]
            for cmd in compile_commands(gcc, sources, gcc_dir).values():
                subprocess.run(cmd, check=True, timeout=120)
            # Compile all of Lua in one invocation. SQLite's shell has its own flags.
            for flags, group in itertools.groupby(sources, key=lambda source: source[1]):
                files = [path for path, _ in group]
                subprocess.run([kqcc, "-c", *flags, *files], cwd=kqcc_dir, check=True, timeout=120)
            builds = {gcc_dir: link, kqcc_dir: builtin_link}
            print(f"{name} passed\n{check(builds)}")


if __name__ == "__main__":
    main()
