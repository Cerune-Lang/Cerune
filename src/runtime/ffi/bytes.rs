//! The two C prototypes in abi/cerune_ffi_bytes_v1.h. No native pointer
//! escapes this module. Only the trusted operator can choose the context.
#[cfg(any(unix, windows))]
use super::Registry;
use super::{Error, Origin};
#[cfg(any(unix, windows))]
use std::ffi::c_char;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    Cerune,
    C,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ByteReport {
    pub origin: Origin,
    pub binding: Option<usize>,
    pub input: u64,
    pub capacity: u64,
    pub owner: Option<Owner>,
    pub processed: u64,
    pub written: u64,
    pub copied: u64,
    pub code: Option<i32>,
    pub release_code: Option<i32>,
    pub outcome: Result<(), Error>,
}

impl ByteReport {
    pub(crate) fn pending(input: u64, capacity: u64, origin: Origin) -> Self {
        Self {
            origin,
            binding: None,
            input,
            capacity,
            owner: None,
            processed: 0,
            written: 0,
            copied: 0,
            code: None,
            release_code: None,
            outcome: Err(Error::Unconfigured),
        }
    }
}

#[cfg(any(unix, windows))]
type Fill =
    unsafe extern "C" fn(*const c_char, *const u8, u64, *mut u8, u64, *mut u64, *mut u64) -> i32;
#[cfg(any(unix, windows))]
type Allocate = unsafe extern "C" fn(
    *const c_char,
    *const u8,
    u64,
    *mut *mut u8,
    u64,
    *mut u64,
    *mut u64,
) -> i32;
#[cfg(any(unix, windows))]
type Release = unsafe extern "C" fn(*mut u8) -> i32;

#[cfg(any(unix, windows))]
impl Registry {
    /// Output storage belongs to the host. Only the first `copied` bytes
    /// are a result, including the valid prefix returned on partial failure.
    pub fn call_bytes(
        &mut self,
        name: &str,
        input: &[u8],
        output: &mut [u8],
        origin: Origin,
    ) -> ByteReport {
        let mut r = ByteReport::pending(input.len() as u64, output.len() as u64, origin);
        let entry = self.entries.get(name);
        r.binding = entry.map(|e| e.id);
        r.outcome = entry.ok_or(Error::Unregistered).and_then(|e| {
            if !e.allowed {
                return Err(Error::PermissionDenied);
            }
            let super::Target::Bytes { context, release } = &e.target else {
                return Err(Error::SignatureMismatch);
            };
            r.owner = Some(if release.is_some() {
                Owner::C
            } else {
                Owner::Cerune
            });
            let lib = super::library(&mut self.libraries, &e.library)?;
            let symbol = e.symbol.as_bytes();
            let ctx = context.as_ptr();
            // SAFETY: from_config requires the exact C prototypes, initialized
            // output, and a live, uniquely owned allocation for any non-null
            // returned pointer. All buffers and the library outlive both calls.
            unsafe {
                if let Some(release) = release {
                    let free = lib
                        .get::<Release>(release.as_bytes())
                        .map_err(|_| Error::MissingSymbol)?;
                    let call = lib
                        .get::<Allocate>(symbol)
                        .map_err(|_| Error::MissingSymbol)?;
                    let mut data = std::ptr::null_mut();
                    r.code = Some(call(
                        ctx,
                        input.as_ptr(),
                        r.input,
                        &mut data,
                        r.capacity,
                        &mut r.processed,
                        &mut r.written,
                    ));
                    let valid = r.processed <= r.input
                        && r.written <= r.capacity
                        && (!data.is_null() || r.written == 0);
                    if !data.is_null() {
                        if valid && r.written > 0 {
                            std::ptr::copy_nonoverlapping(
                                data,
                                output.as_mut_ptr(),
                                r.written as usize,
                            );
                        }
                        // Even an invalid count or a failed call transfers a
                        // non-null pointer. Never derive its allocation size.
                        r.release_code = Some(free(data));
                    }
                    if !valid {
                        return Err(Error::InvalidResult);
                    }
                } else {
                    let call = lib.get::<Fill>(symbol).map_err(|_| Error::MissingSymbol)?;
                    r.code = Some(call(
                        ctx,
                        input.as_ptr(),
                        r.input,
                        output.as_mut_ptr(),
                        r.capacity,
                        &mut r.processed,
                        &mut r.written,
                    ));
                    if r.processed > r.input || r.written > r.capacity {
                        return Err(Error::InvalidResult);
                    }
                }
            }
            r.copied = r.written;
            if r.code != Some(0) {
                return Err(Error::CallFailed);
            }
            if r.release_code.is_some_and(|code| code != 0) {
                return Err(Error::ReleaseFailed);
            }
            Ok(())
        });
        r
    }
}
