fn sieve(n: usize) -> (i64, usize) {
    let mut marks = Vec::new();
    for _ in 0..n {
        marks.push(true);
    }
    let mut p: usize = 2;
    while p * p < n {
        if marks[p] {
            let mut j = p * p;
            while j < n {
                marks[j] = false;
                j += p;
            }
        }
        p += 1;
    }
    let mut count: i64 = 0;
    let mut last: usize = 0;
    let mut k: usize = 2;
    while k < n {
        if marks[k] {
            count += 1;
            last = k;
        }
        k += 1;
    }
    (count, last)
}

fn main() {
    let (count, last) = sieve(50_000_000);
    println!("{} {}", count, last);
}
