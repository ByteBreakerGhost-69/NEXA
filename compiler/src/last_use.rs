//! Finds the last read of each variable that shares storage, so that the read can
//! hand the storage over instead of sharing it (ADR-003).
//!
//! The analysis walks a function backward, in the reverse of evaluation order, and
//! keeps the set of variables that a later step may still read. Where it is unsure,
//! it keeps a variable, which costs a copy and never changes a result.

use std::collections::{BTreeSet, HashMap};

use crate::hir::{Block, Expr, ExprKind, Function, LocalId, Part, StatementKind};

/// Sets [`crate::hir::Read::last`] in the whole function.
pub(crate) fn mark(function: &mut Function) {
    if !function.locals.iter().any(|l| l.ty.is_shared()) {
        return;
    }
    let mut walk = Walk {
        live: vec![false; function.locals.len()],
        changes: Vec::new(),
        loops: HashMap::new(),
        marking: false,
    };
    // The first walk finds what each loop body needs from the round before. Without
    // it, nested loops would have to be walked again for every enclosing loop.
    walk.block(&mut function.body);
    walk.undo(0);
    walk.marking = true;
    walk.block(&mut function.body);
}

struct Walk {
    /// Whether a later step may read each variable.
    live: Vec<bool>,
    /// Variables whose `live` changed, with the value before.
    changes: Vec<(LocalId, bool)>,
    /// What a loop body reads from before the body, by the loop's node ID.
    loops: HashMap<u32, Vec<LocalId>>,
    marking: bool,
}

impl Walk {
    fn set(&mut self, local: LocalId, live: bool) {
        let current = &mut self.live[local.0 as usize];
        if *current != live {
            self.changes.push((local, *current));
            *current = live;
        }
    }

    /// Takes back all changes since `start` and returns their results.
    fn undo(&mut self, start: usize) -> HashMap<LocalId, bool> {
        let mut results = HashMap::new();
        for (local, before) in self.changes.split_off(start).into_iter().rev() {
            let current = &mut self.live[local.0 as usize];
            results.entry(local).or_insert(*current);
            *current = before;
        }
        results
    }

    /// Joins two paths of which one runs. A variable is live before them if either
    /// path needs it.
    fn either(&mut self, first: impl FnOnce(&mut Self), second: impl FnOnce(&mut Self)) {
        let start = self.changes.len();
        first(self);
        let first = self.undo(start);
        second(self);
        let second = self.undo(start);
        self.join(&[first, second]);
    }

    fn join(&mut self, paths: &[HashMap<LocalId, bool>]) {
        let changed: BTreeSet<_> = paths.iter().flat_map(|p| p.keys()).copied().collect();
        for local in changed {
            let unchanged = self.live[local.0 as usize];
            let after = |path: &HashMap<_, _>| path.get(&local).copied().unwrap_or(unchanged);
            self.set(local, paths.iter().any(after));
        }
    }

    fn block(&mut self, block: &mut Block) {
        if let Some(tail) = &mut block.tail {
            self.expression(tail);
        }
        for statement in block.statements.iter_mut().rev() {
            self.statement(statement.node.id, &mut statement.kind);
        }
    }

    fn statement(&mut self, id: u32, statement: &mut StatementKind) {
        match statement {
            StatementKind::Let(local, value) => {
                self.set(*local, false);
                self.expression(value);
            }
            StatementKind::Assign {
                local,
                part: Part::Whole,
                value,
            } => {
                self.set(*local, false);
                self.expression(value);
            }
            StatementKind::Assign { local, part, value } => {
                // The other parts stay, so the variable is read as well.
                self.set(*local, true);
                self.expression(value);
                match part {
                    Part::Element(index) => self.expression(index),
                    Part::Cell(row, column) => {
                        self.expression(column);
                        self.expression(row);
                    }
                    Part::Whole | Part::Field(_) => {}
                }
            }
            StatementKind::If(condition, then_block) => {
                self.either(|w| w.block(then_block), |_| {});
                self.expression(condition);
            }
            // Treated as if the next statement followed. That keeps some variables too
            // long, which costs at most one copy, because the function ends here.
            StatementKind::Return(value) => {
                if let Some(value) = value {
                    self.expression(value);
                }
            }
            StatementKind::For {
                variable,
                start,
                end,
                body,
            } => {
                self.loop_body(id, *variable, body);
                self.expression(end);
                self.expression(start);
            }
            StatementKind::ForEach {
                variable,
                array,
                body,
            } => {
                self.loop_body(id, *variable, body);
                self.expression(array);
            }
            StatementKind::Expression(value) => self.expression(value),
        }
    }

    /// After a round, either the next round or what follows the loop runs.
    fn loop_body(&mut self, id: u32, variable: LocalId, body: &mut Block) {
        let start = self.changes.len();
        if self.marking {
            for local in self.loops.remove(&id).unwrap_or_default() {
                self.set(local, true);
            }
            let round = self.changes.len();
            self.block(body);
            self.undo(round);
            return;
        }
        self.block(body);
        self.set(variable, false);
        let needed = self.undo(start).into_iter().filter(|(_, live)| *live);
        let needed: Vec<_> = needed.map(|(local, _)| local).collect();
        for local in &needed {
            self.set(*local, true);
        }
        self.loops.insert(id, needed);
    }

    fn expression(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Bool(_) | ExprKind::I64(_) | ExprKind::F64(_) | ExprKind::String(_) => {}
            ExprKind::Local(read) => {
                if e.ty.is_shared() {
                    if self.marking {
                        read.last = !self.live[read.local.0 as usize];
                    }
                    self.set(read.local, true);
                }
            }
            ExprKind::Call(_, operands)
            | ExprKind::Builtin(_, operands)
            | ExprKind::Array(operands) => {
                self.operands(&mut operands.iter_mut().collect::<Vec<_>>());
            }
            ExprKind::Construct { values, .. } => {
                self.operands(&mut values.iter_mut().collect::<Vec<_>>());
            }
            ExprKind::Match(value, arms) => {
                let start = self.changes.len();
                let mut paths = Vec::with_capacity(arms.len());
                for arm in arms {
                    self.block(&mut arm.body);
                    for local in arm.binders.iter().flatten() {
                        self.set(*local, false);
                    }
                    paths.push(self.undo(start));
                }
                self.join(&paths);
                self.expression(value);
            }
            ExprKind::Negate(operand)
            | ExprKind::Not(operand)
            | ExprKind::Field(operand, _)
            | ExprKind::Tag(operand)
            | ExprKind::Fit(operand)
            | ExprKind::Try(operand, _) => self.expression(operand),
            ExprKind::Arithmetic(_, a, b) | ExprKind::Compare(_, a, b) | ExprKind::Index(a, b) => {
                self.operands(&mut [a, b]);
            }
            ExprKind::Slice(a, b, c) | ExprKind::Cell(a, b, c) => self.operands(&mut [a, b, c]),
            ExprKind::Logic(_, left, right) => {
                self.either(|w| w.expression(right), |_| {});
                self.expression(left);
            }
            ExprKind::If(condition, then_block, else_block) => {
                self.either(|w| w.block(then_block), |w| w.block(else_block));
                self.expression(condition);
            }
        }
    }

    /// Late variables are fetched last, so the backward walk meets them first.
    fn operands(&mut self, operands: &mut [&mut Expr]) {
        for late in [true, false] {
            for operand in operands.iter_mut().rev() {
                if matches!(&operand.kind, ExprKind::Local(read) if read.late) == late {
                    self.expression(operand);
                }
            }
        }
    }
}
