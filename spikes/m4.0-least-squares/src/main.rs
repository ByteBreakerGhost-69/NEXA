//! Solves the least-squares problems on standard input with two methods.
//! Input: a line `name rows columns`, then the values of X by column, then y, all as
//! hexadecimal bit patterns. Output: `name method coefficients...`, or `singular`.
use std::io::Read;

/// X'X b = X'y, solved with a Cholesky factorization.
fn normal_equations(x: &[f64], y: &[f64], rows: usize, columns: usize) -> Option<Vec<f64>> {
    let column = |j: usize| &x[j * rows..(j + 1) * rows];
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut l = vec![0.0; columns * columns];
    for i in 0..columns {
        for j in 0..=i {
            let known: f64 = (0..j).map(|k| l[i * columns + k] * l[j * columns + k]).sum();
            let rest = dot(column(i), column(j)) - known;
            l[i * columns + j] = match i == j {
                true if rest <= 0.0 => return None,
                true => rest.sqrt(),
                false => rest / l[j * columns + j],
            };
        }
    }
    let mut b: Vec<f64> = (0..columns).map(|j| dot(column(j), y)).collect();
    for i in 0..columns {
        let known: f64 = (0..i).map(|k| l[i * columns + k] * b[k]).sum();
        b[i] = (b[i] - known) / l[i * columns + i];
    }
    for i in (0..columns).rev() {
        let known: f64 = (i + 1..columns).map(|k| l[k * columns + i] * b[k]).sum();
        b[i] = (b[i] - known) / l[i * columns + i];
    }
    Some(b)
}

/// Householder QR of the scaled columns, largest remaining column first.
fn householder(x: &[f64], y: &[f64], rows: usize, columns: usize) -> Option<Vec<f64>> {
    let mut a: Vec<Vec<f64>> = x.chunks(rows).map(|c| c.to_vec()).collect();
    let mut y = y.to_vec();
    let norm = |v: &[f64]| {
        let largest = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        if largest == 0.0 {
            return 0.0;
        }
        largest * v.iter().map(|x| (x / largest) * (x / largest)).sum::<f64>().sqrt()
    };
    let scales: Vec<f64> = a.iter().map(|c| norm(c)).collect();
    for (c, s) in a.iter_mut().zip(&scales) {
        if *s == 0.0 {
            return None;
        }
        c.iter_mut().for_each(|x| *x /= s);
    }
    let mut order: Vec<usize> = (0..columns).collect();
    let tolerance = rows.max(columns) as f64 * f64::EPSILON;
    for k in 0..columns {
        let rest = |j: &usize| norm(&a[*j][k..]);
        let best = (k..columns).max_by(|i, j| rest(i).total_cmp(&rest(j)))?;
        a.swap(k, best);
        order.swap(k, best);
        let length = norm(&a[k][k..]);
        if length <= tolerance {
            return None;
        }
        let head = a[k][k];
        let r = if head > 0.0 { -length } else { length };
        let mut v = a[k][k..].to_vec();
        v[0] = head - r;
        let square: f64 = v.iter().map(|x| x * x).sum();
        let reflect = |c: &mut [f64]| {
            let dot: f64 = v.iter().zip(c.iter()).map(|(v, c)| v * c).sum();
            let factor = 2.0 * dot / square;
            c.iter_mut().zip(&v).for_each(|(c, v)| *c -= factor * v);
        };
        a[k + 1..].iter_mut().for_each(|c| reflect(&mut c[k..]));
        reflect(&mut y[k..]);
        a[k][k] = r;
    }
    let mut b = vec![0.0; columns];
    for i in (0..columns).rev() {
        let known: f64 = (i + 1..columns).map(|k| a[k][i] * b[k]).sum();
        b[i] = (y[i] - known) / a[i][i];
    }
    let mut result = vec![0.0; columns];
    for (value, j) in b.into_iter().zip(order) {
        result[j] = value / scales[j];
    }
    Some(result)
}

fn main() {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    let mut words = text.split_whitespace();
    while let Some(name) = words.next() {
        let mut count = || words.next().unwrap().parse::<usize>().unwrap();
        let (rows, columns) = (count(), count());
        let mut numbers = |n: usize| -> Vec<f64> {
            let bits = |w: &str| f64::from_bits(u64::from_str_radix(w, 16).unwrap());
            (0..n).map(|_| bits(words.next().unwrap())).collect()
        };
        let (x, y) = (numbers(rows * columns), numbers(rows));
        for (method, solve) in [
            ("normal", normal_equations as fn(&[f64], &[f64], usize, usize) -> _),
            ("householder", householder),
        ] {
            let result = match solve(&x, &y, rows, columns) {
                Some(b) => b.iter().map(|b| format!("{:016x}", b.to_bits())).collect::<Vec<_>>().join(" "),
                None => "singular".into(),
            };
            println!("{name} {method} {result}");
        }
    }
}
