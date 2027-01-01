use std::collections::BTreeMap;

fn main() {
    let base = ["alpha", "beta", "gamma", "delta", "echo", "foxtrot", "golf", "hotel"];
    let mut vocab: Vec<String> = Vec::new();
    let mut k: i64 = 0;
    while k < 128 {
        vocab.push(format!("w{}_{}", k, base[(k % 8) as usize]));
        k += 1;
    }

    let mut lines: Vec<String> = Vec::new();
    let mut state: i64 = 77;
    let mut li: i64 = 0;
    while li < 500 {
        let mut line = String::new();
        let mut wi: i64 = 0;
        while wi < 40 {
            state = (state * 1103515245 + 12345) % 1000003;
            if wi > 0 {
                if wi % 7 == 0 {
                    line.push_str("  ");
                } else {
                    line.push_str(" ");
                }
            }
            line.push_str(&vocab[(state % 128) as usize]);
            wi += 1;
        }
        lines.push(line);
        li += 1;
    }

    let mut total_words: i64 = 0;
    let mut long_words: i64 = 0;
    let mut with_a: i64 = 0;
    let mut unique_sum: i64 = 0;
    let mut probe_sum: i64 = 0;

    let mut round: i64 = 0;
    while round < 40 {
        let mut words: Vec<String> = Vec::new();
        for line in &lines {
            for raw in line.split(' ') {
                let w = raw.trim();
                if !w.is_empty() {
                    total_words += 1;
                    if w.chars().count() >= 8 {
                        long_words += 1;
                    }
                    if w.contains('a') {
                        with_a += 1;
                    }
                    words.push(w.to_string());
                }
            }
        }

        words.sort();
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        let total = words.len();
        if total > 0 {
            let mut cur = words[0].clone();
            let mut run: i64 = 1;
            let mut idx: usize = 1;
            while idx < total {
                let item = &words[idx];
                if *item == cur {
                    run += 1;
                } else {
                    counts.insert(cur, run);
                    cur = item.clone();
                    run = 1;
                }
                idx += 1;
            }
            counts.insert(cur, run);
        }

        unique_sum += counts.len() as i64;
        if let Some(c) = counts.get("w0_alpha") {
            probe_sum += *c;
        }
        if let Some(c) = counts.get("w63_hotel") {
            probe_sum += *c;
        }
        round += 1;
    }

    println!(
        "{} {} {} {} {}",
        total_words, long_words, with_a, unique_sum, probe_sum
    );
}
