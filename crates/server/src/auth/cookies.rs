use super::{Error, MAX_COOKIE_BYTES, Result, SESSION_TTL_MS, Secret};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookieName(String);
impl Default for CookieName {
    fn default() -> Self {
        Self("soda_session".into())
    }
}
impl CookieName {
    pub fn new(name: &str) -> Result<Self> {
        if name.is_empty()
            || name.len() > 128
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        {
            return Err(Error::InvalidCookieName);
        }
        Ok(Self(name.into()))
    }
    pub fn for_session(name: Option<&str>) -> Result<Self> {
        let Some(name) = name else {
            return Ok(Self::default());
        };
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(Error::InvalidCookieName);
        }
        Self::new(&format!("soda_session_{name}"))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn parse(&self, header: Option<&str>) -> Option<Secret> {
        let header = header?;
        if header.len() > MAX_COOKIE_BYTES {
            return None;
        }
        for part in header.split(';') {
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            if trim(name) != self.0 {
                continue;
            }
            return decode(trim(value)).map(Secret::new);
        }
        None
    }
    pub fn build_set(&self, id: &Secret, secure: bool) -> Result<String> {
        if id.expose().len() > MAX_COOKIE_BYTES {
            return Err(Error::LimitExceeded);
        }
        let value = encode(id.expose());
        self.build(&value, SESSION_TTL_MS / 1000, secure)
    }
    pub fn build_clear(&self, secure: bool) -> Result<String> {
        self.build("", 0, secure)
    }
    fn build(&self, value: &str, max_age: i64, secure: bool) -> Result<String> {
        let mut header = format!(
            "{}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}",
            self.0
        );
        if secure {
            header.push_str("; Secure");
        }
        if header.len() > MAX_COOKIE_BYTES {
            return Err(Error::LimitExceeded);
        }
        Ok(header)
    }
}
fn trim(s: &str) -> &str {
    s.trim_matches(|c:char|matches!(c,'\u{0009}'..='\u{000d}'|'\u{0020}'|'\u{00a0}'|'\u{1680}'|'\u{2000}'..='\u{200a}'|'\u{2028}'|'\u{2029}'|'\u{202f}'|'\u{205f}'|'\u{3000}'|'\u{feff}'))
}
fn decode(s: &str) -> Option<String> {
    fn digit(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let a = digit(*bytes.get(i + 1)?)?;
            let b = digit(*bytes.get(i + 2)?)?;
            out.push(a * 16 + b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
fn encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 15) as usize] as char);
        }
    }
    out
}
