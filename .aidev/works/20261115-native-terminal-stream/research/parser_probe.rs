use sodashitsu_terminal::{LiveSession, LiveConfig, QueryContext, ResponseRole};
fn main() {
 let make=|| LiveSession::new(LiveConfig{cols:8,rows:2,..LiveConfig::default()},QueryContext::default(),ResponseRole::Owner).unwrap();
 let mut a=make(); let mut b=make();
 a.feed(b"X\x1b[2J\x1b[H").unwrap();
 assert_eq!(a.view().projection().unwrap(),b.view().projection().unwrap());
 a.feed(b"\x1b[3b").unwrap(); b.feed(b"\x1b[3b").unwrap();
 assert_ne!(a.view().projection().unwrap(),b.view().projection().unwrap());
 println!("equal visible snapshots before REP; unequal after identical CSI 3 b: confirmed");
 let mut split=make(); split.feed(&[0xe7,0x95]).unwrap(); let before=split.view().projection().unwrap();
 split.feed(&[0x8c]).unwrap(); assert_ne!(before,split.view().projection().unwrap());
 println!("partial UTF8 lives in server parser; continuation completes glyph: confirmed");
}
