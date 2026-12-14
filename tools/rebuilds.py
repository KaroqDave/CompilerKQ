"""Measure serial compiler invocations on configured large-program trees."""

import os
import re
import subprocess
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

# Use actual function bodies or macro replacements so stale code is visible
# in the object comparison. All edits happen in large_programs' private copy.
EDITS = {
    "git": [
        ("git.c", b"unknown option: %s", b"unrecognized option: %s"),
        ("git-compat-util.h", b"int is_xplatform_dir_sep(int c)\n{",
         b"int is_xplatform_dir_sep(int c)\n{\n\tif (!c) return 0;"),
    ],
    "redis-server": [
        ("server.c", b"Unknown string encoding", b"Unexpected string encoding"),
        ("server.h", b"PROTO_REPLY_CHUNK_BYTES (16*1024)", b"PROTO_REPLY_CHUNK_BYTES (32*1024)"),
    ],
    "busybox": [
        ("shell/ash.c", b'ash_msg_and_raise_error("syntax error: %s", msg)',
         b'ash_msg_and_raise_error("syntax error in shell: %s", msg)'),
        ("include/libbb.h", b"return b <= 'f' - 'a';", b"return b < 6;"),
    ],
}


@contextmanager
def edited(path, old, new):
    # Restore timestamps too. A newer header would make the reference
    # makefile rebuild the objects during Git's archive step.
    stat = path.stat()
    original = path.read_bytes()
    if original.count(old) != 1:
        raise SystemExit(f"expected exactly one occurrence of {old!r} in {path}")
    try:
        path.write_bytes(original.replace(old, new))
        yield
    finally:
        path.write_bytes(original)
        os.utime(path, ns=(stat.st_atime_ns, stat.st_mtime_ns))


def build(kqcc, sources, output, cache=None):
    elapsed = peak = reused = 0
    flags = ["--incremental", cache] if cache else []
    objects = {}
    for directory, obj, args in sources:
        output.unlink(missing_ok=True)
        start = time.perf_counter_ns()
        result = subprocess.run([kqcc, "--stats", *flags, "-c", *args, "-o", output],
                                cwd=directory, capture_output=True, text=True)
        elapsed += time.perf_counter_ns() - start
        if result.returncode:
            raise SystemExit(f"{obj}: {result.stderr}")
        rss = re.search(r"peak RSS:\s+(\d+) kB", result.stderr)
        peak = max(peak, int(rss[1]))
        reused += int(re.search(r"functions reused: (\d+)", result.stderr)[1])
        objects[directory / obj] = output.read_bytes()
    return objects, elapsed / 1e9, peak / 1024, reused


def measure(name, root, kqcc, sources):
    with tempfile.TemporaryDirectory(prefix="kqcc-measure-") as work:
        output = Path(work) / "test.o"
        cache = Path(work) / "cache"

        def run(label, expected=None, incremental=True):
            objects, seconds, mib, reused = build(kqcc, sources, output,
                                                   cache if incremental else None)
            for path, data in objects.items():
                reference = expected[path] if expected is not None else path.read_bytes()
                if not data or data != reference:
                    raise SystemExit(f"{name} {label}: {path} differs from clean build")
            print(f"  {label:18} {seconds:7.3f} s  {mib:6.2f} MiB  {reused} functions reused",
                  flush=True)
            return objects

        print(f"  measuring {len(sources)} serial compilations per build", flush=True)
        baseline = run("clean", incremental=False)
        run("populate cache", baseline)
        run("unchanged", baseline)
        for label, (file, old, new) in zip(("source", "header"), EDITS[name]):
            with edited(root / file, old, new):
                reference, *_ = build(kqcc, sources, output)
                changed = sum(data != baseline[path] for path, data in reference.items())
                if (label == "source" and changed != 1) or (label == "header" and changed < 2):
                    raise SystemExit(f"{file}: unexpected number of changed objects: {changed}")
                run(label + " edit", reference)
                print(f"    {file}: {changed} changed objects", flush=True)
            if label == "source":
                # Both experiments must start with the original inputs cached.
                build(kqcc, [s for s in sources if s[0] / s[1] == (root / file).with_suffix(".o")],
                      output, cache)
