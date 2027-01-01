//! Options that only matter to builds written for gcc: questions about the
//! toolchain, language modes and flags that kqcc can accept without doing
//! anything. Everything else stays an error, so that a configure script
//! finds out and a handwritten flag is never ignored by surprise.

use crate::linker::search;
use crate::preprocess;
use std::fs;
use std::path::PathBuf;

pub const TARGET: &str = "x86_64-linux-gnu";

pub struct Standard {
    names: &'static [&'static str],
    version: &'static str,
    gnu: bool,
}

static STANDARDS: [Standard; 6] = [
    Standard {
        names: &["c99", "c9x", "iso9899:1999", "iso9899:199x"],
        version: "199901L",
        gnu: false,
    },
    Standard {
        names: &["gnu99", "gnu9x"],
        version: "199901L",
        gnu: true,
    },
    Standard {
        names: &["c11", "c1x", "iso9899:2011"],
        version: "201112L",
        gnu: false,
    },
    Standard {
        names: &["gnu11", "gnu1x"],
        version: "201112L",
        gnu: true,
    },
    Standard {
        names: &["c17", "c18", "iso9899:2017", "iso9899:2018"],
        version: "201710L",
        gnu: false,
    },
    Standard {
        names: &["gnu17", "gnu18"],
        version: "201710L",
        gnu: true,
    },
];

pub fn standard(name: &str) -> Result<&'static Standard, String> {
    STANDARDS
        .iter()
        .find(|s| s.names.contains(&name))
        .ok_or_else(|| {
            format!("unsupported language standard '{name}' (use c99, c11, c17 or a gnu variant)")
        })
}

impl Standard {
    /// The language stays C11 with the same extensions. A mode only changes
    /// what headers and the program can observe, so the definitions also
    /// take care of the cache key. They come before the user's own.
    pub fn apply(&self, pp: &mut preprocess::Options) {
        let mut macros = Vec::new();
        if self.version != "201112L" {
            macros.push((false, "__STDC_VERSION__".to_owned()));
            macros.push((true, format!("__STDC_VERSION__={}", self.version)));
        }
        if self.gnu {
            macros.push((false, "__STRICT_ANSI__".to_owned()));
            macros.push((true, "linux=1".to_owned()));
            macros.push((true, "unix=1".to_owned()));
            pp.no_trigraphs = true;
            pp.gnu = true;
        }
        pp.definitions.splice(0..0, macros);
    }
}

/// Whether to write line information. There is only one level of detail.
pub fn debug(arg: &str) -> Result<bool, String> {
    match arg {
        "-g0" | "-ggdb0" => Ok(false),
        "-g" | "-g1" | "-g2" | "-g3" | "-ggdb" | "-ggdb1" | "-ggdb2" | "-ggdb3" | "-gdwarf"
        | "-gdwarf-5" => Ok(true),
        "-gdwarf-4" => Err("'-gdwarf-4' is unsupported, use '-gdwarf-5'".into()),
        _ => Err(format!("unknown option '{arg}'")),
    }
}

/// What a source file with this name contains, unless it is C.
pub fn other_language(path: &str) -> Option<&'static str> {
    match path.rsplit('/').next()?.rsplit_once('.')?.1 {
        "s" | "sx" => Some("assembly"),
        "cc" | "cpp" | "cxx" | "c++" | "C" | "cp" | "CPP" | "ii" => Some("C++"),
        "m" | "mm" | "M" | "mi" => Some("Objective-C"),
        _ => None,
    }
}

/// Answer an option that prints something in place of compiling.
pub fn query(arg: &str, directories: &[PathBuf]) -> Option<String> {
    let name = arg.strip_prefix('-')?;
    let name = name.strip_prefix('-').unwrap_or(name);
    if let Some(file) = name.strip_prefix("print-file-name=") {
        // gcc repeats the name of a file that it cannot find.
        let found = if file == "include" {
            Some(preprocess::compiler_dir().to_owned()).filter(|dir| dir.is_absolute())
        } else {
            search::directories(directories)
                .map(|dir| dir.join(file))
                .find(|path| path.exists())
        };
        return Some(found.map_or(file.to_owned(), |path| path.display().to_string()));
    }
    if let Some(program) = name.strip_prefix("print-prog-name=") {
        return Some(program.to_owned());
    }
    Some(match name {
        "dumpversion" | "dumpfullversion" => env!("CARGO_PKG_VERSION").to_owned(),
        "dumpmachine" | "print-multiarch" => TARGET.to_owned(),
        "print-multi-directory" | "print-multi-os-directory" => ".".to_owned(),
        "print-multi-lib" => ".;".to_owned(),
        "print-sysroot" => String::new(),
        "print-libgcc-file-name" => "libgcc.a".to_owned(),
        "print-search-dirs" => {
            let list = search::directories(directories)
                .map(|dir| dir.display().to_string())
                .collect::<Vec<_>>();
            format!("install: /\nprograms: =\nlibraries: ={}", list.join(":"))
        }
        // There are no subcommands to show.
        "###" => format!("kqcc version {}", env!("CARGO_PKG_VERSION")),
        _ => return None,
    })
}

/// Replace each @file by the arguments it lists, in the syntax of gcc.
pub fn response_files(args: Vec<String>) -> Result<Vec<String>, String> {
    if !args.iter().any(|arg| arg.starts_with('@')) {
        return Ok(args);
    }
    let mut out = Vec::new();
    let mut files = 0;
    let mut pending = args.into_iter().rev().collect::<Vec<_>>();
    while let Some(arg) = pending.pop() {
        let Some(path) = arg.strip_prefix('@') else {
            out.push(arg);
            continue;
        };
        files += 1;
        if files > 2000 {
            return Err("too many response files".into());
        }
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read response file '{path}': {e}"))?;
        pending.extend(words(&text).into_iter().rev());
    }
    Ok(out)
}

// Whitespace separates arguments. Quotes group and a backslash takes the
// next character literally, even inside quotes.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = None::<String>;
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => word.get_or_insert_default().extend(chars.next()),
            _ if quote == Some(c) => quote = None,
            '\'' | '"' if quote.is_none() => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            _ if quote.is_none() && c.is_ascii_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// What an option of the form -fname or -fno-name decides, for those where
/// kqcc supports one of the two. The last one on the command line counts.
pub fn setting(arg: &str) -> Option<&'static str> {
    Some(match arg {
        "-fPIC" | "-fpic" | "-fPIE" | "-fpie" | "-fno-PIC" | "-fno-pic" | "-fno-PIE"
        | "-fno-pie" => "position",
        "-pie" | "-static-pie" | "-no-pie" => "executable",
        "-funsigned-char" | "-fno-signed-char" | "-fsigned-char" | "-fno-unsigned-char" => "char",
        _ => return None,
    })
}

/// Why an option that builds commonly use cannot be accepted.
pub fn unsupported(arg: &str) -> Option<&'static str> {
    Some(match arg {
        "-S" => "kqcc writes no assembly",
        "-fPIC" | "-fpic" | "-fPIE" | "-fpie" | "-pie" | "-static-pie" => {
            "kqcc only generates code for a fixed address"
        }
        "-shared" => "kqcc cannot link shared libraries",
        "-static" => "kqcc always links the shared C library",
        "-funsigned-char" | "-fno-signed-char" => "plain char is signed",
        "-m32" | "-mx32" => "kqcc only supports x86-64",
        "-ansi" => "use c99, c11, c17 or a gnu variant",
        _ => return None,
    })
}

// Permissions to optimize, which kqcc does not use, and optimizations that
// it does not perform. Each name can also follow -fno-.
const OPTIMIZATIONS: &str = "
    align-jumps align-labels align-loops associative-math builtin caller-saves
    code-hoisting combine-stack-adjustments conserve-stack crossjumping
    cse-follow-jumps delete-null-pointer-checks devirtualize early-inlining
    expensive-optimizations fast-math fat-lto-objects finite-math-only
    forward-propagate fp-contract function-sections data-sections gcse
    guess-branch-probability hoist-adjacent-loads if-conversion
    if-conversion2 indirect-inlining inline inline-functions
    inline-functions-called-once inline-small-functions isolate-erroneous-paths-dereference
    ivopts lto math-errno merge-all-constants merge-constants modulo-sched
    move-loop-invariants omit-frame-pointer optimize-sibling-calls
    optimize-strlen partial-inlining peephole peephole2 peel-loops plt
    prefetch-loop-arrays reciprocal-math reorder-blocks
    reorder-blocks-and-partition reorder-functions rerun-cse-after-loop
    schedule-insns schedule-insns2 semantic-interposition shrink-wrap
    signed-zeros split-loops split-wide-types store-merging strict-aliasing
    strict-overflow thread-jumps toplevel-reorder trapping-math
    unroll-all-loops unroll-loops unsafe-math-optimizations
    unswitch-loops use-linker-plugin vect-cost-model web whole-program";

// These state what kqcc does anyway, or switch off what it does not do.
const DEFAULTS: &str = "
    fsigned-bitfields fno-unsigned-bitfields
    fno-common fno-short-enums fno-short-wchar fno-pack-struct fwrapv
    fwrapv-pointer fno-wrapv fno-trapv fhosted fno-freestanding
    fno-stack-protector fno-stack-clash-protection
    fcf-protection=none fno-exceptions fno-non-call-exceptions
    fno-unwind-tables fno-asynchronous-unwind-tables fvisibility=default
    fno-gnu89-inline fno-ident fident fno-sanitize=all fno-openmp
    fno-rounding-math fno-signaling-nans fno-single-precision-constant
    fno-profile-arcs fno-test-coverage
    fno-instrument-functions fno-strict-flex-arrays fstrict-flex-arrays
    falign-functions falign-functions=0 falign-functions=1
    fno-align-functions ftrivial-auto-var-init=uninitialized
    fexcess-precision=standard fexcess-precision=fast
    finput-charset=UTF-8 finput-charset=utf-8 fexec-charset=UTF-8
    fexec-charset=utf-8 fdiagnostics-show-option fno-diagnostics-show-option
    fno-diagnostics-show-caret fdiagnostics-show-caret
    fdiagnostics-format=text
    static-libgcc no-canonical-prefixes
    m64 msse msse2 mfpmath=sse mcmodel=small mhard-float
    mlong-double-80 m128bit-long-double malign-data=abi
    mpreferred-stack-boundary=4 mno-3dnow mno-mmx mno-sse3 mno-ssse3
    mno-sse4 mno-sse4.1 mno-sse4.2 mno-avx mno-avx2 mno-avx512f mno-fma
    march=native march=x86-64 march=x86-64-v2 march=x86-64-v3 march=x86-64-v4";

fn lists(list: &str, name: &str) -> bool {
    list.split_ascii_whitespace().any(|entry| entry == name)
}

pub fn no_effect(arg: &str) -> bool {
    if let Some(level) = arg.strip_prefix("-O") {
        return matches!(level, "" | "s" | "z" | "g" | "fast")
            || level.bytes().all(|b| b.is_ascii_digit());
    }
    // Every object already says that it needs no executable stack.
    if arg == "-Wa,--noexecstack" || arg.starts_with("-mtune=") || arg.starts_with("--param=") {
        return true;
    }
    let Some(name) = arg.strip_prefix('-') else {
        return false;
    };
    if lists(DEFAULTS, name) {
        return true;
    }
    let Some(name) = name.strip_prefix('f') else {
        return false;
    };
    let name = name.strip_prefix("no-").unwrap_or(name);
    let (name, value) = name.split_once('=').unwrap_or((name, ""));
    match name {
        "fp-contract"
        | "lto"
        | "vect-cost-model"
        | "align-jumps"
        | "align-labels"
        | "align-loops"
        | "inline-limit"
        | "message-length"
        | "max-errors"
        | "lto-partition"
        | "lto-compression-level" => true,
        _ => {
            value.is_empty()
                && (name.starts_with("tree-")
                    || name.starts_with("ipa-")
                    || name.starts_with("builtin-")
                    || lists(OPTIMIZATIONS, name))
        }
    }
}

#[test]
fn response_files_follow_gcc_quoting() {
    let text = "-DA=\"x y\" 'b\"c' d\\ e\n\t\"\" f\\\\g '' \"q\\\"r\"";
    let expected = ["-DA=x y", "b\"c", "d e", "", "f\\g", "", "q\"r"];
    assert_eq!(words(text), expected);
    assert!(words(" \n").is_empty());
}

#[test]
fn only_known_options_are_ignored() {
    for arg in [
        "-O",
        "-O3",
        "-Og",
        "-fno-strict-aliasing",
        "-fno-builtin-printf",
        "-flto=auto",
        "-fno-tree-vectorize",
        "-falign-loops=1",
        "-march=native",
    ] {
        assert!(no_effect(arg), "{arg}");
    }
    for arg in [
        "-Ox",
        "-falign-functions=32",
        "-fcommon",
        "-fshort-enums",
        "-fvisibility=hidden",
        "-fstack-protector-strong",
        "-ffreestanding",
        "-ftrapv",
        "-fomit-frame",
        "-mavx2",
        // Code for long double uses the red zone.
        "-mno-red-zone",
        "-march=armv8",
        "-fno-common=1",
    ] {
        assert!(!no_effect(arg), "{arg}");
    }
}
