//! ADR-003 spike: can arrays behave as independent values, as in R, without copying
//! large arrays again and again?
//!
//! A small interpreter runs the same programs under three models:
//! - `Naive`: shared storage, copied when changed while shared.
//! - `LastUse`: the same, but a variable's last use hands its storage over, so the
//!   change happens in place when nothing else holds it.
//! - Native Rust code that changes one vector in place, as a lower bound.
//!
//! Run: cargo run --release

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
enum Value {
    Number(f64),
    Array(Rc<Vec<f64>>),
}

/// Expressions of a tiny language with immutable variables.
#[derive(Clone, Debug)]
enum E {
    Number(f64),
    /// The empty array.
    Empty,
    /// Reads a variable and leaves it in place.
    Var(usize),
    /// The last read of a variable: its value is taken out.
    Move(usize),
    Add(Box<E>, Box<E>),
    Mul(Box<E>, Box<E>),
    /// A new array with one more element.
    Push(Box<E>, Box<E>),
    /// A new array with element `i` replaced.
    Set(Box<E>, Box<E>, Box<E>),
    Get(Box<E>, Box<E>),
    Sum(Box<E>),
    /// `let slot = value; body`
    Let(usize, Box<E>, Box<E>),
    /// A loop that carries one value: `acc = body` for `i` in `start..end`, then `acc`.
    Fold {
        acc: usize,
        index: usize,
        init: Box<E>,
        start: Box<E>,
        end: Box<E>,
        body: Box<E>,
    },
}

fn b(e: E) -> Box<E> {
    Box::new(e)
}

thread_local! {
    static COPIES: Cell<usize> = const { Cell::new(0) };
    static COPIED: Cell<usize> = const { Cell::new(0) };
}

/// Changes an array in place if nothing else holds it; otherwise copies it first.
fn unique(array: &mut Rc<Vec<f64>>) -> &mut Vec<f64> {
    if Rc::strong_count(array) > 1 {
        COPIES.with(|c| c.set(c.get() + 1));
        COPIED.with(|c| c.set(c.get() + array.len()));
    }
    Rc::make_mut(array)
}

struct Machine {
    slots: Vec<Option<Value>>,
}

impl Machine {
    /// Evaluates the arguments of an operation: other expressions first, then
    /// variables, as `order` assumes. Results keep their argument positions.
    fn operands<const N: usize>(&mut self, arguments: [&E; N]) -> [Value; N] {
        let mut values: [Option<Value>; N] = std::array::from_fn(|_| None);
        for pass_variables in [false, true] {
            for (value, argument) in values.iter_mut().zip(arguments) {
                if matches!(argument, E::Var(_) | E::Move(_)) == pass_variables {
                    *value = Some(self.eval(argument));
                }
            }
        }
        values.map(|v| v.expect("evaluated"))
    }

    fn number(&mut self, e: &E) -> f64 {
        match self.eval(e) {
            Value::Number(n) => n,
            Value::Array(_) => panic!("ill-typed"),
        }
    }

    fn eval(&mut self, e: &E) -> Value {
        match e {
            E::Number(n) => Value::Number(*n),
            E::Empty => Value::Array(Rc::new(Vec::new())),
            E::Var(slot) => self.slots[*slot].clone().expect("defined"),
            E::Move(slot) => self.slots[*slot].take().expect("defined"),
            E::Add(x, y) | E::Mul(x, y) => {
                let [x, y] = self.operands([x, y]);
                let (Value::Number(x), Value::Number(y)) = (x, y) else {
                    panic!("ill-typed")
                };
                Value::Number(if matches!(e, E::Add(..)) {
                    x + y
                } else {
                    x * y
                })
            }
            E::Push(a, x) => {
                let [a, x] = self.operands([a, x]);
                let (Value::Array(mut a), Value::Number(x)) = (a, x) else {
                    panic!("ill-typed")
                };
                unique(&mut a).push(x);
                Value::Array(a)
            }
            E::Set(a, i, x) => {
                let [a, i, x] = self.operands([a, i, x]);
                let (Value::Array(mut a), Value::Number(i), Value::Number(x)) = (a, i, x) else {
                    panic!("ill-typed")
                };
                unique(&mut a)[i as usize] = x;
                Value::Array(a)
            }
            E::Get(a, i) => {
                let [a, i] = self.operands([a, i]);
                let (Value::Array(a), Value::Number(i)) = (a, i) else {
                    panic!("ill-typed")
                };
                Value::Number(a[i as usize])
            }
            E::Sum(a) => {
                let [a] = self.operands([a]);
                let Value::Array(a) = a else {
                    panic!("ill-typed")
                };
                Value::Number(a.iter().sum())
            }
            E::Let(slot, value, body) => {
                let value = self.eval(value);
                self.slots[*slot] = Some(value);
                let result = self.eval(body);
                self.slots[*slot] = None;
                result
            }
            E::Fold {
                acc,
                index,
                init,
                start,
                end,
                body,
            } => {
                let value = self.eval(init);
                self.slots[*acc] = Some(value);
                let (start, end) = (self.number(start) as i64, self.number(end) as i64);
                for i in start..end {
                    self.slots[*index] = Some(Value::Number(i as f64));
                    let next = self.eval(body);
                    self.slots[*acc] = Some(next);
                }
                self.slots[*acc].take().expect("defined")
            }
        }
    }
}

/// Evaluation positions of variable reads. An operation evaluates its other
/// arguments first and fetches variable arguments only at the operation itself,
/// so `set(a, i, get(a, i) * 2)` can still move `a`.
fn order(e: &E, depth: usize, out: &mut Vec<(usize, usize)>) {
    let children: Vec<&E> = match e {
        E::Number(_) | E::Empty => vec![],
        E::Var(slot) | E::Move(slot) => return out.push((*slot, depth)),
        E::Add(x, y) | E::Mul(x, y) | E::Push(x, y) | E::Get(x, y) => vec![x, y],
        E::Set(x, y, z) => vec![x, y, z],
        E::Sum(x) => vec![x],
        E::Let(_, value, body) => {
            order(value, depth, out);
            return order(body, depth, out);
        }
        E::Fold {
            init,
            start,
            end,
            body,
            ..
        } => {
            for part in [init, start, end] {
                order(part, depth, out);
            }
            return order(body, depth + 1, out);
        }
    };
    let is_var = |c: &&E| matches!(c, E::Var(_) | E::Move(_));
    for child in children.iter().filter(|c| !is_var(c)) {
        order(child, depth, out);
    }
    for child in children.iter().filter(|c| is_var(c)) {
        order(child, depth, out);
    }
}

/// Loop depth at which each variable is defined.
fn definitions(e: &E, depth: usize, out: &mut Vec<usize>) {
    match e {
        E::Let(slot, value, body) => {
            out[*slot] = depth;
            definitions(value, depth, out);
            definitions(body, depth, out);
        }
        E::Fold {
            acc,
            index,
            init,
            start,
            end,
            body,
        } => {
            for part in [init, start, end] {
                definitions(part, depth, out);
            }
            // The accumulator gets a new value every round, so its region is the body.
            out[*acc] = depth + 1;
            out[*index] = depth + 1;
            definitions(body, depth + 1, out);
        }
        E::Add(x, y) | E::Mul(x, y) | E::Push(x, y) | E::Get(x, y) => {
            definitions(x, depth, out);
            definitions(y, depth, out);
        }
        E::Set(x, y, z) => [x, y, z]
            .into_iter()
            .for_each(|c| definitions(c, depth, out)),
        E::Sum(x) => definitions(x, depth, out),
        E::Number(_) | E::Empty | E::Var(_) | E::Move(_) => {}
    }
}

/// Turns the last read of each variable into a move. A read inside a loop deeper
/// than the variable's definition is never the last: the next round reads again.
fn mark_last_uses(e: &E, slots: usize) -> E {
    let mut reads = Vec::new();
    order(e, 0, &mut reads);
    let mut defined = vec![0; slots];
    definitions(e, 0, &mut defined);
    let mut last = vec![None; slots];
    for (position, (slot, depth)) in reads.iter().enumerate() {
        last[*slot] = Some((position, *depth));
    }
    let movable: Vec<usize> = (0..reads.len())
        .filter(|p| {
            let (slot, depth) = reads[*p];
            last[slot] == Some((*p, depth)) && depth == defined[slot]
        })
        .collect();
    let mut position = 0;
    rewrite(e, &movable, &mut position)
}

/// Rebuilds `e`, visiting variable reads in the same order as `order`.
fn rewrite(e: &E, movable: &[usize], position: &mut usize) -> E {
    let next = |child: &E, position: &mut usize| rewrite(child, movable, position);
    match e {
        E::Number(_) | E::Empty => e.clone(),
        E::Var(slot) | E::Move(slot) => {
            let moved = movable.contains(position);
            *position += 1;
            if moved { E::Move(*slot) } else { E::Var(*slot) }
        }
        E::Let(slot, value, body) => {
            let value = next(value, position);
            E::Let(*slot, b(value), b(next(body, position)))
        }
        E::Fold {
            acc,
            index,
            init,
            start,
            end,
            body,
        } => {
            let (init, start) = (next(init, position), next(start, position));
            let end = next(end, position);
            E::Fold {
                acc: *acc,
                index: *index,
                init: b(init),
                start: b(start),
                end: b(end),
                body: b(next(body, position)),
            }
        }
        _ => {
            // Same order as `order`: other arguments first, then variables.
            let mut children: Vec<(usize, &E)> = match e {
                E::Add(x, y) | E::Mul(x, y) | E::Push(x, y) | E::Get(x, y) => {
                    vec![(0, &**x), (1, &**y)]
                }
                E::Set(x, y, z) => vec![(0, &**x), (1, &**y), (2, &**z)],
                E::Sum(x) => vec![(0, &**x)],
                _ => unreachable!(),
            };
            children.sort_by_key(|(_, c)| matches!(c, E::Var(_) | E::Move(_)));
            let mut done: Vec<(usize, E)> = children
                .into_iter()
                .map(|(i, c)| (i, next(c, position)))
                .collect();
            done.sort_by_key(|(i, _)| *i);
            let mut parts = done.into_iter().map(|(_, c)| b(c));
            let mut part = || parts.next().unwrap();
            match e {
                E::Add(..) => E::Add(part(), part()),
                E::Mul(..) => E::Mul(part(), part()),
                E::Push(..) => E::Push(part(), part()),
                E::Get(..) => E::Get(part(), part()),
                E::Set(..) => E::Set(part(), part(), part()),
                E::Sum(..) => E::Sum(part()),
                _ => unreachable!(),
            }
        }
    }
}

const ACC: usize = 0;
const I: usize = 1;
const KEEP: usize = 2;
/// `built` has variables of its own, as every variable does in a real program.
const BUILT_ACC: usize = 3;
const BUILT_I: usize = 4;
const SLOTS: usize = 5;

/// `fold acc = start for i in 0..n { body }`
fn fold(init: E, n: usize, body: E) -> E {
    E::Fold {
        acc: ACC,
        index: I,
        init: b(init),
        start: b(E::Number(0.0)),
        end: b(E::Number(n as f64)),
        body: b(body),
    }
}

/// An array of `n` elements built with `push`: `0.0, 0.5, 1.0, ...`
fn built(n: usize) -> E {
    let next = E::Mul(b(E::Var(BUILT_I)), b(E::Number(0.5)));
    E::Fold {
        acc: BUILT_ACC,
        index: BUILT_I,
        init: b(E::Empty),
        start: b(E::Number(0.0)),
        end: b(E::Number(n as f64)),
        body: b(E::Push(b(E::Var(BUILT_ACC)), b(next))),
    }
}

struct Workload {
    name: &'static str,
    program: fn(usize) -> E,
    native: fn(usize) -> f64,
    /// Copies that value semantics require, whatever the implementation.
    required_copies: fn(usize) -> usize,
}

fn workloads() -> Vec<Workload> {
    vec![
        Workload {
            name: "build with push",
            program: |n| E::Sum(b(built(n))),
            native: |n| (0..n).map(|i| i as f64 * 0.5).sum(),
            required_copies: |_| 0,
        },
        Workload {
            name: "double every element",
            program: |n| {
                let get = E::Get(b(E::Var(ACC)), b(E::Var(I)));
                let body = E::Set(
                    b(E::Var(ACC)),
                    b(E::Var(I)),
                    b(E::Mul(b(get), b(E::Number(2.0)))),
                );
                E::Sum(b(fold(built(n), n, body)))
            },
            native: |n| {
                let mut v: Vec<f64> = (0..n).map(|i| i as f64 * 0.5).collect();
                v.iter_mut().for_each(|x| *x *= 2.0);
                v.iter().sum()
            },
            required_copies: |_| 0,
        },
        Workload {
            name: "keep the original once",
            // let keep = built; then double a copy; sum both.
            program: |n| {
                let get = E::Get(b(E::Var(ACC)), b(E::Var(I)));
                let body = E::Set(
                    b(E::Var(ACC)),
                    b(E::Var(I)),
                    b(E::Mul(b(get), b(E::Number(2.0)))),
                );
                let doubled = fold(E::Var(KEEP), n, body);
                let both = E::Add(b(E::Sum(b(doubled))), b(E::Sum(b(E::Var(KEEP)))));
                E::Let(KEEP, b(built(n)), b(both))
            },
            native: |n| {
                let original: Vec<f64> = (0..n).map(|i| i as f64 * 0.5).collect();
                let doubled: Vec<f64> = original.iter().map(|x| x * 2.0).collect();
                doubled.iter().sum::<f64>() + original.iter().sum::<f64>()
            },
            required_copies: |_| 1,
        },
        Workload {
            name: "read a shared array in a loop",
            // fold acc = 0 for i in 0..n { acc + get(keep, i) }
            program: |n| {
                let body = E::Add(b(E::Var(ACC)), b(E::Get(b(E::Var(KEEP)), b(E::Var(I)))));
                E::Let(KEEP, b(built(n)), b(fold(E::Number(0.0), n, body)))
            },
            native: |n| (0..n).map(|i| i as f64 * 0.5).sum(),
            required_copies: |_| 0,
        },
    ]
}

struct Measured {
    result: f64,
    time: Duration,
    copies: usize,
    copied: usize,
}

fn measure(program: &E) -> Measured {
    COPIES.with(|c| c.set(0));
    COPIED.with(|c| c.set(0));
    let mut machine = Machine {
        slots: vec![None; SLOTS],
    };
    let start = Instant::now();
    let result = match machine.eval(program) {
        Value::Number(n) => n,
        Value::Array(a) => a.iter().sum(),
    };
    Measured {
        result,
        time: start.elapsed(),
        copies: COPIES.with(Cell::get),
        copied: COPIED.with(Cell::get),
    }
}

fn milliseconds(time: Duration) -> String {
    format!("{:.1}", time.as_secs_f64() * 1000.0)
}

fn main() {
    println!("Times in ms; copies are whole-array copies, with the elements copied.\n");
    println!(
        "{:<30}{:>9} | {:>9}{:>16} | {:>9}{:>12} | {:>8}",
        "workload", "n", "naive ms", "naive copies", "last-use", "copies", "native"
    );
    for w in workloads() {
        for n in [1_000, 10_000, 100_000, 1_000_000] {
            let program = (w.program)(n);
            let moved = mark_last_uses(&program, SLOTS);
            let expected = (w.native)(n);
            let start = Instant::now();
            let native = std::hint::black_box((w.native)(std::hint::black_box(n)));
            let native_time = start.elapsed();
            assert_eq!(native, expected);
            // The naive model needs time proportional to n squared; skip the largest.
            let naive = (n <= 100_000).then(|| measure(&program));
            let fast = measure(&moved);
            assert_eq!(fast.result, expected, "{}", w.name);
            assert_eq!(fast.copies, (w.required_copies)(n), "{}: copies", w.name);
            let naive_text = match &naive {
                Some(m) => {
                    assert_eq!(m.result, expected, "{}", w.name);
                    (milliseconds(m.time), format!("{} ({})", m.copies, m.copied))
                }
                None => ("-".into(), "skipped".into()),
            };
            println!(
                "{:<30}{n:>9} | {:>9}{:>16} | {:>9}{:>12} | {:>8}",
                w.name,
                naive_text.0,
                naive_text.1,
                milliseconds(fast.time),
                format!("{} ({})", fast.copies, fast.copied),
                milliseconds(native_time)
            );
        }
    }
    check_order_rule();
}

/// Without fetching variable arguments last, `set(a, i, get(a, i))` copies every time.
fn check_order_rule() {
    let n = 10_000;
    let get = E::Get(b(E::Var(ACC)), b(E::Var(I)));
    let body = E::Set(b(E::Var(ACC)), b(E::Var(I)), b(get));
    let program = fold(built(n), n, body);
    let moved = mark_last_uses(&program, SLOTS);
    println!(
        "\nOrder rule: set(acc, i, get(acc, i)) moves acc: {}",
        contains_move_in_set(&moved)
    );
    println!("Copies with the rule: {}", measure(&moved).copies);
}

fn contains_move_in_set(e: &E) -> bool {
    match e {
        E::Set(a, ..) => matches!(**a, E::Move(ACC)),
        E::Fold { body, .. } => contains_move_in_set(body),
        E::Sum(x) => contains_move_in_set(x),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(e: &E) -> Vec<usize> {
        let mut out = Vec::new();
        collect(e, &mut out);
        out
    }

    fn collect(e: &E, out: &mut Vec<usize>) {
        match e {
            E::Move(slot) => out.push(*slot),
            E::Var(_) | E::Number(_) | E::Empty => {}
            E::Add(x, y) | E::Mul(x, y) | E::Push(x, y) | E::Get(x, y) => {
                collect(x, out);
                collect(y, out);
            }
            E::Set(x, y, z) => [x, y, z].into_iter().for_each(|c| collect(c, out)),
            E::Sum(x) => collect(x, out),
            E::Let(_, x, y) => {
                collect(x, out);
                collect(y, out);
            }
            E::Fold {
                init,
                start,
                end,
                body,
                ..
            } => [init, start, end, body]
                .into_iter()
                .for_each(|c| collect(c, out)),
        }
    }

    #[test]
    fn a_variable_read_again_later_is_not_moved() {
        // let keep = [..]; sum(keep) + sum(keep): only the second read moves.
        let program = E::Let(
            KEEP,
            b(E::Empty),
            b(E::Add(
                b(E::Sum(b(E::Var(KEEP)))),
                b(E::Sum(b(E::Var(KEEP)))),
            )),
        );
        assert_eq!(moved(&mark_last_uses(&program, SLOTS)), [KEEP]);
    }

    #[test]
    fn reads_inside_a_loop_do_not_move_outer_variables() {
        let body = E::Add(b(E::Var(ACC)), b(E::Get(b(E::Var(KEEP)), b(E::Var(I)))));
        let program = E::Let(KEEP, b(E::Empty), b(fold(E::Number(0.0), 3, body)));
        let marked = moved(&mark_last_uses(&program, SLOTS));
        assert!(!marked.contains(&KEEP), "{marked:?}");
    }

    #[test]
    fn values_stay_independent() {
        for w in workloads() {
            let program = (w.program)(50);
            let expected = (w.native)(50);
            assert_eq!(measure(&program).result, expected, "{}", w.name);
            assert_eq!(measure(&mark_last_uses(&program, SLOTS)).result, expected);
        }
    }
}
