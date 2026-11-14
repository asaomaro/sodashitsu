//! Research-only native baseline. No production adapter or parity claim.
use alacritty_terminal::{Term, event::{Event, EventListener}, grid::Dimensions, index::{Column, Line}, term::{Config, TermMode, cell::Flags}, vte::ansi::Color as AColor};
use serde_json::{Value, json};
use std::{sync::{Arc, Mutex}, num::NonZeroU16};
#[derive(Clone,Default)]
struct Events(Arc<Mutex<Vec<String>>>);
impl EventListener for Events { fn send_event(&self,event:Event) {if let Event::PtyWrite(s)=event {self.0.lock().unwrap().push(s);}} }
#[derive(Clone,Copy)] struct Size {cols:usize, rows:usize}
impl Dimensions for Size {fn total_lines(&self)->usize{self.rows} fn screen_lines(&self)->usize{self.rows} fn columns(&self)->usize{self.cols}}
fn nz(n:usize)->NonZeroU16 {NonZeroU16::new(n as u16).unwrap()}
fn glyph(s: &str, width:u8)->String {if s.is_empty() && width!=0 {" ".into()} else {s.into()}}
fn ac(color:AColor)->(u32,i64) { match color { AColor::Spec(c)=>(0x3000000, ((c.r as i64)<<16)|((c.g as i64)<<8)|(c.b as i64)),AColor::Indexed(n)=>(0x2000000,n as i64),AColor::Named(n) if (n as u16)<16=>(0x1000000,n as i64),_=>(0,-1) } }
fn vc(color:vt100::Color)->(u32,i64) {match color {vt100::Color::Default=>(0,-1),vt100::Color::Idx(n)=>(if n<16{0x1000000}else{0x2000000},n as i64),vt100::Color::Rgb(r,g,b)=>(0x3000000,((r as i64)<<16)|((g as i64)<<8)|b as i64)}}
fn expected(c:&Value)->Value {
 let s=&c["expected"]["state"]; let b=&s["active"];let cols=s["cols"].as_u64().unwrap() as usize;let rows=s["rows"].as_u64().unwrap() as usize;let base=b["baseY"].as_u64().unwrap() as usize;
 let cells:Vec<Vec<Value>>=(base..base+rows).map(|y|(0..cols).map(|x|{let cell=&b["lines"][y]["cells"][x];let width=cell[1].as_u64().unwrap() as u8;json!([glyph(cell[0].as_str().unwrap(),width),width])}).collect()).collect();
 json!({"dimensions":[cols,rows],"cursor":[b["cursorX"],b["cursorY"]],"cells":cells,"inputModes":s["inputModes"],"responses":c["expected"]["responses"],"alternate":b["type"]=="alternate","attrs":b["lines"].as_array().unwrap()[base..base+rows].iter().map(|r|r["cells"].as_array().unwrap().iter().map(|c|Value::Array(c.as_array().unwrap()[2..].to_vec())).collect::<Vec<_>>()).collect::<Vec<_>>(),"links":s["activeLinks"].as_array().unwrap()[base..base+rows]})
}
static WIDTHS: std::sync::OnceLock<Vec<(u32,u32,u8)>> = std::sync::OnceLock::new();
fn original_width(c:char)->Option<usize> { if c.is_control() {return None;} let ranges=WIDTHS.get().unwrap();let cp=c as u32;let n=ranges.partition_point(|r|r.1<cp);Some(ranges[n].2 as usize) }
fn alacritty(c:&Value)->(Value,Vec<String>) {
 let mut size=Size{cols:c["cols"].as_u64().unwrap() as usize,rows:c["rows"].as_u64().unwrap() as usize};
 size.cols=size.cols.max(2); let events=Events::default();let mut term=Term::new(Config{scrolling_history:c["scrollback"].as_u64().unwrap() as usize,..Config::default()},&size,events.clone());term.set_compatibility_width(original_width);let mut parser: alacritty_terminal::vte::ansi::Processor=alacritty_terminal::vte::ansi::Processor::new();
 for op in c["ops"].as_array().unwrap() {
  if let Some(s)=op["write"].as_str(){parser.advance(&mut term,s.as_bytes());}
  if let Some(r)=op["resize"].as_array(){size=Size{cols:r[0].as_u64().unwrap() as usize,rows:r[1].as_u64().unwrap() as usize};size.cols=size.cols.max(2);term.resize_with_reflow(size,false);}
 }
 let g=term.grid();let cells:Vec<Vec<Value>>=(0..size.rows).map(|y|(0..size.cols).map(|x|{let cell=&g[Line(y as i32)][Column(x)];let width=if cell.flags.contains(Flags::WIDE_CHAR_SPACER){0}else if cell.flags.contains(Flags::WIDE_CHAR){2}else{1};let mut chars=if width==0{String::new()}else{if cell.c=='\t'{" ".into()}else{cell.c.to_string()}};if let Some(z)=cell.zerowidth(){chars.extend(z);};json!([chars,width])}).collect()).collect();
 let cursor_x=g.cursor.point.column.0+usize::from(g.cursor.input_needs_wrap);
 let attrs:Vec<Vec<Value>>=(0..size.rows).map(|y|(0..size.cols).map(|x|{let cell=&g[Line(y as i32)][Column(x)];let(fm,f)=ac(cell.fg);let(bm,b)=ac(cell.bg);json!([fm,f,bm,b,cell.flags.contains(Flags::BOLD),cell.flags.contains(Flags::DIM),cell.flags.contains(Flags::ITALIC),cell.flags.intersects(Flags::ALL_UNDERLINES),false,cell.flags.contains(Flags::INVERSE),cell.flags.contains(Flags::HIDDEN),cell.flags.contains(Flags::STRIKEOUT),false])}).collect()).collect();
 let links:Vec<Vec<Option<String>>>=(0..size.rows).map(|y|(0..size.cols).map(|x|g[Line(y as i32)][Column(x)].hyperlink().map(|h|h.uri().to_owned())).collect()).collect();
 let result=json!({"attrs":attrs,"links":links,"dimensions":[size.cols,size.rows],"cursor":[cursor_x,g.cursor.point.line.0],"cells":cells,"inputModes":{"bracketedPaste":term.mode().contains(TermMode::BRACKETED_PASTE),"applicationCursorKeys":term.mode().contains(TermMode::APP_CURSOR)},"alternate":term.mode().contains(TermMode::ALT_SCREEN)});
 let responses=events.0.lock().unwrap().clone();let mut result=result;result["responses"]=json!(responses);(result,responses)
}
fn vt(c:&Value)->Value {
 let mut parser=vt100::Parser::new(nz(c["rows"].as_u64().unwrap() as usize),nz(c["cols"].as_u64().unwrap() as usize),c["scrollback"].as_u64().unwrap() as usize);
 for op in c["ops"].as_array().unwrap(){
  if let Some(s)=op["write"].as_str(){parser.process(s.as_bytes());}
  if let Some(r)=op["resize"].as_array(){parser.set_size(nz(r[1].as_u64().unwrap() as usize),nz(r[0].as_u64().unwrap() as usize));}
 }
 let s=parser.screen();let(rows,cols)=s.size();let(y,x)=s.cursor_position();
 let cells:Vec<Vec<Value>>=(0..rows.get()).map(|y|(0..cols.get()).map(|x|{let cell=s.cell(y,x).unwrap();let width=if cell.is_wide_continuation(){0}else if cell.is_wide(){2}else{1};json!([glyph(cell.contents(),width),width])}).collect()).collect();
 let attrs:Vec<Vec<Value>>=(0..rows.get()).map(|y|(0..cols.get()).map(|x|{let cell=s.cell(y,x).unwrap();let(fm,f)=vc(cell.fgcolor());let(bm,b)=vc(cell.bgcolor());json!([fm,f,bm,b,cell.bold(),cell.dim(),cell.italic(),cell.underline(),false,cell.inverse(),false,false,false])}).collect()).collect();
 let links=vec![vec![None::<String>;cols.get() as usize]; rows.get() as usize];
 json!({"responses":[],"nativeSnapshot":s.state_formatted(),"attrs":attrs,"links":links,"dimensions":[cols.get(),rows.get()],"cursor":[x,y],"cells":cells,"inputModes":{"bracketedPaste":s.bracketed_paste(),"applicationCursorKeys":s.application_cursor()},"alternate":s.alternate_screen()})
}
fn compare(e:&Value,a:&Value)->Vec<String> { ["dimensions","cursor","cells","inputModes","alternate","attrs","links","responses"].into_iter().filter(|k|e[k]!=a[k]).map(str::to_owned).collect() }
fn main(){
 let input=std::env::args_os().nth(1).unwrap();
 let width_file=std::path::Path::new(&input).with_file_name("widths.json");let wd:Value=serde_json::from_slice(&std::fs::read(width_file).unwrap()).unwrap();
 let ranges=wd["profiles"]["6"].as_array().unwrap().iter().map(|v|(v[0].as_u64().unwrap() as u32,v[1].as_u64().unwrap() as u32,v[2].as_u64().unwrap() as u8)).collect();let _=WIDTHS.set(ranges);let data:Value=serde_json::from_slice(&std::fs::read(input).unwrap()).unwrap();let mut results=Vec::new();
 for c in data["cases"].as_array().unwrap(){let e=expected(c);let a=std::panic::catch_unwind(||alacritty(c));let v=std::panic::catch_unwind(||vt(c));let ar=match a {Ok((a,responses))=>json!({"differences":compare(&e,&a),"responses":responses,"observed":a}),Err(_)=>json!({"differences":["panic"],"panic":true})};let vr=match v {Ok(v)=>json!({"differences":compare(&e,&v),"observed":v}),Err(_)=>json!({"differences":["panic"],"panic":true})};results.push(json!({"name":c["name"],"alacritty":ar,"vt100":vr,"expected":e}));}
 println!("{}",serde_json::to_string(&json!({"note":"Research-only opt-in kernel hook assessment, not a shipping adapter: visible glyph/width/cursor/input mode/alternate. Blank null versus explicit space normalized. Attrs/links assessed natively; alacritty blink/overline and vt100 blink/hidden/strike/overline/link storage unavailable; those native missing bits reported false/null, not adapter stubs. No full history/serializer/OSC adapter assessed.","native_layout":{"alacritty_cell_bytes":std::mem::size_of::<alacritty_terminal::term::cell::Cell>(),"vt100_cell_bytes":std::mem::size_of::<vt100::Cell>()},"cases":results})).unwrap());
}
