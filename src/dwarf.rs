//! DWARF 5 for `-g`: which source line each statement's code came from, and
//! where every function starts and ends. Types and variables are not
//! described. Functions keep a frame pointer, so a debugger can walk the
//! stack without unwind tables.

use std::ops::Range;

use crate::hash::{HashMap, HashSet};

/// Where code starts that belongs to another line than the code before it.
pub struct Row {
    pub code: usize,
    pub file: u32,
    pub line: u32,
}

/// The line table of a translation unit, in the order of its code. File 0
/// is the source file named on the command line.
pub struct Lines {
    files: Vec<String>,
    indices: HashMap<String, u32>,
    rows: Vec<Row>,
}

impl Lines {
    pub fn new(input: &str) -> Self {
        Self {
            files: vec![input.to_owned()],
            indices: HashMap::from_iter([(input.to_owned(), 0)]),
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, code: usize, file: &str, line: u32) {
        // Code from one file usually follows more code from that file.
        let last = self.rows.last().map_or(0, |row| row.file);
        let file = if self.files[last as usize] == file {
            last
        } else if let Some(&index) = self.indices.get(file) {
            index
        } else {
            let index = self.files.len() as u32;
            self.files.push(file.to_owned());
            self.indices.insert(file.to_owned(), index);
            index
        };
        self.rows.push(Row { code, file, line });
    }

    /// Without directives a position is an offset in the source file.
    pub fn from_source(input: &str, src: &[u8], rows: &[(usize, u32)]) -> Self {
        let mut lines = Self::new(input);
        let ends = (0..src.len() as u32).filter(|&i| src[i as usize] == b'\n');
        let ends: Vec<u32> = ends.collect();
        for &(code, pos) in rows {
            let line = ends.partition_point(|&end| end < pos) as u32 + 1;
            lines.push(code, input, line);
        }
        lines
    }
}

/// What a relocation in a debug section refers to.
#[derive(Clone, Copy)]
pub enum Target {
    Abbrev,
    Line,
    Code,
}

pub struct Section {
    pub bytes: Vec<u8>,
    /// Offset of the field, its target and the offset within that. Code
    /// addresses take 8 bytes and section offsets 4.
    pub relocations: Vec<(usize, Target, usize)>,
}

pub struct Sections {
    pub abbrev: Vec<u8>,
    pub info: Section,
    pub line: Section,
}

// Abbreviation codes, in the order of the table below.
const UNIT: u8 = 1;
const EXTERNAL: u8 = 2;
const INTERNAL: u8 = 3;

const TAG_COMPILE_UNIT: u8 = 0x11;
const TAG_SUBPROGRAM: u8 = 0x2e;

const AT_NAME: u8 = 0x03;
const AT_STMT_LIST: u8 = 0x10;
const AT_LOW_PC: u8 = 0x11;
const AT_HIGH_PC: u8 = 0x12;
const AT_LANGUAGE: u8 = 0x13;
const AT_COMP_DIR: u8 = 0x1b;
const AT_PRODUCER: u8 = 0x25;
const AT_DECL_FILE: u8 = 0x3a;
const AT_DECL_LINE: u8 = 0x3b;
const AT_EXTERNAL: u8 = 0x3f;

const FORM_ADDR: u8 = 0x01;
const FORM_DATA4: u8 = 0x06;
const FORM_STRING: u8 = 0x08;
const FORM_DATA1: u8 = 0x0b;
const FORM_UDATA: u8 = 0x0f;
const FORM_SEC_OFFSET: u8 = 0x17;
const FORM_FLAG_PRESENT: u8 = 0x19;

const LANG_C11: u8 = 0x1d;

fn abbreviations() -> Vec<u8> {
    let unit = [
        AT_PRODUCER,
        FORM_STRING,
        AT_LANGUAGE,
        FORM_DATA1,
        AT_NAME,
        FORM_STRING,
        AT_COMP_DIR,
        FORM_STRING,
        AT_STMT_LIST,
        FORM_SEC_OFFSET,
    ];
    let range = [AT_LOW_PC, FORM_ADDR, AT_HIGH_PC, FORM_DATA4];
    let function = [
        AT_NAME,
        FORM_STRING,
        AT_DECL_FILE,
        FORM_UDATA,
        AT_DECL_LINE,
        FORM_UDATA,
    ];
    let external = [AT_EXTERNAL, FORM_FLAG_PRESENT];
    let mut out = Vec::new();
    for (code, tag, children, attributes) in [
        (UNIT, TAG_COMPILE_UNIT, 1, [&unit[..], &range, &[]]),
        (EXTERNAL, TAG_SUBPROGRAM, 0, [&function, &range, &external]),
        (INTERNAL, TAG_SUBPROGRAM, 0, [&function, &range, &[]]),
    ] {
        out.extend([code, tag, children]);
        attributes.iter().for_each(|list| out.extend(*list));
        out.extend([0, 0]);
    }
    out.push(0);
    out
}

fn uleb(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn sleb(out: &mut Vec<u8>, mut value: i64) {
    while !(-0x40..0x40).contains(&value) {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8 & 0x7f);
}

fn string(out: &mut Vec<u8>, text: &str) {
    out.extend(text.as_bytes());
    out.push(0);
}

// Both section formats start with a length that does not count itself.
fn finish_length(out: &mut [u8], at: usize) {
    let len = (out.len() - at - 4) as u32;
    out[at..at + 4].copy_from_slice(&len.to_le_bytes());
}

impl Section {
    fn reference(&mut self, target: Target, offset: usize) {
        self.relocations.push((self.bytes.len(), target, offset));
        let size = if matches!(target, Target::Code) { 8 } else { 4 };
        self.bytes.resize(self.bytes.len() + size, 0);
    }
}

/// Describe at least one of `functions`, whose names are at the same index in `names`.
/// `internal` holds the indices of those with internal linkage.
pub fn sections(
    lines: &Lines,
    functions: &[Option<Range<usize>>],
    names: &[&str],
    internal: &HashSet<usize>,
    code_len: usize,
) -> Sections {
    let dir = std::env::current_dir().unwrap_or_default();
    let dir = dir.to_string_lossy();
    Sections {
        abbrev: abbreviations(),
        info: info(lines, functions, names, internal, code_len, &dir),
        line: line_program(lines, code_len, &dir),
    }
}

fn info(
    lines: &Lines,
    functions: &[Option<Range<usize>>],
    names: &[&str],
    internal: &HashSet<usize>,
    code_len: usize,
    dir: &str,
) -> Section {
    let mut out = Section {
        bytes: vec![0; 4],
        relocations: Vec::new(),
    };
    // DWARF 5, a full compile unit, 8-byte addresses.
    out.bytes.extend([5, 0, 1, 8]);
    out.reference(Target::Abbrev, 0);
    out.bytes.push(UNIT);
    string(&mut out.bytes, concat!("kqcc ", env!("CARGO_PKG_VERSION")));
    out.bytes.push(LANG_C11);
    string(&mut out.bytes, &lines.files[0]);
    string(&mut out.bytes, dir);
    out.reference(Target::Line, 0);
    out.reference(Target::Code, 0);
    out.bytes.extend((code_len as u32).to_le_bytes());
    for (i, range) in functions.iter().enumerate() {
        let Some(range) = range else { continue };
        let row = lines.rows.partition_point(|row| row.code < range.start);
        let row = &lines.rows[row];
        out.bytes.push(if internal.contains(&i) {
            INTERNAL
        } else {
            EXTERNAL
        });
        string(&mut out.bytes, names[i]);
        uleb(&mut out.bytes, row.file.into());
        uleb(&mut out.bytes, row.line.into());
        out.reference(Target::Code, range.start);
        out.bytes.extend((range.len() as u32).to_le_bytes());
    }
    out.bytes.push(0);
    finish_length(&mut out.bytes, 0);
    out
}

// A special opcode advances the line by LINE_BASE up to LINE_BASE +
// LINE_RANGE - 1 and the address by a small amount, in one byte.
const LINE_BASE: i64 = -5;
const LINE_RANGE: i64 = 14;
const OPCODE_BASE: u8 = 13;
// Leaves room for every line advance.
const MAX_ADVANCE: i64 = (255 - OPCODE_BASE as i64 - LINE_RANGE + 1) / LINE_RANGE;

const LNS_ADVANCE_PC: u8 = 2;
const LNS_ADVANCE_LINE: u8 = 3;
const LNS_SET_FILE: u8 = 4;
const LNE_END_SEQUENCE: u8 = 1;
const LNE_SET_ADDRESS: u8 = 2;

fn line_program(lines: &Lines, code_len: usize, dir: &str) -> Section {
    let mut out = Section {
        bytes: vec![0; 4],
        relocations: Vec::new(),
    };
    let bytes = &mut out.bytes;
    bytes.extend([5, 0, 8, 0]); // DWARF 5, 8-byte addresses, no segments
    let header = bytes.len();
    bytes.extend([0; 4]);
    // One-byte instruction units, no VLIW, every row starts a statement.
    bytes.extend([1, 1, 1, LINE_BASE as u8, LINE_RANGE as u8, OPCODE_BASE]);
    bytes.extend([0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1]); // operand counts
    // One directory, given by its path.
    bytes.extend([1, 1, FORM_STRING, 1]);
    string(bytes, dir);
    // Files have a path and the directory that it is relative to.
    bytes.extend([2, 1, FORM_STRING, 2, FORM_UDATA]);
    uleb(bytes, lines.files.len() as u64);
    for file in &lines.files {
        string(bytes, file);
        bytes.push(0);
    }
    finish_length(bytes, header);

    bytes.extend([0, 9, LNE_SET_ADDRESS]);
    out.reference(Target::Code, 0);
    let bytes = &mut out.bytes;
    // The initial file is 1, but binutils takes it for 0. Always set it.
    let (mut code, mut file, mut line) = (0, u32::MAX, 1);
    for row in &lines.rows {
        if row.file != file {
            bytes.push(LNS_SET_FILE);
            uleb(bytes, row.file.into());
            file = row.file;
        }
        let mut down = i64::from(row.line) - line;
        let mut on = (row.code - code) as i64;
        if !(LINE_BASE..LINE_BASE + LINE_RANGE).contains(&down) {
            bytes.push(LNS_ADVANCE_LINE);
            sleb(bytes, down);
            down = 0;
        }
        if on > MAX_ADVANCE {
            bytes.push(LNS_ADVANCE_PC);
            uleb(bytes, on as u64);
            on = 0;
        }
        bytes.push((down - LINE_BASE + LINE_RANGE * on) as u8 + OPCODE_BASE);
        (code, line) = (row.code, i64::from(row.line));
    }
    bytes.push(LNS_ADVANCE_PC);
    uleb(bytes, (code_len - code) as u64);
    bytes.extend([0, 1, LNE_END_SEQUENCE]);
    finish_length(&mut out.bytes, 0);
    out
}

#[test]
fn leb128_numbers_keep_their_sign() {
    for (value, want) in [
        (0i64, &[0][..]),
        (63, &[63]),
        (64, &[0xc0, 0]),
        (-64, &[0x40]),
        (-65, &[0xbf, 0x7f]),
        (1000, &[0xe8, 7]),
    ] {
        let mut out = Vec::new();
        sleb(&mut out, value);
        assert_eq!(out, want, "{value}");
    }
    let mut out = Vec::new();
    uleb(&mut out, 624_485);
    assert_eq!(out, [0xe5, 0x8e, 0x26]);
}
