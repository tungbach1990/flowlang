enum Tree {
    Leaf { value: i64 },
    Node { val: i64, left: Box<Tree>, right: Box<Tree> },
}

fn build(depth: i64, seed: i64) -> Tree {
    if depth <= 0 {
        return Tree::Leaf { value: seed };
    }
    let left_seed = (seed * 31 + 17) % 1000003;
    let right_seed = (seed * 37 + 23) % 1000003;
    Tree::Node {
        val: seed,
        left: Box::new(build(depth - 1, left_seed)),
        right: Box::new(build(depth - 1, right_seed)),
    }
}

fn eval(t: Tree) -> i64 {
    match t {
        Tree::Leaf { value: v } => v,
        Tree::Node { val: v, left: l, right: r } => {
            (v + eval(*l) * 3 + eval(*r) * 5) % 1000000007
        }
    }
}

fn main() {
    let mut total: i64 = 0;
    let mut seed: i64 = 17;
    let mut round: i64 = 0;
    while round < 120 {
        seed = (seed * 1103515245 + 12345) % 1000003;
        let tree = build(15, seed);
        total = (total + eval(tree)) % 1000000007;
        round += 1;
    }

    println!("{}", total);
}
