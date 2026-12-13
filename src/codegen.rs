//! Emits x86-64 machine code straight from the syntax tree.

use std::collections::HashMap;

use crate::diag::Error;
use crate::parser::{Expr, Program, Stmt};

/// Machine code for a whole program, ready to be wrapped in an executable.
pub struct Image {
    pub code: Vec<u8>,
    /// Offset in `code` where execution starts.
    pub entry: usize,
}

/// Linux system call number of `exit_group`.
const SYS_EXIT_GROUP: u32 = 231;

pub fn generate(prog: &Program) -> Result<Image, Error> {
    let mut asm = Asm::default();

    // The kernel jumps here. Call main and exit with its return value.
    let entry = asm.code.len();
    asm.xor_ebp_ebp(); // marks the outermost stack frame, as the ABI asks
    asm.call("main");
    asm.mov_edi_eax();
    asm.mov_eax_imm32(SYS_EXIT_GROUP);
    asm.syscall();

    let mut offsets: HashMap<&str, usize> = HashMap::new();
    for func in &prog.funcs {
        if offsets.insert(func.name, asm.code.len()).is_some() {
            return Err(Error::at(
                func.name_pos,
                format!("redefinition of '{}'", func.name),
            ));
        }

        for stmt in &func.body {
            match stmt {
                Stmt::Return(Expr::Int(value)) => {
                    // Everything is an int for now, so the value is cut to 32 bits.
                    asm.mov_eax_imm32(*value as u32);
                    asm.ret();
                }
            }
        }

        if !matches!(func.body.last(), Some(Stmt::Return(_))) {
            // Running off the end of main returns 0 (C11 5.1.2.2.3). For any
            // other function the caller may not use the value.
            if func.name == "main" {
                asm.mov_eax_imm32(0);
            }
            asm.ret();
        }
    }

    for call in &asm.calls {
        let Some(&target) = offsets.get(call.target) else {
            return Err(Error::global(format!(
                "no '{}' function defined",
                call.target
            )));
        };
        // The displacement counts from the end of the 4-byte field.
        let rel = target as i64 - (call.at as i64 + 4);
        let rel = i32::try_from(rel).expect("code is smaller than 2 GiB");
        asm.code[call.at..call.at + 4].copy_from_slice(&rel.to_le_bytes());
    }

    Ok(Image {
        code: asm.code,
        entry,
    })
}

/// A `call` whose target address is filled in once every function has an offset.
struct PendingCall {
    /// Offset in the code of the 4-byte displacement.
    at: usize,
    target: &'static str,
}

#[derive(Default)]
struct Asm {
    code: Vec<u8>,
    calls: Vec<PendingCall>,
}

impl Asm {
    fn mov_eax_imm32(&mut self, value: u32) {
        self.code.push(0xB8);
        self.code.extend(value.to_le_bytes());
    }

    fn mov_edi_eax(&mut self) {
        self.code.extend([0x89, 0xC7]);
    }

    fn xor_ebp_ebp(&mut self) {
        self.code.extend([0x31, 0xED]);
    }

    fn call(&mut self, target: &'static str) {
        self.code.push(0xE8);
        self.calls.push(PendingCall {
            at: self.code.len(),
            target,
        });
        self.code.extend([0; 4]);
    }

    fn ret(&mut self) {
        self.code.push(0xC3);
    }

    fn syscall(&mut self) {
        self.code.extend([0x0F, 0x05]);
    }
}
