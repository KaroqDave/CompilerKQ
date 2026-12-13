//! Writes a statically linked ELF executable for x86-64 Linux.
//!
//! The file is the ELF header, two program headers and the code, all mapped
//! as one read-and-execute segment. There are no sections: the kernel does not
//! need them to run the program.

/// Address the file is mapped at. The usual base for non-PIE x86-64 programs.
const BASE_ADDR: u64 = 0x40_0000;
const PAGE_SIZE: u64 = 0x1000;

const EHDR_SIZE: u16 = 64;
const PHDR_SIZE: u16 = 56;
const PHDR_COUNT: u16 = 2;

const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;

/// Returns the bytes of an executable that runs `code`, starting at offset
/// `entry` in it.
pub fn executable(code: &[u8], entry: usize) -> Vec<u8> {
    let code_offset = u64::from(EHDR_SIZE + PHDR_SIZE * PHDR_COUNT);
    let file_size = code_offset + code.len() as u64;

    let mut out = Vec::with_capacity(file_size as usize);

    // ELF header
    out.extend(b"\x7FELF");
    out.extend([2, 1, 1, 0]); // 64-bit, little-endian, ELF version 1, System V ABI
    out.extend([0; 8]);
    out.extend(ET_EXEC.to_le_bytes());
    out.extend(EM_X86_64.to_le_bytes());
    out.extend(1u32.to_le_bytes()); // e_version
    out.extend((BASE_ADDR + code_offset + entry as u64).to_le_bytes()); // e_entry
    out.extend(u64::from(EHDR_SIZE).to_le_bytes()); // e_phoff
    out.extend(0u64.to_le_bytes()); // e_shoff
    out.extend(0u32.to_le_bytes()); // e_flags
    out.extend(EHDR_SIZE.to_le_bytes());
    out.extend(PHDR_SIZE.to_le_bytes());
    out.extend(PHDR_COUNT.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // e_shentsize
    out.extend(0u16.to_le_bytes()); // e_shnum
    out.extend(0u16.to_le_bytes()); // e_shstrndx
    debug_assert_eq!(out.len(), usize::from(EHDR_SIZE));

    // The whole file, headers included, loaded read-and-execute.
    program_header(
        &mut out,
        PT_LOAD,
        PF_R | PF_X,
        BASE_ADDR,
        file_size,
        PAGE_SIZE,
    );
    // Without this header the kernel makes the stack executable.
    program_header(&mut out, PT_GNU_STACK, PF_R | PF_W, 0, 0, 16);
    debug_assert_eq!(out.len() as u64, code_offset);

    out.extend(code);
    out
}

fn program_header(out: &mut Vec<u8>, kind: u32, flags: u32, addr: u64, size: u64, align: u64) {
    out.extend(kind.to_le_bytes());
    out.extend(flags.to_le_bytes());
    out.extend(0u64.to_le_bytes()); // p_offset
    out.extend(addr.to_le_bytes()); // p_vaddr
    out.extend(addr.to_le_bytes()); // p_paddr
    out.extend(size.to_le_bytes()); // p_filesz
    out.extend(size.to_le_bytes()); // p_memsz
    out.extend(align.to_le_bytes());
}
