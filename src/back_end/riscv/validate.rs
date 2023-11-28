use super::*;

use PhysicalRegister::*;

/// Validate the program before register allocation.
pub fn validate(program: &Program<InfiniteRegister>) -> Result<(), ValidationError> {
    let mut errors = ValidationError::new();
    errors += check_registers(program);

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Check if the program uses any physical registers that are reserved for the
/// register allocator.
pub fn check_registers(program: &Program<InfiniteRegister>) -> ValidationError {
    let mut errors = ValidationError::new();
    let mut invalid_registers = Set::new();

    let registers_reserved_for_allocation =
        Set::from([S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11]);

    for r in program
        .functions
        .values()
        .flat_map(|f| f.basic_blocks.values())
        .flat_map(|bb| &bb.instructions)
        .flat_map(|insn| insn.used_registers())
    {
        if let Physical(r_physical) = r {
            if registers_reserved_for_allocation.contains(&r_physical) {
                invalid_registers.insert(r_physical);
            }
        }
    }

    for r in invalid_registers {
        errors.add_error(format!("Used register {} before register allocation", r));
    }

    errors
}
