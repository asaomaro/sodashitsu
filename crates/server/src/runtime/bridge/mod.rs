//! Private OS-authenticated bridge. Runtime/service wiring follows the endpoint producer.
#![allow(dead_code)] // Intermediate producer; removed when runtime startup is connected in T5.
mod endpoint;
pub(crate) mod peer;
