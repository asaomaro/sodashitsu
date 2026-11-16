//! Current inert extension packages. Parsing or binding grants no execution rights.
mod bundle;
mod error;
#[cfg(feature = "io")]
pub mod io;
#[cfg(feature = "io")]
pub mod managed;
mod manifest;
pub use bundle::{
    Builder, CONTAINER_BYTES, FILE_BYTES, FileInfo, HEADER_BYTES, Metadata, Package, PackageHeader,
};
pub use error::{Error, Result};
pub use manifest::{FileSpec, MANIFEST_BYTES, Manifest, NativeArch, NativeOs, NativeTarget};
