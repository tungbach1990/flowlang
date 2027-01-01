use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    let n: i64 = 250000;
    let mut i: i64 = 0;
    while i < n {
        let k = (i * 100003 + 7) % n;
        m.insert(format!("k_{}", k), i * 3 + 1);
        i += 1;
    }

    let mut total: i64 = 0;
    let mut hits: i64 = 0;
    let mut j: i64 = 0;
    while j < 500000 {
        let probe = (j * 200003 + 13) % 300000;
        if let Some(v) = m.get(&format!("k_{}", probe)) {
            total += *v;
            hits += 1;
        }
        j += 1;
    }

    println!("{} {} {}", m.len(), hits, total);
}
