//! One bounded stdout notification and a one-way request for stdin EOF.
//! Only the worker touches pipes. The buffered bytes never enter a trace.
use super::{Channel, Code, Failure, Phase, failure, transfers::Transfers};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::Duration,
};

pub(crate) struct Client {
    pub line: Receiver<Vec<u8>>,
    close: Arc<AtomicBool>,
}

impl Client {
    pub fn close_stdin(&self) {
        self.close.store(true, Ordering::Release);
    }
}

pub(crate) struct Worker {
    close: Arc<AtomicBool>,
    notify: Option<SyncSender<Vec<u8>>>,
    pub(super) startup: Duration,
    limit: usize,
    scanned: usize,
    bytes: Vec<u8>,
}

pub(crate) fn channel(
    limit: usize,
    startup: Duration,
) -> Result<(Client, Worker), std::collections::TryReserveError> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(limit)?;
    let close = Arc::new(AtomicBool::new(false));
    let (tx, line) = mpsc::sync_channel(1);
    Ok((
        Client {
            line,
            close: Arc::clone(&close),
        },
        Worker {
            close,
            notify: Some(tx),
            startup,
            limit,
            scanned: 0,
            bytes,
        },
    ))
}

impl Worker {
    pub(super) fn waiting(&self) -> bool {
        self.notify.is_some()
    }

    pub(super) fn holding(&self) -> bool {
        !self.close.load(Ordering::Acquire)
    }

    /// Check only newly received bytes. The ordinary Outcome keeps all stdout,
    /// including the line and any tail returned in the same OS read.
    pub(super) fn advance(
        &mut self,
        stdout: &[u8],
        eof: bool,
        expired: bool,
        cancelled: impl FnOnce() -> bool,
    ) -> Result<(), Failure> {
        if self.notify.is_none() {
            return Ok(());
        }
        let phase = Phase::Transfer(Channel::Stdout);
        if expired {
            return Err(failure(Code::Timeout, phase));
        }
        let end = self.limit.min(stdout.len());
        if let Some(index) = stdout[self.scanned..end]
            .iter()
            .position(|&byte| byte == b'\n')
        {
            let len = self.scanned + index + 1;
            self.bytes.extend_from_slice(&stdout[..len]);
            let sender = self.notify.take().unwrap();
            // This load orders the sole notification against task cancellation.
            // Later cancellation still applies to the remaining child lifetime.
            if cancelled() {
                return Ok(());
            }
            // A single send into an initially empty slot cannot wait for the client.
            let _ = sender.try_send(std::mem::take(&mut self.bytes));
        } else if end == self.limit {
            return Err(failure(Code::OutputLimit, phase));
        } else if eof {
            // A child which closed stdout may still be waiting for our EOF.
            self.close.store(true, Ordering::Release);
            self.notify = None;
        } else {
            self.scanned = end;
        }
        Ok(())
    }

    pub(super) fn update(
        &mut self,
        transfers: &mut Transfers,
        now: Duration,
        deadline: Duration,
        task: &crate::runtime::task::Control,
    ) {
        let eof = transfers.snapshot().progress[1].ended;
        if let Err(error) = self.advance(transfers.stdout(), eof, now >= deadline, || {
            task.cancelled()
        }) {
            transfers.stop(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_split_keeps_the_first_lf_and_the_client_controls_eof() {
        let message = b"a\0b\r\nnext\n";
        for split in 0..=message.len() {
            let (client, mut worker) = channel(5, Duration::from_secs(1)).unwrap();
            worker
                .advance(&message[..split], false, false, || false)
                .unwrap();
            worker.advance(message, false, false, || false).unwrap();
            worker.advance(message, true, true, || false).unwrap();
            assert_eq!(client.line.recv().unwrap(), b"a\0b\r\n");
            assert!(client.line.recv().is_err());
            assert!(worker.holding());
            client.close_stdin();
            client.close_stdin();
            assert!(!worker.holding());
        }
    }

    #[test]
    fn cancelled_before_notification_does_not_publish_a_buffered_line() {
        let (client, mut worker) = channel(4, Duration::from_secs(1)).unwrap();
        worker.advance(b"abc\n", false, false, || true).unwrap();
        assert!(client.line.recv().is_err());
    }

    #[test]
    fn incomplete_line_eof_full_buffer_and_late_line_have_different_results() {
        let (client, mut worker) = channel(3, Duration::from_secs(1)).unwrap();
        worker.advance(b"ab", true, false, || false).unwrap();
        assert!(!worker.holding());
        assert!(client.line.recv().is_err());
        for (input, late, code) in [
            (b"abc\n".as_slice(), false, Code::OutputLimit),
            (b"a\n", true, Code::Timeout),
        ] {
            let (client, mut worker) = channel(3, Duration::from_secs(1)).unwrap();
            assert_eq!(
                worker.advance(input, false, late, || false),
                Err(failure(code, Phase::Transfer(Channel::Stdout)))
            );
            drop(worker);
            assert!(client.line.recv().is_err());
        }
    }
}
