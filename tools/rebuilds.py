"""Measure serial compiler invocations on configured large-program trees."""

import os
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from contextlib import contextmanager, nullcontext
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


def build(kqcc, sources, output, cache=None, *, stats=False):
    elapsed = peak = reused = 0
    flags = ["--incremental", cache] if cache else []
    if stats:
        flags.append("--stats")
    objects = {}
    for directory, obj, args in sources:
        output.unlink(missing_ok=True)
        command = [kqcc, *flags, "-c", *args, "-o", output]
        start = time.perf_counter_ns()
        result = subprocess.run(command, cwd=directory, capture_output=True, text=True)
        elapsed += time.perf_counter_ns() - start
        if result.returncode:
            raise SystemExit(f"{obj}: {result.stderr}")
        if stats:
            rss = re.search(r"peak RSS:\s+(\d+) kB", result.stderr)
            peak = max(peak, int(rss[1]))
            reused += int(re.search(r"functions reused: (\d+)", result.stderr)[1])
        objects[directory / obj] = output.read_bytes()
    return objects, elapsed / 1e9, peak / 1024, reused


def measure(name, root, kqcc, sources):
    rounds = 8
    edits = dict(zip(("source edit", "header edit"), EDITS[name]))
    labels = ["clean", "populate cache", "unchanged", *edits]
    samples = {label: [] for label in labels}
    baseline = {directory / obj: (directory / obj).read_bytes() for directory, obj, _ in sources}
    references = {}
    with tempfile.TemporaryDirectory(prefix="kqcc-measure-") as work:
        output = Path(work) / "test.o"
        cache = Path(work) / "cache"
        snapshot = Path(work) / "warm"

        def run(label, *, stats=False):
            # Never let one edit or a cache write affect another sample.
            if cache.exists():
                shutil.rmtree(cache)
            if label not in ("clean", "populate cache"):
                shutil.copytree(snapshot, cache)
            change = nullcontext()
            if label in edits:
                file, old, new = edits[label]
                change = edited(root / file, old, new)
            with change:
                if label in edits and label not in references:
                    reference, *_ = build(kqcc, sources, output)
                    changed = sum(data != baseline[path] for path, data in reference.items())
                    if ((label == "source edit" and changed != 1)
                            or (label == "header edit" and changed < 2)):
                        raise SystemExit(f"{file}: unexpected number of changed objects: {changed}")
                    print(f"    {file}: {changed} changed objects", flush=True)
                    references[label] = reference
                objects, seconds, mib, reused = build(
                    kqcc, sources, output, None if label == "clean" else cache, stats=stats)
            expected = references.get(label, baseline)
            for path, data in objects.items():
                if not data or data != expected[path]:
                    raise SystemExit(f"{name} {label}: {path} differs from clean build")
            if stats:
                size = sum(p.stat().st_size for p in cache.rglob("*") if p.is_file())
                print(f"  {label:18} {mib:8.2f} {size:14} {reused:10}", flush=True)
            return seconds

        print(f"  {len(sources)} serial compilations per build, 1 warm-up, {rounds} timed rounds",
              flush=True)
        for label in labels:
            run(label)
            if label == "populate cache":
                cache.rename(snapshot)

        order = labels
        for i in range(rounds):
            for label in order:
                samples[label].append(run(label))
            print(f"  finished timed round {i + 1}/{rounds}", flush=True)
            order = order[1:] + order[:1]

        print("  build                median s      min s      max s")
        for label, times in samples.items():
            print(f"  {label:18} {statistics.median(times):10.3f} {min(times):10.3f}"
                  f" {max(times):10.3f}")
        print("  separate --stats pass (peak RSS per process)")
        print("  build               RSS MiB    cache bytes     reused")
        for label in labels:
            run(label, stats=True)
