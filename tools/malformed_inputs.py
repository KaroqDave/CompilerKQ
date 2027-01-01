#!/usr/bin/env python3
"""Checks that kqcc never crashes, whatever it is given.

Feeds kqcc thousands of inputs that are mostly not valid C: the test programs
with pieces deleted, inserted or overwritten, random sequences of tokens, and
random bytes. Each time kqcc must exit with status 0 (it compiled) or 1 (it
reported an error). A panic, a signal or a hang is a bug; the input is kept.

    tools/malformed_inputs.py
    tools/malformed_inputs.py --seed 3 --count 20000
    tools/malformed_inputs.py --kqcc target/debug/kqcc

The debug build is worth a run of its own: it checks for integer overflow and
has assertions that the release build leaves out.

When kqcc learns new syntax, add its tokens to TOKENS.
"""

import argparse
import glob
import os
import random
import shutil
import subprocess
import sys
import tempfile

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

TOKENS = [
    b"int", b"return", b"void", b"main", b"if", b"else", b"while", b"do", b"for", b"break",
    b"continue", b"char", b"struct", b"switch", b"x", b"a", b"_a1", b"helper(",
    b"case", b"default", b"goto", b"label:", b"typedef", b"enum", b"union", b"unsigned",
    b"enum E { LOW, HIGH = 1u << 31 };", b"1 << 31", b"0xffffffffu", b"~0ULL, NEXT",
    b"#include <sys/epoll.h>\n", b"EPOLLET",
    b"long", b"short", b"signed", b"float", b"double", b"0x1.fp-2", b".5f", b"1e+", b"1ULL",
    b"long double", b"0x1.0000000000000002p0L", b"1e4932L", b".5l", b"1.0LL",
    b"va_arg(ap, long double)", b"long double x = 1.0L;", b"LDBL_EPSILON",
    b"sizeof", b"_Alignof", b"_Static_assert", b"_Generic", b"_Bool", b"static", b"const",
    b"const int *const volatile", b"int *restrict *const p;", b"int a[const restrict 2]", b"const Row",
    b"struct S { const int n; } const;", b"(const int[2]){0}", b"int restrict", b"*(const int *)",
    b"_Noreturn", b"noreturn void done(void);", b"#include <stdnoreturn.h>",
    b"restrict", b"register", b"volatile", b"inline", b"auto", b"(*f)(int)", b": 3", b"[1] =",
    b"__builtin_va_list", b"__builtin_va_start(", b"__builtin_va_arg(", b"__builtin_va_copy(",
    b"__builtin_va_end(", b"__builtin_offsetof(", b"#include <stdarg.h>", b"(int[]){1,2}",
    b"__atomic_load_n(", b"__atomic_store_n(", b"__atomic_fetch_add(", b"__atomic_add_fetch(",
    b"__atomic_sub_fetch(", b"__ATOMIC_RELAXED", b"__ATOMIC_SEQ_CST", b"_Atomic", b"_Atomic(int)", b"_Atomic(",
    b"_Atomic int n;", b"n += 2", b"int *_Atomic p", b"__auto_type x = 1;", b"__auto_type", b"__extension__",
    b"__builtin_mul_overflow(", b"__builtin_popcountl(", b"__builtin_ffs(", b"__builtin_constant_p(",
    b"__builtin_choose_expr(1, ", b"__builtin_types_compatible_p(int, long)", b"__builtin_expect(",
    b"__builtin_unreachable()", b"__builtin_frame_address(0)", b'__asm__("pause")', b"__volatile__",
    b"#include <stdatomic.h>\n", b"__thread ", b"&&out", b"\n#pragma pack(push, 1)\n", b"\n#pragma pack(pop)\n", b"enum later;", b"enum later { L };", b"case 1 ... 3:", b"[0 ... 2] = ", b"[1 ... 2].x = ", b"goto *", b"out:", b"static void *t[] = {&&out};", b"__int128 ", b"static _Thread_local int t[] = {1, 2};", b"extern __thread int t;", b"atomic_fetch_add(", b"ATOMIC_FLAG_INIT", b"({ for (;;) break; x; })",
    b"__atomic_exchange_n(", b"__atomic_compare_exchange(", b"__atomic_load(", b"__atomic_clear(",
    b"__atomic_thread_fence(5)", b"__sync_fetch_and_or(", b"__sync_synchronize()", b"__ATOMIC_ACQ_REL",
    b"__sync_bool_compare_and_swap(", b"__atomic_is_lock_free(8, 0)",
    b"(", b")", b"{", b"}", b"[", b"]", b".", b"->", b";", b",", b"?", b":",
    b"'a'", b"'\\n'", b"''", b'"abc"', b'"\\x41"', b'"\\x"', b"\\", b"\\777",
    b"__func__", b"struct S { int n; char a[]; };", b"union { int a; long b; };",
    b"int a[n];", b"int a[n][m];", b"int (*p)[n]", b"sizeof(int[n++])", b"int a[static n]",
    b"typedef int Row[n];", b"goto end; int a[n]; end:", b"int f(int n, int a[][n])", b"[*]",
    b"long tail[0];", b"struct S { char tag; int a[0]; };", b"[8 - sizeof(long)]",
    b"struct S { double d; int n; };", b"struct S f(struct S x, ...)",
    b"return (struct S){0};", b"va_arg(ap, struct S)", b"f(x).d",
    b"int f(struct S x)", b"#include <setjmp.h>", b"#include <ctype.h>", b"HUGE_VAL",
    b"struct S { int x; };", b"struct S *p;", b'char a[4] = "abc";', b"&a[0]",
    b"=", b"+", b"-", b"*", b"/", b"%", b"++", b"--", b"<<", b">>=", b"<", b"==", b"!", b"~",
    b"&&", b"||", b"&", b"|", b"^", b"+=",
    b"0", b"42", b"0x", b"09", b"1uLl", b"2147483647", b"2147483648", b"18446744073709551616",
    b"int x;", b"int x = 1;", b"x = ",
    b"#define F(x) x", b"#define", b"#undef", b"#include", b'"absent.h"', b"<stdio.h>",
    b"#define F(x, args...) args", b"args...", b"F(1)", b"L'x'", b"L'abc'", b'L"abc"', b'L"', b'u"\\x12345"', b'U"\\u03c0" "x"', b"u'a'", b"'abcd'", b"u\"a\" L\"b\"", b'int w[] = L"ab";', b", ##__VA_ARGS__", b"return (void)0;", b"int mask[];", b"__atomic_compare_exchange_n(", b"__builtin_clzll(", b"__builtin_alloca(", b"alloca", b"__builtin_bswap16(", b"__bswap_64", b"__signed__", b"typeof(", b"__typeof__", b"?:", b"({ int x; if (x)", b"int f(register int x)",
    b'__attribute__((visibility("default")))', b"__attribute__((hot, cold))", b"__attribute__((visibility(",
    b"#define __attribute__(x)\n", b"#define __attribute__(xyz)\n", b"__restrict",
    'u8"λ—水"'.encode(), b'"\\u263a"', b'u8"\\U00110000"', b'"\\uD800"', b'"\\xff"', b'"\xff"',
    b"__builtin_clzl(", b"CPU_SET(", b"({ unsigned long n = 1; n; })",
    b"__attribute__((packed))", b"int x __attribute__((packed));", b"struct __attribute__((__packed__)) X {",
    b"__attribute__((", b"__attribute__((unused, packed))", b"__aligned__(8)", b"aligned(64)", b"aligned(__alignof__(long))", b"__packed__",
    b"__attribute__((aligned(2)))", b"__attribute__((unused))", b"__attribute__((format(printf, 1, 2)))",
    b"__attribute__((format(printf, 9", b"__attribute__((noreturn))", b'printf("%*d%s', b'printf("%"', b'"%[', b"static int f(void);", b"asm volatile", b'("" ::: "memory")', b"asm",
    b"({ unsigned char tmp = 9; tmp < 32; })", b"({", b"; })", b"#include <alloca.h>\n",
    b"#define _FILE_OFFSET_BITS 64\n", b"#include <dirent.h>\n", b"#include <sys/resource.h>\n",
    b"__REDIRECT(", b"__REDIRECT_NTH(", b'__asm__("readdir64")', b"struct rlimit",
    b"#if", b"#ifdef", b"#ifndef", b"#elif", b"#else", b"#endif", b"defined", b"#error",
    b"#warning Don't", b"#pragma pack(1)", b'_Pragma("pack")', b"(void *)0", b"extern inline",
    b'\n#pragma push_macro("A")\n', b'\n#pragma pop_macro("A")\n', b"#pragma weak", b"__has_include(", b"\\ \n",
    b"#line", b"#pragma once", b"_Pragma", b"##", b"__VA_ARGS__", b"__LINE__", b"__FILE__",
    b"\\\n", b"...", b"extern", b"%:", b"F(", b"#define A B\n#define B A\n",
    b"??=", b"??/", b"??'", b"??(", b"??)", b"??!", b"??<", b"??>", b"??-",
    b"/*", b"*/", b"//", b"\n", b" ", b"#", b'"', b"'", b"\xff", b"\x00",
]  # fmt: skip


def mutated(rng, original):
    """A test program with one to four random edits."""
    data = bytearray(original)
    for _ in range(rng.randint(1, 4)):
        if not data:
            break
        at = rng.randrange(len(data))
        edit = rng.random()
        if edit < 0.3:
            del data[at : at + rng.randint(1, 5)]
        elif edit < 0.6:
            data[at:at] = rng.choice(TOKENS)
        elif edit < 0.8:
            data[at] = rng.randrange(256)
        else:
            del data[at:]
    return bytes(data)


def random_input(rng, corpus):
    kind = rng.random()
    if kind < 0.4:
        return mutated(rng, rng.choice(corpus))
    if kind < 0.9:
        return b" ".join(rng.choice(TOKENS) for _ in range(rng.randint(0, 30)))
    return bytes(rng.randrange(256) for _ in range(rng.randint(0, 64)))


def main():
    parser = argparse.ArgumentParser(description="Check that kqcc never crashes on malformed input.")
    parser.add_argument(
        "--kqcc",
        default=os.path.join(REPO, "target", "release", "kqcc"),
        help="the compiler to test (default: target/release/kqcc)",
    )
    parser.add_argument("--seed", type=int, default=0, help="seed for the inputs (default: 0)")
    parser.add_argument("--count", type=int, default=5000, help="number of inputs (default: 5000)")
    parser.add_argument(
        "--keep",
        default="kqcc-failures",
        metavar="DIR",
        help="where to keep inputs that crash kqcc (default: kqcc-failures)",
    )
    args = parser.parse_args()
    if not os.path.isfile(args.kqcc):
        parser.error(f"{args.kqcc} does not exist; build it with: cargo build --release")

    corpus = []
    for path in sorted(glob.glob(os.path.join(REPO, "tests", "*", "*.c"))):
        with open(path, "rb") as f:
            corpus.append(f.read())
    if not corpus:
        parser.error("no test programs found in tests/")

    rng = random.Random(args.seed)
    compiled = rejected = crashed = 0
    with tempfile.TemporaryDirectory(prefix="kqcc-malformed-") as work:
        source = os.path.join(work, "input.c")
        output = os.path.join(work, "output")
        for number in range(args.count):
            data = random_input(rng, corpus)
            with open(source, "wb") as f:
                f.write(data)
            try:
                # Warnings look at the program in their own way.
                flags = ["-Wall", "-Wextra"] if number % 2 else []
                result = subprocess.run(
                    [args.kqcc, *flags, source, "-o", output], capture_output=True, timeout=30
                )
                status = result.returncode
                panicked = b"panicked" in result.stderr
            except subprocess.TimeoutExpired:
                status, panicked = "no end after 30 s", False

            if status == 0 and not panicked:
                compiled += 1
            elif status == 1 and not panicked:
                rejected += 1
            else:
                crashed += 1
                os.makedirs(args.keep, exist_ok=True)
                kept = os.path.join(args.keep, f"malformed-seed{args.seed}-{number}.c")
                shutil.copy(source, kept)
                print(f"input {number}: kqcc ended with {status}; input kept as {kept}")

    print(f"{rejected} rejected, {compiled} compiled, {crashed} crashed")
    return 1 if crashed else 0


if __name__ == "__main__":
    sys.exit(main())
