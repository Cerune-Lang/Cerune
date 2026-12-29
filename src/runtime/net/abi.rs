//! The matching C declarations and their buffer lifetime rules are in abi/cerune_tcp_v1.h.
use super::{Network, Operation, Origin, Request, language};
use crate::{
    ir::NodeId,
    source::{SourceId, Span},
};
use std::{ptr, slice, str};

const INVALID: u32 = 1;
#[repr(C)]
#[derive(Clone, Copy)]
struct Bytes {
    data: *const u8,
    len: u64,
}
impl Bytes {
    // The C caller owns this buffer and keeps it readable while the call is active.
    unsafe fn read(&self) -> Result<&[u8], u32> {
        if self.len == 0 {
            return Ok(&[]);
        }
        if self.data.is_null() || self.len > isize::MAX as u64 {
            return Err(INVALID);
        }
        Ok(unsafe { slice::from_raw_parts(self.data, self.len as usize) })
    }
    unsafe fn name(&self) -> Result<&str, u32> {
        str::from_utf8(unsafe { self.read()? }).map_err(|_| INVALID)
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Site {
    node: u64,
    source: u64,
    start: u64,
    end: u64,
}
#[repr(C)]
struct ResultV1 {
    status: u64,
    requested: u64,
    transferred: u64,
    eof: u64,
}
impl From<super::Report> for ResultV1 {
    fn from(r: super::Report) -> Self {
        let status = language::status_code(r.failure);
        Self {
            status: status as u64,
            requested: r.result_count(),
            transferred: r.transferred,
            eof: r.result_flag().into(),
        }
    }
}
#[repr(C)]
struct ReportV1 {
    operation: u64,
    endpoint: u64,
    origin: Site,
    result: ResultV1,
}
// All variable fields are fixed-width integers or names of ABI operations and statuses.
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_trace_row(
    ctx: *const Network,
    user: *mut std::ffi::c_void,
    record: Option<extern "C" fn(*mut std::ffi::c_void, *const u8, usize) -> u32>,
) -> u32 {
    let (Some(report), Some(record)) = (
        (unsafe { ctx.as_ref() }).and_then(Network::last_report),
        record,
    ) else {
        return INVALID;
    };
    let mut row = std::io::Cursor::new([0u8; 512]);
    if serde_json::to_writer(&mut row, &report.fields()).is_err() {
        return 2;
    }
    record(user, row.get_ref().as_ptr(), row.position() as usize);
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_last_report(ctx: *const Network, out: *mut ReportV1) -> u32 {
    let Some(net) = (unsafe { ctx.as_ref() }) else {
        return INVALID;
    };
    if out.is_null() {
        return INVALID;
    }
    let Some(&r) = net.last_report() else {
        return 4;
    };
    let o = r.origin;
    let details = ReportV1 {
        operation: r.operation.code(),
        endpoint: r.endpoint.map_or(u64::MAX, |id| id as u64),
        origin: Site {
            node: o.node_id.0 as u64,
            source: o.span.source_id().index() as u64,
            start: o.span.start() as u64,
            end: o.span.end() as u64,
        },
        result: r.into(),
    };
    unsafe { out.write(details) };
    0
}
// Referencing these symbols rejects archives which predate close tickets
// at link time, before the application opens its first socket.
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_create_lease(
    target: u64,
    config: Bytes,
    out: *mut *mut Network,
) -> u32 {
    unsafe { cerune_tcp_v1_create(target, config, out) }
}

#[cfg(feature = "tls")]
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_create_tls_lease(
    target: u64,
    config: Bytes,
    out: *mut *mut Network,
) -> u32 {
    unsafe { cerune_tcp_v1_create_tls(target, config, out) }
}

// Native objects reference this entry point when their call graph uses TLS.
// A plain archive cannot satisfy the link. The context still checks each
// operation against the host's registered role.
#[cfg(feature = "tls")]
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_create_tls(
    target: u64,
    config: Bytes,
    out: *mut *mut Network,
) -> u32 {
    unsafe { cerune_tcp_v1_create(target, config, out) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_create(
    target: u64,
    config: Bytes,
    out: *mut *mut Network,
) -> u32 {
    if out.is_null() {
        return INVALID;
    }
    unsafe { out.write(ptr::null_mut()) };
    let supported = match target {
        1 => cfg!(all(target_arch = "x86_64", windows, target_env = "msvc")),
        2 => cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )),
        _ => false,
    };
    if !supported {
        return 3;
    }
    if config.len > Network::MAX_CONFIG_BYTES as u64 {
        return 2;
    }
    let network = if config.data.is_null() && config.len == 0 {
        Network::default()
    } else {
        let Ok(bytes) = (unsafe { config.read() }) else {
            return INVALID;
        };
        let Ok(net) = Network::from_config(bytes) else {
            return 2;
        };
        net
    };
    unsafe { out.write(Box::into_raw(Box::new(network))) };
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_destroy(ctx: *mut Network) {
    if !ctx.is_null() {
        drop(unsafe { Box::from_raw(ctx) })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_capacity(
    ctx: *const Network,
    op: u64,
    name: Bytes,
    count: u64,
    out: *mut u64,
) -> u32 {
    let (Some(net), Ok(name), Ok(op)) = (
        unsafe { ctx.as_ref() },
        unsafe { name.name() },
        Operation::from_code(op).ok_or(INVALID),
    ) else {
        return INVALID;
    };
    if out.is_null() {
        return INVALID;
    }
    unsafe { out.write(net.result_capacity(name, op, count) as u64) };
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn cerune_tcp_v1_execute(
    ctx: *mut Network,
    op: u64,
    name: Bytes,
    count: u64,
    send: Bytes,
    site: Site,
    receive: *mut u8,
    capacity: u64,
    out: *mut ResultV1,
) -> u32 {
    let (Some(net), Ok(name), Ok(op)) = (
        unsafe { ctx.as_mut() },
        unsafe { name.name() },
        Operation::from_code(op).ok_or(INVALID),
    ) else {
        return INVALID;
    };
    if out.is_null()
        || site.start > site.end
        || [site.node, site.source, site.end]
            .iter()
            .any(|&v| usize::try_from(v).is_err())
        || capacity != net.result_capacity(name, op, count) as u64
        || (capacity > 0 && receive.is_null())
    {
        return INVALID;
    }
    let request = match op {
        Operation::Send if send.len == count => match unsafe { send.read() } {
            Ok(bytes) => Request::Send(bytes),
            Err(e) => return e,
        },
        _ if send.len != 0 => return INVALID,
        Operation::Listen if count == 0 => Request::Listen,
        Operation::Accept if count == 0 => Request::Accept,
        Operation::CloseListener if count == 0 => Request::CloseListener,
        Operation::Connect if count == 0 => Request::Connect,
        Operation::ConnectTls if count == 0 => Request::ConnectTls,
        Operation::HttpsGet => Request::HttpsGet(count),
        Operation::Disconnect if count == 0 => Request::Disconnect,
        Operation::Claim if count == 0 => Request::Claim,
        Operation::Transfer => Request::Transfer(count),
        Operation::Close => Request::Close(count),
        Operation::Receive => Request::Receive(count),
        Operation::ReceiveExact => Request::ReceiveExact(count),
        _ => return INVALID,
    };
    let origin = Origin {
        node_id: NodeId(site.node as usize),
        span: Span::in_source(
            SourceId::from_index(site.source as usize),
            site.start as usize,
            site.end as usize,
        ),
    };
    let result = net.execute(name, request, origin);
    if !result.bytes.is_empty() {
        assert!(result.bytes.len() as u64 <= capacity);
        unsafe { ptr::copy_nonoverlapping(result.bytes.as_ptr(), receive, result.bytes.len()) };
    }
    unsafe { out.write(result.report.into()) };
    0
}
