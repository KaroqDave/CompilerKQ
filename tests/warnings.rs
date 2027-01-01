//! Tests of the warnings: what is reported, for which options, and that
//! cached results repeat it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const KQCC: &str = env!("CARGO_BIN_EXE_kqcc");

fn run(program: &str, dir: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .env("LC_ALL", "C")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn directory(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("warnings-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Compiles `source` with the arguments and returns what was reported.
fn messages(dir: &Path, source: &str, args: &[&str]) -> Vec<String> {
    fs::write(dir.join("input.c"), source).unwrap();
    let output = run(KQCC, dir, &[&["-c", "input.c"], args].concat());
    assert!(output.status.success(), "{}", text(&output));
    found(&text(&output))
}

/// The line and message of each warning, without the source excerpts.
fn found(output: &str) -> Vec<String> {
    let mut found: Vec<_> = output
        .lines()
        .filter_map(|line| {
            let (place, message) = line.split_once(": warning: ")?;
            let line = place.split(':').nth(1)?;
            Some(format!("{line}: {message}"))
        })
        .collect();
    found.sort();
    found
}

// What gcc also reports with -Wall and -Wextra, but kqcc never does.
const ONLY_GCC: [&str; 7] = [
    "-Wno-sign-compare",
    "-Wno-format-overflow",
    "-Wno-misleading-indentation",
    "-Wno-maybe-uninitialized",
    "-Wno-int-to-pointer-cast",
    "-Wno-clobbered",
    "-Wno-bool-operation",
];

fn compare_with_gcc(name: &str, source: &str, expected: &[String]) {
    let dir = directory(name);
    assert_eq!(messages(&dir, source, &["-Wall", "-Wextra"]), expected);
    let gcc = run(
        "gcc",
        &dir,
        &[
            &["-std=gnu11", "-Wall", "-Wextra", "-c", "input.c"][..],
            &ONLY_GCC,
        ]
        .concat(),
    );
    assert!(gcc.status.success(), "{}", text(&gcc));
    assert_eq!(found(&text(&gcc)), expected, "{}", text(&gcc));
    assert!(messages(&dir, source, &[]).is_empty());
    assert!(messages(&dir, source, &["-Wall", "-Wextra", "-w"]).is_empty());
}

#[test]
fn suspect_code_is_reported_as_by_gcc() {
    let source = include_str!("warnings/suspect.c");
    let mut expected = Vec::new();
    for (i, line) in source.lines().enumerate() {
        for message in line.split(" // ").skip(1) {
            expected.push(format!("{}: {message}", i + 1));
        }
    }
    expected.sort();
    compare_with_gcc("suspect", source, &expected);
}

#[test]
fn pointers_may_differ_in_signedness() {
    let dir = directory("signedness");
    // gcc says for each kind of conversion where it happens.
    let source = "void take(unsigned *, signed char *, const unsigned long *);
unsigned *back(int *p) {
    return p;
}
void all(int *i, char *c, long *l, unsigned char *u) {
    take(i, 0, 0);
    take(0, c, 0);
    take(0, 0, l);
    unsigned *first = i;
    first = i;
    c = u;
    struct { char *text; } s = {u};
    take((unsigned *)i, (void *)c, 0);
    (void)first; (void)s;
}
";
    let places = |found: Vec<String>| -> Vec<String> {
        let place = |m: &String| {
            let (line, _) = m.split_once(": ").unwrap();
            format!("{line} {}", m.rsplit(' ').next().unwrap())
        };
        found.iter().map(place).collect()
    };
    let ours = messages(&dir, source, &["-Wall"]);
    assert!(ours.contains(
        &"3: pointer targets in conversion from 'int *' to 'unsigned int *' differ in signedness [-Wpointer-sign]".to_owned()
    ));
    let gcc = run("gcc", &dir, &["-std=gnu11", "-Wall", "-c", "input.c"]);
    let ours = places(ours);
    assert_eq!(ours, places(found(&text(&gcc))));
    assert_eq!(ours.len(), 8);
    for quiet in [&[][..], &["-Wall", "-Wno-pointer-sign"]] {
        assert!(messages(&dir, source, quiet).is_empty());
    }
    for wrong in [
        "int **from; unsigned **to;",
        "int *from; unsigned long *to;",
        "long *from; unsigned long long *to;",
        "int (*from)[2]; unsigned (*to)[2];",
        "float *from; int *to;",
    ] {
        let source = format!("void f(void) {{ {wrong} to = from; }}");
        fs::write(dir.join("input.c"), source).unwrap();
        let output = run(KQCC, &dir, &["-c", "input.c"]);
        assert_eq!(output.status.code(), Some(1), "{wrong}");
    }
}

#[test]
fn valid_code_is_silent() {
    compare_with_gcc("valid", include_str!("warnings/valid.c"), &[]);
}

#[test]
fn warnings_do_not_change_the_object() {
    let dir = directory("object");
    for source in [
        include_str!("warnings/suspect.c"),
        include_str!("warnings/valid.c"),
    ] {
        messages(&dir, source, &[]);
        let plain = fs::read(dir.join("input.o")).unwrap();
        messages(&dir, source, &["-Wall", "-Wextra"]);
        assert_eq!(fs::read(dir.join("input.o")).unwrap(), plain);
    }
}

// Attributes in macro arguments are remembered only for warnings.
#[test]
fn warnings_do_not_change_strings() {
    let dir = directory("strings");
    let source = r#"#define UNUSED __attribute__((unused))
#define NOT_UNUSED
#define QUOTE(...) #__VA_ARGS__
#define TEXT(...) QUOTE(__VA_ARGS__)
#define ID(x) x
#define PAREN(x) (x)
#define TAIL(x) [x x ]
const char *text[] = {
    TEXT(PAREN(int a UNUSED)), TEXT(PAREN(UNUSED int a)), TEXT(PAREN( NOT_UNUSED UNUSED b)),
    TEXT(PAREN(ID UNUSED (e))), TEXT(QUOTE UNUSED (f) UNUSED g), TEXT(ID UNUSED h),
    TEXT(ID(a UNUSED )ID(b)), TEXT(ID(UNUSED) c), TEXT(TAIL(NOT_UNUSED)), TEXT(TAIL(d UNUSED)),
};
"#;
    fs::write(dir.join("input.c"), source).unwrap();
    let plain = run(KQCC, &dir, &["-E", "input.c"]);
    let warned = run(KQCC, &dir, &["-E", "-Wall", "-Wextra", "input.c"]);
    assert!(plain.status.success(), "{}", text(&plain));
    assert_eq!(
        String::from_utf8_lossy(&plain.stdout),
        String::from_utf8_lossy(&warned.stdout)
    );
}

#[test]
fn options_choose_what_is_reported() {
    let dir = directory("options");
    let source = "static int unused(int n) { int x; }\n#warning note\n";
    let names = |args: &[&str]| {
        let messages = messages(&dir, source, args);
        let names = messages.iter().filter_map(|m| m.split_once("[-W"));
        let mut names: Vec<_> = names.map(|(_, n)| n.trim_end_matches(']')).collect();
        names.sort_unstable();
        names.join(" ")
    };
    assert_eq!(names(&["-Wno-cpp"]), "");
    let all = "return-type unused-function unused-variable";
    assert_eq!(names(&["-Wno-cpp", "-Wall"]), all);
    assert_eq!(
        names(&["-Wno-cpp", "-Wall", "-Wextra"]),
        "return-type unused-function unused-parameter unused-variable"
    );
    assert_eq!(names(&["-Wno-cpp", "-Wall", "-Wno-unused"]), "return-type");
    assert_eq!(
        names(&[
            "-Wno-cpp",
            "-Wno-return-type",
            "-Wall",
            "-Wno-unused-variable"
        ]),
        "unused-function"
    );
    assert_eq!(names(&["-Wno-cpp", "-Wreturn-type"]), "return-type");
    for (flag, status) in [
        ("-Wno-such-warning", 0),
        ("-Wsuch-warning", 2),
        ("-Wshadow", 0),
    ] {
        let output = run(KQCC, &dir, &["-c", "input.c", flag]);
        assert_eq!(output.status.code(), Some(status), "{flag}");
    }
}

#[test]
fn errors_stop_the_build_after_all_warnings() {
    let dir = directory("errors");
    fs::write(dir.join("input.c"), "int f(int n) { int x, y; }\n").unwrap();
    for (args, errors, warnings) in [
        (&["-Wall", "-Werror"][..], 3, 0),
        (&["-Wall", "-Werror=return-type"], 1, 2),
        (&["-Werror=return-type"], 1, 0),
        (&["-Wall", "-Werror", "-Wno-error=return-type"], 2, 1),
        (&["-Wall", "-Werror", "-Wno-error"], 0, 3),
        (&["-Wall", "-Werror", "-w"], 0, 0),
        (&["-Werror"], 0, 0),
    ] {
        let _ = fs::remove_file(dir.join("input.o"));
        // A failed build must not leave anything behind that hides it later.
        for cached in [
            &[][..],
            &["--incremental", "cache"],
            &["--incremental", "cache"],
        ] {
            let output = run(KQCC, &dir, &[&["-c", "input.c"], args, cached].concat());
            let text = text(&output);
            let failed = errors > 0;
            assert_eq!(output.status.code(), Some(i32::from(failed)), "{text}");
            assert_eq!(dir.join("input.o").exists(), !failed, "{args:?}");
            assert_eq!(
                text.matches(" error: ").count(),
                errors + usize::from(failed)
            );
            assert_eq!(text.matches(" [-Werror=").count(), errors, "{text}");
            assert_eq!(text.matches(" warning: ").count(), warnings, "{text}");
        }
    }
}

#[test]
fn system_macros_are_silent() {
    let dir = directory("system");
    fs::write(
        dir.join("own.h"),
        "typedef char *text; static const text title = 0; static const int size = 1; \
         static int in_own(int n) { if (n) return 1; }\n\
         #define DECLARE int from_own\n#define EXITED(x) (((x) & 0x7f) == 0)\n",
    )
    .unwrap();
    let source = "#include <sys/wait.h>\n#include \"own.h\"\n\
         void f(int n) {\nWIFEXITED(n);\nEXITED(n);\nDECLARE;\nn == 2;\n}\n";
    assert_eq!(
        messages(&dir, source, &["-Wall"]),
        [
            "1: 'in_own' defined but not used [-Wunused-function]",
            "1: control reaches end of non-void function [-Wreturn-type]",
            "5: statement with no effect [-Wunused-value]",
            "6: unused variable 'from_own' [-Wunused-variable]",
            "7: statement with no effect [-Wunused-value]",
        ]
    );
}

#[test]
fn macro_definitions_are_looked_up_in_every_file_read() {
    let dir = directory("definitions");
    fs::write(dir.join("again.h"), "#undef LATE\n#define LATE a == 2\n").unwrap();
    let source = "#define LATE a == 1\n#define ONCE a == 3\n\
                  void f(int a) { LATE; LATE; ONCE; }\n#include \"again.h\"\n\
                  void g(int a) { LATE; ONCE; } // no newline at the end";
    fs::write(dir.join("input.c"), source).unwrap();
    let text = text(&run(KQCC, &dir, &["-c", "input.c", "-Wall"]));
    let notes = |name: &str| {
        let note = format!("note: this is the definition of macro '{name}'");
        text.matches(&note).count()
    };
    // Once there are two definitions, neither is shown.
    assert_eq!((notes("LATE"), notes("ONCE")), (2, 2), "{text}");
    assert!(
        text.ends_with("2 | #define ONCE a == 3\n      |         ^~~~\n"),
        "{text}"
    );
    assert!(text.contains("    5 | void g(int a) { LATE; ONCE; } // no newline at the end\n"));
}

#[test]
fn many_warnings_take_linear_time() {
    let dir = directory("many");
    let time = |count: usize| {
        let line = |i| format!("static void f{i}(int unused) {{ }}\n");
        let source: String = (0..count).map(line).collect();
        let fastest = (0..3).map(|_| {
            let start = std::time::Instant::now();
            let found = messages(&dir, &source, &["-Wall", "-Wextra"]);
            assert_eq!(found.len(), 2 * count);
            start.elapsed()
        });
        fastest.min().unwrap()
    };
    // Reading the file again for each warning would take 64 times as long.
    let (few, many) = (time(2500), time(20000));
    assert!(many < few * 30, "{few:?} {many:?}");
}

/// Rebuilds with a cache that holds the previous version, and compares the
/// result with a build from scratch.
fn rebuild(dir: &Path, args: &[&str], restored: bool) -> String {
    let clean = run(
        KQCC,
        dir,
        &[&["-c", "input.c", "-o", "clean.o"], args].concat(),
    );
    assert!(clean.status.success(), "{}", text(&clean));
    let base = ["--incremental", "cache", "--stats", "-c", "input.c"];
    let cached = run(KQCC, dir, &[&base, args].concat());
    let report = text(&cached);
    assert!(cached.status.success(), "{report}");
    let (warnings, stats) = report.split_at(report.find("kqcc: stats (").unwrap());
    assert_eq!(warnings, text(&clean), "{args:?}");
    let hits = format!("objects restored: {}\n", usize::from(restored));
    assert!(stats.contains(&hits), "{args:?}\n{stats}");
    let read = |name| fs::read(dir.join(name)).unwrap();
    assert_eq!(read("input.o"), read("clean.o"));
    stats.to_owned()
}

#[test]
fn cached_results_repeat_their_warnings() {
    let dir = directory("cache");
    let header = "#define VALUE 1\nstatic int shared(int n) { int unused; return n + VALUE; }\n";
    let source = |before: &str, first: &str, last: &str| {
        format!(
            "#include \"shared.h\"\n{before}\
             int first(int n) {{\n    int a = 1;\n    if (n {first} 2) return 1;\n}}\n\
             static int second(int n) {{\n    if (n = 3) return shared(n);\n    return n;\n}}\n\
             int third(int n) {{ n == 1; return {last}; }}\n"
        )
    };
    fs::write(dir.join("shared.h"), header).unwrap();
    let all = ["-Wall", "-Wextra"];
    let versions = [
        source("", "==", "second(n)"),
        source("\n\n", "==", "second(n)"),
        source("int added;\n", "==", "second(n)"),
        source("int added(int);\n", "!=", "second(n)"),
        // Nothing but the use in the last function goes away.
        source("int added(int);\n", "!=", "n"),
        source("", "==", "second(n)"),
    ];
    for (i, version) in versions.iter().enumerate() {
        fs::write(dir.join("input.c"), version).unwrap();
        let stats = rebuild(&dir, &all, false);
        // Code is still taken from the cache when only lines move.
        if i == 1 {
            assert!(stats.contains("functions reused: 4\n"), "{stats}");
        }
        rebuild(&dir, &all, true);
        // This compiles again, with the function cache.
        let stats = rebuild(&dir, &[&all[..], &["--verify-objects"]].concat(), false);
        assert!(stats.contains("functions reused: 4\n"), "{stats}");
        assert!(stats.contains("whole-object mismatches: 0\n"), "{stats}");
    }
    // An edited header moves the warnings in it and changes the code.
    fs::write(dir.join("shared.h"), format!("\n\n{header}")).unwrap();
    rebuild(&dir, &all, false);
    rebuild(&dir, &all, true);
    fs::write(dir.join("shared.h"), header.replace("VALUE 1", "VALUE 2")).unwrap();
    rebuild(&dir, &all, false);
    rebuild(&dir, &all, true);
    // Other options never see the warnings of these entries.
    for args in [
        &[][..],
        &["-Wall"],
        &["-Wno-unused", "-Wall"],
        &["-w"],
        &["-Wreturn-type"],
    ] {
        rebuild(&dir, args, false);
        rebuild(&dir, args, true);
    }
    assert!(
        !run(KQCC, &dir, &[&["-c", "input.c"], &all[..]].concat())
            .stderr
            .is_empty()
    );
}

#[test]
fn silent_entries_do_not_hide_warnings() {
    let dir = directory("warm");
    fs::write(
        dir.join("input.c"),
        "int first(int n) { int a; return n; }\nint second(int n) { n == 1; return n; }\n",
    )
    .unwrap();
    rebuild(&dir, &[], false);
    rebuild(&dir, &["-Wall"], false);
    rebuild(&dir, &["-Wall"], true);
    fs::write(
        dir.join("input.c"),
        "int first(int n) { int a; return n; }\nint second(int n) { n == 1; return 2; }\n",
    )
    .unwrap();
    rebuild(&dir, &[], false);
    rebuild(&dir, &["-Wall"], false);
}
