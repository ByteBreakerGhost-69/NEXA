//! Runs a program from source to result, with a defined outcome even when the
//! compiler itself fails (SEM-007).

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::diagnostic::{Code, Diagnostic, ExceededLimit, Location, Stage};
use crate::hir::Program;
use crate::interpret::{self, Value};
use crate::{Options, RunLimits, check, parse};

type Result<T> = std::result::Result<T, Box<Diagnostic>>;

/// Stack reserved for each nested evaluation. The most expensive shape measured,
/// a call in the bound of a loop, used 2,296 bytes in a debug build and 421 in a
/// release build. `the_reserved_stack_is_large_enough` in `tests/run.rs` guards this.
const STACK_BYTES_PER_EVALUATION: u64 = if cfg!(debug_assertions) { 4096 } else { 1024 };

impl RunLimits {
    /// Address space to reserve. The system provides memory only as it is used.
    fn stack_bytes(&self) -> Option<usize> {
        let evaluation = self
            .max_evaluation_depth
            .checked_mul(STACK_BYTES_PER_EVALUATION)?;
        // Parsing and checking need less than 1 MiB under the default limits.
        usize::try_from(evaluation.checked_add(8 << 20)?).ok()
    }
}

/// Parses, checks, and runs one module.
///
/// The work happens on one thread with a stack sized for the limits. A panic in
/// any stage becomes `NEXA-INTERNAL-0001`; it never looks like a result.
pub fn execute(source: &[u8], options: &Options) -> Result<Value> {
    let no_stack = || {
        let configured = options.run_limits.max_evaluation_depth;
        Box::new(Diagnostic {
            code: Code::ResourceLimit,
            stage: Stage::Configuration,
            message: format!("No stack is available for max_evaluation_depth = {configured}"),
            location: Location::Unavailable("The limit is configured outside the source"),
            related: Vec::new(),
            limit: Some(ExceededLimit {
                name: "max_evaluation_depth",
                configured,
            }),
        })
    };
    let size = options.run_limits.stack_bytes().ok_or_else(no_stack)?;
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(size);
        let handle = thread.spawn_scoped(scope, || stages(source, options));
        let handle = handle.map_err(|_| no_stack())?;
        handle.join().unwrap_or_else(|_| Err(internal(Stage::Run)))
    })
}

fn stages(source: &[u8], options: &Options) -> Result<Value> {
    let module = guard(Stage::Parse, || parse(source, options))?;
    let program = guard(Stage::TypeCheck, || check(&module))?;
    guard(Stage::AfterTypeCheck, || {
        assert_invariants(&program, options.inject_fault);
        Ok(())
    })?;
    guard(Stage::Run, || interpret::run(&program, &options.run_limits))
}

fn guard<T>(stage: Stage, work: impl FnOnce() -> Result<T>) -> Result<T> {
    // Nothing that the closure touches is used after a panic.
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(internal(stage)))
}

fn internal(stage: Stage) -> Box<Diagnostic> {
    Box::new(Diagnostic {
        code: Code::Internal,
        stage,
        message: "The compiler failed; this is a defect in NEXA, not in the program".to_string(),
        location: Location::Unavailable("The failure is in the compiler"),
        related: Vec::new(),
        limit: None,
    })
}

fn assert_invariants(program: &Program, inject_fault: bool) {
    for function in &program.functions {
        assert!(function.parameter_count <= function.locals.len());
    }
    assert!(!inject_fault, "injected fault");
}
