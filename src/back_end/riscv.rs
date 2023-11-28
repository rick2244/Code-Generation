//! The 64-bit RISCV (RV64G) backend.
//!
//! The backend consists of 3 phases.  In each phase, the code for each function
//! is represented as:
//!
//! 1. An infinite-register, control flow graph representation that is similar
//!    to `middle_end::lir`.  One big difference is in how the terminal
//!    instructions are handled: they are translated into a sequence of regular
//!    backend instructions (mainly because instructions like
//!    `middle_end::lir::CallDirect` need to be represented as multiple
//!    instructions in the backend to implement the relevant calling convention).
//!    This design is deliberately chosen to allow translating analysis results
//!    from the LIR when doing register allocation.
//!
//!    See the [code_gen] module for how this representation is generated.
//! 2. A finite-register, CFG representation. See the [reg_alloc] module for how
//!    this representation is generated.
//! 3. A linear sequence-of-instructions representation. See the [asm_out]
//!    module for how this representation is generated.
//!
//! Representations 1 and 2 are implemented by having the backend representation
//! parametric over the register type (the [Register] type parameter in
//! [Program]).
//!
//! Generation of representation 1 deals with:
//!
//! - Instruction selection.
//! - Mapping address-taken variables to the stack.
//! - Codifying the calling convention.
//!
//! Also, this phase assumes that the input LIR is *not in SSA form* (it does
//! not handle the phi instructions).
//!
//! Translation of representation 1 to representation 2 deals with register
//! allocation.  This phase also emits additional load/store instructions
//! and adjusts the used stack space.
//!
//! Translation to representation 3 simply walks the basic block graph and emits
//! a linear sequence of instructions.
//!
//! # Design decisions
//!
//! We use RV64G ABI (called *risc-v* or *riscv* henceforth), so the rest of the
//! documentation focuses on what this ABI looks like.  This ABI is used by
//! Linux on contemporary 64-bit RISC-V CPUs, and by the RISC-V proxy kernel.
//!
//! See <https://riscv.org/wp-content/uploads/2015/01/riscv-calling.pdf> for the
//! ABI specification.
//!
//! Because all our primitives are 64-bits, the ABI is simpler for CFlat
//! programs (we don't need to deal with words < 8 Bytes).
//!
//! # Call stack frame
//!
//! In risc-v, the stack grows down (from higher memory addresses to lower memory
//! addresses).  Also, the stack is always 2-word-aligned.  This means that each
//! stack frame begins at a 128-bit (16-Byte) aligned memory location.
//!
//! Suppose our `main` function calls a function `foo` which calls another
//! function `bar`.  The stack frames look like the following:
//!
//! ```txt
//!
//!   +------+
//!   | main |
//!   +------+
//!   | foo  |
//!   +------+
//!   | bar  |
//!   +------+
//! ```
//!
//! Here, the frame of `main` is at a higher memory address than the frame of
//! `foo`.  If we zoom into a single function's frame, we see how it interacts
//! with the function that called it (the caller):
//!
//! ```txt
//!
//!   High memory addresses
//!
//!   +-------------------------+
//!   | Previous stack frame    |
//!   | (belongs to the caller) |
//!   |       ...               |
//!   +-------------------------+
//!   | Caller-saved registers  |
//!   +-------------------------+
//!   | Argument data           |
//!   +-------------------------+
//!   | Return address          |
//!   +-------------------------+
//!   | Saved frame pointer     | <- Current Frame Pointer (fp)
//!   +-------------------------+
//!   | Local variables         |
//!   +-------------------------+
//!   | Callee-saved registers  |
//!   +-------------------------+ <- Stack Pointer (sp)
//!
//!   Low memory addresses
//! ```
//!
//! - The current stack frame is between what fp and sp point to.
//!
//! - The caller saves registers designated as caller-saved, and puts some of
//!   the arguments on the stack before making the call (see the calling
//!   convention below).
//!
//! - *NOTE:* `fp` and `s0` correspond to the same physical register, so our
//! compiler never uses s0 to simplify reasoning about register allocation.
//!
//! # Calling convention
//!
//! The calling convention here is a simplified version of the full calling
//! convention.  Specifically, we do not handle passing floating point values.
//!
//! 1. The caller saves caller-saved registers (by pushing them to the stack).
//! 2. The caller places the argument values to the registers and the stack (see
//!    argument handling below).
//! 3. The caller also saves the return address to the stack, and adjusts the
//!    stack pointer.
//!    - At this point, the stack pointer points to the return address.
//! 3. The caller executes the `jal` or `jalr` instruction, which saves the
//!    return address to the given register and jumps to the callee.
//! 4. The callee creates a new stack frame
//!    - This is done by saving the caller's frame pointer, then moving the
//!      stack pointer to the frame pointer.
//!    - After this point, the frame pointer should point to the saved frame
//!      pointer.
//! 5. The callee reserves the stack space for locals & saved registers.
//! 6. The callee saves callee-saved registers (except the frame pointer and the
//!    stack pointer).
//!    - This is done by the register allocator.
//! 7. The callee code is executed, then callee puts the return value to a0 (or
//!    a1:a0, see below).
//! 8. The callee restores callee-saved registers (first general-purpose
//!    registers, then the frame pointer and the stack pointer).
//!    - This is done by the register allocator.
//! 9. The callee jumps back to the caller by jumping to the saved return
//!    address.
//! 10. The caller frees the space allocated for arguments (this is done by
//!    updating the stack pointer).
//! 11. The caller restores caller-saved registers.
//! 12. The caller puts the return value to the lhs of the call instruction.
//!
//! ## Argument-passing
//!
//! The first 8 arguments are passed via registers (see argument registers
//! below), remaining arguments are pushed to the stack right-to-left (so, 9th
//! argument is next to the return address on the stack).
//!
//! ### First 8 arguments
//!
//! These arguments are passed by value if they fit in a register (the argument
//! is 1 word large), otherwise they are passed by reference and the argument
//! register points to the location of the argument.  So, for each of the first
//! 6 arguments, the caller goes through the following procedure:
//!
//! - If the argument fits in a register, the caller puts it in the argument
//!   register.
//! - If the argument does not fit in a register, the caller allocates space for
//!   it on the stack, copies the argument value to the stack, and saves the
//!   location of the argument on the argument register.
//!
//! ## Return value passing
//!
//! The return value is passed in different ways, similar to the first 6
//! arguments:
//!
//! 1. If the size of the return value is 1 word, then it is passed through a0
//!    (the callee puts it into a0).
//! 2. If the size of the return value is 2 words, then it is passed through
//!    a1:a0.  The callee puts the first word to a1 and the second word to
//!    a0.
//! 3. If the size of the return value is > 2 words, then it is returned by
//!    reference:
//!    - The caller allocates the stack space for the return value on the stack.
//!    - The caller then passes a pointer to the location of the return value as
//!      the first argument.  So, calling `foo(bar, baz)` actually looks like
//!      calling `foo(<RETURN VALUE POINTER>, bar, baz)` if `foo`'s return value
//!      is larger than 2 words.
//!
//! # Registers
//!
//! ## Caller-saved registers
//!
//! These registers need to be saved by the caller before executing the `call`
//! instruction (if they are used by the caller).
//!
//! - ra (return address), t0--t7 (temporary registers), a0--a7 (argument
//! registers).
//!
//! ## Callee-saved registers
//!
//! These registers need to be saved by the callee at function entry if they are
//! used by the callee.
//!
//! - fp (a.k.a. s0) and sp are the frame pointer and the stack pointer
//!   respectively.
//! - s1--s11 are general-purpose callee-saved registers.  They are used only by
//!   non-trivial register allocators.
//!
//! ## Reservation of temporary registers
//!
//! - code_gen is permitted to use t0--t3 as long as their use don't span calls
//!   (and, ideally LIR instructions).
//! - t4 and t5 are reserved for register allocation.
//! - t6 is reserved for asm_out.
#![allow(dead_code)]

/*

Design decisions specific to this implementation.

## Struct layout

 - Struct fields are ordered by name (this makes translating from LIR easy).

 - $alloc allocates everything on the heap.

## Array headers

Each array has a preceding header word that contains information to ensure
memory safety.  Originally, this word had extra data for garbage collection, but
we aren't using it this semester.  So, it stores only the length of the array
for us.  The header word is the word right before the first element of the
array. The array pointer always points to the beginning of the first element of
the array.  The array header word contains:
  - Number of elements in the array.

This encoding of array headers has the following limitations:
 - An array can have at most 2^64 - 1 elements.

The header word looks like the following:

```

Bit: 64                   0
     +--------------------+
     | Number of elements |
     +--------------------+
     msb                lsb

```

### Example

Consider the struct:

```
struct foo {
  f1: int
  f2: &int
  f3: &int
}
```

Suppose we have an array `arr` of 10 `foo`s. Then, the header word is
`0xA` (because 10 = `0xA` in hexadecimal).

The array layout is like so:

```

 lower address +----------------------+
      |        | header = 0xA         |
      |        +----------------------+
      |        | arr[0].f1            | <- arr
      |        +----------------------+
      |        | arr[0].f2            |
      |        +----------------------+
      |        | arr[0].f3            |
      |        +----------------------+
      |        | arr[1].f1            |
      |        +----------------------+
      |        | arr[1].f2            |
      |        +----------------------+
      |        | arr[1].f3            |
      |        +----------------------+
      |        | ...                  |
      |        +----------------------+
      |        | arr[9].f1            |
      |        +----------------------+
      |        | arr[9].f2            |
      |        +----------------------+
      v        | arr[9].f3            |
higher address +----------------------+

```

*/

use std::collections::{BTreeMap as Map, BTreeSet as Set};

use crate::middle_end::lir;
use derive_more::Display;
use lir::{BbId, FuncId, VarId};

use InfiniteRegister::Physical;
use Location::*;
use Memory::*;

// mod asm_out;
mod asm_out;
mod code_gen;
mod reg_alloc;
mod validate;

#[cfg(test)]
mod tests;

pub use crate::commons::*;
pub use asm_out::*;
pub use code_gen::*;
pub use reg_alloc::*;

/// Marker trait for register types.
pub trait Register: Copy + std::fmt::Display {
    /// The zero register
    fn zero() -> Self;
    /// The return address register
    fn ra() -> Self;
}

/// Registers for the infinite-register RISC-V machine.
///
/// Although the [Physical] case encompasses all physical registers, s1--s11
/// should not be used by it.  They are reserved for the register allocator.
#[derive(Clone, Copy, Debug, Display, Eq, Hash, PartialEq, PartialOrd, Ord)]
pub enum InfiniteRegister {
    /// A general-purpose virtual register
    #[display(fmt = "virtual{}", _0)]
    Virtual(u32),
    /// Named registers that are used for division, calling convention, stack
    /// manipulation, etc.
    #[display(fmt = "{}", _0)]
    Physical(PhysicalRegister),
}

impl Register for InfiniteRegister {
    fn zero() -> Self {
        InfiniteRegister::Physical(PhysicalRegister::Zero)
    }
    fn ra() -> Self {
        InfiniteRegister::Physical(PhysicalRegister::Ra)
    }
}

// Argument registers used in the RISC-V ABI
static ARG_REGISTERS: [InfiniteRegister; 8] = {
    use PhysicalRegister::*;
    [
        Physical(A0),
        Physical(A1),
        Physical(A2),
        Physical(A3),
        Physical(A4),
        Physical(A5),
        Physical(A6),
        Physical(A7),
    ]
};

/// Registers for the actual risc-v machine, in the order in the register file.
#[derive(Clone, Copy, Debug, Display, Eq, Hash, PartialEq, PartialOrd, Ord)]
pub enum PhysicalRegister {
    #[display(fmt = "zero")]
    Zero,
    #[display(fmt = "ra")]
    Ra,
    #[display(fmt = "sp")]
    Sp,
    #[display(fmt = "gp")]
    Gp,
    #[display(fmt = "tp")]
    Tp,
    #[display(fmt = "t0")]
    T0,
    #[display(fmt = "t1")]
    T1,
    #[display(fmt = "t2")]
    T2,
    #[display(fmt = "fp")]
    Fp,
    #[display(fmt = "s1")]
    S1,
    #[display(fmt = "a0")]
    A0,
    #[display(fmt = "a1")]
    A1,
    #[display(fmt = "a2")]
    A2,
    #[display(fmt = "a3")]
    A3,
    #[display(fmt = "a4")]
    A4,
    #[display(fmt = "a5")]
    A5,
    #[display(fmt = "a6")]
    A6,
    #[display(fmt = "a7")]
    A7,
    #[display(fmt = "s2")]
    S2,
    #[display(fmt = "s3")]
    S3,
    #[display(fmt = "s4")]
    S4,
    #[display(fmt = "s5")]
    S5,
    #[display(fmt = "s6")]
    S6,
    #[display(fmt = "s7")]
    S7,
    #[display(fmt = "s8")]
    S8,
    #[display(fmt = "s9")]
    S9,
    #[display(fmt = "s10")]
    S10,
    #[display(fmt = "s11")]
    S11,
    #[display(fmt = "t3")]
    T3,
    #[display(fmt = "t4")]
    T4,
    #[display(fmt = "t5")]
    T5,
    #[display(fmt = "t6")]
    T6,
}

impl Register for PhysicalRegister {
    fn zero() -> Self {
        PhysicalRegister::Zero
    }
    fn ra() -> Self {
        PhysicalRegister::Ra
    }
}

/// Memory locations that RISC-V instructions can access to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Display)]
enum Memory<R: Register> {
    /// A memory location whose value is in the given register + offset
    #[display(fmt = "{}({})", _1, _0)]
    Mem(R, i32),
    /// A global variable with offset.  Effectively, this address is calculated
    /// via an offset from the PC, but we represent it as if it is an absolute
    /// value we can store to keep the backend simple until final assembly-out
    /// step.
    #[display(fmt = "{}(global#{})", offset, index)]
    Global {
        /// This is an index into the vector globals in [Program].  Using an
        /// index here allows deriving the [Copy] trait.
        index: usize,
        offset: i32,
    },
}

impl<R: Register> Memory<R> {
    /// Return registers that are used to describe this location.
    pub fn used_registers(&self) -> Option<R> {
        match self {
            Mem(r, _offset) => Some(*r),
            Global { .. } => None,
        }
    }

    /// Get a memory location with given offset from this location.
    pub fn offset(&self, offset: i32) -> Memory<R> {
        match *self {
            Mem(r, off) => Mem(r, off + offset),
            Global { index, offset: off } => Global {
                index,
                offset: off + offset,
            },
        }
    }
}
/// Locations (both memory and register) that RISC-V instructions can access to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Location<R: Register> {
    /// A memory location
    MemoryL(Memory<R>),
    Reg(R),
}

impl<R: Register> Location<R> {
    /// Return registers that are used to describe this location.
    pub fn used_registers(&self) -> Option<R> {
        match self {
            MemoryL(m) => m.used_registers(),
            Reg(r) => Some(*r),
        }
    }

    pub fn get_memory(&self) -> Option<&Memory<R>> {
        match self {
            MemoryL(m) => Some(m),
            Reg(_) => None,
        }
    }

    /// Get a memory location with given offset from this location.
    pub fn offset(&self, offset: i32) -> Location<R> {
        MemoryL(self.get_memory().unwrap().offset(offset))
    }
}

// TODO: talk about pseudo instructions

/// A RISC-V instruction that is parametric over the register type.
#[derive(Clone, Eq, PartialEq, Debug)]
enum Instruction<R: Register> {
    La {
        dst: R,
        src: Memory<R>,
    },
    Ld {
        dst: R,
        src: Memory<R>,
    },
    Sd {
        dst: Memory<R>,
        src: R,
    },
    Li {
        dst: R,
        imm: i32,
    },
    /// Basic arithmetic operations between two registers: addition,
    /// subtraction, multiplication, division, and bit operations.  See
    /// [ArithOp] for supported operations.
    Arith {
        op: ArithOp,
        dst: R,
        lhs: R,
        rhs: R,
    },
    /// Basic arithmetic operations between a register and an immediate:
    /// addition, subtraction, multiplication, division, and bit operations.
    /// See [ArithOp] for supported operations.
    ///
    /// These instructions are decomposed to `li` followed by r-type arithmetic
    /// instructions later.
    ArithI {
        op: ArithOp,
        dst: R,
        lhs: R,
        rhs: i32,
    },
    /// Jump to a label (a fixed memory address).  This emits just a `jal`
    /// instruction that stores the instruction pointer and jumps to the target.
    /// The rest of the program is responsible for implementing the correct
    /// function call protocol when using this instruction for calls.
    Jal {
        dst: R,
        target: JumpTarget,
    }, // can also be used for jumps
    /// Jump to an address stored in a memory location.  This emits just a
    /// `jalr` instruction that stores the instruction pointer and jumps to the
    /// target.  The rest of the program is responsible for implementing the
    /// correct function call protocol when using this instruction for calls and
    /// returns.
    Jalr {
        dst: R,
        target: R,
    },
    Branch {
        cond: Condition,
        lhs: R,
        rhs: R,
        target: JumpTarget,
    },
    /// Pseudo-ops seqz, snez, sltz, sgtz, ... :
    /// dst = 1 if lhs cond 0, otherwise dst = 0.
    SCmpZ {
        dst: R,
        lhs: R,
        cond: Condition,
    },
    /// In-line comments in the output for debugging
    Comment(String),
}

impl<R: Register> Instruction<R> {
    /// Return the registers used by this instruction.
    pub fn used_registers(&self) -> Vec<R> {
        use Instruction::*;

        match self {
            La { dst, src } => Some(*dst).into_iter().chain(src.used_registers()).collect(),
            Ld { dst, src } => Some(*dst).into_iter().chain(src.used_registers()).collect(),
            Sd { dst, src } => dst.used_registers().into_iter().chain(Some(*src)).collect(),
            Arith {
                op: _,
                dst,
                lhs,
                rhs,
            } => vec![*dst, *lhs, *rhs],
            ArithI {
                op: _,
                dst,
                lhs,
                rhs: _,
            } => vec![*dst, *lhs],
            Li { dst, .. } => vec![*dst],
            Jalr { target, dst } => vec![*target, *dst],
            Jal { target: _, dst } => vec![*dst],
            Branch {
                cond: _,
                target: _,
                lhs,
                rhs,
            } => vec![*lhs, *rhs],
            SCmpZ { dst, lhs, cond: _ } => vec![*lhs, *dst],
            Comment(_) => vec![],
        }
    }

    /// Create a jump instruction that does not save the return address.
    pub fn jump(target: JumpTarget) -> Instruction<R> {
        Instruction::Jal {
            dst: R::zero(),
            target,
        }
    }

    /// Create a jump instruction that emulates a *direct* call using the ra
    /// register for the return address.
    pub fn call(callee: FuncId) -> Instruction<R> {
        todo!()
    }

    /// Create an instruction that moves values between registers.
    pub fn mov(dst: R, src: R) -> Instruction<R> {
        todo!()
    }

    /// Generate a single load instruction from given location to the given
    /// register.  This should generate a move if the source is also a register.
    fn read(dst: R, src: Location<R>) -> Self {
        todo!()
    }

    /// Generate a single load instruction from given location to the given
    /// register.  This should generate a move if the source is also a register.
    fn write(dst: Location<R>, src: R) -> Self {
        todo!()
    }
}

impl<R: Register> std::fmt::Display for Instruction<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use Instruction::*;

        let target_to_string = |target: &JumpTarget| match target {
            JumpTarget::Local(target) => format!("{target} # local, basic block"),
            JumpTarget::Global(target) => format!("{target} # global, function"),
        };

        match self {
            La { dst, src } => write!(f, "la {dst}, {src}"),
            Ld { dst, src } => write!(f, "ld {dst}, {src}"),
            Sd { dst, src } => write!(f, "sd {src}, {dst}"),
            Li { dst, imm } => write!(f, "li {dst}, {imm}"),
            Arith { op, dst, lhs, rhs } => write!(f, "{op} {dst}, {lhs}, {rhs}"),
            ArithI { op, dst, lhs, rhs } => write!(f, "{op}i {dst}, {lhs}, {rhs}"),
            Jal { dst, target } => write!(f, "jal {dst}, {}", target_to_string(target)),
            Jalr { dst, target } => write!(f, "jalr {dst}, {target}"),
            Branch {
                cond,
                lhs,
                rhs,
                target,
            } => {
                let target = target_to_string(target);
                write!(f, "b{cond} {lhs}, {rhs}, {target}")
            }
            SCmpZ { dst, lhs, cond } => write!(f, "s{cond}z {dst}, {lhs}"),
            Comment(s) => write!(f, "# {s:?}"),
        }
    }
}

/// Conditions for branching
#[derive(Copy, Clone, Eq, PartialEq, Debug, Display)]
enum Condition {
    #[display(fmt = "eq")]
    Equal,
    #[display(fmt = "ne")]
    NotEqual,
    #[display(fmt = "lt")]
    Less,
    #[display(fmt = "le")]
    LessEq,
    #[display(fmt = "gt")]
    Greater,
    #[display(fmt = "ge")]
    GreaterEq,
}

/// Arithmetic operations used in the `Arith` family of instructions.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Display)]
enum ArithOp {
    #[display(fmt = "add")]
    Add,
    #[display(fmt = "sub")]
    Sub,
    #[display(fmt = "mul")]
    Mul,
    #[display(fmt = "div")]
    Div,
    /// Set if less than given immediate. dst = 1 if lhs < rhs, otherwise dst = 0.
    #[display(fmt = "slt")]
    Slt,
    #[display(fmt = "and")]
    And,
    #[display(fmt = "or")]
    Or,
    #[display(fmt = "xor")]
    Xor,
    #[display(fmt = "srl")]
    Srl,
    #[display(fmt = "sra")]
    Sra,
    #[display(fmt = "sll")]
    Sll,
}

/// Jump targets.
#[derive(Clone, Eq, PartialEq, Debug)]
enum JumpTarget {
    /// A local jump target in the same function.  These target names are
    /// mangled in the final assembly code so that basic block names in each
    /// function are independent from others.
    Local(BbId),
    /// A global jump target.  These targets are used for jumping to global
    /// error handling code.
    Global(FuncId),
}

struct BasicBlock<R: Register> {
    id: BbId,
    instructions: Vec<Instruction<R>>,
}

struct Function<R: Register> {
    id: FuncId,
    basic_blocks: Map<BbId, BasicBlock<R>>,
    stack_space: i32,
    /// Callee-saved registers used by this function.  This is used for
    /// generating register save/restore code in function prologue/epilogue.
    used_registers: Vec<R>,
}

pub struct Program<R: Register> {
    functions: Map<FuncId, Function<R>>,
    /// Information about globals.  `Global` case in [Loc] contains indices to
    /// this vector.  The first element is the variable ID (which contains
    /// hash-consed name), and the second element is the size of the global.
    globals: Vec<(VarId, u64)>,
}

impl Program<InfiniteRegister> {
    fn validate(&self) -> Result<Valid<&Self>, ValidationError> {
        validate::validate(self)?;
        Ok(Valid(self))
    }
}

/// Word and pointer size for this processor
static WORD_SIZE: i32 = 8;
