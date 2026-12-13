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

        let got = run(&mut Command::new(&ours));
        let want = run(&mut Command::new(&theirs));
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
