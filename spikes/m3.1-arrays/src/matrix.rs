//! Column-major against row-major storage, on what regression work does with a
//! matrix whose rows are observations and whose columns are variables.

use std::hint::black_box;

use crate::{Random, time};

/// Values with a fixed number of rows and columns. The layout is up to the caller.
#[derive(Clone, PartialEq, Debug)]
struct Matrix {
    rows: usize,
    columns: usize,
    values: Vec<f64>,
}

impl Matrix {
    fn transposed_layout(&self) -> Matrix {
        // Reads this as column-major and writes row-major.
        let mut values = Vec::with_capacity(self.values.len());
        for r in 0..self.rows {
            values.extend((0..self.columns).map(|c| self.values[c * self.rows + r]));
        }
        Matrix { values, ..*self }
    }
}

/// X'X from column-major storage: one product per pair of columns.
fn cross_by_column(x: &Matrix) -> Vec<f64> {
    let k = x.columns;
    let mut out = vec![0.0; k * k];
    let columns: Vec<&[f64]> = x.values.chunks(x.rows).collect();
    for i in 0..k {
        for j in i..k {
            let pairs = columns[i].iter().zip(columns[j]);
            let sum = pairs.fold(0.0, |sum, (a, b)| sum + a * b);
            out[i * k + j] = sum;
            out[j * k + i] = sum;
        }
    }
    out
}

/// The same, copying a few rows at a time into row order for the row method.
fn cross_by_column_blocked(x: &Matrix) -> Vec<f64> {
    const BLOCK: usize = 128;
    let k = x.columns;
    let mut out = vec![0.0; k * k];
    let mut block = vec![0.0; BLOCK * k];
    for first in (0..x.rows).step_by(BLOCK) {
        let count = BLOCK.min(x.rows - first);
        for (c, column) in x.values.chunks(x.rows).enumerate() {
            let places = block[c..].iter_mut().step_by(k);
            let part = &column[first..first + count];
            places.zip(part).for_each(|(place, v)| *place = *v);
        }
        add_rows(&block[..count * k], k, &mut out);
    }
    mirror(&mut out, k);
    out
}

/// Adds every row's products to the upper half of `out`.
fn add_rows(rows: &[f64], k: usize, out: &mut [f64]) {
    for row in rows.chunks(k) {
        for i in 0..k {
            let a = row[i];
            for (sum, b) in out[i * k + i..(i + 1) * k].iter_mut().zip(&row[i..]) {
                *sum += a * b;
            }
        }
    }
}

fn mirror(out: &mut [f64], k: usize) {
    for i in 0..k {
        for j in 0..i {
            out[i * k + j] = out[j * k + i];
        }
    }
}

/// X'X from row-major storage: every row adds to all sums.
fn cross_by_row(x: &Matrix) -> Vec<f64> {
    let k = x.columns;
    let mut out = vec![0.0; k * k];
    add_rows(&x.values, k, &mut out);
    mirror(&mut out, k);
    out
}

fn demean_by_column(x: &Matrix) -> Matrix {
    let mut out = x.clone();
    for column in out.values.chunks_mut(x.rows) {
        let mean = column.iter().sum::<f64>() / x.rows as f64;
        column.iter_mut().for_each(|v| *v -= mean);
    }
    out
}

fn demean_by_row(x: &Matrix) -> Matrix {
    let mut means = vec![0.0; x.columns];
    for row in x.values.chunks(x.columns) {
        means.iter_mut().zip(row).for_each(|(m, v)| *m += v);
    }
    means.iter_mut().for_each(|m| *m /= x.rows as f64);
    let mut out = x.clone();
    for row in out.values.chunks_mut(x.columns) {
        row.iter_mut().zip(&means).for_each(|(v, m)| *v -= m);
    }
    out
}

/// Adds a variable.
fn append_by_column(x: &Matrix, new: &[f64]) -> Matrix {
    let mut values = Vec::with_capacity(x.values.len() + new.len());
    values.extend_from_slice(&x.values);
    values.extend_from_slice(new);
    Matrix {
        rows: x.rows,
        columns: x.columns + 1,
        values,
    }
}

fn append_by_row(x: &Matrix, new: &[f64]) -> Matrix {
    let mut values = Vec::with_capacity(x.values.len() + new.len());
    for (row, v) in x.values.chunks(x.columns).zip(new) {
        values.extend_from_slice(row);
        values.push(*v);
    }
    Matrix {
        rows: x.rows,
        columns: x.columns + 1,
        values,
    }
}

/// Keeps some observations.
fn filter_by_column(x: &Matrix, keep: &[bool]) -> Matrix {
    let rows = keep.iter().filter(|k| **k).count();
    let mut values = Vec::with_capacity(rows * x.columns);
    for column in x.values.chunks(x.rows) {
        let kept = column.iter().zip(keep).filter(|(_, k)| **k);
        values.extend(kept.map(|(v, _)| *v));
    }
    Matrix {
        rows,
        columns: x.columns,
        values,
    }
}

fn filter_by_row(x: &Matrix, keep: &[bool]) -> Matrix {
    let rows = keep.iter().filter(|k| **k).count();
    let mut values = Vec::with_capacity(rows * x.columns);
    let kept = x.values.chunks(x.columns).zip(keep).filter(|(_, k)| **k);
    kept.for_each(|(row, _)| values.extend_from_slice(row));
    Matrix {
        rows,
        columns: x.columns,
        values,
    }
}

fn sum_column_by_column(x: &Matrix, c: usize) -> f64 {
    x.values[c * x.rows..(c + 1) * x.rows].iter().sum()
}

fn sum_column_by_row(x: &Matrix, c: usize) -> f64 {
    x.values.iter().skip(c).step_by(x.columns).sum()
}

fn random_matrix(rows: usize, columns: usize) -> Matrix {
    let mut random = Random(3);
    Matrix {
        rows,
        columns,
        values: (0..rows * columns).map(|_| random.number()).collect(),
    }
}

pub fn compare() {
    let (rows, columns) = (100_000, 20);
    let x = random_matrix(rows, columns);
    let y = x.transposed_layout();
    let new: Vec<f64> = (0..rows).map(|r| r as f64).collect();
    let mut random = Random(5);
    let keep: Vec<bool> = (0..rows).map(|_| random.number() < 0.5).collect();

    let expected = cross_by_row(&y);
    assert_eq!(cross_by_column(&x), expected);
    assert_eq!(cross_by_column_blocked(&x), expected);
    assert_eq!(demean_by_column(&x).transposed_layout(), demean_by_row(&y));
    assert_eq!(
        append_by_column(&x, &new).transposed_layout(),
        append_by_row(&y, &new)
    );
    assert_eq!(
        filter_by_column(&x, &keep).transposed_layout(),
        filter_by_row(&y, &keep)
    );
    assert_eq!(sum_column_by_column(&x, 7), sum_column_by_row(&y, 7));

    println!("3. Matrix layout, {rows} observations of {columns} variables, times in ms");
    println!("   {:<34}{:>14}{:>12}", "", "column-major", "row-major");
    let row = |name: &str, by_column: f64, by_row: f64| {
        println!("   {name:<34}{by_column:>14.2}{by_row:>12.2}");
    };
    row(
        "sum one variable",
        time(|| sum_column_by_column(black_box(&x), 7)),
        time(|| sum_column_by_row(black_box(&y), 7)),
    );
    row(
        "subtract each variable's mean",
        time(|| demean_by_column(black_box(&x))),
        time(|| demean_by_row(black_box(&y))),
    );
    row(
        "add a variable",
        time(|| append_by_column(black_box(&x), &new)),
        time(|| append_by_row(black_box(&y), &new)),
    );
    row(
        "keep half of the observations",
        time(|| filter_by_column(black_box(&x), &keep)),
        time(|| filter_by_row(black_box(&y), &keep)),
    );
    let by_row = time(|| cross_by_row(black_box(&y)));
    row(
        "X'X, one pair at a time",
        time(|| cross_by_column(black_box(&x))),
        by_row,
    );
    row(
        "X'X, through small row blocks",
        time(|| cross_by_column_blocked(black_box(&x))),
        by_row,
    );
    println!("   (row-major has one X'X method; it is shown twice)\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_example_is_right() {
        // Observations (1, 2), (3, 4), (5, 6).
        let x = Matrix {
            rows: 3,
            columns: 2,
            values: vec![1.0, 3.0, 5.0, 2.0, 4.0, 6.0],
        };
        let y = x.transposed_layout();
        assert_eq!(y.values, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let expected = [35.0, 44.0, 44.0, 56.0];
        assert_eq!(cross_by_column(&x), expected);
        assert_eq!(cross_by_column_blocked(&x), expected);
        assert_eq!(cross_by_row(&y), expected);
        assert_eq!(
            demean_by_column(&x).values,
            [-2.0, 0.0, 2.0, -2.0, 0.0, 2.0]
        );
        let kept = filter_by_column(&x, &[true, false, true]);
        assert_eq!(kept.values, [1.0, 5.0, 2.0, 6.0]);
    }

    #[test]
    fn both_layouts_agree_for_many_shapes() {
        for rows in [1, 7, 33] {
            for columns in [1, 3, 8, 9, 17] {
                let x = random_matrix(rows, columns);
                let expected = cross_by_row(&x.transposed_layout());
                assert_eq!(cross_by_column(&x), expected);
                assert_eq!(cross_by_column_blocked(&x), expected);
            }
        }
    }
}
