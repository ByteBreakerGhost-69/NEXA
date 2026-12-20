//! Cranelift backend: builds IR in memory and writes an object file in-process.

use std::collections::{BTreeSet, HashMap};

use cranelift::codegen::ir::{self, SourceLoc};
use cranelift::codegen::{Context, isa, settings};
use cranelift::prelude::*;
use cranelift_module::{FuncId, Linkage, Module as _, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use nexa::Span;
use nexa::ast::{Function, Type as T};

use crate::lower::{self, Emit, OVERFLOW, ZERO_DIVISOR};

struct Emitter<'f, 'm> {
    b: FunctionBuilder<'f>,
    module: &'m mut ObjectModule,
    functions: &'m HashMap<String, FuncId>,
    trap: FuncId,
    requested: BTreeSet<u32>,
}

fn clif(of: T) -> ir::Type {
    match of {
        T::I64 => types::I64,
        T::F64 => types::F64,
        T::Bool => types::I8,
        T::String | T::Unit => panic!("not a spike value type"),
    }
}

impl Emitter<'_, '_> {
    /// Calls `nexa_trap` when `failed` is true and continues otherwise.
    fn guard(&mut self, failed: Value, code: i64, span: Span) {
        let (bad, good) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(bad);
        self.b.ins().brif(failed, bad, &[], good, &[]);
        self.b.switch_to_block(bad);
        let trap = self.module.declare_func_in_func(self.trap, self.b.func);
        let arguments = [code, span.start as i64, span.end as i64];
        let arguments = arguments.map(|a| self.b.ins().iconst(types::I64, a));
        self.b.ins().call(trap, &arguments);
        self.b.ins().trap(TrapCode::unwrap_user(1));
        self.b.switch_to_block(good);
    }
}

impl Emit for Emitter<'_, '_> {
    type Value = Value;
    type Block = ir::Block;
    type Slot = Variable;

    fn location(&mut self, span: Span) {
        // A location is one opaque u32. Here it is the byte offset.
        self.requested.insert(span.start as u32);
        self.b.set_srcloc(SourceLoc::new(span.start as u32));
    }
    fn integer(&mut self, value: i64) -> Value {
        self.b.ins().iconst(types::I64, value)
    }
    fn float(&mut self, value: f64) -> Value {
        self.b.ins().f64const(value)
    }
    fn boolean(&mut self, value: bool) -> Value {
        self.b.ins().iconst(types::I8, i64::from(value))
    }
    fn checked(&mut self, op: &str, a: Value, b: Value, span: Span) -> Value {
        let (value, overflow) = match op {
            "+" => self.b.ins().sadd_overflow(a, b),
            "-" => self.b.ins().ssub_overflow(a, b),
            _ => self.b.ins().smul_overflow(a, b),
        };
        self.guard(overflow, OVERFLOW, span);
        value
    }
    fn divide(&mut self, op: &str, a: Value, b: Value, span: Span) -> Value {
        let zero = self.b.ins().icmp_imm_s(IntCC::Equal, b, 0);
        self.guard(zero, ZERO_DIVISOR, span);
        if op == "%" {
            // Defined for every remaining input; i64::MIN % -1 is 0.
            return self.b.ins().srem(a, b);
        }
        let minimum = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
        let minus_one = self.b.ins().icmp_imm_s(IntCC::Equal, b, -1);
        let overflow = self.b.ins().band(minimum, minus_one);
        self.guard(overflow, OVERFLOW, span);
        self.b.ins().sdiv(a, b)
    }
    fn float_op(&mut self, op: &str, a: Value, b: Value) -> Value {
        match op {
            "+" => self.b.ins().fadd(a, b),
            "-" => self.b.ins().fsub(a, b),
            "*" => self.b.ins().fmul(a, b),
            _ => self.b.ins().fdiv(a, b),
        }
    }
    fn float_negate(&mut self, a: Value) -> Value {
        self.b.ins().fneg(a)
    }
    fn not(&mut self, a: Value) -> Value {
        self.b.ins().bxor_imm_s(a, 1)
    }
    fn compare(&mut self, op: &str, of: T, a: Value, b: Value) -> Value {
        if of == T::F64 {
            let condition = match op {
                "==" => FloatCC::Equal,
                "!=" => FloatCC::NotEqual,
                "<" => FloatCC::LessThan,
                "<=" => FloatCC::LessThanOrEqual,
                ">" => FloatCC::GreaterThan,
                _ => FloatCC::GreaterThanOrEqual,
            };
            return self.b.ins().fcmp(condition, a, b);
        }
        let condition = match op {
            "==" => IntCC::Equal,
            "!=" => IntCC::NotEqual,
            "<" => IntCC::SignedLessThan,
            "<=" => IntCC::SignedLessThanOrEqual,
            ">" => IntCC::SignedGreaterThan,
            _ => IntCC::SignedGreaterThanOrEqual,
        };
        self.b.ins().icmp(condition, a, b)
    }
    fn call(&mut self, name: &str, arguments: &[Value]) -> Option<Value> {
        let id = self.functions[name];
        let callee = self.module.declare_func_in_func(id, self.b.func);
        let call = self.b.ins().call(callee, arguments);
        self.b.inst_results(call).first().copied()
    }
    fn slot(&mut self, of: T) -> Variable {
        self.b.declare_var(clif(of))
    }
    fn store(&mut self, slot: Variable, value: Value) {
        self.b.def_var(slot, value);
    }
    fn load(&mut self, slot: Variable) -> Value {
        self.b.use_var(slot)
    }
    fn block(&mut self) -> ir::Block {
        self.b.create_block()
    }
    fn enter(&mut self, block: ir::Block) {
        self.b.switch_to_block(block);
    }
    fn jump(&mut self, to: ir::Block) {
        self.b.ins().jump(to, &[]);
    }
    fn branch(&mut self, condition: Value, then: ir::Block, otherwise: ir::Block) {
        self.b.ins().brif(condition, then, &[], otherwise, &[]);
    }
    fn give_back(&mut self, value: Option<Value>) {
        self.b.ins().return_(value.as_slice());
    }
}

pub struct Output {
    pub object: Vec<u8>,
    /// Distinct source offsets given to Cranelift, and those still on machine code.
    pub locations: [usize; 2],
}

pub fn compile(all: &[&Function], target: &str) -> Output {
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").unwrap();
    let isa = isa::lookup_by_name(target).expect("a supported target");
    let isa = isa.finish(settings::Flags::new(flags)).unwrap();
    let builder = ObjectBuilder::new(isa, "nexa", default_libcall_names()).unwrap();
    let mut module = ObjectModule::new(builder);

    let mut signature = module.make_signature();
    signature.params = vec![AbiParam::new(types::I64); 3];
    let trap = module
        .declare_function("nexa_trap", Linkage::Import, &signature)
        .unwrap();

    let mut functions = HashMap::new();
    let mut signatures = Vec::new();
    for f in all {
        let mut signature = module.make_signature();
        let parameters = f.parameters.iter();
        signature.params = parameters
            .map(|p| AbiParam::new(clif(p.type_name.kind)))
            .collect();
        if f.return_type.kind != T::Unit {
            signature.returns = vec![AbiParam::new(clif(f.return_type.kind))];
        }
        let name = format!("f_{}", f.name.text);
        let id = module
            .declare_function(&name, Linkage::Local, &signature)
            .unwrap();
        functions.insert(f.name.text.to_string(), id);
        signatures.push(signature);
    }

    let mut locations = BTreeSet::new();
    let mut requested = BTreeSet::new();
    let mut builder_context = FunctionBuilderContext::new();
    for (f, signature) in all.iter().zip(signatures) {
        let mut context = Context::new();
        context.func.signature = signature;
        let mut b = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let parameters = b.block_params(entry).to_vec();
        let mut emitter = Emitter {
            b,
            module: &mut module,
            functions: &functions,
            trap,
            requested: BTreeSet::new(),
        };
        lower::function(all, f, &parameters, &mut emitter);
        emitter.b.seal_all_blocks();
        let config = emitter.module.target_config();
        requested.append(&mut emitter.requested);
        emitter.b.finalize(config);
        let id = functions[&*f.name.text];
        module.define_function(id, &mut context).unwrap();
        let code = context.compiled_code().unwrap();
        // Offsets are stored relative to the function's first location.
        let base = context.func.params.base_srcloc();
        let mapped = code.buffer.get_srclocs_sorted().iter();
        let offsets = mapped.map(|m| match m.loc.is_rel() {
            true => m.loc.relocate(base),
            false => m.loc.as_abs(),
        });
        locations.extend(offsets.filter(|l| !l.is_default()).map(|l| l.bits()));
    }
    export_main(&mut module, all, &functions);
    Output {
        object: module.finish().emit().unwrap(),
        locations: [requested.len(), locations.len()],
    }
}

/// `nexa_main` returns the bits of the result of `main` as an integer.
fn export_main(module: &mut ObjectModule, all: &[&Function], functions: &HashMap<String, FuncId>) {
    let main = all.iter().find(|f| f.name.text == "main").expect("main");
    let mut signature = module.make_signature();
    signature.returns = vec![AbiParam::new(types::I64)];
    let id = module
        .declare_function("nexa_main", Linkage::Export, &signature)
        .unwrap();
    let mut context = Context::new();
    context.func.signature = signature;
    let mut builder_context = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut context.func, &mut builder_context);
    let entry = b.create_block();
    b.switch_to_block(entry);
    let callee = module.declare_func_in_func(functions["main"], b.func);
    let call = b.ins().call(callee, &[]);
    let value = b.inst_results(call)[0];
    let bits = match main.return_type.kind {
        T::F64 => b.ins().bitcast(types::I64, ir::MemFlagsData::new(), value),
        T::Bool => b.ins().uextend(types::I64, value),
        _ => value,
    };
    b.ins().return_(&[bits]);
    b.seal_all_blocks();
    b.finalize(module.target_config());
    module.define_function(id, &mut context).unwrap();
}
