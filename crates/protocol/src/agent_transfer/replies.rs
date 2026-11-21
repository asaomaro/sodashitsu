//! Verify transfer results against the operands already selected by the caller.
use super::*;

pub struct ExportOffer {
    pub id: Uuid,
    pub manifest: Manifest,
    pub meta: Value,
}

impl ExportOffer {
    pub fn parse(value: Value, source: &Start) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            meta: Value,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let manifest = Manifest::parse(raw.meta.clone())?;
        if manifest.engine != source.engine
            || manifest.session_id != source.session_id
            || manifest.source_pane_id != source.pane_id
        {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            id: parse_id(&raw.id).ok_or(wire::Error::InvalidJson)?,
            manifest,
            meta: raw.meta,
        })
    }
}

#[derive(Clone)]
pub struct UploadReceipt {
    pub id: Uuid,
    pub directory: String,
}

impl UploadReceipt {
    pub fn parse(value: Value, source_pane_id: Uuid) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            directory: String,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let id = parse_id(&raw.id).ok_or(wire::Error::InvalidJson)?;
        if raw.directory != archive_directory(source_pane_id, id) {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            id,
            directory: raw.directory,
        })
    }

    pub fn verify_finish(&self, value: Value) -> wire::Result<()> {
        if value == json!({"directory":self.directory}) {
            Ok(())
        } else {
            Err(wire::Error::InvalidJson)
        }
    }
}

pub struct ReadPart {
    pub encoded: String,
    pub bytes: Vec<u8>,
}

impl ReadPart {
    pub fn parse(value: Value, position: &Read, total: u64) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            data: String,
            done: bool,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let bytes = decode_chunk(&raw.data)?;
        if position.length(total) != Some(bytes.len())
            || raw.done != (position.offset + bytes.len() as u64 == total)
        {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            encoded: raw.data,
            bytes,
        })
    }
}

pub fn verify_chunk_ack(value: Value, next_offset: u64) -> wire::Result<()> {
    if value == json!({"offset":next_offset}) {
        Ok(())
    } else {
        Err(wire::Error::InvalidJson)
    }
}
