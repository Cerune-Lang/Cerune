//! Standard output used by source programs and saved images.
use std::io::{self, Write};

#[cfg(not(unix))]
pub(super) fn stdout() -> impl Write {
    io::stdout().lock()
}

#[cfg(unix)]
pub(super) fn stdout() -> impl Write {
    use std::os::fd::AsRawFd;

    struct ProgramOutput(io::StdoutLock<'static>);

    impl Write for ProgramOutput {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            // StdoutLock can report success on EBADF. The runtime needs the
            // actual count from each write to locate the first failed print.
            // SAFETY: the lock holds stdout and the slice is valid for the
            // duration of this call. The OS does not retain its pointer.
            let n = unsafe { libc::write(self.0.as_raw_fd(), bytes.as_ptr().cast(), bytes.len()) };
            if n < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(n as usize)
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    ProgramOutput(io::stdout().lock())
}
