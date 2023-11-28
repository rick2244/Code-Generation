//! Final assembly code generation.  This module contains code that writes out a
//! backend program using physical registers to a buffer that can be consumed by
//! the GNU assembler.

use std::io::{BufWriter, Write};

use crate::middle_end::lir::func_id;

use super::*;

/// Break down instructions with illegal operands.  This needs to happen right
/// before outputting assembly code to clean up instructions that might have
/// operand combinations that's not supported by the target architecture (e.g.,
/// muli, divi, other immediate instructions with large immediates).
///
/// This step uses t6 and t7
fn decompose_illegal_op_combos(
    insn: Instruction<PhysicalRegister>,
    insn_seq: &mut Vec<Instruction<PhysicalRegister>>,
) {
    use ArithOp::*;
    use Condition::*;
    use Instruction::*;
    use PhysicalRegister::*;
    match insn {
        ArithI {
            op: Sub,
            dst,
            lhs,
            rhs,
        } if rhs.abs() < (1 << 11) => {
            // Handle subi with small immediate
            insn_seq.push(ArithI {
                op: Add,
                dst,
                lhs,
                rhs: -rhs,
            });
        }
        ArithI { op, dst, lhs, rhs } if matches!(op, Mul | Div | Sub) || rhs.abs() >= (1 << 11) => {
            // Handle these cases:
            //
            // 1. muli and divi doesn't exist: divide it into li + arith
            //
            // 2. other immediate instructions cannot use more than 12 bits
            // immediately.

            insn_seq.push(Li { dst: T6, imm: rhs });
            insn_seq.push(Arith {
                op,
                dst,
                lhs,
                rhs: T6,
            });
        }
        // sgez and slez don't exist, so emulate them using the opposite
        // condition followed by a negation.
        SCmpZ {
            dst,
            lhs,
            cond: GreaterEq,
        } => {
            insn_seq.push(SCmpZ {
                dst,
                lhs,
                cond: Less,
            });
            insn_seq.push(SCmpZ {
                dst,
                lhs: dst,
                cond: Equal,
            });
        }
        SCmpZ {
            dst,
            lhs,
            cond: LessEq,
        } => {
            insn_seq.push(SCmpZ {
                dst,
                lhs,
                cond: Greater,
            });
            insn_seq.push(SCmpZ {
                dst,
                lhs: dst,
                cond: Equal,
            });
        }
        _ => insn_seq.push(insn),
    }
}

/// Generate assembly code that can be consumed by GNU assembler.
///
/// The return value is a byte array containing the generated code.
pub fn gen_asm(p: &Program<PhysicalRegister>) -> Vec<u8> {
    use Instruction::*;
    let mut w = BufWriter::new(Vec::new());
    writeln!(w, "\t.section .data").unwrap();

    for (x, size) in &p.globals {
        if p.functions.contains_key(&func_id(x.name())) {
            writeln!(w, ".globl _{0}\n_{0}:\n    .quad {0}", x.to_string()).unwrap();
        } else {
            writeln!(w, ".globl _{0}\n_{0}:\n    .zero {1}", x.to_string(), size).unwrap();
        }
    }

    writeln!(w, "\t.section .rodata").unwrap();
    // out-of-bounds message
    writeln!(
        w,
        r#"
out_of_bounds_msg:
    .asciz "Out-of-bounds array access."
invalid_array_length_msg:
    .asciz "Array length requested for allocation is invalid (either too large or negative)."
"#,
    )
    .unwrap();

    writeln!(w, "\n\t.text\n\t.section .text").unwrap();

    // These are not a standalone Display implementations because we need the
    // names of the globals when formatting locations.
    let mem_to_string = |m: &Memory<PhysicalRegister>| match m {
        Mem(r, offset) => format!("{offset}({r})"),
        Global { index, offset } => format!("_{} + {}", p.globals[*index].0.name(), offset),
    };

    let mut gen_asm_for_fn = |f: &Function<PhysicalRegister>| -> std::io::Result<()> {
        let target_to_string = |target: &JumpTarget| match target {
            JumpTarget::Local(bb_id) => format!("{}_{}", f.id, bb_id),
            JumpTarget::Global(label) => format!("{}", label),
        };
        let gen_asm_for_insn = |w: &mut BufWriter<Vec<u8>>,
                                insn: &Instruction<PhysicalRegister>|
         -> std::io::Result<()> {
            write!(w, "    ")?;
            match insn {
                La {
                    dst,
                    src: src @ Global { .. },
                } => writeln!(w, "la {}, {}", dst, mem_to_string(src)),
                La {
                    dst,
                    src: Mem(r, offset),
                } => writeln!(w, "addi {dst}, {r}, {offset}"),
                Ld { dst, src } => writeln!(w, "ld {}, {}", dst, mem_to_string(src)),
                Sd { dst, src } => writeln!(w, "sd {}, {}", src, mem_to_string(dst)),
                Li { dst, imm } => writeln!(w, "li {}, {}", dst, imm),
                Arith { op, dst, lhs, rhs } => {
                    writeln!(w, "{op} {dst}, {lhs}, {rhs}")
                }
                ArithI { op, dst, lhs, rhs } => {
                    assert!(!matches!(op, ArithOp::Mul | ArithOp::Div));
                    writeln!(w, "{op}i {dst}, {lhs}, {rhs}")
                }
                Jal { dst, target } => writeln!(w, "jal {dst}, {}", target_to_string(target)),
                Jalr { dst, target } => writeln!(w, "jalr {dst}, {target}"),
                Branch {
                    cond,
                    lhs,
                    rhs,
                    target,
                } => {
                    let target = target_to_string(target);
                    writeln!(w, "b{cond} {lhs}, {rhs}, {target}")
                }
                SCmpZ { dst, lhs, cond } => writeln!(w, "s{cond}z {dst}, {lhs}"),
                Comment(c) => writeln!(w, "# {}", c),
            }
        };

        writeln!(&mut w, "    .globl {}", f.id)?;
        writeln!(&mut w, "{}:", f.id)?;
        // function prologue
        writeln!(
            &mut w,
            r#"
    sd fp, (sp)
    addi fp, sp, 0
    addi sp, sp, {}"#,
            -f.stack_space,
        )?;
        for (i, r) in f.used_registers.iter().enumerate() {
            writeln!(
                &mut w,
                "    sd {1}, {0}(sp)",
                ((i + 1) as i32) * WORD_SIZE,
                *r
            )?;
        }
        writeln!(&mut w, "    jal zero, {}_entry", f.id)?;

        for (id, bb) in &f.basic_blocks {
            writeln!(&mut w, "{}_{}:", f.id, id)?;

            let mut insns = Vec::new();
            for insn in &bb.instructions {
                decompose_illegal_op_combos(insn.clone(), &mut insns);
            }
            for insn in &insns {
                gen_asm_for_insn(&mut w, insn)?;
            }
        }

        // function epilogue
        writeln!(&mut w, "\n{}_epilogue:", f.id)?;
        for (i, r) in f.used_registers.iter().enumerate() {
            writeln!(
                &mut w,
                "    ld {1}, {0}(sp)",
                ((i + 1) as i32) * WORD_SIZE,
                *r
            )?;
        }
        writeln!(
            &mut w,
            r#"
    addi sp, sp, {}
    ld fp, (sp)
    jr ra
"#,
            f.stack_space
        )?;

        Ok(())
    };

    for f in p.functions.values() {
        gen_asm_for_fn(f).unwrap();
    }

    writeln!(
        &mut w,
        r#"
    .text
    .align 8
.out_of_bounds:
    la a0, out_of_bounds_msg
    call _cflat_panic
.invalid_array_length:
    la a0, invalid_array_length_msg
    call _cflat_panic
"#,
    )
    .unwrap();

    w.into_inner().unwrap()
}
