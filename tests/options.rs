//! Command lines written for gcc: what each option does, which ones have no
//! effect and which ones must be refused.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const KQCC: &str = env!("CARGO_BIN_EXE_kqcc");

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("options")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn run(program: &str, dir: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[track_caller]
fn succeed(program: &str, dir: &Path, args: &[&str]) -> Output {
    let out = run(program, dir, args);
    assert!(out.status.success(), "{args:?}\n{}", text(&out.stderr));
    out
}

#[track_caller]
fn kqcc(dir: &Path, args: &[&str]) -> Output {
    succeed(KQCC, dir, args)
}

#[track_caller]
fn refuse(dir: &Path, args: &[&str], code: i32, message: &str) {
    let out = run(KQCC, dir, args);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(code), "{args:?}\n{stderr}");
    assert!(stderr.contains(message), "{args:?}\n{stderr}");
}

// The expanded text without layout, which differs between the compilers.
#[track_caller]
fn expand(program: &str, dir: &Path, args: &[&str]) -> String {
    let out = succeed(program, dir, &[&["-E", "-P"], args].concat());
    text(&out.stdout).split_whitespace().collect()
}

#[track_caller]
fn program(dir: &Path, name: &str) -> String {
    let out = Command::new(dir.join(name))
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?} {}", out, text(&out.stderr));
    text(&out.stdout)
}

const MODES: &str = r#"
#ifdef __STRICT_ANSI__
strict
#endif
__STDC_VERSION__ linux unix "a??!b" __STDC_HOSTED__ __??/
LINE__ ??=
"#;

#[test]
fn language_modes_define_what_gcc_defines() {
    let dir = folder("modes");
    write(&dir, "modes.c", MODES);
    // A shared header is scanned once for both sources.
    write(&dir, "two.c", "#include \"modes.c\"\n");
    write(&dir, "one.c", "#include \"modes.c\"\n");
    for std in [
        "-std=c99",
        "-std=gnu99",
        "-std=c11",
        "-std=iso9899:2011",
        "-std=gnu11",
        "-std=c17",
        "-std=c18",
        "-std=gnu17",
    ] {
        let expected = expand("gcc", &dir, &["-w", std, "modes.c"]);
        assert_eq!(expand(KQCC, &dir, &[std, "modes.c"]), expected, "{std}");
        let both = expand(KQCC, &dir, &[std, "one.c", "two.c"]);
        assert_eq!(both, expected.repeat(2), "{std}");
    }
    let default = expand(KQCC, &dir, &["modes.c"]);
    assert_eq!(default, expand(KQCC, &dir, &["-std=c11", "modes.c"]));
    // The last mode counts, and -U still applies after it.
    let args = ["-std=gnu99", "-std=c11", "modes.c"];
    assert_eq!(expand(KQCC, &dir, &args), default);
    let args = ["-U__STRICT_ANSI__", "-std=c11", "modes.c"];
    assert!(!expand(KQCC, &dir, &args).contains("strict"));
    for std in ["-std=c89", "-std=gnu90", "-std=c23", "-std=gnu2x", "-ansi"] {
        refuse(&dir, &["-E", std, "modes.c"], 2, "unsupported");
    }
}

#[test]
fn options_without_effect_keep_the_object() {
    let dir = folder("ignored");
    write(
        &dir,
        "input.c",
        "#include <string.h>\nint f(const char *s) { return s ? (int)strlen(s) + 1 : 0; }
         #ifdef __OPTIMIZE__\n#error kqcc does not optimise\n#endif\n",
    );
    kqcc(&dir, &["-c", "input.c", "-o", "plain.o"]);
    let plain = fs::read(dir.join("plain.o")).unwrap();
    for args in [
        &["-O"][..],
        &["-O1", "-O2", "-O3", "-Os", "-Og", "-Oz", "-pipe"],
        &["-fno-strict-aliasing", "-fno-strict-overflow", "-fwrapv"],
        &["-fno-common", "-fsigned-char", "-fno-builtin-strlen"],
        &["-fomit-frame-pointer", "-funroll-loops", "-flto=auto"],
        &["-ffunction-sections", "-fdata-sections", "-fno-pic"],
        &["-fno-stack-protector", "-fno-asynchronous-unwind-tables"],
        &[
            "-march=native",
            "-mtune=generic",
            "-m64",
            "-malign-data=abi",
        ],
        &[
            "-Wall",
            "-Wextra",
            "-W",
            "-Wno-unused-parameter",
            "-pedantic",
        ],
        &["-Wformat=2", "-Werror=vla", "-Wno-not-a-warning", "-w"],
        &[
            "--param",
            "inline-unit-growth=1",
            "--param=max-inline-insns-auto=1",
        ],
        &[
            "-L/nowhere",
            "-lnothing",
            "-Wl,-rpath,/nowhere",
            "-rdynamic",
            "-s",
        ],
        &["-fPIC", "-fno-PIC", "-funsigned-char", "-fsigned-char"],
    ] {
        kqcc(&dir, &[&["-c", "input.c", "-o", "other.o"], args].concat());
        let other = fs::read(dir.join("other.o")).unwrap();
        assert!(plain == other, "{args:?}");
    }
}

#[test]
fn options_that_need_other_code_are_errors() {
    let dir = folder("refused");
    write(&dir, "input.c", "int main(void) { return 0; }");
    write(&dir, "input.s", "");
    write(&dir, "input.cpp", "");
    for (args, message) in [
        (&["-fPIC"][..], "fixed address"),
        (&["-fno-pie", "-fpie"], "fixed address"),
        (&["-pie"], "fixed address"),
        (&["-shared"], "shared libraries"),
        (&["-static"], "shared C library"),
        (&["-S"], "no assembly"),
        (&["-funsigned-char"], "plain char is signed"),
        (&["-m32"], "x86-64"),
        (&["-fvisibility=hidden"], "unknown option"),
        (&["-fstack-protector-strong"], "unknown option"),
        (&["-fsanitize=address"], "unknown option"),
        (&["-fopenmp"], "unknown option"),
        (&["-ffreestanding"], "unknown option"),
        (&["-mavx2"], "unknown option"),
        (&["-mno-red-zone"], "unknown option"),
        (&["-Wunheard-of"], "unknown warning option"),
        (&["-Wa,-adhln"], "unknown option"),
        (&["-Wp,-C"], "unknown option"),
        (&["-Wl,--wrap=malloc"], "unknown linker option"),
        (&["-Wl,-z,relro"], "unknown linker option"),
        (&["-Wl,-rpath"], "missing value"),
        (&["-Wl,--end-group"], "unmatched"),
        (&["-T", "script"], "linker scripts"),
        (&["-nostdlib"], "only supported with '-r'"),
        (&["-x", "c++"], "language 'c++'"),
        (&["-"], "requires '-E' or '-x c'"),
        (&["input.s"], "assembly"),
        (&["input.cpp"], "C++"),
        (&["@missing"], "response file"),
        (&["-include"], "missing argument"),
        (&["-MD"], "require '-c'"),
        (&["-lunheard-of"], "cannot find library"),
    ] {
        refuse(
            &dir,
            &[&["input.c", "-o", "out"], args].concat(),
            2,
            message,
        );
        assert!(!dir.join("out").exists());
    }
    refuse(&dir, &["-lm"], 2, "no input file");
    refuse(&dir, &["-xc", "input.o"], 2, "after '-x c'");
    refuse(&dir, &["-c", "-r", "input.c"], 2, "require linking");
}

#[test]
fn include_directories_follow_the_order_of_gcc() {
    let dir = folder("search");
    for (path, mark) in [
        ("src/a.h", "own"),
        ("quote/a.h", "quote"),
        ("quote/b.h", "quote"),
        ("user/a.h", "user"),
        ("user/b.h", "user"),
        ("user/c.h", "user"),
        ("sys/c.h", "sys"),
        ("sys/d.h", "sys"),
        ("after/d.h", "after"),
        ("after/e.h", "after"),
        ("after/stddef.h", "wrong"),
    ] {
        write(&dir, path, &format!("{mark}\n"));
    }
    write(&dir, "quote/chain.h", "q\n#include_next <chain.h>\n");
    write(&dir, "user/chain.h", "u\n#include_next <chain.h>\n");
    write(&dir, "sys/chain.h", "s\n#include_next <chain.h>\n");
    write(&dir, "after/chain.h", "a\n");
    write(&dir, "first.h", "#define FIRST one\n");
    write(&dir, "second.h", "#pragma once\nFIRST two\n");
    write(
        &dir,
        "src/input.c",
        "#include \"a.h\"\n#include <a.h>\n#include \"b.h\"\n#include <b.h>
#include <c.h>\n#include <d.h>\n#include <e.h>\n#include \"chain.h\"\n#include <stddef.h>
#if __has_include(\"b.h\") && !__has_include(<first.h>)\nfound\n#endif\nsizeof(size_t)\n",
    );
    for args in [
        &[
            "-iquote",
            "quote",
            "-Iuser",
            "-isystem",
            "sys",
            "-idirafter",
            "after",
        ][..],
        &[
            "-isystemsys",
            "-iquotequote",
            "-idirafterafter",
            "-I",
            "user",
        ],
        // A directory named by both options stays a system directory.
        &["-Isys", "-Iuser", "-isystem", "sys", "-idirafter", "after"],
        &[
            "-I./sys",
            "-Iuser",
            "-isystem",
            "sys",
            "-idirafter",
            "after",
        ],
        &[
            "-Iafter",
            "-Iuser",
            "-isystem",
            "sys",
            "-idirafter",
            "after/",
        ],
        &[
            "-I/usr/include",
            "-Iuser",
            "-isystem",
            "sys",
            "-idirafter",
            "after",
        ],
        &[
            "-include", "first.h", "-include", "second.h", "-include", "second.h", "-Iuser",
            "-Isys", "-Iafter",
        ],
    ] {
        let args = [args, &["src/input.c"]].concat();
        let mut expected = expand("gcc", &dir, &args);
        let found = expand(KQCC, &dir, &args);
        // Installed compiler headers hold more than kqcc's view of them.
        if !args.contains(&"-Iafter") {
            expected = expected.split("typedef").next().unwrap().to_owned();
            assert!(
                found.starts_with(&expected),
                "{args:?}\n{expected}\n{found}"
            );
        } else {
            assert_eq!(found, expected, "{args:?}");
        }
    }
    let args = [
        "-nostdinc",
        "-E",
        "src/input.c",
        "-Iuser",
        "-Isys",
        "-idirafter",
        "after",
    ];
    assert!(text(&kqcc(&dir, &args).stdout).contains("wrong"));
    refuse(
        &dir,
        &["-nostdinc", "-E", "src/input.c", "-Iuser"],
        1,
        "'d.h' not found",
    );
    write(&dir, "empty.c", "int x;\n");
    refuse(
        &dir,
        &["-c", "-include", "none.h", "empty.c"],
        1,
        "<command-line>:1:1: error: header",
    );
}

/// `#include_next` continues after the directory that led to the header, and
/// not after the one with the file.
#[test]
fn include_next_continues_after_the_search_directory() {
    let dir = folder("next");
    for name in ["a", "b", "c"] {
        write(
            &dir,
            &format!("{name}/sys/h.h"),
            &format!("{name}\n#include_next <sys/h.h>\n"),
        );
        write(
            &dir,
            &format!("{name}/once.h"),
            &format!("{name}\n#ifndef SEEN\n#define SEEN\n#include_next <once.h>\n#endif\n"),
        );
    }
    write(&dir, "end/sys/h.h", "end\n");
    write(&dir, "a/near.h", "#include \"once.h\"\n");
    write(&dir, "folder.c", "#include <sys/h.h>\n");
    write(&dir, "quoted.c", "#include \"sys/h.h\"\n");
    write(&dir, "near.c", "#include <near.h>\n");
    write(&dir, "path.c", "#include \"a/once.h\"\n");
    let absolute = dir.join("a/once.h");
    write(
        &dir,
        "absolute.c",
        &format!("#include \"{}\"\n", absolute.display()),
    );
    write(&dir, "main.c", "#include_next \"once.h\"\n");
    for source in [
        "folder.c",
        "quoted.c",
        "near.c",
        "path.c",
        "absolute.c",
        "main.c",
    ] {
        for dirs in [
            &["-Ia", "-Ib", "-Ic", "-Iend"][..],
            &["-Ib", "-Ia", "-Ib", "-Ia", "-Iend"],
            &[
                "-Ia",
                "-I./a",
                "-Ib",
                "-I",
                absolute.parent().unwrap().to_str().unwrap(),
                "-Iend",
            ],
            &["-iquote", "b", "-Ia", "-isystem", "c", "-idirafter", "end"],
        ] {
            let args = [&["-w"], dirs, &[source]].concat();
            let expected = expand("gcc", &dir, &args);
            assert_eq!(expand(KQCC, &dir, &args), expected, "{args:?}");
        }
    }
    // Wrappers of installed headers, compiled from the cache as well.
    write(&dir, "wrap/sys/types.h", "#include_next <sys/types.h>\n");
    write(
        &dir,
        "types.c",
        "#include <sys/types.h>\nint main(void) { return sizeof(pid_t) != 4; }\n",
    );
    for _ in 0..2 {
        let args = ["-Iwrap", "--incremental", "cache", "types.c", "-o", "types"];
        kqcc(&dir, &args);
        program(&dir, "types");
    }
}

/// Another compiler may read the output of -E.
#[test]
fn preprocessed_text_keeps_pragmas() {
    let dir = folder("pragmas");
    write(
        &dir,
        "input.c",
        r#"#pragma omp parallel for num_threads(N)
#define N 4
#pragma omp parallel for num_threads(N)
#pragma weak f
_Pragma("GCC optimize(\"O0\")") int a; _Pragma("weak g") int b;
#pragma push_macro("N")
#undef N
#define N 5
#pragma pack(push, 2)
#pragma STDC FP_CONTRACT ON
#pragma pop_macro("N")
#define P(x) _Pragma(#x) x
P(message("a \n"))
#pragma ms_struct on
#pragma GCC poison unused_name
#define F(x) x + x
int z = F(N _Pragma("some \\ text") );
#if 0
#pragma skipped
#endif
#pragma GCC visibility push(hidden)
#include "once.h"
#include "once.h"
int f(void);
"#,
    );
    write(&dir, "once.h", "#pragma once\n#pragma GCC visibility pop\n");
    let lines = |program| {
        let out = succeed(program, &dir, &["-E", "-P", "input.c"]);
        let squeeze = |line: &str| line.split_whitespace().collect::<String>();
        let lines = text(&out.stdout).lines().map(squeeze).collect::<Vec<_>>();
        lines
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(KQCC), lines("gcc"));
}

/// The strict modes keep the comma before an empty argument that is the only
/// one of its macro.
#[test]
fn language_modes_decide_about_the_comma_before_missing_arguments() {
    let dir = folder("comma");
    write(
        &dir,
        "calls.c",
        "#define NONE\n#define NAMED(args...) g(7, ##args)\n#define ONLY(...) g(7, ##__VA_ARGS__)
#define MORE(a, ...) g(a, ##__VA_ARGS__)
NAMED(); NAMED( ); NAMED(1); ONLY(); ONLY(1, 2); ONLY(NONE); MORE(1); MORE(1,); MORE(,);\n",
    );
    for std in [
        "-std=c99",
        "-std=gnu99",
        "-std=c11",
        "-std=gnu11",
        "-std=gnu17",
    ] {
        let args = [std, "calls.c"];
        assert_eq!(
            expand(KQCC, &dir, &args),
            expand("gcc", &dir, &args),
            "{std}"
        );
    }
    write(
        &dir,
        "input.c",
        "int g(int n, ...) { return n; }\n#define CALL(args...) g(0, ##args)
int main(void) { return CALL(); }\n",
    );
    for _ in 0..2 {
        let args = ["--incremental", "cache", "-c", "input.c"];
        kqcc(&dir, &[&["-std=gnu11"], &args[..]].concat());
        refuse(&dir, &[&["-std=c11"], &args[..]].concat(), 1, "error:");
    }
}

#[test]
fn installed_headers_are_filtered_and_other_system_headers_are_not() {
    let dir = folder("isystem");
    write(
        &dir,
        "lib/lib.h",
        "#include <stdio.h>\nstatic inline int twice(int x) { return 2 * x; }\n",
    );
    write(
        &dir,
        "input.c",
        "#include <lib.h>\nint main(void) { printf(\"%d\\n\", twice(21)); return 0; }\n",
    );
    for option in ["-isystem", "-idirafter", "-I"] {
        kqcc(&dir, &[option, "lib", "input.c"]);
        assert_eq!(program(&dir, "a.out"), "42\n");
    }
    // The installed headers stay installed headers under these options.
    for option in ["-isystem", "-I"] {
        kqcc(&dir, &[option, "/usr/include", "-Ilib", "input.c"]);
    }
}

// The words of each rule without what only gcc writes: a header of its own,
// and a second mention of a header that -include names as well.
fn rules(output: &str) -> Vec<Vec<String>> {
    let mut rules = Vec::<Vec<String>>::new();
    for line in output.replace("\\\n", " ").lines() {
        let mut words = Vec::new();
        for word in line.split_whitespace() {
            if !word.contains("stdc-predef.h") && !words.iter().any(|w| w == word) {
                words.push(word.to_owned());
            }
        }
        let empty_rules = rules.iter().rev().take_while(|rule| rule.len() == 1);
        if !words.is_empty() && !empty_rules.into_iter().any(|rule| *rule == words) {
            rules.push(words);
        }
    }
    rules
}

#[test]
fn dependency_modes_match_gcc() {
    let dir = folder("rules");
    write(
        &dir,
        "inc/user.h",
        "#include <lib.h>\n#include \"more.h\"\n",
    );
    write(&dir, "inc/more.h", "\n");
    write(&dir, "lib/lib.h", "\n");
    write(
        &dir,
        "one.c",
        "#include \"user.h\"\n#include <lib.h>\nint one;\n",
    );
    write(&dir, "two.c", "#include <lib.h>\nint two;\n");
    let common = ["-Iinc", "-isystem", "lib", "-include", "inc/more.h"];
    for args in [
        &["-MM", "one.c"][..],
        &["-M", "one.c", "two.c"],
        &["-MM", "one.c", "two.c", "-MP"],
        &["-MM", "-c", "one.c", "-MT", "a b", "-MQ", "$x"],
    ] {
        let args = [&common, args].concat();
        let expected = rules(&text(&succeed("gcc", &dir, &args).stdout));
        assert_eq!(
            rules(&text(&kqcc(&dir, &args).stdout)),
            expected,
            "{args:?}"
        );
    }
    kqcc(
        &dir,
        &[&common[..], &["-MM", "one.c", "two.c", "-o", "all.d"]].concat(),
    );
    assert_eq!(
        fs::read_to_string(dir.join("all.d"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert!(!dir.join("one.o").exists());

    for args in [
        &["-MD", "-c", "one.c"][..],
        &["-MMD", "-c", "one.c", "-MF", "one.d"],
        &["-Wp,-MD,one.d", "-c", "one.c"],
        &["-Wp,-MMD,one.d", "-c", "one.c", "-o", "one.o"],
        &["-MMD", "-MP", "-c", "one.c", "two.c"],
    ] {
        let args = [&common, args].concat();
        let read = || {
            let rule = rules(&fs::read_to_string(dir.join("one.d")).unwrap());
            fs::remove_file(dir.join("one.d")).unwrap();
            rule
        };
        succeed("gcc", &dir, &args);
        let expected = read();
        kqcc(&dir, &args);
        assert_eq!(read(), expected, "{args:?}");
        // The record of a build without -MD does not list system headers.
        for first in [&["-c", "one.c"][..], &args[common.len()..]] {
            let build = [&["--incremental", "cache"], &common[..], first].concat();
            kqcc(&dir, &build);
        }
        let _ = fs::remove_file(dir.join("one.d"));
        let out = kqcc(
            &dir,
            &[&["--incremental", "cache", "--stats"], &args[..]].concat(),
        );
        assert!(!text(&out.stderr).contains("objects restored: 0"));
        assert_eq!(read(), expected, "{args:?}");
    }
    refuse(
        &dir,
        &[&common[..], &["-MMD", "-MF", "x.d", "-c", "one.c", "two.c"]].concat(),
        2,
        "one source file",
    );
    // As in Git's check for working dependency options.
    kqcc(
        &dir,
        &[
            "-c",
            "-MF",
            "/dev/null",
            "-MQ",
            "/dev/null",
            "-MMD",
            "-MP",
            "-x",
            "c",
            "/dev/null",
            "-o",
            "/dev/null",
        ],
    );
}

#[test]
fn options_that_change_the_result_are_part_of_the_cache_key() {
    let dir = folder("keys");
    write(
        &dir,
        "input.c",
        "#include <value.h>\n#ifndef EXTRA\n#define EXTRA 0\n#endif
#ifdef __STRICT_ANSI__\n#define MODE 1\n#else\n#define MODE 2\n#endif
#ifdef SET\n#define SET 2\n#endif
int value = VALUE * 1000 + EXTRA * 100 + MODE * 10 + __STDC_VERSION__ % 7;
char text[] = \"??!\";\nint f(void) { return value + VALUE; }\n",
    );
    for (i, name) in ["a", "b", "c"].iter().enumerate() {
        write(
            &dir,
            &format!("{name}/value.h"),
            &format!("#define VALUE {}\n", i + 1),
        );
    }
    write(&dir, "extra.h", "#define EXTRA 7\n");
    write(&dir, "other.h", "#define EXTRA 8\n");
    for args in [
        &["-Ia", "-isystem", "b", "-idirafter", "c"][..],
        &["-Ib", "-isystem", "a", "-idirafter", "c"],
        &["-isystem", "a", "-Ib"],
        &["-isystem", "b", "-isystem", "a"],
        &["-idirafter", "a", "-idirafter", "b"],
        &["-idirafter", "a", "-isystem", "b"],
        &["-Ia", "-include", "extra.h"],
        &["-Ia", "-include", "other.h"],
        &["-Ia", "-nostdinc"],
        &["-Ia", "-std=c99"],
        &["-Ia", "-std=gnu99"],
        &["-Ia", "-std=gnu11"],
        &["-Ia", "-std=c17"],
        // The warning comes back with the object.
        &["-Ia", "-DSET"],
        &["-Ia", "-DSET=1", "-DSET=3"],
        &["-Ia", "-DSET", "-w"],
    ] {
        let clean = kqcc(&dir, &[args, &["-c", "input.c", "-o", "clean.o"]].concat());
        let expected = fs::read(dir.join("clean.o")).unwrap();
        let cached = [args, &["--incremental", "cache", "-c", "input.c"]].concat();
        for restored in [0, 1] {
            let out = kqcc(&dir, &[&cached[..], &["--stats"]].concat());
            let stderr = text(&out.stderr);
            assert!(
                stderr.starts_with(&text(&clean.stderr)),
                "{args:?}\n{stderr}"
            );
            let count = format!("objects restored: {restored}\n");
            assert!(stderr.contains(&count), "{args:?}\n{stderr}");
            assert!(
                fs::read(dir.join("input.o")).unwrap() == expected,
                "{args:?}"
            );
        }
        let out = kqcc(
            &dir,
            &[&cached[..], &["--verify-objects", "--stats"]].concat(),
        );
        assert!(text(&out.stderr).contains("whole-object mismatches: 0\n"));
        assert!(
            fs::read(dir.join("input.o")).unwrap() == expected,
            "{args:?}"
        );
    }
    // A forced header is a dependency of the record.
    let args = [
        "-Ia",
        "-include",
        "extra.h",
        "--incremental",
        "cache",
        "-c",
        "input.c",
    ];
    kqcc(&dir, &args);
    let before = fs::read(dir.join("input.o")).unwrap();
    write(&dir, "extra.h", "#define EXTRA 9\n");
    kqcc(&dir, &args);
    assert!(fs::read(dir.join("input.o")).unwrap() != before);
}

#[test]
fn sources_override_macros_from_the_command_line() {
    let dir = folder("redefine");
    write(
        &dir,
        "input.c",
        "#define A 2\n#define B 1\n#include \"b.h\"\nint main(void) { return A * 10 + B - 23; }\n",
    );
    write(&dir, "b.h", "\n#undef B\n#define B 3\n");
    for args in [&["-DA=1", "-DB"][..], &["-DA", "-DA=5", "-DB"]] {
        let out = kqcc(&dir, &[args, &["input.c"]].concat());
        let warnings = text(&out.stderr);
        assert!(
            warnings.contains("input.c:1: warning: 'A' redefined\n"),
            "{warnings}"
        );
        assert!(!warnings.contains("'B'"));
        let twice = warnings.contains("<command-line>: warning: 'A' redefined\n");
        assert_eq!(twice, args.len() == 3);
        program(&dir, "a.out");
        let quiet = kqcc(&dir, &[args, &["-w", "input.c"]].concat());
        assert!(quiet.stderr.is_empty());
    }
    // As with gcc, a system header does so silently.
    write(&dir, "sys/s.h", "#define A 2\n");
    write(&dir, "system.c", "#include <s.h>\nint a = A;\n");
    let args = ["-DA=1", "-c", "system.c"];
    let out = kqcc(&dir, &[&args[..], &["-isystem", "sys"]].concat());
    assert!(out.stderr.is_empty());
    let out = kqcc(&dir, &[&args[..], &["-Isys"]].concat());
    assert!(text(&out.stderr).contains("sys/s.h:1: warning: 'A' redefined"));
    // -w hides warnings, not a report that was asked for.
    let trace = ["--incremental", "cache", "--ripple", "-w", "-Isys"];
    let out = text(&kqcc(&dir, &[&args[..], &trace].concat()).stderr);
    assert!(out.starts_with("ripple: system.c") && !out.contains("warning"));
    let strict = [&args[..], &["-Isys", "-Werror"]].concat();
    refuse(&dir, &strict, 1, "error: 'A' redefined [-Werror]");
    // Two definitions in the source are still an error.
    write(&dir, "twice.c", "#define A 2\n#define A 3\n");
    refuse(
        &dir,
        &["-DA", "-c", "twice.c"],
        1,
        "twice.c:2:9: error: redefinition",
    );
}

#[test]
fn standard_input_and_explicit_languages() {
    let dir = folder("stdin");
    write(&dir, "value.h", "#define VALUE 0\n");
    write(
        &dir,
        "source.txt",
        "#include \"value.h\"\nint main(void) { return VALUE; }\n",
    );
    write(
        &dir,
        "source.S",
        "### Nothing to do\n#ifndef __ASSEMBLER__\nret\n#endif\n",
    );
    write(&dir, "code.S", "#ifdef __ASSEMBLER__\n  ret\n#endif\n");
    let feed = |args: &[&str], input: &str| {
        let mut child = Command::new(KQCC)
            .current_dir(&dir)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    };
    let source = fs::read_to_string(dir.join("source.txt")).unwrap();
    for args in [
        &["-xc", "-"][..],
        &["-x", "c", "-", "--incremental", "cache"],
    ] {
        let out = feed(args, &source);
        assert!(out.status.success(), "{}", text(&out.stderr));
        program(&dir, "a.out");
    }
    let out = feed(&["-E", "-"], "#define X 4\nX __FILE__\n");
    assert_eq!(text(&out.stdout).trim(), "4 \"<stdin>\"");
    let out = feed(
        &["-c", "-xc", "-", "-o", "x.o"],
        "int f(void) { return y; }",
    );
    assert!(
        text(&out.stderr).starts_with("<stdin>:1:"),
        "{}",
        text(&out.stderr)
    );

    kqcc(&dir, &["-xc", "source.txt", "-x", "none", "source.S"]);
    program(&dir, "a.out");
    refuse(&dir, &["-c", "code.S"], 1, "assembly is unsupported");
    refuse(
        &dir,
        &["-c", "code.S", "--incremental", "cache"],
        1,
        "assembly is unsupported",
    );
    // A failed probe must not leave a file, and devices stay devices.
    kqcc(&dir, &["-xc", "source.txt", "-o", "/dev/null"]);
    assert!(!fs::metadata("/dev/null").unwrap().is_file());
}

// Text goes through a link. An object replaces one unless nothing is there.
#[test]
fn outputs_follow_symbolic_links_like_gcc() {
    let dir = folder("links");
    write(&dir, "a.c", "int main(void) { return 0; }");
    kqcc(&dir, &["-c", "a.c", "-o", "a.o"]);
    fs::create_dir(dir.join("sub")).unwrap();
    let (real, middle) = (dir.join("sub/real"), dir.join("sub/middle"));
    let link = dir.join("link");
    for args in [
        &["-E", "a.c", "-o", "link"][..],
        &["-M", "a.c", "-o", "link"],
        &["-c", "a.c", "-o", "x.o", "-MMD", "-MF", "link"],
        &["a.c", "-o", "x", "-Wl,-Map,link"],
        &["-c", "a.c", "-o", "link"],
        &["a.c", "-o", "link"],
        &["-r", "-nostdlib", "a.o", "-o", "link"],
    ] {
        for old in [Some("old"), Some(""), None] {
            let result = |program: &str| {
                for path in [&real, &middle, &link] {
                    let _ = fs::remove_file(path);
                }
                if let Some(old) = old {
                    fs::write(&real, old).unwrap();
                }
                symlink("real", &middle).unwrap();
                symlink("sub/middle", &link).unwrap();
                succeed(program, &dir, args);
                assert!(fs::metadata(&link).unwrap().len() > 3);
                let kept = fs::read(&real).unwrap() == b"old";
                let mode = fs::metadata(&link).unwrap().permissions().mode();
                (fs::read_link(&link).is_ok(), kept, mode & 0o100)
            };
            assert_eq!(result(KQCC), result("gcc"), "{args:?} {old:?}");
        }
    }
    for entry in fs::read_dir(dir.join("sub")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(name == "real" || name == "middle", "{name:?}");
    }

    // An input stays safe behind a link, and a loop is an error.
    fs::remove_file(&link).unwrap();
    symlink("a.c", &link).unwrap();
    refuse(&dir, &["-E", "a.c", "-o", "link"], 1, "same file");
    fs::remove_file(&link).unwrap();
    symlink("link", &link).unwrap();
    refuse(&dir, &["-E", "a.c", "-o", "link"], 1, "cannot write 'link'");
}

// This is what /dev/stdout is, but a test must not put the real one at risk.
#[test]
fn outputs_reach_an_open_file() {
    let dir = folder("descriptor");
    write(&dir, "a.c", "int main(void) { return 0; }");
    let link = dir.join("out");
    symlink("/proc/self/fd/1", &link).unwrap();
    for (args, plain) in [
        (&["-E", "a.c", "-o"][..], "a.i"),
        (&["-M", "a.c", "-o"], "a.d"),
        (&["-c", "a.c", "-o", "x.o", "-MMD", "-MF"], "x.d"),
        (&["-c", "a.c", "-o"], "a.o"),
        (&["a.c", "-o"], "a"),
    ] {
        kqcc(&dir, &[args, &[plain]].concat());
        let expected = fs::read(dir.join(plain)).unwrap();
        assert!(!expected.is_empty());
        let args = [args, &["out"]].concat();
        // A pipe, and then a file with longer contents.
        assert_eq!(kqcc(&dir, &args).stdout, expected, "{args:?}");
        fs::write(dir.join("result"), vec![b'x'; 100_000]).unwrap();
        let file = fs::OpenOptions::new()
            .write(true)
            .open(dir.join("result"))
            .unwrap();
        let status = Command::new(KQCC)
            .current_dir(&dir)
            .args(&args)
            .stdout(file)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
        assert_eq!(fs::read(dir.join("result")).unwrap(), expected, "{args:?}");
        assert!(fs::read_link(&link).is_ok(), "{args:?}");
    }
}

#[test]
fn response_files_and_queries() {
    let dir = folder("queries");
    write(&dir, "input.c", "int main(void) { return V - W; }\n");
    write(&dir, "outer.rsp", "-DV=3\n'@inner.rsp' \"-o\" prog\\ 1");
    write(&dir, "inner.rsp", "-D 'W=(1 + 2)' input.c");
    kqcc(&dir, &["@outer.rsp"]);
    program(&dir, "prog 1");
    write(&dir, "loop.rsp", "@loop.rsp @loop.rsp");
    refuse(&dir, &["@loop.rsp"], 2, "too many response files");

    let ask = |args: &[&str]| text(&kqcc(&dir, args).stdout).trim().to_owned();
    for args in [
        &["-dumpmachine"][..],
        &["-O2", "-dumpmachine"],
        &["--print-multiarch"],
        &["-print-file-name=unheard-of"],
        &["-print-prog-name=ld"],
    ] {
        let gcc = text(&succeed("gcc", &dir, args).stdout);
        assert_eq!(ask(args), gcc.trim(), "{args:?}");
    }
    assert_eq!(ask(&["-dumpversion"]), env!("CARGO_PKG_VERSION"));
    assert_eq!(
        ask(&["--version"]),
        concat!("kqcc ", env!("CARGO_PKG_VERSION"))
    );
    // kqcc takes the newest installed version, which need not be gcc's own.
    let include = ask(&["-print-file-name=include"]);
    assert!(Path::new(&include).join("stddef.h").is_file(), "{include}");
    assert!(Path::new(&ask(&["-print-file-name=libc.so.6"])).is_file());
    assert!(ask(&["-print-search-dirs"]).contains("\nlibraries: =/"));
    let verbose = kqcc(&dir, &["-v"]);
    assert!(text(&verbose.stderr).contains("kqcc version"));
}

#[test]
fn libraries_come_from_directories_in_order() {
    let dir = folder("libraries");
    write(&dir, "say.c", "int say(void) { return WHO; }\n");
    write(&dir, "other.c", "int other(void) { return 5; }\n");
    write(
        &dir,
        "main.c",
        "#include <stdio.h>\nint say(void);\nint main(void) { printf(\"%d\\n\", say()); return 0; }\n",
    );
    fs::create_dir_all(dir.join("one")).unwrap();
    fs::create_dir_all(dir.join("two")).unwrap();
    for (who, lib) in [("1", "one"), ("2", "two")] {
        let (define, out) = (format!("-DWHO={who}"), format!("{lib}/libsay.so"));
        succeed(
            "gcc",
            &dir,
            &["-shared", "-fPIC", &define, "say.c", "-o", &out],
        );
    }
    succeed(
        "gcc",
        &dir,
        &["-c", "-fno-pic", "-DWHO=3", "say.c", "-o", "say.o"],
    );
    succeed("ar", &dir, &["rcs", "one/libsay.a", "say.o"]);
    succeed("ar", &dir, &["rcs", "two/libonly.a", "say.o"]);
    write(
        &dir,
        "two/libscript.so",
        "/* x */ INPUT( -lsay AS_NEEDED(libm.so.6) )\n",
    );
    let run = |args: &[&str]| {
        let out = kqcc(
            &dir,
            &[args, &["-Wl,-rpath,$ORIGIN/one", "-Wl,-rpath=$ORIGIN/two"]].concat(),
        );
        assert!(out.stderr.is_empty());
        program(&dir, "a.out").trim().to_owned()
    };
    assert_eq!(run(&["main.c", "-Lone", "-Ltwo", "-lsay"]), "1");
    // -L also applies to libraries before it.
    assert_eq!(run(&["main.c", "-lonly", "-L", "two"]), "3");
    assert_eq!(
        run(&["main.c", "-Lone", "-Wl,-Bstatic", "-lsay", "-Wl,-Bdynamic"]),
        "3"
    );
    assert_eq!(run(&["main.c", "-Ltwo", "-lscript"]), "1"); // found first at run time
    assert_eq!(run(&["main.c", "one/libsay.a"]), "3");
    assert_eq!(run(&["main.c", "-Lone", "-l:libsay.a"]), "3");
    fs::copy(dir.join("one/libsay.a"), dir.join("one/libodd.so")).unwrap();
    refuse(&dir, &["main.c", "-Lone", "-lodd"], 2, "must end in '.a'");
    // The first provider of a name wins, whatever its kind.
    assert_eq!(run(&["main.c", "-Lone", "-lsay", "two/libonly.a"]), "1");
    assert_eq!(run(&["main.c", "two/libonly.a", "-Lone", "-lsay"]), "3");
    assert_eq!(
        run(&[
            "main.c",
            "-Lone",
            "-Wl,--start-group",
            "-lsay",
            "-lm",
            "-Wl,--end-group"
        ]),
        "1"
    );

    let needed = |args: &[&str]| {
        kqcc(
            &dir,
            &[&["main.c", "two/libonly.a", "-Lone"], args].concat(),
        );
        let out = Command::new("env")
            .args([
                "LD_LIBRARY_PATH=one",
                "LD_TRACE_LOADED_OBJECTS=1",
                "./a.out",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        text(&out.stdout).contains("one/libsay.so")
    };
    assert!(needed(&["-lsay"]));
    assert!(!needed(&["-Wl,--as-needed", "-lsay"]));
    assert!(needed(&[
        "-Wl,--as-needed",
        "-lm",
        "-Wl,--no-as-needed",
        "-lsay"
    ]));
    refuse(
        &dir,
        &["main.c", "say.c", "-Wl,-Bstatic", "-lscript", "-Ltwo"],
        2,
        "cannot find",
    );

    // A library can take effect through its constructor alone.
    write(
        &dir,
        "effect.c",
        "#include <unistd.h>\n__attribute__((constructor)) static void f(void) { write(1, \"up\\n\", 3); }",
    );
    write(&dir, "empty.c", "int main(void) { return 0; }\n");
    succeed(
        "gcc",
        &dir,
        &[
            "-shared",
            "-fPIC",
            "effect.c",
            "-Wl,-soname,libeffect.so.1",
            "-o",
            "libeffect.so.1",
        ],
    );
    kqcc(&dir, &["empty.c", "./libeffect.so.1", "-Wl,-rpath,$ORIGIN"]);
    assert_eq!(program(&dir, "a.out"), "up\n");
}

#[test]
fn outputs_never_replace_a_shared_library() {
    let dir = folder("library-output");
    write(&dir, "foo.c", "int foo(void) { return 7; }");
    write(
        &dir,
        "main.c",
        "int foo(void); int main(void) { return foo(); }",
    );
    succeed(
        "gcc",
        &dir,
        &["-shared", "-fPIC", "foo.c", "-o", "libfoo.so"],
    );
    let library = fs::read(dir.join("libfoo.so")).unwrap();
    for args in [
        &["main.c", "./libfoo.so", "-o", "libfoo.so"][..],
        &["main.c", "-L.", "-lfoo", "-o", "libfoo.so"],
        &["main.c", "-L.", "-lfoo", "-o", "x", "-Wl,-Map,libfoo.so"],
    ] {
        refuse(&dir, args, 1, "input and output are the same file");
        assert_eq!(fs::read(dir.join("libfoo.so")).unwrap(), library);
    }
}

#[test]
fn archives_provide_what_shared_libraries_need() {
    let dir = folder("needs");
    write(
        &dir,
        "user.c",
        "int provided(void);\nint use(void) { return provided(); }\n",
    );
    write(&dir, "provided.c", "int provided(void) { return 42; }\n");
    write(
        &dir,
        "extra.c",
        "int extra = 1; void *kept(void) { return &extra; }\n",
    );
    write(
        &dir,
        "main.c",
        "int use(void);\nint main(void) { return use() - 42; }\n",
    );
    succeed(
        "gcc",
        &dir,
        &["-shared", "-fPIC", "user.c", "-o", "libuser.so"],
    );
    kqcc(&dir, &["-c", "provided.c", "extra.c"]);
    succeed(
        "ar",
        &dir,
        &["rcs", "libprovided.a", "provided.o", "extra.o"],
    );
    let base = [
        "main.c",
        "libuser.so",
        "-Wl,-rpath,$ORIGIN",
        "-Wl,-Map,symbols",
    ];
    kqcc(&dir, &[&base[..], &["libprovided.a"]].concat());
    program(&dir, "a.out");
    let map = || fs::read_to_string(dir.join("symbols")).unwrap();
    assert!(map().contains(" provided libprovided.a(provided.o)\n"));
    assert!(!map().contains(" extra "));
    // A group is searched again for what its last library needs.
    let start = ["main.c", "-Wl,-rpath,$ORIGIN", "-Wl,--start-group"];
    let group = [
        &start[..],
        &["libprovided.a", "libuser.so", "-Wl,--end-group"],
    ]
    .concat();
    kqcc(&dir, &group);
    program(&dir, "a.out");
    // That does not include a library after the group.
    let after = [
        &start[..],
        &["libprovided.a", "-Wl,--end-group", "libuser.so"],
    ]
    .concat();
    kqcc(&dir, &[&after[..], &["-Wl,-Map,symbols"]].concat());
    assert!(!map().contains(" provided "));
    for args in [
        &[
            "-Wl,--whole-archive",
            "libprovided.a",
            "-Wl,--no-whole-archive",
        ][..],
        &["-Wl,-u,kept", "libprovided.a"],
        &["-u", "kept", "libprovided.a"],
        &["-Wl,--undefined=extra", "libprovided.a"],
    ] {
        kqcc(&dir, &[&base[..], args].concat());
        program(&dir, "a.out");
        assert!(map().contains(" extra "), "{args:?}");
    }
}

#[test]
fn shared_libraries_see_the_symbols_of_the_program() {
    let dir = folder("exports");
    write(
        &dir,
        "lib.c",
        "int shared = 1; extern int answer; int callback(int);
         __attribute__((weak)) int optional(void);
         int call(void) { return callback(shared) + answer + (optional ? optional() : 0); }\n",
    );
    write(
        &dir,
        "main.c",
        "#include <stdio.h>\n#include <dlfcn.h>\nint call(void); int shared = 5; int answer = 30;
         static int bss[4]; int *pointer = bss; int zero;
         int callback(int x) { return 2 * x; } int optional(void) { return 100; }
         int lonely(void) { return 7; }
         int main(void) {
             int (*f)(void) = (int (*)(void))dlsym(0, \"lonely\");
             int *z = dlsym(0, \"zero\");
             printf(\"%d %d %d\\n\", call(), f ? f() : 0, z == &zero);
             return 0;
         }\n",
    );
    succeed(
        "gcc",
        &dir,
        &["-shared", "-fPIC", "lib.c", "-o", "libcall.so"],
    );
    let base = [
        "-D_GNU_SOURCE",
        "main.c",
        "-L.",
        "-lcall",
        "-Wl,-rpath,$ORIGIN",
    ];
    for (args, expected) in [
        (&[][..], "140 0 0\n"),
        (&["-rdynamic"], "140 7 1\n"),
        (&["-Wl,-E"], "140 7 1\n"),
        (&["-Wl,--export-dynamic"], "140 7 1\n"),
        (&["-Xlinker", "-export-dynamic"], "140 7 1\n"),
        (&["-rdynamic", "-Wl,--no-export-dynamic"], "140 0 0\n"),
    ] {
        kqcc(&dir, &[&base[..], args].concat());
        assert_eq!(program(&dir, "a.out"), expected, "{args:?}");
        succeed(
            "gcc",
            &dir,
            &[&base[..], &["-no-pie", "-fno-pie"], args].concat(),
        );
        assert_eq!(program(&dir, "a.out"), expected, "{args:?}");
    }

    // A library without exports still uses the program and its archives.
    write(
        &dir,
        "hook.c",
        "int callback(void); int member(void);
         __attribute__((constructor)) static void init(void) { callback(); member(); }",
    );
    write(
        &dir,
        "member.c",
        "#include <stdio.h>\nint member(void) { return puts(\"member\"); }",
    );
    write(
        &dir,
        "called.c",
        "#include <stdio.h>\nint callback(void) { return puts(\"called\"); }
         int main(void) { return 0; }",
    );
    let hook = ["-shared", "-fPIC", "hook.c", "-o", "libhook.so"];
    succeed("gcc", &dir, &hook);
    kqcc(&dir, &["-c", "member.c"]);
    succeed("ar", &dir, &["rcs", "libmember.a", "member.o"]);
    kqcc(
        &dir,
        &[
            "called.c",
            "-Wl,-rpath,$ORIGIN",
            "libhook.so",
            "libmember.a",
        ],
    );
    assert_eq!(program(&dir, "a.out"), "called\nmember\n");

    // libc calls the program's allocator, as it does after linking with gcc.
    write(
        &dir,
        "alloc.c",
        "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>
         static char pool[1 << 20]; static size_t used;
         void *malloc(size_t n) { void *p = pool + used; used += (n + 15) / 16 * 16; return p; }
         void free(void *p) { (void)p; }
         void *calloc(size_t a, size_t b) { return malloc(a * b); }
         void *realloc(void *p, size_t n) { void *q = malloc(n); if (p) memcpy(q, p, n); return q; }
         int main(void) {
             char *s = strdup(\"copy\"); int ok = s >= pool && s < pool + sizeof pool;
             free(s); printf(\"%s %d\\n\", s, ok); return 0;
         }\n",
    );
    kqcc(&dir, &["-D_GNU_SOURCE", "alloc.c"]);
    assert_eq!(program(&dir, "a.out"), "copy 1\n");

    // A hidden symbol is not for other files, even with -rdynamic.
    write(
        &dir,
        "hidden.c",
        "__attribute__((visibility(\"hidden\"))) int answer = 1; int unused;\n",
    );
    succeed("gcc", &dir, &["-c", "-fno-pic", "hidden.c"]);
    write(
        &dir,
        "look.c",
        "#define _GNU_SOURCE\n#include <dlfcn.h>\n#include <stdio.h>
         int main(void) { printf(\"%d%d\\n\", !dlsym(0, \"answer\"), !!dlsym(0, \"unused\")); return 0; }",
    );
    kqcc(&dir, &["look.c", "hidden.o", "-rdynamic"]);
    assert_eq!(program(&dir, "a.out"), "11\n");
}

#[test]
fn unwinding_passes_functions_compiled_by_gcc() {
    let dir = folder("unwind");
    // Cancellation and exceptions run the cleanup of every function between.
    write(
        &dir,
        "frames.c",
        "#include <execinfo.h>\n#include <pthread.h>\n#include <stdio.h>
         static _Thread_local int local = 5;
         static void done(int *p) { printf(\"cleanup %d %d\\n\", *p, local); }
         __attribute__((noinline)) static void leave(int n) {
             __attribute__((cleanup(done))) int x = n;
             if (n) leave(n - 1); else pthread_exit(0);
             local = 6;
         }
         void *thread(void *a) { leave(2); return a; }
         __attribute__((noinline)) int depth(int n) {
             void *list[20]; int result = n ? depth(n - 1) : backtrace(list, 20);
             __asm__(\"\"); return result;
         }\n",
    );
    write(
        &dir,
        "main.c",
        "#include <pthread.h>\n#include <stdio.h>\nvoid *thread(void *); int depth(int);
         int main(void) {
             pthread_t t; pthread_create(&t, 0, thread, 0); pthread_join(t, 0);
             printf(\"%d\\n\", depth(6) >= 7); return 0;
         }\n",
    );
    let expected = "cleanup 0 5\ncleanup 1 5\ncleanup 2 5\n1\n";
    for level in ["-O0", "-O2"] {
        let compile = ["-c", "-fno-pic", "-fexceptions", level, "frames.c"];
        succeed("gcc", &dir, &compile);
        for extra in [&[][..], &["-g"], &["-s"]] {
            let args = ["main.c", "frames.o", "-l:libgcc_s.so.1"];
            kqcc(&dir, &[&args[..], extra].concat());
            assert_eq!(program(&dir, "a.out"), expected, "{level} {extra:?}");
        }
    }
    let headers = |dir: &Path| text(&succeed("readelf", dir, &["-lW", "a.out"]).stdout);
    assert!(headers(&dir).contains("GNU_EH_FRAME"));
    // Other programs do not grow by an index.
    write(
        &dir,
        "plain.c",
        "#include <stdio.h>\nint main(void) { return puts(\"\") < 0; }",
    );
    kqcc(&dir, &["plain.c"]);
    assert!(!headers(&dir).contains("GNU_EH_FRAME"));

    for (table, message) in [
        ("20, 0", "truncated ELF file in section '.eh_frame'"),
        ("12, 9, 0, 1", "invalid record in section '.eh_frame'"),
    ] {
        let source =
            format!("__asm__(\".section .eh_frame,\\\"a\\\"; .long {table}; .text\"); int unused;");
        write(&dir, "bad.c", &source);
        let flags = ["-c", "-fno-asynchronous-unwind-tables", "bad.c"];
        succeed("gcc", &dir, &flags);
        refuse(&dir, &["plain.c", "bad.o"], 1, message);
    }

    // Tables with absolute addresses only miss from the index.
    write(
        &dir,
        "other.c",
        "int main(void) { return 0; } int plain(void) { return 1; }",
    );
    let flags = ["-c", "-fno-pic", "-fno-dwarf2-cfi-asm", "other.c"];
    succeed("gcc", &dir, &flags);
    let hosted = kqcc(&dir, &["other.o", "frames.o", "-l:libgcc_s.so.1"]);
    assert!(text(&hosted.stderr).contains("other.o: unsupported kind of address"));
    assert_eq!(program(&dir, "a.out"), "");
    assert!(headers(&dir).contains("GNU_EH_FRAME"));
    // Without a loader nothing would use the index anyway.
    assert!(kqcc(&dir, &["other.o"]).stderr.is_empty());
    assert_eq!(program(&dir, "a.out"), "");
}

// Build a shared library from one line of C.
fn library(dir: &Path, name: &str, source: &str, args: &[&str]) {
    let (file, output) = (format!("{name}.c"), format!("lib{name}.so"));
    write(dir, &file, source);
    let base = ["-shared", "-fPIC", &file, "-o", &output];
    succeed("gcc", dir, &[&base[..], args].concat());
}

#[test]
fn libraries_kept_for_other_libraries() {
    let dir = folder("kept");
    // Neither library says that it needs the next one.
    library(
        &dir,
        "foo",
        "int bar(void); int foo(void) { return bar(); }",
        &[],
    );
    library(
        &dir,
        "bar",
        "int last(void); int bar(void) { return last(); }",
        &[],
    );
    library(&dir, "last", "int last(void) { return 0; }", &[]);
    library(&dir, "more", "int last(void) { return 1; }", &[]);
    library(
        &dir,
        "whole",
        "int bar(void); int foo(void) { return bar(); }",
        &["-L.", "-lbar"],
    );
    write(
        &dir,
        "main.c",
        "int foo(void); int main(void) { return foo(); }",
    );
    write(
        &dir,
        "own.c",
        "int bar(void) { return 0; } int foo(void); int main(void) { return foo(); }",
    );
    for (source, libraries, kept) in [
        (
            "main.c",
            &["-lfoo", "-Wl,--as-needed", "-lbar", "-lmore", "-llast"][..],
            &["foo", "bar", "more"][..],
        ),
        (
            "main.c",
            &["-lfoo", "-Wl,--as-needed", "-lbar", "-llast", "-lmore"],
            &["foo", "bar", "last"],
        ),
        ("own.c", &["-lfoo", "-Wl,--as-needed", "-lbar"], &["foo"]),
        (
            "main.c",
            &["-lwhole", "-Wl,--as-needed", "-lbar", "-llast"],
            &["whole"],
        ),
    ] {
        let base = [source, "-L.", "-Wl,-rpath,$ORIGIN"];
        for compiler in [KQCC, "gcc"] {
            // ld does not accept the missing symbol in the last case.
            let extra = &["-Wl,--allow-shlib-undefined"][..usize::from(compiler == "gcc")];
            succeed(compiler, &dir, &[&base[..], extra, libraries].concat());
            let out = text(&succeed("readelf", &dir, &["-dW", "a.out"]).stdout);
            let mut needed = Vec::new();
            for line in out.lines().filter(|line| line.contains("(NEEDED)")) {
                let name = line.split("[lib").nth(1).unwrap();
                needed.push(name.split_once(".so").unwrap().0);
            }
            assert_eq!(needed.pop(), Some("c"));
            assert_eq!(needed, kept, "{compiler} {libraries:?}");
        }
    }
}

#[test]
fn indirect_libraries_see_the_symbols_of_the_program() {
    let dir = folder("indirect");
    fs::create_dir_all(dir.join("deep")).unwrap();
    let deep = "int hook(void) { return 1; } int callback(void);
         int call(void) { return hook() * 10 + callback(); }";
    library(&dir, "deep", deep, &["-o", "deep/libdeep.so"]);
    let through = ["-Ldeep", "-ldeep"];
    let middle = "int call(void); int middle(void) { return call(); }";
    library(&dir, "middle", middle, &through);
    let own = [&through[..], &["-Wl,-rpath,$ORIGIN/deep"]].concat();
    library(&dir, "own", middle, &own);
    let top = "int middle(void); int top(void) { return middle(); }";
    library(&dir, "top", top, &["-L.", "-lown"]);
    write(
        &dir,
        "main.c",
        "#include <stdio.h>\nint CALL(void); int hook(void) { return 2; }
         int callback(void) { return 3; }
         int main(void) { printf(\"%d\\n\", CALL()); return 0; }\n",
    );
    let base = ["main.c", "-L.", "-Wl,-rpath,$ORIGIN"];
    for args in [
        &["-DCALL=middle", "-lmiddle", "-Wl,-rpath,$ORIGIN/deep"][..],
        &["-DCALL=middle", "-lmiddle", "-Wl,-rpath-link,deep"],
        &["-DCALL=middle", "-lown"],
        &["-DCALL=top", "-ltop"],
        // The program itself does not use the second library.
        &["-DCALL=top", "-ltop", "-Wl,--as-needed", "-lown"],
    ] {
        for compiler in [KQCC, "gcc"] {
            let out = succeed(compiler, &dir, &[&base[..], args].concat());
            assert_eq!(text(&out.stderr), "", "{args:?}");
            let out = Command::new(dir.join("a.out"))
                .current_dir(&dir)
                .env("LD_LIBRARY_PATH", ".:deep")
                .output()
                .unwrap();
            assert_eq!(text(&out.stdout), "23\n", "{compiler} {args:?}");
        }
    }

    // Like ld, warn about a library whose symbols are not known.
    let args = [&base[..], &["-DCALL=middle", "-lmiddle"]].concat();
    let message = "kqcc: warning: cannot find 'libdeep.so', which 'libmiddle.so' needs \
                   (try -Wl,-rpath-link,<dir>)\n";
    assert_eq!(text(&kqcc(&dir, &args).stderr), message);
    let quiet = [&args[..], &["-w"]].concat();
    assert_eq!(text(&kqcc(&dir, &quiet).stderr), "");
    let found = Command::new(KQCC)
        .current_dir(&dir)
        .env("LD_LIBRARY_PATH", "deep")
        .args(&args)
        .output()
        .unwrap();
    assert!(found.status.success() && found.stderr.is_empty());
}

#[test]
fn copied_objects_keep_the_alignment_of_the_library() {
    let dir = folder("alignment");
    write(
        &dir,
        "lib.c",
        "__attribute__((aligned(4096))) char page[4096] = {1};
         __attribute__((aligned(128))) char block[128]; char byte = 2;",
    );
    write(&dir, "huge.c", "__attribute__((aligned(8192))) int huge;\n");
    write(
        &dir,
        "main.c",
        "#include <stdio.h>\nextern char page[4096], block[128], byte; int before = 5;
         int main(void) {
             printf(\"%d %d %d %d %d\\n\", before, page[0], byte,
                 (int)((unsigned long)page % 4096), (int)((unsigned long)block % 128));
             return 0;
         }\n",
    );
    for name in ["lib", "huge"] {
        let (source, output) = (format!("{name}.c"), format!("{name}.so"));
        succeed("gcc", &dir, &["-shared", "-fPIC", &source, "-o", &output]);
    }
    kqcc(&dir, &["main.c", "lib.so", "-Wl,-rpath,$ORIGIN"]);
    assert_eq!(program(&dir, "a.out"), "5 1 2 0 0\n");
    write(
        &dir,
        "bad.c",
        "extern int huge; int main(void) { return huge; }",
    );
    let message = "unsupported alignment 8192 of imported object 'huge'";
    refuse(&dir, &["bad.c", "huge.so"], 1, message);

    // A damaged size is no reason to reserve that much memory.
    library(
        &dir,
        "broken",
        "__asm__(\".data; .globl broken; .type broken,@object; .size broken,1<<50; broken: .long 1; .text\");",
        &[],
    );
    write(
        &dir,
        "broken_main.c",
        "extern int broken; int main(void) { return broken; }",
    );
    let message = "imported object 'broken' outside section";
    refuse(&dir, &["broken_main.c", "libbroken.so"], 1, message);
}

#[test]
fn protected_symbols_of_shared_libraries() {
    let dir = folder("protected");
    write(
        &dir,
        "lib.c",
        "__attribute__((visibility(\"protected\"))) int f(void) { return 1; }
         __attribute__((visibility(\"protected\"))) int object = 3;",
    );
    write(&dir, "other.c", "int f(void) { return 2; }\n");
    write(
        &dir,
        "main.c",
        "#include <stdio.h>\nint f(void);\nint main(void) { printf(\"%d\\n\", f()); return 0; }\n",
    );
    let library = ["-shared", "-fPIC", "lib.c", "-o", "libone.so"];
    succeed("gcc", &dir, &library);
    kqcc(&dir, &["-c", "other.c"]);
    succeed("ar", &dir, &["rcs", "libother.a", "other.o"]);
    for files in [&["libone.so"][..], &["libone.so", "libother.a"]] {
        let args = [&["main.c", "-Wl,-rpath,$ORIGIN"], files].concat();
        kqcc(&dir, &args);
        let out = run("./a.out", &dir, &[]);
        assert_eq!((&out.stdout[..], &out.stderr[..]), (&b"1\n"[..], &b""[..]));
        succeed("gcc", &dir, &[&args[..], &["-no-pie"]].concat());
        assert_eq!(program(&dir, "a.out"), "1\n");
    }
    // The library and the program would disagree. ld also rejects the first
    // two and leaves the pointer in the last one to the loader.
    for (source, message) in [
        (
            "extern int object; int main(void) { return object; }",
            "unsupported import of protected object 'object'",
        ),
        (
            "int f(void); int main(void) { int (*p)(void) = f; return f() - p(); }",
            "unsupported address of protected function 'f'",
        ),
        (
            "int f(void); int (*p)(void) = f; int main(void) { return f() - p(); }",
            "unsupported address of protected function 'f'",
        ),
    ] {
        write(&dir, "bad.c", source);
        refuse(&dir, &["bad.c", "libone.so"], 1, message);
    }
}

#[test]
fn relocatable_links_keep_sections_and_resolve_names() {
    let dir = folder("relocatable");
    write(
        &dir,
        "a.c",
        "#include <stdio.h>\nextern int table[]; int two(int); static int local = 3;
         int (*pointer)(int) = two; char text[] = \"text\"; int zero[10];
         int main(void) { printf(\"%d %d %s %d\\n\", two(local), table[1], text, pointer(zero[9]));
         return 0; }\n",
    );
    write(
        &dir,
        "b.c",
        "static int local = 20; int table[] = {1, 2}; extern int zero[];
         int two(int x) { return x + local + zero[0]; }\n",
    );
    write(
        &dir,
        "weak.c",
        "__attribute__((weak)) int two(int x) { return -x; }\n",
    );
    for compiler in [KQCC, "gcc"] {
        let extra: &[&str] = if compiler == "gcc" {
            &["-fno-pic", "-fno-common"]
        } else {
            &[]
        };
        for name in ["a.c", "b.c"] {
            succeed(compiler, &dir, &[&["-c", name], extra].concat());
        }
        succeed("gcc", &dir, &["-c", "-fno-pic", "weak.c"]);
        kqcc(
            &dir,
            &["-nostdlib", "-r", "a.o", "weak.o", "b.o", "-o", "all.o"],
        );
        kqcc(&dir, &["-r", "all.o", "-o", "again.o"]);
        succeed("ld", &dir, &["-r", "again.o", "-o", "ld.o"]);
        for object in ["all.o", "again.o", "ld.o"] {
            succeed("gcc", &dir, &["-no-pie", object]);
            assert_eq!(program(&dir, "a.out"), "23 2 text 20\n");
        }
    }
    succeed(KQCC, &dir, &["-c", "a.c", "b.c"]);
    kqcc(&dir, &["-r", "a.c", "b.o", "-o", "all.o"]);
    kqcc(&dir, &["all.o"]);
    assert_eq!(program(&dir, "a.out"), "23 2 text 20\n");
    refuse(
        &dir,
        &["-r", "b.o", "b.o", "-o", "x.o"],
        1,
        "multiple definition of '",
    );
    // Only a program is executable.
    kqcc(&dir, &["-r", "b.o", "-o", "b2.o"]);
    kqcc(&dir, &["a.o", "b2.o", "-Wl,-Map,map"]);
    for (name, bits) in [("b2.o", 0), ("map", 0), ("a.out", 0o100)] {
        let mode = fs::metadata(dir.join(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o100, bits, "{name}");
    }
    refuse(&dir, &["-r", "b.o"], 2, "requires '-o'");
    refuse(
        &dir,
        &["-r", "b.o", "-lm", "-o", "x.o"],
        2,
        "only combines object files",
    );
}

#[test]
fn linker_options_of_common_builds() {
    let dir = folder("linker");
    write(&dir, "a.c", "int value(void) { return 1; }\n");
    write(
        &dir,
        "b.c",
        "int value(void) { return 2; }\nint main(void) { return value() - 1; }\n",
    );
    refuse(&dir, &["a.c", "b.c"], 1, "multiple definition of 'value'");
    for option in ["-Wl,--allow-multiple-definition", "-Wl,-z,muldefs"] {
        kqcc(&dir, &["a.c", "b.c", option]);
        program(&dir, "a.out");
    }
    // BusyBox names an empty archive like an object.
    succeed("ar", &dir, &["rcs", "built-in.o"]);
    write(
        &dir,
        "main.c",
        "#include <math.h>\nint main(void) { return (int)sqrt(4.0) - 2; }\n",
    );
    kqcc(
        &dir,
        &[
            "-O2",
            "-static-libgcc",
            "-o",
            "main",
            "-Wl,--sort-common",
            "-Wl,--sort-section,alignment",
            "-Wl,--gc-sections",
            "-Wl,--start-group",
            "main.c",
            "built-in.o",
            "-Wl,--end-group",
            "-Wl,--start-group",
            "-lm",
            "-Wl,--end-group",
            "-Wl,--warn-common",
            "-Wl,-Map,main.map",
            "-Wl,--verbose",
            "-Wl,-O1,--hash-style=gnu,-z,now",
            "-lpthread",
            "-lrt",
            "-s",
        ],
    );
    program(&dir, "main");
    assert!(
        fs::read_to_string(dir.join("main.map"))
            .unwrap()
            .contains(" main main.c\n")
    );
}
