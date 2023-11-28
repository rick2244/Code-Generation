//! End-to-end tests for the risc-v architecture.  These tests link the compiled
//! programs using GNU RISC-V toolchain and run them using QEMU on Linux and
//! spike on macOS.

use codegen::back_end::riscv::*;
use codegen::middle_end::lir;
use std::io::Write;

static RUNTIME_FILE: &str = "runtime/rt.c";

// SECTION: helpers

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

// SECTION: actual tests

#[test]
fn print_test() {
    let program = r#"
    extern print: (int) -> _
    fn main() -> int {
      entry:
        $call_ext print(1)
        $ret 0
    }
    "#;

    assert_eq!(
        compile_and_run(program).unwrap(),
        (Some(0), "1\n".to_owned(), "".to_owned())
    );
}

#[test]
fn zero_init_test() {
    let program = r#"
    struct foo {
      f1: int
      f2: int
      f3: int
      f4: int
    }

    g1: int
    g2: foo

    extern print: (int) -> _

    // Fill the stack with known values to check if it will be cleared on the
    // next function call.
    //
    // This function allocates the same types of variables as print_all, so it
    // needs to be changed if print_all needs more local variables or
    // parameters.
    fn fill_with_garbage(a:int) -> _ {
      let x1:int, x2:int, x3:int, f:foo, p: &foo, q: &int, _1: foo
      entry:
        x1 = $copy 1
        x2 = $copy 2
        x3 = $copy 3
        p = $alloc 1 [_1]
        q = $gfp p f1
        $store q 100
        q = $gfp p f2
        $store q 200
        q = $gfp p f3
        $store q 300
        q = $gfp p f4
        $store q 400
        a = $copy -1
        f = $load p
        $ret
    }

    fn print_all(a:int) -> _ {
      let x1:int, x2:int, x3:int, f:foo, p: &foo, q: &int, _2: foo
      entry:
        $call_ext print(x1)
        $call_ext print(x2)
        $call_ext print(x3)
        p = $alloc 1 [_2]
        $store p f
        q = $gfp p f1
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f2
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f3
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f4
        x1 = $load q
        $call_ext print(x1)
        $call_ext print(g1)
        $store p g2
        q = $gfp p f1
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f2
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f3
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f4
        x1 = $load q
        $call_ext print(x1)
        q = $alloc 1 [_1]
        x1 = $load q
        $call_ext print(x1)
        p = $alloc 1 [_1]
        q = $gfp p f1
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f2
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f2
        x1 = $load q
        $call_ext print(x1)
        q = $gfp p f2
        x1 = $load q
        $call_ext print(x1)
        $ret
    }

    fn main() -> int {
      let x:int
      entry:
        $call_dir fill_with_garbage(x) then bb1
      bb1:
        $call_dir print_all(x) then exit
      exit:
        $ret 0
    }
    "#;

    assert_eq!(
        compile_and_run(program).unwrap(),
        (Some(0), "0\n".repeat(17), "".to_owned())
    );
}

#[test]
fn out_of_bounds_overflow() {
    let program = r#"
    extern print: (int) -> _

    fn idx(x: &int, y: int) -> int {
      let a: int
      entry:
        x = $gep x y
        a = $load x
        $ret a
    }

    fn main() -> int {
    let p:&int, x:int, q: &int
    entry:
      p = $alloc 10 [_1]
      $store p 3
      q = $gep p 1
      $store q 4
      x = $call_dir idx(p, 1) then bb1
    bb1:
      $call_ext print(x)
      x = $call_dir idx(p, 0) then bb2
    bb2:
      $call_ext print(x)
      x = $call_dir idx(p, 11) then exit
    exit:
      $call_ext print(x)
      $ret 0
    }
    "#;

    if cfg!(target_os = "macos") {
        assert_eq!(
            compile_and_run(program).unwrap(),
            (
                Some(1),
                "4\n3\nOut-of-bounds array access.\n".to_owned(),
                "".to_owned(),
            )
        );
    } else {
        assert_eq!(
            compile_and_run(program).unwrap(),
            (
                Some(1),
                "4\n3\n".to_owned(),
                "Out-of-bounds array access.\n".to_owned()
            )
        );
    }
}

#[test]
fn out_of_bounds_underflow() {
    let program = r#"
    extern print: (int) -> _

    fn idx(x: &int, y: int) -> int {
      let a: int
      entry:
        x = $gep x y
        a = $load x
        $ret a
    }

    fn main() -> int {
    let p:&int, x:int, q: &int
    entry:
      p = $alloc 10 [_1]
      $store p 3
      q = $gep p 1
      $store q 4
      x = $call_dir idx(p, 1) then bb1
    bb1:
      $call_ext print(x)
      x = $call_dir idx(p, 0) then bb2
    bb2:
      $call_ext print(x)
      x = $call_dir idx(p, -1) then exit
    exit:
      $call_ext print(x)
      $ret 0
    }
    "#;

    if cfg!(target_os = "macos") {
        assert_eq!(
            compile_and_run(program).unwrap(),
            (
                Some(1),
                "4\n3\nOut-of-bounds array access.\n".to_owned(),
                "".to_owned(),
            )
        );
    } else {
        assert_eq!(
            compile_and_run(program).unwrap(),
            (
                Some(1),
                "4\n3\n".to_owned(),
                "Out-of-bounds array access.\n".to_owned()
            )
        );
    }
}

#[test]
fn alloc_negative_array_size() {
    let program = r#"
    extern print: (int) -> _

    fn main() -> int {
    let p:&int
    entry:
      p = $alloc -1 [_1]
      $jump exit

    exit:
      $ret 0
    }
    "#;

    if cfg!(target_os = "macos") {
        assert_eq!(
        compile_and_run(program).unwrap(),
        (
            Some(1),
            "Array length requested for allocation is invalid (either too large or negative).\n"
                .to_owned(),
            "".to_owned(),
        )
    );
    } else {
        assert_eq!(
        compile_and_run(program).unwrap(),
        (
            Some(1),
            "".to_owned(),
            "Array length requested for allocation is invalid (either too large or negative).\n"
                .to_owned()
        )
    );
    }
}
