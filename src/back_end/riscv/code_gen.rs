use super::*;
use crate::middle_end::lir::{bb_id, func_id, FieldId, StructId};
use std::mem;

use PhysicalRegister::*;

// Arguments that can be given to a function.  We define a separate types for
// these so that we can pass immediates directly as arguments rather than
// storing them in an intermediate virtual register.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Argument<R: Register> {
    Immediate(i32),
    Location(Location<R>),
}

/// The data structure responsible for code generation for a single function.
#[derive(Debug, PartialEq, Eq)]
pub struct CodeGen<'lir> {
    /// Location of each local variable and parameter.  This map does not
    /// include global variables (which are always in scope and addressed using
    /// `Location::Global` using their own name).
    pub(super) locals: Map<VarId, Location<InfiniteRegister>>,
    /// Stack space used by the function, used for function prologue and
    /// epilogue.
    ///
    /// We maintain this as an explicit field to calculate the next available
    /// stack slot when assigning some variables memory locations.
    pub(super) stack_space: i32,
    /// Code for the current basic block.  This instruciton sequence is reset at
    /// the end of code generation for a basic block (at the end of
    /// [CodeGen::gen_bb]).
    pub(super) current_code: Vec<Instruction<InfiniteRegister>>,
    /// ID of the next available register
    pub(super) next_reg: u32,
    /// ID of the allocation function, used for generating code for Alloc
    pub(super) alloc_fn: FuncId,
    /// Struct definitions from the LIR program to allow access to type
    /// information.  Each field is mapped to its offset.
    pub(super) structs: Map<StructId, Map<FieldId, i32>>,
    /// Global definitions to allow looking up globals by name
    pub(super) name2global: &'lir Map<VarId, usize>,
    /// Argument registers used for parameters after the prologue.  This is used
    /// for deciding which caller-save registers to save before a call.
    ///
    /// This vector is calculated explicitly at the beginning of codegen for a
    /// function, so that we can handle edge cases like when the return value's
    /// address is passed via a0.
    pub(super) param_registers: Vec<InfiniteRegister>,
}

impl<'lir> CodeGen<'lir> {
    /// Get the location of a variable.  The variable may be a local, a
    /// parameter, or a global.
    fn get_loc(&self, x: &VarId) -> Location<InfiniteRegister> {
        self.locals
            .get(x)
            .copied()
            .or_else(|| {
                self.name2global
                    .get(x)
                    .cloned()
                    .map(|index| MemoryL(Global { index, offset: 0 }))
            })
            .unwrap()
    }

    /// Generate the next virtual register.  Use this only when you need a
    /// "saved" register that will be persisted across instructions (including
    /// calls).  Otherwise, use temporary registers.
    fn fresh_reg(&mut self) -> InfiniteRegister {
        let r = self.next_reg;
        self.next_reg += 1;
        InfiniteRegister::Virtual(r)
    }

    /// Allocate stack space of given size (in bytes).
    fn alloc_stack_space(&mut self, space: i32) -> Memory<InfiniteRegister> {
        assert!(space >= 0);

        self.stack_space += space;
        Mem(
            InfiniteRegister::Physical(Fp),
            -self.stack_space + WORD_SIZE,
        )
    }

    /// Create a code gen object that will be used for generating the code for a
    /// single function.
    pub(super) fn new(
        program: &'lir lir::Program,
        name2global: &'lir Map<VarId, usize>,
    ) -> CodeGen<'lir> {
        // calculate field offsets for structs

        // initialize all fields to offset 0, this map is used for calculating
        // sizes in the actual offset calculation.
        let mut structs = program
            .structs
            .iter()
            .map(|(s, fields)| (s.clone(), fields.iter().map(|f| (f.clone(), 0)).collect()))
            .collect::<Map<StructId, Map<FieldId, i32>>>();

        // clone the map above to get around the borrow checker (otherwise, we'd
        // need to borrow `structs` both mutably and immutably in the loop
        // below).  This version of structs is called `dummy_structs` because it
        // is a dummy clone used for size calculations (it contains only the
        // correct type information but not the offsets).
        let dummy_structs = structs.clone();

        for fields in structs.values_mut() {
            let mut base_offset = 0;

            for (field_id, offset) in fields.iter_mut() {
                *offset = base_offset;
                base_offset += Self::size_of_impl(&dummy_structs, &field_id.typ);
            }
        }

        CodeGen {
            locals: Map::new(),
            stack_space: WORD_SIZE, // the stack starts as 1 word for offset
            // calculations because we preserve rbp
            current_code: Vec::new(),
            next_reg: 0,
            alloc_fn: lir::func_id("_cflat_alloc"),
            structs,
            name2global,
            param_registers: Vec::new(),
        }
    }

    /// Generate code for an LIR function
    fn gen_fn(mut self, f: &lir::Function) -> Function<InfiniteRegister> {
        // Using RV64I ABI
        //
        // First 8 arguments are passed via registers (they are passed by
        // reference if their size is > 1 register).
        //
        // Remaining arguments are passed on the stack.

        let mut arg_registers = ARG_REGISTERS.iter().copied();

        // If the return value is larger than 2 words, then it is passed via
        // stack. Its address is the first argument, so skip that register when
        // binding parameters to argument registers.
        todo!("extra credit");

        // Parameters passed through the registers
        for (x, r) in f.params.iter().zip(arg_registers) {
            todo!();
        }

        self.param_registers = todo!();

        // Remaining parameters are passed through the stack, map them to the
        // relevant stack locations.
        if f.params.len() > ARG_REGISTERS.len() {
            todo!("extra credit");
        }

        // Map each local variable to a virtual register or a location on the
        // stack.
        //
        // SKIP VARIABLES THAT ARE USED ONLY AS ALLOCATION IDS (second argument
        // of $alloc).  See the helper at the end of the file.

        let only_used_in_alloc = only_used_as_alloc_ids(f);
        for x in &f.locals {
            todo!();
        }

        let mut basic_blocks = f
            .body
            .iter()
            .map(|(bb_id, bb)| (bb_id.clone(), self.gen_bb(bb)))
            .collect::<Map<BbId, BasicBlock<InfiniteRegister>>>();

        let entry = lir::bb_id("entry");

        // this code will be *prepended* to the code for entry.
        let mut entry_begin = Vec::new();

        // generate and append zero initialization code for entry_begin:
        //
        // 1. memset the stack to 0.
        //
        // Emit the call only if necessary. We need to initialize only the
        // locals on the stack.
        let stack_space_for_locals = self.stack_space - WORD_SIZE;
        if stack_space_for_locals > 0 {
            todo!("either emit instructions to set this space to 0 or emit a call to memset");
        }

        // 2. initialize all virtual registers to 0 (physical registers are
        // already guaranteed to be initialized).
        for loc in self.locals.values() {
            todo!()
        }

        // prepend entry_begin to the entry block's code.
        let entry_insns = &mut basic_blocks.get_mut(&entry).unwrap().instructions;
        mem::swap(entry_insns, &mut entry_begin);
        entry_insns.extend(entry_begin);

        Function {
            id: f.id.clone(),
            basic_blocks,
            stack_space: self.stack_space,
            used_registers: Vec::new(),
        }
    }

    /// Generate code for a basic block
    fn gen_bb(&mut self, bb: &lir::BasicBlock) -> BasicBlock<InfiniteRegister> {
        for insn in &bb.insts {
            self.gen_insn(insn);
        }

        self.gen_terminal(&bb.term);

        BasicBlock {
            id: bb.id.clone(),
            instructions: mem::take(&mut self.current_code),
        }
    }

    /// Given an instruction expecting a register to store its result, and a
    /// location, emit given instruction and save its result to given location.
    /// This emits just the instruction if given location is a register.
    pub(super) fn emit_to_loc<F: Fn(InfiniteRegister) -> Instruction<InfiniteRegister>>(
        &mut self,
        insn: F,
        loc: Location<InfiniteRegister>,
        tmp: InfiniteRegister,
    ) {
        match loc {
            Reg(r) => self.emit(insn(r)),
            MemoryL(dst) => {
                self.emit(insn(tmp));
                self.emit(Instruction::Sd { dst, src: tmp });
            }
        }
    }

    /// Generate code for an LIR instruction
    fn gen_insn(&mut self, insn: &lir::Instruction) {
        use lir::Instruction::*;

        self.emit(Instruction::Comment(insn.to_string()));

        match insn {
            Copy { lhs, op } => {
                todo!();
            }
            Arith { lhs, aop, op1, op2 } => {
                todo!("it's easier to handle this by moving both ops to registers and emitting an Arith instruction.");
            }
            Cmp { lhs, rop, op1, op2 } => {
                use lir::ComparisonOp::*;

                // Left-hand size of compare cannot be an immediate, so allocate
                // a virtual register for it if necessary

                // sub t0, op1, op2
                // sCONDz t0, t0
                // mv lhs, t0
                todo!();
            }
            Load { lhs, src: src_var } => {
                todo!();
            }
            Store { dst: dst_var, op } => {
                todo!();
            }
            Phi { .. } => unreachable!(
                "The LIR code should not contain phi instructions when it reaches the backend."
            ),
            Gep { lhs, src, idx } => {
                // Use a temporary register so that it's easy to handle the case when lhs = src
                //
                // hint: you can use t0, t1 as two temporaries, and t2 as a
                // register for the index if needed.
                //
                // Here is a sketch of $gep:
                //
                // ; bounds check
                // ld tmp, -WORD_SIZE(lhs)
                // ble tmp, idx, .out_of_bounds
                // mv tmp, 0
                // blt idx, zero, .out_of_bounds
                //
                // ; actual gep code
                // muli tmp, idx, <element size>
                // add tmp, src, tmp
                // store lhs <- tmp

                let element_size = todo!();

                todo!("create Rust objects for tmp, etc.; get the locations of lhs, src, etc.");

                // todo: out-of-bounds check
                // todo: actual address calculation
            }
            Gfp { lhs, src, field } => {
                // mv tmp, src
                // add lhs, tmp, <field offset>
                todo!();
            }
            CallExt {
                lhs,
                ext_callee,
                args,
            } => {
                let args = args.iter().map(|a| self.to_argument(a)).collect();
                self.emit_call(lhs.as_ref(), Instruction::call(ext_callee.clone()), args);
            }
            Alloc { lhs, num, id: _ } => {
                // When allocating num elements of a type of size S, we also
                // need to allocate the space for the array header and
                // initialize it:
                //
                // 1. lhs = alloc(num * S + WORD_SIZE)
                // 2. store header -> lhs
                // 2. make lhs point to the start of the first element's data.
                //
                // The array header is set up as:
                //
                //  63 ------------------ 0
                //  |  number of elements |
                // msb ------------------ lsb
                //

                // 1. Check if the requested number of elements is < 0.  In that
                //    case, emit to the error handler ".invalid_array_length".
                // 2. Calculate the size in bytes and allocate the array
                // 3. Call the runtime to allocate the array.
                // 4. Set the array header
                // 5. Move lhs to point to the first element

                todo!();
            }
        }
    }

    /// Emit the instructions to copy `size` bytes from `src` to `dst`.  If
    /// `size` is greater than [WORD_SIZE] then the location and the operand
    /// have to be on memory.  Use T3 as a temporary register if you need one.
    pub(super) fn emit_copy(
        &mut self,
        size: i32,
        dst: Location<InfiniteRegister>,
        src: Location<InfiniteRegister>,
    ) {
        debug_assert!(size >= 0);

        if size > WORD_SIZE {
            // Load the value word-by-word.  A more sophisticated code generator
            // could call memcpy if size is above a threshold.
            todo!();
        } else {
            todo!();
        }
    }

    /// Create an instruction that moves a word between given locations, using
    /// the given temporary register if necessary.
    pub(super) fn emit_copy_word(
        &mut self,
        dst: Location<InfiniteRegister>,
        src: Location<InfiniteRegister>,
        // use this register if doing a memory->memory copy
        tmp: InfiniteRegister,
    ) {
        use Location::*;

        todo!()
    }

    /// Emit a function call.
    ///
    /// This function implements the function call protocol (saving relevant
    /// registers, preparing the argument data, setting up the new stack frame,
    /// and storing the return value) around the call instruction (given in
    /// [call_insn]).
    ///
    /// See calls to this function for what call_insn looks like.
    fn emit_call(
        &mut self,
        lhs: Option<&VarId>,
        call_insn: Instruction<InfiniteRegister>,
        mut args: Vec<Argument<InfiniteRegister>>,
    ) {
        use Argument::*;
        use Instruction::*;

        // pass the return value's memory address first if the return value is
        // larger than 2 words (this is part of extra credit).
        //
        // otherwise, remember the return value location so that we can put the
        // result there.

        let return_location_and_size: Option<(super::Location<InfiniteRegister>, i32)> = todo!();

        // Number of arguments passed by registers (by-value or by-reference)
        let n_register_args = args.len().min(ARG_REGISTERS.len());

        // save caller-save registers (except temporary registers)
        // these are all the parameters (a-type registers) that are in use.
        todo!();

        let space_for_caller_params =
            todo!("amount of stack space used for caller parameter registers just saved");

        // pass first 8 arguments through registers
        todo!();

        // pass the remaining arguments on the stack, use T3 as an intermediary
        // for immediate values.
        todo!("extra credit");

        // move the stack pointer.  The stack needs to be aligned at a 16-byte
        // (2-word) boundary.  Align sp to the 16-byte boundary.  The register
        // allocator will guarantee that the stack is 16-byte aligned at
        // function entry, we just need to adjust it for the arguments stored on
        // the stack.
        //
        // Don't forget to include the space for the return address.
        let stack_space_used: i32 = todo!();
        let stack_space_rounded_up: i32 = todo!();

        assert!(
            stack_space_rounded_up > 0,
            "don't remove this assertion, if it's failing you have a bug"
        );

        todo!("actually move the stack pointer");

        // save the return address
        todo!();

        // emit the call instruction
        self.emit(call_insn);

        // load the return address
        todo!();

        // remove the arguments on the stack (move sp)
        todo!();

        // save the return value from a0 to lhs if the return value's size is is
        // 1 word.  save it from a0:a1 to lhs if it is 2 words.  the 2-word case
        // is extra credit.
        if let Some((dst, size)) = return_location_and_size {
            todo!();
        }

        // restore parameter & caller-save registers, except the lhs
        todo!();
    }

    /// Return the size of given type.
    pub(super) fn size_of(&self, t: &lir::Type) -> i32 {
        Self::size_of_impl(&self.structs, t)
    }

    // The actual implementation of size_of, this is an associated function so
    // that it can be called from [new] and the [super::validate] module.
    pub(super) fn size_of_impl(
        struct_defs: &Map<StructId, Map<FieldId, i32>>,
        t: &lir::Type,
    ) -> i32 {
        use lir::LirType::*;

        match &*t.0 {
            Int => WORD_SIZE,
            Struct(id) => struct_defs[id]
                .keys()
                .map(|f| Self::size_of_impl(struct_defs, &f.typ))
                .sum::<i32>(),
            Pointer(_) | Function { .. } => WORD_SIZE,
        }
    }

    /// Get a location for the pointee of given location.  If the given location
    /// is on memory, it is loaded to a register so that it can be read.
    pub(super) fn get_pointee(
        &mut self,
        loc: Location<InfiniteRegister>,
    ) -> Location<InfiniteRegister> {
        MemoryL(todo!())
    }

    /// Generate code for a terminal LIR instruction
    fn gen_terminal(&mut self, insn: &lir::Terminal) {
        use lir::Terminal::*;
        use JumpTarget::Local;

        match insn {
            Branch { cond, tt, ff } => {
                // bne tt, cond, 0
                // jump ff
                todo!();
            }
            Jump(target) => {
                todo!();
            }
            CallDirect {
                lhs,
                callee,
                args,
                next_bb,
            } => {
                let args = args.iter().map(|a| self.to_argument(a)).collect();
                self.emit_call(lhs.as_ref(), Instruction::call(callee.clone()), args);
                self.emit(Instruction::jump(Local(next_bb.clone())));
            }
            CallIndirect {
                lhs,
                callee,
                args,
                next_bb,
            } => {
                let args = args.iter().map(|a| self.to_argument(a)).collect();
                let call_insn = todo!();
                self.emit_call(lhs.as_ref(), call_insn, args);
                self.emit(Instruction::jump(Local(next_bb.clone())));
            }
            Ret(op) => {
                if let Some(op) = op {
                    let size = self.size_of(&op.typ());
                    let src = self.to_location(op);
                    if size <= WORD_SIZE {
                        // The return value is small enough to fit in a
                        // register, return it on a0
                        self.emit(Instruction::read(Physical(A0), src));
                    } else if size == 2 * WORD_SIZE {
                        // Return value must be a memory location or a global.
                        // Emit the code to copy the two words from that location.
                        todo!("extra credit");
                    } else {
                        // The return value has to be passed via the stack.
                        // Copy it to 0(a0).
                        todo!("extra credit");
                    }
                }
                // jump to epilogue
                self.emit(Instruction::jump(Local(bb_id("epilogue"))));
            }
        }
    }

    /// Add given backend instruction to the current basic blcok
    fn emit(&mut self, insn: Instruction<InfiniteRegister>) {
        self.current_code.push(insn);
    }

    /// Convert LIR operand to an argument that can be used in a function call
    #[allow(clippy::wrong_self_convention)]
    pub(super) fn to_argument(&self, op: &lir::Operand) -> Argument<InfiniteRegister> {
        match op {
            lir::Operand::CInt(imm) => Argument::Immediate(*imm),
            lir::Operand::Var(x) => Argument::Location(self.get_loc(x)),
        }
    }

    /// Convert LIR operand to a value that's on a register or on memory.  This
    /// needs to handle only constants specially.
    #[allow(clippy::wrong_self_convention)]
    pub(super) fn to_location(&mut self, op: &lir::Operand) -> Location<InfiniteRegister> {
        todo!()
    }

    /// Put the LIR operand to a value that's on a register.  Use given register
    /// if given operand is not on a register (and is not zero).
    pub(super) fn read_to_register(
        &mut self,
        op: &lir::Operand,
        r: InfiniteRegister,
    ) -> InfiniteRegister {
        assert_eq!(self.size_of(&op.typ()), WORD_SIZE);

        todo!()
    }

    /// Get the offset of given field in the given struct.
    ///
    /// If the field is a struct object, then the offset is to its first data
    /// member.
    pub fn get_field_offset(&self, s: &lir::StructId, field_id: &lir::FieldId) -> i32 {
        self.structs[s][field_id]
    }
}

/// Generate code for the whole program
pub fn gen_code(
    program: &Valid<lir::Program>,
) -> Result<Program<InfiniteRegister>, ValidationError> {
    let program = &program.0;

    // Map globals to indices
    let name2global: Map<VarId, usize> = program
        .globals
        .iter()
        .enumerate()
        .map(|(i, x)| (x.clone(), i))
        .collect();

    let code_gen_for_globals = CodeGen::new(program, &name2global);

    let globals = program
        .globals
        .iter()
        .map(|x| (x.clone(), code_gen_for_globals.size_of(&x.typ()) as u64))
        .collect();

    let backend_program = Program {
        functions: program
            .functions
            .iter()
            .map(|(id, f)| (id.clone(), CodeGen::new(program, &name2global).gen_fn(f)))
            .collect(),
        globals,
    };

    debug_assert!(backend_program.validate().is_ok());
    Ok(backend_program)
}

// Return variables that are only used as allocation IDs.  These variables don't
// need to be allocated on the stack.
fn only_used_as_alloc_ids(f: &lir::Function) -> Set<VarId> {
    use lir::Instruction::*;
    use lir::Operand::Var;
    use lir::Terminal::*;
    let mut used_elsewhere = Set::new();
    let mut used_as_id = Set::new();

    let mut mark = |op| {
        if let Var(x) = op {
            used_elsewhere.insert(x);
        }
    };

    for bb in f.body.values() {
        for inst in &bb.insts {
            match inst.clone() {
                Alloc { lhs, num, id } => {
                    mark(Var(lhs));
                    mark(num);
                    used_as_id.insert(id);
                }
                CallExt {
                    lhs,
                    ext_callee: _,
                    args,
                } => {
                    if let Some(lhs) = lhs {
                        mark(Var(lhs))
                    }
                    args.into_iter().for_each(&mut mark);
                }
                Arith {
                    lhs,
                    aop: _,
                    op1,
                    op2,
                }
                | Cmp {
                    lhs,
                    rop: _,
                    op1,
                    op2,
                } => {
                    mark(Var(lhs));
                    mark(op1);
                    mark(op2);
                }
                Copy { lhs, op } => {
                    mark(Var(lhs));
                    mark(op);
                }
                Gep { lhs, src, idx } => {
                    mark(Var(lhs));
                    mark(Var(src));
                    mark(idx);
                }
                Gfp { lhs, src, field: _ } => {
                    mark(Var(lhs));
                    mark(Var(src));
                }
                Load { lhs, src } => {
                    mark(Var(lhs));
                    mark(Var(src));
                }
                Phi { .. } => unreachable!(),
                Store { dst, op } => {
                    mark(Var(dst));
                    mark(op);
                }
            }
        }

        match bb.term.clone() {
            Branch { cond, .. } => mark(cond),
            CallDirect { lhs, args, .. } => {
                if let Some(lhs) = lhs {
                    mark(Var(lhs))
                }
                args.into_iter().for_each(&mut mark);
            }
            CallIndirect {
                lhs, callee, args, ..
            } => {
                if let Some(lhs) = lhs {
                    mark(Var(lhs))
                }
                mark(Var(callee));
                args.into_iter().for_each(&mut mark);
            }
            Jump(_) | Ret(_) => {}
        }
    }

    used_as_id.difference(&used_elsewhere).cloned().collect()
}
