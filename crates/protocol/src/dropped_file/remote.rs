//! Strict, bounded wire values for a remote file upload.
use super::{FileName, MAX_BYTES};
use crate::{json as wire, pane_invocation::parse_id};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

pub const CHUNK_BYTES: usize = 256 * 1024;
pub const CHUNK_REQUEST_BYTES: usize = 360 * 1024;
pub const CONTROL_REQUEST_BYTES: usize = 2 * 1024;
pub const MAX_HOLD_MS: u64 = 20_000;

pub struct Begin {
    pub transfer_id: Uuid,
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub name: FileName,
    pub size: u64,
    pub hold_ms: u64,
}
impl Begin {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            transfer_id: String,
            workspace_id: String,
            pane_id: String,
            run_id: String,
            name_base64: String,
            size: u64,
            hold_ms: u64,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if raw.size > MAX_BYTES {
            return Err(wire::Error::InputLimit);
        }
        if raw.hold_ms == 0 || raw.hold_ms > MAX_HOLD_MS {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            transfer_id: id(&raw.transfer_id)?,
            workspace_id: id(&raw.workspace_id)?,
            pane_id: id(&raw.pane_id)?,
            run_id: id(&raw.run_id)?,
            name: FileName::from_header(&raw.name_base64).map_err(|_| wire::Error::InvalidJson)?,
            size: raw.size,
            hold_ms: raw.hold_ms,
        })
    }
}
pub struct Chunk {
    pub transfer_id: Uuid,
    pub offset: u64,
    pub bytes: Vec<u8>,
}
impl Chunk {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            transfer_id: String,
            offset: u64,
            data: String,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let transfer_id = id(&raw.transfer_id)?;
        if raw.data.len() > CHUNK_BYTES.div_ceil(3) * 4 || raw.offset >= MAX_BYTES {
            return Err(wire::Error::InputLimit);
        }
        let bytes = STANDARD
            .decode(&raw.data)
            .map_err(|_| wire::Error::InvalidJson)?;
        if bytes.is_empty() || STANDARD.encode(&bytes) != raw.data {
            return Err(wire::Error::InvalidJson);
        }
        if bytes.len() > CHUNK_BYTES
            || raw
                .offset
                .checked_add(bytes.len() as u64)
                .is_none_or(|end| end > MAX_BYTES)
        {
            return Err(wire::Error::InputLimit);
        }
        Ok(Self {
            transfer_id,
            offset: raw.offset,
            bytes,
        })
    }
}
#[derive(Clone, Copy)]
pub struct Selection {
    pub transfer_id: Uuid,
}
impl Selection {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            transfer_id: String,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        Ok(Self {
            transfer_id: id(&raw.transfer_id)?,
        })
    }
    pub fn supplied_id(value: &Value) -> Option<Uuid> {
        parse_id(value.get("transfer_id")?.as_str()?)
    }
}
fn id(value: &str) -> wire::Result<Uuid> {
    parse_id(value).ok_or(wire::Error::InvalidJson)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ID: &str = "8cd50018-bbe2-45ec-bf88-8e660a4bf082";
    #[test]
    fn strict_wire_boundaries() {
        let begin = json!({"transfer_id":ID,"workspace_id":ID,"pane_id":ID,"run_id":ID,"name_base64":"Zg","size":0,"hold_ms":1});
        assert!(Begin::parse(begin.clone()).is_ok());
        for (key, value) in [
            ("transfer_id", json!(ID.to_uppercase())),
            ("name_base64", json!("Zh")),
            ("size", json!(MAX_BYTES + 1)),
            ("hold_ms", json!(0)),
            ("hold_ms", json!(MAX_HOLD_MS + 1)),
            ("extra", json!(1)),
        ] {
            let mut invalid = begin.clone();
            invalid[key] = value;
            assert!(Begin::parse(invalid).is_err(), "{key}");
        }
        let request = |data: String| json!({"transfer_id":ID,"offset":0,"data":data});
        assert_eq!(
            Chunk::parse(request(STANDARD.encode(vec![1; CHUNK_BYTES])))
                .unwrap()
                .bytes
                .len(),
            CHUNK_BYTES
        );
        for bad in ["", "Zg", "Zh==", "Zg==\n"] {
            assert!(Chunk::parse(request(bad.into())).is_err());
        }
        assert!(Chunk::parse(request(STANDARD.encode(vec![1; CHUNK_BYTES + 1]))).is_err());
        assert!(Selection::parse(json!({"transfer_id": ID,"extra":1})).is_err());
    }
}
