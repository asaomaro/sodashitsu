use serde::{Deserialize,Deserializer,de::{Visitor,MapAccess}};
use serde_json::value::RawValue;
struct Pairs<'a>(Vec<(&'a RawValue,&'a RawValue)>);
impl<'de> Deserialize<'de> for Pairs<'de> {
 fn deserialize<D:Deserializer<'de>>(de:D)->Result<Self,D::Error> {
  struct V;
  impl<'de> Visitor<'de> for V {
   type Value=Pairs<'de>;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result {f.write_str("object")}
   fn visit_map<M:MapAccess<'de>>(self,mut map:M)->Result<Self::Value,M::Error> {
    let mut pairs=Vec::new();while let Some(k)=map.next_key::<&'de RawValue>()? {pairs.push((k,map.next_value::<&'de RawValue>()?));}Ok(Pairs(pairs))
   }
  }
  de.deserialize_map(V)
 }
}
fn main() {
 for input in [r#"{"method":"m","id":1e400,"params":{"\ud800":1e400}}"#,r#"{"\ud800":0,"metho\u0064":"m","method":"last"}"#] {
  let raw: &RawValue=serde_json::from_str(input).unwrap();
  let pairs:Pairs=serde_json::from_str(raw.get()).unwrap();
  println!("raw object: {} keys; raw first key {}",pairs.0.len(),pairs.0[0].0.get());
 }
 let deep=format!("{{\"method\":\"m\",\"params\":{{\"deep\":{}0{}}}}}","[".repeat(32768),"]".repeat(32768));
 let raw:&RawValue=serde_json::from_str(&deep).unwrap();let pairs:Pairs=serde_json::from_str(raw.get()).unwrap();
 assert_eq!(pairs.0.len(),2);
 println!("raw deep JSON: 32768 levels accepted without tree recursion; {} bytes",deep.len());
 assert_eq!("1e400".parse::<f64>().unwrap(),f64::INFINITY);
}
