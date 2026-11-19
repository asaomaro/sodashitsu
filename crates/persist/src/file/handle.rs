//! Persistent comparison data for the actual pinned Linux directory.
use super::{ParentDir, check_context};
use crate::{Error, Kind, Result, Stage, operation::Context};
#[cfg(target_os = "linux")]
pub(super) use linux::identify;

pub const DIRECTORY_HANDLE_BYTES: usize = 128;

#[derive(Clone, PartialEq, Eq)]
pub struct DirectoryHandle {
    kind: i32,
    bytes: Vec<u8>,
}

impl DirectoryHandle {
    pub fn new(kind: i32, bytes: Vec<u8>) -> Option<Self> {
        (1..=DIRECTORY_HANDLE_BYTES)
            .contains(&bytes.len())
            .then_some(Self { kind, bytes })
    }

    pub fn kind(&self) -> i32 {
        self.kind
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl ParentDir<'_> {
    /// Opaque comparison data, acquired relative to the pinned descriptor.
    /// This does not open anything by a file handle or grant access to it.
    pub fn stable_handle(&self, context: &Context) -> Result<DirectoryHandle> {
        check_context(self.context, context)?;
        self.verify_current(context)?;
        #[cfg(target_os = "linux")]
        let handle = identify(&self.file)?;
        #[cfg(not(target_os = "linux"))]
        let handle = unsupported()?;
        self.verify_current(context)?;
        Ok(handle)
    }
}

fn unsupported() -> Result<DirectoryHandle> {
    Err(Error::new(Kind::Unsupported, Stage::Stat))
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use nix::{errno::Errno, libc};
    use std::{fs::File, os::fd::AsRawFd};

    #[repr(C)]
    struct Buffer {
        length: libc::c_uint,
        kind: libc::c_int,
        bytes: [u8; DIRECTORY_HANDLE_BYTES],
    }

    const _: () =
        assert!(std::mem::offset_of!(Buffer, bytes) == std::mem::size_of::<libc::file_handle>());

    pub(crate) fn identify(directory: &File) -> Result<DirectoryHandle> {
        let mut buffer = Buffer {
            length: DIRECTORY_HANDLE_BYTES as libc::c_uint,
            kind: 0,
            bytes: [0; DIRECTORY_HANDLE_BYTES],
        };
        let mut mount = 0;
        // SAFETY: Buffer has the ABI header followed by the advertised fixed
        // capacity, both output pointers are live, and the path is a C string.
        // The directory File owns the descriptor throughout this call.
        let result = unsafe {
            libc::name_to_handle_at(
                directory.as_raw_fd(),
                c".".as_ptr(),
                (&raw mut buffer).cast::<libc::file_handle>(),
                &mut mount,
                0,
            )
        };
        if result != 0 {
            let errno = Errno::last();
            if matches!(errno, Errno::EOPNOTSUPP | Errno::ENOSYS | Errno::EOVERFLOW) {
                return unsupported();
            }
            return Err(crate::file::io(errno.into(), Stage::Stat));
        }
        let Some(bytes) = buffer.bytes.get(..buffer.length as usize) else {
            return unsupported();
        };
        DirectoryHandle::new(buffer.kind, bytes.to_vec())
            .ok_or_else(|| Error::new(Kind::Unsupported, Stage::Stat))
    }
}
