//! Graph identity remains stable independently of current run and physical link.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Endpoint {
    Local(Uuid),
    Remote { machine_id: Uuid, pane_id: Uuid },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Remote {
    machine_id: Uuid,
    pane_id: Uuid,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Wire {
    Local(Uuid),
    Remote(Remote),
}

impl<'de> Deserialize<'de> for Endpoint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let endpoint = match Wire::deserialize(deserializer)? {
            Wire::Local(id) => Self::Local(id),
            Wire::Remote(Remote {
                machine_id,
                pane_id,
            }) => Self::Remote {
                machine_id,
                pane_id,
            },
        };
        if !endpoint.valid() {
            return Err(D::Error::custom("nil graph endpoint"));
        }
        Ok(endpoint)
    }
}

impl Serialize for Endpoint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !self.valid() {
            return Err(serde::ser::Error::custom("nil graph endpoint"));
        }
        match *self {
            Self::Local(id) => id.serialize(serializer),
            Self::Remote {
                machine_id,
                pane_id,
            } => Remote {
                machine_id,
                pane_id,
            }
            .serialize(serializer),
        }
    }
}

impl Endpoint {
    pub fn valid(self) -> bool {
        match self {
            Self::Local(id) => !id.is_nil(),
            Self::Remote {
                machine_id,
                pane_id,
            } => !machine_id.is_nil() && !pane_id.is_nil(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_wire_is_unchanged_and_machine_namespaces_remote_identity() {
        let pane = Uuid::from_u128(1);
        let a = Endpoint::Remote {
            machine_id: Uuid::from_u128(2),
            pane_id: pane,
        };
        let b = Endpoint::Remote {
            machine_id: Uuid::from_u128(3),
            pane_id: pane,
        };
        assert_ne!(a, b);
        assert_ne!(a, Endpoint::Local(pane));
        let local = serde_json::to_string(&Endpoint::Local(pane)).unwrap();
        assert_eq!(local, serde_json::to_string(&pane).unwrap());
        assert_eq!(
            serde_json::from_str::<Endpoint>(&local).unwrap(),
            Endpoint::Local(pane)
        );
        let remote = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Endpoint>(&remote).unwrap(), a);
        let extra = format!(
            r#"{{"machine_id":"{}","pane_id":"{}","extra":true}}"#,
            Uuid::from_u128(2),
            pane
        );
        assert!(serde_json::from_str::<Endpoint>(&extra).is_err());
        assert!(
            serde_json::from_str::<Endpoint>(&serde_json::to_string(&Uuid::nil()).unwrap())
                .is_err()
        );
        assert!(
            serde_json::to_string(&Endpoint::Remote {
                machine_id: Uuid::nil(),
                pane_id: pane
            })
            .is_err()
        );
    }
}

impl Endpoint {
    pub fn local(self) -> Option<Uuid> {
        match self {
            Self::Local(id) => Some(id),
            Self::Remote { .. } => None,
        }
    }
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local(id) => write!(f, "{id}"),
            Self::Remote {
                machine_id,
                pane_id,
            } => write!(f, "{machine_id}:{pane_id}"),
        }
    }
}
