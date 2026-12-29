#!/usr/bin/env python3
"""Build and compare the upstream zlib and bzip2 test programs."""

import argparse
import subprocess
import tempfile
from pathlib import Path

ZLIB = ("adler32 compress crc32 deflate gzclose gzlib gzread gzwrite inflate "
        "infback inftrees inffast trees uncompr zutil test/example")
BZIP2 = "blocksort huffman crctable randtable compress decompress bzlib bzip2"


def build(compiler, root, names, define, output):
    sources = [name + ".c" for name in names.split()]
    command = [compiler, "-O0", "-std=c11", "-I.", "-D_DEFAULT_SOURCE", define,
               *sources, "-o", output]
    subprocess.run(command, cwd=root, check=True, timeout=120)


def run(program, *flags, data=b""):
    result = subprocess.run([program, *flags], cwd=program.parent, input=data,
                            capture_output=True, timeout=30)
    if result.returncode:
        raise SystemExit(f"{program} {flags} failed: {result.stderr!r}")
    return result.stdout, result.stderr


def check(work, kqcc, zlib, bzip2):
    reference = None
    for name, compiler in [("gcc", "gcc"), ("kqcc", kqcc)]:
        directory = work / name
        directory.mkdir()
        example = directory / "example"
        build(compiler, zlib, ZLIB, "-DHAVE_UNISTD_H", example)
        report = run(example)
        if b"inflate with dictionary" not in report[0] or reference not in (None, report):
            raise SystemExit(f"{name}: zlib example failed or output differs")
        reference = report
        print(f"{name}: zlib example passed")

        tool = directory / "bzip2"
        build(compiler, bzip2, BZIP2, "-D_FILE_OFFSET_BITS=64", tool)
        for i in (1, 2, 3):
            plain = (bzip2 / f"sample{i}.ref").read_bytes()
            compressed = (bzip2 / f"sample{i}.bz2").read_bytes()
            if run(tool, f"-{i}", data=plain) != (compressed, b""):
                raise SystemExit(f"{name}: sample{i} compression differs")
            if run(tool, "-ds" if i == 3 else "-d", data=compressed) != (plain, b""):
                raise SystemExit(f"{name}: sample{i} decompression differs")
        print(f"{name}: bzip2 samples 1–3 passed in both directions")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zlib", type=Path)
    parser.add_argument("bzip2", type=Path)
    parser.add_argument("--kqcc", type=Path,
                        default=Path(__file__).resolve().parents[1] / "target/release/kqcc")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="kqcc-compression-") as tmp:
        check(Path(tmp).resolve(), args.kqcc.resolve(), args.zlib, args.bzip2)
