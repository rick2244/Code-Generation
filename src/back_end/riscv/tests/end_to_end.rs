// End-to-end backend tests.  These tests run the whole backend and check
// whether the compiled program behaves as expected.

use super::*;

static RUNTIME_FILE: &str = "runtime/rt.c";

// SECTION: helpers
//
// These helpers are for running the backend and for getting parts of the
// program commonly checked by the tests

// Parse given LIR program and runs the full codegen
fn compile_from_lir(program_text: &str) -> Result<Vec<u8>, String> {
    Ok(gen_asm(&greedy::reg_alloc(
        gen_code(
            &program_text
                .parse::<lir::Program>()
                .map_err(|e| format!("{:?}", e))?
                .validate()
                .map_err(|e| format!("{:?}", e))?,
        )
        .map_err(|e| format!("{:?}", e))?,
    )))
}

// Compile, link and run given LIR program.
//
// The success case of the return value is a tuple that contains:
// - the exit code of the program.
// - the standard output of the program.
// - the standard error of the program.
fn compile_and_run(program_text: &str) -> Result<(Option<i8>, String, String), String> {
    use std::process::*;

    let program = compile_from_lir(program_text)?;
    let mut asm_loc = tempfile::Builder::new()
        .suffix(".S")
        .tempfile()
        .map_err(|e| e.to_string())?;
    let exe_name = tempfile::Builder::new()
        .suffix(".exe")
        .tempfile()
        .map_err(|e| e.to_string())?
        .path()
        .to_str()
        .unwrap()
        .to_string();
    asm_loc
        .as_file_mut()
        .write_all(&program)
        .map_err(|e| e.to_string())?;

    let output = if cfg!(target_os = "macos") {
        // run the c compiler
        if !Command::new("riscv64-unknown-elf-gcc")
            .args([
                "-g",
                "-Wno-unused-command-line-argument",
                RUNTIME_FILE,
                asm_loc.path().to_str().unwrap(),
                "-o",
                &exe_name,
            ])
            .status()
            .map_err(|e| e.to_string())?
            .success()
        {
            return Err("Could not assemble and link the assembly program using gcc.".to_string());
        }

        // run the compiled program
        let mut proc = Command::new("spike");
        proc.args(["pk", &exe_name]).stdin(Stdio::null());
        let mut output = proc.output().map_err(|e| e.to_string())?;
        output.stdout = output.stdout.split_off(b"bbl loader\r\n".len());
        output
    } else {
        // run the c compiler
        if !Command::new("riscv64-unknown-linux-gnu-gcc")
            .args([
                "-g",
                "-Wno-unused-command-line-argument",
                RUNTIME_FILE,
                asm_loc.path().to_str().unwrap(),
                "-o",
                &exe_name,
            ])
            .status()
            .map_err(|e| e.to_string())?
            .success()
        {
            return Err("Could not assemble and link the assembly program using gcc.".to_string());
        }

        // run the compiled program
        let mut proc = Command::new("qemu-riscv64");
        proc.args([&exe_name]).stdin(Stdio::null());
        proc.output().map_err(|e| e.to_string())?
    };

    Ok((
        output.status.code().map(|n| n as i8),
        String::from_utf8(output.stdout).map_err(|e| e.to_string())?,
        String::from_utf8(output.stderr).map_err(|e| e.to_string())?,
    ))
}

fn expect_return_code(test_name: &str, expected_return_code: i8) {
    let read = |input_file: &str| {
        String::from_utf8(
            std::fs::read(input_file)
                .unwrap_or_else(|_| panic!("Could not read the input file {}", input_file)),
        )
        .expect("The input file does not contain valid utf-8 text")
    };

    let input_program = read(&format!("test-inputs/{test_name}.lir"));
    eprintln!("compiling & running {test_name}...");

    let (exit_code, stdout, stderr) = compile_and_run(&input_program).unwrap();

    assert_eq!(stdout, "");
    assert_eq!(stderr, "");
    assert_eq!(exit_code, Some(expected_return_code));
}

fn expect_output(test_name: &str, expected_output: &str, expected_return_code: i8) {
    let read = |input_file: &str| {
        String::from_utf8(
            std::fs::read(input_file)
                .unwrap_or_else(|_| panic!("Could not read the input file {}", input_file)),
        )
        .expect("The input file does not contain valid utf-8 text")
    };

    let input_program = read(&format!("test-inputs/{test_name}.lir"));
    eprintln!("compiling & running {test_name}...");

    let (exit_code, stdout, stderr) = compile_and_run(&input_program).unwrap();

    assert_eq!(stdout, expected_output);
    assert_eq!(stderr, "");
    assert_eq!(exit_code, Some(expected_return_code));
}

fn expect_error(test_name: &str, expected_error: &str) {
    let read = |input_file: &str| {
        String::from_utf8(
            std::fs::read(input_file)
                .unwrap_or_else(|_| panic!("Could not read the input file {}", input_file)),
        )
        .expect("The input file does not contain valid utf-8 text")
    };

    let input_program = read(&format!("test-inputs/{test_name}.lir"));
    eprintln!("compiling & running {test_name}...");

    let (exit_code, stdout, stderr) = compile_and_run(&input_program).unwrap();

    if cfg!(target_os = "macos") {
        assert_eq!(stdout, expected_error);
        assert_eq!(stderr, "");
    } else {
        assert_eq!(stderr, expected_error);
    }
    assert_ne!(exit_code, Some(0));
}

#[test]
fn arith() {
    expect_return_code("arith_non_div", -3);
    expect_return_code("arith_non_div2", 25);
    expect_return_code("arith_div_nonzero", 5);
}

#[test]
fn cmp() {
    expect_return_code("cmp", 28);
}

#[test]
fn copy() {
    expect_return_code("copy", 3);
}

#[test]
fn jump() {
    expect_return_code("jump", 7);
}

#[test]
fn branch() {
    expect_return_code("branch", 21);
}

#[test]
fn call() {
    expect_output("call_ext", "42\n", 0);
    expect_output("call_dir_simple", "10\n10\n", 0);
    expect_output("call_dir_one_arg", "12\n23\n", 0);
    expect_output("call_dir_only_return", "10\n10\n", 5);
}

#[test]
fn alloc() {
    expect_return_code("alloc_cmp", 1);
}

#[test]
fn alloc_load_store() {
    expect_return_code("alloc_load_store", 3);
    expect_return_code("alloc_load_store2", 42);
}

#[test]
fn alloc_invalid() {
    expect_error(
        "alloc_invalid",
        "Array length requested for allocation is invalid (either too large or negative).\n",
    );
}

#[test]
fn call3() {
    expect_return_code("call_dir_few_args", 23);
    expect_return_code("call_dir_many_args", 53);
    expect_return_code("call", 9);
    expect_return_code("call_ptr_args", 4);
    expect_return_code("multi-call", 25);
    expect_return_code("nested-call", 25);
    expect_return_code("recur", 24);
}

#[test]
fn gfp() {
    expect_return_code("gfp", 7);
    expect_return_code("gfp2", 47);
}

#[test]
fn gep() {
    expect_return_code("gep", 4);
    expect_error("gep-oob1", "Out-of-bounds array access.\n");
    expect_error("gep-oob2", "Out-of-bounds array access.\n");
}

#[test]
fn control_flow() {
    expect_return_code("if1", 5);
    expect_return_code("if4", 14);
    expect_return_code("while1", 5);
    expect_return_code("while2", 55);
    expect_return_code("while3", 110);
}

#[test]
fn pointers() {
    expect_return_code("new_deref", 1);
    expect_return_code("new_array", 3);
    expect_return_code("new_field", 7);
    expect_return_code("nested_ptr", 56);
    expect_return_code("nested_array", 56);
    expect_return_code("nested_field", 105);
}

#[test]
fn misc() {
    expect_return_code("tortoise_and_hare", 0);
    expect_output("nested_call_structs", "-90\n4\n4\n", 10);
    expect_output("fib1", "6\n5\n4\n3\n2\n1\n2\n3\n2\n1\n4\n3\n2\n1\n2\n", 8);
    expect_output("fib2", "6\n5\n4\n3\n2\n1\n2\n3\n2\n1\n4\n3\n2\n1\n2\n", 8);
}

#[test]
fn draw() {
    expect_output(
        "draw",
        r#"
+----------------------------------------------------------------------------------------------------+
|...........                                                                               ..........|
|..........                                                                                 .........|
|..........                                                                                 .........|
|..........                                                                                 .........|
|..........                                                                                 .........|
|.........                                                                                   ........|
|.........                                                                                   ........|
|........                                                                                     .......|
|.......                                                                                       ......|
|.....                                                                                           ....|
|.                                                                                                   |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                    ....................                    ....................                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|                                                                                                    |
|.                                                                                                   |
|.....                                                                                           ....|
|.......                                                                                       ......|
|........                                                                                     .......|
|.........                                                                                   ........|
|.........                                                                                   ........|
|..........                                                                                 .........|
|..........                                                                                 .........|
|..........                                                                                 .........|
|..........                                                                                 .........|
+----------------------------------------------------------------------------------------------------+
"#,
        0,
    );
}

#[test]
fn zero_init() {
    expect_return_code("if2", 15);
    expect_return_code("if3", 99);
}
