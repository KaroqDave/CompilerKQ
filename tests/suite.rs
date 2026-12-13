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
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let mut failures = Vec::new();

    for src in c_files("run") {
        let name = src.file_stem().unwrap().to_str().unwrap();
        let ours = tmp.join(format!("{name}.kqcc"));
        let theirs = tmp.join(format!("{name}.gcc"));

        let compile = run(Command::new(KQCC).arg(&src).arg("-o").arg(&ours));
        if !compile.status.success() {
            failures.push(format!("{name}: kqcc failed:\n{}", text(&compile.stderr)));
            continue;
        }
        let reference = run(Command::new("gcc")
            .args(["-O0", "-w", "-o"])
            .arg(&theirs)
            .arg(&src));
        assert!(
            reference.status.success(),
            "{name}: gcc rejects the test program:\n{}",
            text(&reference.stderr)
        );

        let got = run_program(&ours);
        let want = run_program(&theirs);
        if got.status != want.status {
            failures.push(format!(
                "{name}: {}, but with gcc: {}",
                got.status, want.status
            ));
        } else if got.stdout != want.stdout {
            failures.push(format!(
                "{name}: printed {:?}, but with gcc: {:?}",
                text(&got.stdout),
                text(&want.stdout)
            ));
        }
    }

    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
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
    for (a, b) in [(KQCC, "gcc"), ("gcc", KQCC), (KQCC, KQCC)] {
        for (compiler, file) in [(a, "library.c"), (b, "caller.c")] {
            let result = run(Command::new(compiler).current_dir(&dir).args(["-c", file]));
            assert!(
                result.status.success(),
                "{compiler} {file}: {}",
                text(&result.stderr)
            );
        }
        let result = run(Command::new("gcc").current_dir(&dir).args([
            "-no-pie",
            "library.o",
            "caller.o",
            "-o",
            "linked",
        ]));
        assert!(result.status.success(), "{}", text(&result.stderr));
        let result = run_program(&dir.join("linked"));
        assert_eq!(result.status.code(), Some(42));
        assert_eq!(result.stdout, b"42 42\n");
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
    let src = tmp.join("write_failure.c");
    let exe = tmp.join("write_failure.kqcc");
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

    let result = run(Command::new(KQCC).arg(&src).arg("-o").arg(&exe));
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert_eq!(run_program(&exe).status.code(), Some(44));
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
