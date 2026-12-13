#!/usr/bin/env python3
"""Build unmodified Lua and SQLite sources with kqcc and gcc and compare runs.

    tools/real_programs.py lua-5.4.8/src sqlite-amalgamation-3500400
"""

import argparse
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


def build(compiler, source, output, *flags):
    subprocess.run([*compiler, *flags, "-c", source, "-o", output], check=True, timeout=120)
    return output


def link(output, objects, *flags):
    subprocess.run(["gcc", "-no-pie", *objects, *flags, "-o", output], check=True, timeout=60)


def run(exe, *args):
    return subprocess.check_output([exe, *args], cwd=exe.parent, timeout=30)


def lua(compiler, src, work):
    flags = ["-DLUA_USE_LINUX", "-DLUA_COMPAT_5_3"]
    objects = {
        p.stem: build(compiler, p, work / p.with_suffix(".o").name, *flags)
        for p in sorted(src.glob("*.c"))
    }
    interpreter, compiler_obj = objects.pop("lua"), objects.pop("luac")
    link(work / "lua", [interpreter, *objects.values()], "-Wl,-E", "-lm", "-ldl")
    link(work / "luac", [compiler_obj, *objects.values()], "-lm", "-ldl")
    (work / "test.lua").write_text(LUA, encoding="utf-8")
    run(work / "luac", "-o", "test.luac", "test.lua")
    return work / "lua"


def sqlite(compiler, src, work):
    engine = build(compiler, src / "sqlite3.c", work / "sqlite3.o")
    # Use native 64-bit off_t. glibc's macro redirect to readdir64 uses
    # a different struct tag from the one used by the shell.
    shell = build(compiler, src / "shell.c", work / "shell.o",
                  "-D_DEFAULT_SOURCE", "-DSQLITE_DISABLE_LFS")
    link(work / "sqlite3", [shell, engine], "-lm", "-ldl", "-pthread")
    run(work / "sqlite3", *SHELL_FLAGS, "test.db", CREATE)
    return work / "sqlite3"


def compare(program, compilers, src, root, inputs, args):
    executables = []
    for name, compiler in compilers.items():
        work = root / program.__name__ / name
        work.mkdir(parents=True)
        executables.append(program(compiler, src, work))

    # Each build reads both its own and the other compiler's output files.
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
    print(f"{program.__name__} passed\n{expected.decode().rstrip()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lua_src", type=Path)
    parser.add_argument("sqlite_src", type=Path)
    parser.add_argument("--kqcc", type=Path, default=REPO / "target/release/kqcc")
    args = parser.parse_args()
    for folder, files in [(args.lua_src, ["lua.c", "luac.c"]),
                          (args.sqlite_src, ["sqlite3.c", "shell.c"])]:
        for name in files:
            if not (folder / name).is_file():
                parser.error(f"missing source file {folder / name}")
    compilers = {"gcc": ["gcc", "-std=c11", "-O0"], "kqcc": [args.kqcc.resolve()]}
    with tempfile.TemporaryDirectory(prefix="kqcc-real-") as directory:
        root = Path(directory)
        compare(lua, compilers, args.lua_src.resolve(), root,
                ["test.lua", "test.luac"], lambda path: ["-E", path])
        compare(sqlite, compilers, args.sqlite_src.resolve(), root,
                ["test.db"], lambda path: [*SHELL_FLAGS, path, QUERY])


if __name__ == "__main__":
    main()
