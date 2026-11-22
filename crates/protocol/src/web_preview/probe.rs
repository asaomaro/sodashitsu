//! Public locator and private proof for the browser's one-time loopback check.
use super::{parse_id, valid_loopback_origin, wire};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

pub const PATH: &str = "/probe";
pub const MESSAGE_TYPE: &str = "soda-preview-helper-probe";
const TOKEN_BYTES: usize = 32;
const TOKEN_CHARACTERS: usize = 43;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Locator {
    id: Uuid,
    origin: String,
    url: String,
}

impl Locator {
    pub fn new(id: Uuid, origin: String) -> Option<Self> {
        if id.is_nil() || !valid_loopback_origin(&origin) {
            return None;
        }
        let url = format!("{origin}{PATH}");
        Some(Self { id, origin, url })
    }

    pub fn parse(value: Value) -> wire::Result<Self> {
        let fields = value
            .as_object()
            .filter(|fields| fields.len() == 3)
            .ok_or(wire::Error::InvalidJson)?;
        let id = fields
            .get("id")
            .and_then(Value::as_str)
            .and_then(parse_id)
            .ok_or(wire::Error::InvalidJson)?;
        let origin = fields
            .get("origin")
            .and_then(Value::as_str)
            .ok_or(wire::Error::InvalidJson)?;
        let locator = Self::new(id, origin.to_owned()).ok_or(wire::Error::InvalidJson)?;
        if fields.get("url").and_then(Value::as_str) != Some(locator.url.as_str()) {
            return Err(wire::Error::InvalidJson);
        }
        Ok(locator)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn url(&self) -> &str {
        &self.url
    }
}

// The private secret deliberately offers neither Debug nor Serialize.
pub struct Proof {
    pub id: Uuid,
    secret: [u8; TOKEN_BYTES],
}

impl Proof {
    pub fn parse(value: Value) -> wire::Result<Self> {
        let fields = value
            .as_object()
            .filter(|fields| fields.len() == 2)
            .ok_or(wire::Error::InvalidJson)?;
        let id = fields
            .get("id")
            .and_then(Value::as_str)
            .and_then(parse_id)
            .ok_or(wire::Error::InvalidJson)?;
        let encoded = fields
            .get("secret")
            .and_then(Value::as_str)
            .filter(|text| text.len() == TOKEN_CHARACTERS)
            .ok_or(wire::Error::InvalidJson)?;
        let secret = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| wire::Error::InvalidJson)?
            .try_into()
            .map_err(|_| wire::Error::InvalidJson)?;
        Ok(Self { id, secret })
    }

    pub fn secret(&self) -> &[u8; TOKEN_BYTES] {
        &self.secret
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: Uuid = Uuid::from_u128(0x1a);
    const ORIGIN: &str = "http://p0123456789abcdef0123456789abcdef.localhost:54321";

    #[test]
    fn locator_contains_only_a_canonical_id_and_its_exact_loopback_url() {
        let locator = Locator::new(ID, ORIGIN.to_owned()).unwrap();
        let serialized = json!(locator);
        assert_eq!(
            serialized,
            json!({"id":ID,"origin":ORIGIN,"url":format!("{ORIGIN}/probe")})
        );
        assert_eq!(Locator::parse(serialized.clone()).unwrap(), locator);
        for (field, value) in [
            ("id", json!(ID.to_string().to_uppercase())),
            ("id", json!(Uuid::nil())),
            ("url", json!(format!("{ORIGIN}/probe?x=y"))),
            ("url", json!(format!("{ORIGIN}/probe#anything"))),
            ("url", json!("http://localhost:40000/probe")),
            ("secret", json!("not public")),
        ] {
            let mut invalid = serialized.clone();
            invalid[field] = value;
            assert!(Locator::parse(invalid).is_err());
        }
        for origin in [
            ORIGIN.replace(":54321", ":80"),
            ORIGIN.replace(":54321", ":054321"),
            ORIGIN.replace(":54321", ":65536"),
            ORIGIN.replace("p0123456", "pF123456"),
            ORIGIN.replace("http://", "https://"),
            ORIGIN.replace(".localhost", ".example.com"),
        ] {
            assert!(Locator::new(ID, origin).is_none());
        }
    }

    #[test]
    fn proof_requires_canonical_unpadded_base64url_for_exactly_32_bytes() {
        let token = URL_SAFE_NO_PAD.encode([0; TOKEN_BYTES]);
        let valid = json!({"id":ID,"secret":token});
        let parsed = Proof::parse(valid.clone()).unwrap();
        assert_eq!(parsed.id, ID);
        assert!(parsed.secret() == &[0; TOKEN_BYTES]);
        for invalid in [
            format!("{token}="),
            format!("{}B", &token[..42]),
            format!("{}+", &token[..42]),
            token[..42].into(),
        ] {
            assert!(Proof::parse(json!({"id":ID,"secret":invalid})).is_err());
        }
        assert!(Proof::parse(json!({"id":ID,"secret":token,"extra":true})).is_err());
        assert!(Proof::parse(json!({"id":Uuid::nil(),"secret":token})).is_err());
    }
}
