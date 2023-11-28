# C-Flat

A soundly-typed C-like language. This repository contains the starter code for
the code generation assignment.

**See Canvas for the due dates**

The goals of this assignment are:

1. To finish having a working compiler that can take programs in a high-level
   language and produce assembly code that can run on a physical chip.
2. To understand the following by implementing them as part of the backend:
   - how objects are laid out in memory,
   - how variables are mapped to registers,
   - how the call stack is built from primitive components,
   - how high-level instructions (e.g., `$alloc` and `$call`) are broken down.
3. To see how the backend is similar to an interpreter by implementing one.

All tests for this assignment use LIR programs as inputs, so you don't need any
of the previous assignments.

## Compiler correctness

You should consult the C♭ semantics document to make sure that your backend
produces correct RISC-V programs (i.e., it preserves the semantics).
You should also use the RISC-V spec .

### Validation

The test inputs are valid LIR programs.

## Directory structure

By this point, you should have been familiar with the overall directory
structure of the compiler.  We are going to focus only on src/back_end.  Here is
a short description of each file:



```
├── riscv                    //
│   ├── asm_out.rs           //  Final clean-up phase.
│   ├── code_gen.rs          //  The code generator.  Most of your code goes here.
│   ├── reg_alloc            //  Register allocator 
│   │   ├── greedy.rs        //  Default register allocator.  Not very smart.
│   │   ├── mod.rs           //
│   │   └── spill_all.rs     //  A test allocator that doesn't use any saved registers.
│   ├── tests                //
│   │   ├── code_gen.rs      //  Tests for CodeGen helpers
│   │   ├── end_to_end.rs    //  End-to-end backend tests.
│   │   │                    //  This is the bulk of the test suite.
│   │   └── instruction.rs   //  Tests for Instruction helpers
│   ├── tests.rs             //  Test helpers
│   └── validate.rs          //  Backend-specific validation.
└── riscv.rs                 //  Overall definitions for data types.
                             //  You need to implement some methods in Instruction.
```

- Read all the comments above, and familiarize yourself with the project
  structure.  You will need to understand data structures that are spread over
  different files.

- See the lowering README if you aren't familiar with how LIR programs are
  represented in the compiler.

**Do not delete or change any of the files in the root of the project directory,
unless I explicitly told you so.  That may cause your project not to build.**

### LIR

**For the LIR reference, see the IR generation lecture notes.**

You should be intimately familiar with LIR by this point.  See previous
assignments' README and the lecture notes (both the tablet PDFs and the ones on
the website).

## What you *don't* need to implement

- Ignore the `Phi` instruction everywhere.

## What you need to implement

I recommend following the order below (you can skip stuff when you are doing the
assignments out of order):

- `Instruction` helpers.
- `CodeGen` helpers.
- `$copy`, `$arith`, `$cmp`, `$jump`, `$branch`.
- Extern and direct calls with 0-1 arguments and 0-1 return values that are all
  1-word large (most of this is in `emit_call`).
- `$alloc` without error-handling.
- `$load`, `$store`. **If you are done up to this point, you get 1 point for the
  assignment.**
- `$gfp`.
- error handling for `$alloc`.
- `$gep`.
- rest of the `$call` cases.

## Tips & gotchas

- Word means 8 bytes, use the constant `WORD_SIZE`.
- You can emit `Comment` instructions that are printed in the final output.  Use
  them.
- You can print the used stack space at different points to see if it is
  properly calculated.

## Test cases

You have 2 kinds of tests:
- Small tests for helpers.  These are not graded, but they are there to help you
  implement the helpers correctly.
- End-to-end tests for the code generator.  These tests do the following:
  - read the input LIR program from `test-inputs/`.
  - run the back-end on it to get the assembly code.
  - assemble and link the code with the runtime using RISC-V GCC.
  - run the code under QEMU and capture the output.
  - compare stderr, stdout and the return code with the expected values.
  
### A note for macOS users

If you install spike and the RISC-V toolchain, you can also run tests on your
own computer.  The test suite tries using those if you are on a Mac.  However,
**you are on your own if you use this for testing.**

### Extra credit assignments

There are no tests for copy propagation.  There are only a small set of tests
for inlining.  You need to write your own tests for the extra credit
assignments.

## Testing your code

You can run all tests you are given by running `cargo test`.  You can run
specific tests by giving a substring to `cargo test`.  For example,

- you can run the `accept1` test using the command `cargo test ::accept1`.
- you can run all `accept` and `run_till_accept` tests using the command `cargo
  test accept`.

- See the Grading section for how grading works.

## Running your code on an input file

You can run `cfc` using Cargo just like the lowering assignment.  The copy of
`cfc` you are given works only on LIR programs.  You can modify it to take C♭
programs as inputs too, you need to copy the front-end from last assignment.
The assembly files are expected to have the extension `.S`.  For example, if you
want to run your back-end on `test.lir` and save the output to `test.S`, run:

```
cargo run --bin cfc -- test.lir test.S
```

Then, you can run GCC to link this file with the runtime.  If you are on
`griffin`, you can use:

```
gcc-riscv64 -g runtime/rt.c test.S -o test.exe
```

Now, you can run QEMU on this program:

```
qemu-riscv64 test.exe ; echo $?
```

`echo $?` is going to print the return code of the program.  You can skip it if
you aren't interested in that.

## Running GDB on the resulting RISC-V program

Watch the lecture recordings where I do this.  In summary, you need to:

1. Run QEMU with a GDB server (using the `-g` argument with a port number > 1024).
2. Run GDB (with RISC-V support, like `gdb-riscv64` on `griffin`).
3. In GDB, use `target remote localhost:<the port number you picked>`.
4. Optionally, use the `file` command in GDB to see the locations in the
   assembly file.
5. Then, you can set breakpoints and run `continue` to run the program.

## Reference compiler

There is a reference implementation on vlab machines that you can use and
compare against your compiler.  It is `~memre/cfc`.  You can run it like how you
run your programs (except there is no `--`).  See previous assignment READMEs
for how to run such tools.

**The reference compiler will be updated on 12/4.**

### Why am I seeing all these warnings?

The helpers aren't used without your implementation.  As you implement the
project, you will use them and the warnings will go away.  If you come up with a
solution that doesn't use some of the helpers, you can remove the helpers that
you don't use.

## Debugging your program

If you build your program in debug mode (which is the default), then you can use
a debugger like GDB and LLDB.

I also recommend writing regression tests as you discover bugs.

## rustfmt

Starting with this assignment, your code must be properly formatted (otherwise,
you get an automatic 0).  You can do this easily by running `cargo fmt` **after
you save your changes, and before committing them.** So, you don't need to
format anything manually.  The autograder will check if there are any formatting
issues in your code.

This is standard practice in software engineering, to make sure there is one
consistent style across different people's contributions to the same code base.
You are starting to have a large code base, so this is useful for making your
code readable by the instructional staff, as well as you one week later.

## Grading

Overall, you need the same formatting and clippy requirements as previous
assignments:

- for 1/2: have your code properly formatted (see the rustfmt section).
- for 2/2: fix all rustc and clippy warnings in your code.

For the first point, your code needs to pass the following tests: `arith`,
`cmp`, `copy`, `jump`, `branch`, `call` (this covers only simple enough cases of
`$call` needed for `alloc`), `alloc`, `alloc_load_store`.

For the second point, it also needs to pass all other tests in `end_to_end.rs`
except for `zero_init`.

There are no hidden or random tests.

### Extra credit

Following parts of the compiler are extra credit (1 point total):

- Many (> 8) arguments.
- Large return values.
- Large arguments.
- Large local variables.
- Complex programs.
- Zero initialization.

Here, "large" means "> 1 word".

Following tests are part of the extra credit: `tests/riscv.rs` in the repository
root directory, `zero_init`.

I'll release the rest of the extra credit test suite on the week of 12/4.

### Automatic 0

Under the following circumstances, you'll automatically get a 0:
- If your code does not compile.
- If your code does not finish running within the allocated time limit (20
  minutes) on the Docker container.  **This includes the programs your compiler
  produces.  So, if your compiler generates a program with an infinite loop you
  get a 0.**
- If you encode the test cases in your solution rather than fixing the bugs they
  expose.

### The autograder

**The autograder for assignment will be released by the end of the week of 12/4.**

The autograder will use only `riscv.rs` and `code_gen.rs`.  You can create new
modules under `optimization` or `analysis`.  Make sure not to change anything
else.

Also, the autograder will run the program in **release mode** for performance,
so that your solution is less likely to time out.  Normally, the debug vs
release mode shouldn't affect your program's behavior (except that unintended
integer overflows crash the program in debug mode), but I recommend testing your
program in release mode.  See the Cargo manual on how to build in release mode.

### Interactive grading

After you are done with the assignment, you can schedule a 15 minute grading
session with me, and you will explain your solution along with my follow-up
questions:
- If your answers are satisfactory, you will pass interactive grading.
- If your answer is unsatisfactory (you cannot explain _why_ your code works,
  and the alternatives you explored), you will _not_ pass interactive grading.

**See the syllabus for the number of interactive grading sessions to pass for
each grade level.**
