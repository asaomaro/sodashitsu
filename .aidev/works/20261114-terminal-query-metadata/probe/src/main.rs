
fn percent_decode(s: &str) -> Option<String> {
    let mut out=Vec::with_capacity(s.len()); let mut i=0; let b=s.as_bytes();
    while i<b.len() { if b[i]==b'%' {
        let x=*b.get(i+1)?; let y=*b.get(i+2)?;
        out.push((x as char).to_digit(16)? as u8*16+(y as char).to_digit(16)? as u8); i+=3;
    } else {out.push(b[i]);i+=1;} }
    String::from_utf8(out).ok()
}
fn main(){
 let args:Vec<_>=std::env::args().collect();let f:serde_json::Value=serde_json::from_slice(&std::fs::read(&args[1]).unwrap()).unwrap();
 let mut count=0;
 for c in f["pathCases"].as_array().unwrap() {
  if c["kind"]!="osc7" || c["platform"]!="linux" {continue;}
  let actual=url::Url::parse(c["input"].as_str().unwrap()).ok().filter(|u|u.scheme()=="file").and_then(|u|percent_decode(u.path()));
  assert_eq!(serde_json::to_value(actual).unwrap(),c["expected"],"{}",c["input"]);count+=1;
 }
 println!("url2.5.8 + strict percent UTF8 decode: {count} original Linux OSC7 cases matched; Windows normalization not yet implemented");
}
