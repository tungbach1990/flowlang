fn matmul_checksum(a: &[f64], b: &[f64], n: usize) -> f64 {
    let mut c: Vec<f64> = Vec::with_capacity(n * n);
    for i in 0..n {
        let row_i = i * n;
        for j in 0..n {
            let mut s = 0.0f64;
            for k in 0..n {
                s += a[row_i + k] * b[k * n + j];
            }
            c.push(s);
        }
    }
    let mut total = 0.0f64;
    for v in &c {
        total += *v;
    }
    total
}

fn main() {
    let n: usize = 600;
    let mut a: Vec<f64> = Vec::with_capacity(n * n);
    let mut b: Vec<f64> = Vec::with_capacity(n * n);
    for idx in 0..(n * n) {
        a.push(((idx * 17 + 3) % 97) as f64 * 0.125);
        b.push(((idx * 31 + 7) % 89) as f64 * 0.125);
    }
    let total = matmul_checksum(&a, &b, n);
    println!("{}", total.round() as i64);
}
