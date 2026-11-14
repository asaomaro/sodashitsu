use sodashitsu_terminal::{Session,Config};
use std::io::{self,Write};
fn main(){
 let n:usize=std::env::args().nth(1).unwrap().parse().unwrap();
 let mut sessions=Vec::new();
 let input=("x".repeat(120)+"\r\n").repeat(6000);
 for _ in 0..n{let mut s=Session::new(Config::default()).unwrap();s.write(&input).unwrap();assert_eq!(s.view().normal().history_lines(),5000);sessions.push(s);}
 println!("READY {} {} {}",sessions.len(),sessions[0].view().normal().history_lines(),sessions[0].accepted_input_bytes());io::stdout().flush().unwrap();let mut done=String::new();io::stdin().read_line(&mut done).unwrap();std::hint::black_box(&sessions);
}
