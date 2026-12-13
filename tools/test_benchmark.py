#!/usr/bin/env python3
"""Check the benchmark without depending on the machine's speed."""

import io
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import benchmark
import real_programs


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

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
