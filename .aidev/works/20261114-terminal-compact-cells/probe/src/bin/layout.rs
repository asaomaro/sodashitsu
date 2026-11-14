use alacritty_terminal::{term::cell::Cell as NativeCell,vte::ansi::Color};
use compact_cell_research::Cell;
use std::sync::Arc;
#[allow(dead_code)]
enum SafeAttributes { Inline([Color;2]), Rare(Arc<Vec<char>>) }
#[allow(dead_code)]
struct SafeCell { c:char,flags:u32,attributes:SafeAttributes }
fn main(){println!("native={}, safe_enum={}, provenance_preserving_union={}",std::mem::size_of::<NativeCell>(),std::mem::size_of::<SafeCell>(),std::mem::size_of::<Cell>());}
