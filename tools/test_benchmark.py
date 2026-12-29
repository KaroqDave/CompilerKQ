#!/usr/bin/env python3
"""Check the benchmark without depending on the machine's speed."""

import io
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import benchmark
import profile_stdio
import real_programs
import rebuilds


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_edits_restore_source_and_timestamp_on_error(self):
        path = self.root / "shared.h"
        path.write_bytes(b"#define VALUE 42\n")
        stamp = path.stat().st_mtime_ns
        with self.assertRaises(RuntimeError):
            with rebuilds.edited(path, b"42", b"1"):
                self.assertEqual(path.read_bytes(), b"#define VALUE 1\n")
                raise RuntimeError("interrupted build")
        self.assertEqual(path.read_bytes(), b"#define VALUE 42\n")
        self.assertEqual(path.stat().st_mtime_ns, stamp)

    def test_stale_rebuild(self):
        obj = self.root / "git.o"
        obj.write_bytes(b"clean")

        def stale(kqcc, sources, output, cache=None, **kwargs):
            if cache and cache.exists():
                return {obj: b"stale"}, 1, 2, 0
            if cache:
                cache.mkdir()
            return {obj: b"clean"}, 1, 2, 0

        with patch.object(rebuilds, "build", stale), redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(SystemExit, "unchanged.*differs from clean"):
                rebuilds.measure("git", self.root, "kqcc", [(self.root, obj.name, [])])

    def test_rebuild_rejects_lost_warning_without_stats(self):
        obj = self.root / "git.o"
        obj.write_bytes(b"clean")

        def missing_warning(kqcc, sources, output, cache=None, *, diagnostics, **kwargs):
            self.assertFalse(kwargs["stats"])
            diagnostics[obj] = "" if cache else "input.c:1: warning: example\n"
            return {obj: b"clean"}, 1, 0, 0

        with patch.object(rebuilds, "build", missing_warning), redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(SystemExit, "populate cache.*diagnostics differ"):
                rebuilds.measure("git", self.root, "kqcc", [(self.root, obj.name, [])])

    def test_rebuild_rounds(self):
        for file, old, _ in rebuilds.EDITS["git"]:
            (self.root / file).write_bytes(old)
        sources = [(self.root, Path(name), []) for name in ("git.o", "other.o")]
        for directory, obj, _ in sources:
            (directory / obj).write_bytes(b"original")
        calls = []

        def simulate(kqcc, inputs, output, cache=None, *, stats=False, totals=None,
                     diagnostics=None, trace=None):
            objects = {d / obj: b"original" for d, obj, _ in inputs}
            if cache is None:
                label = "clean"
            elif not cache.exists():
                label = "populate cache"
                cache.mkdir()
                (cache / "entry").write_bytes(b"warm")
            else:
                self.assertEqual((cache / "entry").read_bytes(), b"warm")
                (cache / "entry").write_bytes(b"changed")
                label = "unchanged"
            for kind, (file, _, new) in zip(("source edit", "header edit"), rebuilds.EDITS["git"]):
                if (self.root / file).read_bytes() == new:
                    for path in objects:
                        if kind == "header edit" or path.name == "git.o":
                            objects[path] = new
                    if cache is None:  # Untimed clean reference for this edit.
                        return objects, 99, 0, 0
                    label = kind
            if totals is not None:
                totals["functions reused"] = 3
            if trace is not None:
                for path, data in objects.items():
                    status = "unchanged" if data == b"original" else "changed"
                    if label == "populate cache":
                        status = "new"
                    trace[path] = [f"ripple: input.c output={status} parsed=[a,b] generated=[b]"]
            calls.append((label, stats))
            return objects, (len(calls) - 1) // 5, 2, 3

        output = io.StringIO()
        with patch.object(rebuilds, "build", simulate), redirect_stdout(output):
            rebuilds.measure("git", self.root, "kqcc", sources)
        labels = ["clean", "populate cache", "unchanged", "source edit", "header edit"]
        expected = [(label, False) for label in labels]
        for i in range(8):
            expected.extend((labels[(i + j) % 5], False) for j in range(5))
        self.assertEqual(calls, expected + [(label, True) for label in labels])
        rows = [line.split() for line in output.getvalue().splitlines()]
        self.assertIn(["clean", "4.500", "1.000", "8.000"], rows)
        self.assertIn(["unchanged", "2.00", "7", "3"], rows)

        calls.clear()
        output = io.StringIO()
        with patch.object(rebuilds, "build", simulate), redirect_stdout(output):
            rebuilds.measure("git", self.root, "kqcc", sources, profile=True)
        self.assertEqual(calls, [(label, True) for label in labels])
        self.assertIn("functions reused", output.getvalue())

        with patch.object(rebuilds, "build", simulate), redirect_stdout(output):
            rebuilds.measure("git", self.root, "kqcc", sources, profile=True, ripple=True)
        self.assertIn("Ripple header edit: 4 parsed, 2 generated, 2 changed", output.getvalue())

    def test_cache_profile_sums_substages_and_counts(self):
        report = ("warning: functions reused: 9\n  summed stage times (ms):\n"
                  "    parsing (includes on-demand lexing): 1.500\n"
                  "      function input validation: 0.250\n"
                  "  functions reused: 2\n  peak RSS: 1024 kB\n")
        totals = {}
        for _ in range(2):
            rebuilds.add_profile(totals, report)
        self.assertEqual(totals, {"  parsing (includes on-demand lexing)": 3.0,
                                  "    function input validation": 0.5,
                                  "functions reused": 4})
        with self.assertRaisesRegex(SystemExit, "incomplete"):
            rebuilds.add_profile(totals, report.replace("  functions reused: 2\n", ""))
        with self.assertRaisesRegex(SystemExit, "incomplete"):
            rebuilds.add_profile({}, report.split("  peak RSS")[0])
        with self.assertRaisesRegex(SystemExit, "missing"):
            rebuilds.add_profile(totals, "")

    def test_cache_profile_rejects_wrong_predictions(self):
        report = ("input.c:1: warning: hello\nkqcc: stats (wall 1.000 ms)\n"
                  "  summed stage times (ms):\n      function input validation: 0.250\n"
                  "  functions reused: 1\n  whole-object matches: {}\n"
                  "  whole-object mismatches: {}\n  peak RSS: 1024 kB\n")
        output = self.root / "result.o"
        messages = {}
        sources = [(self.root, Path("input.o"), ["input.c"])]

        def profile(matches, mismatches):
            result = subprocess.CompletedProcess([], 0, stderr=report.format(matches, mismatches))

            def compile_one(*args, **kwargs):
                output.write_bytes(b"object")
                return result

            with patch.object(subprocess, "run", side_effect=compile_one):
                rebuilds.build("kqcc", sources, output, self.root, stats=True, totals={},
                               diagnostics=messages)

        with self.assertRaisesRegex(SystemExit, "failed verification"):
            profile(0, 1)
        with self.assertRaisesRegex(SystemExit, "expected a whole-object"):
            profile(0, 0)
        profile(1, 0)
        self.assertEqual(messages[self.root / "input.o"], "input.c:1: warning: hello\n")

    def test_rebuild_stats_are_opt_in(self):
        def compile_one(command, **kwargs):
            command[-1].write_bytes(b"object")
            stats = "peak RSS: 2048 kB\nfunctions reused: 7" if "--stats" in command else ""
            return subprocess.CompletedProcess(command, 0, stderr=stats)

        sources = [(self.root, Path("a.o"), ["a.c"]), (self.root, Path("b.o"), ["b.c"])]
        with patch.object(subprocess, "run", side_effect=compile_one) as run:
            args = ("kqcc", sources, self.root / "test.o")
            self.assertEqual(rebuilds.build(*args)[2:], (0, 0))
            self.assertNotIn("--stats", run.call_args.args[0])
            self.assertEqual(rebuilds.build(*args, stats=True)[2:], (2, 14))

    def test_profile_sums_files_before_taking_medians(self):
        def report(value):
            return "\n".join(f"  {stage}: {value:.3f}" for stage in profile_stdio.STAGES)

        # The warm-up is excluded. File-wise medians would incorrectly sum to 3.
        times = [99, 99, 1, 10, 2, 1, 10, 1]
        reports = [subprocess.CompletedProcess([], 0, stderr=report(t)) for t in times]
        sources = [(Path(name), []) for name in ("left.c", "right.c")]
        with patch.object(subprocess, "run", side_effect=reports):
            profile = profile_stdio.profile("kqcc", sources, self.root, 3)
        self.assertEqual(profile["directives"], 11)
        with self.assertRaisesRegex(SystemExit, "missing --stats stage: directives"):
            profile_stdio.stage_totals([report(1).replace("directives:", "unknown:")])

    def test_profile_rejects_mismatched_trials(self):
        def compile_one(command, **kwargs):
            if "-c" in command:
                command[-1].write_bytes(command[0].encode())
            return subprocess.CompletedProcess(command, 0, stdout=b"", stderr=b"")

        with patch.object(subprocess, "run", side_effect=compile_one), redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(SystemExit, "trial: .*differs from kqcc"):
                profile_stdio.compare(self.root, "kqcc", [("trial", "other")], 1)

    def test_rounds(self):
        source = benchmark.REPO / "tests/run/return_42.c"
        compilers = {"gcc": ["gcc"], "kqcc": ["kqcc"]}
        output = io.StringIO()
        # Two warm-ups, then three rounds starting with alternating compilers.
        with patch.object(benchmark, "measure", side_effect=[99, 99, 5, 1, 2, 6, 40, 9]) as measure:
            with redirect_stdout(output):
                benchmark.benchmark(self.root, "test", [(source, [])], lambda builds: None,
                                    compilers, {}, 3)
        order = [next(iter(call.args[0])).parent.name for call in measure.call_args_list]
        self.assertEqual(order, ["gcc", "kqcc", "gcc", "kqcc", "kqcc", "gcc", "gcc", "kqcc"])
        self.assertEqual(output.getvalue().splitlines()[-2].split(),
                         ["gcc", "6.000", "5.000", "40.000", "3.00"])

    def test_missing_object(self):
        output = self.root / "stale.o"
        output.write_bytes(b"previous run")
        with self.assertRaisesRegex(SystemExit, "missing or empty object"):
            benchmark.measure([output], [["true"]])

    def test_partial_batch(self):
        sources = []
        for name in ("left", "right"):
            source = self.root / f"{name}.c"
            source.write_text(f"int {name};\n")
            sources.append(source)
        objects = [source.with_suffix(".o") for source in sources]
        benchmark.measure(objects, [["gcc", "-c", *sources]], self.root)
        with self.assertRaisesRegex(SystemExit, "missing or empty object: .*right.o"):
            benchmark.measure(objects, [["gcc", "-c", sources[0]]], self.root)

    def test_check_exit_and_stdout(self):
        builds = {}
        for case in ("return_42", "return_0", "printf_count"):
            work = self.root / case
            work.mkdir()
            source = benchmark.REPO / f"tests/run/{case}.c"
            obj = work / "test.o"
            benchmark.measure([obj], [["gcc", "-c", source, "-o", obj]])
            builds[case] = work
        for other in ("return_0", "printf_count"):
            with self.subTest(other=other), self.assertRaisesRegex(SystemExit, "expected"):
                benchmark.check_program({builds["return_42"]: real_programs.link,
                                         builds[other]: real_programs.link})


if __name__ == "__main__":
    unittest.main()
