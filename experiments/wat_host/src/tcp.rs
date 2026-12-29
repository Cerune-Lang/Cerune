use cerune_lang::runtime::net::wasm::Session;
use wasmi::{Caller, Error, Linker};

pub fn imports<T: AsMut<Session> + 'static>(
    linker: &mut Linker<T>,
    completed: impl Fn(&mut T) + Send + Sync + 'static,
) -> Result<(), Error> {
    for begin in ["tcp_begin_v1", "tcp_begin_lease_v1"] {
        linker.func_wrap(
            "cerune",
            begin,
            |mut c: Caller<'_, T>,
             op: i32,
             count: i64,
             len: i32,
             node: i64,
             source: i64,
             start: i64,
             end: i64| {
                c.data_mut()
                    .as_mut()
                    .begin(op, count, len, [node, source, start, end])
                    .map_err(Error::new)
            },
        )?;
    }
    linker.func_wrap(
        "cerune",
        "tcp_chunk_v1",
        |mut c: Caller<'_, T>, bits: i64, n: i32| {
            c.data_mut().as_mut().chunk(bits, n).map_err(Error::new)
        },
    )?;
    linker.func_wrap("cerune", "https_code_v1", |mut c: Caller<'_, T>| {
        c.data_mut().as_mut().https_code().map_err(Error::new)
    })?;
    linker.func_wrap("cerune", "tcp_prepare_v1", |mut c: Caller<'_, T>| {
        c.data_mut().as_mut().prepare().map_err(Error::new)
    })?;
    linker.func_wrap(
        "cerune",
        "tcp_execute_v1",
        move |mut c: Caller<'_, T>, reserved: i64| {
            let result = c
                .data_mut()
                .as_mut()
                .execute(reserved)
                .map_err(Error::new)?;
            completed(c.data_mut());
            Ok::<_, Error>(result)
        },
    )?;
    linker.func_wrap(
        "cerune",
        "tcp_copy_v1",
        |mut c: Caller<'_, T>, offset: i64, n: i32| {
            c.data_mut().as_mut().copy(offset, n).map_err(Error::new)
        },
    )?;
    linker.func_wrap("cerune", "tcp_release_v1", |mut c: Caller<'_, T>| {
        c.data_mut().as_mut().release().map_err(Error::new)
    })?;
    Ok(())
}
