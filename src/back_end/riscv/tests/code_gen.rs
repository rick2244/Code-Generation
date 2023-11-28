// Unit tests for initial code generation

use super::*;
use crate::middle_end::lir::{field_id, func_id, int_ty, ptr_ty, struct_id, struct_ty, var_id};
use ArithOp::*;
use InfiniteRegister::*;
use PhysicalRegister::*;

// SECTION: test fixtures

fn dummy_program() -> lir::Program {
    r#"
    struct node {
      left: &node
      right: &node
      value: int
    }
    
    fn foo(a: int) -> _ {
    let p: &int, q: &int, r: &node, x: int, y: int
    entry:
      $ret
    }

    fn main() -> int {
    entry:
      $ret 0
    }
"#
    .parse::<lir::Program>()
    .unwrap()
    .validate()
    .unwrap()
    .0
}

// a dummy code generator for the dummy program where each local is mapped to a
// virtual register.  The result of this function is invalid if it is called
// with any other program.
//
// gen_fn must build this right before calling `gen_bb`.
fn dummy_code_gen<'a>(
    name2global: &'a Map<VarId, usize>,
    program: &'a lir::Program,
) -> CodeGen<'a> {
    use crate::middle_end::lir::*;
    let node_p = ptr_ty(struct_ty(struct_id("node")));
    let current_fn = func_id("foo");

    CodeGen {
        locals: Map::from([
            (
                var_id("a", int_ty(), Some(current_fn.clone())),
                Reg(Physical(A0)),
            ),
            (
                var_id("p", ptr_ty(int_ty()), Some(current_fn.clone())),
                Reg(Virtual(0)),
            ),
            (
                var_id("q", ptr_ty(int_ty()), Some(current_fn.clone())),
                Reg(Virtual(1)),
            ),
            (
                var_id("r", node_p.clone(), Some(current_fn.clone())),
                Reg(Virtual(2)),
            ),
            (
                var_id("x", int_ty(), Some(current_fn.clone())),
                Reg(Virtual(3)),
            ),
            (
                var_id("y", int_ty(), Some(current_fn.clone())),
                Reg(Virtual(4)),
            ),
        ]),
        stack_space: WORD_SIZE,
        next_reg: 5,
        param_registers: vec![Physical(A0)],
        ..CodeGen::new(program, name2global)
    }
}

#[test]
fn emit_to_loc1() {
    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);

    code_gen.emit_to_loc(
        |r| Instruction::Li { dst: r, imm: 42 },
        Reg(Physical(A2)),
        Physical(T2),
    );

    assert_eq!(
        code_gen.current_code,
        vec![Instruction::Li {
            dst: Physical(A2),
            imm: 42
        },]
    );
}

#[test]
fn emit_to_loc2() {
    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);

    code_gen.emit_to_loc(
        |r| Instruction::Li { dst: r, imm: 42 },
        MemoryL(Mem(Physical(A2), -8)),
        Physical(T2),
    );

    assert_eq!(
        code_gen.current_code,
        vec![
            Instruction::Li {
                dst: Physical(T2),
                imm: 42
            },
            Instruction::Sd {
                dst: Mem(Physical(A2), -8),
                src: Physical(T2)
            },
        ]
    );
}

#[test]
fn emit_copy_word() {
    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);

    code_gen.emit_copy_word(Reg(Physical(A0)), Reg(Physical(A1)), Physical(T1));
    code_gen.emit_copy_word(
        Reg(Physical(A0)),
        MemoryL(Mem(Physical(A1), 0)),
        Physical(T2),
    );
    code_gen.emit_copy_word(
        MemoryL(Mem(Physical(A0), 0)),
        Reg(Physical(A1)),
        Physical(T3),
    );
    code_gen.emit_copy_word(
        MemoryL(Mem(Physical(A0), 0)),
        MemoryL(Mem(Physical(A1), 8)),
        Physical(T4),
    );

    assert_eq!(
        code_gen.current_code,
        vec![
            Instruction::ArithI {
                op: Add,
                dst: Physical(A0),
                lhs: Physical(A1),
                rhs: 0
            },
            Instruction::Ld {
                src: Mem(Physical(A1), 0),
                dst: Physical(A0)
            },
            Instruction::Sd {
                dst: Mem(Physical(A0), 0),
                src: Physical(A1)
            },
            Instruction::Ld {
                src: Mem(Physical(A1), 8),
                dst: Physical(T4)
            },
            Instruction::Sd {
                dst: Mem(Physical(A0), 0),
                src: Physical(T4)
            },
        ]
    );
}

#[test]
fn emit_copy1() {
    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);

    code_gen.emit_copy(WORD_SIZE, Reg(Physical(A0)), Reg(Physical(A1)));
    code_gen.emit_copy(WORD_SIZE, Reg(Physical(A0)), MemoryL(Mem(Physical(A1), 0)));
    code_gen.emit_copy(WORD_SIZE, MemoryL(Mem(Physical(A0), 0)), Reg(Physical(A1)));
    code_gen.emit_copy(
        WORD_SIZE,
        MemoryL(Mem(Physical(A0), 0)),
        MemoryL(Mem(Physical(A1), 8)),
    );

    assert!(matches!(
            code_gen.current_code[..],
            [
                Instruction::ArithI {
                    op: Add,
                    dst: Physical(A0),
                    lhs: Physical(A1),
                    rhs: 0
                },
                Instruction::Ld {
                    src: Mem(Physical(A1), 0),
                    dst: Physical(A0)
                },
                Instruction::Sd {
                    dst: Mem(Physical(A0), 0),
                    src: Physical(A1)
                },
                Instruction::Ld {
                    src: Mem(Physical(A1), 8),
                    dst: Physical(r1)
                },
                Instruction::Sd {
                    dst: Mem(Physical(A0), 0),
                    src: Physical(r2)
                },
            ] if r1 == r2
    ));
}

#[test]
fn emit_copy2() {
    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);

    code_gen.emit_copy(
        2 * WORD_SIZE,
        MemoryL(Mem(Physical(A0), 0)),
        MemoryL(Mem(Physical(A1), 8)),
    );

    assert!(matches!(
            code_gen.current_code[..],
            [
                Instruction::Ld {
                    src: Mem(Physical(A1), 8),
                    dst: Physical(r1)
                },
                Instruction::Sd {
                    dst: Mem(Physical(A0), 0),
                    src: Physical(r2)
                },
                Instruction::Ld {
                    src: Mem(Physical(A1), 16),
                    dst: Physical(r3)
                },
                Instruction::Sd {
                    dst: Mem(Physical(A0), 8),
                    src: Physical(r4)
                },
            ] if r1 == r2 && r3 == r4
    ));
}

#[test]
fn size_of() {
    let p = dummy_program();
    let name2global = Map::new();
    let code_gen = CodeGen::new(&p, &name2global);

    assert_eq!(code_gen.size_of(&int_ty()), WORD_SIZE);
    assert_eq!(code_gen.size_of(&ptr_ty(int_ty())), WORD_SIZE);
    assert_eq!(
        code_gen.size_of(&ptr_ty(struct_ty(struct_id("node")))),
        WORD_SIZE
    );
    assert_eq!(
        code_gen.size_of(&struct_ty(struct_id("node"))),
        3 * WORD_SIZE
    );
}

#[test]
fn get_field_offset() {
    let p = dummy_program();
    let name2global = Map::new();
    let code_gen = CodeGen::new(&p, &name2global);
    let node = struct_id("node");
    let left = field_id("left", ptr_ty(struct_ty(struct_id("node"))));
    let right = field_id("right", ptr_ty(struct_ty(struct_id("node"))));
    let value = field_id("value", int_ty());

    assert_eq!(code_gen.get_field_offset(&node, &left), 0);
    assert_eq!(code_gen.get_field_offset(&node, &right), WORD_SIZE);
    assert_eq!(code_gen.get_field_offset(&node, &value), 2 * WORD_SIZE);
}

#[test]
fn get_pointee() {
    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);
    let loc1 = code_gen.get_pointee(Reg(Physical(A3)));
    let loc2 = code_gen.get_pointee(MemoryL(Mem(Virtual(1), -WORD_SIZE)));

    assert_eq!(loc1, MemoryL(Mem(Physical(A3), 0)));

    match loc2 {
        MemoryL(Mem(r, 0)) => assert_eq!(
            code_gen.current_code,
            vec![Instruction::Ld {
                dst: r,
                src: Mem(Virtual(1), -WORD_SIZE)
            },]
        ),
        _ => panic!("get_pointee did not return a location pointed to by a register."),
    }
}

#[test]
fn to_argument() {
    use lir::Operand::*;
    use Argument::*;

    let p = dummy_program();
    let name2global = Map::new();
    let code_gen = dummy_code_gen(&name2global, &p);

    let var_to_loc = [
        (
            var_id("a", int_ty(), Some(func_id("foo"))),
            Reg(Physical(A0)),
        ),
        (
            var_id("p", ptr_ty(int_ty()), Some(func_id("foo"))),
            Reg(Virtual(0)),
        ),
        (
            var_id("q", ptr_ty(int_ty()), Some(func_id("foo"))),
            Reg(Virtual(1)),
        ),
        (
            var_id(
                "r",
                ptr_ty(struct_ty(struct_id("node"))),
                Some(func_id("foo")),
            ),
            Reg(Virtual(2)),
        ),
        (var_id("x", int_ty(), Some(func_id("foo"))), Reg(Virtual(3))),
        (var_id("y", int_ty(), Some(func_id("foo"))), Reg(Virtual(4))),
    ];

    assert_eq!(code_gen.to_argument(&CInt(1)), Immediate(1));

    for (x, loc) in var_to_loc {
        assert_eq!(code_gen.to_argument(&Var(x)), Location(loc));
    }
}

#[test]
fn to_location() {
    use lir::Operand::*;

    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);
    let loc = code_gen.to_location(&CInt(3));

    assert!(matches!(loc, Reg(_)));

    let Reg(r) = loc else { panic!() };

    assert_eq!(
        code_gen.current_code,
        vec![Instruction::Li { dst: r, imm: 3 }]
    );

    code_gen.current_code.clear();

    let var_to_loc = [
        (
            var_id("a", int_ty(), Some(func_id("foo"))),
            Reg(Physical(A0)),
        ),
        (
            var_id("p", ptr_ty(int_ty()), Some(func_id("foo"))),
            Reg(Virtual(0)),
        ),
        (
            var_id("q", ptr_ty(int_ty()), Some(func_id("foo"))),
            Reg(Virtual(1)),
        ),
        (
            var_id(
                "r",
                ptr_ty(struct_ty(struct_id("node"))),
                Some(func_id("foo")),
            ),
            Reg(Virtual(2)),
        ),
        (var_id("x", int_ty(), Some(func_id("foo"))), Reg(Virtual(3))),
        (var_id("y", int_ty(), Some(func_id("foo"))), Reg(Virtual(4))),
    ];

    for (x, loc) in var_to_loc {
        assert_eq!(code_gen.to_location(&Var(x)), loc);
    }

    assert!(code_gen.current_code.is_empty());
}

#[test]
fn read_to_register() {
    use lir::Operand::*;

    let p = dummy_program();
    let name2global = Map::new();
    let mut code_gen = dummy_code_gen(&name2global, &p);
    let loc = code_gen.read_to_register(&CInt(3), Physical(S1));

    assert_eq!(loc, Physical(S1));
    assert_eq!(
        code_gen.current_code,
        vec![Instruction::Li {
            dst: Physical(S1),
            imm: 3
        }]
    );

    code_gen.current_code.clear();

    let var_to_loc = [
        (var_id("a", int_ty(), Some(func_id("foo"))), Physical(A0)),
        (
            var_id("p", ptr_ty(int_ty()), Some(func_id("foo"))),
            Virtual(0),
        ),
        (
            var_id("q", ptr_ty(int_ty()), Some(func_id("foo"))),
            Virtual(1),
        ),
        (
            var_id(
                "r",
                ptr_ty(struct_ty(struct_id("node"))),
                Some(func_id("foo")),
            ),
            Virtual(2),
        ),
        (var_id("x", int_ty(), Some(func_id("foo"))), Virtual(3)),
        (var_id("y", int_ty(), Some(func_id("foo"))), Virtual(4)),
    ];

    for (x, loc) in var_to_loc {
        assert_eq!(code_gen.read_to_register(&Var(x), Physical(S1)), loc);
    }
    assert!(code_gen.current_code.is_empty());

    let z = var_id("z", int_ty(), Some(func_id("foo")));
    code_gen
        .locals
        .insert(z.clone(), MemoryL(Mem(Physical(Fp), -16)));

    assert_eq!(
        code_gen.read_to_register(&Var(z), Physical(S1)),
        Physical(S1)
    );
    assert_eq!(
        code_gen.current_code,
        vec![Instruction::Ld {
            dst: Physical(S1),
            src: Mem(Physical(Fp), -16)
        }]
    );
}
