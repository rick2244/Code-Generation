// Unit tests for the `Instruction` implementation.

use super::*;
use crate::middle_end::lir::{bb_id, func_id};
use PhysicalRegister::*;

#[test]
fn jump() {
    assert_eq!(
        Instruction::jump(JumpTarget::Local(bb_id("bb8"))),
        Instruction::Jal {
            dst: Zero,
            target: JumpTarget::Local(bb_id("bb8")),
        }
    );
    assert_eq!(
        Instruction::jump(JumpTarget::Global(func_id("foo"))),
        Instruction::Jal {
            dst: Zero,
            target: JumpTarget::Global(func_id("foo")),
        }
    );
    assert_eq!(
        Instruction::jump(JumpTarget::Local(bb_id("bb8"))),
        Instruction::Jal {
            dst: Physical(Zero),
            target: JumpTarget::Local(bb_id("bb8")),
        }
    );
    assert_eq!(
        Instruction::jump(JumpTarget::Global(func_id("foo"))),
        Instruction::Jal {
            dst: Physical(Zero),
            target: JumpTarget::Global(func_id("foo")),
        }
    );
}

#[test]
fn call() {
    assert_eq!(
        Instruction::call(func_id("foo")),
        Instruction::Jal {
            dst: Ra,
            target: JumpTarget::Global(func_id("foo")),
        }
    );
    assert_eq!(
        Instruction::call(func_id("foo")),
        Instruction::Jal {
            dst: Physical(Ra),
            target: JumpTarget::Global(func_id("foo")),
        }
    );
}

#[test]
fn mov() {
    assert_eq!(Instruction::mov(A0, A1).to_string(), "addi a0, a1, 0");
    assert_eq!(Instruction::mov(T0, A1).to_string(), "addi t0, a1, 0");
}

#[test]
fn read() {
    assert_eq!(Instruction::read(A0, Reg(A1)).to_string(), "addi a0, a1, 0");
    assert_eq!(
        Instruction::read(A0, MemoryL(Mem(A1, 8))).to_string(),
        "ld a0, 8(a1)"
    );
}

#[test]
fn write() {
    assert_eq!(
        Instruction::write(Reg(A1), A0).to_string(),
        "addi a1, a0, 0"
    );
    assert_eq!(
        Instruction::write(MemoryL(Mem(A1, 8)), A0).to_string(),
        "sd a0, 8(a1)"
    );
}
