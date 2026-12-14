#!/usr/bin/env python3
"""Try the Git, Redis and BusyBox builds and compare runs with gcc.

    tools/large_programs.py git-2.49.0 redis-7.2.7 busybox-1.37.0

Use fresh unpacked releases. See CONTRIBUTING.md for build options and
known failures. All builds, including configuration, run in temporary copies.
"""

import argparse
import os
import re
import shutil
import subprocess
import tempfile
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from real_programs import REPO, require_sources

# A run with gcc providing the objects under test would tell us nothing.
REQUIRED = {
    "git": {"git.o", "builtin/add.o", "builtin/diff.o", "dir.o", "packfile.o", "builtin/gc.o"},
    "redis-server": {"sha1.o", "crc64.o", "endianconv.o", "zipmap.o", "zmalloc.o",
                     "dict.o", "ae.o", "setcpuaffinity.o"},
    "busybox": {"coreutils/od.o", "coreutils/test.o", "coreutils/sort.o", "coreutils/test_ptr_hack.o",
                "libbb/makedev.o", "libbb/ptr_to_globals.o",
                "libbb/lineedit_ptr_hack.o", "shell/ash_ptr_hack.o"},
}

BUSYBOX_CASES = [
    (0, ["test", "1", "-eq", "1"]),
    (1, ["test", "1", "-eq", "2"]),
    (0, ["test", "-f", "input"]),
    (2, ["test", "bad", "-gt", "3"]),
    (0, ["ash", "-c", 'x=40; test "$x" -gt 0 && echo $((x+2))']),
    (0, ["sort", "input"]),
    (0, ["sort", "-k2,2n", "keys"]),
    (1, ["sort", "-c", "input"]),
    (2, ["sort", "missing"]),
    (0, ["od", "-t", "fL", "extended"]),
]

# Record argv beside each object so parallel jobs never share a log. The
# projects use gcc for probes, host tools, dependency generation and linking
# too. Save Git's link order, including repeated archives.
RECORD = r"""#!/bin/sh
case " $* " in
    *" -c "*)
        prev=
        for arg do
            if [ "$prev" = -o ]; then
                case "$arg" in
                    *.o) printf '%s\0' "$@" > "$arg.argv" || exit 1 ;;
                esac
            fi
            prev=$arg
        done ;;
    *" -o git "*) printf '%s\0' "$@" > git.argv || exit 1 ;;
esac
exec gcc "$@"
"""


def make(root, *args):
    result = subprocess.run(["make", *args], cwd=root, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=300)
    if result.returncode:
        raise SystemExit(result.stdout.decode(errors="replace")[-4000:])


def commands(root):
    for record in sorted(root.rglob("*.o.argv")):
        obj = record.with_suffix("").relative_to(root)
        if not (root / obj).is_file():
            # The Redis Makefile deletes the object from its atomics probe.
            continue
        args = record.read_bytes().decode().rstrip("\0").split("\0")
        record.unlink()
        if str(obj.with_suffix(".S")) in args:
            continue
        source = str(obj.with_suffix(".c"))
        if source not in args:
            raise SystemExit(f"unexpected compile command in {record}: {args}")
        flags = [a for a in args if a.startswith(("-D", "-U", "-I"))]
        if "-include" in args:
            # BusyBox forces the generated configuration before every source.
            header = args[args.index("-include") + 1]
            wrapper = obj.with_suffix(".kq.c")
            config = os.path.relpath(header, wrapper.parent)
            (root / wrapper).write_text(f'#include "{config}"\n#include "{Path(source).name}"\n')
            source = str(wrapper)
        yield obj, [*flags, source]


def compile_objects(root, jobs, kqcc, inputs):
    def compile_one(item):
        obj, args = item
        output = obj.with_suffix(".kq.o")
        result = subprocess.run([kqcc, "-c", *args, "-o", output], cwd=root,
                                capture_output=True, text=True, timeout=60)
        if result.returncode == 1 and ": error: " in result.stderr:
            error = next(line for line in result.stderr.splitlines() if ": error: " in line)
            return obj, error
        result.check_returncode()
        if not (root / output).stat().st_size:
            raise SystemExit(f"empty object: {obj}")
        (root / output).replace(root / obj)
        return obj, None

    with ThreadPoolExecutor(jobs) as pool:
        results = dict(pool.map(compile_one, inputs))
    errors = defaultdict(list)
    for obj, error in results.items():
        if error:
            errors[error].append(str(obj.with_suffix(".c")))
    built = {obj for obj, error in results.items() if not error}
    print(f"  kqcc compiled {len(built)}/{len(results)} target files")
    for error, sources in sorted(errors.items(), key=lambda item: -len(item[1])):
        print(f"  {len(sources):3}  {error}")
        if len(sources) > 1 or not error.startswith(sources[0] + ":"):
            print("       " + ", ".join(sources))
    return built


def link_git(root, args, kqcc, built):
    argv = (root / "git.argv").read_bytes().decode().rstrip("\0").split("\0")
    # On glibc 2.34 and later libc supplies Git's thread and clock functions.
    inputs = [a for a in argv if a.endswith((".o", ".a")) or
              (a.startswith("-l") and a not in ("-lpthread", "-lrt"))]
    archives = [a for a in inputs if a.endswith(".a")]
    expected = ["libgit.a", "xdiff/lib.a", "reftable/libreftable.a", "libgit.a"]
    if archives != expected or "-lz" not in inputs:
        raise SystemExit(f"unexpected Git link command: {argv}")
    for path in inputs:
        if path.endswith(".o") and Path(path) not in built:
            raise SystemExit(f"unexpected Git object: {path}")
    # Force fresh archives even on filesystems with coarse timestamps.
    targets = list(dict.fromkeys(archives))
    for archive in targets:
        (root / archive).unlink()
    make(root, *args, *targets)
    subprocess.run([kqcc, *inputs, "-o", "git"], cwd=root, env={"PATH": ""},
                   check=True, timeout=60)
    print(f"  kqcc linked Git with {' '.join(a for a in inputs if not a.endswith('.o'))}")


def smoke(exe):
    with tempfile.TemporaryDirectory() as work:
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        env.update(HOME=work, XDG_CONFIG_HOME=work, LC_ALL="C", GIT_CONFIG_NOSYSTEM="1")

        def run(*args, input=None):
            return subprocess.check_output([exe, *args], input=input, cwd=work, env=env, timeout=30)

        if exe.name == "git":
            run("init", "-q", "--template=", "-b", "main")
            path = Path(work) / "data"
            path.write_bytes(b"one\ntwo\n")
            run("add", "data")
            tree = run("write-tree").decode().strip()
            path.write_bytes(b"one\nthree\n")
            results = [run("show", tree + ":data"), run("diff", "--", "data"),
                       run("status", "--short")]
            blob = run("rev-parse", tree + ":data").decode().strip()
            pack = run("pack-objects", ".git/objects/pack/pack", input=f"{tree}\n{blob}\n".encode())
            run("prune-packed")
            for oid in (tree, blob):
                if (Path(work) / ".git/objects" / oid[:2] / oid[2:]).exists():
                    raise SystemExit(f"Git still has a loose copy of {oid}")
            packed = run("show", tree + ":data")
            if packed != results[0]:
                raise SystemExit("packed blob differs from loose blob")
            return [*results, tree, pack, run("ls-tree", tree), packed]
        if exe.name == "redis-server":
            results = [run("test", name) for name in
                       ("sha1test", "crc64", "endianconv", "zipmap", "zmalloc")]
            # Compare the seven dictionary operations and item counts.
            # Elapsed milliseconds vary even between runs of the same binary.
            report, count = re.subn(rb" in [0-9]+ ms$", b"", run("test", "dict"), flags=re.M)
            if count != 7:
                raise SystemExit(f"unexpected Redis dictionary report: {report!r}")
            return [*results, report]
        (Path(work) / "input").write_bytes(b"c\na\nb\n")
        (Path(work) / "keys").write_bytes(b"pear  12\nplum 3\napple  5\n")
        # Little-endian x87 values 1 + 2^-60 and 2^12000, each padded to 16 bytes.
        (Path(work) / "extended").write_bytes(bytes.fromhex(
            "0800000000000080 ff3f 000000000000 0000000000000080 df6e 000000000000"))
        results = []
        for status, args in BUSYBOX_CASES:
            result = subprocess.run([exe, *args], cwd=work, env=env, capture_output=True,
                                    timeout=30)
            if result.returncode != status:
                raise SystemExit(f"busybox {args}: expected exit {status}, got {result}")
            if status == 0 and args[0] != "test" and not result.stdout:
                raise SystemExit(f"busybox {args}: missing output")
            if (status == 2 or (status and args[0] == "sort")) and not result.stderr:
                raise SystemExit(f"busybox {args}: missing diagnostic")
            results.append((args, result.returncode, result.stdout, result.stderr))
        return results


def check(name, src, jobs, kqcc):
    print(name, flush=True)
    if any(src.rglob("*.o")):
        raise SystemExit(f"use a fresh source tree without object files: {src}")
    with tempfile.TemporaryDirectory(prefix="kqcc-large-") as work:
        root = Path(work) / name
        shutil.copytree(src, root, ignore=shutil.ignore_patterns(".git"))
        recorder = Path(work) / "record-cc"
        recorder.write_text(RECORD)
        recorder.chmod(0o755)
        args = [f"-j{jobs}", f"CC={recorder}"]
        if name == "git":
            args += ["CFLAGS=-O0 -std=gnu11", "LDFLAGS=-no-pie", "NO_GETTEXT=1",
                     "NO_CURL=1", "NO_EXPAT=1", "NO_OPENSSL=1", "HAVE_ALLOCA_H=", "git"]
        elif name == "redis-server":
            root /= "src"
            args += ["MALLOC=libc", "USE_SYSTEMD=no", "OPTIMIZATION=-O0",
                     "CFLAGS=-std=gnu11", "REDIS_CFLAGS=-DREDIS_TEST",
                     "LDFLAGS=-no-pie", "redis-server"]
        else:
            make(root, "defconfig")
            # Recent Linux headers no longer supply the CBQ definitions used by tc.
            config = root / ".config"
            config.write_text(config.read_text().replace("CONFIG_TC=y\n", "# CONFIG_TC is not set\n"))
            make(root, "oldconfig")
            args += ["CONFIG_EXTRA_CFLAGS=-std=gnu11 -fsigned-char",
                     "CONFIG_EXTRA_LDFLAGS=-no-pie", "busybox"]

        make(root, *args)
        exe = root / name
        expected = smoke(exe)
        if not all(expected):
            raise SystemExit(f"{name}: empty gcc output")
        inputs = list(commands(root))

        built = compile_objects(root, jobs, kqcc, inputs)
        if name == "busybox":
            # Kbuild scans *.c when deciding whether to regenerate autoconf.h.
            # Leaving our wrappers there would rebuild applet tables and
            # replace some of the kqcc objects with fresh gcc output.
            for _, flags in inputs:
                if flags[-1].endswith(".kq.c"):
                    (root / flags[-1]).unlink()
        required = REQUIRED[name]
        if name == "git":
            if not any(obj == Path("builtin/gc.o") and "-DHAVE_SYSINFO" in flags
                       for obj, flags in inputs):
                raise SystemExit("Git build did not enable sysinfo for builtin/gc.c")
            required = required.union(str(obj) for obj, _ in inputs)
        missing = required.difference(map(str, built))
        if missing:
            raise SystemExit(f"missing kqcc objects: {', '.join(sorted(missing))}")
        exe.unlink()
        if name == "git":
            link_git(root, args[:-1], kqcc, built)
        else:
            make(root, *args)
        for obj in built:
            if (root / obj).with_suffix(".o.argv").exists():
                raise SystemExit(f"gcc recompiled {obj} during linking")
        actual = smoke(exe)
        if actual != expected:
            raise SystemExit(f"{name}: expected {expected!r}, got {actual!r}")
        print(f"  smoke tests matched gcc ({len(inputs) - len(built)} C files used gcc)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("git", type=Path)
    parser.add_argument("redis", type=Path)
    parser.add_argument("busybox", type=Path)
    parser.add_argument("--kqcc", type=Path, default=REPO / "target/release/kqcc")
    parser.add_argument("-j", type=int, default=8)
    args = parser.parse_args()
    if args.j < 1:
        parser.error("-j must be positive")
    require_sources(args.git, "git.c", "git-compat-util.h")
    require_sources(args.redis, "src/server.c")
    require_sources(args.busybox, "applets/applets.c")
    for name, src in [("git", args.git), ("redis-server", args.redis), ("busybox", args.busybox)]:
        check(name, src, args.j, args.kqcc.resolve())


if __name__ == "__main__":
    main()
