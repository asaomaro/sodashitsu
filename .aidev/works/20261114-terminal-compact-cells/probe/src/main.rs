use compact_cell_research::Cell;
use alacritty_terminal::term::cell::Cell as NativeCell;
use std::io::{self, Write};
enum Keep {
    Old(Vec<Vec<Vec<NativeCell>>>),
    New(Vec<Vec<Vec<Cell>>>),
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n: usize = args[2].parse().unwrap();
    assert!([1,32].contains(&n));
    let keep = if args[1] == "old" {
        Keep::Old((0..n).map(|_| (0..5086).map(|_| vec![NativeCell::default();132]).collect()).collect())
    } else {
        assert_eq!(args[1],"new");
        Keep::New((0..n).map(|_| (0..5086).map(|_| vec![Cell::default();132]).collect()).collect())
    };
    println!("READY {} {}",args[1],n); io::stdout().flush().unwrap();
    let mut stop=String::new(); io::stdin().read_line(&mut stop).unwrap();
    match keep { Keep::Old(v) => {std::hint::black_box(v);},Keep::New(v) => {std::hint::black_box(v);} }
}
