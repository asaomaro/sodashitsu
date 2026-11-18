use super::{Error, MAX_COOKIE_BYTES, Result, SESSION_TTL_MS, Secret};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookieName(String);
impl Default for CookieName {
    fn default() -> Self {
        Self("soda_rust_session".into())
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
        Self::new(&format!("soda_rust_session_{name}"))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn parse(&self, header: Option<&str>) -> Option<Secret> {
        let header = header?;
        if header.len() > MAX_COOKIE_BYTES {
            return None;
        }
        let mut found = None;
        for part in header.split(';') {
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            if name.trim_matches([' ', '\t']) != self.0 {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(Secret::parse(value.trim_matches([' ', '\t'])).ok()?);
        }
        found
    }
    pub fn build_set(&self, id: &Secret, secure: bool) -> Result<String> {
        if id.is_bridge() {
            return Err(Error::InvalidCredential);
        }
        self.build(id.expose(), SESSION_TTL_MS / 1000, secure)
    }
    pub fn build_clear(&self, secure: bool) -> Result<String> {
        self.build("", 0, secure)
    }
    fn build(&self, value: &str, max_age: u64, secure: bool) -> Result<String> {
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
