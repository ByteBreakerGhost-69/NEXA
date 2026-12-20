//! LLVM backend: writes textual IR, which `opt` and `llc` turn into an object file.

use std::fmt::Write;

use nexa::Span;
use nexa::ast::{Function, Type as T};
use nexa::line_column;

use crate::lower::{self, Emit, OVERFLOW, ZERO_DIVISOR};

struct Emitter<'m> {
    source: &'m [u8],
    all: &'m [&'m Function<'m>],
    /// Operand texts; a value is an index into this list.
    values: Vec<String>,
    /// Stack slots, gathered in the entry block so that `opt` can promote them.
    slots: String,
    body: String,
    types: Vec<&'static str>,
    blocks: usize,
    metadata: &'m mut Vec<String>,
    scope: usize,
    debug: String,
}

fn llvm(of: T) -> &'static str {
    match of {
        T::I64 => "i64",
        T::F64 => "double",
        T::Bool => "i1",
        T::Unit => "void",
        T::String => panic!("not a spike value type"),
    }
}

impl Emitter<'_> {
    fn value(&mut self, text: String) -> usize {
        self.values.push(text);
        self.values.len() - 1
    }

    /// Writes an instruction that produces a value.
    fn define(&mut self, instruction: String) -> usize {
        let name = format!("%v{}", self.values.len());
        writeln!(self.body, "  {name} = {instruction}{}", self.debug).unwrap();
        self.value(name)
    }

    fn operate(&mut self, op: &str, a: usize, b: usize) -> usize {
        let text = format!("{op} {}, {}", self.values[a], self.values[b]);
        self.define(text)
    }

    fn guard(&mut self, failed: usize, code: i64, span: Span) {
        let (bad, good) = (self.block(), self.block());
        self.branch(failed, bad, good);
        self.enter(bad);
        writeln!(
            self.body,
            "  call void @nexa_trap(i64 {code}, i64 {}, i64 {}){}\n  unreachable",
            span.start, span.end, self.debug
        )
        .unwrap();
        self.enter(good);
    }
}

impl Emit for Emitter<'_> {
    type Value = usize;
    type Block = usize;
    type Slot = usize;

    fn location(&mut self, span: Span) {
        let (line, column) = line_column(self.source, span.start);
        let scope = self.scope;
        let id = self.metadata.len();
        self.metadata.push(format!(
            "!DILocation(line: {line}, column: {column}, scope: !{scope})"
        ));
        // `!nexa` stands for NEXA facts, such as a unit, carried by an instruction.
        self.debug = format!(", !dbg !{id}, !nexa !0");
    }
    fn integer(&mut self, value: i64) -> usize {
        self.value(value.to_string())
    }
    fn float(&mut self, value: f64) -> usize {
        self.value(format!("0x{:016X}", value.to_bits()))
    }
    fn boolean(&mut self, value: bool) -> usize {
        self.value(value.to_string())
    }
    fn checked(&mut self, op: &str, a: usize, b: usize, span: Span) -> usize {
        let name = match op {
            "+" => "sadd",
            "-" => "ssub",
            _ => "smul",
        };
        let (a, b) = (&self.values[a], &self.values[b]);
        let pair = self.define(format!(
            "call {{i64, i1}} @llvm.{name}.with.overflow.i64(i64 {a}, i64 {b})"
        ));
        let pair = self.values[pair].clone();
        let overflow = self.define(format!("extractvalue {{i64, i1}} {pair}, 1"));
        self.guard(overflow, OVERFLOW, span);
        self.define(format!("extractvalue {{i64, i1}} {pair}, 0"))
    }
    fn divide(&mut self, op: &str, a: usize, b: usize, span: Span) -> usize {
        let divisor = self.values[b].clone();
        let zero = self.define(format!("icmp eq i64 {divisor}, 0"));
        self.guard(zero, ZERO_DIVISOR, span);
        let minus_one = self.define(format!("icmp eq i64 {divisor}, -1"));
        if op == "%" {
            // `srem i64::MIN, -1` is undefined behavior in LLVM. The result for a
            // divisor of -1 is always 0, as it is for 1.
            let minus_one = self.values[minus_one].clone();
            let safe = self.define(format!("select i1 {minus_one}, i64 1, i64 {divisor}"));
            return self.operate("srem i64", a, safe);
        }
        let dividend = self.values[a].clone();
        let minimum = self.define(format!("icmp eq i64 {dividend}, {}", i64::MIN));
        let overflow = self.operate("and i1", minimum, minus_one);
        self.guard(overflow, OVERFLOW, span);
        self.operate("sdiv i64", a, b)
    }
    fn float_op(&mut self, op: &str, a: usize, b: usize) -> usize {
        // No fast-math flags: strict IEEE 754 results.
        let name = match op {
            "+" => "fadd double",
            "-" => "fsub double",
            "*" => "fmul double",
            _ => "fdiv double",
        };
        self.operate(name, a, b)
    }
    fn float_negate(&mut self, a: usize) -> usize {
        let text = format!("fneg double {}", self.values[a]);
        self.define(text)
    }
    fn not(&mut self, a: usize) -> usize {
        let text = format!("xor i1 {}, true", self.values[a]);
        self.define(text)
    }
    fn compare(&mut self, op: &str, of: T, a: usize, b: usize) -> usize {
        let condition = match (op, of) {
            ("==", T::F64) => "fcmp oeq",
            ("!=", T::F64) => "fcmp une",
            ("<", T::F64) => "fcmp olt",
            ("<=", T::F64) => "fcmp ole",
            (">", T::F64) => "fcmp ogt",
            (_, T::F64) => "fcmp oge",
            ("==", _) => "icmp eq",
            ("!=", _) => "icmp ne",
            ("<", _) => "icmp slt",
            ("<=", _) => "icmp sle",
            (">", _) => "icmp sgt",
            _ => "icmp sge",
        };
        self.operate(&format!("{condition} {}", llvm(of)), a, b)
    }
    fn call(&mut self, name: &str, arguments: &[usize]) -> Option<usize> {
        let callee = self.all.iter().find(|f| f.name.text == name).unwrap();
        let parameters = callee.parameters.iter();
        let arguments: Vec<_> = parameters
            .zip(arguments)
            .map(|(p, a)| format!("{} {}", llvm(p.type_name.kind), self.values[*a]))
            .collect();
        let result = callee.return_type.kind;
        let call = format!(
            "call {} @\"f_{name}\"({})",
            llvm(result),
            arguments.join(", ")
        );
        if result == T::Unit {
            writeln!(self.body, "  {call}{}", self.debug).unwrap();
            return None;
        }
        Some(self.define(call))
    }
    fn slot(&mut self, of: T) -> usize {
        let id = self.types.len();
        self.types.push(llvm(of));
        writeln!(self.slots, "  %s{id} = alloca {}", llvm(of)).unwrap();
        id
    }
    fn store(&mut self, slot: usize, value: usize) {
        let (of, value) = (self.types[slot], &self.values[value]);
        writeln!(self.body, "  store {of} {value}, ptr %s{slot}").unwrap();
    }
    fn load(&mut self, slot: usize) -> usize {
        let text = format!("load {}, ptr %s{slot}", self.types[slot]);
        let debug = std::mem::take(&mut self.debug);
        let value = self.define(text);
        self.debug = debug;
        value
    }
    fn block(&mut self) -> usize {
        self.blocks += 1;
        self.blocks
    }
    fn enter(&mut self, block: usize) {
        writeln!(self.body, "b{block}:").unwrap();
    }
    fn jump(&mut self, to: usize) {
        writeln!(self.body, "  br label %b{to}").unwrap();
    }
    fn branch(&mut self, condition: usize, then: usize, otherwise: usize) {
        let condition = &self.values[condition];
        writeln!(
            self.body,
            "  br i1 {condition}, label %b{then}, label %b{otherwise}"
        )
        .unwrap();
    }
    fn give_back(&mut self, value: Option<usize>) {
        match value {
            None => writeln!(self.body, "  ret void").unwrap(),
            Some(value) => {
                // The value's type is the function's return type in well-typed source.
                let value = self.values[value].clone();
                writeln!(self.body, "  ret RETURN {value}").unwrap();
            }
        }
    }
}

pub fn emit(all: &[&Function], source: &[u8], target: &str, export: bool) -> String {
    let mut metadata: Vec<String> = [
        "!{!\"unit\", !\"example\"}",
        "distinct !DICompileUnit(language: DW_LANG_C, file: !2, emissionKind: LineTablesOnly)",
        "!DIFile(filename: \"program.nx\", directory: \".\")",
        "!{i32 2, !\"Debug Info Version\", i32 3}",
        "!{i32 7, !\"Dwarf Version\", i32 4}",
        "!DISubroutineType(types: !{})",
    ]
    .map(String::from)
    .into();
    let mut text = format!(
        "target triple = \"{target}\"\n\
         declare void @nexa_trap(i64, i64, i64) cold noreturn nounwind\n"
    );
    for name in ["sadd", "ssub", "smul"] {
        writeln!(
            text,
            "declare {{i64, i1}} @llvm.{name}.with.overflow.i64(i64, i64)"
        )
        .unwrap();
    }
    for f in all {
        let (line, _) = line_column(source, f.node.span.start);
        let scope = metadata.len();
        metadata.push(format!(
            "distinct !DISubprogram(name: \"{}\", scope: !2, file: !2, line: {line}, type: !5, unit: !1, spFlags: DISPFlagDefinition)",
            f.name.text
        ));
        let mut emitter = Emitter {
            source,
            all,
            values: Vec::new(),
            slots: String::new(),
            body: String::new(),
            types: Vec::new(),
            blocks: 0,
            metadata: &mut metadata,
            scope,
            debug: String::new(),
        };
        emitter.location(f.node.span);
        let names: Vec<_> = (0..f.parameters.len()).map(|i| format!("%p{i}")).collect();
        let parameters: Vec<_> = names.iter().map(|n| emitter.value(n.clone())).collect();
        lower::function(all, f, &parameters, &mut emitter);
        let types = f.parameters.iter().map(|p| llvm(p.type_name.kind));
        let list: Vec<_> = types.zip(&names).map(|(t, n)| format!("{t} {n}")).collect();
        let result = llvm(f.return_type.kind);
        let linkage = if export { "" } else { "internal" };
        let body = emitter.body.replace("ret RETURN", &format!("ret {result}"));
        writeln!(
            text,
            "define {linkage} {result} @\"f_{}\"({}) nounwind !dbg !{scope} {{\nentry:\n{}{body}}}",
            f.name.text,
            list.join(", "),
            emitter.slots
        )
        .unwrap();
    }
    let main = all.iter().find(|f| f.name.text == "main").expect("main");
    let convert = match main.return_type.kind {
        T::F64 => "bitcast double %r to i64",
        T::Bool => "zext i1 %r to i64",
        _ => "add i64 %r, 0",
    };
    writeln!(
        text,
        "define i64 @nexa_main() nounwind {{\n  %r = call {} @f_main()\n  %bits = {convert}\n  ret i64 %bits\n}}",
        llvm(main.return_type.kind)
    )
    .unwrap();
    writeln!(
        text,
        "!llvm.dbg.cu = !{{!1}}\n!llvm.module.flags = !{{!3, !4}}"
    )
    .unwrap();
    for (i, entry) in metadata.iter().enumerate() {
        writeln!(text, "!{i} = {entry}").unwrap();
    }
    text
}
