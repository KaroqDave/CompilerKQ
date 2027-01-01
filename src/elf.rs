//! Writes static and dynamically linked ELF executables for x86-64 Linux.
//!
//! Headers and code share a read-and-execute segment. If the program has
//! static data, a second segment maps it writable on separate pages. There
//! are no sections: the kernel does not need them to run the program. The
//! linker adds them to what it writes, for tools.

use crate::ast::DataRef;
use crate::codegen::Image;
use crate::diag::Error;

/// Address the file is mapped at. The usual base for non-PIE x86-64 programs.
pub const BASE_ADDR: u64 = 0x40_0000;
pub const PAGE_SIZE: u64 = 0x1000;

const EHDR_SIZE: u16 = 64;
const PHDR_SIZE: u16 = 56;

const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;

pub fn executable(image: Image, symbols: &[DataRef]) -> Result<Vec<u8>, Error> {
    let Image {
        code,
        entry,
        data,
        addresses,
        functions,
    } = image;
    let has_data = !data.bytes.is_empty() || data.bss != 0;
    let phdr_count = if has_data { 3 } else { 2 };
    let code_offset = u64::from(EHDR_SIZE + PHDR_SIZE * phdr_count);
    let code_end = code_offset + code.len() as u64;
    let data_offset = if has_data {
        code_end.next_multiple_of(PAGE_SIZE)
    } else {
        code_end
    };
    let initialized = data.bytes.len() as u64;
    // The parser aligns each object relative to its own area. The zeroed
    // area must itself preserve array alignment, even after a string.
    let bss_offset = if data.bss == 0 {
        initialized
    } else {
        initialized.next_multiple_of(data.align.max(16).into())
    };
    let mut out = Vec::new();
    header(&mut out, BASE_ADDR + code_offset + entry as u64, phdr_count);
    program_header(
        &mut out,
        PT_LOAD,
        PF_R | PF_X,
        0,
        code_end,
        code_end,
        PAGE_SIZE,
    );
    if has_data {
        // Linux zero-fills the excess of p_memsz over p_filesz, including
        // the padding before BSS, without backing it with bytes in the file.
        program_header(
            &mut out,
            PT_LOAD,
            PF_R | PF_W,
            data_offset,
            initialized,
            bss_offset + u64::from(data.bss),
            PAGE_SIZE,
        );
    }
    program_header(&mut out, PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, 16);
    debug_assert_eq!(out.len() as u64, code_offset);

    let mut out = crate::object::prepend(out, code, (data_offset + initialized) as usize);
    out.resize(data_offset as usize, 0);
    out.extend_from_slice(&data.bytes);
    let address = |target| {
        let target = match target {
            DataRef::Symbol(i) => symbols[i as usize],
            other => other,
        };
        BASE_ADDR
            + match target {
                DataRef::Bytes(offset) => data_offset + u64::from(offset),
                DataRef::Zero(offset) => data_offset + bss_offset + u64::from(offset),
                DataRef::Function(id) => {
                    code_offset
                        + functions[id.0 as usize]
                            .as_ref()
                            .expect("defined function")
                            .start as u64
                }
                _ => unreachable!("these references require linking"),
            }
    };
    for (at, target) in addresses {
        let start = code_offset as usize + at;
        out[start..start + 8].copy_from_slice(&address(target).to_le_bytes());
    }
    for (at, target, addend) in data.pointers {
        let start = data_offset as usize + at as usize;
        let value = address(target)
            .checked_add_signed(addend)
            .ok_or_else(|| Error::global("global pointer initializer is out of range"))?;
        out[start..start + 8].copy_from_slice(&value.to_le_bytes());
    }
    Ok(out)
}

fn header(out: &mut Vec<u8>, entry: u64, phdr_count: u16) {
    // ELF header
    out.extend(b"\x7FELF");
    out.extend([2, 1, 1, 0]); // 64-bit, little-endian, ELF version 1, System V ABI
    out.extend([0; 8]);
    out.extend(ET_EXEC.to_le_bytes());
    out.extend(EM_X86_64.to_le_bytes());
    out.extend(1u32.to_le_bytes()); // e_version
    out.extend(entry.to_le_bytes()); // e_entry
    out.extend(u64::from(EHDR_SIZE).to_le_bytes()); // e_phoff
    out.extend(0u64.to_le_bytes()); // e_shoff
    out.extend(0u32.to_le_bytes()); // e_flags
    out.extend(EHDR_SIZE.to_le_bytes());
    out.extend(PHDR_SIZE.to_le_bytes());
    out.extend(phdr_count.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // e_shentsize
    out.extend(0u16.to_le_bytes()); // e_shnum
    out.extend(0u16.to_le_bytes()); // e_shstrndx
    debug_assert_eq!(out.len(), usize::from(EHDR_SIZE));
}

fn program_header(
    out: &mut Vec<u8>,
    kind: u32,
    flags: u32,
    offset: u64,
    file_size: u64,
    memory_size: u64,
    align: u64,
) {
    let addr = if kind != PT_GNU_STACK {
        BASE_ADDR + offset
    } else {
        0
    };
    out.extend(kind.to_le_bytes());
    out.extend(flags.to_le_bytes());
    out.extend(offset.to_le_bytes()); // p_offset
    out.extend(addr.to_le_bytes()); // p_vaddr
    out.extend(addr.to_le_bytes()); // p_paddr
    out.extend(file_size.to_le_bytes()); // p_filesz
    out.extend(memory_size.to_le_bytes()); // p_memsz
    out.extend(align.to_le_bytes());
}

/// Linked objects may require page alignment. The first page also leaves
/// space for the interpreter name and program headers in hosted executables.
pub const CODE_ADDR: u64 = BASE_ADDR + PAGE_SIZE;
pub const INTERPRETER: &[u8] = b"/lib64/ld-linux-x86-64.so.2\0";
/// The interpreter's name follows up to seven program headers, or eight with
/// the index for unwinding.
pub fn interpreter_at(unwind: bool) -> usize {
    EHDR_SIZE as usize + (7 + usize::from(unwind)) * PHDR_SIZE as usize
}

pub fn linked(
    code: &[u8],
    data: &[u8],
    bss: usize,
    entry: u64,
    dynamic: Option<std::ops::Range<usize>>,
    // The offset, size and alignment of the thread-local image in data.
    thread: Option<[u64; 3]>,
    unwind: Option<std::ops::Range<usize>>,
) -> Vec<u8> {
    const PT_GNU_EH_FRAME: u32 = 0x6474_E550;
    const PT_TLS: u32 = 7;
    const PT_DYNAMIC: u32 = 2;
    const PT_INTERP: u32 = 3;
    const PT_PHDR: u32 = 6;
    let code_end = PAGE_SIZE + code.len() as u64;
    let offset = code_end.next_multiple_of(PAGE_SIZE);
    let len = data.len() as u64;
    let writable = len != 0 || bss != 0;
    let count = 2
        + u16::from(writable)
        + u16::from(thread.is_some())
        + u16::from(unwind.is_some())
        + if dynamic.is_some() { 3 } else { 0 };
    let interpreter = interpreter_at(unwind.is_some());
    let mut out = Vec::with_capacity((offset + len) as usize);
    header(&mut out, entry, count);
    if dynamic.is_some() {
        let size = u64::from(count * PHDR_SIZE);
        let start = u64::from(EHDR_SIZE);
        program_header(&mut out, PT_PHDR, PF_R, start, size, size, 8);
        let n = INTERPRETER.len() as u64;
        let at = interpreter as u64;
        program_header(&mut out, PT_INTERP, PF_R, at, n, n, 1);
    }
    program_header(
        &mut out,
        PT_LOAD,
        PF_R | PF_X,
        0,
        code_end,
        code_end,
        PAGE_SIZE,
    );
    if writable {
        let mem = if bss == 0 {
            len
        } else {
            len.next_multiple_of(PAGE_SIZE) + bss as u64
        };
        program_header(&mut out, PT_LOAD, PF_R | PF_W, offset, len, mem, PAGE_SIZE);
    }
    if let Some(range) = &dynamic {
        let size = range.len() as u64;
        program_header(
            &mut out,
            PT_DYNAMIC,
            PF_R | PF_W,
            offset + range.start as u64,
            size,
            size,
            8,
        );
    }
    if let Some([start, size, align]) = thread {
        program_header(&mut out, PT_TLS, PF_R, offset + start, size, size, align);
    }
    if let Some(range) = unwind {
        let (at, size) = (offset + range.start as u64, range.len() as u64);
        program_header(&mut out, PT_GNU_EH_FRAME, PF_R, at, size, size, 4);
    }
    program_header(&mut out, PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, 16);
    if dynamic.is_some() {
        debug_assert!(out.len() <= interpreter);
        out.resize(interpreter, 0);
        out.extend(INTERPRETER);
    }
    out.resize(PAGE_SIZE as usize, 0);
    out.extend(code);
    if writable {
        out.resize(offset as usize, 0);
        out.extend(data);
    }
    out
}
