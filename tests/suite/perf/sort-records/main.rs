use std::cmp::Reverse;

#[derive(Clone)]
struct Item {
    id: i64,
    score: i64,
    weight: i64,
    group: i64,
}

fn checksum(items: &[Item]) -> i64 {
    let mut acc: i64 = 0;
    for item in items {
        acc = (acc * 31 + item.id + item.score) % 1000000007;
    }
    acc
}

fn main() {
    let mut items: Vec<Item> = Vec::new();
    let mut state: i64 = 42;
    let n: i64 = 600000;
    let mut i: i64 = 0;
    while i < n {
        state = (state * 1103515245 + 12345) % 1000003;
        let score = state;
        state = (state * 1103515245 + 12345) % 1000003;
        let weight = state;
        let group = (score + weight) % 1024;
        items.push(Item {
            id: i,
            score,
            weight,
            group,
        });
        i += 1;
    }

    let mut by_score = items.clone();
    by_score.sort_by_key(|x| x.score);

    let mut by_weight = items.clone();
    by_weight.sort_by_key(|x| Reverse(x.weight));

    let mut by_group = items.clone();
    by_group.sort_by_key(|x| x.group);

    let mut by_mix = items.clone();
    by_mix.sort_by_key(|x| x.score + x.weight);

    let c1 = checksum(&by_score);
    let c2 = checksum(&by_weight);
    let c3 = checksum(&by_group);
    let c4 = checksum(&by_mix);

    println!("{} {} {} {} {}", items.len(), c1, c2, c3, c4);
}
