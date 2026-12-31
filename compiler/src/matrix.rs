//! Matrices of `F64`, stored column by column in one array (ADR-008).

use crate::array::{Array, Failure, Memory, Number};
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
