use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    let mut i = 0;
    while i < 50000 {
        m.insert(format!("k{}", i), i);
        i += 1;
    }
    let mut total = 0i64;
    let mut j = 0;
    while j < 50000 {
        if let Some(v) = m.get(&format!("k{}", j)) {
            total += *v;
        }
        j += 1;
    }
    println!("{} {}", m.len(), total);
}
