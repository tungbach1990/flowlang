fn lcs(a: &[i64], b: &[i64]) -> i64 {
    let m = a.len();
    let n = b.len();
    let mut prev = vec![0i64; n + 1];
    let mut curr = vec![0i64; n + 1];
    for i in 1..=m {
        let ai = a[i - 1];
        curr[0] = 0;
        for j in 1..=n {
            if ai == b[j - 1] {
                curr[j] = prev[j - 1] + 1;
            } else if prev[j] >= curr[j - 1] {
                curr[j] = prev[j];
            } else {
                curr[j] = curr[j - 1];
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn main() {
    let m: usize = 14_000;
    let n: usize = 14_000;
    let mut a: Vec<i64> = Vec::with_capacity(m);
    let mut b: Vec<i64> = Vec::with_capacity(n);
    let mut seed: i64 = 42;
    for _ in 0..m {
        seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_647;
        a.push(seed % 8);
    }
    for _ in 0..n {
        seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_647;
        b.push(seed % 8);
    }
    println!("{}", lcs(&a, &b));
}
