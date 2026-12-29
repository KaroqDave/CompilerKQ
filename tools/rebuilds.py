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


def add_profile(totals, report):
    # Skip diagnostics preceding the report. Preserve indentation so the
    # table distinguishes subtotals from separate stages.
    _, marker, body = report.rpartition("  summed stage times (ms):\n")
    if not marker:
        raise SystemExit("missing --stats report")
    fields = {}
    for line in body.splitlines():
        label, _, value = line.partition(": ")
        if label == "  peak RSS":
            break
        fields[label[2:]] = float(value) if "." in value else int(value)
    else:
        raise SystemExit("incomplete --stats report")
    if "    function input validation" not in fields or (totals and totals.keys() != fields.keys()):
        raise SystemExit("incomplete or incompatible --stats report")
    for label, value in fields.items():
        totals[label] = totals.get(label, 0) + value
    return fields


def print_profiles(profiles):
    print("  summed --stats times (ms) and counts per build")
    print(" " * 40 + "".join(f"{label:>16}" for label in profiles))
    for field in next(iter(profiles.values())):
        values = [row[field] for row in profiles.values()]
        print(f"{field:40}" + "".join(f"{v:16.3f}" if isinstance(v, float) else f"{v:16}"
                                     for v in values))


def build(kqcc, sources, output, cache=None, *, stats=False, totals=None, diagnostics=None, trace=None):
    elapsed = peak = reused = 0
    flags = ["--incremental", cache] if cache else []
    if trace is not None:
        flags.append("--ripple")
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
        if trace is not None:
            lines = result.stderr.splitlines(keepends=True)
            trace[directory / obj] = [line for line in lines if line.startswith("ripple: ")]
            result.stderr = "".join(line for line in lines if not line.startswith("ripple: "))
        if diagnostics is not None:
            diagnostics[directory / obj] = (result.stderr.rpartition("kqcc: stats (wall ")[0]
                                            if stats else result.stderr)
        if stats:
            if totals is not None:
                fields = add_profile(totals, result.stderr)
                if cache:
                    if fields.get("whole-object mismatches"):
                        raise SystemExit(f"{obj}: predicted whole-object match failed verification")
                    decisions = ("matches", "misses", "time-dependent")
                    if sum(fields.get(f"whole-object {key}", 0) for key in decisions) != 1:
                        raise SystemExit(f"{obj}: expected a whole-object reuse decision")
            rss = re.search(r"peak RSS:\s+(\d+) kB", result.stderr)
            peak = max(peak, int(rss[1]))
            reused += int(re.search(r"functions reused: (\d+)", result.stderr)[1])
        objects[directory / obj] = output.read_bytes()
    return objects, elapsed / 1e9, peak / 1024, reused


def measure(name, root, kqcc, sources, *, profile=False, ripple=False):
    rounds = 8
    edits = dict(zip(("source edit", "header edit"), EDITS[name]))
    labels = ["clean", "populate cache", "unchanged", *edits]
    samples = {label: [] for label in labels}
    profiles = {label: {} for label in labels}
    baseline = {directory / obj: (directory / obj).read_bytes() for directory, obj, _ in sources}
    references = {}
    clean_diagnostics = {}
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
                    clean_diagnostics[label] = {}
                    reference, *_ = build(kqcc, sources, output, diagnostics=clean_diagnostics[label])
                    changed = sum(data != baseline[path] for path, data in reference.items())
                    if ((label == "source edit" and changed != 1)
                            or (label == "header edit" and changed < 2)):
                        raise SystemExit(f"{file}: unexpected number of changed objects: {changed}")
                    print(f"    {file}: {changed} changed objects", flush=True)
                    references[label] = reference
                diagnostics = {}
                trace = {} if ripple and label != "clean" else None
                objects, seconds, mib, reused = build(
                    kqcc, sources, output, None if label == "clean" else cache, stats=stats,
                    totals=profiles[label] if profile else None, diagnostics=diagnostics, trace=trace)
            if trace is not None:
                parsed = generated = changed = macros = 0
                for path, lines in trace.items():
                    status = "changed" if objects[path] != baseline[path] else "unchanged"
                    if label == "populate cache":
                        status = "new"
                    match = lines and re.search(
                        rf" output={status} parsed=\[(.*?)\] generated=\[(.*?)\]", lines[0])
                    if not match:
                        raise SystemExit(f"{path}: expected {status} in Ripple report")
                    parsed += len(list(filter(None, match[1].split(","))))
                    generated += len(list(filter(None, match[2].split(","))))
                    changed += status == "changed"
                    macros += sum(" macro PROTO_REPLY_CHUNK_BYTES -> " in line for line in lines)
                if name == "redis-server" and label == "header edit" and not macros:
                    raise SystemExit("missing Redis macro dependency in Ripple report")
                print(f"    Ripple {label}: {parsed} parsed, {generated} generated, "
                      f"{changed} changed, {macros} Redis macro reports", flush=True)
            # Compare messages outside the timer, including the timed rounds.
            # Keep the first clean reference even when later rounds rotate.
            if label == "clean":
                clean_diagnostics.setdefault(label, diagnostics)
            expected_messages = clean_diagnostics.get(label, clean_diagnostics["clean"])
            if diagnostics != expected_messages:
                for path in diagnostics.keys() | expected_messages.keys():
                    if diagnostics.get(path) != expected_messages.get(path):
                        raise SystemExit(f"{name} {label}: {path} diagnostics differ from clean build")
            expected = references.get(label, baseline)
            for path, data in objects.items():
                if not data or data != expected[path]:
                    raise SystemExit(f"{name} {label}: {path} differs from clean build")
            if stats:
                size = sum(p.stat().st_size for p in cache.rglob("*") if p.is_file())
                print(f"  {label:18} {mib:8.2f} {size:14} {reused:10}", flush=True)
            return seconds

        if profile:
            print(f"  {len(sources)} serial compilations per build, one --stats pass")
            print("  build               RSS MiB    cache bytes     reused")
            for label in labels:
                run(label, stats=True)
                if label == "populate cache":
                    cache.rename(snapshot)
            print_profiles(profiles)
            return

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
