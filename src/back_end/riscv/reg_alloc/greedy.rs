//! Greedy register allocator.  It allocates the first variables it encounters,
//! and it does not do any liveness analysis to reuse registers.

use super::super::*;

/// The register allocator for a single function.
///
/// It uses a relatively simple approach: The first 6 registers are allocated to
/// physical registers and everything else is spilled to the stack.
struct RegAlloc {
    /// The mapping from virtual registers to their memory locations for the
    /// current function.
    mapping: Map<InfiniteRegister, Location<PhysicalRegister>>,
}

impl RegAlloc {
    /// Rewrite given basic block to use the allocated physical registers.  This
    /// function also generates the necessary spilling code.
    fn rewrite_bb(&self, bb: BasicBlock<InfiniteRegister>) -> BasicBlock<PhysicalRegister> {
        let mut instructions = Vec::new();

        for insn in bb.instructions {
            self.rewrite_insn(insn, &mut instructions);
        }

        BasicBlock {
            id: bb.id,
            instructions,
        }
    }

    /// Generate a load for a memory location into a temporary if necessary (if
    /// the location is relative to a virtual register that is spilled).  Return
    /// the new location on the physical machine.
    fn rewrite_mem(
        &self,
        loc: Memory<InfiniteRegister>,
        insn_seq: &mut Vec<Instruction<PhysicalRegister>>,
        tmp_reg: PhysicalRegister,
    ) -> Memory<PhysicalRegister> {
        use Location::*;
        match loc {
            Mem(r, offset) => match self.mapping[&r] {
                Reg(new_r) => Mem(new_r, offset),
                new_loc => {
                    // This location is pointed to by a virtual register that is
                    // spilled, so we need to be load that virtual register to a
                    // temporary register.
                    insn_seq.push(Instruction::read(tmp_reg, new_loc));
                    Mem(tmp_reg, offset)
                }
            },
            Global { index, offset } => Global { index, offset },
        }
    }

    /// Given an instruction expecting a register to store its result, and a
    /// location, emit given instruction and save its result to given location.
    /// This emits just the instruction if given location is a register.
    fn emit_to_loc<F: FnOnce(PhysicalRegister) -> Instruction<PhysicalRegister>>(
        &self,
        insn_seq: &mut Vec<Instruction<PhysicalRegister>>,
        insn: F,
        loc: Location<PhysicalRegister>,
        tmp: PhysicalRegister,
    ) {
        match loc {
            Reg(r) => insn_seq.push(insn(r)),
            MemoryL(dst) => {
                insn_seq.push(insn(tmp));
                insn_seq.push(Instruction::Sd { dst, src: tmp });
            }
        }
    }

    /// Load the value at the given location to a register.  Use the original
    /// location if it is a register, otherwise load the value to the given
    /// register.  Return the register containing the value.
    fn load(
        &self,
        insn_seq: &mut Vec<Instruction<PhysicalRegister>>,
        loc: Location<PhysicalRegister>,
        tmp: PhysicalRegister,
    ) -> PhysicalRegister {
        match loc {
            Reg(r) => r,
            MemoryL(_) => {
                insn_seq.push(Instruction::read(tmp, loc));
                tmp
            }
        }
    }

    /// Rewrite an instruction according to register allocation, while adding
    /// the load/stores for spilling.  Resulting instrucions are pushed to
    /// `insn_seq`.
    fn rewrite_insn(
        &self,
        insn: Instruction<InfiniteRegister>,
        insn_seq: &mut Vec<Instruction<PhysicalRegister>>,
    ) {
        // N.B. t4 and t5 are used as temporary registers when spilling.

        use Instruction::*;
        use PhysicalRegister::*;

        if !matches!(insn, Comment(..)) {
            insn_seq.push(Comment(insn.to_string()));
        }
        match insn {
            Comment(c) => {
                insn_seq.push(Comment(c));
            }
            La { dst, src } => {
                let src = self.rewrite_mem(src, insn_seq, T4);
                self.emit_to_loc(insn_seq, |dst| La { dst, src }, self.mapping[&dst], T5);
            }
            Ld { dst, src } => {
                let src = self.rewrite_mem(src, insn_seq, T4);
                self.emit_to_loc(insn_seq, |dst| Ld { dst, src }, self.mapping[&dst], T5);
            }
            Sd { dst, src } => {
                let dst = self.rewrite_mem(dst, insn_seq, T4);
                let src = self.load(insn_seq, self.mapping[&src], T5);
                insn_seq.push(Sd { dst, src });
            }
            Li { dst, imm } => {
                self.emit_to_loc(insn_seq, |dst| Li { dst, imm }, self.mapping[&dst], T4)
            }
            Arith { op, dst, lhs, rhs } => {
                let lhs_new = self.load(insn_seq, self.mapping[&lhs], T4);
                let rhs_new = self.load(insn_seq, self.mapping[&rhs], T5);
                self.emit_to_loc(
                    insn_seq,
                    |dst| Arith {
                        op,
                        dst,
                        lhs: lhs_new,
                        rhs: rhs_new,
                    },
                    self.mapping[&dst],
                    T4,
                );
            }
            ArithI { op, dst, lhs, rhs } => {
                let lhs_new = self.load(insn_seq, self.mapping[&lhs], T4);
                self.emit_to_loc(
                    insn_seq,
                    |dst| ArithI {
                        op,
                        dst,
                        lhs: lhs_new,
                        rhs,
                    },
                    self.mapping[&dst],
                    T4,
                );
            }
            Jal {
                dst: Physical(dst),
                target,
            } => insn_seq.push(Jal { dst, target }),
            Jal { .. } => unreachable!(),
            Jalr {
                dst: Physical(dst),
                target,
            } => match self.mapping[&target] {
                Reg(target) => insn_seq.push(Jalr { dst, target }),
                loc => {
                    insn_seq.push(Instruction::read(T4, loc));
                    insn_seq.push(Jalr { dst, target: T4 });
                }
            },
            Jalr { .. } => unreachable!(),
            Branch {
                cond,
                lhs,
                rhs,
                target,
            } => {
                let lhs_new = self.load(insn_seq, self.mapping[&lhs], T4);
                let rhs_new = self.load(insn_seq, self.mapping[&rhs], T5);
                insn_seq.push(Branch {
                    cond,
                    target,
                    lhs: lhs_new,
                    rhs: rhs_new,
                });
            }
            SCmpZ { cond, dst, lhs } => {
                let lhs_new = self.load(insn_seq, self.mapping[&lhs], T4);
                self.emit_to_loc(
                    insn_seq,
                    |dst| SCmpZ {
                        cond,
                        dst,
                        lhs: lhs_new,
                    },
                    self.mapping[&dst],
                    T4,
                );
            }
        }
    }
}

/// Perform register allocation on a single function.
fn reg_alloc_fn(f: Function<InfiniteRegister>) -> Function<PhysicalRegister> {
    use PhysicalRegister::*;

    let mut mapping: Map<InfiniteRegister, Location<PhysicalRegister>> = Map::new();
    let mut available_registers = vec![S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11];
    available_registers.reverse();
    let mut stack_space = f.stack_space;
    let mut used_registers = Vec::new();

    // This lambda is called only if there isn't an entry in the mapping
    let mut allocate_register_or_spill = |r: &InfiniteRegister| match r {
        InfiniteRegister::Virtual(..) => {
            if let Some(r_new) = available_registers.pop() {
                used_registers.push(r_new);
                Reg(r_new)
            } else {
                // no registers are available, spill
                let offset = -stack_space;
                stack_space += WORD_SIZE;
                MemoryL(Mem(Fp, offset))
            }
        }
        InfiniteRegister::Physical(r) => Reg(*r),
    };

    f.basic_blocks
        .values()
        .flat_map(|bb| &bb.instructions)
        .flat_map(|insn| insn.used_registers())
        .for_each(|r| {
            mapping
                .entry(r)
                .or_insert_with_key(&mut allocate_register_or_spill);
        });

    // allocate space for saved registers
    stack_space += (11 - available_registers.len()) as i32 * WORD_SIZE;

    let allocator = RegAlloc { mapping };

    // make sure the stack space is 16-byte aligned
    if stack_space % 16 != 0 {
        assert!(
            stack_space % WORD_SIZE == 0,
            "Stack space must be word-aligned."
        );
        stack_space += WORD_SIZE;
    }

    Function {
        basic_blocks: f
            .basic_blocks
            .into_iter()
            .map(|(id, bb)| (id, allocator.rewrite_bb(bb)))
            .collect(),
        stack_space,
        id: f.id,
        used_registers,
    }
}

/// Entry point for the register allocator.
pub fn reg_alloc(p: Program<InfiniteRegister>) -> Program<PhysicalRegister> {
    Program {
        functions: p
            .functions
            .into_iter()
            .map(|(id, f)| (id, reg_alloc_fn(f)))
            .collect(),
        globals: p.globals,
    }
}
