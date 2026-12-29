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
import signal
from contextlib import ExitStack
import socket
import subprocess
import tempfile
import time
import zipfile
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import rebuilds
from real_programs import REPO, require_sources

TARGET_COUNTS = {"git": 406, "redis-server": 93, "busybox": 571}

BUSYBOX_CASES = [
    (0, ["--list"]),
    (0, ["ash", "-c", './busybox sort input | ./busybox tr a-z A-Z | ./busybox head -n 2']),
    (0, ["find", "tree", "-type", "f", "-name", "*.bin"]),
    (1, ["find", "missing", "-type", "f"]),
    (0, ["test", "1", "-eq", "1"]),
    (1, ["test", "1", "-eq", "2"]),
    (0, ["test", "-f", "input"]),
    (2, ["test", "bad", "-gt", "3"]),
    (0, ["ash", "-c", 'x=40; test "$x" -gt 0 && echo $((x+2))']),
    (0, ["ash", "-c", 'x=7; echo $(( (x += 3) * 4 + 2 )) $x']),
    (2, ["ash", "-c", 'echo $((1/0))']),
    (0, ["sort", "input"]),
    (0, ["sort", "-k2,2n", "keys"]),
    (1, ["sort", "-c", "input"]),
    (2, ["sort", "missing"]),
    (0, ["dd", "if=binary", "conv=swab", "status=none"]),
    (0, ["cksum", "binary"]),
    (0, ["md5sum", "binary"]),
    (0, ["sha256sum", "binary"]),
    (0, ["find", "input", "-type", "f", "-print"]),
    (0, ["unzip", "-p", "valid.zip"]),
    (1, ["unzip", "-p", "truncated.zip"]),
    (0, ["od", "-t", "fL", "extended"]),
]

# Record argv beside each object so parallel jobs never share a log. The
# projects use gcc for probes, host tools, dependency generation and linking
# too. Save Git's link order, including repeated archives.
RECORD = r"""#!/bin/sh
case " $* " in
    *" -c "*)
        prev= output= source=
        for arg do
            case "$arg" in *.c) source=$arg ;; esac
            if [ "$prev" = -o ]; then
                output=$arg
                case "$arg" in
                    *.o) printf '%s\0' "$@" > "$arg.argv" || exit 1 ;;
                esac
            fi
            prev=$arg
        done
        # The bundled makefiles also use implicit .c.o rules without -o.
        if [ -z "$output" ] && [ -n "$source" ]; then
            case "$PWD" in
                */deps/*) printf '%s\0' "$@" > "${source%.c}.o.argv" || exit 1 ;;
            esac
        fi ;;
    *" -o busybox_unstripped "*) printf '%s\0' "$@" > busybox.argv || exit 1 ;;
    *" -o redis-server "*) printf '%s\0' "$@" > redis-server.argv || exit 1 ;;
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
            prelude = f'#include "{config}"\n'
            if source == "libbb/hash_md5_sha.c":
                # BusyBox guards the prototype for this assembly routine
                # with __GNUC__, but compares its address outside the guard.
                prelude += ("struct md5_ctx_t;\n"
                            "extern void sha1_process_block64_shaNI(struct md5_ctx_t *);\n")
            (root / wrapper).write_text(prelude + f'#include "{Path(source).name}"\n')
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


REDIS_ARCHIVES = {
    "hiredis/libhiredis.a": 7,
    "lua/src/liblua.a": 35,
    "hdr_histogram/libhdrhistogram.a": 1,
    "fpconv/libfpconv.a": 1,
}


def redis_libraries(root, jobs, kqcc):
    sources = []
    for path, count in REDIS_ARCHIVES.items():
        archive = root.parent / "deps" / path
        directory = archive.parent
        members = verify_archive(directory, Path(archive.name))
        inputs = [(obj, flags) for obj, flags in commands(directory) if obj in members]
        # Redis builds Lua in GNU mode with -DLUA_ANSI. Strict mode
        # would also define it, with a different replacement list.
        if archive.name == "liblua.a":
            inputs = [(obj, ["-U__STRICT_ANSI__", *flags]) for obj, flags in inputs]
        print(f"  {archive.name}: " + " ".join(flags[-1] for _, flags in inputs))
        if len(inputs) != count or len(members) != count:
            raise SystemExit(f"unexpected archive inputs for {path}: {members}")
        built = compile_objects(directory, jobs, kqcc, inputs)
        if built != set(members):
            raise SystemExit(f"missing kqcc members of {path}: {set(members) - built}")
        sources.extend((directory, obj, flags) for obj, flags in inputs)
        archive.unlink()
        subprocess.run(["ar", "rcs", archive.name, *members], cwd=directory, check=True)
        if verify_archive(directory, Path(archive.name)) != members:
            raise SystemExit(f"changed member order in {path}")
    return sources


def verify_archive(root, archive):
    # Compare payloads in member order, including any upstream assembly.
    names = subprocess.check_output(["ar", "t", archive], cwd=root, text=True).splitlines()
    members = [archive.parent / name for name in names]
    contents = subprocess.check_output(["ar", "p", archive], cwd=root)
    if contents != b"".join((root / obj).read_bytes() for obj in members):
        raise SystemExit(f"stale archive members in {archive}")
    return members


def link_busybox(root, kqcc, built):
    argv = (root / "busybox.argv").read_bytes().decode().rstrip("\0").split("\0")
    inputs = []
    linked = set()
    for arg in argv:
        if arg.endswith(".a"):
            archive = Path(arg)
            names = subprocess.check_output(["ar", "t", archive], cwd=root, text=True).splitlines()
            members = [archive.parent / name for name in names]
            (root / archive).unlink()
            subprocess.run(["ar", "rcs", archive, *members], cwd=root, check=True)
            if verify_archive(root, archive) != members:
                raise SystemExit(f"changed member order in {archive}")
            for obj in members:
                if obj not in built and not (root / obj.with_suffix(".S")).is_file():
                    raise SystemExit(f"unexpected archive member {obj}")
            linked.update(members)
            inputs.append(arg)
        elif arg == "applets/built-in.o":
            # The only nonempty partial link contains just applets.o.
            linked.add(Path("applets/applets.o"))
            inputs.append("applets/applets.o")
        elif arg.endswith(".o"):
            if (root / arg).read_bytes() != b"!<arch>\n":
                raise SystemExit(f"unexpected BusyBox object {arg}")
        elif arg in ("-Wl,--start-group", "-Wl,--end-group") or (
                arg.startswith("-l") and arg != "-lrt"):
            inputs.append(arg)
    if missing := built - linked:
        raise SystemExit(f"missing BusyBox link inputs: {sorted(missing)}")
    if "-Wl,--start-group" not in inputs:
        raise SystemExit("missing BusyBox archive group")
    subprocess.run([kqcc, *inputs, "-o", "busybox"], cwd=root, env={"PATH": ""},
                   check=True, timeout=60)
    print("  kqcc linked BusyBox with", " ".join(a for a in inputs if a.startswith("-l")))


def link_redis(root, kqcc, built):
    argv = (root / "redis-server.argv").read_bytes().decode().rstrip("\0").split("\0")
    # glibc 2.34 provides dlopen, pthreads and clock_gettime in libc.
    inputs = [a for a in argv if a.endswith((".o", ".a")) or
              (a.startswith("-l") and a not in ("-ldl", "-lpthread", "-lrt"))]
    if ({Path(a) for a in inputs if a.endswith(".o")} != built or
            [a for a in inputs if a.endswith(".a")] != ["../deps/" + p for p in REDIS_ARCHIVES]
            or "-lm" not in inputs):
        raise SystemExit(f"unexpected Redis link command: {argv}")
    subprocess.run([kqcc, *inputs, "-o", "redis-server"], cwd=root, env={"PATH": ""},
                   check=True, timeout=60)
    print("  kqcc linked redis-server with four bundled archives and -lm")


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


def redis_command(stream, *args):
    # RESP bulk strings preserve embedded NULs and line breaks in values.
    parts = [arg if isinstance(arg, bytes) else arg.encode() for arg in args]
    stream.write(b"*%d\r\n" % len(parts) + b"".join(
        b"$%d\r\n" % len(part) + part + b"\r\n" for part in parts))
    stream.flush()
    line = stream.readline(4096)
    if not line and args[0] == "SHUTDOWN":
        return None
    if not line.endswith(b"\r\n"):
        raise SystemExit(f"Redis {args}: incomplete reply {line!r}")
    if line.startswith(b"$") and line != b"$-1\r\n":
        size = int(line[1:-2])
        if not 0 <= size <= 4096:
            raise SystemExit(f"Redis {args}: unexpected bulk size {size}")
        data = stream.read(size + 2)
        if len(data) != size + 2 or not data.endswith(b"\r\n"):
            raise SystemExit(f"Redis {args}: incomplete bulk reply")
        return data[:-2]
    return line[:-2]


def threaded_io(server, work, command):
    # Queue a whole batch before the event loop runs. Redis handles small
    # batches on the main thread even when I/O threads are enabled.
    with ExitStack() as stack:
        clients = []
        for _ in range(16):
            client = stack.enter_context(socket.socket(socket.AF_UNIX))
            client.settimeout(5)
            client.connect(str(work / "server.sock"))
            stream = stack.enter_context(client.makefile("rwb"))
            if redis_command(stream, "PING") != b"+PONG":
                raise SystemExit("Redis client connection failed")
            clients.append(stream)
        for _ in range(3):
            server.send_signal(signal.SIGSTOP)
            os.waitpid(server.pid, os.WUNTRACED)
            try:
                for stream in clients:
                    stream.write(b"PING\r\n")
                    stream.flush()
            finally:
                server.send_signal(signal.SIGCONT)
            for stream in clients:
                if stream.readline(64) != b"+PONG\r\n":
                    raise SystemExit("threaded Redis PING failed")
        stats = command("INFO", "stats")
        for op in (b"reads", b"writes"):
            if not re.search(rb"io_threaded_" + op + rb"_processed:[1-9]", stats):
                raise SystemExit(f"no threaded Redis {op!r}")


def redis_session(exe, work, populate):
    args = [exe, "--port", "0", "--unixsocket", "server.sock", "--unixsocketperm", "700",
            "--save", "", "--appendonly", "no", "--dir", ".", "--dbfilename", "dump.rdb"]
    if populate:
        args += ["--io-threads", "2", "--io-threads-do-reads", "yes"]
    log = work / "server.log"
    with log.open("wb") as output, subprocess.Popen(
            args, cwd=work, stdout=output, stderr=subprocess.STDOUT) as server:
        try:
            deadline = time.monotonic() + 15
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(5)
                while True:
                    try:
                        client.connect(str(work / "server.sock"))
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        if server.poll() is not None or time.monotonic() >= deadline:
                            raise SystemExit(f"{exe}: Redis failed to start")
                        time.sleep(0.02)

                with client.makefile("rwb") as stream:
                    def command(*args):
                        return redis_command(stream, *args)

                    ping = command("PING")
                    writes = []
                    if populate:
                        threaded_io(server, work, command)
                        writes = [
                            command("SET", "data", b"one\0two\r\nthree"),
                            command("INCRBY", "counter", "4294967297"),
                            command("HSET", "hash", "field", "café"),
                            command("RPUSH", "list", "one", "two", "three"),
                            command("ZADD", "scores", "1.25", "alice"),
                            command("EVAL", "return redis.call('set', KEYS[1], ARGV[1])",
                                    "1", "temporary", "gone"),
                            command("DEL", "temporary"),
                        ]
                    reads = [
                        ping, command("DBSIZE"), command("GET", "data"), command("GET", "counter"),
                        command("HGET", "hash", "field"), command("LINDEX", "list", "-1"),
                        command("ZSCORE", "scores", "alice"), command("GET", "temporary"),
                        command("EVAL", "return redis.call('get', KEYS[1])", "1", "data"),
                        command("EVAL", "return cjson.encode({1,bit.bxor(12,5),3})", "0"),
                        command("GET", "list"),
                    ]
                    if populate and command("SAVE") != b"+OK":
                        raise SystemExit(f"{exe}: SAVE failed")
                    if command("SHUTDOWN", "NOSAVE") is not None:
                        raise SystemExit(f"{exe}: Redis refused shutdown")
            if server.wait(timeout=10) != 0:
                raise SystemExit(f"{exe}: Redis exited with {server.returncode}")
            return writes, reads
        except BaseException:
            if server.poll() is None:
                server.kill()
            print(log.read_text(errors="replace")[-2000:])
            raise


def check_redis(reference, mixed):
    expected = None
    for writer in (reference, mixed):
        with tempfile.TemporaryDirectory(prefix="kqcc-redis-") as directory:
            work = Path(directory)
            writes, before = redis_session(writer, work, True)
            if not (work / "dump.rdb").stat().st_size:
                raise SystemExit(f"{writer}: empty RDB")
            if expected is None:
                if (before[-3:-1] != [before[2], b"[1,9,3]"] or before[:2] != [b"+PONG", b":5"] or not before[-1].startswith(b"-WRONGTYPE")
                        or any(reply.startswith(b"-") for reply in writes + before[:-1])):
                    raise SystemExit(f"unexpected gcc Redis results: {writes!r} {before!r}")
                expected = writes, before
            elif (writes, before) != expected:
                raise SystemExit(f"{writer}: expected {expected!r}, got {writes!r} {before!r}")
            for reader in (reference, mixed):
                _, after = redis_session(reader, work, False)
                if after != before:
                    raise SystemExit(f"{reader} loading {writer}'s dump: "
                                     f"expected {before!r}, got {after!r}")
    print("  Redis commands and all four RDB reloads matched gcc")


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
        (Path(work) / "busybox").symlink_to(exe)
        (Path(work) / "gzip").symlink_to(exe)
        env["PATH"] = work
        tree = Path(work) / "tree"
        tree.mkdir()
        (tree / "data.bin").write_bytes(bytes(range(256)) * 11)
        (tree / "text file").write_text("one\ntwo\n")
        (Path(work) / "input").write_bytes(b"c\na\nb\n")
        (Path(work) / "keys").write_bytes(b"pear  12\nplum 3\napple  5\n")
        # Little-endian x87 values 1 + 2^-60 and 2^12000, each padded to 16 bytes.
        (Path(work) / "extended").write_bytes(bytes.fromhex(
            "0800000000000080 ff3f 000000000000 0000000000000080 df6e 000000000000"))
        (Path(work) / "binary").write_bytes(bytes(range(256)) * 3 + b"X")
        archive = Path(work) / "valid.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
            out.writestr("payload", bytes(range(256)) * 16)
        (Path(work) / "truncated.zip").write_bytes(archive.read_bytes()[:32])
        results = []
        for status, args in BUSYBOX_CASES:
            result = subprocess.run([exe, *args], cwd=work, env=env, capture_output=True,
                                    timeout=30)
            if result.returncode != status:
                raise SystemExit(f"busybox {args}: expected exit {status}, got {result}")
            if status == 0 and args[0] != "test" and not result.stdout:
                raise SystemExit(f"busybox {args}: missing output")
            if (status == 2 or (status and args[0] != "test")) and not result.stderr:
                raise SystemExit(f"busybox {args}: missing diagnostic")
            results.append((args, result.returncode, result.stdout, result.stderr))
        # Compare extracted paths and bytes. Archive timestamps can differ.
        for args in (["tar", "-czf", "tree.tgz", "tree"], ["mkdir", "restored"],
                     ["tar", "-xzf", "tree.tgz", "-C", "restored"]):
            result = subprocess.run([exe, *args], cwd=work, env=env, capture_output=True,
                                    check=True, timeout=30)
            results.append((args, result.returncode, result.stdout, result.stderr))
        def files(directory):
            return {p.relative_to(directory): p.read_bytes()
                    for p in directory.rglob("*") if p.is_file()}
        restored = files(Path(work) / "restored" / "tree")
        if restored != files(tree):
            raise SystemExit(f"{exe}: archive round trip failed")
        results.append(restored)
        return results


def check(name, src, jobs, kqcc, measure=False, profile=False, ripple=False):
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

        libraries = redis_libraries(root, jobs, kqcc) if name == "redis-server" else []
        built = compile_objects(root, jobs, kqcc, inputs)
        if (measure or profile) and len(built) == len(inputs):
            sources = [(root, obj, flags) for obj, flags in inputs]
            rebuilds.measure(name, root, kqcc, sources + libraries, profile=profile, ripple=ripple)
        if name == "busybox":
            # Kbuild scans *.c when deciding whether to regenerate autoconf.h.
            # Leaving our wrappers there would rebuild applet tables and
            # replace some of the kqcc objects with fresh gcc output.
            for _, flags in inputs:
                if flags[-1].endswith(".kq.c"):
                    (root / flags[-1]).unlink()
        if len(inputs) != TARGET_COUNTS[name]:
            raise SystemExit(f"{name}: unexpected source count {len(inputs)}")
        required = {str(obj) for obj, _ in inputs}
        if name == "git":
            if not any(obj == Path("builtin/gc.o") and "-DHAVE_SYSINFO" in flags
                       for obj, flags in inputs):
                raise SystemExit("Git build did not enable sysinfo for builtin/gc.c")
        if name == "redis-server":
            for obj in (exe, root / "networking.o"):
                symbols = subprocess.check_output(["nm", "-S", obj], text=True)
                entry = next(line.split() for line in symbols.splitlines()
                             if line.endswith(" io_threads_pending"))
                if int(entry[0], 16) % 64 or int(entry[1], 16) != 128 * 64:
                    raise SystemExit(f"unexpected io_threads_pending in {obj}: {entry}")
        missing = required.difference(map(str, built))
        if missing:
            raise SystemExit(f"missing kqcc objects: {', '.join(sorted(missing))}")
        if name == "redis-server":
            reference = Path(work) / "redis-gcc"
            shutil.copy(exe, reference)
        exe.unlink()
        if name == "git":
            link_git(root, args[:-1], kqcc, built)
        elif name == "redis-server":
            link_redis(root, kqcc, built)
        else:
            link_busybox(root, kqcc, built)
        for obj in built:
            if (root / obj).with_suffix(".o.argv").exists():
                raise SystemExit(f"gcc recompiled {obj} during linking")
        if name == "redis-server":
            check_redis(reference, exe)
        if name == "busybox":
            print(f"  verified {len(built)} C link inputs and {len(expected[0][2].splitlines())} applets")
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
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--measure", action="store_true",
                      help="compare five serial builds (one warm-up, eight timed rounds, "
                           "then a separate --stats pass)")
    mode.add_argument("--profile-cache", action="store_true",
                      help="sum stages and cache misses for each of the five builds with --stats")
    mode.add_argument("--profile-ripple", action="store_true",
                      help="profile the cache with --ripple and check reported object changes")
    parser.add_argument("-j", type=int, default=8)
    args = parser.parse_args()
    if args.j < 1:
        parser.error("-j must be positive")
    require_sources(args.git, "git.c", "git-compat-util.h")
    require_sources(args.redis, "src/server.c")
    require_sources(args.busybox, "applets/applets.c")
    for name, src in [("git", args.git), ("redis-server", args.redis), ("busybox", args.busybox)]:
        check(name, src, args.j, args.kqcc.resolve(), args.measure,
              args.profile_cache or args.profile_ripple, args.profile_ripple)


if __name__ == "__main__":
    main()
