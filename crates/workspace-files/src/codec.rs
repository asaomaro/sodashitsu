use crate::{Error, Result, limits};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sodashitsu_protocol::json::{self as native, Limits};
use std::io::Write;
pub(crate) fn budget(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: if bytes == limits::SMALL_BYTES { 3 } else { 6 },
        max_nodes: if bytes == limits::SMALL_BYTES {
            64
        } else {
            20000
        },
    }
}
fn error(e: native::Error) -> Error {
    match e {
        native::Error::InvalidJson | native::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    }
}
pub(crate) fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8], max: usize) -> Result<T> {
    let value = native::parse(bytes, budget(max)).map_err(error)?;
    serde_json::from_value(value).map_err(|_| Error::Invalid)
}
pub(crate) fn value<T: serde::de::DeserializeOwned>(value: Value, max: usize) -> Result<T> {
    native::validate(&value, budget(max)).map_err(error)?;
    count(&value, max)?;
    serde_json::from_value(value).map_err(|_| Error::Invalid)
}
fn count<T: Serialize>(value: &T, max: usize) -> Result<()> {
    struct Count {
        len: usize,
        max: usize,
    }
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.max - self.len {
                return Err(std::io::Error::other("file budget"));
            }
            self.len += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(&mut Count { len: 0, max }, value).map_err(|_| Error::Limit)
}
pub(crate) fn encode<T: Serialize>(value: &T, max: usize) -> Result<Vec<u8>> {
    count(value, max)?;
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}
// deserialize_with makes Option fields mandatory too; null is explicit on wire.
pub(crate) fn field<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer)
}
macro_rules! dto {
 ($name:ident,$bytes:expr,{$($field:ident:$ty:ty),* $(,)?},$validate:expr)=>{
  #[derive(Clone,Debug,serde::Serialize)]
  pub struct $name {$($field:$ty),*}
  impl $name {
   pub fn new($($field:$ty),*)->crate::Result<Self>{let value=Self{$($field),*};($validate)(&value)?;Ok(value)}
   pub fn parse(bytes:&[u8])->crate::Result<Self>{crate::codec::decode(bytes,$bytes)}
   /// Values must originate in a duplicate-rejecting parser.
   pub fn from_value(value:serde_json::Value)->crate::Result<Self>{crate::codec::value(value,$bytes)}
   pub fn encode(&self)->crate::Result<Vec<u8>>{crate::codec::encode(self,$bytes)}
   $(pub fn $field(&self)->&$ty {&self.$field})*
  }
  impl<'de> serde::Deserialize<'de> for $name {
   fn deserialize<D:serde::Deserializer<'de>>(d:D)->std::result::Result<Self,D::Error>{
    #[derive(serde::Deserialize)] #[serde(deny_unknown_fields)]
    struct Raw {$(#[serde(deserialize_with="crate::codec::field")] $field:$ty),*}
    struct Object;
    impl<'de> serde::de::Visitor<'de> for Object {
     type Value=Raw;
     fn expecting(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("a current file object")}
     fn visit_map<A:serde::de::MapAccess<'de>>(self,map:A)->std::result::Result<Raw,A::Error>{
      <Raw as serde::Deserialize>::deserialize(serde::de::value::MapAccessDeserializer::new(map))
     }
    }
    let raw=d.deserialize_map(Object)?;
    Self::new($(raw.$field),*).map_err(|_|serde::de::Error::custom("invalid file value"))
   }
  }
 };
}
pub(crate) use dto;

macro_rules! string_enum {
 ($name:ident {$($variant:ident => $wire:literal),* $(,)?})=>{
  #[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
  pub enum $name {$($variant),*}
  impl serde::Serialize for $name {
   fn serialize<S:serde::Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{s.serialize_str(match self{$(Self::$variant=>$wire),*})}
  }
  impl<'de> serde::Deserialize<'de> for $name {
   fn deserialize<D:serde::Deserializer<'de>>(d:D)->std::result::Result<Self,D::Error>{
    let value=<String as serde::Deserialize>::deserialize(d)?;
    match value.as_str(){$($wire=>Ok(Self::$variant),)*_=>Err(serde::de::Error::custom("invalid file enum"))}
   }
  }
 };
}
pub(crate) use string_enum;
