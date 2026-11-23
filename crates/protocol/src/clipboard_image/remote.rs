//! Bounded upload commands for clipboard images on the selected SSH machine.
use super::{Format, MAX_IMAGE_BYTES};
use crate::{json as wire, pane_invocation::parse_id};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

pub const CHUNK_BYTES: usize = 256 * 1024;
pub const CHUNK_REQUEST_BYTES: usize = 360 * 1024;
const ENCODED_CHUNK_BYTES: usize = CHUNK_BYTES.div_ceil(3) * 4;

#[derive(Clone, Copy)]
pub struct Begin {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub format: Format,
    pub size: usize,
}

impl Begin {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: String,
            pane_id: String,
            run_id: String,
            mime: String,
            size: usize,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if raw.size == 0 {
            return Err(wire::Error::InvalidJson);
        }
        if raw.size > MAX_IMAGE_BYTES {
            return Err(wire::Error::InputLimit);
        }
        Ok(Self {
            workspace_id: id(&raw.workspace_id)?,
            pane_id: id(&raw.pane_id)?,
            run_id: id(&raw.run_id)?,
            format: Format::from_content_type(&raw.mime).map_err(|_| wire::Error::InvalidJson)?,
            size: raw.size,
        })
    }
}

pub struct Chunk {
    pub transfer_id: Uuid,
    pub offset: usize,
    pub bytes: Vec<u8>,
}

impl Chunk {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            transfer_id: String,
            offset: usize,
            data: String,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let transfer_id = id(&raw.transfer_id)?;
        if raw.data.len() > ENCODED_CHUNK_BYTES || raw.offset >= MAX_IMAGE_BYTES {
            return Err(wire::Error::InputLimit);
        }
        let bytes = STANDARD
            .decode(raw.data)
            .map_err(|_| wire::Error::InvalidJson)?;
        if bytes.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        if bytes.len() > CHUNK_BYTES || raw.offset + bytes.len() > MAX_IMAGE_BYTES {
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

    /// Correlate a rejected request with this socket's current transfer.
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
    fn begin_checks_full_canonical_target_format_and_length() {
        let value = json!({
            "workspace_id": ID, "pane_id": ID, "run_id": ID,
            "mime": "image/png", "size": MAX_IMAGE_BYTES,
        });
        let begin = Begin::parse(value.clone()).unwrap();
        assert_eq!(begin.size, MAX_IMAGE_BYTES);
        assert_eq!(begin.format, Format::Png);
        for (key, invalid) in [
            ("workspace_id", json!(ID.to_uppercase())),
            ("pane_id", json!("8cd50018")),
            ("run_id", json!(Uuid::nil())),
            ("mime", json!("image/svg+xml")),
            ("size", json!(0)),
            ("size", json!(MAX_IMAGE_BYTES + 1)),
            ("size", json!(1.5)),
            ("path", json!("/tmp/image.png")),
        ] {
            let mut malformed = value.clone();
            malformed[key] = invalid;
            assert!(Begin::parse(malformed).is_err(), "{key}");
        }
    }

    #[test]
    fn chunk_accepts_exact_capacity_and_rejects_noncanonical_or_oversize_data() {
        let request =
            |offset, data: String| json!({"transfer_id": ID, "offset": offset, "data": data});
        let bytes = vec![b'!'; CHUNK_BYTES];
        let offset = MAX_IMAGE_BYTES - CHUNK_BYTES;
        let exact = request(offset, STANDARD.encode(&bytes));
        let envelope = json!({"id": u32::MAX, "method": "clipboard_image_chunk", "params": exact});
        assert!(envelope.to_string().len() <= CHUNK_REQUEST_BYTES);
        assert_eq!(
            Chunk::parse(envelope["params"].clone()).unwrap().bytes,
            bytes
        );
        assert!(Chunk::parse(request(offset + 1, STANDARD.encode(&bytes))).is_err());
        assert!(Chunk::parse(request(0, STANDARD.encode(vec![0; CHUNK_BYTES + 1]))).is_err());
        for bad in ["", "Zg", "Zh==", "Zg==\n", "_g==", "Zg==="] {
            assert!(Chunk::parse(request(0, bad.to_owned())).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn selection_correlates_only_canonical_ids_even_on_malformed_requests() {
        let exact = json!({"transfer_id": ID});
        assert_eq!(
            Selection::parse(exact.clone()).unwrap().transfer_id,
            id(ID).unwrap()
        );
        let extra = json!({"transfer_id": ID, "path": "unrelated"});
        assert!(Selection::parse(extra.clone()).is_err());
        assert_eq!(Selection::supplied_id(&extra), id(ID).ok());
        assert!(Selection::supplied_id(&json!({"transfer_id": ID.to_uppercase()})).is_none());
        assert!(Selection::supplied_id(&json!({"transfer_id": Uuid::nil()})).is_none());
    }
}
