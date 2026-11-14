use alacritty_terminal::{Term,event::VoidListener,grid::Dimensions,index::{Line,Column},term::{Config,cell::Flags,TermMode},vte::ansi::Processor};
struct Size;
impl Dimensions for Size {fn columns(&self)->usize{8}fn screen_lines(&self)->usize{3}fn total_lines(&self)->usize{3}}
fn run(text:&str,compat:bool)->Term<VoidListener>{let mut t=Term::new(Config::default(),&Size,VoidListener);if compat{t.set_compatibility_extensions(true);}let mut p:Processor=Processor::new();p.advance(&mut t,text.as_bytes());t}
fn main(){
 for compat in [false,true]{
  let t=run("\x1b[1;5;53mA\x1b[21mB",compat);let a=&t.grid()[Line(0)][Column(0)];let b=&t.grid()[Line(0)][Column(1)];
  assert!(a.flags.contains(Flags::BOLD));assert_eq!(a.flags.contains(Flags::BLINK),compat);assert_eq!(a.flags.contains(Flags::OVERLINE),compat);assert_eq!(b.flags.contains(Flags::BOLD),compat);assert_eq!(b.flags.contains(Flags::DOUBLE_UNDERLINE),compat);
  let t=run("0123456789\x1b[?45h\x1b[2;1H\x08X",compat);assert_eq!(t.mode().contains(TermMode::REVERSE_WRAP),compat);assert_eq!((t.grid().cursor.point.column.0,t.grid().cursor.point.line.0),if compat{(7,0)}else{(1,1)});
  let t=run("\x1b[1mA\x1b[!pB",compat);assert_eq!(t.grid()[Line(0)][Column(1)].flags.contains(Flags::BOLD),!compat);
 }
 println!("default behavior and explicit opt-in checked; native cell bytes={}",std::mem::size_of::<alacritty_terminal::term::cell::Cell>());
}
