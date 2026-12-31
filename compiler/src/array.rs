//! Array storage (ADR-008): one typed buffer that several arrays may share. An array
//! is a window into a buffer, so a slice costs no copy. Changing an array copies its
//! window first if anything else uses the buffer (ADR-003).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::bits::Bits;
use crate::hir::{Arithmetic, Type};
use crate::value::{Value, spend};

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
    /// Rows and columns of two matrices.
    Sizes((usize, usize), (usize, usize)),
    /// The position and length of a column, and the length of the first one.
    Column(usize, usize, usize),
    /// A value outside the range of a function, and why.
    Range(Option<usize>, String),
    Memory,
}

impl Failure {
    fn at(self, index: usize) -> Failure {
        match self {
            Failure::Overflow(_) => Failure::Overflow(Some(index)),
            Failure::DivisionByZero(_) => Failure::DivisionByZero(Some(index)),
            Failure::Range(_, reason) => Failure::Range(Some(index), reason),
            other => other,
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

/// Counted for each record or case in addition to its values.
const COMPOSITE_BYTES: u64 = 64;

/// Counts the bytes of all arrays, records, and cases in use. The count follows from lengths and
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
        self.charge(buffer_bytes(ty, length).ok_or(Failure::Memory)?)
    }

    pub fn composite(&self, values: usize) -> Result<Charge> {
        self.charge(COMPOSITE_BYTES + VALUE_BYTES * values as u64)
    }

    fn charge(&self, bytes: u64) -> Result<Charge> {
        let mut charge = Charge {
            used: self.used.clone(),
            bytes: 0,
        };
        charge.grow(bytes, self)?;
        Ok(charge)
    }
}

/// The bytes that one buffer or composite counts for, until it is dropped.
#[derive(Debug)]
pub(crate) struct Charge {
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

    fn resize(&mut self, bytes: u64, memory: &Memory) -> Result<()> {
        if let Some(more) = bytes.checked_sub(self.bytes) {
            return self.grow(more, memory);
        }
        self.used.fetch_sub(self.bytes - bytes, Ordering::Relaxed);
        self.bytes = bytes;
        Ok(())
    }

    /// For values that only the host sees.
    pub fn none() -> Self {
        Charge {
            used: Arc::default(),
            bytes: 0,
        }
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// Counted for a value that is not stored in a typed buffer.
const VALUE_BYTES: u64 = 32;

/// The type of the values in an array that stores them in a typed buffer and marks
/// the missing ones in a bitmap.
fn with_gaps(element: &Type) -> Option<&Type> {
    match element {
        Type::Option(value) if matches!(**value, Type::Bool | Type::I64 | Type::F64) => Some(value),
        _ => None,
    }
}

fn buffer_bytes(element: &Type, length: usize) -> Option<u64> {
    let element = &element.stored();
    let length = length as u64;
    let (value, bitmap) = match with_gaps(element) {
        Some(value) => (value, length.div_ceil(8)),
        None => (element, 0),
    };
    let values = length.checked_mul(element_bytes(value))?;
    values.checked_add(bitmap)?.checked_add(BUFFER_BYTES)
}

fn element_bytes(ty: &Type) -> u64 {
    match ty {
        Type::Bool => 1,
        Type::I64 | Type::F64 => 8,
        Type::String => 16,
        Type::Array(..) => 24,
        Type::Option(_)
        | Type::Result(_)
        | Type::Record(_)
        | Type::Enum(_)
        | Type::ExchangeRate(_)
        | Type::Matrix(..) => VALUE_BYTES,
        _ => unreachable!("{ty} is not stored in arrays"),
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
    /// Records, cases, and matrices, with their type.
    Composite(Type, Vec<Value>),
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
            Elements::Composite(_, $vector) => $body,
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
            Type::Array(element, _) => {
                // The arrays inside may have different lengths.
                let ty = Type::Array(element.clone(), None);
                Elements::Array(ty, Vec::with_capacity(n))
            }
            Type::Option(_)
            | Type::Result(_)
            | Type::Record(_)
            | Type::Enum(_)
            | Type::ExchangeRate(_)
            | Type::Matrix(..) => Elements::Composite(ty.clone(), Vec::with_capacity(n)),
            _ => unreachable!("{ty} is not stored in arrays"),
        }
    }

    fn ty(&self) -> Type {
        match self {
            Elements::Bool(_) => Type::Bool,
            Elements::I64(_) => Type::I64,
            Elements::F64(_) => Type::F64,
            Elements::String(_) => Type::String,
            Elements::Array(ty, _) | Elements::Composite(ty, _) => ty.clone(),
        }
    }

    fn push(&mut self, value: Value) {
        match (self, value) {
            (Elements::Bool(v), Value::Bool(x)) => v.push(x),
            (Elements::I64(v), Value::I64(x)) => v.push(x),
            (Elements::F64(v), Value::F64(x)) => v.push(x),
            (Elements::String(v), Value::String(x)) => v.push(x),
            (Elements::Array(_, v), Value::Array(x)) => v.push(x),
            (Elements::Composite(_, v), x @ (Value::Composite(_) | Value::Matrix(_))) => v.push(x),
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
            (Elements::Composite(_, v), x @ (Value::Composite(_) | Value::Matrix(_))) => v[i] = x,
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
            Elements::Composite(_, v) => v[i].clone(),
        }
    }

    fn zero(&self) -> Value {
        match self {
            Elements::Bool(_) => Value::Bool(false),
            Elements::I64(_) => Value::I64(0),
            Elements::F64(_) => Value::F64(0.0),
            _ => unreachable!("other types have no gaps"),
        }
    }

    fn copy(&self, start: usize, end: usize) -> Elements {
        match self {
            Elements::Bool(v) => Elements::Bool(v[start..end].to_vec()),
            Elements::I64(v) => Elements::I64(v[start..end].to_vec()),
            Elements::F64(v) => Elements::F64(v[start..end].to_vec()),
            Elements::String(v) => Elements::String(v[start..end].to_vec()),
            Elements::Array(ty, v) => Elements::Array(ty.clone(), v[start..end].to_vec()),
            Elements::Composite(ty, v) => Elements::Composite(ty.clone(), v[start..end].to_vec()),
        }
    }
}

#[derive(Debug)]
struct Buffer {
    /// Under a missing value lies zero or `false`, which no program can see.
    elements: Elements,
    /// Which elements are present, if the elements are of a type [`with_gaps`].
    present: Option<Bits>,
    charge: Charge,
}

impl Buffer {
    fn with_capacity(element: &Type, length: usize, charge: Charge) -> Self {
        let element = &element.stored();
        let values = with_gaps(element);
        Buffer {
            elements: Elements::with_capacity(values.unwrap_or(element), length),
            present: values.map(|_| Bits::with_capacity(length)),
            charge,
        }
    }

    fn element_type(&self) -> Type {
        match &self.present {
            Some(_) => Type::Option(Arc::new(self.elements.ty())),
            None => self.elements.ty(),
        }
    }

    fn push(&mut self, value: Value) {
        match &mut self.present {
            Some(present) => {
                let value = into_optional(value);
                present.push(value.is_some());
                self.elements
                    .push(value.unwrap_or_else(|| self.elements.zero()));
            }
            None => self.elements.push(value),
        }
    }

    fn set(&mut self, i: usize, value: Value) {
        match &mut self.present {
            Some(present) => {
                let value = into_optional(value);
                present.set(i, value.is_some());
                self.elements
                    .set(i, value.unwrap_or_else(|| self.elements.zero()));
            }
            None => self.elements.set(i, value),
        }
    }

    fn get(&self, i: usize, charge: impl FnOnce(usize) -> Result<Charge>) -> Result<Value> {
        let Some(present) = &self.present else {
            return Ok(self.elements.get(i));
        };
        let value = present.get(i).then(|| self.elements.get(i));
        let charge = charge(usize::from(value.is_some()))?;
        Ok(optional(self.element_type(), value, charge))
    }
}

/// An `Option` as a value.
fn optional(ty: Type, value: Option<Value>, charge: Charge) -> Value {
    let case = u32::from(value.is_some());
    Value::charged(ty, case, value.into_iter().collect(), charge)
}

fn into_optional(value: Value) -> Option<Value> {
    match value {
        Value::Composite(option) => option.values().first().cloned(),
        other => unreachable!("the checker requires an Option, not {other:?}"),
    }
}

/// An array value. Cloning it shares the buffer.
#[derive(Clone, Debug)]
pub struct Array {
    buffer: Arc<Buffer>,
    start: usize,
    length: usize,
}

impl Array {
    /// See [`Value::equals`]. Arrays are equal if they have the same length and equal
    /// elements, so an array that contains NaN does not equal itself.
    pub(crate) fn equals(&self, other: &Array, budget: &mut u64) -> Option<bool> {
        if self.length != other.length {
            return Some(false);
        }
        spend(budget, self.length)?;
        if self.mask() != other.mask() {
            return Some(false);
        }
        let (a, b) = (self.window(), other.window());
        Some(match (&self.buffer.elements, &other.buffer.elements) {
            (Elements::Bool(x), Elements::Bool(y)) => x[a] == y[b],
            (Elements::I64(x), Elements::I64(y)) => x[a] == y[b],
            (Elements::F64(x), Elements::F64(y)) => x[a] == y[b],
            (Elements::String(x), Elements::String(y)) => x[a] == y[b],
            (Elements::Array(_, x), Elements::Array(_, y)) => {
                for (x, y) in x[a].iter().zip(&y[b]) {
                    if !x.equals(y, budget)? {
                        return Some(false);
                    }
                }
                true
            }
            (Elements::Composite(_, x), Elements::Composite(_, y)) => {
                for (x, y) in x[a].iter().zip(&y[b]) {
                    if !x.equals(y, budget)? {
                        return Some(false);
                    }
                }
                true
            }
            _ => false,
        })
    }

    /// Takes the number of parts of all elements from `budget`.
    pub(crate) fn measure(&self, budget: &mut u64) -> Option<()> {
        match &self.buffer.elements {
            Elements::Array(_, v) => v[self.window()].iter().try_for_each(|a| {
                spend(budget, a.length)?;
                a.measure(budget)
            }),
            Elements::Composite(_, v) => {
                v[self.window()].iter().try_for_each(|x| x.measure(budget))
            }
            _ => Some(()),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Value> {
        (0..self.length).filter_map(|i| self.get(i))
    }

    /// Creates an empty array with space for `length` elements, which are already
    /// counted. The caller adds exactly that many with [`Filling::add`].
    pub(crate) fn fill(element: &Type, length: usize, memory: &Memory) -> Result<Filling> {
        let charge = memory.reserve(element, length)?;
        Ok(Filling(Buffer::with_capacity(element, length, charge)))
    }

    /// An array of `length` numbers that `fill` writes.
    pub(crate) fn numbers(
        length: usize,
        memory: &Memory,
        fill: impl FnOnce(&mut Vec<f64>),
    ) -> Result<Array> {
        let charge = memory.reserve(&Type::F64, length)?;
        let mut numbers = Vec::with_capacity(length);
        fill(&mut numbers);
        assert_eq!(numbers.len(), length, "the counted length");
        let elements = Elements::F64(numbers);
        let present = None;
        Ok(Filling(Buffer {
            elements,
            present,
            charge,
        })
        .finish())
    }

    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn element_type(&self) -> Type {
        self.buffer.element_type()
    }

    fn window(&self) -> std::ops::Range<usize> {
        self.start..self.start + self.length
    }

    pub fn get(&self, index: usize) -> Option<Value> {
        let inside = index < self.length;
        let element = |i| self.buffer.get(i, |_| Ok(Charge::none())).ok();
        inside.then(|| element(self.start + index)).flatten()
    }

    /// An element for the running program. The index must be inside the array.
    pub(crate) fn element(&self, index: usize, memory: &Memory) -> Result<Value> {
        self.buffer.get(self.start + index, |n| memory.composite(n))
    }

    /// Which elements are present, or nothing if none can be missing.
    fn mask(&self) -> Option<Bits> {
        let window = self.window();
        let present = self.buffer.present.as_ref();
        present.map(|p| p.slice(window.start, window.end))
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

    fn is_unique(&mut self) -> bool {
        Arc::get_mut(&mut self.buffer).is_some()
    }

    /// Makes sure that nothing else uses the buffer.
    fn own(&mut self, memory: &Memory) -> Result<&mut Buffer> {
        if !self.is_unique() {
            let window = self.window();
            let elements = &self.buffer.elements;
            let charge = memory.reserve(&self.element_type(), self.length)?;
            let elements = elements.copy(window.start, window.end);
            self.buffer = Arc::new(Buffer {
                elements,
                present: self.mask(),
                charge,
            });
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
        self.own(memory)?.set(at, value);
        Ok(())
    }

    pub(crate) fn push(mut self, value: Value, memory: &Memory) -> Result<Array> {
        self.own(memory)?;
        let end = self.start + self.length;
        let buffer = self.own(memory)?;
        // Elements after the window belong to an array that no longer exists.
        each!(&mut buffer.elements, v => v.truncate(end));
        if let Some(present) = &mut buffer.present {
            present.truncate(end);
        }
        let bytes = buffer_bytes(&buffer.element_type(), end + 1);
        buffer
            .charge
            .resize(bytes.ok_or(Failure::Memory)?, memory)?;
        buffer.push(value);
        self.length += 1;
        Ok(self)
    }

    /// Adds the elements in index order, starting from zero.
    pub(crate) fn sum(&self) -> Result<Value> {
        match &self.buffer.elements {
            Elements::I64(v) if self.buffer.present.is_none() => {
                let mut total = 0_i64;
                for (i, x) in v[self.window()].iter().enumerate() {
                    total = i64::apply(Arithmetic::Add, total, *x).map_err(|f| f.at(i))?;
                }
                Ok(Value::I64(total))
            }
            Elements::F64(v) if self.buffer.present.is_none() => {
                let numbers = v[self.window()].iter();
                Ok(Value::F64(numbers.fold(0.0, |total, x| total + x)))
            }
            _ => unreachable!("the checker requires complete numbers"),
        }
    }
}

/// An array under construction.
pub(crate) struct Filling(Buffer);

impl Filling {
    pub fn add(&mut self, value: Value) {
        self.0.push(value);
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
    const ZERO: Self;
    fn apply(operator: Arithmetic, a: Self, b: Self) -> Result<Self>;
    fn negate(self) -> Result<Self>;
    /// The elements of an array and the array's window among them.
    fn slice(array: &Array) -> &[Self];
    fn vector(elements: &mut Elements) -> &mut Vec<Self>;
    /// The number in a value of this type.
    fn single(value: &Value) -> Self;
}

impl Number for i64 {
    const ZERO: i64 = 0;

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

    fn single(value: &Value) -> i64 {
        match value {
            Value::I64(x) => *x,
            other => unreachable!("the checker requires I64, not {other:?}"),
        }
    }
}

impl Number for f64 {
    const ZERO: f64 = 0.0;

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

    fn single(value: &Value) -> f64 {
        match value {
            Value::F64(x) => *x,
            other => unreachable!("the checker requires F64, not {other:?}"),
        }
    }
}

/// One side of an operation on numbers.
pub(crate) enum Operand {
    Array(Array),
    Number(Value),
    /// A single missing value.
    Missing,
}

impl Operand {
    pub fn new(value: Value) -> Operand {
        match value {
            Value::Array(array) => Operand::Array(array),
            Value::Composite(_) => match into_optional(value) {
                Some(value) => Operand::Number(value),
                None => Operand::Missing,
            },
            number => Operand::Number(number),
        }
    }
}

/// Replaces every element that is present in the result, in place if nothing else
/// uses the array. `mask` tells which ones are, if some may be missing.
fn update<T: Number>(
    mut array: Array,
    mask: Option<Bits>,
    memory: &Memory,
    step: impl Fn(usize, T) -> Result<T>,
) -> Result<Value> {
    array.own(memory)?;
    let window = array.window();
    let buffer = array.own(memory)?;
    let numbers = &mut T::vector(&mut buffer.elements)[window];
    match &mask {
        None => {
            for (i, x) in numbers.iter_mut().enumerate() {
                *x = step(i, *x).map_err(|f| f.at(i))?;
            }
        }
        Some(mask) => {
            for (i, x) in numbers.iter_mut().enumerate() {
                *x = match mask.get(i) {
                    true => step(i, *x).map_err(|f| f.at(i))?,
                    false => T::ZERO,
                };
            }
        }
    }
    if let Some(mask) = mask {
        array.set_mask(mask, memory)?;
    }
    Ok(Value::Array(array))
}

impl Array {
    /// Says which elements are present. The buffer must be the array's own.
    fn set_mask(&mut self, mask: Bits, memory: &Memory) -> Result<()> {
        let window = self.window();
        let buffer = self.own(memory)?;
        if window.start == 0 && each!(&buffer.elements, v => v.len()) == window.end {
            buffer.present = Some(mask);
        } else {
            let length = each!(&buffer.elements, v => v.len());
            let present = buffer
                .present
                .get_or_insert_with(|| Bits::repeat(false, length));
            for (i, at) in window.enumerate() {
                present.set(at, mask.get(i));
            }
        }
        let length = each!(&buffer.elements, v => v.len());
        let bytes = buffer_bytes(&buffer.element_type(), length);
        buffer.charge.resize(bytes.ok_or(Failure::Memory)?, memory)
    }

    /// The same buffer without its bitmap. Every element must be present.
    fn complete(mut self, memory: &Memory) -> Result<Array> {
        let buffer = self.own(memory)?;
        buffer.present = None;
        let length = each!(&buffer.elements, v => v.len());
        let bytes = buffer_bytes(&buffer.element_type(), length);
        buffer
            .charge
            .resize(bytes.ok_or(Failure::Memory)?, memory)?;
        Ok(self)
    }

    pub(crate) fn holds_i64(&self) -> bool {
        matches!(self.buffer.elements, Elements::I64(_))
    }

    fn count_present(&self) -> usize {
        match (&self.buffer.elements, self.mask()) {
            (_, Some(mask)) => mask.count_ones(),
            (Elements::Composite(_, v), None) => {
                let present = |x: &&Value| matches!(x, Value::Composite(c) if c.case == 1);
                v[self.window()].iter().filter(present).count()
            }
            _ => unreachable!("the checker requires elements that may be missing"),
        }
    }

    pub(crate) fn count_missing(&self) -> usize {
        self.length - self.count_present()
    }

    /// The elements that are present, without their `Option`.
    pub(crate) fn present(&self, element: &Type, memory: &Memory) -> Result<Array> {
        let count = self.count_present();
        if count == self.length && self.buffer.present.is_some() {
            return self.clone().complete(memory);
        }
        let mut filling = Array::fill(element, count, memory)?;
        for i in 0..self.length {
            if let Some(value) = self.value(i) {
                filling.add(value);
            }
        }
        Ok(filling.finish())
    }

    /// The array with `value` in the place of missing elements.
    pub(crate) fn fill_missing(
        &self,
        value: Value,
        element: &Type,
        memory: &Memory,
    ) -> Result<Array> {
        let mut filling = Array::fill(element, self.length, memory)?;
        for i in 0..self.length {
            filling.add(self.value(i).unwrap_or_else(|| value.clone()));
        }
        Ok(filling.finish())
    }

    /// The value in an element that may be missing.
    fn value(&self, i: usize) -> Option<Value> {
        let at = self.start + i;
        match (&self.buffer.present, &self.buffer.elements) {
            (Some(present), elements) => present.get(at).then(|| elements.get(at)),
            (None, elements) => into_optional(elements.get(at)),
        }
    }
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
    let mask = match (left.mask(), right.mask()) {
        (Some(mut a), Some(b)) => {
            a.and(&b);
            Some(a)
        }
        (a, b) => a.or(b),
    };
    if !left.is_unique() && right.is_unique() {
        let left = T::slice(&left);
        return update(right, mask, memory, |i, b| T::apply(operator, left[i], b));
    }
    let right = T::slice(&right);
    update(left, mask, memory, |i, a| T::apply(operator, a, right[i]))
}

/// An array with the length of `like` in which every element is missing.
fn all_missing(like: &Array, memory: &Memory) -> Result<Value> {
    let element = match like.element_type() {
        ty @ Type::Option(_) => ty,
        ty => Type::Option(Arc::new(ty)),
    };
    let charge = memory.reserve(&element, like.length)?;
    let mut buffer = Buffer::with_capacity(&element, like.length, charge);
    match &mut buffer.elements {
        Elements::I64(v) => v.resize(like.length, 0),
        Elements::F64(v) => v.resize(like.length, 0.0),
        _ => unreachable!("the checker requires numbers"),
    }
    buffer.present = Some(Bits::repeat(false, like.length));
    Ok(Value::Array(Filling(buffer).finish()))
}

/// Arithmetic in which at least one operand is an array.
pub(crate) fn arithmetic(
    operator: Arithmetic,
    left: Operand,
    right: Operand,
    memory: &Memory,
) -> Result<Value> {
    use Operand::{Missing, Number as One};
    match (left, right) {
        (Operand::Array(a), Operand::Array(b)) => match a.buffer.elements {
            Elements::I64(_) => combine::<i64>(operator, a, b, memory),
            _ => combine::<f64>(operator, a, b, memory),
        },
        (Operand::Array(a), One(b)) => {
            let mask = a.mask();
            match b {
                Value::I64(b) => update(a, mask, memory, |_, a| i64::apply(operator, a, b)),
                Value::F64(b) => update(a, mask, memory, |_, a| f64::apply(operator, a, b)),
                other => unreachable!("the checker requires a number, not {other:?}"),
            }
        }
        (One(a), Operand::Array(b)) => {
            let mask = b.mask();
            match a {
                Value::I64(a) => update(b, mask, memory, |_, b| i64::apply(operator, a, b)),
                Value::F64(a) => update(b, mask, memory, |_, b| f64::apply(operator, a, b)),
                other => unreachable!("the checker requires a number, not {other:?}"),
            }
        }
        (Operand::Array(like), Missing) | (Missing, Operand::Array(like)) => {
            all_missing(&like, memory)
        }
        _ => unreachable!("one side is an array"),
    }
}

/// Lets every element be missing, because the other operand can be.
pub(crate) fn allow_missing(value: Value, memory: &Memory) -> Result<Value> {
    let Value::Array(mut array) = value else {
        unreachable!("called for arrays")
    };
    if array.buffer.present.is_none() {
        let mask = Bits::repeat(true, array.length);
        array.own(memory)?;
        array.set_mask(mask, memory)?;
    }
    Ok(Value::Array(array))
}

/// Applies a function to every number that is present.
pub(crate) fn map<T: Number>(
    array: Array,
    memory: &Memory,
    function: impl Fn(T) -> Result<T>,
) -> Result<Value> {
    let mask = array.mask();
    update(array, mask, memory, |_, x| function(x))
}

/// Applies a function that changes the type of the numbers.
pub(crate) fn convert<T: Number>(
    array: &Array,
    element: &Type,
    memory: &Memory,
    function: impl Fn(T) -> Result<Value>,
) -> Result<Value> {
    let mask = array.mask();
    let charge = memory.reserve(element, array.length)?;
    let mut buffer = Buffer::with_capacity(element, array.length, charge);
    let zero = buffer.elements.zero();
    for (i, x) in T::slice(array).iter().enumerate() {
        let value = match mask.as_ref().is_none_or(|m| m.get(i)) {
            true => function(*x).map_err(|f| f.at(i))?,
            false => zero.clone(),
        };
        buffer.elements.push(value);
    }
    buffer.present = mask;
    Ok(Value::Array(Filling(buffer).finish()))
}

pub(crate) fn negate(array: Array, memory: &Memory) -> Result<Value> {
    let mask = array.mask();
    match array.buffer.elements {
        Elements::I64(_) => update(array, mask, memory, |_, x: i64| x.negate()),
        _ => update(array, mask, memory, |_, x: f64| x.negate()),
    }
}
