//! Array storage (ADR-008): one typed buffer that several arrays may share. An array
//! is a window into a buffer, so a slice costs no copy. Changing an array copies its
//! window first if anything else uses the buffer (ADR-003).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::hir::{Arithmetic, Type};
use crate::interpret::Value;

/// Counted for each buffer in addition to its elements, so that many small arrays
/// are not free.
const BUFFER_BYTES: u64 = 64;

/// Why an operation on numbers or arrays has no result. The index is that of the
/// element, if the operation works on arrays.
#[derive(Debug, PartialEq)]
pub(crate) enum Failure {
    Overflow(Option<usize>),
    DivisionByZero(Option<usize>),
    Lengths(usize, usize),
    Memory,
}

impl Failure {
    fn at(self, index: usize) -> Failure {
        match self {
            Failure::Overflow(_) => Failure::Overflow(Some(index)),
            Failure::DivisionByZero(_) => Failure::DivisionByZero(Some(index)),
            other => other,
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

/// Counts the bytes of all buffers in use. The count follows from lengths and
/// element types, never from what the system allocates.
#[derive(Debug)]
pub(crate) struct Memory {
    used: Arc<AtomicU64>,
    max: u64,
    /// How often an existing buffer was copied.
    #[cfg(test)]
    pub copies: std::cell::Cell<u64>,
}

impl Memory {
    pub fn new(max: u64) -> Self {
        Memory {
            used: Arc::default(),
            max,
            #[cfg(test)]
            copies: Default::default(),
        }
    }

    fn reserve(&self, ty: &Type, length: usize) -> Result<Charge> {
        let mut charge = Charge {
            used: self.used.clone(),
            bytes: 0,
        };
        let elements = (length as u64).checked_mul(element_bytes(ty));
        let bytes = elements.and_then(|b| b.checked_add(BUFFER_BYTES));
        charge.grow(bytes.ok_or(Failure::Memory)?, self)?;
        Ok(charge)
    }
}

/// The bytes that one buffer counts for, until it is dropped.
#[derive(Debug)]
struct Charge {
    used: Arc<AtomicU64>,
    bytes: u64,
}

impl Charge {
    fn grow(&mut self, bytes: u64, memory: &Memory) -> Result<()> {
        // One thread at a time runs a program, so nothing changes in between.
        let used = self.used.load(Ordering::Relaxed);
        if bytes > memory.max.saturating_sub(used) {
            return Err(Failure::Memory);
        }
        self.used.store(used + bytes, Ordering::Relaxed);
        self.bytes += bytes;
        Ok(())
    }

    fn shrink(&mut self, bytes: u64) {
        self.used.fetch_sub(bytes, Ordering::Relaxed);
        self.bytes -= bytes;
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

fn element_bytes(ty: &Type) -> u64 {
    match ty {
        Type::Bool => 1,
        Type::I64 | Type::F64 => 8,
        Type::String => 16,
        Type::Array(_) => 24,
        Type::Unit => unreachable!("the checker rejects arrays of Unit"),
    }
}

#[derive(Debug)]
pub(crate) enum Elements {
    Bool(Vec<bool>),
    I64(Vec<i64>),
    F64(Vec<f64>),
    String(Vec<Arc<str>>),
    /// Keeps the type of its elements, which an empty buffer does not show.
    Array(Type, Vec<Array>),
}

/// Runs the same code on the vector of any variant.
macro_rules! each {
    ($elements:expr, $vector:ident => $body:expr) => {
        match $elements {
            Elements::Bool($vector) => $body,
            Elements::I64($vector) => $body,
            Elements::F64($vector) => $body,
            Elements::String($vector) => $body,
            Elements::Array(_, $vector) => $body,
        }
    };
}

impl Elements {
    fn with_capacity(ty: &Type, n: usize) -> Elements {
        match ty {
            Type::Bool => Elements::Bool(Vec::with_capacity(n)),
            Type::I64 => Elements::I64(Vec::with_capacity(n)),
            Type::F64 => Elements::F64(Vec::with_capacity(n)),
            Type::String => Elements::String(Vec::with_capacity(n)),
            Type::Array(_) => Elements::Array(ty.clone(), Vec::with_capacity(n)),
            Type::Unit => unreachable!("the checker rejects arrays of Unit"),
        }
    }

    fn ty(&self) -> Type {
        match self {
            Elements::Bool(_) => Type::Bool,
            Elements::I64(_) => Type::I64,
            Elements::F64(_) => Type::F64,
            Elements::String(_) => Type::String,
            Elements::Array(ty, _) => ty.clone(),
        }
    }

    fn push(&mut self, value: Value) {
        match (self, value) {
            (Elements::Bool(v), Value::Bool(x)) => v.push(x),
            (Elements::I64(v), Value::I64(x)) => v.push(x),
            (Elements::F64(v), Value::F64(x)) => v.push(x),
            (Elements::String(v), Value::String(x)) => v.push(x),
            (Elements::Array(_, v), Value::Array(x)) => v.push(x),
            _ => unreachable!("the checker requires equal types"),
        }
    }

    fn set(&mut self, i: usize, value: Value) {
        match (self, value) {
            (Elements::Bool(v), Value::Bool(x)) => v[i] = x,
            (Elements::I64(v), Value::I64(x)) => v[i] = x,
            (Elements::F64(v), Value::F64(x)) => v[i] = x,
            (Elements::String(v), Value::String(x)) => v[i] = x,
            (Elements::Array(_, v), Value::Array(x)) => v[i] = x,
            _ => unreachable!("the checker requires equal types"),
        }
    }

    fn get(&self, i: usize) -> Value {
        match self {
            Elements::Bool(v) => Value::Bool(v[i]),
            Elements::I64(v) => Value::I64(v[i]),
            Elements::F64(v) => Value::F64(v[i]),
            Elements::String(v) => Value::String(v[i].clone()),
            Elements::Array(_, v) => Value::Array(v[i].clone()),
        }
    }

    fn copy(&self, start: usize, end: usize) -> Elements {
        match self {
            Elements::Bool(v) => Elements::Bool(v[start..end].to_vec()),
            Elements::I64(v) => Elements::I64(v[start..end].to_vec()),
            Elements::F64(v) => Elements::F64(v[start..end].to_vec()),
            Elements::String(v) => Elements::String(v[start..end].to_vec()),
            Elements::Array(ty, v) => Elements::Array(ty.clone(), v[start..end].to_vec()),
        }
    }
}

#[derive(Debug)]
struct Buffer {
    elements: Elements,
    charge: Charge,
}

/// An array value. Cloning it shares the buffer.
#[derive(Clone, Debug)]
pub struct Array {
    buffer: Arc<Buffer>,
    start: usize,
    length: usize,
}

/// Arrays are equal if they have the same length and equal elements, so an array
/// that contains NaN does not equal itself.
impl PartialEq for Array {
    fn eq(&self, other: &Array) -> bool {
        let (a, b) = (self.window(), other.window());
        match (&self.buffer.elements, &other.buffer.elements) {
            (Elements::Bool(x), Elements::Bool(y)) => x[a] == y[b],
            (Elements::I64(x), Elements::I64(y)) => x[a] == y[b],
            (Elements::F64(x), Elements::F64(y)) => x[a] == y[b],
            (Elements::String(x), Elements::String(y)) => x[a] == y[b],
            (Elements::Array(_, x), Elements::Array(_, y)) => x[a] == y[b],
            _ => false,
        }
    }
}

impl Array {
    /// Creates an empty array with space for `length` elements, which are already
    /// counted. The caller adds exactly that many with [`Filling::add`].
    pub(crate) fn fill(element: &Type, length: usize, memory: &Memory) -> Result<Filling> {
        Ok(Filling(Buffer {
            charge: memory.reserve(element, length)?,
            elements: Elements::with_capacity(element, length),
        }))
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn element_type(&self) -> Type {
        self.buffer.elements.ty()
    }

    fn window(&self) -> std::ops::Range<usize> {
        self.start..self.start + self.length
    }

    pub fn get(&self, index: usize) -> Option<Value> {
        let inside = index < self.length;
        inside.then(|| self.buffer.elements.get(self.start + index))
    }

    /// The elements from `start` up to but not including `end`.
    pub(crate) fn slice(mut self, start: usize, end: usize) -> Option<Array> {
        if start > end || end > self.length {
            return None;
        }
        self.start += start;
        self.length = end - start;
        Some(self)
    }

    /// Elements that a full comparison reads, including those of inner arrays.
    pub(crate) fn work(&self) -> u64 {
        let inner = match &self.buffer.elements {
            Elements::Array(_, v) => v[self.window()].iter().map(Array::work).sum(),
            _ => 0,
        };
        self.length as u64 + inner
    }

    fn is_unique(&mut self) -> bool {
        Arc::get_mut(&mut self.buffer).is_some()
    }

    /// Makes sure that nothing else uses the buffer.
    fn own(&mut self, memory: &Memory) -> Result<&mut Buffer> {
        if !self.is_unique() {
            let window = self.window();
            let elements = &self.buffer.elements;
            let charge = memory.reserve(&elements.ty(), self.length)?;
            let elements = elements.copy(window.start, window.end);
            self.buffer = Arc::new(Buffer { elements, charge });
            self.start = 0;
            #[cfg(test)]
            memory.copies.set(memory.copies.get() + 1);
        }
        Ok(Arc::get_mut(&mut self.buffer).expect("the buffer was just made unique"))
    }

    /// Replaces one element. The index must be inside the array.
    pub(crate) fn set(&mut self, index: usize, value: Value, memory: &Memory) -> Result<()> {
        self.own(memory)?;
        let at = self.start + index;
        self.own(memory)?.elements.set(at, value);
        Ok(())
    }

    pub(crate) fn push(mut self, value: Value, memory: &Memory) -> Result<Array> {
        self.own(memory)?;
        let end = self.start + self.length;
        let buffer = self.own(memory)?;
        let bytes = element_bytes(&buffer.elements.ty());
        // Elements after the window belong to an array that no longer exists.
        let unused = each!(&mut buffer.elements, v => {
            let unused = v.len() - end;
            v.truncate(end);
            unused
        });
        buffer.charge.shrink(unused as u64 * bytes);
        buffer.charge.grow(bytes, memory)?;
        buffer.elements.push(value);
        self.length += 1;
        Ok(self)
    }

    /// Adds the elements in index order, starting from zero.
    pub(crate) fn sum(&self) -> Result<Value> {
        match &self.buffer.elements {
            Elements::I64(v) => {
                let mut total = 0_i64;
                for (i, x) in v[self.window()].iter().enumerate() {
                    total = i64::apply(Arithmetic::Add, total, *x).map_err(|f| f.at(i))?;
                }
                Ok(Value::I64(total))
            }
            Elements::F64(v) => {
                let numbers = v[self.window()].iter();
                Ok(Value::F64(numbers.fold(0.0, |total, x| total + x)))
            }
            _ => unreachable!("the checker requires numbers"),
        }
    }
}

/// An array under construction.
pub(crate) struct Filling(Buffer);

impl Filling {
    pub fn add(&mut self, value: Value) {
        self.0.elements.push(value);
    }

    pub fn finish(self) -> Array {
        let length = each!(&self.0.elements, v => v.len());
        Array {
            buffer: Arc::new(self.0),
            start: 0,
            length,
        }
    }
}

pub(crate) trait Number: Copy {
    fn apply(operator: Arithmetic, a: Self, b: Self) -> Result<Self>;
    fn negate(self) -> Result<Self>;
    /// The elements of an array and the array's window among them.
    fn slice(array: &Array) -> &[Self];
    fn vector(elements: &mut Elements) -> &mut Vec<Self>;
}

impl Number for i64 {
    #[inline]
    fn apply(operator: Arithmetic, a: i64, b: i64) -> Result<i64> {
        let result = match operator {
            Arithmetic::Add => a.checked_add(b),
            Arithmetic::Subtract => a.checked_sub(b),
            Arithmetic::Multiply => a.checked_mul(b),
            Arithmetic::Divide | Arithmetic::Remainder if b == 0 => {
                return Err(Failure::DivisionByZero(None));
            }
            Arithmetic::Divide => a.checked_div(b),
            // Every remainder is defined; the minimum value % -1 is 0.
            Arithmetic::Remainder => Some(a.wrapping_rem(b)),
        };
        result.ok_or(Failure::Overflow(None))
    }

    fn negate(self) -> Result<i64> {
        self.checked_neg().ok_or(Failure::Overflow(None))
    }

    fn slice(array: &Array) -> &[i64] {
        match &array.buffer.elements {
            Elements::I64(v) => &v[array.window()],
            _ => unreachable!("the checker requires equal types"),
        }
    }

    fn vector(elements: &mut Elements) -> &mut Vec<i64> {
        match elements {
            Elements::I64(v) => v,
            _ => unreachable!("the checker requires equal types"),
        }
    }
}

impl Number for f64 {
    #[inline]
    fn apply(operator: Arithmetic, a: f64, b: f64) -> Result<f64> {
        Ok(match operator {
            Arithmetic::Add => a + b,
            Arithmetic::Subtract => a - b,
            Arithmetic::Multiply => a * b,
            Arithmetic::Divide => a / b,
            Arithmetic::Remainder => unreachable!("the checker rejects % on F64"),
        })
    }

    fn negate(self) -> Result<f64> {
        Ok(-self)
    }

    fn slice(array: &Array) -> &[f64] {
        match &array.buffer.elements {
            Elements::F64(v) => &v[array.window()],
            _ => unreachable!("the checker requires equal types"),
        }
    }

    fn vector(elements: &mut Elements) -> &mut Vec<f64> {
        match elements {
            Elements::F64(v) => v,
            _ => unreachable!("the checker requires equal types"),
        }
    }
}

/// Replaces every element, in place if nothing else uses the array.
fn update<T: Number>(
    mut array: Array,
    memory: &Memory,
    step: impl Fn(usize, T) -> Result<T>,
) -> Result<Value> {
    array.own(memory)?;
    let window = array.window();
    let elements = &mut array.own(memory)?.elements;
    for (i, x) in T::vector(elements)[window].iter_mut().enumerate() {
        *x = step(i, *x).map_err(|f| f.at(i))?;
    }
    Ok(Value::Array(array))
}

/// Two arrays, element by element. Reuses the storage of either one if it can.
fn combine<T: Number>(
    operator: Arithmetic,
    mut left: Array,
    mut right: Array,
    memory: &Memory,
) -> Result<Value> {
    if left.length != right.length {
        return Err(Failure::Lengths(left.length, right.length));
    }
    if !left.is_unique() && right.is_unique() {
        let left = T::slice(&left);
        return update(right, memory, |i, b| T::apply(operator, left[i], b));
    }
    let right = T::slice(&right);
    update(left, memory, |i, a| T::apply(operator, a, right[i]))
}

/// Arithmetic in which at least one operand is an array.
pub(crate) fn arithmetic(
    operator: Arithmetic,
    left: Value,
    right: Value,
    memory: &Memory,
) -> Result<Value> {
    match (left, right) {
        (Value::Array(a), Value::Array(b)) => match a.buffer.elements {
            Elements::I64(_) => combine::<i64>(operator, a, b, memory),
            _ => combine::<f64>(operator, a, b, memory),
        },
        (Value::Array(a), Value::I64(b)) => update(a, memory, |_, a| i64::apply(operator, a, b)),
        (Value::Array(a), Value::F64(b)) => update(a, memory, |_, a| f64::apply(operator, a, b)),
        (Value::I64(a), Value::Array(b)) => update(b, memory, |_, b| i64::apply(operator, a, b)),
        (Value::F64(a), Value::Array(b)) => update(b, memory, |_, b| f64::apply(operator, a, b)),
        _ => unreachable!("the checker requires an array"),
    }
}

pub(crate) fn negate(array: Array, memory: &Memory) -> Result<Value> {
    match array.buffer.elements {
        Elements::I64(_) => update(array, memory, |_, x: i64| x.negate()),
        _ => update(array, memory, |_, x: f64| x.negate()),
    }
}
