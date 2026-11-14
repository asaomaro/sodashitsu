//! Syntax-validated JSON borrowing its input. This is not a materialized JS value:
//! duplicate fields, surrogate escapes and overflowing number lexemes stay raw.
use serde::{
    Deserializer,
    de::{MapAccess, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{fmt, str::Chars};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Object,
    Array,
    String,
    Number,
    Bool,
    Null,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidJson;
impl fmt::Display for InvalidJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid JSON")
    }
}
impl std::error::Error for InvalidJson {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectError {
    NotObject,
    InvalidJson,
}
impl fmt::Display for ObjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotObject => "expected JSON object",
            Self::InvalidJson => "invalid JSON object",
        })
    }
}
impl std::error::Error for ObjectError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayError {
    NotArray,
    InvalidJson,
}
impl fmt::Display for ArrayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotArray => "expected JSON array",
            Self::InvalidJson => "invalid JSON array",
        })
    }
}
impl std::error::Error for ArrayError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextError {
    NotString,
    TooLong,
    InvalidString,
}
impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotString => "expected JSON string",
            Self::TooLong => "UTF-16 length limit exceeded",
            Self::InvalidString => "invalid JSON string",
        })
    }
}
impl std::error::Error for TextError {}

/// Owns UTF-16 code units, including unpaired surrogates accepted by JSON.parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Utf16String(Vec<u16>);
impl From<&str> for Utf16String {
    fn from(text: &str) -> Self {
        Self(text.encode_utf16().collect())
    }
}
impl Utf16String {
    pub fn units(&self) -> &[u16] {
        &self.0
    }
    pub fn matches(&self, text: &str) -> bool {
        self.0.iter().copied().eq(text.encode_utf16())
    }
    pub fn to_string_strict(&self) -> Result<String, std::string::FromUtf16Error> {
        String::from_utf16(&self.0)
    }
    /// JSON.stringify string escaping, retaining unpaired UTF-16 surrogates.
    pub fn to_json_string(&self) -> String {
        let mut out = String::with_capacity(self.0.len() + 2);
        let result: Result<(), std::convert::Infallible> =
            quote_units(self.0.iter().copied(), |part| {
                out.push_str(part);
                Ok(())
            });
        match result {
            Ok(()) => out,
            Err(never) => match never {},
        }
    }
}

/// Shared with the bounded emitter; all output goes through the fallible sink.
pub(crate) fn quote_units<E>(
    units: impl Iterator<Item = u16>,
    mut emit: impl FnMut(&str) -> Result<(), E>,
) -> Result<(), E> {
    fn escape<E>(unit: u16, emit: &mut impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
        const HEX: [&str; 16] = [
            "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f",
        ];
        emit("\\u")?;
        for shift in [12, 8, 4, 0] {
            emit(HEX[((unit >> shift) & 15) as usize])?;
        }
        Ok(())
    }
    emit("\"")?;
    for value in char::decode_utf16(units) {
        match value {
            Err(error) => escape(error.unpaired_surrogate(), &mut emit)?,
            Ok(ch) => match ch {
                '"' => emit("\\\"")?,
                '\\' => emit("\\\\")?,
                '\u{8}' => emit("\\b")?,
                '\u{c}' => emit("\\f")?,
                '\n' => emit("\\n")?,
                '\r' => emit("\\r")?,
                '\t' => emit("\\t")?,
                '\u{0}'..='\u{1f}' => escape(ch as u16, &mut emit)?,
                _ => {
                    let mut buffer = [0; 4];
                    emit(ch.encode_utf8(&mut buffer))?;
                }
            },
        }
    }
    emit("\"")
}

#[derive(Clone, Copy)]
pub struct RawJson<'a> {
    raw: &'a RawValue,
}
impl fmt::Debug for RawJson<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawJson")
            .field("kind", &self.kind())
            .field("bytes", &self.raw.get().len())
            .finish()
    }
}
/// Validates one complete JSON value. The caller supplies its input-size bound.
/// RawValue's iterative skip avoids building/dropping a recursive value tree.
pub fn parse_raw(source: &str) -> Result<RawJson<'_>, InvalidJson> {
    serde_json::from_str::<&RawValue>(source)
        .map(|raw| RawJson { raw })
        .map_err(|_| InvalidJson)
}
impl<'a> RawJson<'a> {
    /// Visits borrowed direct elements without constructing recursive values.
    pub fn visit_array_values<F>(self, callback: F) -> Result<(), ArrayError>
    where
        F: FnMut(RawJson<'a>),
    {
        if self.kind() != Kind::Array {
            return Err(ArrayError::NotArray);
        }
        struct Elements<F>(F);
        impl<'de, F> Visitor<'de> for Elements<F>
        where
            F: FnMut(RawJson<'de>),
        {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON array")
            }
            fn visit_seq<S: SeqAccess<'de>>(self, mut sequence: S) -> Result<(), S::Error> {
                let mut callback = self.0;
                while let Some(raw) = sequence.next_element::<&'de RawValue>()? {
                    callback(RawJson { raw });
                }
                Ok(())
            }
        }
        let mut decoder = serde_json::Deserializer::from_str(self.raw.get());
        decoder
            .deserialize_seq(Elements(callback))
            .map_err(|_| ArrayError::InvalidJson)?;
        decoder.end().map_err(|_| ArrayError::InvalidJson)
    }
    pub fn as_str(self) -> &'a str {
        self.raw.get()
    }
    pub fn kind(self) -> Kind {
        match self.raw.get().as_bytes().first() {
            Some(b'{') => Kind::Object,
            Some(b'[') => Kind::Array,
            Some(b'"') => Kind::String,
            Some(b't' | b'f') => Kind::Bool,
            Some(b'n') => Kind::Null,
            _ => Kind::Number,
        }
    }
    /// Visits each own property in lexical order, including duplicates. Last-wins
    /// selection belongs to the caller. No key/value strings or subtrees are cloned.
    pub fn visit_object_fields<F>(self, callback: F) -> Result<(), ObjectError>
    where
        F: FnMut(RawJson<'a>, RawJson<'a>),
    {
        if self.kind() != Kind::Object {
            return Err(ObjectError::NotObject);
        }
        struct Fields<F>(F);
        impl<'de, F> Visitor<'de> for Fields<F>
        where
            F: FnMut(RawJson<'de>, RawJson<'de>),
        {
            type Value = ();
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
                let mut callback = self.0;
                while let Some(key) = map.next_key::<&'de RawValue>()? {
                    let value = map.next_value::<&'de RawValue>()?;
                    callback(RawJson { raw: key }, RawJson { raw: value });
                }
                Ok(())
            }
        }
        let mut decoder = serde_json::Deserializer::from_str(self.raw.get());
        decoder
            .deserialize_map(Fields(callback))
            .map_err(|_| ObjectError::InvalidJson)?;
        decoder.end().map_err(|_| ObjectError::InvalidJson)
    }
    pub(crate) fn units_iter(self) -> Result<Utf16Units<'a>, TextError> {
        if self.kind() != Kind::String {
            return Err(TextError::NotString);
        }
        let raw = self.raw.get();
        Ok(Utf16Units {
            chars: raw[1..raw.len() - 1].chars(),
            pending: None,
        })
    }
    /// Compare without allocating a decoded key, stopping at the first mismatch.
    pub fn string_matches(self, text: &str) -> bool {
        let Ok(mut units) = self.units_iter() else {
            return false;
        };
        for expected in text.encode_utf16() {
            if units.next() != Some(Ok(expected)) {
                return false;
            }
        }
        units.next().is_none()
    }
    pub fn string_utf16(self, max_units: usize) -> Result<Utf16String, TextError> {
        let iterator = self.units_iter()?;
        let mut units = Vec::with_capacity(max_units.min(self.raw.get().len()));
        for unit in iterator {
            if units.len() >= max_units {
                return Err(TextError::TooLong);
            }
            units.push(unit?);
        }
        Ok(Utf16String(units))
    }
}
pub(crate) struct Utf16Units<'a> {
    chars: Chars<'a>,
    pending: Option<u16>,
}
impl Iterator for Utf16Units<'_> {
    type Item = Result<u16, TextError>;
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(unit) = self.pending.take() {
            return Some(Ok(unit));
        }
        let ch = self.chars.next()?;
        if ch == '\\' {
            let Some(escaped) = self.chars.next() else {
                return Some(Err(TextError::InvalidString));
            };
            let unit = match escaped {
                '"' => b'"' as u16,
                '\\' => b'\\' as u16,
                '/' => b'/' as u16,
                'b' => 8,
                'f' => 12,
                'n' => 10,
                'r' => 13,
                't' => 9,
                'u' => {
                    let mut value = 0u16;
                    for _ in 0..4 {
                        let Some(digit) = self.chars.next().and_then(|c| c.to_digit(16)) else {
                            return Some(Err(TextError::InvalidString));
                        };
                        value = (value << 4) | digit as u16;
                    }
                    value
                }
                _ => return Some(Err(TextError::InvalidString)),
            };
            Some(Ok(unit))
        } else {
            let mut buffer = [0; 2];
            let encoded = ch.encode_utf16(&mut buffer);
            if encoded.len() == 2 {
                self.pending = Some(encoded[1]);
            }
            Some(Ok(encoded[0]))
        }
    }
}
