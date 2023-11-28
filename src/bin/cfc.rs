// The compiler for CFlat code.

use clap::Parser;
use codegen::back_end::riscv;
use codegen::middle_end::lir;
use derive_more::Display;
use std::str::FromStr;

// Input/output file types
#[derive(Display, Clone, Copy, PartialEq, Eq)]
enum FileType {
    Lir,
    Asm,
}

// File names with associated file types.  This is used for determining input
// and output file types from file names.  The actual functionality is
// implemented in the `from_str` trait function.
#[derive(Clone)]
struct File {
    typ: FileType,
    name: String,
}

impl FromStr for File {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        use FileType::*;

        let name = String::from(s);
        let typ = s.rsplit_once('.').and_then(|(_, extension)| match extension {
            "lir" => Some(Lir),
            "S" | "s" | "asm" => Some(Asm),
            _ => None,
        }).ok_or_else(|| format!("Expected a file name with one of the following extensions: lir, S, s, asm. Got {}", s))?;

        Ok(File { typ, name })
    }
}

// Command-line arguments
#[derive(Parser)]
#[command(version, about)]
struct Args {
    input_file: File,
    output_file: File,
}

pub fn main() {
    let args = Args::parse();
    let input_file = args.input_file.name.as_str();
    let output_file = args.output_file.name.as_str();

    let input_string = String::from_utf8(
        std::fs::read(input_file)
            .unwrap_or_else(|_| panic!("Could not read the input file {}", input_file)),
    )
    .expect("The input file does not contain valid utf-8 text");

    let program: lir::Program = match args.input_file.typ {
        FileType::Lir => input_string.parse().unwrap(),
        FileType::Asm => panic!("The input file cannot be an assembly program."),
    };

    let output = match args.output_file.typ {
        FileType::Lir => program.to_string().into_bytes(),
        FileType::Asm => {
            let initial_asm_program = riscv::gen_code(&program.validate().unwrap()).unwrap();
            let finite_reg_program = riscv::greedy::reg_alloc(initial_asm_program);
            riscv::gen_asm(&finite_reg_program)
        }
    };

    std::fs::write(output_file, output).unwrap_or_else(|_| {
        panic!(
            "Failed to write to the optimized program to the output file: {}",
            output_file
        )
    });
}
