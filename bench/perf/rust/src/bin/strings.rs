fn main() {
    let mut s = String::from("  a,b,c  ");
    let mut i = 0;
    while i < 20000 {
        s = s.replace(',', "-").trim().to_string();
        i += 1;
    }
    println!("{} {}", s, s.chars().count());
}
