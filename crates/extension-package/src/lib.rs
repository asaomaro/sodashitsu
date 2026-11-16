//! Current inert extension packages. Parsing or binding grants no execution rights.
mod error;
mod manifest;
pub use error::{Error, Result};
pub use manifest::{FileSpec, MANIFEST_BYTES, Manifest, NativeArch, NativeOs, NativeTarget};
