//! End-to-end tests that run the `kqcc` binary on the C files next to this
//! file.
//!
//! - `tests/run/*.c` must compile, and the program must behave exactly as the
//!   one gcc builds from the same file: same exit status, same output.
//! - `tests/errors/*.c` must be rejected. The first line of each is
//!   `// expect-error: <text>`, and that text must appear in what kqcc prints.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const KQCC: &str = env!("CARGO_BIN_EXE_kqcc");

fn c_files(dir: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(dir);
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "c"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no .c files in {}", dir.display());
    files
}

fn run(cmd: &mut Command) -> Output {
    cmd.output()
        .unwrap_or_else(|e| panic!("cannot run {cmd:?}: {e}"))
}

fn run_program(exe: &Path) -> Output {
    // Every exit code, including timeout's usual 124, is a valid C result.
    // Use a signal instead, and never let two matching crashes pass.
    let output = run(Command::new("timeout")
        .args(["--preserve-status", "--signal=KILL", "10s"])
        .arg(exe));
    assert!(
        output.status.code().is_some(),
        "{} timed out or crashed: {}",
        exe.display(),
        output.status
    );
    output
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn programs_behave_as_with_gcc() {
    // Every program has its own output names, so they can run side by
    // side. Other tests run at the same time, so use only a few threads.
    let sources = c_files("run");
    let next = AtomicUsize::new(0);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    std::iter::from_fn(|| sources.get(next.fetch_add(1, Ordering::Relaxed)))
                        .filter_map(|src| compare_with_gcc(src).err())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("test worker"))
            .collect()
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn compare_with_gcc(src: &Path) -> Result<(), String> {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let name = src.file_stem().unwrap().to_str().unwrap();
    let ours = tmp.join(format!("{name}.kqcc"));
    let theirs = tmp.join(format!("{name}.gcc"));

    let source = fs::read_to_string(src).unwrap();
    let libraries = source
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("// link: "))
        .unwrap_or_default()
        .split_whitespace();
    let compile = run(Command::new(KQCC)
        .arg(src)
        .args(libraries.clone())
        .arg("-o")
        .arg(&ours));
    if !compile.status.success() {
        return Err(format!("{name}: kqcc failed:\n{}", text(&compile.stderr)));
    }
    let reference = run(Command::new("gcc")
        .args(["-O0", "-w", "-trigraphs", "-o"])
        .arg(&theirs)
        .arg(src)
        .args(libraries));
    assert!(
        reference.status.success(),
        "{name}: gcc rejects the test program:\n{}",
        text(&reference.stderr)
    );

    let got = run_program(&ours);
    let want = run_program(&theirs);
    if got.status != want.status {
        return Err(format!(
            "{name}: {}, but with gcc: {}",
            got.status, want.status
        ));
    }
    if got.stdout != want.stdout {
        return Err(format!(
            "{name}: printed {:?}, but with gcc: {:?}",
            text(&got.stdout),
            text(&want.stdout)
        ));
    }
    Ok(())
}

#[test]
fn bad_programs_are_rejected() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rejected.kqcc");
    let mut failures = Vec::new();

    for src in c_files("errors") {
        let name = src.file_stem().unwrap().to_str().unwrap();
        let source = fs::read_to_string(&src).unwrap();
        let expected = source
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("// expect-error: "))
            .unwrap_or_else(|| panic!("{name}: first line must be '// expect-error: <text>'"));

        let _ = fs::remove_file(&out);
        let compile = run(Command::new(KQCC).arg(&src).arg("-o").arg(&out));
        let stderr = text(&compile.stderr);
        if compile.status.code() != Some(1) {
            failures.push(format!(
                "{name}: expected exit status 1, got {}",
                compile.status
            ));
        } else if !stderr.contains(expected) {
            failures.push(format!("{name}: expected {expected:?} in:\n{stderr}"));
        } else if out.exists() {
            failures.push(format!(
                "{name}: an output file was written despite the error"
            ));
        }
    }

    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn preprocessed_macro_calls_keep_their_tokens_together() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("preprocess-lines");
    fs::create_dir_all(&dir).unwrap();
    let source = "#define OPTION(name, base, n) name = base + n
enum {
    OPTION(FIRST, 1, 2),
    OPTION(SECOND,
           10000,
           3),
    LAST
};
";
    fs::write(dir.join("input.c"), source).unwrap();
    let out = driver(&dir, &["-E", "input.c"]);
    // Only an argument on a later line starts a new one.
    let expected = "enum {\nFIRST = 1 + 2 ,\nSECOND =\n10000 +\n3 ,\nLAST\n} ;\n";
    assert_eq!(text(&out.stdout), expected);
}

#[test]
fn preprocessing_options_and_include_paths() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("preprocessing");
    fs::create_dir_all(dir.join("inc")).unwrap();
    fs::write(dir.join("inc/number.h"), "#define NUMBER 40\n").unwrap();
    fs::write(dir.join("number.h"), "#define LOCAL 2\n").unwrap();
    fs::write(
        dir.join("input.c"),
        "\
#include <number.h>
#include \"number.h\"
#ifdef OMIT
#error -U did not remove the definition
#endif
int main(void) { return NUMBER + LOCAL + EXTRA; }
",
    )
    .unwrap();
    let result = run(Command::new(KQCC).current_dir(&dir).args([
        "-Iinc", "-DOMIT", "-U", "OMIT", "-D", "EXTRA=3", "-E", "input.c",
    ]));
    assert!(result.status.success(), "{}", text(&result.stderr));
    fs::write(dir.join("expanded.c"), result.stdout).unwrap();
    let compile = run(Command::new(KQCC).current_dir(&dir).arg("expanded.c"));
    assert!(compile.status.success(), "{}", text(&compile.stderr));
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(45));
}

#[test]
fn preprocessing_preserves_unsupported_attributes() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("attributes");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("input.c"),
        include_str!("errors/pp_attribute_aligned.c"),
    )
    .unwrap();
    let result = driver(&dir, &["-E", "input.c"]);
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert!(text(&result.stdout).contains("__attribute__((unused, aligned(32)))"));
}

#[test]
fn expanded_text_keeps_packed_records() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("expanded_pack");
    fs::create_dir_all(&dir).unwrap();
    let source = "\
#pragma pack(push, 1)
struct a { char c; int n; }; union b { struct a a; long n; } b = {{1, 2}};
#pragma pack(pop)
struct c { char c; int n; } c = {3, 4};
_Pragma(\"pack(1)\") struct d { char c; int n; } d = {5, 6};
";
    fs::write(dir.join("input.c"), source).unwrap();
    for args in [
        ["-E", "input.c", "-o", "expanded.c"],
        ["-c", "input.c", "-o", "direct.o"],
        ["-c", "expanded.c", "-o", "expanded.o"],
    ] {
        let result = driver(&dir, &args);
        assert!(result.status.success(), "{}", text(&result.stderr));
    }
    let direct = fs::read(dir.join("direct.o")).unwrap();
    assert_eq!(direct, fs::read(dir.join("expanded.o")).unwrap());
}

#[test]
fn expanded_text_and_direct_tokens_produce_the_same_object() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("token_boundaries");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("input.c"),
        include_str!("run/pp_token_boundaries.c"),
    )
    .unwrap();
    for args in [
        ["-E", "input.c", "-o", "expanded.c"],
        ["-c", "input.c", "-o", "direct.o"],
        ["-c", "expanded.c", "-o", "expanded.o"],
    ] {
        let result = driver(&dir, &args);
        assert!(result.status.success(), "{}", text(&result.stderr));
    }
    assert_eq!(
        fs::read(dir.join("direct.o")).unwrap(),
        fs::read(dir.join("expanded.o")).unwrap()
    );
}

#[test]
fn large_file_redirects_use_the_declared_types_and_libc_symbols() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("file-offsets");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("calls.c"), include_str!("run/file_offsets.c")).unwrap();
    for (flag, large) in [
        ("-U_FILE_OFFSET_BITS", false),
        ("-D_FILE_OFFSET_BITS=64", true),
    ] {
        let result = driver(&dir, &["--incremental", "cache", flag, "-c", "calls.c"]);
        assert!(result.status.success(), "{}", text(&result.stderr));

        // glibc can give both symbols the same address. Check the names
        // in kqcc's object string table as well as running the calls.
        let object = fs::read(dir.join("calls.o")).unwrap();
        let has = |name: &str| object.split(|&b| b == 0).any(|s| s == name.as_bytes());
        for name in ["readdir", "getrlimit"] {
            assert_eq!(has(name), !large, "{flag} {name}");
            assert_eq!(has(&format!("{name}64")), large, "{flag} {name}64");
        }

        let gcc = |input: &str| {
            let result = run(Command::new("gcc").current_dir(&dir).args([
                "-no-pie",
                flag,
                input,
                "-o",
                "reference",
            ]));
            assert!(result.status.success(), "{}", text(&result.stderr));
            run_program(&dir.join("reference"))
        };
        let expected = gcc("calls.c");
        assert!(expected.status.success());
        let result = driver(&dir, &["calls.o", "-o", "linked"]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        for output in [run_program(&dir.join("linked")), gcc("calls.o")] {
            assert!(output.status.success());
            assert_eq!(output.stdout, expected.stdout);
        }
    }
}

#[test]
fn objects_interoperate_with_the_system_toolchain() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("objects");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("library.c"),
        "\
extern int external;
extern char narrow(int n);
int *alias = &external;
int initialized = 3;
int table[2];
int advance(int n) {
    table[1] = *alias + initialized + narrow(n);
    return table[1];
}
",
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        "\
#include <stdio.h>
extern int table[2];
int advance(int n);
int external = 40;
char narrow(int n) { return n; }
int main(void) {
    int value = advance(255);
    printf(\"%d %d\\n\", value, table[1]);
    return value;
}
",
    )
    .unwrap();
    check_objects(&dir, 42, b"42 42\n");
}

#[test]
fn array_alignment_across_objects() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("array-alignment");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("library.c"),
        "int pad; int a[4]; int n = 1; int b[4] = {2};
        extern char mac[6] __attribute__((aligned(sizeof(void *))));
        char gap = 1;
        char mac[] = {1,2,3,4,5,6};",
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        "extern int a[4], b[4];
        extern char mac[6] __attribute__((aligned(8)));
        int main(void) {
            if ((unsigned long)mac % 8 || mac[5] != 6) return 1;
            return ((unsigned long)a | (unsigned long)b) & 15;
        }",
    )
    .unwrap();
    check_objects(&dir, 0, b"");
}

#[test]
fn shared_inline_definitions_link_once() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("inline");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("shared.h"),
        "inline int sq(int x) { return x * x; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"#include "shared.h"
extern inline int sq(int x);
int (*address)(int) = sq;
int value;
int *alias = &value;
int value = 6;
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"#include "shared.h"
extern int (*address)(int);
extern int *alias;
int main(void) {
    if (address != sq) return 1;
    return sq(*alias) + *alias;
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn records_and_local_symbols_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("record_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("record.h"),
        "\
struct Row { char a; unsigned id:9; signed tag:11; unsigned :0; double value; };
extern int (*read_row)(struct Row *);
",
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        "\
#include \"record.h\"
static int bias = 12;
static int get(struct Row *r) {
    return r->a + r->id + r->tag + (int)r->value + bias;
}
int (*read_row)(struct Row *) = get;
",
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        "\
#include \"record.h\"
static int bias = 1;
static int get(struct Row *r) { return r->a + bias; }
int main(void) {
    struct Row r = { .tag = -500, .id = 510, .value = 9.5, .a = 5 };
    return get(&r) + read_row(&r);
}
",
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn high_bit_enums_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("enum_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("flags.h"),
        "#include <sys/epoll.h>
enum FileFlags { IGNORE = 1 << 31 };
enum Mixed { NONE = -1, HIGH = 1u << 31 };
enum Mixed check(enum FileFlags file, enum EPOLL_EVENTS events, long a, long b, ...);
enum EPOLL_EVENTS combine(enum Mixed value);
enum FileFlags extract(enum EPOLL_EVENTS events);
",
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"#include "flags.h"
#include <stdarg.h>
enum Mixed check(enum FileFlags file, enum EPOLL_EVENTS events, long a, long b, ...) {
    va_list ap;
    va_start(ap, b);
    int s = va_arg(ap, int);
    unsigned u = va_arg(ap, unsigned);
    long wide = va_arg(ap, long);
    va_end(ap);
    if (file != -2147483648L || events != 2147483648L) return NONE;
    if (a != file || b != events || s != file || u != events) return NONE;
    return wide == 2147483648L ? HIGH : NONE;
}
enum EPOLL_EVENTS combine(enum Mixed value) { return value | EPOLLIN; }
enum FileFlags extract(enum EPOLL_EVENTS events) { return events & EPOLLET; }
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"#include "flags.h"
int main(void) {
    enum Mixed m = check(IGNORE, EPOLLET, IGNORE, EPOLLET, IGNORE, EPOLLET, HIGH);
    if (m != 2147483648L) return 1;
    enum EPOLL_EVENTS e = combine(m);
    if (e != 2147483649L) return 2;
    return extract(e) == -2147483648L ? 42 : 3;
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn zero_length_members_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zero_length_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("record.h"),
        "struct Row { double value; int tag; long data[0]; };
struct Row update(struct Row row, int n);
",
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"#include "record.h"
struct Row update(struct Row row, int n) {
    row.value += n;
    row.tag += sizeof row;
    return row;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"#include "record.h"
int main(void) {
    struct Row row = update((struct Row){10.5, 4}, 12);
    return row.value == 22.5 && row.tag == 20 ? 42 : 1;
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn record_arguments_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("record_args");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("record.h"),
        r#"struct Token { const char *text; unsigned length; };
struct Blob { char bytes[17]; };
union Small { int n; char bytes[4]; };
int inspect(struct Token a, double v, struct Token b, int c, struct Token d,
            union Small e, struct Blob f, int last, ...);
"#,
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"#include "record.h"
#include <stdarg.h>
int inspect(struct Token a, double v, struct Token b, int c, struct Token d,
            union Small e, struct Blob f, int last, ...) {
    va_list ap;
    va_start(ap, last);
    int n = va_arg(ap, int);
    double x = va_arg(ap, double);
    va_end(ap);
    if (v != 2.5 || x != 3.5 || n != 99 || last != 8) return 1;
    if (a.text[0] != 'a' || b.text[0] != 'b' || d.text[0] != 'd') return 2;
    return a.length + b.length + c + d.length + e.n + f.bytes[16];
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"#include "record.h"
int main(void) {
    struct Token t[] = {{"a", 1}, {"bb", 2}, {"dddd", 4}};
    union Small e = {.n = 5};
    struct Blob f = {{[16] = 27}};
    return inspect(t[0], 2.5, t[1], 3, t[2], e, f, 8, 99, 3.5);
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn record_results_and_varargs_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("record_results");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("records.h"),
        r#"struct Sample { float a; struct { float b; int n; } tail; };
struct Reverse { union { double d; long bits; } u; double x; };
struct Vector { float x[3]; };
struct Pair { long x, y; };
struct Large { long x, y; double z; };
union Choice { double d; float pair[2]; };
struct Flags { float x; unsigned : 3; };
struct Sample transform(struct Reverse r, struct Sample s);
struct Reverse swap(struct Sample s);
struct Vector shift(struct Vector v, struct Flags f, union Choice u);
union Choice select_pair(double, double, double, double, double, double, double,
                         struct Vector, union Choice, int);
struct Pair collect(int n, ...);
struct Large build(int a, int b, int c, int d, struct Sample s, int e, ...);
"#,
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"#include "records.h"
#include <stdarg.h>
struct Sample transform(struct Reverse r, struct Sample s) {
    s.a += r.x;
    s.tail.b += r.u.d;
    s.tail.n += 1;
    return s;
}
struct Reverse swap(struct Sample s) {
    return (struct Reverse){{s.a + s.tail.b}, s.tail.n};
}
struct Vector shift(struct Vector v, struct Flags f, union Choice u) {
    v.x[0] += f.x;
    v.x[2] += u.d;
    return v;
}
// One XMM register remains. The vector must go on the stack as a
// whole, leaving that register available for the union.
union Choice select_pair(double a, double b, double c, double d, double e,
                         double f, double g, struct Vector v, union Choice u, int n) {
    u.pair[0] += a + b + c + v.x[0] + n;
    u.pair[1] += d + e + f + g + v.x[2];
    return u;
}
struct Pair collect(int n, ...) {
    va_list ap;
    va_start(ap, n);
    struct Sample s = va_arg(ap, struct Sample);
    struct Reverse r = va_arg(ap, struct Reverse);
    struct Vector v = va_arg(ap, struct Vector);
    struct Pair p = va_arg(ap, struct Pair);
    struct Large l = va_arg(ap, struct Large);
    int last = va_arg(ap, int);
    va_end(ap);
    p.x += s.a + s.tail.b + s.tail.n + r.u.d + r.x;
    p.y += v.x[0] + v.x[1] + v.x[2] + l.x + l.y + l.z + last;
    return p;
}
struct Large build(int a, int b, int c, int d, struct Sample s, int e, ...) {
    va_list ap;
    va_start(ap, e);
    // The hidden result pointer and the named arguments use all six
    // integer registers. The mixed vararg must leave the next XMM free.
    struct Reverse r = va_arg(ap, struct Reverse);
    double x = va_arg(ap, double);
    int y = va_arg(ap, int);
    va_end(ap);
    return (struct Large){a + b + c + d + e, s.tail.n + y,
                          s.a + s.tail.b + r.u.d + r.x + x};
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"#include "records.h"
int main(void) {
    struct Sample s = {1, {2, 3}};
    struct Reverse r = {{4}, 5};
    struct Vector v = {{6, 7, 8}};
    struct Sample (*fn)(struct Reverse, struct Sample) = transform;
    struct Reverse t = swap(fn(r, s));
    if (t.u.d != 12 || t.x != 4) return 1;
    struct Vector w = shift(v, (struct Flags){2}, (union Choice){3});
    if (w.x[0] != 8 || w.x[1] != 7 || w.x[2] != 11) return 2;
    struct Large l = build(1, 2, 3, 4, s, 5, r, 6., 7);
    if (l.x != 15 || l.y != 10 || l.z != 18) return 3;
    struct Pair p = collect(0, s, r, v, (struct Pair){9, 10}, l, 11);
    if (p.x != 24 || p.y != 85) return 4;
    union Choice u = {.pair = {2, 3}};
    u = select_pair(1., 2., 3., 4., 5., 6., 7., v, u, 1);
    if (u.pair[0] != 15 || u.pair[1] != 33) return 5;
    return 42;
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn vla_parameters_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("vla_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("library.c"),
        r#"
struct result { long values[3]; };
struct result inspect(int a, int b, int c, int d, int e, int n, int v[][n]) {
    return (struct result){{sizeof *v, v[1][n-1], a+b+c+d+e}};
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"
struct result { long values[3]; };
struct result inspect(int, int, int, int, int, int, int [*][*]);
int main(void) {
    int n = 5;
    int a[2][n];
    a[1][4] = 7;
    struct result r = inspect(1, 2, 3, 4, 5, n, a);
    return r.values[0] + r.values[1] + r.values[2];
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn packed_records_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("packed_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("packed.h"),
        r#"
#include <sys/epoll.h>
struct __attribute__((packed)) small { char tag; int value; };
struct aligned { char pad[3]; struct small item; };
struct array { struct small items[2]; };
struct __attribute__((packed)) tail { int value; char tag; };
struct pair { struct tail items[2]; };
struct pair reverse(struct pair p);
struct real { long double value; } __attribute__((packed));
struct real shift(int a, int b, int c, int d, int e, int f, int g, struct real x);
struct epoll_event combine(struct epoll_event first, int n, ...);
struct aligned adjust(struct aligned x, struct array y);
"#,
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"
#include "packed.h"
#include <stdarg.h>
struct epoll_event combine(struct epoll_event first, int n, ...) {
    va_list ap;
    va_start(ap, n);
    struct epoll_event other = va_arg(ap, struct epoll_event);
    first.events |= other.events;
    first.data.u64 += n + other.data.u64 + va_arg(ap, int);
    va_end(ap);
    return first;
}
struct real shift(int a, int b, int c, int d, int e, int f, int g, struct real x) {
    x.value += g;
    return x;
}
struct pair reverse(struct pair p) {
    return (struct pair){{p.items[1], p.items[0]}};
}
struct aligned adjust(struct aligned x, struct array y) {
    x.item.value += y.items[0].value + y.items[1].value;
    return x;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"
#include "packed.h"
int main(void) {
    struct epoll_event a = {EPOLLIN, {.u64 = 1UL << 60}};
    struct epoll_event b = {EPOLLOUT, {.u64 = 19}};
    struct epoll_event result = combine(a, 20, b, 3);
    if (result.events != (EPOLLIN | EPOLLOUT)) return 1;
    if (result.data.u64 != (1UL << 60) + 42) return 2;
    struct pair p = {{{123, 4}, {567, 8}}};
    p = reverse(p);
    if (p.items[0].value != 567 || p.items[1].tag != 4) return 3;
    struct real r = {0x1p-60L};
    if (shift(1, 2, 3, 4, 5, 6, 7, r).value - 7 != r.value) return 4;
    // The int at offset 1 in small lands at offset 4 in aligned.
    struct aligned x = {{0}, {1, 7}};
    struct array y = {{{2, 15}, {3, 20}}};
    return adjust(x, y).item.value;
}
"#,
    )
    .unwrap();
    check_objects(&dir, 42, b"");
}

#[test]
fn atomic_members_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("atomic_abi");
    fs::create_dir_all(&dir).unwrap();
    // Atomic floating members travel in SSE registers like plain ones.
    fs::write(
        dir.join("atomic.h"),
        r#"struct floats { _Atomic float a; float b; };
struct mixed { _Atomic double d; _Atomic int n; };
struct array { _Atomic float items[2]; double d; };
typedef _Atomic double real;
double sum(struct floats f, struct array a, real d);
struct mixed twice(struct mixed m);
"#,
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"#include "atomic.h"
double sum(struct floats f, struct array a, real d) {
    return f.a + f.b * 2 + a.items[0] * 3 + a.items[1] * 4 + a.d * 5 + d;
}
struct mixed twice(struct mixed m) {
    m.d = m.d * 2;
    m.n++;
    return m;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"#include "atomic.h"
int main(void) {
    struct floats f = {1, 2};
    struct array a = {{3, 4}, 5};
    struct mixed m = {1.25, 9};
    real d = -25;
    m = twice(m);
    if (m.d != 2.5 || m.n != 10) return 1;
    return sum(f, a, d) + 7;
}
"#,
    )
    .unwrap();
    // 1 + 4 + 9 + 16 + 25 - 25 + 7
    check_objects(&dir, 37, b"");
}

#[test]
fn mixed_calls_and_va_lists_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mixed_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("library.c"),
        "\
#include <stdarg.h>
double remaining(va_list args);
double mix(float (*op)(double, int), float scale, unsigned long base,
           int tag, double shift, ...) {
    va_list args, copy;
    va_start(args, shift);
    double x = va_arg(args, double);
    va_copy(copy, args);
    int n = va_arg(args, int);
    long big = va_arg(args, long);
    double rest = remaining(copy);
    va_end(copy);
    va_end(args);
    if (tag != 7 || base != 9000000000UL || big != -8000000000L) return -1;
    return op(x, n) + scale + shift + rest;
}
",
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        "\
#include <stdarg.h>
#include <stdio.h>
double mix(float (*op)(double, int), float scale, unsigned long base,
           int tag, double shift, ...);
float add(double x, int n) { return x + n; }
double remaining(va_list args) {
    if (va_arg(args, int) != 5 || va_arg(args, long) != -8000000000L) return -2;
    double sum = 0;
    for (int i = 1; i <= 7; ++i) {
        int n = va_arg(args, int);
        double x = va_arg(args, double);
        if (n != -i || x != i) return -3;
        sum += x;
    }
    return va_arg(args, int) == 123 ? sum : -4;
}
int main(void) {
    double value = mix(add, 1.25f, 9000000000UL, 7, 3.5, 4.5f, 5, -8000000000L,
                       -1, 1., -2, 2., -3, 3., -4, 4., -5, 5., -6, 6., -7, 7., 123);
    printf(\"%.2f\\n\", value);
    return value != 42.25;
}
",
    )
    .unwrap();
    check_objects(&dir, 0, b"42.25\n");
}

#[test]
fn long_double_calls_and_va_lists_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("extended_abi");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("shared.h"),
        r#"
#include <stdarg.h>
struct scalar { long double value; };
struct pair { int tag; long double value; };
union overlay { long double value; double d; };
union words { long double value; unsigned long halves[2]; };
struct scalar increase(struct scalar x);
struct pair shift(struct pair x);
union overlay flip(union overlay x);
union words swap_words(union words x);
union conflict { long double value; double d; unsigned long halves[2]; };
union conflict modify(union conflict x);
struct padded { long tag; long double tail[0]; };
struct padded bump(struct padded x, int n, double d);
long double tail(va_list ap);
long double mix(int a, int b, int c, int d, int e, int f, int g,
                long double x, double y, int h, ...);
"#,
    )
    .unwrap();
    fs::write(
        dir.join("library.c"),
        r#"
#include "shared.h"
struct scalar increase(struct scalar x) { x.value++; return x; }
union conflict modify(union conflict x) { x.value *= 2; return x; }
struct padded bump(struct padded x, int n, double d) { x.tag += n + d; return x; }
struct pair shift(struct pair x) { x.value += x.tag; return x; }
union overlay flip(union overlay x) { x.value = -x.value; return x; }
union words swap_words(union words x) {
    unsigned long tmp = x.halves[0];
    x.halves[0] = x.halves[1];
    x.halves[1] = tmp;
    return x;
}
long double mix(int a, int b, int c, int d, int e, int f, int g,
                long double x, double y, int h, ...) {
    if (a+b+c+d+e+f+g != 28 || h != 8 || y != 2.5) return -1;
    va_list ap, copy;
    va_start(ap, h);
    long double extra = va_arg(ap, long double);
    if (va_arg(ap, int) != 9) return -2;
    va_copy(copy, ap);
    long double total = tail(copy);
    va_end(copy);
    struct scalar s = va_arg(ap, struct scalar);
    va_end(ap);
    if (s.value != 0.125L) return -3;
    return (x - 0x1p63L) + extra + total;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("caller.c"),
        r#"
#include "shared.h"
#include <stdio.h>
long double tail(va_list ap) {
    struct scalar s = va_arg(ap, struct scalar);
    double d = va_arg(ap, double);
    int tag = va_arg(ap, int);
    struct pair p = va_arg(ap, struct pair);
    long double z = va_arg(ap, long double);
    if (tag != 10 || p.tag != 11) return -4;
    return s.value + p.value + d + z;
}
int main(void) {
    struct scalar s = {0x1p63L};
    struct pair p = {11, 12.5L};
    union overlay u = {4.25L};
    union words w = {.halves = {1, 2}};
    union conflict c = {1.25L};
    struct padded h = {5};
    if (bump(h, 6, 7.0).tag != 18 || modify(c).value != 2.5L) return 2;
    w = swap_words(w);
    if (w.halves[0] != 2 || w.halves[1] != 1) return 1;
    long double (*fp)(int,int,int,int,int,int,int,long double,double,int,...) = mix;
    long double sum = fp(1,2,3,4,5,6,7, increase(s).value, 2.5, 8,
                         flip(u).value, 9, (struct scalar){0.125L}, 3.0, 10, shift(p), 2.0L);
    printf("%.3Lf\n", sum);
    return sum != 25.375L;
}
"#,
    )
    .unwrap();
    check_objects(&dir, 0, b"25.375\n");
}

fn check_objects(dir: &Path, code: i32, stdout: &[u8]) {
    for (a, b) in [(KQCC, "gcc"), ("gcc", KQCC), (KQCC, KQCC)] {
        for (compiler, file) in [(a, "library.c"), (b, "caller.c")] {
            let result = run(Command::new(compiler).current_dir(dir).args(["-c", file]));
            assert!(
                result.status.success(),
                "{compiler} {file}: {}",
                text(&result.stderr)
            );
        }
        for linker in ["gcc", KQCC] {
            let mut command = Command::new(linker);
            if linker == KQCC {
                command.env("PATH", "");
            } else {
                command.arg("-no-pie");
            }
            let result =
                run(command
                    .current_dir(dir)
                    .args(["library.o", "caller.o", "-o", "linked"]));
            assert!(
                result.status.success(),
                "{linker}: {}",
                text(&result.stderr)
            );
            let result = run_program(&dir.join("linked"));
            assert_eq!(result.status.code(), Some(code));
            assert_eq!(result.stdout, stdout);
        }
    }
}

#[test]
fn link_failure_preserves_previous_output() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("link_failure");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("input.c"),
        "extern int missing(void); int main(void) { return missing(); }",
    )
    .unwrap();
    fs::write(dir.join("old"), "previous").unwrap();
    let result = run(Command::new(KQCC)
        .current_dir(&dir)
        .args(["input.c", "-o", "old"]));
    assert_eq!(result.status.code(), Some(1));
    assert!(text(&result.stderr).contains("missing"));
    assert_eq!(fs::read(dir.join("old")).unwrap(), b"previous");
}

#[test]
fn protect_included_headers_from_output_and_cache_writes() {
    let dir = incremental_dir("header-output");
    let source = "#define VALUE 42\n";
    fs::write(dir.join("value.h"), source).unwrap();
    fs::write(dir.join("nested.h"), "#include \"value.h\"\n").unwrap();
    fs::write(
        dir.join("unit.c"),
        "#include \"nested.h\"\nint main(void) {return VALUE;}",
    )
    .unwrap();
    for mode in [vec![], vec!["-c"], vec!["-E"]] {
        let mut args = mode;
        args.extend(["unit.c", "-o", "value.h"]);
        let result = driver(&dir, &args);
        assert_eq!(result.status.code(), Some(1));
        assert!(text(&result.stderr).contains("input and output are the same file"));
        assert_eq!(fs::read_to_string(dir.join("value.h")).unwrap(), source);
    }

    fs::write(dir.join("other.c"), "int other(void){return 1;}").unwrap();
    incremental_build(&dir, &["-c", "other.c"], 1, 0);
    // The build only appends to its counts, and never to a source.
    let counts = dir.join("cache/kqcc-usage");
    fs::remove_file(&counts).unwrap();
    fs::hard_link(dir.join("value.h"), &counts).unwrap();
    let path = fs::read_dir(dir.join("cache"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some())
        .unwrap();
    fs::remove_file(&path).unwrap();
    fs::hard_link(dir.join("value.h"), &path).unwrap();
    for jobs in ["-j1", "-j2"] {
        let result = driver(
            &dir,
            &[
                "--incremental",
                "cache",
                "--verify-objects",
                jobs,
                "other.c",
                "unit.c",
            ],
        );
        assert_eq!(result.status.code(), Some(1));
        assert!(text(&result.stderr).contains("input and output are the same file"));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
}

#[test]
fn option_values_can_look_like_help_or_version() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("option-values");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("input.c"), "int main(void) {return 42;}").unwrap();
    for flag in ["--version", "--help", "-h", "-V"] {
        let query = driver(&dir, &[flag]);
        assert!(query.status.success() && !query.stdout.is_empty());
        let build = driver(&dir, &["input.c", "-o", flag]);
        assert!(build.status.success() && build.stdout.is_empty());
        assert_eq!(run_program(&dir.join(flag)).status.code(), Some(42));
    }
    let invalid = driver(&dir, &["-j", "--help", "input.c"]);
    assert_eq!(invalid.status.code(), Some(2));
}

#[test]
fn invalid_utf8_in_literals_is_rejected() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("literal-encoding");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("bad.c"), b"char text[] = u8\"\xff\";\n").unwrap();
    let result = driver(&dir, &["-c", "bad.c"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(text(&result.stderr).contains("bad.c:1:18: error: invalid UTF-8 in literal"));
}

#[test]
fn non_utf8_arguments_report_a_command_line_error() {
    use std::os::unix::ffi::OsStrExt;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("argument-encoding");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join(std::ffi::OsStr::from_bytes(b"input-\xff.c"));
    fs::write(&input, "int main(void) {return 1;}").unwrap();
    let result = run(Command::new(KQCC).current_dir(&dir).arg(input));
    assert_eq!(result.status.code(), Some(2));
    assert!(text(&result.stderr).contains("valid UTF-8"));
}

#[test]
fn output_cannot_replace_source() {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let src = tmp.join("collision.c");
    let hard = tmp.join("collision.hard");
    let link = tmp.join("collision.link");
    let source = b"int main(void) { return 42; }";
    fs::write(&src, source).unwrap();
    let _ = fs::remove_file(&hard);
    let _ = fs::remove_file(&link);
    fs::hard_link(&src, &hard).unwrap();
    std::os::unix::fs::symlink(&src, &link).unwrap();
    for path in [&src, &hard, &link] {
        let result = run(Command::new(KQCC).arg(&src).arg("-o").arg(path));
        assert_eq!(result.status.code(), Some(1));
        assert!(text(&result.stderr).contains("input and output are the same file"));
        assert_eq!(fs::read(path).unwrap(), source);
    }
}

#[test]
fn failed_write_preserves_previous_output() {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let dir = tmp.join("write-failure");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("write_failure.c");
    let exe = dir.join("write_failure.kqcc");
    let body = "x++;".repeat(300);
    fs::write(
        &src,
        format!("int main(void) {{ int x = 0; {body} return x; }}"),
    )
    .unwrap();
    fs::write(&exe, b"previous output").unwrap();

    // Limit writes in the child only. Ignoring SIGXFSZ makes write return
    // an error after a partial write instead of terminating the compiler.
    let result = run(Command::new("sh")
        .args([
            "-c",
            "ulimit -f 1 && trap '' XFSZ && exec \"$@\"",
            "sh",
            KQCC,
        ])
        .arg(&src)
        .arg("-o")
        .arg(&exe));
    assert_eq!(result.status.code(), Some(1), "{}", text(&result.stderr));
    assert!(text(&result.stderr).contains("cannot write"));
    assert_eq!(fs::read(&exe).unwrap(), b"previous output");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);

    let result = run(Command::new(KQCC).arg(&src).arg("-o").arg(&exe));
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert_eq!(run_program(&exe).status.code(), Some(44));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
}

/// Compiles `source` with kqcc and returns the compiler's result and, when
/// it succeeded, the exit status of the program.
fn compile_and_run(name: &str, source: &str) -> (Output, Option<i32>) {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let src = tmp.join(format!("{name}.c"));
    let exe = tmp.join(format!("{name}.generated"));
    fs::write(&src, source).unwrap();

    let compile = run(Command::new(KQCC).arg(&src).arg("-o").arg(&exe));
    let status = compile
        .status
        .success()
        .then(|| run_program(&exe).status.code().unwrap());
    (compile, status)
}

/// Sources that nest far deeper than a person would write, built here
/// because they are too repetitive to keep as files. Up to the limit they
/// must compile; past it they must be rejected, not overflow the stack.
#[test]
fn deep_nesting_is_compiled_or_rejected() {
    const LIMIT: usize = 10_000;
    let wrap = |body: &str| format!("int main(void) {{ {body} }}\n");

    let parentheses = |n: usize| wrap(&format!("return {}7{};", "(".repeat(n), ")".repeat(n)));
    let sum = |n: usize| wrap(&format!("return 1{};", " + 1".repeat(n)));
    // The two chains are parsed separately, but codegen visits both on
    // one recursive path down the left operand.
    let mixed = |n: usize| {
        let inner = " + 0".repeat(n / 2);
        let outer = ", 7".repeat(n - n / 2);
        wrap(&format!("return (1{inner}){outer};"))
    };
    let nested_sums = |n: usize| {
        let half = " + 0".repeat(n / 2);
        wrap(&format!("return (3{half}){half};"))
    };
    let negations = |n: usize| wrap(&format!("return {}1;", "!".repeat(n)));
    let assignments = |n: usize| wrap(&format!("int x; return {}3;", "x = ".repeat(n)));
    let blocks = |n: usize| wrap(&format!("{}return 9;{}", "{".repeat(n), "}".repeat(n)));
    let else_ifs = |n: usize| {
        let chain: String = (0..n)
            .map(|i| format!("if (x == {i}) x = 0; else "))
            .collect();
        wrap(&format!("int x = -1; {chain}x = 5; return x;"))
    };

    type Case<'a> = (&'a str, &'a dyn Fn(usize) -> String, i32);
    let cases: [Case; 8] = [
        ("mixed", &mixed, 7),
        ("nested_sums", &nested_sums, 3),
        ("parentheses", &parentheses, 7),
        ("sum", &sum, (1 + (LIMIT - 100) as i32) % 256),
        ("negations", &negations, 1),
        ("assignments", &assignments, 3),
        ("blocks", &blocks, 9),
        ("else_ifs", &else_ifs, 5),
    ];

    for (name, source, expected) in cases {
        // Each case has a few levels of its own around the repeated part.
        let (compile, status) = compile_and_run(&format!("deep_{name}"), &source(LIMIT - 100));
        assert!(
            compile.status.success(),
            "{name} below the limit: {}",
            text(&compile.stderr)
        );
        assert_eq!(status, Some(expected), "{name} below the limit");

        let (compile, _) = compile_and_run(&format!("too_deep_{name}"), &source(LIMIT + 100));
        assert_eq!(compile.status.code(), Some(1), "{name} past the limit");
        assert!(
            text(&compile.stderr).contains("nesting is too deep"),
            "{name} past the limit: {}",
            text(&compile.stderr)
        );
    }
}

fn driver(dir: &Path, args: &[&str]) -> Output {
    run(Command::new(KQCC)
        .env("PATH", "")
        .current_dir(dir)
        .args(args))
}

fn incremental_build(dir: &Path, args: &[&str], emitted: usize, reused: usize) {
    let output = run(Command::new(KQCC)
        .current_dir(dir)
        .args(["--incremental", "cache", "--stats", "--verify-objects"])
        .args(args));
    let stats = text(&output.stderr);
    assert!(output.status.success(), "{args:?}\n{stats}");
    assert!(
        stats.contains(&format!("functions emitted: {emitted}\n")),
        "{stats}"
    );
    assert!(
        stats.contains(&format!("functions reused: {reused}\n")),
        "{stats}"
    );
}

fn incremental_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    if cache.exists() {
        fs::remove_dir_all(cache).unwrap();
    }
    dir
}

fn check_incremental_object(dir: &Path, skipped: usize) {
    let clean = driver(dir, &["-c", "input.c", "-o", "clean.o"]);
    assert!(clean.status.success(), "{}", text(&clean.stderr));
    let cached = driver(
        dir,
        &[
            "--incremental",
            "cache",
            "--stats",
            "--verify-objects",
            "-c",
            "input.c",
        ],
    );
    let stats = text(&cached.stderr);
    assert!(cached.status.success(), "{stats}");
    assert!(
        stats.starts_with(&format!("{}kqcc: stats (", text(&clean.stderr))),
        "{stats}"
    );
    assert!(
        stats.contains(&format!("function bodies skipped: {skipped}\n")),
        "{stats}"
    );
    assert_eq!(
        fs::read(dir.join("input.o")).unwrap(),
        fs::read(dir.join("clean.o")).unwrap()
    );
}

fn check_incremental_error(dir: &Path) {
    let clean = driver(dir, &["-c", "input.c"]);
    let cached = driver(dir, &["--incremental", "cache", "-c", "input.c"]);
    assert_eq!(clean.status.code(), Some(1));
    assert_eq!(cached.status, clean.status);
    assert_eq!(text(&cached.stderr), text(&clean.stderr));
}

// The validator must observe a real compilation, including diagnostics,
// regardless of what the previous record predicted.
fn check_object_decision(dir: &Path, flags: &[&str], decision: &str) {
    let mut args = vec!["-c", "input.c"];
    args.extend(flags);
    let clean = driver(dir, &args);
    assert!(clean.status.success(), "{}", text(&clean.stderr));
    let expected = fs::read(dir.join("input.o")).unwrap();
    args.extend(["--incremental", "cache", "--stats", "-o", "checked.o"]);
    let checked = driver(dir, &args);
    let report = text(&checked.stderr);
    assert!(checked.status.success(), "{report}");
    assert!(
        report.starts_with(&format!("{}kqcc: stats (", text(&clean.stderr))),
        "{report}"
    );
    assert!(
        report.contains(&format!("whole-object {decision}: 1\n")),
        "{report}"
    );
    assert!(report.contains("whole-object mismatches: 0\n"), "{report}");
    let hit = decision == "matches";
    assert!(
        report.contains(&format!("objects restored: {}\n", usize::from(hit))),
        "{report}"
    );
    assert!(
        report.contains(&format!("functions emitted: {}\n", usize::from(!hit))),
        "{report}"
    );
    assert_eq!(fs::read(dir.join("checked.o")).unwrap(), expected);
}

#[test]
fn header_edit_reuses_reads_but_rechecks_macros_layouts_and_inline_code() {
    let dir = incremental_dir("header-edits");
    fs::write(dir.join("input.c"), include_str!("run/pp_header_edits.c")).unwrap();
    let mut previous = Vec::new();
    for (add, fields, op, reads, result) in [
        (2, "x, y", "+", 0, 42),
        (3, "x, y", "+", 1, 43),
        (3, "y, x", "+", 1, 33),
        (3, "y, x", "-", 2, 27),
    ] {
        fs::write(
            dir.join("config.h"),
            format!("#define ADD {add}\nstruct pair {{ int {fields}; }};\n"),
        )
        .unwrap();
        fs::write(
            dir.join("operation.h"),
            format!("static inline int pick(struct pair *p) {{ return p->x {op} ADD; }}\n"),
        )
        .unwrap();
        let args = ["-DEDITS", "-c", "input.c"];
        assert!(driver(&dir, &args).status.success());
        let expected = fs::read(dir.join("input.o")).unwrap();
        assert_ne!(expected, previous);
        for (hits, reused) in [(0, reads), (1, 0)] {
            let mut flags = args.to_vec();
            flags.extend(["--incremental", "cache", "--stats"]);
            let build = driver(&dir, &flags);
            let report = text(&build.stderr);
            assert!(build.status.success(), "{report}");
            assert!(
                report.contains(&format!("objects restored: {hits}\n")),
                "{report}"
            );
            assert!(
                report.contains(&format!("validation reads reused: {reused}\n")),
                "{report}"
            );
            assert_eq!(fs::read(dir.join("input.o")).unwrap(), expected);
        }
        assert!(driver(&dir, &["input.o"]).status.success());
        assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(result));
        previous = expected;
    }
}

#[test]
fn restored_objects_preserve_warnings_inputs_and_parallel_order() {
    let dir = incremental_dir("restore");
    let header = dir.join("restore.h");
    fs::write(&header, "#define VALUE 42\n").unwrap();
    fs::write(dir.join("first.c"), include_str!("run/pp_restore.c")).unwrap();
    fs::write(dir.join("second.c"), "#warning second\nint second;").unwrap();
    let files = ["-c", "-DRESTORE", "first.c", "second.c"];
    let clean = driver(&dir, &files);
    assert!(clean.status.success());
    let objects = || ["first.o", "second.o"].map(|p| fs::read(dir.join(p)).unwrap());
    let expected = objects();
    let mut args = files.to_vec();
    args.extend(["--incremental", "cache", "-j2", "--stats"]);
    for hits in [0, 2, 2] {
        for p in ["first.o", "second.o"] {
            fs::remove_file(dir.join(p)).unwrap();
        }
        let result = driver(&dir, &args);
        let report = text(&result.stderr);
        assert!(result.status.success(), "{report}");
        assert!(report.starts_with(&format!("{}kqcc: stats (", text(&clean.stderr))));
        assert!(
            report.contains(&format!("objects restored: {hits}\n")),
            "{report}"
        );
        assert_eq!(objects(), expected);
    }
    let alias = driver(
        &dir,
        &[
            "--incremental",
            "cache",
            "-DRESTORE",
            "-c",
            "first.c",
            "-o",
            "restore.h",
        ],
    );
    assert!(!alias.status.success());
    assert!(text(&alias.stderr).contains("input and output are the same file"));
    assert_eq!(fs::read_to_string(header).unwrap(), "#define VALUE 42\n");
    let link = driver(
        &dir,
        &[
            "--incremental",
            "cache",
            "-DRESTORE",
            "--stats",
            "first.c",
            "second.c",
        ],
    );
    assert!(link.status.success(), "{}", text(&link.stderr));
    assert!(text(&link.stderr).contains("objects restored: 2\n"));
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
}

#[test]
fn interrupted_object_record_keeps_the_previous_entry() {
    let dir = incremental_dir("partial-object");
    let src = dir.join("input.c");
    let source = format!(
        "#define PP 1\n/*{}*/int main(void) {{ return 42; }}",
        " ".repeat(8192)
    );
    fs::write(&src, &source).unwrap();
    check_object_decision(&dir, &[], "misses");
    let record = fs::read_dir(dir.join("cache"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "check"))
        .unwrap();
    let original = fs::read(&record).unwrap();
    fs::write(&src, source.replace("42", "41")).unwrap();
    let failed = run(Command::new("sh").current_dir(&dir).args([
        "-c",
        "ulimit -f 2 && trap '' XFSZ && exec \"$@\"",
        "sh",
        KQCC,
        "--incremental",
        "cache",
        "-c",
        "input.c",
    ]));
    assert!(!failed.status.success());
    assert!(
        text(&failed.stderr).contains("cannot write validation cache"),
        "{}",
        text(&failed.stderr)
    );
    assert_eq!(fs::read(&record).unwrap(), original);
    fs::write(&src, source).unwrap();
    check_object_decision(&dir, &[], "matches");
    for broken in [&original[..50], &original[..original.len() - 1]] {
        fs::write(&record, broken).unwrap();
        check_object_decision(&dir, &[], "misses");
        check_object_decision(&dir, &[], "matches");
    }
}

#[test]
fn object_validation_checks_content_search_order_and_options() {
    let dir = incremental_dir("object-content");
    let source = include_str!("run/pp_object_inputs.c");
    let input = dir.join("input.c");
    fs::write(&input, source).unwrap();
    for name in ["early", "late"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    let early = dir.join("early/config.h");
    let optional = dir.join("optional_kqcc.h");
    for path in [&early, &optional] {
        if path.exists() {
            fs::remove_file(path).unwrap();
        }
    }
    fs::write(
        dir.join("late/config.h"),
        "#include \"value.h\"\n#warning config\n",
    )
    .unwrap();
    let value = dir.join("late/value.h");
    fs::write(&value, "#define ADD 2\n").unwrap();
    let flags = ["-Iearly", "-Ilate", "-DUSE_CONFIG"];
    let check = |decision| check_object_decision(&dir, &flags, decision);
    check("misses");
    check_object_decision(
        &dir,
        &["-I", "early", "-Ilate", "-D", "USE_CONFIG"],
        "matches",
    );

    let edit = |path: &Path, new: &str| {
        let before = path.metadata().unwrap();
        assert_eq!(before.len(), new.len() as u64);
        fs::write(path, new).unwrap();
        let modified = before.modified().unwrap();
        fs::File::open(path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(modified, path.metadata().unwrap().modified().unwrap());
        check("misses");
        check("matches");
    };
    edit(&input, &source.replace("40", "41"));
    edit(&value, "#define ADD 3\n");

    // Losing an input must still produce the clean diagnostic. Restoring it
    // should find the most recent successful record intact.
    fs::remove_file(&value).unwrap();
    let mut args = vec!["-c", "input.c"];
    args.extend(flags);
    let clean = driver(&dir, &args);
    args.extend(["--incremental", "cache"]);
    let failed = driver(&dir, &args);
    assert_eq!(clean.status.code(), Some(1));
    assert_eq!(failed.status, clean.status);
    assert_eq!(failed.stderr, clean.stderr);
    fs::write(&value, "#define ADD 3\n").unwrap();
    check("matches");

    fs::write(&early, "#define ADD 4\n").unwrap();
    check("misses");
    check("matches");
    fs::write(&optional, "// existence alone changes __has_include\n").unwrap();
    check("misses");
    fs::remove_file(&optional).unwrap();
    check("misses");
    let changed = ["-Iearly", "-Ilate", "-DUSE_CONFIG", "-DBASE=10"];
    check_object_decision(&dir, &changed, "misses");
    check_object_decision(&dir, &changed, "matches");
    check_object_decision(
        &dir,
        &["-Iearly", "-Ilate", "-DUSE_CONFIG", "-DBASE=10", "-UBASE"],
        "misses",
    );
}

#[test]
fn object_validation_replays_include_next_and_pragma_once_paths() {
    use std::os::unix::fs::symlink;
    let dir = incremental_dir("object-search");
    for name in ["a", "b", "c"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    fs::write(dir.join("a/chain.h"), "#include_next <chain.h>\n").unwrap();
    let body = "#pragma once\n+ 1\n";
    fs::write(dir.join("c/chain.h"), body).unwrap();
    let earlier = dir.join("b/chain.h");
    let alias = dir.join("other.h");
    for path in [&earlier, &alias] {
        if path.is_symlink() || path.exists() {
            fs::remove_file(path).unwrap();
        }
    }
    symlink("c/chain.h", &alias).unwrap();
    fs::write(
        dir.join("input.c"),
        "int main(void) { return 40\n#include <chain.h>\n#include \"other.h\"\n; }",
    )
    .unwrap();
    let check = |expected| check_object_decision(&dir, &["-Ia", "-Ib", "-Ic"], expected);
    check("misses");
    check("matches");
    // Same text, different path. The alias now contributes a second time.
    fs::write(&earlier, body).unwrap();
    check("misses");
    check("matches");
    fs::remove_file(&alias).unwrap();
    symlink("b/chain.h", alias).unwrap();
    check("misses");
}

#[test]
fn object_validation_tracks_clock_expansions_per_worker() {
    let dir = incremental_dir("object-clock");
    fs::write(dir.join("plain.c"), "#if 0\n__TIME__\n#endif\nint x;\n").unwrap();
    fs::write(
        dir.join("clock.h"),
        "#define JOIN(a,b) a ## b\n#define NOW JOIN(__TI, ME__)\n",
    )
    .unwrap();
    fs::write(
        dir.join("clock.c"),
        "#include \"clock.h\"\nchar time[] = NOW;\n",
    )
    .unwrap();
    fs::write(dir.join("date.c"), "char date[] = __DATE__;\n").unwrap();
    for (jobs, decision) in [("-j1", "misses"), ("-j3", "matches")] {
        let result = driver(
            &dir,
            &[
                "-c",
                jobs,
                "--incremental",
                "cache",
                "--stats",
                "plain.c",
                "clock.c",
                "date.c",
            ],
        );
        let report = text(&result.stderr);
        assert!(result.status.success(), "{report}");
        assert!(
            report.contains("whole-object time-dependent: 2\n"),
            "{report}"
        );
        assert!(
            report.contains(&format!("whole-object {decision}: 1\n")),
            "{report}"
        );
    }
}

#[test]
fn object_validation_tracks_compiler_identity_and_raw_sources() {
    let dir = incremental_dir("object-identity");
    fs::write(dir.join("input.c"), "int main(void) { return 42; }").unwrap();
    check_object_decision(&dir, &[], "misses");
    check_object_decision(&dir, &[], "matches");
    let other = dir.join("another-kqcc");
    // Copy in a child process. A test running in parallel could otherwise
    // fork while the copy is open for writing, and running it would fail
    // with ETXTBSY.
    let copy = run(Command::new("cp").arg(KQCC).arg(&other));
    assert!(copy.status.success(), "{}", text(&copy.stderr));
    let result = run(Command::new(other).current_dir(&dir).args([
        "--incremental",
        "cache",
        "--stats",
        "-c",
        "input.c",
    ]));
    let report = text(&result.stderr);
    assert!(result.status.success(), "{report}");
    assert!(report.contains("whole-object misses: 1\n"), "{report}");
    check_object_decision(&dir, &[], "misses");
    check_object_decision(&dir, &[], "matches");
}

#[test]
fn incremental_stats_separate_body_checks_from_code_reuse() {
    let dir = incremental_dir("incremental-stats");
    let build = |source: &str, counts: &[&str]| {
        fs::write(dir.join("input.c"), source).unwrap();
        let clean = driver(&dir, &["-c", "input.c", "-o", "clean.o"]);
        assert!(clean.status.success(), "{}", text(&clean.stderr));
        let cached = driver(
            &dir,
            &[
                "--incremental",
                "cache",
                "--stats",
                "--verify-objects",
                "-c",
                "input.c",
            ],
        );
        let report = text(&cached.stderr);
        assert!(cached.status.success(), "{report}");
        for expected in counts {
            assert!(
                report.lines().any(|line| line.trim() == *expected),
                "{report}"
            );
        }
        let time = |name: &str| {
            report
                .lines()
                .find_map(|line| line.trim().strip_prefix(name))
                .unwrap()
                .parse::<f64>()
                .unwrap()
        };
        assert!(
            time("function input validation: ") <= time("parsing (includes on-demand lexing): ")
        );
        let checks: f64 = [
            "object cache read",
            "object cache checksums",
            "recorded header lookup",
            "recorded header read",
        ]
        .iter()
        .map(|part| time(&format!("{part}: ")))
        .sum();
        // Each printed time is rounded separately.
        assert!(
            checks <= time("whole-object validation: ") + 0.01,
            "{report}"
        );
        let parts: f64 = ["read", "decode", "encode", "write"]
            .iter()
            .map(|part| time(&format!("function cache {part}: ")))
            .sum();
        // Five printed times rounded to the nearest microsecond.
        assert!(parts <= time("function cache: ") + 0.003);
        assert_eq!(
            fs::read(dir.join("input.o")).unwrap(),
            fs::read(dir.join("clean.o")).unwrap()
        );
    };
    let source = include_str!("run/incremental_stats.c");
    build(
        source,
        &["body misses (no entry): 3", "code misses (no entry): 3"],
    );
    build(
        source,
        &[
            "function bodies skipped: 2",
            "body misses (stateful): 1",
            "functions reused: 3",
        ],
    );
    let edit = source.replace("BONUS 2", "BONUS 3");
    build(
        &edit,
        &[
            "body misses (input): 1",
            "code misses (key): 1",
            "functions reused: 2",
        ],
    );
    build(
        &format!("int other;\n{edit}"),
        &["capsules reused: 2", "functions reused: 3"],
    );
}

#[test]
fn incremental_record_register_classes_follow_same_size_type_changes() {
    let dir = incremental_dir("incremental-record");
    let source = include_str!("run/record_incremental.c");
    for ty in ["double", "long"] {
        fs::write(dir.join("input.c"), source.replace("double", ty)).unwrap();
        check_incremental_object(&dir, 0);
        check_incremental_object(&dir, 2);
    }
}

#[test]
fn incremental_parsing_validates_declarations_and_replays_references() {
    let dir = incremental_dir("incremental-parsing");
    let file = dir.join("input.c");
    let source = include_str!("run/incremental_parsing.c");
    fs::write(&file, source).unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 3);
    incremental_build(&dir, &["input.c"], 3, 3);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));

    // A longer body shifts the other definitions without changing their context.
    let edited = source.replace("op(input) + 2", "op(input) + twice(3)");
    fs::write(&file, &edited).unwrap();
    check_incremental_object(&dir, 2);
    check_incremental_object(&dir, 3);
    let changed = edited.replace("typedef int", "typedef long");
    fs::write(&file, &changed).unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 3);
    fs::write(&file, changed.replace("twice(Value);", "twice(double);")).unwrap();
    check_incremental_error(&dir);
    fs::write(&file, changed.replace("Value input", "Value other")).unwrap();
    check_incremental_error(&dir);
    fs::write(&file, changed).unwrap();
    check_incremental_object(&dir, 3);
}

#[test]
fn command_line_macros_can_be_redefined_with_a_warning() {
    let dir = incremental_dir("redefined-macro");
    let header = "#define MODE\n#define SAME 1\n#define VALUE 5\n";
    fs::write(dir.join("config.h"), header).unwrap();
    let source =
        "#include \"config.h\"\n#define VALUE 5\nint main(void) { return VALUE MODE + SAME; }\n";
    fs::write(dir.join("input.c"), source).unwrap();
    let args = ["-DMODE", "-DSAME", "-DVALUE=3", "input.c"];
    let clean = driver(&dir, &args);
    assert!(clean.status.success(), "{}", text(&clean.stderr));
    assert_eq!(
        text(&clean.stderr),
        "config.h:1: warning: 'MODE' redefined\n\
         config.h:3: warning: 'VALUE' redefined\n"
    );
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(6));
    for _ in 0..2 {
        let mut cached = args.to_vec();
        cached.extend(["-c", "--incremental", "cache"]);
        let cached = driver(&dir, &cached);
        assert!(cached.status.success());
        assert_eq!(text(&cached.stderr), text(&clean.stderr));
    }
    // A second change is still an error.
    fs::write(dir.join("input.c"), "#define MODE 2\n#define MODE 3\n").unwrap();
    let twice = driver(&dir, &["-DMODE", "-c", "input.c"]);
    assert!(text(&twice.stderr).contains("error: redefinition of macro 'MODE'"));
}

// A cached build must agree with a clean one after each edit, whether the
// edit changes an extension or only moves the functions that use it.
#[test]
fn incremental_builds_follow_edits_to_gnu_extensions() {
    let dir = incremental_dir("incremental-extensions");
    let input = dir.join("input.c");
    let rest = "int unrelated(int n) { return n + 1; }\n";
    for (before, after) in [
        (
            "int n; int f(void) { return n += 2; }",
            "_Atomic int n; int f(void) { return n += 2; }",
        ),
        (
            "struct s { int *p; }; int f(struct s *s) { return *s->p++; }",
            "struct s { int *_Atomic p; }; int f(struct s *s) { return *s->p++; }",
        ),
        (
            "void f(int *p) { __atomic_store_n(p, 1, 3); }",
            "void f(int *p) { __atomic_store_n(p, 1, 5); }",
        ),
        (
            "short n; int f(void) { return __sync_fetch_and_or(&n, 1); }",
            "int n; int f(void) { return __sync_fetch_and_or(&n, 1); }",
        ),
        (
            "int g(void); long f(void) { __auto_type x = g(); return ({ x; }); }",
            "char g(void); long f(void) { __auto_type x = g(); return ({ x; }); }",
        ),
        (
            "static int n; int f(void) { return ++n; }",
            "static __thread int n; int f(void) { return ++n; }",
        ),
        (
            "extern __thread int n; int f(void) { return n; } __thread int n = 1;",
            "extern __thread int n; int f(void) { return n; } __thread int m, n = 2;",
        ),
        (
            "int f(void) { static __thread int n; return ++n; }",
            "int f(void) { static __thread int m, n; return ++n; }",
        ),
        (
            "int f(void) { return L\"ab\"[1]; } int g(void) { return *\"z\"; }",
            "int f(void) { return u\"ab\"[1]; } int g(void) { return *\"z\"; }",
        ),
        (
            "int f(int n) { static void *t[] = {&&a, &&b}; goto *t[n]; a: return 1; b: return 2; }",
            "int f(int n) { static void *t[] = {&&b, &&a}; goto *t[n]; a: return 1; b: return 2; }",
        ),
        (
            "int f(int n) { static void *t[] = {&&a, &&b}; goto *t[n]; a: n++; b: return n; }",
            "int f(int n) { static void *t[] = {&&a, &&b}; goto *t[n]; a: n += 300; b: return n; }",
        ),
        (
            "int n; void f(void **p) { *p = &&a; goto *p[n]; a: n = 1; }",
            "int n; void f(void **p) { *p = &&b; goto *p[n]; a: n = 1; b: n = 2; }",
        ),
        (
            "int f(int n) { switch (n) { case 1 ... 5: return 1; } return 0; }",
            "int f(int n) { switch (n) { case 1 ... 6: return 1; } return 0; }",
        ),
        (
            "#pragma pack(1)\nstruct s { char a; int b; };\nint f(struct s *s) { return s->b; }",
            "#pragma pack()\nstruct s { char a; int b; };\nint f(struct s *s) { return s->b; }",
        ),
        (
            "enum e; int f(enum e *p); enum e { A, B }; int g(void) { return B; }",
            "enum e; int f(enum e *p); enum e { A, C, B }; int g(void) { return B; }",
        ),
        (
            "typedef int T; int f(long a, T *r) { return __builtin_add_overflow(a, 1, r); }",
            "typedef unsigned T; int f(long a, T *r) { return __builtin_add_overflow(a, 1, r); }",
        ),
        (
            "enum a { A }; enum b { B }; typedef enum a T; int f(void) { return __builtin_types_compatible_p(T, enum b); }",
            "enum a { A }; enum b { B }; typedef enum b T; int f(void) { return __builtin_types_compatible_p(T, enum b); }",
        ),
        (
            "enum a { A }; enum b { B }; enum a x; int f(void) { return __builtin_types_compatible_p(typeof(x), enum b); }",
            "enum a { A }; enum b { B }; unsigned x; int f(void) { return __builtin_types_compatible_p(typeof(x), enum b); }",
        ),
        (
            "typedef int T; int f(void) { return __builtin_types_compatible_p(T, int); }",
            "typedef long T; int f(void) { return __builtin_types_compatible_p(T, int); }",
        ),
    ] {
        for source in [
            format!("{before}\n{rest}"),
            format!("{after}\n{rest}"),
            format!("\nstatic int shift = 1;\n{after}\n{rest}"),
            format!("{before}\n{rest}"),
        ] {
            fs::write(&input, &source).unwrap();
            let clean = driver(&dir, &["-c", "input.c", "-o", "clean.o"]);
            assert!(clean.status.success(), "{source}{}", text(&clean.stderr));
            let args = [
                "--incremental",
                "cache",
                "--verify-objects",
                "-c",
                "input.c",
            ];
            for _ in 0..2 {
                let cached = driver(&dir, &args);
                assert!(cached.status.success(), "{source}{}", text(&cached.stderr));
                assert_eq!(
                    fs::read(dir.join("input.o")).unwrap(),
                    fs::read(dir.join("clean.o")).unwrap(),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn incremental_parsing_keeps_static_function_diagnostics() {
    let dir = incremental_dir("incremental-static");
    let source = include_str!("errors/incremental_static_call.c");
    let file = dir.join("input.c");
    fs::write(
        &file,
        format!("{source}static int twice(int n) {{ return n * 2; }}"),
    )
    .unwrap();
    check_incremental_object(&dir, 0);
    fs::write(&file, source).unwrap();
    check_incremental_error(&dir);
}

#[test]
fn incremental_parsing_rebuilds_static_data_and_block_declarations() {
    let dir = incremental_dir("incremental-data");
    let file = dir.join("input.c");
    let source = include_str!("run/incremental_data.c");
    fs::write(&file, source).unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 2);
    fs::write(&file, source.replace("ab", "longer")).unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 2);
}

#[test]
fn incremental_parsing_compares_token_boundaries_and_replays_partial_matches() {
    let dir = incremental_dir("incremental-stream");
    let file = dir.join("input.c");
    let source = include_str!("run/pp_incremental_tokens.c").replace(
        "return TWICE",
        &format!("{}\n#warning once\nreturn TWICE", "x += 0; ".repeat(200)),
    );
    fs::write(&file, &source).unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 2);
    // Identical spelling bytes, different token boundaries.
    fs::write(&file, source.replace("+ +", "++")).unwrap();
    check_incremental_error(&dir);
    fs::write(&file, source.replace("ADD 2", "ADD missing")).unwrap();
    check_incremental_error(&dir);
    fs::write(&file, source.replace("ADD 2", "ADD 3")).unwrap();
    check_incremental_object(&dir, 1);
    check_incremental_object(&dir, 2);
}

#[test]
fn incremental_rebinds_calls_and_addresses_in_executables_and_objects() {
    let dir = incremental_dir("incremental");
    fs::write(dir.join("input.c"), include_str!("run/incremental.c")).unwrap();
    incremental_build(&dir, &["input.c"], 3, 0);
    incremental_build(&dir, &["input.c"], 3, 3);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));

    // The new function shifts all function IDs. step changes size and
    // both address spaces move, but apply and main can still be reused.
    incremental_build(&dir, &["-DMOVE", "input.c"], 4, 2);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(41));
    incremental_build(&dir, &["-c", "-DMOVE", "input.c"], 4, 4);
    for (mode, file) in [(&[][..], "a.out"), (&["-c"][..], "input.o")] {
        let cached = fs::read(dir.join(file)).unwrap();
        let result = run(Command::new(KQCC)
            .current_dir(&dir)
            .args(mode)
            .args(["-DMOVE", "input.c"]));
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(cached, fs::read(dir.join(file)).unwrap());
    }
    // A second edit must retain the cached changes to extra and step.
    let edited = include_str!("run/incremental.c").replace("apply(2)", "apply(3)");
    fs::write(dir.join("input.c"), edited).unwrap();
    incremental_build(&dir, &["-DMOVE", "input.c"], 4, 3);
    incremental_build(&dir, &["-DMOVE", "input.c"], 4, 4);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(43));
}

#[test]
fn incremental_checks_header_dependencies_and_preserves_diagnostics() {
    let dir = incremental_dir("incremental-headers");
    fs::write(dir.join("value.h"), "struct S { int x; };\n#define ADD 2\n").unwrap();
    fs::write(
        dir.join("lib.c"),
        "#include \"value.h\"\nint size(void) { return sizeof(struct S); }
int read(struct S *p) { return p->x + ADD; }
int constant(void) { return 7; }",
    )
    .unwrap();
    fs::write(
        dir.join("main.c"),
        "#include \"value.h\"\nint size(void); int read(struct S *);
struct S s = { .x = 36 };
int main(void) { return read(&s) + size(); }",
    )
    .unwrap();
    let args = ["-j2", "main.c", "lib.c"];
    incremental_build(&dir, &args, 4, 0);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    fs::write(dir.join("value.h"), "struct S { int x; };\n#define ADD 3\n").unwrap();
    incremental_build(&dir, &args, 4, 3);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(43));
    // The new object width also changes the tree for &s in main.
    fs::write(
        dir.join("value.h"),
        "struct S { long y; int x; };\n#define ADD 3\n",
    )
    .unwrap();
    incremental_build(&dir, &args, 4, 1);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(55));

    let good = fs::read(dir.join("lib.c")).unwrap();
    fs::write(
        dir.join("lib.c"),
        "int constant(void) { return 8; } int bad(void) { return missing; }",
    )
    .unwrap();
    let failed = driver(&dir, &["--incremental", "cache", "-c", "lib.c"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(text(&failed.stderr).contains("undeclared variable 'missing'"));
    fs::write(dir.join("lib.c"), good).unwrap();
    incremental_build(&dir, &["-j1", "lib.c", "main.c"], 4, 4);
}

#[test]
fn incremental_replacement_preserves_inputs_and_read_errors() {
    let dir = incremental_dir("incremental-inputs");
    fs::write(dir.join("file.c"), "int main(void) { return 1; }").unwrap();
    incremental_build(&dir, &["file.c"], 1, 0);
    fs::write(dir.join("file.c"), "int main(void) { return 2; }").unwrap();
    let failed = driver(&dir, &["--incremental", "cache", "file.c", "absent.c"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(text(&failed.stderr).contains("cannot read 'absent.c'"));

    // A snapshot can alias another worker's input through a hard link.
    let snapshot = fs::read_dir(dir.join("cache"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::remove_file(&snapshot).unwrap();
    fs::write(dir.join("other.c"), "int other;").unwrap();
    fs::hard_link(dir.join("other.c"), &snapshot).unwrap();
    let failed = driver(
        &dir,
        &["--incremental", "cache", "-j2", "file.c", "other.c"],
    );
    assert_eq!(failed.status.code(), Some(1));
    assert!(text(&failed.stderr).contains("input and output are the same file"));
    assert_eq!(fs::read(snapshot).unwrap(), b"int other;");
}

#[test]
fn incremental_ignores_damaged_snapshots_and_skips_preprocessing_only() {
    let dir = incremental_dir("incremental-cache");
    fs::write(dir.join("input.c"), "int main(void) { return 42; }").unwrap();
    let missing = driver(&dir, &["input.c", "--incremental"]);
    assert_eq!(missing.status.code(), Some(2));
    incremental_build(&dir, &["-E", "input.c"], 0, 0);
    assert!(!dir.join("cache").exists());
    incremental_build(&dir, &["input.c"], 1, 0);
    let path = fs::read_dir(dir.join("cache"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    for damaged in [&bytes[..], &bytes[..3]] {
        fs::write(&path, damaged).unwrap();
        let result = driver(&dir, &["--incremental", "cache", "--stats", "input.c"]);
        let stats = text(&result.stderr);
        assert!(result.status.success(), "{stats}");
        assert!(
            stats.contains("rejected function snapshots: 1\n"),
            "{stats}"
        );
        assert!(stats.contains("code misses (no entry): 1\n"), "{stats}");
        incremental_build(&dir, &["input.c"], 1, 1);
        assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    }
}

#[test]
fn parenthesized_operands_are_scanned_once() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("parentheses");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("input.c"),
        "int f(int x) { return ((int)(x)) + sizeof(x); }\n",
    )
    .unwrap();
    let result = driver(&dir, &["--stats", "-c", "input.c"]);
    let stats = text(&result.stderr);
    assert!(result.status.success(), "{stats}");
    assert!(stats.contains("tokens scanned: 23\n"), "{stats}");
}

#[test]
fn stats_combine_workers_without_changing_output() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("stats");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("value.h"), "#define VALUE 42\n").unwrap();
    fs::write(
        dir.join("value.c"),
        "#include \"value.h\"\nint value(void) { return VALUE; }\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.c"),
        "int value(void); int main(void) { return value(); }\n",
    )
    .unwrap();

    let plain = driver(&dir, &["-E", "value.c"]);
    let profiled = driver(&dir, &["--stats", "-E", "value.c"]);
    assert!(plain.status.success() && plain.stderr.is_empty());
    assert!(profiled.status.success(), "{}", text(&profiled.stderr));
    assert_eq!(profiled.stdout, plain.stdout);
    assert!(text(&profiled.stderr).contains("functions emitted: 0\n"));

    for jobs in ["-j1", "-j2"] {
        let build = driver(&dir, &[jobs, "value.c", "main.c", "--stats"]);
        let stats = text(&build.stderr);
        assert!(build.status.success(), "{stats}");
        assert!(build.stdout.is_empty());
        assert_eq!(stats.matches("kqcc: stats").count(), 1);
        let directives = stats
            .lines()
            .find_map(|line| line.trim().strip_prefix("directives: "))
            .unwrap()
            .parse::<f64>()
            .unwrap();
        assert!(directives >= 0.0, "{stats}");
        for counter in [
            "headers read: 1",
            "macro expansions: 1",
            "functions emitted: 2",
        ] {
            assert!(stats.contains(&format!("{counter}\n")), "{stats}");
        }
        let count = |label: &str| {
            stats
                .lines()
                .find_map(|s| s.trim().strip_prefix(label))
                .unwrap()
                .parse::<usize>()
                .unwrap()
        };
        assert!(count("allocations: ") > 0);
        assert!(count("tokens scanned: ") > 20);
        assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    }

    let failed = driver(&dir, &["--stats", "-c", "missing.c"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(text(&failed.stderr).contains("cannot read 'missing.c'"));
    assert!(!text(&failed.stderr).contains("kqcc: stats"));
}

#[test]
fn incremental_builds_follow_system_macros_and_include_paths() {
    let dir = incremental_dir("system-headers");
    let source = include_str!("run/pp_system_header.c");
    fs::write(dir.join("first.c"), source).unwrap();
    fs::write(dir.join("second.c"), format!("#define NDEBUG\n{source}")).unwrap();
    let build = |args: &[&str], names: &[&str]| {
        let objects = || {
            names
                .iter()
                .map(|name| fs::read(dir.join(name).with_extension("o")).unwrap())
                .collect::<Vec<_>>()
        };
        let mut flags = vec!["-c"];
        flags.extend(args);
        flags.extend(names);
        let clean = driver(&dir, &flags);
        assert!(clean.status.success(), "{}", text(&clean.stderr));
        let expected = objects();
        for verify in [&["--verify-objects"][..], &[]] {
            flags.extend(["--incremental", "cache"]);
            flags.extend(verify);
            let cached = driver(&dir, &flags);
            assert!(cached.status.success(), "{}", text(&cached.stderr));
            assert_eq!(objects(), expected);
        }
        expected
    };

    let raw = driver(&dir, &["--incremental", "cache", "-E", "first.c"]);
    assert!(raw.status.success(), "{}", text(&raw.stderr));
    assert!(!dir.join("cache").exists());
    let first = build(&[], &["first.c"]);
    let second = build(&[], &["second.c"]);
    assert_ne!(first, second);
    assert_ne!(build(&["-DNDEBUG"], &["first.c"]), first);
    for jobs in ["-j1", "-j2"] {
        let both = build(&[jobs], &["first.c", "second.c"]);
        assert_eq!(both, [&first[..], &second[..]].concat());
    }

    fs::create_dir_all(dir.join("override")).unwrap();
    fs::write(
        dir.join("override/assert.h"),
        "#define assert(x) (value = 7)\n",
    )
    .unwrap();
    assert_ne!(build(&["-Ioverride"], &["first.c"]), first);
    assert_eq!(build(&[], &["first.c"]), first);
}

#[test]
fn cache_writes_never_replace_an_input() {
    let dir = incremental_dir("cache-alias");
    fs::write(
        dir.join("input.c"),
        include_str!("errors/pp_system_header.c"),
    )
    .unwrap();
    check_incremental_error(&dir);
    assert!(!dir.join("cache").exists());
    incremental_build(&dir, &["-DNDEBUG", "-c", "input.c"], 1, 0);
    check_incremental_error(&dir);

    // Another worker can include a file that aliases a damaged entry.
    let entry = fs::read_dir(dir.join("cache"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|ext| ext == "check"))
        .unwrap();
    fs::remove_file(&entry).unwrap();
    fs::write(dir.join("value.h"), "#define VALUE 42\n").unwrap();
    fs::hard_link(dir.join("value.h"), &entry).unwrap();
    fs::write(dir.join("other.c"), "#include \"value.h\"\nint n = VALUE;").unwrap();
    let result = driver(
        &dir,
        &[
            "--incremental",
            "cache",
            "-DNDEBUG",
            "-j2",
            "-c",
            "input.c",
            "other.c",
        ],
    );
    assert_eq!(result.status.code(), Some(1));
    assert!(text(&result.stderr).contains("input and output are the same file"));
    assert_eq!(fs::read_to_string(entry).unwrap(), "#define VALUE 42\n");
}

fn cache_files(dir: &Path) -> Vec<String> {
    let mut names = fs::read_dir(dir.join("cache"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort_unstable();
    names
}

#[test]
fn cache_cleanup_removes_only_unused_entries() {
    let dir = incremental_dir("cache-clean");
    fs::write(dir.join("shared.h"), "#define VALUE 21\n").unwrap();
    for name in ["a.c", "b.c", "gone.c"] {
        let text = format!(
            "#include \"shared.h\"\nint {}(void) {{ return VALUE; }}",
            &name[..1]
        );
        fs::write(dir.join(name), text).unwrap();
    }
    let build = [
        "--incremental",
        "cache",
        "--stats",
        "-c",
        "a.c",
        "b.c",
        "gone.c",
    ];
    assert!(driver(&dir, &build).status.success());
    assert!(driver(&dir, &build).status.success());
    fs::remove_file(dir.join("gone.c")).unwrap();
    let report = driver(&dir, &["--cache-report", "cache", "--cache-limit", "1G"]);
    let out = text(&report.stdout);
    for line in [
        "sources: 3\n",
        "of 1000.0 MB\n",
        "unused sources: 1 (",
        "objects restored: 3 of 6\n",
    ] {
        assert!(out.contains(line), "{out}");
    }

    // Only names that kqcc writes belong to it.
    let cache = dir.join("cache");
    fs::write(dir.join("outside"), "keep").unwrap();
    let id = "0123456789abcdef";
    let kept = [
        "notes.txt".to_owned(),
        "short.check".to_owned(),
        format!("{id}.txt"),
        format!("{}.kqcc", id.to_uppercase()),
        ".kqcc-1-0".to_owned(),
    ];
    for name in &kept {
        fs::write(cache.join(name), "mine").unwrap();
    }
    std::os::unix::fs::symlink(dir.join("outside"), cache.join(format!("{id}.check"))).unwrap();
    // An old release and an interrupted write leave these behind.
    fs::write(cache.join(format!("{id}.blob")), "old").unwrap();
    let stale = cache.join(".kqcc-2-0");
    fs::write(&stale, "partial").unwrap();
    let time = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 24 * 60 * 60);
    fs::File::open(&stale).unwrap().set_modified(time).unwrap();
    assert!(driver(&dir, &["--cache-clean", "cache"]).status.success());
    let names = cache_files(&dir);
    for name in &kept {
        assert!(names.contains(name), "{name} {names:?}");
    }
    assert!(names.contains(&format!("{id}.check")));
    assert!(!names.contains(&format!("{id}.blob")) && !stale.exists());
    assert_eq!(fs::read_to_string(dir.join("outside")).unwrap(), "keep");
    let out = driver(&dir, &["--cache-report", "cache"]);
    let out = text(&out.stdout);
    assert!(
        out.contains("sources: 2\n") && out.contains("unused sources: 0 "),
        "{out}"
    );
    let result = driver(&dir, &build[..6]);
    assert!(text(&result.stderr).contains("objects restored: 2\n"));

    for (args, code) in [
        (&["--cache-report"][..], 2),
        (&["--cache-report", "cache", "a.c"], 2),
        (&["--cache-report", "cache", "--cache-clean", "cache"], 2),
        (&["--cache-limit", "1G", "-c", "a.c"], 2),
        (&["--cache-limit", "big", "-c", "a.c"], 2),
        (&["--cache-report", "missing"], 1),
    ] {
        assert_eq!(driver(&dir, args).status.code(), Some(code), "{args:?}");
    }
}

#[test]
fn cache_limit_removes_the_least_recently_used_sources() {
    let dir = incremental_dir("cache-limit");
    let names = ["a.c", "b.c", "c.c", "d.c"];
    for name in names {
        fs::write(
            dir.join(name),
            format!("int {}(void) {{ return 1; }}", &name[..1]),
        )
        .unwrap();
    }
    let build = |name: &str, limit: &str| {
        let args = ["--incremental", "cache", "--stats", "--cache-limit", limit];
        let result = driver(&dir, &[&args[..], &["-c", name]].concat());
        let stats = text(&result.stderr);
        assert!(result.status.success(), "{stats}");
        stats.contains("objects restored: 1\n")
    };
    let age = |hours: u64| {
        let time = std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 60 * 60);
        for name in cache_files(&dir) {
            let file = fs::File::open(dir.join("cache").join(name)).unwrap();
            file.set_modified(file.metadata().unwrap().modified().unwrap().min(time))
                .unwrap();
        }
    };
    // Each source takes one object record and one function snapshot.
    for (name, hours) in names[..3].iter().zip([30, 20, 10]) {
        assert!(!build(name, "1G"));
        age(hours);
    }
    // Using the oldest entry makes it the newest.
    assert!(build("a.c", "1G"));
    let size: u64 = cache_files(&dir)
        .iter()
        .filter(|name| !name.contains("usage"))
        .map(|name| {
            use std::os::unix::fs::MetadataExt;
            let info = fs::metadata(dir.join("cache").join(name)).unwrap();
            info.blocks() * 512
        })
        .sum();
    assert!(!build("d.c", &size.to_string()));
    assert!(build("a.c", "1G") && build("d.c", "1G"));
    assert!(!build("b.c", "1G"), "the oldest entry must go first");
    // Nothing fits, and the build still succeeds.
    fs::write(dir.join("a.c"), "int a(void) { return 2; }").unwrap();
    assert!(!build("a.c", "0"));
    assert_eq!(cache_files(&dir), ["kqcc-usage"]);
}

// An executable has no object record that could show when it was last built,
// nor has an object that contains the date.
#[test]
fn reusing_only_functions_counts_as_a_use() {
    let dir = incremental_dir("cache-use");
    fs::write(dir.join("a.c"), "int main(void) { return 0; }").unwrap();
    let dated = "char *d(void) { return __DATE__; } int f(void) { return 1; }";
    fs::write(dir.join("d.c"), dated).unwrap();
    for (args, reused) in [(&["a.c"][..], 1), (&["-c", "d.c"], 2)] {
        let _ = fs::remove_dir_all(dir.join("cache"));
        incremental_build(&dir, args, reused, 0);
        let names = cache_files(&dir);
        assert!(!names.iter().any(|name| name.ends_with(".check")));
        let name = names.iter().find(|name| name.ends_with(".kqcc")).unwrap();
        let entry = fs::File::open(dir.join("cache").join(name)).unwrap();
        let day = std::time::Duration::from_secs(24 * 60 * 60);
        let start = std::time::SystemTime::now();
        entry.set_modified(start - 10 * day).unwrap();
        incremental_build(&dir, args, reused, reused);
        let used = entry.metadata().unwrap().modified().unwrap();
        assert!(used > start - day, "{args:?}");
    }
}

// An entry can vanish between any two steps of a build.
#[test]
fn vanishing_cache_entries_are_misses() {
    let dir = incremental_dir("cache-vanish");
    let source = |n: usize| {
        let mut text = String::new();
        for i in 0..40 {
            text.push_str(&format!("int f{i}(int x) {{ return x * {i} + 1; }}\n"));
        }
        text + &format!("int main(void) {{ return {n}; }}\n")
    };
    // The second build adds a file of changes to the first.
    for n in 0..2 {
        fs::write(dir.join("a.c"), source(n)).unwrap();
        let result = driver(&dir, &["--incremental", "cache", "a.c"]);
        assert!(result.status.success(), "{}", text(&result.stderr));
    }
    let names = cache_files(&dir);
    assert_eq!(names.len(), 2, "{names:?}");
    let saved = dir.join("saved");
    let _ = fs::remove_dir_all(&saved);
    fs::rename(dir.join("cache"), &saved).unwrap();
    fs::create_dir(dir.join("cache")).unwrap();
    // Large enough for --cache-limit to fold it.
    fs::write(saved.join("kqcc-usage"), "1 1\n".repeat(20_000)).unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    let results = std::thread::scope(|scope| {
        for name in names.iter().map(String::as_str).chain(["kqcc-usage"]) {
            let (from, to) = (saved.join(name), dir.join("cache").join(name));
            let done = &done;
            scope.spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    let _ = fs::hard_link(&from, &to);
                    let _ = fs::remove_file(&to);
                }
            });
        }
        let results = (2..150)
            .map(|n| {
                fs::write(dir.join("a.c"), source(n)).unwrap();
                let limit = ["--incremental", "cache", "--cache-limit", "1G"];
                driver(&dir, &[&limit[..], &["a.c"]].concat())
            })
            .collect::<Vec<_>>();
        done.store(true, Ordering::Relaxed);
        results
    });
    for result in results {
        assert!(result.status.success(), "{}", text(&result.stderr));
    }
}

// Clean up constantly while other processes use the same directory.
#[test]
fn cache_cleanup_is_safe_during_concurrent_builds() {
    let dir = incremental_dir("cache-race");
    let mut header = String::new();
    for i in 0..200 {
        header.push_str(&format!("#define V{i} {i}\nextern int g{i};\n"));
    }
    fs::write(dir.join("shared.h"), header).unwrap();
    let names = (0..6).map(|i| format!("s{i}.c")).collect::<Vec<_>>();
    let mut expected = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let source = format!("#include \"shared.h\"\nint f{i}(void) {{ return V{i} + g{i}; }}");
        fs::write(dir.join(name), source).unwrap();
        assert!(driver(&dir, &["-c", name, "-o", "ref.o"]).status.success());
        expected.push(fs::read(dir.join("ref.o")).unwrap());
    }
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let workers = (0..4)
            .map(|worker| {
                let (dir, names, expected) = (&dir, &names, &expected);
                scope.spawn(move || {
                    for round in 0..12 {
                        let i = (worker + round) % names.len();
                        let out = format!("w{worker}.o");
                        let limit = ["1G", "40K", "0"][round % 3];
                        let args = ["--incremental", "cache", "--cache-limit", limit, "-c"];
                        let result = driver(dir, &[&args[..], &[&names[i], "-o", &out]].concat());
                        assert!(result.status.success(), "{}", text(&result.stderr));
                        assert_eq!(fs::read(dir.join(out)).unwrap(), expected[i]);
                    }
                })
            })
            .collect::<Vec<_>>();
        let cleaner = scope.spawn(|| {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                for args in [
                    &["--cache-clean", "cache", "--cache-limit", "20K"][..],
                    &["--cache-report", "cache"],
                ] {
                    let result = driver(&dir, args);
                    let error = text(&result.stderr);
                    // The first build may not have made the directory yet.
                    assert!(
                        result.status.success() || error.contains("os error 2"),
                        "{error}"
                    );
                }
            }
        });
        let results = workers.into_iter().map(|w| w.join()).collect::<Vec<_>>();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        cleaner.join().unwrap();
        assert!(results.iter().all(Result::is_ok));
    });
}

#[test]
fn single_source_reuses_header_text_with_fresh_line_state() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("local-reinclude");
    fs::create_dir_all(dir.join("pp")).unwrap();
    fs::write(dir.join("main.c"), include_str!("run/pp_local_reinclude.c")).unwrap();
    let header = dir.join("pp/local_reinclude.h");
    let original = include_str!("run/pp/local_reinclude.h");
    fs::write(&header, original).unwrap();
    for args in [&["--stats", "-E", "main.c"][..], &["--stats", "main.c"]] {
        let result = driver(&dir, args);
        let stats = text(&result.stderr);
        assert!(result.status.success(), "{stats}");
        assert!(stats.contains("headers read: 1\n"), "{stats}");
        assert!(stats.contains("header cache hits: 1\n"), "{stats}");
    }
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    fs::write(&header, original.replace("#line 22", "#line 23")).unwrap();
    let result = driver(&dir, &["main.c"]);
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(43));
}

#[test]
fn shared_headers_expand_macros_per_translation_unit() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("header-tape");
    fs::create_dir_all(dir.join("pp")).unwrap();
    fs::write(dir.join("pp/guarded.h"), include_str!("run/pp/guarded.h")).unwrap();
    fs::write(dir.join("pp/tape.h"), include_str!("run/pp/tape.h")).unwrap();
    fs::write(dir.join("first.c"), include_str!("run/pp_tape.c")).unwrap();
    fs::write(
        dir.join("second.c"),
        r#"
#define MODE 2
#define START 700
#define NAME "second.h"
#define INITIAL 's'
#include "pp/tape.h"
int other(void) { return shared_value_from_header(); }
"#,
    )
    .unwrap();

    let mut expanded = Vec::new();
    for src in ["first.c", "second.c"] {
        let single = driver(&dir, &["-E", src]);
        assert!(single.status.success(), "{}", text(&single.stderr));
        expanded.extend(single.stdout);
        let object = driver(&dir, &["-c", src, "-o", &format!("{src}.ref")]);
        assert!(object.status.success(), "{}", text(&object.stderr));
    }
    for jobs in ["-j1", "-j2"] {
        let result = driver(&dir, &[jobs, "-E", "first.c", "second.c", "--stats"]);
        let stats = text(&result.stderr);
        assert!(result.status.success(), "{stats}");
        assert_eq!(result.stdout, expanded);
        assert!(stats.contains("headers read: 2\n"), "{stats}");
        assert!(stats.contains("header cache hits: 2\n"), "{stats}");

        let result = driver(&dir, &[jobs, "-c", "second.c", "first.c"]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        for name in ["first", "second"] {
            assert_eq!(
                fs::read(dir.join(format!("{name}.o"))).unwrap(),
                fs::read(dir.join(format!("{name}.c.ref"))).unwrap()
            );
        }
    }
}

#[test]
fn shared_header_errors_follow_branch_selection_and_file_numbers() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("header-tape-errors");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("bad.h"), include_str!("errors/pp_tape.h")).unwrap();
    fs::write(dir.join("empty.h"), "").unwrap();
    fs::write(dir.join("ok.c"), "#include \"bad.h\"\nint x = VALUE;\n").unwrap();
    fs::write(
        dir.join("bad.c"),
        "#include \"empty.h\"\n#define BROKEN\n#include \"bad.h\"\n",
    )
    .unwrap();
    let single = driver(&dir, &["-E", "bad.c"]);
    assert_eq!(single.status.code(), Some(1));
    assert!(text(&single.stderr).contains("broken.h:501:5: error: unterminated string literal"));
    for jobs in ["-j1", "-j2"] {
        for mode in ["-E", "-c"] {
            let result = driver(&dir, &[jobs, mode, "ok.c", "bad.c"]);
            assert_eq!(result.status.code(), Some(1));
            assert_eq!(text(&result.stderr), text(&single.stderr));
        }
    }
}

#[test]
fn shared_headers_scan_tokens_once_across_page_boundaries() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("header-tape-pages");
    fs::create_dir_all(&dir).unwrap();
    let header = format!(
        r#"/*
{}*/
#if 0
#if "unused
#endif
%:elif 1
#define N {}\
42
#elif "unused
#endif
#warning Don't panic
N __LINE__
"#,
        "ignored\n".repeat(1000),
        " ".repeat(8192)
    )
    .replace('\n', "\r\n");
    fs::write(dir.join("large.h"), header).unwrap();
    fs::write(dir.join("unit.c"), "#include \"large.h\"\n").unwrap();
    let single = driver(&dir, &["-E", "unit.c"]);
    assert!(single.status.success(), "{}", text(&single.stderr));
    assert_eq!(text(&single.stdout), "42 1012\n");
    for jobs in ["-j1", "-j2"] {
        let result = driver(&dir, &[jobs, "-E", "--stats", "unit.c", "unit.c"]);
        let stats = text(&result.stderr);
        assert!(result.status.success(), "{stats}");
        assert_eq!(result.stdout, single.stdout.repeat(2));
        assert!(
            stats.starts_with(&text(&single.stderr).repeat(2)),
            "{stats}"
        );
        // Two three-token includes and one scan of the header.
        assert!(stats.contains("tokens scanned: 29\n"), "{stats}");
    }
}

#[test]
fn parallel_and_serial_builds_agree() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("parallel");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.c"),
        r#"
#define PRIVATE 10
static int n = PRIVATE;
int table[4];
int *end = table + 3;
int read_value(void) {return n + *end;}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("b.c"),
        r#"
#ifdef PRIVATE
#error macro leaked
#endif
extern int table[4];
static int n = VALUE;
int read_value(void);
int (*read_ptr)(void) = read_value;
int main(int argc, char **argv) {
    if (argc != 1 || argv[argc] || table[3]) return 1;
    table[3] = n;
    return read_ptr();
}
"#,
    )
    .unwrap();
    for args in [
        &["-j1", "-DVALUE=32", "a.c", "b.c", "-o", "serial"][..],
        &["-j", "2", "-DVALUE=32", "a.c", "b.c", "-o", "parallel"],
        &["-c", "-j2", "-DVALUE=32", "a.c", "b.c"],
        &["a.o", "b.o", "-o", "objects"],
        &["a.o", "-DVALUE=32", "b.c", "-o", "mixed"],
    ] {
        let out = driver(&dir, args);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
    }
    let bytes = fs::read(dir.join("serial")).unwrap();
    assert_eq!(run_program(&dir.join("serial")).status.code(), Some(42));
    for name in ["parallel", "objects", "mixed"] {
        assert_eq!(bytes, fs::read(dir.join(name)).unwrap());
    }
    let out = driver(&dir, &["-E", "-j2", "-DVALUE=32", "a.c", "b.c"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let output = text(&out.stdout);
    assert!(output.find("int table").unwrap() < output.find("int main").unwrap());
}

fn archive(dir: &Path, flags: &str, name: &str, members: &[&str]) {
    // Start fresh even when a previous run left members behind.
    fs::write(dir.join(name), b"!<arch>\n").unwrap();
    let out = run(Command::new("ar")
        .current_dir(dir)
        .args([flags, name])
        .args(members));
    assert!(out.status.success(), "ar {name}: {}", text(&out.stderr));
}

#[test]
fn archives_follow_link_order_and_extract_only_needed_members() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("archives");
    fs::create_dir_all(&dir).unwrap();
    for (compiler, file, source) in [
        (KQCC, "main.c", include_str!("run/archive_main.c")),
        ("gcc", "long_member_name.c", "int tail(void) { return 39; }"),
        (
            KQCC,
            "bridge.c",
            "int tail(void); int bridge(void) { return tail() + 1; }",
        ),
        (
            "gcc",
            "value.c",
            "int bridge(void); int value(void) { return bridge(); }",
        ),
        (KQCC, "base.c", "int base = 2;"),
        (KQCC, "other.c", "int value(void) { return 10; }"),
        ("gcc", "unused.c", "_Thread_local int unused;"),
    ] {
        fs::write(dir.join(file), source).unwrap();
        let out = run(Command::new(compiler)
            .current_dir(&dir)
            .args(["-DSEPARATE", "-c", file]));
        assert!(out.status.success(), "{file}: {}", text(&out.stderr));
    }
    // value -> bridge -> tail runs backwards through the member list.
    let all = [
        "long_member_name.o",
        "bridge.o",
        "value.o",
        "base.o",
        "other.o",
        "unused.o",
    ];
    archive(&dir, "rcs", "all.a", &all);
    archive(&dir, "rcS", "unindexed.a", &all);
    archive(
        &dir,
        "rcs",
        "first.a",
        &["long_member_name.o", "value.o", "base.o"],
    );
    archive(&dir, "rcs", "second.a", &["bridge.o"]);
    archive(&dir, "rcs", "entry.a", &["main.o", "other.o", "base.o"]);
    archive(&dir, "rcs", "empty.a", &[]);

    for (args, expected) in [
        (&["main.o", "all.a"][..], Ok(42)),
        (&["other.o", "main.o", "all.a"], Ok(12)),
        (&["entry.a"], Ok(12)),
        (&["all.a", "main.o"], Err("undefined reference")),
        (
            &["main.o", "first.a", "second.a"],
            Err("undefined reference to 'tail'"),
        ),
        (&["main.o", "first.a", "second.a", "first.a"], Ok(42)),
        (
            &[
                "main.o",
                "-Wl,--start-group",
                "first.a",
                "second.a",
                "-Wl,--end-group",
            ],
            Ok(42),
        ),
        (
            &[
                "main.o",
                "-Wl,--start-group",
                "first.a",
                "-Wl,--end-group",
                "second.a",
            ],
            Err("undefined reference to 'tail'"),
        ),
        (
            &["main.o", "all.a", "other.o"],
            Err("multiple definition of 'value' (also in all.a(value.o))"),
        ),
    ] {
        let reference = run(Command::new("gcc")
            .current_dir(&dir)
            .arg("-no-pie")
            .args(args)
            .args(["-o", "reference"]));
        let out = driver(&dir, args);
        assert_eq!(
            reference.status.success(),
            expected.is_ok(),
            "{args:?}: {}",
            text(&reference.stderr)
        );
        let error = text(&out.stderr);
        match expected {
            Ok(code) => {
                assert!(out.status.success(), "{args:?}: {error}");
                for exe in ["reference", "a.out"] {
                    assert_eq!(
                        run_program(&dir.join(exe)).status.code(),
                        Some(code),
                        "{exe} {args:?}"
                    );
                }
            }
            Err(message) => {
                assert_eq!(out.status.code(), Some(1), "{args:?}: {error}");
                assert!(error.contains(message), "{args:?}: {error}");
            }
        }
    }

    for (args, message) in [
        (&["--end-group", "main.o"][..], "unmatched --end-group"),
        (&["--start-group", "main.o"], "missing --end-group"),
        (
            &["--start-group", "--start-group", "main.o"],
            "nested archive group",
        ),
    ] {
        let out = driver(&dir, args);
        assert_eq!(out.status.code(), Some(2));
        assert!(text(&out.stderr).contains(message));
    }
    // Some versions of GNU ld require an index.
    let out = driver(
        &dir,
        &["-j2", "-DSEPARATE", "main.c", "empty.a", "unindexed.a"],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    for option in ["-c", "-E"] {
        let out = driver(&dir, &[option, "all.a"]);
        assert_eq!(out.status.code(), Some(2));
        assert!(text(&out.stderr).contains("require linking"));
    }
    let out = driver(&dir, &["entry.a", "-o", "entry.a"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("same file"));
}

#[test]
fn malformed_archives_preserve_previous_output() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bad-archives");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.out"), "previous").unwrap();
    fs::write(dir.join("main.c"), "int main(void) { return 42; }").unwrap();
    assert!(
        driver(&dir, &["-c", "main.c", "-o", "long_member_name.o"])
            .status
            .success()
    );
    fs::write(dir.join("odd"), "abc").unwrap();
    archive(&dir, "rcs", "valid.a", &["odd", "long_member_name.o"]);
    let valid = fs::read(dir.join("valid.a")).unwrap();
    let out = driver(&dir, &["valid.a", "-o", "valid"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let reject = |bytes: &[u8], message: &str| {
        fs::write(dir.join("bad.a"), bytes).unwrap();
        let out = driver(&dir, &["bad.a"]);
        let error = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{error}");
        assert!(
            error.contains("bad.a") && error.contains(message),
            "{message}: {error}"
        );
        assert_eq!(fs::read(dir.join("a.out")).unwrap(), b"previous");
    };
    reject(b"!<thin>\n", "thin archives");
    reject(&valid[..7], "archive magic");
    reject(&valid[..67], "truncated archive header");
    reject(&valid[..valid.len() - 1], "truncated archive member");

    // The first index entry points at the header following the odd member.
    let index = 8 + 60;
    let member = u32::from_be_bytes(valid[index + 4..index + 8].try_into().unwrap()) as usize;
    let main = valid.windows(5).rposition(|w| w == b"main\0").unwrap();
    assert!(main > member);
    for (start, bytes, message) in [
        (8 + 58, &b"??"[..], "invalid archive header"),
        (8 + 48, b"-1", "invalid archive member size"),
        (index, &[0xff; 4], "invalid archive symbol index"),
        (index + 4, &[0; 4], "invalid archive member offset"),
        (index + 8, b"\0", "invalid archive symbol index"),
        (member - 1, b"x", "archive member padding"),
        (member, b"/1", "archive name offset"),
        (
            member + 60,
            b"x",
            "bad.a(long_member_name.o): expected an x86-64 ELF",
        ),
        (main, b"gone", "archive index lists missing symbol 'main'"),
    ] {
        let mut bad = valid.clone();
        bad[start..start + bytes.len()].copy_from_slice(bytes);
        reject(&bad, message);
    }
}

#[test]
fn builtin_linker_with_system_libraries() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("dynamic");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("lib.c"),
        r#"
#include <zlib.h>
double sqrt(double);
double (*root)(double) = sqrt;
unsigned long (*bound)(unsigned long) = compressBound;
"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.c"),
        r#"
#include <stdio.h>
extern double (*root)(double);
extern unsigned long (*bound)(unsigned long);
int main(int argc, char **argv) {
    if (bound(81) < 81) return 1;
    fprintf(stdout, "%s %.1f\n", argv[1], root(81));
    return argc;
}
"#,
    )
    .unwrap();
    for args in [
        &["-lm", "lib.c", "main.c", "-lz"][..],
        &["-lz", "lib.c", "main.c", "-lm", "-lz"],
    ] {
        let result = driver(&dir, args);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let out = run(Command::new(dir.join("a.out")).arg("value"));
        assert_eq!(out.status.code(), Some(2));
        assert_eq!(out.stdout, b"value 9.0\n");
    }
}

#[test]
fn multi_file_errors_preserve_inputs_and_output() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("multi-errors");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.c"), "int x; int main(void) {return x;}").unwrap();
    fs::write(dir.join("b.c"), "int x;").unwrap();
    fs::write(dir.join("c.c"), "int y;").unwrap();
    fs::write(dir.join("bad.c"), "int z = ;").unwrap();
    fs::write(dir.join("bad.o"), b"\x7fELF").unwrap();
    fs::write(dir.join("a.out"), "old").unwrap();
    for (args, status, message) in [
        (&["a.c", "b.c"][..], 1, "multiple definition of 'x'"),
        (&["a.c", "bad.o"], 1, "bad.o"),
        (&["a.c", "bad.c"], 1, "bad.c:1:"),
        (&["a.c", "c.c", "-o", "c.c"], 1, "same file"),
        (&["-j0", "a.c"], 2, "positive integer"),
        (&["-c", "a.c", "b.o"], 2, "require linking"),
        (&["-E", "a.a", "a.c"], 2, "require linking"),
        (&["-c", "a.c", "c.c", "-o", "both.o"], 2, "multiple inputs"),
        (&["-c", "a.c", "./a.c"], 2, "multiple inputs write"),
    ] {
        let result = driver(&dir, args);
        assert_eq!(result.status.code(), Some(status), "{args:?}");
        assert!(
            text(&result.stderr).contains(message),
            "{}",
            text(&result.stderr)
        );
        assert_eq!(fs::read(dir.join("a.out")).unwrap(), b"old");
        assert_eq!(fs::read(dir.join("c.c")).unwrap(), b"int y;");
    }
}

#[test]
fn rejects_invalid_object_relocations() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("relocations");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("input.c"),
        "int f(void) {return 1;} int main(void) {return f();}",
    )
    .unwrap();
    assert!(driver(&dir, &["-c", "input.c"]).status.success());
    let object = fs::read(dir.join("input.o")).unwrap();
    // In a kqcc object, section 4 is .rela.text. Exercise both halves of
    // r_info and the section-relative destination, independently.
    let offset = 64 + 4 * 64 + 24;
    let at = usize::from_le_bytes(object[offset..offset + 8].try_into().unwrap());
    for (field, message) in [
        (0, "outside section"),
        (8, "unsupported x86-64 relocation"),
        (12, "invalid relocation symbol"),
    ] {
        let mut bad = object.clone();
        bad[at + field..at + field + 4].fill(0xff);
        fs::write(dir.join("bad.o"), bad).unwrap();
        let out = driver(&dir, &["bad.o"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(text(&out.stderr).contains(message), "{}", text(&out.stderr));
    }
}

#[test]
fn ordered_diagnostics_from_workers() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("diagnostics");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("first.c"), "#warning one\nint n;").unwrap();
    fs::write(dir.join("second.c"), "#warning two\n#error first failure\n").unwrap();
    fs::write(dir.join("third.c"), "#error later failure\n").unwrap();
    let out = driver(&dir, &["-j3", "first.c", "second.c", "third.c"]);
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(err.find("warning: one").unwrap() < err.find("warning: two").unwrap());
    assert!(err.contains("first failure") && !err.contains("later failure"));
}

#[test]
fn unused_inline_functions_are_removed() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("unused-inline");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let source = |result: &str| {
        format!(
            "#include <stdio.h>
int missing(int); extern int absent;
static inline int unused(int n) {{ return missing(n) + absent; }}
static inline int odd(int n);
static inline int even(int n) {{ return n ? odd(n - 1) : missing(n); }}
static inline int odd(int n) {{ return n ? even(n - 1) : 0; }}
static int kept(int n) {{ return n + 1; }}
static inline int leaf(int n) {{ return n * 2; }}
static inline int table_entry(int n) {{ return leaf(n) + 1; }}
static inline int local_entry(int n) {{ return n + 30; }}
static inline int by_address(int n) {{ return n + 400; }}
static inline int jumps(int n) {{
    static void *to[] = {{&&one, &&two}};
    goto *to[n];
one: return missing(1);
two: return 2;
}}
static inline int used_jumps(int n) {{
    static void *to[] = {{&&one, &&two}};
    goto *to[n];
one: return 1000;
two: return 2000;
}}
static int later(int n);
static inline int late(int n) {{ return later(n); }}
int (*table[])(int) = {{table_entry}};
inline int shared(int n) {{ return n; }}
int main(void) {{
    static int (*local)(int) = local_entry;
    int (*address)(int) = by_address;
    int sum = table[0](1) + local(0) + address(0) + used_jumps(1);
    printf(\"%d\\n\", sum + {result});
    return 0;
}}
static inline int after(int n) {{ return missing(n); }}
static int later(int n) {{ return n; }}
"
        )
    };
    fs::write(dir.join("input.c"), source("0")).unwrap();
    let ours = |args: &[&str]| {
        let out = driver(&dir, args);
        assert!(out.status.success(), "{}", text(&out.stderr));
    };
    let functions = |object: &str| {
        let symbols = tool(&dir, "nm", &[object]);
        let code = symbols.lines().filter_map(|line| {
            let (kind, name) = line.get(17..)?.split_once(' ')?;
            matches!(kind, "t" | "T" | "U").then(|| name.to_owned())
        });
        let mut names: Vec<_> = code.collect();
        names.sort();
        names
    };
    let gcc = run(Command::new("gcc")
        .current_dir(&dir)
        .args(["-O0", "-fno-pie", "-c", "input.c", "-o", "gcc.o"]));
    assert!(gcc.status.success(), "{}", text(&gcc.stderr));
    ours(&["-c", "input.c", "-o", "plain.o"]);
    assert_eq!(functions("plain.o"), functions("gcc.o"));
    assert!(!functions("plain.o").contains(&"missing".to_owned()));
    for args in [&[][..], &["-g"]] {
        ours(&[args, &["input.c", "-o", "program"]].concat());
        let out = run_program(&dir.join("program"));
        assert_eq!(text(&out.stdout), "2433\n");
    }
    ours(&["-g", "-c", "input.c", "-o", "debug.o"]);
    let lines = tool(&dir, "objdump", &["-dl", "debug.o"]);
    let call = lines.split("<by_address>:\n").nth(1).unwrap();
    assert!(
        call.lines().take(3).any(|l| l.ends_with("input.c:11")),
        "{call}"
    );

    // An edit can need a function that was removed, and the other way round.
    for result in ["0", "late(3)", "even(0) - missing(0) + late(1)", "0"] {
        let mut text = source(result);
        if result.contains("missing") {
            text = text.replace("int missing(int);", "int missing(int n) { return n; }");
        }
        fs::write(dir.join("input.c"), &text).unwrap();
        ours(&["-c", "input.c", "-o", "clean.o"]);
        for check in [&[][..], &["--verify-objects"]] {
            let cache = ["--incremental", "cache", "-c", "input.c", "-o", "warm.o"];
            ours(&[&cache[..], check].concat());
            let read = |name| fs::read(dir.join(name)).unwrap();
            assert!(read("clean.o") == read("warm.o"), "{result}");
        }
        assert_eq!(
            functions("clean.o").contains(&"late".to_owned()),
            result != "0"
        );
    }
    // A program without the C library is written without a linker.
    let small =
        "static inline int none(void) { return 1; } static inline int one(void) { return 7; }
                 int main(void) { return one(); } static inline int last(void) { return none(); }";
    fs::write(dir.join("small.c"), small).unwrap();
    ours(&["small.c", "-o", "small"]);
    assert_eq!(run_program(&dir.join("small")).status.code(), Some(7));
}

#[test]
fn thread_local_objects_interoperate_with_gcc() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("thread-objects");
    fs::create_dir_all(&dir).unwrap();
    // Both the order of the definitions and their alignments differ.
    fs::write(
        dir.join("left.c"),
        "#include <pthread.h>
         #include <stdio.h>
         extern __thread int right[3]; extern __thread char *name; extern _Thread_local long zero;
         __thread char left __attribute__((aligned(16))) = 3; static __thread int same = 10;
         int bump(void); int shared = 4;
         void *run(void *arg) {
             left += *(int *)arg; zero += left; right[1] += same++;
             printf(\"%d %ld %d %s\", left, zero, right[1], name);
             printf(\" %d\\n\", bump());
             return 0;
         }
         int main(void) {
             int n = 2; pthread_t thread;
             pthread_create(&thread, 0, run, &n); pthread_join(thread, 0);
             run(&n); return right[1] + same + ((long)&left & 15);
         }",
    )
    .unwrap();
    fs::write(
        dir.join("right.c"),
        "extern int shared; extern __thread char left; static __thread int same = 20;
         __thread char pad = 1; __thread long zero; __thread int right[3] = {1, 2, 3};
         __thread char *name = \"right\"; static __thread int *target = &shared;
         int bump(void) { left++; return same++ + right[2] + *target + pad; }",
    )
    .unwrap();
    let ours = |args: &[&str]| {
        let out = driver(&dir, args);
        assert!(out.status.success(), "{}", text(&out.stderr));
    };
    let gcc = |args: &[&str]| {
        let out = run(Command::new("gcc").current_dir(&dir).args(args));
        assert!(out.status.success(), "{}", text(&out.stderr));
    };
    for name in ["left", "right"] {
        let source = format!("{name}.c");
        ours(&["-c", &source, "-o", &format!("{name}.kqcc.o")]);
        gcc(&["-c", &source, "-o", &format!("{name}.gcc.o")]);
    }
    for left in ["left.kqcc.o", "left.gcc.o"] {
        for right in ["right.kqcc.o", "right.gcc.o"] {
            gcc(&["-no-pie", left, right, "-o", "linked-gcc"]);
            ours(&[left, right, "-o", "linked-kqcc"]);
            for program in ["linked-gcc", "linked-kqcc"] {
                let out = run_program(&dir.join(program));
                let want = "5 5 12 right 28\n5 5 12 right 28\n";
                assert_eq!(text(&out.stdout), want, "{left} {right} {program}");
                assert_eq!(out.status.code(), Some(23), "{left} {right} {program}");
            }
        }
    }
    tool(&dir, "strip", &["linked-kqcc"]);
    assert_eq!(
        run_program(&dir.join("linked-kqcc")).status.code(),
        Some(23)
    );
    // Debug sections, -r, strip and exported symbols all know the storage.
    for name in ["left", "right"] {
        let source = format!("{name}.c");
        ours(&["-g", "-c", &source, "-o", &format!("{name}.g.o")]);
        let object = format!("{name}.gcc-g.o");
        gcc(&["-g", "-gz=none", "-c", &source, "-o", &object]);
    }
    ours(&["-r", "left.g.o", "right.g.o", "-o", "both.o"]);
    for objects in [
        &["left.g.o", "right.g.o"][..],
        &["left.g.o", "right.gcc-g.o"],
        &["left.gcc-g.o", "right.g.o"],
        &["both.o"],
        &["both.o", "-rdynamic"],
        &["-g", "left.c", "right.c"],
    ] {
        ours(&[objects, &["-o", "debug"]].concat());
        let dump = tool(&dir, "readelf", &["-W", "-S", "-l", "-s", "debug"]);
        assert!(!dump.contains("Warning"), "{objects:?}: {dump}");
        let symbol = |l: &str| l.contains(" TLS ") && l.ends_with(" zero");
        assert!(dump.lines().any(symbol), "{objects:?}: {dump}");
        for stripped in [false, true] {
            if stripped {
                tool(&dir, "strip", &["debug"]);
            }
            let out = run_program(&dir.join("debug"));
            let want = "5 5 12 right 28\n5 5 12 right 28\n";
            assert_eq!(text(&out.stdout), want, "{objects:?} {stripped}");
        }
    }
    ours(&["both.o", "-o", "mapped", "-Wl,-Map=map"]);
    let map = fs::read_to_string(dir.join("map")).unwrap();
    assert!(map.contains(" zero both.o"), "{map}");
    // A mistake in another file must not read the wrong storage.
    fs::write(dir.join("wrong.c"), "int left; int *p = &left;").unwrap();
    ours(&["-c", "wrong.c"]);
    let out = driver(&dir, &["right.kqcc.o", "wrong.o", "left.kqcc.o"]);
    assert_eq!(out.status.code(), Some(1));
    fs::write(
        dir.join("plain.c"),
        "extern int right; int bump(void) { return right; } int main(void) { return bump(); }",
    )
    .unwrap();
    ours(&["-c", "plain.c"]);
    fs::write(dir.join("right-only.c"), "__thread int right;").unwrap();
    ours(&["-c", "right-only.c"]);
    let out = driver(&dir, &["plain.o", "right-only.o"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
}

#[test]
fn rejects_unsupported_object_sections() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("unsupported-sections");
    fs::create_dir_all(&dir).unwrap();
    for (source, flag, message) in [
        (
            "int n __attribute__((aligned(8192))); int main(void) { return n; }",
            "-fno-common",
            "unsupported section",
        ),
        // General dynamic access calls a function of the loader.
        (
            "extern _Thread_local int n; int main(void) { return n; }",
            "-fPIC",
            "unsupported x86-64 relocation",
        ),
        // A call would reach the function that selects the implementation.
        (
            "static int f(void) { return 0; } static int (*pick(void))(void) { return f; }
             static int g(void) __attribute__((ifunc(\"pick\"))); int main(void) { return g(); }",
            "-fno-pic",
            "unsupported indirect function 'g'",
        ),
        (
            "static int f(void) { return 0; } static int (*pick(void))(void) { return f; }
             int g(void) __attribute__((ifunc(\"pick\"))); int main(void) { return g(); }",
            "-fno-pic",
            "unsupported indirect function 'g'",
        ),
    ] {
        fs::write(dir.join("input.c"), source).unwrap();
        let result = run(Command::new("gcc")
            .current_dir(&dir)
            .args(["-c", flag, "input.c"]));
        assert!(result.status.success(), "{}", text(&result.stderr));
        let out = driver(&dir, &["input.o"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(text(&out.stderr).contains(message), "{}", text(&out.stderr));
    }
}

#[test]
fn ripple_separates_dependencies_from_compilation_and_output() {
    let dir = incremental_dir("ripple");
    let source = include_str!("run/ripple.c");
    let trace = |src: &str| {
        fs::write(dir.join("input.c"), src).unwrap();
        let clean = driver(&dir, &["-c", "input.c", "-o", "clean.o"]);
        assert!(clean.status.success(), "{}", text(&clean.stderr));
        assert!(clean.stderr.is_empty());
        let build = driver(
            &dir,
            &["--incremental", "cache", "--ripple", "-c", "input.c"],
        );
        assert!(build.status.success(), "{}", text(&build.stderr));
        assert_eq!(
            fs::read(dir.join("input.o")).unwrap(),
            fs::read(dir.join("clean.o")).unwrap()
        );
        text(&build.stderr).to_owned()
    };
    assert!(trace(source).contains("output=new"));
    assert!(trace(source).contains("output=unchanged parsed=[] generated=[]"));
    let edited = source.replace("SCALE 3", "SCALE 4");
    let report = trace(&edited);
    assert!(report.contains("macro SCALE -> [value]"), "{report}");
    assert!(
        report.contains("output=changed parsed=[value] generated=[value]"),
        "{report}"
    );
    let layout = edited.replace("int price", "int padding; int price");
    let report = trace(&layout);
    assert!(report.contains("layout item -> [main,value]"), "{report}");
    let report = trace(&layout.replace("int total", "long total"));
    assert!(
        report.contains("declaration total -> [read_total]"),
        "{report}"
    );
    let silent = driver(&dir, &["--incremental", "cache", "-c", "input.c"]);
    assert!(silent.status.success() && silent.stderr.is_empty());
}

#[test]
fn ripple_can_start_after_a_whole_object_hit() {
    let dir = incremental_dir("ripple-warm");
    let source = "int f(void) {return 1;} int g(void) {return 2;}";
    let input = dir.join("input.c");
    fs::write(&input, source).unwrap();
    let args = ["-c", "input.c", "--incremental", "cache", "--ripple"];
    assert!(driver(&dir, &args[..4]).status.success());
    assert!(text(&driver(&dir, &args).stderr).contains("output=new parsed=[] generated=[]"));
    fs::write(&input, source.replace('1', "3")).unwrap();
    let next = driver(&dir, &args);
    assert_eq!(
        text(&next.stderr).trim(),
        "ripple: input.c output=changed parsed=[f] generated=[f]"
    );
    fs::write(&input, source).unwrap();
    assert!(text(&driver(&dir, &args).stderr).contains("body f -> [f]"));
    assert!(!driver(&dir, &["--ripple", "input.c"]).status.success());
}

#[test]
fn capsules_rebind_shifted_symbols_and_validate_bodies() {
    for (name, inserted, prefix) in [
        ("object", "int unrelated;", ""),
        ("prototype", "extern int unrelated(void);", ""),
        ("typedef", "typedef long Unrelated;", "#define UNUSED 1\n"),
        (
            "expanded",
            "#define ADD int unrelated;\nADD",
            "#define UNUSED 1\n",
        ),
    ] {
        let dir = incremental_dir(&format!("capsule-{name}"));
        let src = include_str!("run/capsule.c");
        let file = dir.join("input.c");
        fs::write(&file, format!("{prefix}{src}")).unwrap();
        check_incremental_object(&dir, 0);
        let change = format!("{prefix}{inserted}\n{src}");
        fs::write(&file, &change).unwrap();
        let result = driver(
            &dir,
            &[
                "--incremental",
                "cache",
                "--stats",
                "--ripple",
                "-c",
                "input.c",
            ],
        );
        let stats = text(&result.stderr);
        assert!(
            result.status.success() && stats.contains("capsules reused: 3"),
            "{name} {stats}"
        );
        assert!(stats.contains("parsed=[] generated=[]"));
        check_incremental_object(&dir, 3);
        incremental_build(&dir, &["input.c"], 3, 3);
        assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
        fs::write(&file, change.replace("x + counter", "x - counter")).unwrap();
        check_incremental_object(&dir, 2);
        check_incremental_object(&dir, 3);
        fs::write(&file, change.replace("int member", "long pad; int member")).unwrap();
        check_incremental_object(&dir, 0);
        check_incremental_object(&dir, 3);
        fs::write(&file, change.replace("compute(int x)", "compute(double x)")).unwrap();
        check_incremental_object(&dir, 0);
    }
}

#[test]
fn capsules_reject_new_shadowing_and_initialized_storage() {
    let dir = incremental_dir("capsule-shadow");
    let file = dir.join("input.c");
    let src = "int f(void) { int local = 1; return local; }";
    fs::write(&file, src).unwrap();
    check_incremental_object(&dir, 0);
    fs::write(&file, format!("int local;\n{src}")).unwrap();
    check_incremental_object(&dir, 0);
    fs::write(&file, format!("int other = 1;\nint local;\n{src}")).unwrap();
    check_incremental_object(&dir, 0);
}

#[test]
fn replay_checks_macro_state_and_include_order() {
    let dir = incremental_dir("replay");
    fs::create_dir_all(dir.join("pp")).unwrap();
    fs::write(dir.join("pp/replay.h"), include_str!("run/pp/replay.h")).unwrap();
    fs::write(dir.join("first.c"), include_str!("run/pp_replay.c")).unwrap();
    fs::write(dir.join("names.h"), "#define Score Renamed\n").unwrap();
    let include = "#include \"pp/replay.h\"\n";
    let names = "#include \"names.h\"\n";
    for (before, after, hits) in [
        ("", "", 1),
        (names, "", 0),
        ("", names, 1),
        ("#define BONUS 2\n", "", 0),
    ] {
        let source = format!("{before}{include}{after}Count other(void) {{ return BONUS; }}");
        fs::write(dir.join("second.c"), source).unwrap();
        let clean = driver(&dir, &["-c", "second.c", "-o", "ref.o"]);
        assert!(clean.status.success(), "{}", text(&clean.stderr));
        for mode in [
            vec![],
            vec!["--incremental", "cache", "--verify-objects", "--ripple"],
        ] {
            let mut args = vec!["--stats", "-j1", "-c", "first.c", "second.c"];
            args.extend(mode);
            let out = driver(&dir, &args);
            let stats = text(&out.stderr);
            assert!(out.status.success(), "{stats}");
            assert!(
                stats.contains(&format!("headers replayed: {hits}\n")),
                "{stats}"
            );
            assert!(
                stats.contains(&format!("typedefs replayed: {}\n", 2 * hits)),
                "{stats}"
            );
            assert_eq!(
                fs::read(dir.join("second.o")).unwrap(),
                fs::read(dir.join("ref.o")).unwrap()
            );
        }
    }
}

#[test]
fn replay_preserves_diagnostics_and_local_bindings() {
    let dir = incremental_dir("replay-diagnostics");
    let include = "#include \"common.h\"\n";
    let header = include_str!("run/pp/replay.h");
    fs::write(dir.join("first.c"), format!("{include}Score first;")).unwrap();
    for (prefix, body, ok) in [
        ("int Score;\n", "", false),
        ("typedef double Count;\n", "", false),
        ("#define BONUS 7\n", "", false),
        ("int f(void) {\n", "Score x = BONUS; return x; }", true),
        ("", "int g(void) {return missing;}", false),
    ] {
        fs::write(dir.join("common.h"), header).unwrap();
        fs::write(dir.join("second.c"), format!("{prefix}{include}{body}")).unwrap();
        let single = driver(&dir, &["-c", "second.c", "-o", "ref.o"]);
        assert_eq!(single.status.success(), ok, "{}", text(&single.stderr));
        for jobs in ["-j1", "-j2"] {
            let result = driver(&dir, &[jobs, "-c", "first.c", "second.c"]);
            assert_eq!(result.status, single.status);
            assert_eq!(text(&result.stderr), text(&single.stderr));
            if ok {
                assert_eq!(
                    fs::read(dir.join("ref.o")).unwrap(),
                    fs::read(dir.join("second.o")).unwrap()
                );
            }
        }
    }
    fs::write(dir.join("second.c"), format!("{include}Count second;")).unwrap();
    for extra in [
        "#warning observe\n",
        "#include \"nested.h\"\n",
        "#ifdef FOO\n#endif\n",
    ] {
        fs::write(dir.join("nested.h"), "#warning nested\n").unwrap();
        fs::write(dir.join("common.h"), format!("{header}{extra}")).unwrap();
        let mut warnings = Vec::new();
        for src in ["first.c", "second.c"] {
            warnings.extend(driver(&dir, &["-c", src]).stderr);
        }
        let out = driver(&dir, &["-j1", "-c", "first.c", "second.c", "--stats"]);
        let stats = text(&out.stderr);
        assert!(
            out.status.success() && stats.contains("headers replayed: 1\n"),
            "{stats}"
        );
        assert_eq!(
            stats.split_once("kqcc: stats").unwrap().0.as_bytes(),
            warnings
        );
    }
}

#[test]
fn replay_uses_the_resolved_header_and_current_contents() {
    let dir = incremental_dir("replay-resolution");
    let header = include_str!("run/pp/replay.h");
    for sub in ["early", "late"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let less = dir.join("late/shared.h");
    fs::write(&less, header).unwrap();
    let more = dir.join("early/shared.h");
    if more.exists() {
        fs::remove_file(&more).unwrap();
    }
    for name in ["one", "two"] {
        fs::write(
            dir.join(format!("{name}.c")),
            format!("#include <shared.h>\nScore {name}(void) {{return BONUS;}}"),
        )
        .unwrap();
    }
    let build = || {
        let out = driver(
            &dir,
            &[
                "--incremental",
                "cache",
                "--stats",
                "-j1",
                "-Iearly",
                "-Ilate",
                "-c",
                "one.c",
                "two.c",
            ],
        );
        let stats = text(&out.stderr);
        assert!(
            out.status.success() && stats.contains("headers replayed: 1\n"),
            "{stats}"
        );
        let clean = driver(&dir, &["-Iearly", "-Ilate", "-c", "two.c", "-o", "ref.o"]);
        assert!(clean.status.success());
        let bytes = fs::read(dir.join("two.o")).unwrap();
        assert_eq!(bytes, fs::read(dir.join("ref.o")).unwrap());
        bytes
    };
    let original = build();
    fs::write(&more, header.replace("BONUS 2", "BONUS 3")).unwrap();
    let changed = build();
    assert_ne!(original, changed);
    let time = more.metadata().unwrap().modified().unwrap();
    fs::write(&more, header.replace("BONUS 2", "BONUS 4")).unwrap();
    fs::File::open(&more).unwrap().set_modified(time).unwrap();
    assert_ne!(changed, build());
}

#[test]
fn header_stamps_never_hide_an_edit() {
    let dir = incremental_dir("header-stamps");
    fs::write(dir.join("input.c"), include_str!("run/pp_header_stamp.c")).unwrap();
    let path = dir.join("value.h");
    let header = |n: u32| format!("#define VALUE {n}\n");
    let args = ["-DSHARED_HEADER"];
    let reread = || {
        let result = driver(
            &dir,
            &[
                "--incremental",
                "cache",
                "--stats",
                "-DSHARED_HEADER",
                "-c",
                "input.c",
            ],
        );
        let report = text(&result.stderr);
        assert!(report.contains("objects restored: 1\n"), "{report}");
        !report.contains("recorded headers reread: 0\n")
    };

    // A second write can share the first one's timestamp. Compare the
    // contents until the last change is old enough to tell them apart.
    for n in 10..30 {
        fs::write(&path, header(n)).unwrap();
        check_object_decision(&dir, &args, "misses");
        assert!(reread());
    }

    std::thread::sleep(std::time::Duration::from_millis(3100));
    // The first hit refreshes the record. Later ones read no headers.
    assert!(reread());
    assert!(!reread());
    check_object_decision(&dir, &args, "matches");

    // Same size and modification time, in place and through a rename.
    let time = path.metadata().unwrap().modified().unwrap();
    let write = |path: &Path, n| {
        fs::write(path, header(n)).unwrap();
        fs::File::open(path).unwrap().set_modified(time).unwrap();
    };
    write(&path, 42);
    check_object_decision(&dir, &args, "misses");
    write(&dir.join("new.h"), 43);
    fs::rename(dir.join("new.h"), &path).unwrap();
    check_object_decision(&dir, &args, "misses");
    // A replacement with the same contents is still a match.
    write(&dir.join("new.h"), 43);
    fs::rename(dir.join("new.h"), &path).unwrap();
    check_object_decision(&dir, &args, "matches");
    assert!(reread());

    // Neither a directory nor a missing file can satisfy the record.
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    for _ in 0..2 {
        let flags = ["-c", "input.c", "-DSHARED_HEADER"];
        let clean = driver(&dir, &flags);
        let cached = driver(&dir, &[&flags[..], &["--incremental", "cache"]].concat());
        assert_eq!(clean.status.code(), Some(1));
        assert_eq!(text(&cached.stderr), text(&clean.stderr));
        let _ = fs::remove_dir(&path);
    }
    write(&path, 43);
    check_object_decision(&dir, &args, "matches");
}

#[test]
fn capsules_check_both_sides_of_multiple_edits() {
    let source = include_str!("run/capsule_edits.c");
    let changed = source
        .replace("int unused_before;\n", "")
        .replace(
            "extern int unused_call(void);",
            "long unrelated;\nextern int another(void);",
        )
        .replace("typedef long UnusedType;", "typedef int OtherType;");
    for (name, old, new, skipped) in [
        ("insert", source, changed.as_str(), 3),
        ("remove", changed.as_str(), source, 3),
        (
            "shadow",
            source,
            &changed.replace("long unrelated;", "long local_record;"),
            2,
        ),
        (
            "layout",
            source,
            &changed.replace("int value;", "int pad; int value;"),
            1,
        ),
        (
            "type",
            source,
            &changed.replace("int total;", "long total;"),
            1,
        ),
    ] {
        for prefix in ["", "#define STREAM 1\n"] {
            let dir = incremental_dir(&format!("edits-{name}-{}", prefix.len()));
            let file = dir.join("input.c");
            fs::write(&file, format!("{prefix}{old}")).unwrap();
            check_incremental_object(&dir, 0);
            fs::write(&file, format!("{prefix}{new}")).unwrap();
            check_incremental_object(&dir, skipped);
            check_incremental_object(&dir, 3);
            incremental_build(&dir, &["input.c"], 3, 3);
            assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
        }
    }
}

// Follow each edit through typedefs, objects and records to the functions
// that depend on it. Everything else must keep its code.
#[test]
fn capsules_follow_layouts_types_and_signatures() {
    let header = include_str!("run/pp/capsule_layout.h");
    let source = include_str!("run/capsule_layout.c");
    let include = "#include \"pp/capsule_layout.h\"\n";
    let base = source.replace(include, header);
    let unrelated = "struct Extra { unsigned bits : 3, : 2; const char *text[4]; };
typedef struct Extra *(*Make)(struct Extra *, int (*)(void));
extern struct Extra *make(const struct Extra *from, unsigned long, ...), *spare;
_Static_assert(sizeof(struct Extra) == 40, \"size\");
union { int word; float real; } either;
";
    for (name, old, new, skipped) in [
        ("field", "{ int first;", "{ long pad; int first;", 4),
        ("node", "*next;", "*next; int depth;", 5),
        ("enumerator", "Red,", "Red, Blue,", 6),
        ("constant", "= 3", "= 4", 6),
        (
            "unrelated",
            "enum Color",
            &format!("{unrelated}enum Color"),
            7,
        ),
        (
            "forward",
            "struct Record {",
            "struct Node;\nstruct Record {",
            5,
        ),
        (
            "earlier",
            "struct Record {",
            "extern struct Record *early;\nstruct Record {",
            4,
        ),
        ("signature", "plain(int x)", "plain(long x)", 5),
        (
            "alias",
            "typedef struct Record Alias;\nAlias",
            "typedef long Alias;\nstruct Record",
            4,
        ),
        (
            "complete",
            "enum Color",
            "struct Record2 { int a; };\nenum Color",
            7,
        ),
        ("list", "Alias shared;", "Alias shared, *front;", 5),
        ("static", "enum Color", "static int filler;\nenum Color", 0),
        ("data", "enum Color", "int filler = 1;\nenum Color", 0),
        ("shadow", "enum Color", "int last;\nenum Color", 6),
        (
            "parameter",
            "enum Color",
            "int other(int last);\nenum Color",
            7,
        ),
    ] {
        let changed = base.replacen(old, new, 1);
        assert_ne!(base, changed, "{name}");
        for (prefix, before, after) in [
            ("", &base, &changed),
            ("", &changed, &base),
            ("#define STREAM 1\n", &base, &changed),
            ("#define STREAM 1\n", &changed, &base),
        ] {
            let dir = incremental_dir(&format!("layout-{name}"));
            let file = dir.join("input.c");
            fs::write(&file, format!("{prefix}{before}")).unwrap();
            check_incremental_object(&dir, 0);
            fs::write(&file, format!("{prefix}{after}")).unwrap();
            check_incremental_object(&dir, skipped);
            check_incremental_object(&dir, 7);
        }
    }
}

// Whether two integer types can be different enums depends on enums that
// the function never mentions.
#[test]
fn unrelated_enums_reach_cached_functions() {
    let dir = incremental_dir("enum-identity");
    let file = dir.join("input.c");
    let body = "struct s { unsigned n; }; int f(struct s *a, struct s *b) {
    return __builtin_types_compatible_p(typeof(a->n), typeof(b->n)); }";
    for prefix in ["", "#define STREAM 1\n"] {
        fs::write(&file, format!("{prefix}enum a {{ A }};\n{body}")).unwrap();
        check_incremental_object(&dir, 0);
        check_incremental_object(&dir, 0);
        fs::write(
            &file,
            format!("{prefix}enum a {{ A }}; enum b {{ B }};\n{body}"),
        )
        .unwrap();
        check_incremental_error(&dir);
    }
}

#[test]
fn capsules_reparse_when_an_earlier_use_can_change() {
    for (before, after, body) in [
        // Static data must not move under the code that follows it.
        (
            "struct S { int a; }; static struct S s = {1}; static int v = 7;",
            "struct S { int a, b; }; static struct S s = {1}; static int v = 7;",
            "int g(void) { return v; }",
        ),
        (
            "struct S; struct S *get(void); struct S { int a, b; };",
            "struct S; struct S *get(void); struct S { int b, a; };",
            "int g(void) { return get()->a; }",
        ),
        // Completing a record changes what an earlier pointer can do.
        (
            "struct S; extern struct S *p; int f(void) { return 1; }",
            "struct S; extern struct S *p; int f(void) { return 1; } struct S { int a, b; };",
            "int g(void) { return p != 0; }",
        ),
        // A tag in a prototype isn't the one at file scope.
        (
            "int f(struct S *); struct S *h(void); int k(struct S *);",
            "int f(struct S *); int k(struct S *);",
            "int g(void) { return 2; }",
        ),
        // The object keeps its name but not its size.
        (
            "typedef int T; extern T values[4]; int f(void) { return sizeof values; }",
            "typedef long T; extern T values[4]; int f(void) { return sizeof values; }",
            "int g(void) { return sizeof values[0]; }",
        ),
        (
            "enum { N = 2 }; struct A { char data[N]; }; struct B { struct A a[2]; int x; };",
            "enum { N = 8 }; struct A { char data[N]; }; struct B { struct A a[2]; int x; };",
            "int g(struct B *b) { return b->x; }",
        ),
    ] {
        for prefix in ["", "#define STREAM 1\n"] {
            let dir = incremental_dir("capsule-earlier");
            let file = dir.join("input.c");
            for text in [before, after, before] {
                fs::write(&file, format!("{prefix}{text}\n{body}\n")).unwrap();
                let clean = driver(&dir, &["-c", "input.c", "-o", "clean.o"]);
                let cached = driver(&dir, &["--incremental", "cache", "-c", "input.c"]);
                assert_eq!(cached, clean, "{text}");
                if clean.status.success() {
                    assert_eq!(
                        fs::read(dir.join("input.o")).unwrap(),
                        fs::read(dir.join("clean.o")).unwrap(),
                        "{text}"
                    );
                }
            }
        }
    }
}

// A skipped body has no expressions left to check, so an edit to the
// qualifiers of anything it names must parse it again.
#[test]
fn capsules_recheck_bodies_after_qualifier_edits() {
    for (before, after, body) in [
        ("extern int x;", "extern const int x;", "x = 1;"),
        ("int x = 1;", "const int x = 1;", "x++;"),
        ("extern int *p;", "extern const int *p;", "*p = 1;"),
        ("extern int *p;", "extern int *const p;", "p += 1;"),
        ("int *get(void);", "const int *get(void);", "get()[1]--;"),
        (
            "struct S { int a; };",
            "struct S { const int a; };",
            "s->a = 1;",
        ),
        (
            "struct S { int a; };",
            "struct S { const int a; };",
            "*s = *s;",
        ),
        (
            "struct S { struct T { int a; } t; };",
            "struct S { struct T { const int a; } t; };",
            "*s = *s;",
        ),
        ("typedef int T;", "typedef const int T;", "t[1] = 1;"),
        (
            "typedef int B; typedef B T;",
            "typedef const int B; typedef B T;",
            "t[1] = 1;",
        ),
        ("#define Q", "#define Q const", "q = 1;"),
        // These select other code without an error.
        (
            "extern int x;",
            "extern volatile int x;",
            "n = _Generic(&x, int *: 1, default: n);",
        ),
        (
            "extern int *p;",
            "extern int *restrict p;",
            "n = _Generic(&p, int **: 1, default: n);",
        ),
    ] {
        let later = "struct S; typedef struct S R; extern R *s;
#ifdef Q
extern Q int q;
#endif
";
        let later = if before.contains('T') && !before.contains("struct") {
            format!("{later}extern T t[2];\n")
        } else {
            later.to_string()
        };
        // Blank lines move the error without changing any token.
        for prefix in ["", "#define STREAM 1\n", "\n\n"] {
            let dir = incremental_dir("capsule-qualifiers");
            let file = dir.join("input.c");
            let functions = format!(
                "int first(void) {{ return 1; }}
int f(int n) {{ {body} return n; }}
int last(void) {{ return 2; }}
"
            );
            let source = |head: &str| format!("{head}\n{later}{functions}");
            fs::write(&file, source(before)).unwrap();
            check_incremental_object(&dir, 0);
            check_incremental_object(&dir, 3);
            fs::write(&file, format!("{prefix}{}", source(after))).unwrap();
            // A failed build leaves the last snapshot in place.
            let skipped = if body.contains("_Generic") {
                check_incremental_object(&dir, 2);
                2
            } else {
                check_incremental_error(&dir);
                3
            };
            fs::write(&file, source(before)).unwrap();
            check_incremental_object(&dir, skipped);
        }
    }

    // The same edit in a header that the source includes.
    let dir = incremental_dir("capsule-qualified-header");
    let source = "#include \"input.h\"\nvoid f(struct S *s) { s->a = 1; }\n";
    fs::write(dir.join("input.c"), source).unwrap();
    fs::write(dir.join("input.h"), "struct S { int a; };\n").unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 1);
    fs::write(dir.join("input.h"), "struct S { int const a; };\n").unwrap();
    check_incremental_error(&dir);
}

#[test]
fn replay_rechecks_nested_includes_guards_and_diagnostics() {
    let dir = incremental_dir("replay-nested");
    fs::create_dir_all(dir.join("pp")).unwrap();
    let outer = include_str!("run/pp/replay_outer.h");
    let inner = include_str!("run/pp/replay_inner.h");
    let source = include_str!("run/pp_replay_nested.c");
    fs::write(dir.join("first.c"), source).unwrap();
    fs::write(dir.join("pp/replay_outer.h"), outer).unwrap();
    for (before, after, addition, hits, ok) in [
        ("", "", "", 2, true),
        ("#include \"pp/replay_inner.h\"\n", "", "", 2, true),
        ("#define OUTER_H\n", "", "", 1, true),
        (
            "",
            "#undef OUTER_H\n#include \"pp/replay_outer.h\"\n",
            "",
            3,
            true,
        ),
        ("", "", "#warning nested warning\n", 2, true),
        ("int Points;\n", "", "", 2, false),
        ("#define EXTRA 17\n", "", "", 1, false),
    ] {
        fs::write(
            dir.join("pp/replay_inner.h"),
            inner.replace("#endif", &format!("{addition}#endif")),
        )
        .unwrap();
        fs::write(dir.join("second.c"), format!("{before}{source}{after}")).unwrap();
        let first = driver(&dir, &["-c", "first.c"]);
        let single = driver(&dir, &["-c", "second.c", "-o", "ref.o"]);
        assert!(first.status.success());
        assert_eq!(single.status.success(), ok, "{}", text(&single.stderr));
        for jobs in ["-j1", "-j2"] {
            let result = driver(&dir, &[jobs, "-c", "first.c", "second.c", "--stats"]);
            assert_eq!(result.status, single.status, "{}", text(&result.stderr));
            let report = text(&result.stderr);
            assert_eq!(
                report.split("kqcc: stats").next().unwrap().as_bytes(),
                [first.stderr.as_slice(), single.stderr.as_slice()].concat()
            );
            if ok {
                if jobs == "-j1" {
                    assert!(
                        report.contains(&format!("headers replayed: {hits}\n")),
                        "{report}"
                    );
                }
                assert_eq!(
                    fs::read(dir.join("ref.o")).unwrap(),
                    fs::read(dir.join("second.o")).unwrap()
                );
            }
        }
    }
}

#[test]
fn replay_requires_the_same_macro_conditions() {
    let dir = incremental_dir("replay-config");
    fs::create_dir_all(dir.join("pp")).unwrap();
    let source = include_str!("run/pp_replay_config.c");
    fs::write(
        dir.join("pp/replay_config.h"),
        include_str!("run/pp/replay_config.h"),
    )
    .unwrap();
    fs::write(dir.join("first.c"), source).unwrap();
    // Every definition in the header is visible in the generated code.
    for (change, replayed) in [
        ("", true),
        ("#define UNRELATED 1\n", true),
        // Its value matters only when WIDTH is expanded.
        ("#define BASE 31\n#define SKIP\n", true),
        ("#define LIMIT 2\n", false),
        ("#define MODE\n", false),
        ("#define MODE\n#define LEVEL 2\n", false),
        ("#define configure renamed\n", false),
        ("#define size length\n", false),
        ("#define JOIN(a, b) SECOND\n", false),
        ("#define LEVEL __LINE__\n", false),
        ("int SECOND;\n", true),
    ] {
        let mut second = source.to_owned();
        for name in ["BASE", "LIMIT"] {
            if change.contains(&format!("#define {name} ")) {
                let line = second.find(&format!("#define {name} ")).unwrap();
                let end = line + second[line..].find('\n').unwrap() + 1;
                second.replace_range(line..end, "");
            }
        }
        fs::write(dir.join("second.c"), format!("{change}{second}")).unwrap();
        let single = driver(&dir, &["-c", "second.c", "-o", "ref.o"]);
        for jobs in ["-j1", "-j2"] {
            let _ = fs::remove_file(dir.join("second.o"));
            let result = driver(&dir, &["-c", jobs, "--stats", "first.c", "second.c"]);
            assert_eq!(result.status, single.status, "{change}");
            let report = text(&result.stderr);
            assert!(report.contains(&text(&single.stderr)), "{change}: {report}");
            if single.status.success() {
                assert_eq!(
                    fs::read(dir.join("ref.o")).unwrap(),
                    fs::read(dir.join("second.o")).unwrap(),
                    "{change}"
                );
                if jobs == "-j1" {
                    let hits = usize::from(replayed);
                    assert!(
                        report.contains(&format!("headers replayed: {hits}\n")),
                        "{change}: {report}"
                    );
                }
            }
        }
    }
}

/// A recorded header must notice that __has_include is gone, and a pragma that
/// restores a macro works the same in each translation unit.
#[test]
fn replay_follows_saved_macros_and_undefined_header_probes() {
    let dir = incremental_dir("replay-macros");
    fs::write(
        dir.join("probe.h"),
        "typedef int Probe;\n#ifdef __has_include\nenum { PROBE = 1 };
#else\nenum { PROBE = 2 };\n#endif\n",
    )
    .unwrap();
    fs::write(
        dir.join("saved.h"),
        "typedef long Saved;\n#pragma push_macro(\"SIZE\")\n#undef SIZE\n#define SIZE 5
static char saved[SIZE];\n#pragma pop_macro(\"SIZE\")\n",
    )
    .unwrap();
    let includes = "#include \"probe.h\"\n#include \"saved.h\"\n";
    // gcc 13 crashes on LOOP. A restored name has to stay hidden from the
    // rest of the replacement it is in.
    let body = "#define LOOP _Pragma(\"push_macro(\\\"LOOP\\\")\") \\
  _Pragma(\"pop_macro(\\\"LOOP\\\")\") LOOP
int LOOP = PROBE * 100 + SIZE * 10 + sizeof(saved);\n";
    let sources = [
        ("one", format!("#define SIZE 3\n{includes}{body}")),
        (
            "two",
            format!("#undef __has_include\n#define SIZE 4\n{includes}{body}"),
        ),
        ("three", format!("#define SIZE 3\n{includes}{body}")),
    ];
    let object = |name: &str| fs::read(dir.join(format!("{name}.o"))).unwrap();
    let mut clean = Vec::new();
    for ((name, source), value) in sources.iter().zip([135, 245, 135]) {
        let file = format!("{name}.c");
        let check = format!(
            "{source}_Static_assert(PROBE * 100 + SIZE * 10 + sizeof(saved) == {value}, \"\");\n"
        );
        fs::write(dir.join(&file), check).unwrap();
        let out = driver(&dir, &["-c", &file]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        clean.push(object(name));
    }
    for flags in [
        &["-j1"][..],
        &["-j3"],
        &["--incremental", "cache"],
        &["--incremental", "cache"],
    ] {
        let args = [flags, &["-c", "one.c", "two.c", "three.c"]].concat();
        let out = driver(&dir, &args);
        assert!(out.status.success(), "{}", text(&out.stderr));
        for ((name, _), expected) in sources.iter().zip(&clean) {
            assert!(object(name) == *expected, "{name} {flags:?}");
        }
    }
}

#[test]
fn replay_resolves_macro_selected_children_again() {
    let dir = incremental_dir("replay-select");
    let outer = include_str!("run/pp/replay_outer.h").replace("\"replay_inner.h\"", "SELECT");
    let inner = include_str!("run/pp/replay_inner.h");
    fs::write(dir.join("outer.h"), outer).unwrap();
    fs::write(dir.join("left.h"), inner).unwrap();
    fs::write(dir.join("right.h"), inner.replace("EXTRA 2", "EXTRA 42")).unwrap();
    for name in ["left", "right"] {
        fs::write(dir.join(format!("{name}.c")), format!("#define SELECT \"{name}.h\"\n#include \"outer.h\"\nPoints value(void) {{ return EXTRA; }}")).unwrap();
    }
    let result = driver(&dir, &["-c", "-j1", "left.c", "right.c", "--stats"]);
    assert!(
        result.status.success() && text(&result.stderr).contains("headers replayed: 1\n"),
        "{}",
        text(&result.stderr)
    );
    assert_ne!(
        fs::read(dir.join("left.o")).unwrap(),
        fs::read(dir.join("right.o")).unwrap()
    );
    assert!(
        driver(&dir, &["-c", "right.c", "-o", "ref.o"])
            .status
            .success()
    );
    assert_eq!(
        fs::read(dir.join("ref.o")).unwrap(),
        fs::read(dir.join("right.o")).unwrap()
    );
}

#[test]
fn literal_replay_retains_later_bodies_when_line_numbers_change() {
    let dir = incremental_dir("literal-replay");
    let file = dir.join("input.c");
    let source = include_str!("run/pp_incremental_literals.c");
    fs::write(&file, source).unwrap();
    check_incremental_object(&dir, 0);
    check_incremental_object(&dir, 3);
    fs::write(&file, format!("\n{source}")).unwrap();
    check_incremental_object(&dir, 2);
    check_incremental_object(&dir, 3);
    incremental_build(&dir, &["input.c"], 3, 3);
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    for word in ["longer", "short", "other"] {
        fs::write(&file, source.replace("ready", word)).unwrap();
        check_incremental_object(&dir, 0);
        check_incremental_object(&dir, 3);
    }
}

#[test]
fn single_file_stack_fallback_and_atomic_output_modes() {
    use std::os::unix::fs::PermissionsExt;
    let dir = incremental_dir("output-modes");
    fs::write(dir.join("input.c"), include_str!("run/output_atomic.c")).unwrap();
    // With a small hard stack limit, compilation still gets its own stack.
    for (flag, mode) in [("", 0o750), ("-c", 0o640), ("-E", 0o640)] {
        let mut cmd = Command::new("sh");
        cmd.current_dir(&dir).args([
            "-c",
            "umask 027 && ulimit -s 2048 && exec \"$@\"",
            "sh",
            KQCC,
        ]);
        if !flag.is_empty() {
            cmd.arg(flag);
        }
        let result = run(cmd.args(["input.c", "-o", "out"]));
        assert!(result.status.success(), "{}", text(&result.stderr));
        let out = dir.join("out");
        assert_eq!(
            fs::metadata(&out).unwrap().permissions().mode() & 0o777,
            mode
        );
        if flag.is_empty() {
            assert_eq!(run_program(&out).status.code(), Some(42));
        }
    }
    let collision = run(Command::new("sh").current_dir(&dir).args([
        "-c",
        "echo .kqcc-$$-0 > marker && echo keep > .kqcc-$$-0 && exec \"$@\"",
        "sh",
        KQCC,
        "input.c",
        "-o",
        "out",
    ]));
    assert!(collision.status.success(), "{}", text(&collision.stderr));
    let marker = fs::read_to_string(dir.join("marker")).unwrap();
    let path = dir.join(marker.trim());
    assert_eq!(fs::read(&path).unwrap(), b"keep\n");
    fs::remove_file(path).unwrap();
}

#[test]
fn repeated_angle_search_keeps_quoted_paths_and_prefix_locations() {
    let dir = incremental_dir("angle-search");
    fs::create_dir_all(dir.join("inc")).unwrap();
    fs::write(dir.join("inc/which.h"), "#define NUMBER 40\n").unwrap();
    fs::write(dir.join("which.h"), "#define OTHER 2\n").unwrap();
    let source = "  # include <which.h>\n# include \"which.h\"\n#include <which.h>\nint main(void) { return NUMBER + OTHER; }";
    fs::write(dir.join("input.c"), source).unwrap();
    let result = driver(&dir, &["-Iinc", "input.c"]);
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    fs::write(dir.join("input.c"), "  #  def\\\nine 3\n").unwrap();
    let result = driver(&dir, &["-E", "input.c"]);
    assert!(!result.status.success());
    assert!(
        text(&result.stderr).contains("input.c:2:5:"),
        "{}",
        text(&result.stderr)
    );
}

#[test]
fn make_dependencies_match_gcc_and_track_header_edits() {
    let dir = incremental_dir("make-deps");
    fs::write(dir.join("input.c"), include_str!("run/make_flags.c")).unwrap();
    fs::write(dir.join("my header.h"), "#include \"cost$1.h\"\n").unwrap();
    fs::write(dir.join("cost$1.h"), "#define ANSWER 42\n").unwrap();
    let args = [
        "-c",
        "-std=c11",
        "-O0",
        "-pthread",
        "-DCHECK_MAKE_FLAGS",
        "-MMD",
        "-MP",
        "-MF",
        "rules.d",
        "-MQobj name.o",
        "-MT",
        "alias",
        "input.c",
        "-oout.o",
    ];
    let result = run(Command::new("gcc").current_dir(&dir).args(args));
    assert!(result.status.success(), "{}", text(&result.stderr));
    let expected = fs::read_to_string(dir.join("rules.d")).unwrap();
    let normal = |s: &str| s.replace("\\\n ", " ").replace("\n\n", "\n");
    for _ in 0..2 {
        fs::remove_file(dir.join("rules.d")).unwrap();
        let result = run(Command::new(KQCC)
            .current_dir(&dir)
            .args(args)
            .args(["--incremental", "cache"]));
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(
            normal(&fs::read_to_string(dir.join("rules.d")).unwrap()),
            normal(&expected)
        );
    }
    let built = driver(
        &dir,
        &[
            "-pthread",
            "-DCHECK_MAKE_FLAGS",
            "-MMD",
            "-c",
            "input.c",
            "-oout.o",
        ],
    );
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(
        fs::read_to_string(dir.join("out.d")).unwrap(),
        "out.o: input.c my\\ header.h cost$$1.h\n"
    );
    assert!(
        driver(&dir, &["out.o", "-ldl", "-pthread"])
            .status
            .success()
    );
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(42));
    fs::write(dir.join("my header.h"), "#define ANSWER 21\n").unwrap();
    let result = run(Command::new(KQCC)
        .current_dir(&dir)
        .args(args)
        .args(["--incremental", "cache"]));
    assert!(result.status.success());
    assert!(
        !fs::read_to_string(dir.join("rules.d"))
            .unwrap()
            .contains("cost")
    );
    assert!(driver(&dir, &["out.o"]).status.success());
    assert_eq!(run_program(&dir.join("a.out")).status.code(), Some(21));
}

// Compare each cached build with a clean one that has the same options.
#[test]
fn restored_objects_write_the_same_dependencies() {
    let dir = incremental_dir("restored-deps");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::create_dir_all(dir.join("inc")).unwrap();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    write(
        "input.c",
        "#include <stdio.h>\n#include \"a b.h\"\n#include \"sub/c.h\"\n#include <sys.h>\n\
         #include \"a b.h\"\n#warning note\nint f(void) { return A + C + S; }\n",
    );
    write(
        "a b.h",
        "#ifndef AB\n#define AB\n#include \"sub/c.h\"\n#define A 1\n#endif\n",
    );
    write("sub/c.h", "#pragma once\n#define C 2\n");
    write("inc/sys.h", "#define S 3\n");
    let check = |flags: &[&str], object: &str, rules: &str, restored: bool| {
        for path in [object, rules] {
            let _ = fs::remove_file(dir.join(path));
        }
        let args = [&["-Iinc", "-c", "input.c"], flags].concat();
        let clean = driver(&dir, &args);
        assert!(clean.status.success(), "{}", text(&clean.stderr));
        let expected = [object, rules].map(|path| fs::read(dir.join(path)).unwrap());
        for path in [object, rules] {
            fs::remove_file(dir.join(path)).unwrap();
        }
        let cached = driver(
            &dir,
            &[&args[..], &["--incremental", "cache", "--stats"]].concat(),
        );
        let stats = text(&cached.stderr);
        assert!(cached.status.success(), "{stats}");
        assert!(stats.starts_with(&text(&clean.stderr)), "{stats}");
        assert!(
            stats.contains(&format!("objects restored: {}\n", u8::from(restored))),
            "{flags:?} {stats}"
        );
        let found = [object, rules].map(|path| fs::read(dir.join(path)).unwrap());
        assert!(found == expected, "{flags:?}");
        String::from_utf8(found[1].clone()).unwrap()
    };
    // A build without dependencies must record enough for a later one.
    let first = driver(&dir, &["-Iinc", "--incremental", "cache", "-c", "input.c"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let rules = check(&["-MMD"], "input.o", "input.d", true);
    assert_eq!(rules, "input.o: input.c a\\ b.h sub/c.h inc/sys.h\n");
    // Names, targets and phony rules come from the current command.
    check(&["-MMD", "-o", "other.o"], "other.o", "other.d", true);
    check(&["-MMD", "-MF", "x.d"], "input.o", "x.d", true);
    check(
        &["-MMD", "-MT", "all", "-MQ", "a b"],
        "input.o",
        "input.d",
        true,
    );
    let rules = check(&["-MMD", "-MP"], "input.o", "input.d", true);
    assert!(
        rules.ends_with("a\\ b.h:\nsub/c.h:\ninc/sys.h:\n"),
        "{rules}"
    );
    // An edit can change the headers of the rule.
    write("sub/c.h", "#pragma once\n#include \"d.h\"\n");
    write("sub/d.h", "#define C 5\n");
    let rules = check(&["-MMD"], "input.o", "input.d", false);
    assert!(rules.contains("sub/d.h"), "{rules}");
    check(&["-MMD"], "input.o", "input.d", true);
    // A header that shadows a recorded one changes its path.
    write("sys.h", "#define S 3\n");
    check(&["-MMD", "-I."], "input.o", "input.d", false);
    write("inc/d.h", "#define C 6\n");
    fs::remove_file(dir.join("sub/d.h")).unwrap();
    let rules = check(&["-MMD"], "input.o", "input.d", false);
    assert!(rules.contains("inc/d.h"), "{rules}");
    // The rule may not replace a header, even when nothing is compiled.
    let result = driver(
        &dir,
        &[
            "-Iinc",
            "-MMD",
            "-MF",
            "a b.h",
            "--incremental",
            "cache",
            "-c",
            "input.c",
        ],
    );
    assert_eq!(result.status.code(), Some(1), "{}", text(&result.stderr));
    assert!(
        fs::read_to_string(dir.join("a b.h"))
            .unwrap()
            .contains("#define A 1")
    );
}

#[test]
fn dependency_options_protect_inputs_and_reject_unsupported_modes() {
    let dir = incremental_dir("make-errors");
    let source = include_str!("run/make_flags.c");
    fs::write(dir.join("input.c"), source).unwrap();
    for flags in [
        &["-MMD"][..],
        &["-MFx.d", "-c"],
        &["-MQobj", "-c"],
        &["-MMD", "-c", "-MT"],
        &["-std=c23"],
        &["-fPIC"],
        &["-Wunknown"],
    ] {
        let result = run(Command::new(KQCC)
            .current_dir(&dir)
            .arg("input.c")
            .args(flags));
        assert_eq!(result.status.code(), Some(2), "{flags:?}");
    }
    for path in ["input.c", "./input.o"] {
        fs::write(dir.join("input.o"), b"before").unwrap();
        let result = driver(&dir, &["-MMD", "-MF", path, "-c", "input.c"]);
        assert_eq!(result.status.code(), Some(1), "{}", text(&result.stderr));
        assert_eq!(fs::read(dir.join("input.o")).unwrap(), b"before");
        assert_eq!(fs::read_to_string(dir.join("input.c")).unwrap(), source);
    }
}

#[test]
fn headers_in_folders_follow_the_search_order() {
    let dir = incremental_dir("header-folders");
    let write = |name: &str, text: &str| {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    for old in ["one", "two", "three"] {
        let _ = fs::remove_dir_all(dir.join(old));
    }
    // The first directory has no such folder and the second only one header.
    write("one/other/a.h", "");
    write("two/sub/a.h", "int a = 2;\n");
    write("three/sub/a.h", "int a = 3;\n");
    write("three/sub/b.h", "int b = 3;\n");
    write(
        "input.c",
        "#include <sub/a.h>\n#include <sub/b.h>\n#include <sys/types.h>\n
         #if __has_include(<sub/c.h>) || __has_include(<none/c.h>)\nint c;\n#endif\n",
    );
    let check = |restored: bool, values: [&str; 3]| {
        let flags = ["-Ione", "-Itwo", "-Ithree"];
        let clean = driver(&dir, &[&flags[..], &["-E", "input.c"]].concat());
        let expanded = text(&clean.stdout).replace(char::is_whitespace, "");
        for value in values {
            assert!(expanded.contains(value), "{value}: {expanded}");
        }
        let clean = driver(&dir, &[&flags[..], &["-c", "input.c"]].concat());
        assert!(clean.status.success(), "{}", text(&clean.stderr));
        let object = fs::read(dir.join("input.o")).unwrap();
        let cached = driver(
            &dir,
            &[
                &flags[..],
                &["--stats", "--incremental", "cache", "-c", "input.c"],
            ]
            .concat(),
        );
        let stats = text(&cached.stderr);
        let count = format!("objects restored: {}\n", u8::from(restored));
        assert!(stats.contains(&count), "{stats}");
        assert_eq!(fs::read(dir.join("input.o")).unwrap(), object);
    };
    check(false, ["inta=2;", "intb=3;", ""]);
    check(true, ["inta=2;", "intb=3;", ""]);
    // A new folder can shadow a header or satisfy a conditional include.
    write("one/sub/b.h", "int b = 1;\n");
    check(false, ["inta=2;", "intb=1;", ""]);
    write("one/none/c.h", "");
    check(false, ["inta=2;", "intb=1;", "intc;"]);
    check(true, ["inta=2;", "intb=1;", "intc;"]);
}

#[test]
fn missing_posix_declarations_keep_remapped_header_locations() {
    let dir = incremental_dir("posix-diagnostic");
    let source = "#include \"calls.h\"\nint main(void) { return wrapper(); }";
    fs::write(dir.join("input.c"), source).unwrap();
    fs::write(
        dir.join("calls.h"),
        "#line 90 \"port.h\"\nint wrapper(void) { return read(0,0,0); }",
    )
    .unwrap();
    for flags in [&[][..], &["--incremental", "cache"]] {
        let out = run(Command::new(KQCC)
            .current_dir(&dir)
            .args(flags)
            .arg("input.c"));
        let error = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1));
        assert!(error.contains("port.h:90:28: error: call to undeclared function 'read'. Check that <unistd.h> is included"),"{error}");
        assert!(
            error.contains("   90 | int wrapper(void) { return read(0,0,0); }"),
            "{error}"
        );
    }
}

// Sources for a debugger: two files, a header and a remapped section.
fn debug_dir(name: &str) -> PathBuf {
    let dir = incremental_dir(name);
    for (name, source) in [
        ("main.c", include_str!("debug/main.c")),
        ("util.c", include_str!("debug/util.c")),
        ("util.h", include_str!("debug/util.h")),
    ] {
        fs::write(dir.join(name), source).unwrap();
    }
    dir
}

fn tool(dir: &Path, name: &str, args: &[&str]) -> String {
    let out = run(Command::new(name).current_dir(dir).args(args));
    assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    text(&out.stdout) + &text(&out.stderr)
}

fn build(dir: &Path, args: &[&str]) {
    let out = driver(dir, args);
    assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
}

// The ways to link the two files, including next to code from gcc.
fn debug_programs(dir: &Path) -> [&'static str; 5] {
    build(dir, &["-g", "-c", "main.c"]);
    build(dir, &["-g", "-c", "util.c"]);
    tool(
        dir,
        "gcc",
        &["-g", "-gz=none", "-c", "util.c", "-o", "gcc.o"],
    );
    let objects = ["main.o", "util.o", "-o", "by-gcc"];
    tool(dir, "gcc", &[&["-no-pie"][..], &objects].concat());
    build(dir, &["main.o", "util.o", "-o", "by-kqcc"]);
    build(dir, &["-g", "main.c", "util.c", "-o", "direct"]);
    build(dir, &["main.o", "gcc.o", "-o", "mixed"]);
    fs::write(
        dir.join("one.c"),
        "#include \"main.c\"\n#include \"util.c\"\n",
    )
    .unwrap();
    build(dir, &["-g", "one.c", "-o", "one"]);
    ["by-gcc", "by-kqcc", "direct", "mixed", "one"]
}

#[test]
fn debug_sections_are_well_formed() {
    let dir = debug_dir("debug-sections");
    for program in debug_programs(&dir) {
        assert_eq!(run_program(&dir.join(program)).stdout, b"total 9\n");
        let dump = tool(
            &dir,
            "readelf",
            &[
                "-W",
                "-S",
                "-l",
                "-s",
                "-d",
                "--debug-dump=info,abbrev,decodedline",
                program,
            ],
        );
        for bad in ["Warning", "Error", "<corrupt"] {
            assert!(!dump.contains(bad), "{program}: {dump}");
        }
        let source = tool(&dir, "objdump", &["-dl", program]);
        for line in ["main.c:13", "gen.y:102"] {
            assert!(source.contains(line), "{program}: {line}");
        }
        // objdump does not find this line in an object from gcc.
        let header = |line: &str| line.starts_with("util.h ") && line.contains(" 4 ");
        assert!(dump.lines().any(header), "{program}");
        // strip drops whatever no section covers.
        tool(&dir, "strip", &[program]);
        assert_eq!(run_program(&dir.join(program)).stdout, b"total 9\n");
    }
    // An object that -r combined keeps its lines, and -s drops them.
    build(&dir, &["-r", "main.o", "util.o", "-o", "both.o"]);
    build(&dir, &["both.o", "-o", "combined"]);
    assert!(tool(&dir, "objdump", &["-dl", "combined"]).contains("util.h:4"));
    build(&dir, &["main.o", "util.o", "-o", "plain", "-s"]);
    build(&dir, &["-g", "main.c", "util.c", "-o", "sources", "-s"]);
    build(&dir, &["main.o", "util.o", "-o", "linker", "-Wl,-S"]);
    build(&dir, &["-g", "one.c", "-o", "single", "-s"]);
    build(&dir, &["one.c", "-o", "lineless"]);
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    assert!(read("plain") == read("sources") && read("plain") == read("linker"));
    assert!(read("single") == read("lineless"));
    for program in ["combined", "plain", "single"] {
        assert_eq!(run_program(&dir.join(program)).stdout, b"total 9\n");
    }
    // This one has neither data nor a loader.
    fs::write(dir.join("static.c"), "int main(void) { return 3; }\n").unwrap();
    build(&dir, &["-g", "static.c", "-o", "static"]);
    tool(&dir, "strip", &["static"]);
    assert_eq!(run_program(&dir.join("static")).status.code(), Some(3));
    let lines = tool(
        &dir,
        "readelf",
        &["-W", "--debug-dump=decodedline", "main.o"],
    );
    for line in 11..=25 {
        let row = |l: &str| l.starts_with("main.c ") && l.contains(&format!(" {line} "));
        // Braces and labels have no code of their own.
        assert_eq!(lines.lines().any(row), ![16, 20].contains(&line), "{lines}");
    }
}

#[test]
fn gdb_stops_at_lines_steps_and_unwinds() {
    if Command::new("gdb").arg("--version").output().is_err() {
        eprintln!("skipped: gdb is not installed");
        return;
    }
    let dir = debug_dir("debug-gdb");
    fs::write(
        dir.join("script"),
        "\
set pagination off
set debuginfod enabled off
break main
break util.h:4
break gen.y:103
run
next 15
next 3
continue
backtrace
finish
next
backtrace
finish
next
next
info sharedlibrary
break *twice
run
continue
backtrace
stepi
backtrace
delete
finish
tbreak main.c:23
continue
step
step
step
tbreak printf
continue
backtrace
",
    )
    .unwrap();
    for program in debug_programs(&dir) {
        let out = tool(&dir, "gdb", &["-nx", "-batch", "-x", "script", program]);
        // gdb only shows some of the directories.
        let out = out.replace(&format!("{}/", dir.canonicalize().unwrap().display()), "");
        let mut rest = out.as_str();
        for want in [
            "main () at main.c:11",
            // next, through three loops
            "22\t    } while (j > 0);",
            "23\t    total += visit(total, twice);",
            "#0  inc (",
            "util.h:4",
            "#1 ",
            "in visit (",
            "gen.y:102",
            "#2 ",
            "in main () at main.c:23",
            // finish, next, finish
            "in visit (",
            "gen.y:102",
            "gen.y:103",
            "#0  visit (",
            "#1 ",
            "in main () at main.c:23",
            "23\t    total += visit(total, twice);",
            "24\t    printf(",
            // over the import stub and libc
            "25\t    return 0;",
            "libc.so.6",
            "twice () at main.c:4",
            "#1 ",
            "in main () at main.c:13",
            "#1 ",
            "in main () at main.c:13",
            "main () at main.c:13",
            // step into a function and the one it calls, and break in libc
            "23\t    total += visit(total, twice);",
            "visit (",
            "gen.y:102",
            "inc (",
            "util.h:4",
            "5\t    return x;",
            " in printf ",
            "#1 ",
            "in main () at main.c:24",
        ] {
            let Some(at) = rest.find(want) else {
                panic!("{program}: no {want:?} in\n{rest}\nfrom\n{out}");
            };
            rest = &rest[at + want.len()..];
        }
    }
}

#[test]
fn debugging_options_leave_the_code_alone() {
    let dir = debug_dir("debug-options");
    let text_of = |flags: &[&str]| {
        build(&dir, &[flags, &["-c", "main.c", "-o", "main.o"]].concat());
        tool(
            &dir,
            "objcopy",
            &["-O", "binary", "-j", ".text", "main.o", "text"],
        );
        (
            fs::read(dir.join("text")).unwrap(),
            fs::read(dir.join("main.o")).unwrap(),
        )
    };
    let (code, plain) = text_of(&[]);
    let (_, debug) = text_of(&["-g"]);
    assert_ne!(plain, debug);
    for flag in ["-g1", "-g2", "-g3", "-ggdb", "-ggdb3", "-gdwarf-5"] {
        assert_eq!(text_of(&[flag]), (code.clone(), debug.clone()), "{flag}");
    }
    for flags in [&["-g0"][..], &["-g", "-g0"]] {
        assert_eq!(text_of(flags), (code.clone(), plain.clone()), "{flags:?}");
    }
    for (flags, message) in [
        (&["-gdwarf-4"][..], "use '-gdwarf-5'"),
        (&["-gsplit-dwarf"], "unknown option '-gsplit-dwarf'"),
        (&["-g", "--ripple", "--incremental", "cache"], "--ripple"),
    ] {
        let out = driver(&dir, &[flags, &["-c", "main.c"]].concat());
        assert_eq!(out.status.code(), Some(2));
        assert!(text(&out.stderr).contains(message), "{}", text(&out.stderr));
    }
    // A program that needs no linker fails in the same way with -g.
    fs::write(dir.join("empty.c"), "int answer;\n").unwrap();
    for flags in [&[][..], &["-g"]] {
        let out = driver(&dir, &[flags, &["empty.c"]].concat());
        assert_eq!(
            text(&out.stderr).trim_end(),
            "empty.c: error: no 'main' function defined"
        );
    }
    build(&dir, &["-g", "-c", "empty.c"]);
    let dump = tool(&dir, "readelf", &["-W", "-S", "empty.o"]);
    assert!(!dump.contains(".debug"), "{dump}");
}

#[test]
fn incremental_line_information_matches_a_clean_build() {
    let dir = debug_dir("debug-incremental");
    let cached = ["-g", "--incremental", "cache", "--stats"];
    let check = |flags: &[&str], restored: bool| {
        build(&dir, &["-g", "-c", "main.c", "-o", "clean.o"]);
        let out = driver(&dir, &[flags, &["-c", "main.c", "-o", "main.o"]].concat());
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(
            fs::read(dir.join("main.o")).unwrap(),
            fs::read(dir.join("clean.o")).unwrap()
        );
        let stats = text(&out.stderr);
        let line = stats.lines().find(|l| l.contains("objects restored"));
        let count = line.unwrap().split_whitespace().last().unwrap();
        assert_eq!(count, if restored { "1" } else { "0" }, "{stats}");
    };
    // Functions and objects from a build without -g must not be used.
    build(&dir, &["--incremental", "cache", "-c", "main.c"]);
    check(&cached, false);
    check(&cached, true);
    let main = include_str!("debug/main.c");
    let header = include_str!("debug/util.h");
    for (name, source) in [
        // Before, between and inside functions, without changing a token.
        ("main.c", format!("\n\n{main}")),
        ("main.c", main.replace("int main", "\nint main")),
        (
            "main.c",
            main.replace("total = 0;\n    for", "total = 0; for"),
        ),
        ("main.c", main.replace("static", "#line 50 \"x.c\"\nstatic")),
        ("util.h", format!("// comment\n{header}")),
        ("util.h", header.replace("x++;", "\nx++;")),
    ] {
        fs::write(dir.join(name), source).unwrap();
        check(&cached, false);
        check(&cached, true);
        check(&[&cached[..], &["--verify-objects"]].concat(), false);
    }
    // A build without -g does not pick up the other object either.
    build(&dir, &["-c", "main.c", "-o", "clean.o"]);
    build(&dir, &["--incremental", "cache", "-c", "main.c"]);
    assert_eq!(
        fs::read(dir.join("main.o")).unwrap(),
        fs::read(dir.join("clean.o")).unwrap()
    );
}

#[test]
fn linking_debug_information_never_imports_or_mixes_formats() {
    let dir = debug_dir("debug-link");
    // Without line information the executable only names what it loads.
    build(&dir, &["main.c", "util.c", "-o", "plain"]);
    let sections = tool(&dir, "readelf", &["-WS", "plain"]);
    assert!(sections.contains(" .text ") && sections.contains(" .dynamic "));
    assert!(!sections.contains(".debug") && !sections.contains("Warning"));
    assert!(tool(&dir, "nm", &["plain"]).contains("no symbols"));
    let before = fs::read(dir.join("plain")).unwrap().len();
    tool(&dir, "strip", &["plain"]);
    assert!(fs::read(dir.join("plain")).unwrap().len() <= before + 64);
    assert_eq!(run_program(&dir.join("plain")).stdout, b"total 9\n");
    // Macro information uses section groups and more section names.
    tool(&dir, "gcc", &["-g3", "-O2", "-gz=none", "-c", "util.c"]);
    build(&dir, &["main.c", "util.o", "-o", "macros"]);
    assert_eq!(run_program(&dir.join("macros")).stdout, b"total 9\n");
    let dump = tool(
        &dir,
        "readelf",
        &["-W", "--debug-dump=info,macro", "macros"],
    );
    assert!(!dump.contains("Warning"), "{dump}");
    // A member of an archive only counts when it is linked.
    tool(&dir, "ar", &["rcs", "libutil.a", "util.o"]);
    build(&dir, &["main.c", "libutil.a", "-o", "archive"]);
    assert_eq!(
        fs::read(dir.join("archive")).unwrap(),
        fs::read(dir.join("macros")).unwrap()
    );
    let gz = run(Command::new("gcc")
        .current_dir(&dir)
        .args(["-g", "-gz=zlib", "-c", "util.c"]));
    if gz.status.success() {
        let out = driver(&dir, &["main.c", "util.o", "-o", "compressed"]);
        assert!(out.status.success());
        assert_eq!(
            text(&out.stderr).trim_end(),
            "kqcc: warning: util.o: compressed debugging information is not supported"
        );
        let sections = tool(&dir, "readelf", &["-WS", "compressed"]);
        assert!(!sections.contains(".debug"), "{sections}");
    }
}

#[test]
fn line_tables_follow_loops_blocks_and_discarded_branches() {
    let dir = incremental_dir("debug-rows");
    let source = "\
inline int late(void)
{ return 1; }
int first(int n) {
    int a[n + 1];
    for (int i = 0;
         i < n;
         i++)
        a[i] = ({ int t = i;
            t++;
            t; }) + late();
    if (1)
        n = a[1];
    else
        n = 2;
    goto end;
end:
    return n;
}
extern int late(void);
";
    fs::write(dir.join("rows.c"), source).unwrap();
    fs::write(
        dir.join("same.c"),
        format!("#define NONE\n#line 1\n{source}"),
    )
    .unwrap();
    let rows = |file: &str, object: &str| -> Vec<String> {
        build(&dir, &["-g", "-c", file, "-o", object]);
        let dump = tool(&dir, "readelf", &["-W", "--debug-dump=decodedline", object]);
        let rows = dump.lines().filter(|l| l.starts_with(file));
        let line = |l: &str| l.split_whitespace().nth(1).map(str::to_owned);
        rows.filter_map(line).collect()
    };
    // The external definition of an inline function comes last.
    let want = "3 4 5 6 8 9 8 7 12 15 17 18 1 2 -";
    assert_eq!(rows("rows.c", "rows.o").join(" "), want);
    assert_eq!(rows("same.c", "same.o").join(" "), want);

    let source = "\
int f(int n) {
    void *next = &&end;
    n++;
    goto *next;
end:
    return n;
}
";
    fs::write(dir.join("computed.c"), source).unwrap();
    assert_eq!(rows("computed.c", "computed.o").join(" "), "1 2 3 4 6 7 -");
}
