fn main() {
    let mut acc: i64 = 1234567;
    let mut mix: i64 = 89;
    let mut i: i64 = 0;
    while i < 80_000_000 {
        acc = (acc * 1_103_515_245 + 12_345) % 2_147_483_647;
        mix = (mix * 31 + (acc & 1023) + (i & 255)) % 1_000_000_007;
        i += 1;
    }
    println!("{} {}", acc, mix);
}
