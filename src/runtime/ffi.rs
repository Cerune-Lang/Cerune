//! Execution-local C bindings shared by typed declarations and dynamic calls.
//! Only the embedding host supplies library paths, symbols and C signatures.

use super::call::Origin;
mod bytes;
pub mod notifications;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Call,
    CallBytes,
}
impl Operation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::CallBytes => "call_bytes",
        }
    }
    pub(crate) fn intrinsic(s: &str) -> Option<Self> {
        match s {
            "$ffi_call" => Some(Self::Call),
            "$ffi_call_bytes" => Some(Self::CallBytes),
            _ => None,
        }
    }
    pub(crate) fn operands(self) -> usize {
        match self {
            Self::Call => 3,
            Self::CallBytes => 4,
        }
    }
}
pub use bytes::{ByteReport, Owner};
#[cfg(any(unix, windows))]
mod config;
use crate::types::{IntegerType as I, NumericType as N};
#[cfg(any(unix, windows))]
use libffi::middle::{Arg, Cif, CodePtr, Type};
#[cfg(any(unix, windows))]
use libloading::Library;
#[cfg(any(unix, windows))]
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const MAX_PARAMETERS: usize = 64;
pub(crate) const MAX_NAME_BYTES: usize = 256;

/// Fixed-arity functions using the platform C calling convention. None means void.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub parameters: Vec<N>,
    pub result: Option<N>,
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub name: String,
    pub library: PathBuf,
    pub symbol: String,
    pub signature: Signature,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidRegistration,
    InvalidConfig,
    DuplicateName,
    Unconfigured,
    Unregistered,
    PermissionDenied,
    SignatureMismatch,
    LoadFailed,
    MissingSymbol,
    InvalidResult,
    CallFailed,
    ReleaseFailed,
}

/// A snapshot never retains argument data, return data, paths or library handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub origin: Origin,
    pub binding: Option<usize>,
    pub argument_count: usize,
    pub outcome: Result<(), Error>,
}

// Keep the Rust storage, C type and result decoding in one table. In particular,
// the address passed to libffi must point to the actual width of the argument.
macro_rules! scalars {
    ($($case:ident($rust:ident) => [$($ty:tt)+]),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum Scalar { $($case($rust)),+ }
        impl Scalar {
            pub fn kind(&self) -> N {
                match self { $(Self::$case(_) => $($ty)+),+ }
            }
#[cfg(any(unix, windows))]
            fn argument(&self) -> Arg<'_> {
                match self { $(Self::$case(value) => Arg::new(value)),+ }
            }
        }
#[cfg(any(unix, windows))]
        fn native_type(ty: N) -> Type {
            match ty { $($($ty)+ => Type::$rust()),+ }
        }
#[cfg(any(unix, windows))]
        unsafe fn invoke(cif: &Cif, address: CodePtr, arguments: &[Arg<'_>], result: Option<N>) -> Option<Scalar> {
            // SAFETY: called only with the registered function and checked argument storage.
            unsafe {
                match result {
                    $(Some($($ty)+) => Some(Scalar::$case(cif.call::<$rust>(address, arguments))),)+
                    None => {
                        cif.call_return_into(address, arguments, libffi::middle::Ret::void());
                        None
                    }
                }
            }
        }
    }
}
scalars! {
    I8(i8) => [N::Integer(I::I8)],
    U8(u8) => [N::Integer(I::U8)],
    I16(i16) => [N::Integer(I::I16)],
    U16(u16) => [N::Integer(I::U16)],
    I32(i32) => [N::Integer(I::I32)],
    U32(u32) => [N::Integer(I::U32)],
    I64(i64) => [N::Integer(I::I64)],
    U64(u64) => [N::Integer(I::U64)],
    F32(f32) => [N::F32],
    F64(f64) => [N::F64],
}

#[cfg(any(unix, windows))]
struct Entry {
    id: usize,
    library: PathBuf,
    symbol: String,
    allowed: bool,
    target: Target,
}
#[cfg(any(unix, windows))]
enum Target {
    Scalar {
        signature: Signature,
        cif: Cif,
    },
    Bytes {
        context: std::ffi::CString,
        release: Option<String>,
    },
}
#[cfg(any(unix, windows))]
fn valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME_BYTES && !name.contains('\0')
}

#[cfg(any(unix, windows))]
fn library<'a>(
    libraries: &'a mut BTreeMap<PathBuf, Library>,
    path: &std::path::Path,
) -> Result<&'a Library, Error> {
    Ok(match libraries.entry(path.to_owned()) {
        std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::btree_map::Entry::Vacant(e) => {
            // SAFETY: the host granted this library at registration.
            let lib = unsafe { load(e.key()) }.map_err(|_| Error::LoadFailed)?;
            e.insert(lib)
        }
    })
}

/// Libraries stay loaded across calls and are released with this execution.
#[cfg(any(unix, windows))]
#[derive(Default)]
pub struct Registry {
    entries: BTreeMap<String, Entry>,
    libraries: BTreeMap<PathBuf, Library>,
    last: Option<Report>,
}

#[cfg(any(unix, windows))]
impl Registry {
    /// Register host configuration without loading native code.
    ///
    /// # Safety
    /// The host must trust the library (including its dependencies, constructors
    /// and destructors) and keep it at the given path. The symbol must match the
    /// declared non-variadic C prototype exactly, accept every value of each
    /// declared type and never unwind through the C ABI.
    pub unsafe fn register(&mut self, binding: Binding, allowed: bool) -> Result<(), Error> {
        if binding.signature.parameters.len() > MAX_PARAMETERS {
            return Err(Error::InvalidRegistration);
        }
        let cif = Cif::new(
            binding
                .signature
                .parameters
                .iter()
                .copied()
                .map(native_type),
            binding
                .signature
                .result
                .map_or_else(Type::void, native_type),
        );
        self.insert(
            binding.name,
            binding.library,
            binding.symbol,
            allowed,
            Target::Scalar {
                signature: binding.signature,
                cif,
            },
        )
    }
    fn insert(
        &mut self,
        name: String,
        library: PathBuf,
        symbol: String,
        allowed: bool,
        target: Target,
    ) -> Result<(), Error> {
        if !valid(&name)
            || !valid(&symbol)
            || !library.is_absolute()
            || library.as_os_str().as_encoded_bytes().contains(&0)
        {
            return Err(Error::InvalidRegistration);
        }
        if self.entries.contains_key(&name) {
            return Err(Error::DuplicateName);
        }
        self.entries.insert(
            name,
            Entry {
                id: self.entries.len(),
                library,
                symbol,
                allowed,
                target,
            },
        );
        Ok(())
    }

    pub fn last_report(&self) -> Option<&Report> {
        self.last.as_ref()
    }

    /// A typed call supplies its source declaration. A dynamic call gets the
    /// result type from the same registration and checks each supplied scalar.
    pub fn call(
        &mut self,
        name: &str,
        declaration: Option<&Signature>,
        args: &[Scalar],
        origin: Origin,
    ) -> Result<Option<Scalar>, Error> {
        self.checked_call(name, declaration, Some(args), args.len(), origin)
    }
    fn checked_call(
        &mut self,
        name: &str,
        declaration: Option<&Signature>,
        args: Option<&[Scalar]>,
        argument_count: usize,
        origin: Origin,
    ) -> Result<Option<Scalar>, Error> {
        let entry = self.entries.get(name);
        let result = entry.ok_or(Error::Unregistered).and_then(|entry| {
            if !entry.allowed {
                return Err(Error::PermissionDenied);
            }
            let args = args.ok_or(Error::SignatureMismatch)?;
            let Target::Scalar { signature, cif } = &entry.target else {
                return Err(Error::SignatureMismatch);
            };
            if declaration.is_some_and(|d| d != signature)
                || !args
                    .iter()
                    .map(Scalar::kind)
                    .eq(signature.parameters.iter().copied())
            {
                return Err(Error::SignatureMismatch);
            }
            let library = library(&mut self.libraries, &entry.library)?;
            let arguments = args.iter().map(Scalar::argument).collect::<Vec<_>>();
            // SAFETY: the checked CIF and argument types match the trusted prototype.
            // Neither the argument storage nor the owning library can move during the call.
            unsafe {
                let symbol = library
                    .get::<unsafe extern "C" fn()>(entry.symbol.as_bytes())
                    .map_err(|_| Error::MissingSymbol)?;
                Ok(invoke(
                    cif,
                    CodePtr::from_fun(*symbol),
                    &arguments,
                    signature.result,
                ))
            }
        });
        self.last = Some(Report {
            origin,
            binding: entry.map(|e| e.id),
            argument_count,
            outcome: result.map(|_| ()),
        });
        result
    }
}

#[cfg(any(unix, windows))]
unsafe fn load(path: &std::path::Path) -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows::{
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library as WinLibrary,
        };
        // Restrict dependency lookup to the approved DLL directory and System32.
        unsafe {
            WinLibrary::load_with_flags(
                path,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .map(Into::into)
        }
    }
    #[cfg(unix)]
    unsafe {
        Library::new(path)
    }
}

pub(crate) mod dynamic;
mod language;
#[cfg(all(test, any(unix, windows)))]
mod tests;
pub(crate) use language::{call, call_vm};
#[cfg(not(any(unix, windows)))]
pub struct Registry;

impl Error {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unconfigured => "ffi-unconfigured",
            Self::Unregistered => "ffi-unregistered",
            Self::PermissionDenied => "ffi-permission-denied",
            Self::SignatureMismatch => "ffi-signature-mismatch",
            Self::InvalidResult => "ffi-invalid-result",
            Self::CallFailed => "ffi-call-failed",
            Self::ReleaseFailed => "ffi-release-failed",
            Self::MissingSymbol => "ffi-missing-symbol",
            Self::LoadFailed => "ffi-load-failed",
            Self::InvalidConfig => "ffi-invalid-config",
            Self::InvalidRegistration => "ffi-invalid-registration",
            Self::DuplicateName => "ffi-duplicate-name",
        }
    }
}
