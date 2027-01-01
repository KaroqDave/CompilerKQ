#!/usr/bin/env python3
"""Compares kqcc with gcc on random C programs.

Each program is generated from a seed, compiled with both compilers and run.
The two executables must exit with the same status. A program that kqcc
rejects, or that behaves differently, is kept for inspection. With --clang,
clang has to agree as well.

    tools/random_programs.py                    # seeds 0 to 199
    tools/random_programs.py --seed 5000 --count 2000
    tools/random_programs.py --count 10000 -j16 --clang clang
    tools/random_programs.py --emit 7           # print the program for seed 7
    tools/random_programs.py --emit 1 --functions 3000 > big.c

The last form writes one large program, as input for timing the compiler.

The programs only use what kqcc supports, and their behaviour is fully
defined, so that any difference is a bug in kqcc and not a liberty gcc took:

- Every random arithmetic expression is in [-1023, 1023], so even the product
  of two operands fits in an int. GCC also checks for undefined behaviour.
- Divisors are `(x & 7) + 1`, shift counts `x & 7`, left operands of `<<` are `x & 255`.
- Each scratch variable is used by at most one assignment or increment per
  expression, so no order of evaluation can change the result.
- Every variable is initialised before use. Pointer arithmetic stays in
  one array, and one-past pointers are never dereferenced.
- Loops run a small fixed number of times, and functions are in levels that
  only call lower levels, so every program ends quickly.

When kqcc learns new syntax, teach it to this generator too.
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

# How many levels of functions there are. A function calls only lower levels.
CALL_LEVELS = 5

COMPARISONS = ["<", "<=", ">", ">=", "==", "!="]


class Generator:
    def __init__(self, rng):
        self.rng = rng
        self.functions = []  # (name, parameter count, level)
        self.level = 0  # level of the function being written
        self.counter = 0
        # Names declared in each open block, innermost last. A name may be
        # declared again in an inner block, but not twice in the same one.
        self.declared = []

    def scalar_function(self):
        """Keep float intermediates exact and all wide overflow unsigned."""
        rng = self.rng
        shift = rng.randrange(1, 64)
        bits = rng.randrange(2, 15)
        wide = rng.randrange(33, 64)
        index = rng.randrange(4)
        scale = rng.choice([".5f", "1.25", "0x1.8p+0"])
        flag = rng.choice(["1u << 31", "(-2147483647 - 1)", f"1ULL << {wide}"])
        align = rng.choice([1, 2, 4, 8, 16, "sizeof(void *)", "__alignof__(long)"])
        counter_type = rng.choice(["unsigned", "unsigned long", "Word", "signed char",
                                   "unsigned short", "short", "_Bool"])
        operations = ["add", "sub", "and", "or", "xor", "nand"]
        operation = rng.choice(["fetch_{}", "{}_fetch"]).format(rng.choice(operations))
        if counter_type == "_Bool":
            operation = "exchange_n"
        order = rng.choice(["__ATOMIC_RELAXED", "__ATOMIC_RELEASE", "__ATOMIC_SEQ_CST"])
        load_order = rng.choice(["__ATOMIC_RELAXED", "__ATOMIC_ACQUIRE", "__ATOMIC_SEQ_CST"])
        shared_type = rng.choice(["_Atomic int", "_Atomic Word", "_Atomic(unsigned char)", "_Atomic short"])
        shared_op = rng.choice(["+=", "-=", "&=", "|=", "^=", "="])
        overflow = rng.choice(["add", "sub", "mul"])
        narrow = rng.choice(["signed char", "unsigned short", "int", "unsigned", "long", "Word"])
        squeezed = rng.choice(["short", "int", "Word", "double"])
        thread = rng.choice(["__thread", "_Thread_local"])
        wide_type, wide_text = rng.choice([
            ("int", 'L"é—" "b"'), ("unsigned", 'U"\\x12345\\n🌍"'),
            ("unsigned short", 'u"🌍é\\xffff" "a"'), ("static int", 'L"\\u9999\\0x"')])
        sync = rng.choice(["add", "sub", "and", "or", "xor", "nand"])
        outer, inner = (rng.choice(["", "const ", "volatile ", "const volatile "]) for _ in range(2))
        return f"""
#include <stdarg.h>
#ifndef __GNUC__
#define __attribute__(x)
#endif
_Noreturn void exit(int);
typedef unsigned long long Word;
union Choice {{ Word wide; double real; }};
struct __attribute__((aligned(64))) Pending {{ Word n; }};
static struct Pending pending[2];
typedef {inner}int Fixed[3];
struct Labels {{ const int key; {inner}int seen; const char *const text; }};
static const struct Labels labels[2] = {{{{ 3, 4, "ab" }}, {{ .text = "cd", .key = {bits} }}}};
#pragma pack(push, 1)
struct Squeezed {{ unsigned char tag; {squeezed} value; struct {{ char c; Word w; }} inner; }};
#pragma pack(pop)
struct PackedEntry {{ unsigned char tag; Word value __attribute__((packed)); }};
struct Parts {{ unsigned low : {bits}; signed long high : 7; Word part : {wide}; }};
enum Mode {{ OFF, ON }};
enum Flags {{ TOP = {flag}, NEXT }};
static enum Mode mode;
static enum Mode mode = {rng.choice(["OFF", "ON"])};
#define TAIL(a, ...) (int[]){{a, ##__VA_ARGS__}}
static struct Mask {{ int n; int values[]; }} mask = {{ 2, {{ 1, 2 }} }};
static void checked(int ok) {{ if (!ok) return exit(1); }}
__attribute__(({rng.choice(['hot', 'cold, const', 'visibility("default")', 'noclone'])}))
{thread} Word thread_word = {shift};
static int routed(Word word) {{
    static void *const steps[] = {{&&up, &&down, &&done}};
    unsigned char route = word >> {shift};
    void *step = steps[route % 3];
    int n = 0;
    goto *step;
up: n += 5; route = route / 3; goto *(route ? steps[route % 3] : &&done);
down: n ^= 9; route = route / 3; step = route & 1 ? &&done : steps[route % 3]; goto *step;
done: return n;
}}
static Word inline scramble(Word x) {{ return (x << {shift}) ^ (x >> {64 - shift}); }}
static int fold(int n, ...) {{
    va_list ap;
    va_start(ap, n);
    if (n < 0) exit(1);
    Word word = va_arg(ap, Word);
    double f = va_arg(ap, double);
    long double extra = va_arg(ap, long double);
    va_end(ap);
    union Choice u = {{ .wide = word }};
    Word (*op)(Word) = mode ? scramble : (void *)0;
    if (!op) op = scramble;
    struct Parts b = {{ .low = (unsigned)op(u.wide), .high = {rng.randrange(-64, 64)} }};
    int v[4] __attribute__((aligned({align}))) = {{ [{index}] = (int)(f * {scale}) }};
    asm volatile ("" ::: "memory");
    void *raw = scramble;
    Word (*again)(Word) = raw;
    checked(again(word) == scramble(word) && L'x' == 120);
    checked(TAIL(1)[0] + TAIL(2, 3)[1] == mask.values[1] + 2);
    Word old = word;
    if (!__atomic_compare_exchange_n(&old, &word, word, 0, 5, 5)) exit(1);
    Word *dynamic = __builtin_alloca(sizeof(Word));
    *dynamic = word;
    if (*dynamic != word) exit(1);
    typeof(n) once = 0;
    if ((once++ ?: 2) != 2 || once != 1) exit(1);
    if (({{ int k; k = once; if (k) k += 1; k; }}) != 2) exit(1);
    if (__builtin_bswap64(__builtin_bswap64(word)) != word) exit(1);
    if ((Word)&pending[1] % 64 || sizeof(pending) != 128) exit(1);
    if ((unsigned long)v % {align}) exit(1);
    switch (n & 3) {{
    case 0: b.low ^= n; break;
    case 1: goto done;
    default: b.low += v[{index}];
    }}
    b.high = -1;
done:
    n = (b.high += 0) < 0L;
    n += 2 * ((b.low += 0) - (1 << {bits}) < 0);
    n += 4 * ((unsigned)b.low - (1 << {bits}) > 0);
    n += 8 * (mode - 1 < 0);
    b.part = word;
    n += 16 * ((b.part << 1) != ((word << 1) & ((1ULL << {wide}) - 1)));
    enum Flags flags = mode ? TOP : NEXT;
    n += 32 * (flags < 0);
    n += 64 * (flags > 2147483648L);
    n += 128 * ((flags & 1) != 0);
    n += ({{ unsigned char byte = word >> {shift}; byte & 31; }});
    char text[] = u8"é—🌍" "水";
    static {thread} int tally = {shift}, marks[3] = {{1, 2}};
    extern {thread} Word thread_word;
    thread_word ^= word + tally;
    marks[n & 1] += tally++;
    n += marks[1] + (int)(thread_word >> 3 & 1023);
    n += routed(word);
    static const int filled[12] = {{[{index} ... 9] = {bits}, [2 ... 4] = -3, 1}};
    int cleared[9] = {{[0 ... 8] = {shift}, [{index % 8} ... 8] = 2}};
    for (int i = 0; i < 9; i++) n += filled[i + 3] * i + cleared[i];
    switch ((signed char)word) {{
    case -128 ... -{shift + 1}: n += 3; break;
    case 1 ... {index + 1}: n += 4; // fall through
    case {index + 2} ... 127: n += 1;
    }}
    {wide_type} units[{rng.choice(["", "9"])}] = {wide_text};
    for (unsigned i = 0; i < sizeof(units) / sizeof(units[0]); i++) n += units[i] & 1023;
    n += sizeof(units) + ({wide_text})[1] + 'a{rng.choice("bcd")}';
    n += sizeof(text) + (unsigned char)text[{shift % 12}];
    int cols = 1 + (word & 7), rows = 1 + ((word >> {shift}) & 7);
    int matrix[rows][cols];
    int (*row)[cols] = (int (*)[cols])matrix + rows - 1;
    (*row)[cols - 1] = n & 255;
    n += sizeof(matrix) + matrix[rows - 1][cols - 1];
    struct Squeezed squeezed = {{1, word & 1023, {{2, word}}}};
    n += sizeof(squeezed) + (int)squeezed.value + (squeezed.inner.w == word);
    struct PackedEntry entries[2] = {{{{1, word}}, {{2, scramble(word)}}}};
    unsigned long mask = ({{ unsigned long bit = {shift}; 1UL << bit; }});
    n += __builtin_clzl((entries[{index % 2}].value >> {shift}) | mask);
    n += sizeof(entries) + entries[1].tag;
    {outer}Fixed fixed = {{ {shift}, {bits}, {wide} }};
    {outer}int *{inner}cursor = fixed + {index % 3}, *restrict {outer}alias = &n;
    n += *cursor + fixed[{index % 2}] + *alias % 2 + (cursor != fixed);
    n += _Generic(&fixed[0], int *: 1, const int *: 2, volatile int *: 3, const volatile int *: 4);
    n += _Generic(n ? cursor : alias, int *: 5, const int *: 6, volatile int *: 7, const volatile int *: 8);
    const struct Labels *label = &labels[n & 1], copied = *label;
    n += label->text[1] + copied.key + copied.seen;
    long double precise = ((long double)word + extra) * 0.5L;
    n += (Word)precise & 255;
    n += (precise * 2 - extra == (long double)word);
    {counter_type} counter;
    __atomic_store_n(&counter, word, {order});
    Word result = __atomic_{operation}(&counter, {rng.randrange(-1000, 1001)}, {order});
    n += (result + 3 * __atomic_load_n(&counter, {load_order})) & 255;
    {shared_type} shared = word >> 40;
    __auto_type seen = shared {shared_op} {rng.randrange(1000)};
    n += (shared++ == seen) + ({{ long total = 0; while (total < 9) total += 4; total; }});
    n += (--shared & 15) + (shared ? 1 : 2);
    {narrow} small;
    n += __builtin_{overflow}_overflow((int)word, word >> {shift}, &small) + (small & 7);
    n += __builtin_popcountll(word) + __builtin_ctzl(word | mask) + __builtin_ffs(n) + __builtin_clz(n | 1);
    n += __builtin_choose_expr(__builtin_types_compatible_p(Word, unsigned long long), 1, exit);
    short half = word;
    n += __sync_fetch_and_{sync}(&half, {rng.randrange(-1000, 1001)}) & 15;
    n += __sync_bool_compare_and_swap(&half, half, n) + (half == (short)(n - 1));
    return ((int)b.low + b.high + v[{index}] + n) & 1023;
}}
"""

    def record_function(self):
        """Vary the number of free argument registers around a two-word record."""
        count = self.rng.randrange(8)
        params = "".join(f"int n{i}, " for i in range(count))
        args = "".join(f"{self.rng.randrange(10)}, " for _ in range(count))
        total = "".join(f"n{i} + " for i in range(count))
        # Exercise both register banks and the hidden result pointer.
        fields = self.rng.choice(["double x; int y;", "long y; double x;",
                                  "float x; float y;", "double x, y;",
                                  "double x; long y; int extra;"])
        floats = self.rng.randrange(10)
        fp_params = "".join(f"double d{i}, " for i in range(floats))
        fp_args = "".join(f"{i}.5, " for i in range(floats))
        return f"""
struct Point {{ {fields} }};
static struct Point adjust_point({params}{fp_params}struct Point p, int tag, ...) {{
    va_list ap;
    va_start(ap, tag);
    struct Point q = va_arg(ap, struct Point);
    int end = va_arg(ap, int);
    va_end(ap);
    p.x += q.x + tag;
    p.y += q.y + end;
    return p;
}}
struct Packet {{ int n; Word data[{self.rng.choice(["", "0", "8 - sizeof(Word)"])}]; }};
struct Entry {{ union {{ Word key; int other; }}; int value; }};
static int read_entry({params}struct Entry e, int tail) {{
    return {total}e.value + (int)(e.key & 255) + tail + sizeof(struct Packet);
}}
static int records(int n) {{
    struct Entry e = {{ .key = n, .value = {self.rng.randrange(100)} }};
    struct Point p = {{ .x = n & 255, .y = {self.rng.randrange(100)} }};
    struct Point q = adjust_point({args}{fp_args}p, 1, p, 2);
    return read_entry({args}e, sizeof(__func__)) + (int)(q.x + q.y);
}}
"""

    def fresh(self, prefix):
        self.counter += 1
        return f"{prefix}{self.counter}"

    # Expressions

    def expr(self, depth, readable, scratch):
        """An expression of at most `depth` levels.

        `readable` are the variables it may read. `scratch` are the scratch
        variables it may still assign; each one used is removed from the list.
        """
        rng = self.rng
        if depth <= 0 or rng.random() < 0.15:
            if readable and rng.random() < 0.6:
                return rng.choice(readable)
            return str(rng.choice([0, 1, 2, 3, 5, 7, 10, 100, 255, 1023, rng.randint(0, 1023)]))

        def sub():
            return self.expr(depth - 1, readable, scratch)

        kind = rng.random()
        if kind < 0.30:
            op = rng.choice(["+", "-", "*", "&", "|", "^"])
            return f"(({sub()} {op} {sub()}) % 1024)"
        if kind < 0.36:
            return f"({sub()} {rng.choice(['/', '%'])} (({sub()} & 7) + 1))"
        if kind < 0.41:
            if rng.random() < 0.5:
                return f"((({sub()} & 255) << ({sub()} & 7)) % 1024)"
            return f"({sub()} >> ({sub()} & 7))"
        if kind < 0.53:
            return f"({sub()} {rng.choice(COMPARISONS)} {sub()})"
        if kind < 0.61:
            return f"({sub()} {rng.choice(['&&', '||'])} {sub()})"
        if kind < 0.68:
            op = rng.choice(["-", "~", "!", "+"])
            value = f"({op}{sub()})"
            return f"({value} % 1024)" if op == "~" else value
        if kind < 0.75:
            return f"({sub()} ? {sub()} : {sub()})"
        callable_ = [f for f in self.functions if f[2] < self.level]
        if kind < 0.87 and callable_:
            name, params, _ = rng.choice(callable_)
            return f"{name}({', '.join(sub() for _ in range(params))})"
        if kind < 0.94 and scratch:
            target = scratch.pop(rng.randrange(len(scratch)))
            form = rng.random()
            if form < 0.4:
                return f"({target} = {sub()})"
            if form < 0.7:
                op = rng.choice(["+=", "-=", "*=", "&=", "|=", "^="])
                update = f"({target} {op} {sub()})"
            elif form < 0.8:
                update = f"({target} {rng.choice(['/=', '%='])} (({sub()} & 7) + 1))"
            else:
                update = rng.choice([f"({target}++)", f"(++{target})", f"({target}--)", f"(--{target})"])
            # Normalize before reading, not after a statement: a jump or a
            # loop condition can bypass a trailing normalization entirely.
            return f"({target} %= 1024, {update} % 1024)"
        if kind < 0.97:
            return f"({sub()}, {sub()})"
        return f"(({sub()} + {sub()}) % 1024)"

    def value(self, readable, scratch, depth=None):
        """A full expression. `scratch` is not changed."""
        if depth is None:
            depth = self.rng.randint(1, 5)
        return self.expr(depth, readable, list(scratch))

    def condition(self, readable, scratch):
        """A full expression for use as a condition, often built from !, && and ||."""
        scratch = list(scratch)
        if self.rng.random() < 0.4:
            return self.expr(self.rng.randint(1, 3), readable, scratch)
        return self.logic(self.rng.randint(1, 4), readable, scratch)

    def logic(self, depth, readable, scratch):
        rng = self.rng
        if depth <= 0 or rng.random() < 0.2:
            left = self.expr(1, readable, scratch)
            right = self.expr(1, readable, scratch)
            return rng.choice([f"{left} {rng.choice(COMPARISONS)} {right}", left])
        if rng.random() < 0.25:
            return f"!({self.logic(depth - 1, readable, scratch)})"
        left = self.logic(depth - 1, readable, scratch)
        right = self.logic(depth - 1, readable, scratch)
        return f"({left}) {rng.choice(['&&', '||'])} ({right})"

    # Statements

    def block(self, readable, assignable, scratch, indent, depth, in_loop):
        """A few statements, as the contents of a new block."""
        self.declared.append(set())
        out = self.statements(list(readable), list(assignable), scratch, indent, depth, in_loop)
        self.declared.pop()
        return out

    def statements(self, readable, assignable, scratch, indent, depth, in_loop):
        rng = self.rng
        inner = indent + "    "
        out = ""
        for _ in range(rng.randint(1, 4)):
            kind = rng.random()
            if kind < 0.25 or depth <= 0:
                if assignable and rng.random() < 0.7:
                    out += f"{indent}{rng.choice(assignable)} = {self.value(readable, scratch)};\n"
                else:
                    out += self.declaration(readable, assignable, scratch, indent)
            elif kind < 0.45:
                out += f"{indent}if ({self.condition(readable, scratch)}) {{\n"
                out += self.block(readable, assignable, scratch, inner, depth - 1, in_loop)
                if rng.random() < 0.6:
                    out += f"{indent}}} else {{\n"
                    out += self.block(readable, assignable, scratch, inner, depth - 1, in_loop)
                out += f"{indent}}}\n"
            elif kind < 0.62:
                counter = self.fresh("i")
                out += f"{indent}for (int {counter} = 0; {counter} < {rng.randint(1, 4)}; {counter}++) {{\n"
                # The body may read the counter but never assigns it.
                out += self.block(readable + [counter], assignable, scratch, inner, depth - 1, True)
                out += f"{indent}}}\n"
            elif kind < 0.72:
                out += self.counted_loop(readable, assignable, scratch, indent, depth)
            elif kind < 0.80 and in_loop:
                jump = rng.choice(["break", "continue"])
                out += f"{indent}if ({self.condition(readable, scratch)}) {jump};\n"
            elif kind < 0.86:
                result = self.value(readable, scratch, 2)
                out += f"{indent}if ({self.condition(readable, scratch)}) return {result};\n"
            elif kind < 0.93:
                out += f"{indent}{{\n"
                out += self.block(readable, assignable, scratch, inner, depth - 1, in_loop)
                out += f"{indent}}}\n"
            else:
                out += f"{indent}{self.value(readable, scratch)};\n"
        return out

    def declaration(self, readable, assignable, scratch, indent):
        """Declares a variable, sometimes hiding one of an outer block.
        Adds it to `readable` and `assignable`."""
        rng = self.rng
        name = self.fresh("v")
        if assignable and rng.random() < 0.3:
            outer = rng.choice(assignable)
            if outer not in self.declared[-1]:
                name = outer
        # The new variable is already in scope in its own initialiser, and
        # has no value there yet.
        usable = [v for v in readable if v != name]
        out = f"{indent}int {name} = {self.value(usable, scratch)};\n"
        self.declared[-1].add(name)
        if name not in readable:
            readable.append(name)
        if name not in assignable:
            assignable.append(name)
        return out

    def counted_loop(self, readable, assignable, scratch, indent, depth):
        """A `while` or `do` loop that a counter ends after a few rounds."""
        rng = self.rng
        inner = indent + "    "
        body_indent = inner + "    "
        counter = self.fresh("c")
        out = f"{indent}{{\n{inner}int {counter} = {rng.randint(1, 4)};\n"
        if rng.random() < 0.5:
            extra = ""
            if rng.random() < 0.3:
                extra = f" && ({self.condition(readable, scratch)})"
            out += f"{inner}while ({counter}-- > 0{extra}) {{\n"
            out += self.block(readable, assignable, scratch, body_indent, depth - 1, True)
            out += f"{inner}}}\n"
        else:
            extra = rng.choice(["", "", " && ({})", " && !({})"])
            if extra:
                extra = extra.format(self.condition(readable, scratch))
            out += f"{inner}do {{\n"
            out += self.block(readable, assignable, scratch, body_indent, depth - 1, True)
            out += f"{inner}}} while (--{counter} > 0{extra});\n"
        return out + f"{indent}}}\n"

    def function(self):
        rng = self.rng
        index = len(self.functions)
        self.level = index % CALL_LEVELS
        name = f"f{index}"
        params = [f"p{i}" for i in range(rng.choice([0, 1, 1, 2, 2, 3, 4, 6, 7, 8, 9, 11]))]
        scratch = [self.fresh("s") for _ in range(3)]

        out = f"int {name}({', '.join('int ' + p for p in params) or 'void'}) {{\n"
        # An argument can be any int; bring each into range first.
        for param in params:
            out += f"    {param} %= 1024;\n"
        for name_ in scratch:
            out += f"    int {name_} = {rng.randint(0, 9)};\n"
        self.declared = [set(params) | set(scratch)]
        out += self.statements(list(params), list(params), scratch, "    ", rng.randint(1, 3), False)
        out += f"    return {self.value(params, scratch)};\n}}\n\n"

        self.functions.append((name, len(params), self.level))
        return out

    def data_function(self):
        """Mix random expressions with reads and writes through typed lvalues."""
        rng = self.rng
        self.level = CALL_LEVELS
        count = rng.randint(2, 8)
        width = rng.randint(1, 6)
        offset = rng.randrange(count)
        fields = ["char tag;", f"int values[2][{width}];", "struct Cell *next;"]
        rng.shuffle(fields)
        alphabet = ["A", "z", "3", r"\n", r"\t", r"\101", r"\\", r'\"']
        text = "".join(rng.choice(alphabet) for _ in range(count))
        literal = rng.choice(alphabet)
        # Only the first row is scratch space. A random expression can skip
        # an update, so initialise the entire row before using it.
        scratch = [f"p->values[0][{j}]" for j in range(width)]
        readable = ["x", "i", "j", "p->tag", "local[i]", "letters[i]", "distance"]
        value = self.value(readable, scratch)
        op = rng.choice(["+=", "-=", "^="])
        index = rng.randrange(width)
        comparison = rng.choice(COMPARISONS)
        advance = rng.choice(["p++", "++p", "p += 1", "p = 1 + p"])
        return f"""struct Cell {{ {' '.join(fields)} }};
struct Cell cells[{count}];
struct Cell *start = cells + {offset};
char letters[{count + 2}] = "{text}";
int total = {rng.randrange(1024)};

int mix(int x) {{
    char local[{count + 1}] = "{text}";
    struct Cell copy;
    struct Cell *p = cells;
    for (int i = 0; i < {count}; i++) {{
        p->next = i ? p - 1 : 0;
        int distance = p - start;
        p->tag = (local[i] - '{literal}' + x) % 128;
        for (int j = 0; j < {width}; j++) p->values[0][j] = x;
        for (int j = 0; j < {width}; j++) {{
            p->values[1][j] = {value};
            total = (total * 31 + p->values[1][j]) % 65521;
        }}
        copy = *p;
        copy.values[1][{index}] {op} copy.tag;
        *p = copy;
        total = (total * 31 + (p {comparison} start) + distance + letters[i] + p->tag) % 65521;
        {advance};
    }}
    --p;
    while (p) {{
        int *row = p->values[1];
        total = (total * 31 + row[{index}] + p->values[0][{index}] % 1024) % 65521;
        p = p->next;
    }}
    return total;
}}

"""


def program(seed, function_count=None):
    """The source of the program for `seed`."""
    rng = random.Random(seed)
    generator = Generator(rng)
    timing = function_count is not None
    if not timing:
        function_count = rng.randint(1, 5)
        calls = rng.randint(2, 6)
    else:
        calls = min(function_count, 30)
    source = "".join(generator.function() for _ in range(function_count))

    # main folds a few results into one number. Its low 16 bits are mixed
    # into the 8 bits of the exit status.
    main = "int main(void) {\n    int h = 7;\n"
    for _ in range(calls):
        name, params, _ = rng.choice(generator.functions)
        args = ", ".join(str(rng.randint(-2000, 2000)) for _ in range(params))
        main += f"    h = (h * 31 + {name}({args}) % 1024 + 1024) % 65521;\n"
    if not timing:
        source += generator.data_function()
        source += generator.scalar_function()
        source += generator.record_function()
        seed_value = rng.randrange(1024)
        pack, expansion = rng.choice([("...", "__VA_ARGS__"), ("args...", "args")])
        source += f"""
{rng.choice(["#", "??="])}define VALUE {seed_value}
#define JOIN(a, b) a ## b
#define STRING(x) #x
#define APPLY(x, {pack}) (((x) + ({expansion})) % 1024)
#define MAYBE(x, {pack}) x {expansion}
#if defined(VALUE) && (VALUE & 1)
# define STEP(x) APPLY(x, VALUE)
#elif VALUE > 500
# define STEP(x) ((x) ^ VALUE)
#else
# define STEP(x) ((x) - VALUE)
#endif
int JOIN(ad, just)({rng.choice(["", "register "])}int n) {{
    return MAYBE(STEP(n)) + STRING({seed_value})[0];
}}
#undef VALUE
"""
        main += "    h = (h * 31 + mix(h % 1024) + adjust(h % 1024) + 66545) % 65521;\n"
        extra = rng.choice(["1.0L", "0x1p-63L", "0.75l", "0x1.fffffffffffffffep0L"])
        main += f"    h ^= fold(h, (Word)h + {rng.getrandbits(64)}ULL, (float)(h & 255), {extra});\n"
        main += "    h ^= records(h);\n"
        if rng.randrange(8) == 0:
            hint = rng.choice(["unused", "__unused__", "unused, deprecated"])
            source = f"""#define _FILE_OFFSET_BITS 64
#ifndef __GNUC__
#define __attribute__(x)
#endif
#include <sys/resource.h>
int within_limit(struct rlimit *__restrict p) __attribute__(({hint}));
int within_limit(struct rlimit *__restrict p) {{ return p->rlim_cur <= p->rlim_max; }}
""" + source
            limit = rng.choice(["RLIMIT_NOFILE", "RLIMIT_STACK", "RLIMIT_CORE"])
            main += "    struct rlimit limits;\n"
            main += f"    if (getrlimit({limit}, &limits) == 0) h ^= within_limit(&limits);\n"
    return source + main + "    return h % 256 ^ h / 256;\n}\n"


OUTCOMES = ("same", "different", "rejected by kqcc", "rejected by a reference",
            "invalid reference", "too slow")


def check(kqcc, clang, seed, work, timeout):
    """Returns the outcome for one seed, the program and what went wrong."""
    source_path = os.path.join(work, f"{seed}.c")
    text = program(seed)
    if clang:
        # gcc and kqcc compute with a 52-bit field in 52 bits and clang in
        # 64. C11 leaves that open, so only gcc can check this statement.
        text = "".join(line for line in text.splitlines(True) if "(b.part << 1)" not in line)
    with open(source_path, "w") as f:
        f.write(text)
    references = [["gcc", "-O0", "-w", "-trigraphs", "-fsanitize=undefined",
                   "-fsanitize-undefined-trap-on-error"]]
    if clang:
        references.append([clang, "-O0", "-w", "-trigraphs"])
    builds = [[kqcc], *references]
    statuses = []
    try:
        for i, command in enumerate(builds):
            name = os.path.basename(command[0])
            exe = os.path.join(work, f"{seed}.{i}")
            built = subprocess.run([*command, source_path, "-o", exe], capture_output=True, text=True)
            if built.returncode != 0:
                line = (built.stderr.strip().splitlines() or ["no message"])[0]
                outcome = "rejected by a reference" if i else "rejected by kqcc"
                return outcome, text, f"{name} exits with {built.returncode}: {line}"
            try:
                statuses.append(subprocess.run([exe], timeout=timeout).returncode)
            except subprocess.TimeoutExpired:
                statuses.append(None)
            os.unlink(exe)
    finally:
        os.unlink(source_path)
    actual, *expected = statuses
    found = ", ".join(f"{os.path.basename(command[0])}: {'does not end' if s is None else s}"
                      for command, s in zip(builds, statuses))
    if None in expected:
        return "too slow", text, found
    if min(expected) < 0 or len(set(expected)) != 1:
        return "invalid reference", text, found
    if actual != expected[0]:
        return "different", text, found
    return "same", text, found


def compare(kqcc, clang, seeds, keep_dir, timeout, jobs):
    counts = dict.fromkeys(OUTCOMES, 0)
    with tempfile.TemporaryDirectory(prefix="kqcc-random-") as work, \
            ThreadPoolExecutor(jobs) as pool:
        results = pool.map(lambda seed: check(kqcc, clang, seed, work, timeout), seeds)
        for seed, (outcome, text, found) in zip(seeds, results):
            counts[outcome] += 1
            if outcome != "same":
                os.makedirs(keep_dir, exist_ok=True)
                kept = os.path.join(keep_dir, f"seed{seed}.c")
                with open(kept, "w") as f:
                    f.write(text)
                print(f"seed {seed}: {outcome} ({found}); program kept as {kept}")
    return counts


def main():
    parser = argparse.ArgumentParser(description="Compare kqcc with gcc on random C programs.")
    parser.add_argument(
        "--kqcc",
        default=os.path.join(REPO, "target", "release", "kqcc"),
        help="the compiler to test (default: target/release/kqcc)",
    )
    parser.add_argument("--seed", type=int, default=0, help="first seed (default: 0)")
    parser.add_argument("--count", type=int, default=200, help="number of programs (default: 200)")
    parser.add_argument(
        "--keep",
        default="kqcc-failures",
        metavar="DIR",
        help="where to keep programs that fail (default: kqcc-failures)",
    )
    parser.add_argument(
        "--timeout", type=float, default=10, help="seconds a program may run (default: 10)"
    )
    parser.add_argument("--clang", metavar="PATH", help="also compare with this clang")
    parser.add_argument("-j", type=int, default=1, dest="jobs", help="programs to check at once")
    parser.add_argument("--emit", type=int, metavar="SEED", help="print the program for SEED and exit")
    parser.add_argument(
        "--functions", type=int, metavar="N", help="with --emit: a program of N functions"
    )
    args = parser.parse_args()

    if args.emit is not None:
        sys.stdout.write(program(args.emit, args.functions))
        return 0
    if args.functions is not None:
        parser.error("--functions needs --emit")
    if not os.path.isfile(args.kqcc):
        parser.error(f"{args.kqcc} does not exist; build it with: cargo build --release")
    if shutil.which("gcc") is None:
        parser.error("gcc is not installed")
    if args.clang and shutil.which(args.clang) is None:
        parser.error(f"{args.clang} is not installed")
    if args.jobs < 1:
        parser.error("-j must be positive")

    counts = compare(os.path.abspath(args.kqcc), args.clang,
                     range(args.seed, args.seed + args.count), args.keep, args.timeout, args.jobs)
    print(", ".join(f"{n} {what}" for what, n in counts.items() if n or what == "same"))
    return 0 if counts["same"] == args.count else 1


if __name__ == "__main__":
    sys.exit(main())
