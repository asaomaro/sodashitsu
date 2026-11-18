use crate::{Error, Profile, RemoteDirectory, Result, Target, codec, id, limits, nonnil};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Catalog {
    version: u8,
    revision: Uuid,
    machines: Vec<Profile>,
}
impl Catalog {
    pub fn new(revision: Uuid, machines: Vec<Profile>) -> Result<Self> {
        nonnil(revision)?;
        if machines.len() > limits::PROFILES {
            return Err(Error::Limit);
        }
        for (i, profile) in machines.iter().enumerate() {
            if profile.id() == revision
                || machines.iter().enumerate().any(|(j, p)| {
                    (i != j && (p.id() == profile.id() || p.label() == profile.label()))
                        || p.label() == profile.id().to_string()
                })
            {
                return Err(Error::Invalid);
            }
        }
        let result = Self {
            version: 1,
            revision,
            machines,
        };
        result.encode()?;
        Ok(result)
    }
    pub fn revision(&self) -> Uuid {
        self.revision
    }
    pub fn machines(&self) -> &[Profile] {
        &self.machines
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            version: u8,
            revision: String,
            machines: Vec<RawProfile>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawProfile {
            id: String,
            label: String,
            target: String,
            remote_state_dir: String,
            enabled: bool,
        }
        let raw: Raw = codec::parse(bytes, codec::budget(limits::CATALOG_BYTES, 4, 256))?;
        if raw.version != 1 {
            return Err(Error::Invalid);
        }
        if raw.machines.len() > limits::PROFILES {
            return Err(Error::Limit);
        }
        let mut machines = Vec::with_capacity(raw.machines.len());
        for p in raw.machines {
            machines.push(Profile::new(
                id(&p.id)?,
                &p.label,
                Target::parse(&p.target)?,
                RemoteDirectory::parse(&p.remote_state_dir)?,
                p.enabled,
            )?);
        }
        Self::new(id(&raw.revision)?, machines)
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        codec::encode(self, codec::budget(limits::CATALOG_BYTES, 4, 256))
    }
}
