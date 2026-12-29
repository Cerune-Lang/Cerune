//! An asynchronous transfer borrows the connected endpoint exclusively.
//! A worker owns the byte buffer. Plain TCP duplicates the descriptor, while
//! TLS keeps one record sequence and one buffer of unread application data.
use super::*;
use crate::runtime::task::{Control, State};
use std::sync::Arc;

pub(crate) enum Data {
    Send(Vec<u8>),
    Receive(u64),
    ReceiveExact(u64),
}

pub(crate) struct Transfer {
    target: Option<Target>,
    report: Report,
    data: Data,
}

impl Network {
    pub(crate) fn prepare_task(
        &mut self,
        name: &str,
        data: Data,
        origin: Origin,
    ) -> Result<(Transfer, Duration, Arc<()>), State> {
        let lease = Arc::new(());
        let (operation, requested) = match &data {
            Data::Send(bytes) => (Operation::Send, bytes.len() as u64),
            Data::Receive(n) => (Operation::Receive, *n),
            Data::ReceiveExact(n) => (Operation::ReceiveExact, *n),
        };
        let mut timeout = Duration::ZERO;
        let target = if let Some(t) = self.targets.get_mut(name) {
            if t.leased.upgrade().is_some() {
                return Err(State::Busy);
            }
            #[cfg(feature = "tls")]
            if matches!(t.role, Role::Https(_)) {
                return Err(State::Unavailable);
            }
            let stream = t
                .stream
                .as_ref()
                .map(TcpStream::try_clone)
                .transpose()
                .map_err(|_| State::Unavailable)?;
            t.leased = Arc::downgrade(&lease);
            timeout = Duration::from_millis(t.endpoint.timeout_ms.get().into());
            Some(Target {
                endpoint: t.endpoint.clone(),
                id: t.id,
                role: match &t.role {
                    #[cfg(feature = "tls")]
                    Role::Tls(client) => Role::Tls(client.clone()),
                    _ => Role::Client,
                },
                stream,
                task: None,
                leased: Default::default(),
                close_owner: None,
                eof: t.eof,
            })
        } else {
            None
        };
        let report = Report {
            endpoint: target.as_ref().map(|t| t.id),
            operation,
            origin,
            requested,
            transferred: 0,
            eof: false,
            http_code: None,
            lease: None,
            failure: None,
        };
        Ok((
            Transfer {
                target,
                report,
                data,
            },
            timeout,
            lease,
        ))
    }
    pub(crate) fn task_trace_enabled(&self) -> bool {
        self.include_in_trace
    }

    pub(crate) fn finish_task(&mut self, report: Report, state: State) {
        if (report.eof || state == State::Cancelled)
            && let Some(t) = self
                .targets
                .values_mut()
                .find(|t| Some(t.id) == report.endpoint)
        {
            t.eof |= report.eof;
            // Cancellation can win after the last byte but before publication.
            // Preserve the byte counts and retire the stream before reuse.
            #[cfg(feature = "tls")]
            if state == State::Cancelled
                && let Role::Tls(client) = &t.role
            {
                client.discard();
            }
        }
        self.last = Some(report);
    }
}
impl Transfer {
    pub fn run(self, control: Control) -> Outcome {
        let mut out = Outcome {
            report: self.report,
            bytes: Vec::new(),
        };
        let request = match &self.data {
            Data::Send(bytes) => Request::Send(bytes),
            Data::Receive(n) => Request::Receive(*n),
            Data::ReceiveExact(n) => Request::ReceiveExact(*n),
        };
        out.report.failure = self
            .target
            .ok_or(Failure::Unregistered)
            .and_then(|mut t| {
                t.task = Some(control);
                t.execute(request, &mut out, None)
            })
            .err();
        out
    }
}
