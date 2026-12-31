//! Least squares by Householder QR (ADR-013). Columns are scaled to length 1, so the
//! units of the data do not matter, and the largest remaining column comes first,
//! which shows columns that depend on each other.

/// Which of a problem's properties prevented a solution.
#[derive(Debug, PartialEq)]
pub(crate) struct Dependent;

/// The factorization of a matrix with independent columns.
pub(crate) struct Factors {
    rows: usize,
    /// Above the diagonal: R. On and below it: the reflections, by column.
    columns: Vec<Vec<f64>>,
    diagonal: Vec<f64>,
    scales: Vec<f64>,
    /// The original position of each column.
    order: Vec<usize>,
}

/// The Euclidean length, without overflow or underflow on the way.
fn length(v: &[f64]) -> f64 {
    let largest = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if largest == 0.0 {
        return 0.0;
    }
    let square = v.iter().fold(0.0, |sum, x| {
        let x = x / largest;
        sum + x * x
    });
    largest * square.sqrt()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).fold(0.0, |sum, (a, b)| sum + a * b)
}

/// Applies the reflection along `v` to `x`.
fn reflect(v: &[f64], x: &mut [f64]) {
    let factor = 2.0 * dot(v, x) / dot(v, v);
    for (x, v) in x.iter_mut().zip(v) {
        *x -= factor * v;
    }
}

impl Factors {
    /// Factors the matrix with these columns, which must hold finite numbers.
    pub fn new(matrix: &[f64], rows: usize, count: usize) -> Result<Factors, Dependent> {
        if rows < count {
            return Err(Dependent);
        }
        let column = |j: usize| matrix[j * rows..(j + 1) * rows].to_vec();
        let mut columns: Vec<_> = (0..count).map(column).collect();
        let scales: Vec<_> = columns.iter().map(|c| length(c)).collect();
        for (column, scale) in columns.iter_mut().zip(&scales) {
            if *scale == 0.0 {
                return Err(Dependent);
            }
            column.iter_mut().for_each(|x| *x /= scale);
        }
        let mut order: Vec<_> = (0..count).collect();
        let mut diagonal = Vec::with_capacity(count);
        let tolerance = rows as f64 * f64::EPSILON;
        for k in 0..count {
            let mut largest = (k, length(&columns[k][k..]));
            for (j, column) in columns.iter().enumerate().skip(k + 1) {
                let rest = length(&column[k..]);
                if rest > largest.1 {
                    largest = (j, rest);
                }
            }
            columns.swap(k, largest.0);
            order.swap(k, largest.0);
            if largest.1 <= tolerance {
                return Err(Dependent);
            }
            // The sign avoids a difference of nearly equal numbers.
            let head = columns[k][k];
            let r = if head > 0.0 { -largest.1 } else { largest.1 };
            columns[k][k] = head - r;
            diagonal.push(r);
            let (before, after) = columns.split_at_mut(k + 1);
            for column in after {
                reflect(&before[k][k..], &mut column[k..]);
            }
        }
        Ok(Factors {
            rows,
            columns,
            diagonal,
            scales,
            order,
        })
    }

    /// The coefficients that bring the combination of the columns closest to `y`.
    pub fn solve(&self, y: &[f64]) -> Vec<f64> {
        assert_eq!(y.len(), self.rows, "one value for each row");
        let mut y = y.to_vec();
        for (k, column) in self.columns.iter().enumerate() {
            reflect(&column[k..], &mut y[k..]);
        }
        let count = self.columns.len();
        let mut solution = vec![0.0; count];
        for i in (0..count).rev() {
            let known = (i + 1..count).fold(0.0, |sum, k| sum + self.columns[k][i] * y[k]);
            y[i] = (y[i] - known) / self.diagonal[i];
            solution[self.order[i]] = y[i] / self.scales[self.order[i]];
        }
        solution
    }
}
