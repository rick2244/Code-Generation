//! Tests for the risc-v backend

use std::io::Write;

use super::*;
use crate::middle_end::lir::bb_id;

mod code_gen;
mod end_to_end;
mod instruction;

// SECTION: helpers
//
// These helpers are for running the backend and for getting parts of the
// program commonly checked by the tests

// Parses given LIR program and runs initial codegen
fn initial_codegen(program_text: &str) -> Program<InfiniteRegister> {
    gen_code(
        &program_text
            .parse::<lir::Program>()
            .expect("The input program is malformed")
            .validate()
            .expect("The input program is not valid LIR"),
    )
    .unwrap()
}

// Take non-comment instructions from an instruction sequence.
//
// This function is used so that adding comments in the output program does not
// affect test results.
fn take_non_comment<R: Register>(insns: &[Instruction<R>]) -> Vec<Instruction<R>> {
    insns
        .iter()
        .filter(|i| !matches!(i, Instruction::Comment(..)))
        .cloned()
        .collect()
}

// Get instructions in the entry block of the given function. This helper is
// used for tests that deal with only a single basic block.
fn entry_insns<'a, R: Register>(program: &'a Program<R>, func: &FuncId) -> &'a [Instruction<R>] {
    &program
        .functions
        .get(func)
        .expect("function is not defined")
        .basic_blocks[&bb_id("entry")]
        .instructions
}
