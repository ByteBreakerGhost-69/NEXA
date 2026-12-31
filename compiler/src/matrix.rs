//! Matrices of `F64`, stored column by column in one array (ADR-008).

use crate::array::{Array, Failure, Memory, Number};
use crate::linear::Factors;
use crate::value::Value;

/// A matrix value. Its columns are slices of `values`.
#[derive(Clone, Debug)]
pub struct Matrix {
    pub(crate) values: Array,
    pub(crate) rows: usize,
    pub(crate) columns: usize,
}

type Result<T> = std::result::Result<T, Failure>;

impl Matrix {
    /// Copies the columns, which must be arrays of one length.
    pub(crate) fn from_columns(columns: &Array, memory: &Memory) -> Result<Matrix> {
        let mut rows = None;
        for (i, column) in columns.iter().enumerate() {
            let length = as_array(&column).len();
            match rows {
                None => rows = Some(length),
                Some(rows) if rows != length => return Err(Failure::Column(i, length, rows)),
                Some(_) => {}
            }
        }
        let rows = rows.unwrap_or(0);
        let length = rows * columns.len();
        let values = Array::numbers(length, memory, |values| {
            for column in columns.iter() {
                values.extend_from_slice(f64::slice(as_array(&column)));
            }
        })?;
        Ok(Matrix {
            values,
            rows,
            columns: columns.len(),
        })
    }

    /// The position of a cell in `values`. Row and column must be inside.
    pub(crate) fn position(&self, row: usize, column: usize) -> usize {
        column * self.rows + row
    }

    /// Shares the storage of the matrix. The column must be inside.
    pub(crate) fn column(&self, column: usize) -> Array {
        let start = self.position(0, column);
        let slice = self.values.clone().slice(start, start + self.rows);
        slice.expect("the column is inside the matrix")
    }

    /// The matrix product. Every cell adds its products in the order of the inner
    /// index, starting from zero.
    pub(crate) fn multiply(&self, other: &Matrix, memory: &Memory) -> Result<Matrix> {
        let (rows, columns) = (self.rows, other.columns);
        let length = rows.checked_mul(columns).ok_or(Failure::Memory)?;
        let (a, b) = (f64::slice(&self.values), f64::slice(&other.values));
        let values = Array::numbers(length, memory, |values| {
            values.resize(length, 0.0);
            for (j, column) in values.chunks_exact_mut(rows.max(1)).enumerate() {
                for k in 0..self.columns {
                    let factor = b[other.position(k, j)];
                    let left = &a[k * rows..(k + 1) * rows];
                    for (cell, x) in column.iter_mut().zip(left) {
                        *cell += x * factor;
                    }
                }
            }
        })?;
        Ok(Matrix {
            values,
            rows,
            columns,
        })
    }

    pub(crate) fn transpose(&self, memory: &Memory) -> Result<Matrix> {
        let cells = f64::slice(&self.values);
        let values = Array::numbers(cells.len(), memory, |values| {
            for i in 0..self.rows {
                values.extend((0..self.columns).map(|j| cells[self.position(i, j)]));
            }
        })?;
        Ok(Matrix {
            values,
            rows: self.columns,
            columns: self.rows,
        })
    }

    /// Solves a least-squares problem for each column of `right`. Gives nothing if the
    /// columns of the matrix depend on each other. Numbers that are not finite make
    /// every coefficient NaN.
    pub(crate) fn solve(&self, right: &Matrix, memory: &Memory) -> Result<Option<Matrix>> {
        let (a, b) = (f64::slice(&self.values), f64::slice(&right.values));
        let (rows, columns) = (self.columns, right.columns);
        let length = rows.checked_mul(columns).ok_or(Failure::Memory)?;
        let shape = |values| Matrix {
            values,
            rows,
            columns,
        };
        if !a.iter().chain(b).all(|x| x.is_finite()) {
            let values = Array::numbers(length, memory, |v| v.resize(length, f64::NAN))?;
            return Ok(Some(shape(values)));
        }
        // The factorization works on a copy, which counts while it exists.
        let copy = Array::numbers(a.len(), memory, |v| v.extend_from_slice(a))?;
        let Ok(factors) = Factors::new(f64::slice(&copy), self.rows, self.columns) else {
            return Ok(None);
        };
        let values = Array::numbers(length, memory, |values| {
            for j in 0..right.columns {
                let column = &b[j * right.rows..(j + 1) * right.rows];
                values.extend(factors.solve(column));
            }
        })?;
        Ok(Some(shape(values)))
    }

    /// The square matrix with ones on the diagonal.
    pub(crate) fn identity(size: usize, memory: &Memory) -> Result<Matrix> {
        let length = size.checked_mul(size).ok_or(Failure::Memory)?;
        let values = Array::numbers(length, memory, |values| {
            values.resize(length, 0.0);
            values.iter_mut().step_by(size + 1).for_each(|x| *x = 1.0);
        })?;
        Ok(Matrix {
            values,
            rows: size,
            columns: size,
        })
    }

    /// A matrix with the array as its only column.
    pub(crate) fn single(values: Array) -> Matrix {
        Matrix {
            rows: values.len(),
            columns: 1,
            values,
        }
    }

    pub(crate) fn equals(&self, other: &Matrix, budget: &mut u64) -> Option<bool> {
        if (self.rows, self.columns) != (other.rows, other.columns) {
            return Some(false);
        }
        self.values.equals(&other.values, budget)
    }

    pub fn row_count(&self) -> usize {
        self.rows
    }

    pub fn column_count(&self) -> usize {
        self.columns
    }

    /// Each column as an array.
    pub fn columns(&self) -> impl Iterator<Item = Array> {
        (0..self.columns).map(|j| self.column(j))
    }
}

fn as_array(value: &Value) -> &Array {
    match value {
        Value::Array(array) => array,
        other => unreachable!("the checker requires an array, not {other:?}"),
    }
}
