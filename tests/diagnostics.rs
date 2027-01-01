//! Tests of how errors are shown: the marked source, notes and colours.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn directory(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("diagnostics-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn kqcc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kqcc"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// Checks the complete output, read from the source as well as through the
/// preprocessor, which a definition makes necessary.
fn check(name: &str, source: &str, expected: &str) {
    let dir = directory(name);
    fs::write(dir.join("a.c"), source).unwrap();
    for flags in [&[][..], &["-DUNRELATED"], &["-Wall"]] {
        let output = kqcc(&dir, &[&["-c", "a.c"], flags].concat());
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stderr(&output), expected, "{flags:?}");
    }
}

#[test]
fn ranges_cover_the_expression() {
    check(
        "range",
        "int g(char *s, int n);\nint f(char *s) {\n\treturn g(s, s + 1 /* one */);\n}\n",
        "a.c:3:14: error: incompatible types in conversion from 'char *' to 'int'\n\
         \x20   3 | \treturn g(s, s + 1 /* one */);\n\
         \x20     | \t            ^~~~~\n",
    );
    check(
        "range-lines",
        "int f(void) {\n    return \"λ\"\n        \"b\";\n}\n",
        "a.c:2:12: error: incompatible types in conversion from 'char [4]' to 'int'\n\
         \x20   2 |     return \"λ\"\n\
         \x20     |            ^~~\n",
    );
}

#[test]
fn tokens_after_a_macro_keep_their_column() {
    check(
        "after-macro",
        "#define M 1\nint f(int *y) { return M*y; }\n",
        "a.c:2:25: error: invalid operands for binary operator\n\
         \x20   2 | int f(int *y) { return M*y; }\n\
         \x20     |                         ^\n",
    );
}

#[test]
fn macros_after_a_token_keep_their_column() {
    check(
        "macro-after",
        "#define number unknown\nint f(number a);\n",
        "a.c:2:7: error: expected a parameter type, found 'unknown'\n\
         \x20   2 | int f(number a);\n\
         \x20     |       ^~~~~~\n\
         a.c:1:9: note: this is the definition of macro 'number'\n\
         \x20   1 | #define number unknown\n\
         \x20     |         ^~~~~~\n",
    );
}

#[test]
fn words_in_a_row_keep_their_column() {
    check(
        "words",
        "int f(int a, extern int n);\n",
        "a.c:1:14: error: expected a type, found 'extern'\n\
         \x20   1 | int f(int a, extern int n);\n\
         \x20     |              ^~~~~~\n",
    );
}

#[test]
fn nested_function_types_stay_short() {
    // Written out, each typedef would double the length.
    let mut source = String::from("typedef void f0(int);\n");
    for i in 1..60 {
        source += &format!("typedef void f{i}(f{0}, f{0});\n", i - 1);
    }
    source += "int f(f59 *p) { return p; }\n";
    check(
        "nested-types",
        &source,
        "a.c:61:24: error: incompatible types in conversion from \
         'void (*)(void (*)(...), void (*)(...))' to 'int'\n\
         \x20  61 | int f(f59 *p) { return p; }\n\
         \x20     |                        ^\n",
    );
}

#[test]
fn misspelt_names_get_a_suggestion() {
    check(
        "variable",
        "int f(int count) {\n    return cuont;\n}\n",
        "a.c:2:12: error: use of undeclared variable 'cuont'; did you mean 'count'?\n\
         \x20   2 |     return cuont;\n\
         \x20     |            ^~~~~\n",
    );
    for (name, source, expected) in [
        (
            "function",
            "int second(int);\nint f(int n) { return secnod(n); }",
            "2:23: error: call to undeclared function 'secnod'; did you mean 'second'?",
        ),
        (
            "keyword",
            "int f(int n) { retrun n; }",
            "1:16: error: unknown type name 'retrun'; did you mean 'return'?",
        ),
        (
            "type",
            "typedef int number;\nint f(int n) { nubmer m; }",
            "2:16: error: unknown type name 'nubmer'; did you mean 'number'?",
        ),
        (
            "member",
            "struct s { int width; };\nint f(struct s *s) { return s->widht; }",
            "2:32: error: no member named 'widht'; did you mean 'width'?",
        ),
        (
            "designator",
            "struct s { struct { int width; }; };\nstruct s v = { .wdth = 1 };",
            "2:17: error: no member named 'wdth'; did you mean 'width'?",
        ),
        (
            "file-scope",
            "itn f(void) { return 0; }",
            "1:1: error: expected a function, found 'itn'; did you mean 'int'?",
        ),
        (
            "header",
            "int f(void) { return strlen(\"a\"); }",
            "1:22: error: call to undeclared function 'strlen'. Include <string.h> to declare it",
        ),
        // Nothing is close enough.
        (
            "none",
            "int f(int total) { return x; }",
            "1:27: error: use of undeclared variable 'x'",
        ),
    ] {
        let dir = directory(name);
        fs::write(dir.join("a.c"), source).unwrap();
        for flags in [&[][..], &["-DUNRELATED"]] {
            let text = stderr(&kqcc(&dir, &[&["-c", "a.c"], flags].concat()));
            let line = text.lines().next().unwrap();
            assert_eq!(line, format!("a.c:{expected}"), "{flags:?}");
        }
    }
}

#[test]
fn notes_show_the_other_place() {
    check(
        "previous",
        "int f(int n);\n\nint f(char *n);\n",
        "a.c:3:5: error: conflicting types for 'f'\n\
         \x20   3 | int f(char *n);\n\
         \x20     |     ^\n\
         a.c:1:5: note: 'f' was declared here\n\
         \x20   1 | int f(int n);\n\
         \x20     |     ^\n",
    );
    check(
        "local",
        "int f(int n) {\n    int value = n;\n    int value = 2;\n}\n",
        "a.c:3:9: error: redefinition of 'value'\n\
         \x20   3 |     int value = 2;\n\
         \x20     |         ^~~~~\n\
         a.c:2:9: note: 'value' was declared here\n\
         \x20   2 |     int value = n;\n\
         \x20     |         ^~~~~\n",
    );
    check(
        "brace",
        "int f(int n) {\n    while (n) { n--; // {\n    return '{';\n}\n",
        "a.c:5:1: error: expected '}', found end of file\n\
         \x20   5 | \n\
         \x20     | ^\n\
         a.c:1:14: note: this '{' is still open\n\
         \x20   1 | int f(int n) {\n\
         \x20     |              ^\n",
    );
    check(
        "semicolon",
        "int f(int n) {\n    int x = n // one\n\n    return x / *&n;\n}\n",
        "a.c:4:5: error: expected ';', found 'return'\n\
         \x20   4 |     return x / *&n;\n\
         \x20     |     ^~~~~~\n\
         a.c:2:13: note: the ';' is missing after this\n\
         \x20   2 |     int x = n // one\n\
         \x20     |             ^\n",
    );
    check(
        "macro",
        "#define ADD(x) ((x) + other)\nint f(int n) {\n    return 1 + ADD(n);\n}\n",
        "a.c:3:16: error: use of undeclared variable 'other'\n\
         \x20   3 |     return 1 + ADD(n);\n\
         \x20     |                ^~~\n\
         a.c:1:9: note: this is the definition of macro 'ADD'\n\
         \x20   1 | #define ADD(x) ((x) + other)\n\
         \x20     |         ^~~\n",
    );
    check(
        "macro-argument",
        "#define ADD(x) ((x) + 1)\nint f(int n) {\n    return 1 + ADD(other);\n}\n",
        "a.c:3:20: error: use of undeclared variable 'other'\n\
         \x20   3 |     return 1 + ADD(other);\n\
         \x20     |                    ^~~~~\n",
    );
    check(
        "redefined-macro",
        "#define SIZE 1\n#define SIZE 2\n",
        "a.c:2:9: error: redefinition of macro 'SIZE'\n\
         \x20   2 | #define SIZE 2\n\
         \x20     |         ^~~~\n\
         a.c:1:9: note: the first definition is here\n\
         \x20   1 | #define SIZE 1\n\
         \x20     |         ^~~~\n",
    );
}

#[test]
fn notes_can_point_into_headers() {
    let dir = directory("headers");
    fs::write(dir.join("a.h"), "\nint shared(void);\n").unwrap();
    fs::write(
        dir.join("a.c"),
        "#include \"a.h\"\n#include <stdio.h>\nlong shared(void);\n",
    )
    .unwrap();
    let text = stderr(&kqcc(&dir, &["-c", "a.c"]));
    assert!(
        text.contains("\na.h:2:5: note: 'shared' was declared here\n"),
        "{text}"
    );
    fs::write(
        dir.join("b.c"),
        "#include <stdio.h>\nlong puts(const char *s);\n",
    )
    .unwrap();
    let text = stderr(&kqcc(&dir, &["-c", "b.c"]));
    assert!(text.contains("/stdio.h:"), "{text}");
    assert!(
        text.contains(": note: 'puts' was declared here\n"),
        "{text}"
    );
}

#[test]
fn colors_are_optional_and_never_cached() {
    let dir = directory("colors");
    fs::write(
        dir.join("good.c"),
        "int f(void) { int unused; return 1; }\n",
    )
    .unwrap();
    fs::write(dir.join("bad.c"), "int f(void) { return x; }\n").unwrap();
    let plain = |text: &str| {
        let mut text = text.to_owned();
        for code in [
            "\x1b[1m",
            "\x1b[m",
            "\x1b[1;31m",
            "\x1b[1;35m",
            "\x1b[1;36m",
        ] {
            text = text.replace(code, "");
        }
        text
    };
    for file in ["good.c", "bad.c"] {
        let base = ["--incremental", "cache", "-Wall", "-c", file];
        let run = |flag: &[&str]| stderr(&kqcc(&dir, &[&base, flag].concat()));
        // The output goes to a pipe, not to a terminal.
        let expected = run(&[]);
        assert!(!expected.is_empty() && !expected.contains('\x1b'));
        for flag in ["-fdiagnostics-color", "-fdiagnostics-color=always"] {
            let text = run(&[flag]);
            assert!(text.contains("\x1b[1m"), "{text}");
            assert_eq!(plain(&text), expected);
        }
        for flag in [
            "-fdiagnostics-color=auto",
            "-fdiagnostics-color=never",
            "-fno-diagnostics-color",
        ] {
            assert_eq!(run(&["-fdiagnostics-color", flag]), expected, "{flag}");
        }
    }
    let output = kqcc(&dir, &["-c", "good.c", "-fdiagnostics-color=maybe"]);
    assert_eq!(output.status.code(), Some(2));
}
