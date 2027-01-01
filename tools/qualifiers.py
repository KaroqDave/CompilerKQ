#!/usr/bin/env python3
"""Compares how kqcc, gcc and clang treat const, volatile and restrict.

Each case is a small C file built from a random type. It writes through an
lvalue, declares a name twice, selects with _Generic, or converts, compares
or combines pointers that differ in their qualifiers. kqcc must accept or
reject it like `gcc -std=c11`.

    tools/qualifiers.py
    tools/qualifiers.py --seed 7 --count 5000
    tools/qualifiers.py --clang /path/to/clang
    tools/qualifiers.py --emit 42               # print case 42

Where clang is available and disagrees with gcc, either answer will do. The
two differ on pointers to arrays, qualified function results and nested
records, for example. Cases that fail are kept in `kqcc-failures/`.
"""

import argparse
import os
import random
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

PRELUDE = """\
typedef const int CI;
typedef int *PI;
typedef int AI[2];
typedef int *const CPI;
struct S { int m; const int c; int a[2]; const int ca[2]; int *p; const int *pc; struct { int deep; } const in; };
struct T { int m; int a[2]; volatile int v; int *p; struct { int m; } in[2]; union { int u; float f; }; };
struct R { struct S s[2]; int m; };
union U { int m; float f; };
union V { const int c; int m; };
"""

# The members of each record with their types, to extend an lvalue.
INT = ("base", "int", ())
MEMBERS = {
    "struct S": {"m": INT, "c": INT, "a": ("array", INT, 2), "ca": ("array", INT, 2),
                 "p": ("pointer", INT, ()), "pc": ("pointer", INT, ()),
                 "in": ("base", "struct { int deep; }", ())},
    "struct { int deep; }": {"deep": INT},
    "struct T": {"m": INT, "a": ("array", INT, 2), "v": INT, "p": ("pointer", INT, ()),
                 "in": ("array", ("base", "struct { int m; }", ()), 2), "u": INT},
    "struct { int m; }": {"m": INT},
    "struct R": {"s": ("array", ("base", "struct S", ()), 2), "m": INT},
    "union U": {"m": INT},
    "union V": {"c": INT, "m": INT},
}  # fmt: skip

ALIASES = {"CI": INT, "PI": ("pointer", INT, ()), "AI": ("array", INT, 2),
           "CPI": ("pointer", INT, ())}  # fmt: skip


def qualifiers(rng, restrict=False):
    """Often none, and seldom restrict where it is not allowed."""
    names = ["const", "const", "volatile"]
    if restrict or rng.random() < 0.02:
        names.append("restrict")
    return tuple(rng.sample(names, rng.choice([0, 0, 0, 1, 1, 1, 2])))


def random_type(rng, depth, void=False):
    """A type as nested tuples. The tags are base, pointer, array and function."""
    kind = rng.random()
    if depth == 0 or kind < 0.25:
        names = ["int", "int", "char", "double", "unsigned long", "_Bool", *MEMBERS, *ALIASES]
        names = [name for name in names if "{" not in name] + ["void"] * void
        return ("base", rng.choice(names), qualifiers(rng))
    if kind < 0.75:
        return ("pointer", random_type(rng, depth - 1, True), qualifiers(rng, True))
    if kind < 0.93:
        return ("array", random_type(rng, depth - 1), rng.randint(1, 3))
    target = ("function", random_scalar(rng), [random_scalar(rng) for _ in range(rng.randint(0, 2))])
    return ("pointer", target, qualifiers(rng))


def random_scalar(rng):
    if rng.random() < 0.5:
        return ("base", rng.choice(["int", "double", "CI"]), qualifiers(rng))
    return ("pointer", random_type(rng, 1, True), qualifiers(rng, True))


def requalified(rng, ty, chance=0.3):
    """The same type with some of its qualifiers changed."""
    def quals(old, restrict):
        return qualifiers(rng, restrict) if rng.random() < chance else old

    tag = ty[0]
    if tag == "base":
        return ("base", ty[1], quals(ty[2], False))
    if tag == "pointer":
        return ("pointer", requalified(rng, ty[1], chance), quals(ty[2], ty[1][0] != "function"))
    if tag == "array":
        return ("array", requalified(rng, ty[1], chance), ty[2])
    return ("function", requalified(rng, ty[1], chance), [requalified(rng, p, chance) for p in ty[2]])


def declare(ty, name=""):
    """Write a declaration, or a type name if there is no name."""
    tag = ty[0]
    if tag == "base":
        return " ".join((*ty[2], ty[1], name)).strip()
    if tag == "pointer":
        name = "*" + " ".join((*ty[2], name))
        if ty[1][0] in ("array", "function"):
            name = f"({name})"
        return declare(ty[1], name)
    if tag == "array":
        return declare(ty[1], f"{name}[{ty[2]}]")
    params = ", ".join(declare(p) for p in ty[2]) or "void"
    return declare(ty[1], f"{name}({params})")


def lvalue(rng, expr, ty):
    """Follow pointers, elements and members for a few steps."""
    for _ in range(rng.randint(0, 5)):
        if ty[0] == "base" and ty[1] in ALIASES:
            ty = ALIASES[ty[1]]
        if rng.random() < 0.1:
            expr = rng.choice([f"(*&{expr})", f"_Generic(0, int: {expr})", f"(&{expr})[0]"])
        elif ty[0] == "pointer" and ty[1][0] != "function" and ty[1][1] != "void":
            members = MEMBERS.get(ty[1][1]) if ty[1][0] == "base" else None
            if members and rng.random() < 0.6:
                name, ty = rng.choice(list(members.items()))
                expr = f"{expr}->{name}"
                continue
            expr = rng.choice([f"(*{expr})", f"{expr}[0]", f"(*({expr} + 1))", f"0[{expr}]"])
            ty = ty[1]
        elif ty[0] == "array":
            expr = rng.choice([f"{expr}[0]", f"(*{expr})"])
            ty = ty[1]
        elif ty[0] == "base" and ty[1] in MEMBERS:
            name, ty = rng.choice(list(MEMBERS[ty[1]].items()))
            expr = f"{expr}.{name}"
    return expr, ty


def steps(ty):
    """Arithmetic on function pointers is an extension that kqcc leaves out."""
    return not (ty[0] == "pointer" and ty[1][0] == "function")


def write(rng):
    ty = random_type(rng, rng.randint(0, 3))
    expr, found = lvalue(rng, "x", ty)
    actions = [f"{expr} = {expr}", f"(void)sizeof({expr} = {expr})", f"{expr} = 0"]
    if steps(found):
        actions += [f"{expr} += 1", f"{expr}++", f"--{expr}"]
    action = rng.choice(actions)
    place = rng.random()
    if place < 0.3:
        return f"extern {declare(ty, 'x')};\nvoid f(void) {{ {action}; }}\n"
    if place < 0.5:
        return f"void f(void) {{ {declare(ty, 'x')}; {action}; }}\n"
    if place < 0.7:
        return f"void f({declare(ty, 'x')}) {{ {action}; }}\n"
    if place < 0.8:
        return f"extern {declare(ty, 'y')};\nvoid f(void) {{ extern __typeof__(y) x; {action}; }}\n"
    if place < 0.9:
        bound = " ".join((*qualifiers(rng, True), "2"))
        return f"void f({declare(ty, f'x[{bound}]')}) {{ {action}; x = 0; }}\n"
    literal = f"({declare(ty)}){{0}}"
    return f"void f(void) {{ {action.replace('x', literal)}; }}\n"


def redeclare(rng):
    ty = random_type(rng, rng.randint(0, 3))
    other = requalified(rng, ty)
    form = rng.random()
    if form < 0.4:
        return f"extern {declare(ty, 'x')};\nextern {declare(other, 'x')};\n"
    if form < 0.55:
        return f"typedef {declare(ty, 'X')};\ntypedef {declare(other, 'X')};\n"
    if form < 0.9:
        return f"void f({declare(ty)});\nvoid f({declare(other, 'x')}) {{}}\n"
    return f"extern {declare(ty, 'x')};\nvoid f(void) {{ extern {declare(other, 'x')}; }}\n"


def generic(rng):
    ty = random_type(rng, rng.randint(0, 3))
    expr, found = lvalue(rng, "x", ty)
    form = rng.random()
    if form < 0.3:
        expr, found = f"&{expr}", ("pointer", found, ())
    elif form < 0.4:
        expr, found = f"(__typeof__({expr}) *)0", ("pointer", found, ())
    elif form < 0.5:
        return f"_Static_assert(_Generic(({declare(ty)} *)0, {declare(requalified(rng, ty))} *: 1, default: 0), \"\");\n"
    if found[0] == "array":
        found = ("pointer", found[1], ())
    keys = [declare(requalified(rng, found, 0.4)) for _ in range(rng.randint(1, 3))]
    choices = ", ".join(f"{key}: {rng.choice([0, 1])}" for key in keys)
    return f"extern {declare(ty, 'x')};\n_Static_assert(_Generic({expr}, {choices}, default: 1), \"\");\n"


def pointers(rng):
    target = random_type(rng, rng.randint(0, 2))
    a = ("pointer", target, ())
    b = ("pointer", requalified(rng, target, 0.5), ())
    if rng.random() < 0.2:
        b = ("pointer", ("base", "void", qualifiers(rng)), ())
    form = rng.random()
    head = f"extern {declare(a, 'a')}, *pa;\n" if target[0] == "void" else f"extern {declare(a, 'a')};\n"
    head += f"extern {declare(b, 'b')};\n"
    if form < 0.3:
        body = rng.choice(["a = b;", "b = a;", "(void)(a - b);", "(void)(a == b);", "(void)(a != b);"])
    elif form < 0.4:
        body = f"{declare(a, 'c')} = b;"
    elif form < 0.6:
        expr = rng.choice(["1 ? a : b", "x ? b : a", "x ? a : 0", "x ? a : (void *)0", "x ? a : (const void *)0"])
        key = declare(requalified(rng, rng.choice([a, b]), 0.4))
        body = f"_Static_assert(_Generic({expr}, {key}: 1, default: 0), \"\");"
    else:
        expr = rng.choice(["(x ? a : b)", "(a, b)", "(a = b)", "(b = a)", f"(({declare(b)})a)"])
        body = rng.choice([f"*{expr} = *a;", f"{expr}[0] = *b;"] +
                          [f"++*{expr};", f"(*{expr})--;"] * steps(target))
    return head + f"void f(int x) {{ {body} }}\n"


def case(seed):
    rng = random.Random(seed)
    return PRELUDE + rng.choice([write, write, redeclare, generic, pointers])(rng)


def main():
    parser = argparse.ArgumentParser(description="Compare how compilers treat type qualifiers.")
    parser.add_argument("--kqcc", default=os.path.join(REPO, "target", "release", "kqcc"))
    parser.add_argument("--clang", default=shutil.which("clang"), help="optional second reference")
    parser.add_argument("--seed", type=int, default=0, help="first case (default: 0)")
    parser.add_argument("--count", type=int, default=1000, help="number of cases (default: 1000)")
    parser.add_argument("--keep", default="kqcc-failures", metavar="DIR")
    parser.add_argument("--emit", type=int, metavar="SEED", help="print one case and exit")
    args = parser.parse_args()
    if args.emit is not None:
        sys.stdout.write(case(args.emit))
        return 0

    kqcc = os.path.abspath(args.kqcc)
    flags = ["-std=c11", "-w", "-c", "-o", os.devnull]
    counts = {"accepted": 0, "rejected": 0, "disputed": 0, "different": 0}

    with tempfile.TemporaryDirectory(prefix="kqcc-qualifiers-") as work:
        def check(seed):
            path = os.path.join(work, f"case{seed}.c")
            with open(path, "w") as f:
                f.write(case(seed))

            def run(*command):
                return subprocess.run(command, capture_output=True, text=True, timeout=60)

            gcc = run("gcc", *flags, path).returncode == 0
            clang = run(args.clang, *flags, path).returncode == 0 if args.clang else gcc
            ours = run(kqcc, "-c", path, "-o", os.path.join(work, f"case{seed}.o"))
            if ours.returncode not in (0, 1) or gcc == clang and (ours.returncode == 0) != gcc:
                os.makedirs(args.keep, exist_ok=True)
                kept = shutil.copy(path, os.path.join(args.keep, f"qualifiers{seed}.c"))
                print(f"seed {seed}: gcc {'accepts' if gcc else 'rejects'} it, kqcc exits with "
                      f"{ours.returncode}: {ours.stderr.strip()[:200]}; kept as {kept}")
                return "different"
            if gcc != clang:
                return "disputed"
            return "accepted" if gcc else "rejected"

        with ThreadPoolExecutor(os.cpu_count()) as pool:
            for result in pool.map(check, range(args.seed, args.seed + args.count)):
                counts[result] += 1
    print(", ".join(f"{n} {what}" for what, n in counts.items()))
    return 0 if counts["different"] == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
