//! One outstanding operation per registered service. Publication and cancellation
//! compete for the same atomic transition. A status read never polls the OS.
use super::output::Origin;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) mod language;
const RUNNING: u8 = 0;
const CANCELLING: u8 = 1;
const PUBLISHED: u8 = 2;
pub(crate) const SLICE: Duration = Duration::from_millis(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pending,
    Cancelling,
    Ready,
    Cancelled,
    Unknown,
    Busy,
    Unconfigured,
    Unavailable,
}

#[derive(Clone)]
pub(crate) struct Control {
    state: Arc<AtomicU8>,
    started: Instant,
}
impl Control {
    pub fn cancelled(&self) -> bool {
        self.state.load(Ordering::Acquire) == CANCELLING
    }
    pub fn remaining(&self, timeout: Duration) -> Duration {
        timeout.saturating_sub(self.started.elapsed())
    }
    fn cancel(&self) {
        let _ =
            self.state
                .compare_exchange(RUNNING, CANCELLING, Ordering::AcqRel, Ordering::Acquire);
    }
    fn publish(&self) {
        let _ =
            self.state
                .compare_exchange(RUNNING, PUBLISHED, Ordering::AcqRel, Ordering::Acquire);
    }
}

struct Job<T> {
    id: u64,
    origin: Origin,
    timeout: Duration,
    control: Control,
    worker: Option<JoinHandle<Option<T>>>,
    result: Option<T>,
}
impl<T> Job<T> {
    fn state(&mut self) -> State {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            return if self.control.cancelled() {
                State::Cancelling
            } else {
                State::Pending
            };
        }
        self.finish()
    }

    // Wait only on the execution thread, never in a trace reader. The ticket
    // remains live until take consumes its result or teardown discards it.
    fn finish(&mut self) -> State {
        if let Some(worker) = self.worker.take() {
            self.result = worker.join().ok().flatten();
        }
        if self.result.is_none() {
            State::Unavailable
        } else if self.control.cancelled() {
            State::Cancelled
        } else {
            State::Ready
        }
    }
}
impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.control.cancel();
            // Only internal workers with bounded waits may be installed here.
            let _ = worker.join();
        }
    }
}

pub(crate) struct Slot<T> {
    next: u64,
    job: Option<Job<T>>,
}
impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { next: 0, job: None }
    }
}

impl<T: Send + 'static> Slot<T> {
    fn request_stop(&self) {
        if let Some(job) = &self.job {
            job.control.cancel();
        }
    }
    // Called only after the executor has left the program. The slot cannot be polled again.
    fn drain(&mut self, operation: Operation) -> Option<(Report, Option<T>)> {
        let mut job = self.job.take()?;
        let mut report = Report::new(operation, job.origin);
        report.identify(Some((job.origin, job.timeout)));
        report.discarded = true;
        report.ticket = job.id;
        report.state = job.finish();
        Some((report, job.result.take()))
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn start(
        &mut self,
        origin: Origin,
        timeout: Duration,
        work: impl FnOnce(Control) -> Option<T> + Send + 'static,
    ) -> Result<u64, State> {
        if self.job.is_some() {
            return Err(State::Busy);
        }
        let id = self.next.checked_add(2).ok_or(State::Unavailable)?;
        let control = Control {
            state: Arc::new(AtomicU8::new(RUNNING)),
            started: Instant::now(),
        };
        let signal = control.clone();
        let worker = thread::Builder::new()
            .name("cerune-io".into())
            .spawn(move || {
                let result = work(signal.clone());
                signal.publish();
                result
            })
            .map_err(|_| State::Unavailable)?;
        self.next = id;
        self.job = Some(Job {
            id,
            origin,
            timeout,
            control,
            worker: Some(worker),
            result: None,
        });
        Ok(id)
    }
    pub fn origin(&self, id: u64) -> Option<(Origin, Duration)> {
        self.job
            .as_ref()
            .filter(|j| j.id == id)
            .map(|j| (j.origin, j.timeout))
    }
    pub fn state(&mut self, id: u64) -> State {
        self.job
            .as_mut()
            .filter(|j| j.id == id)
            .map_or(State::Unknown, Job::state)
    }
    pub fn wait(&mut self, id: u64) -> State {
        self.job
            .as_mut()
            .filter(|j| j.id == id)
            .map_or(State::Unknown, Job::finish)
    }
    pub fn cancel(&mut self, id: u64) -> State {
        let Some(job) = self.job.as_mut().filter(|j| j.id == id) else {
            return State::Unknown;
        };
        job.control.cancel();
        job.state()
    }
    pub fn take(&mut self, id: u64) -> Result<(State, T), State> {
        let status = self.state(id);
        if !matches!(status, State::Ready | State::Cancelled | State::Unavailable) {
            return Err(status);
        }
        let mut job = self.job.take().unwrap();
        job.result
            .take()
            .map(|result| (status, result))
            .ok_or(State::Unavailable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    ProcessStart,
    ProcessSessionStart,
    ProcessWaitLine,
    ProcessCloseStdin,
    ProcessStatus,
    ProcessWait,
    ProcessCancel,
    ProcessTake,
    TcpSend,
    TcpReceive,
    TcpExact,
    TcpStatus,
    TcpWait,
    TcpCancel,
    TcpTake,
}
impl Operation {
    pub(crate) fn from_intrinsic(name: &str) -> Option<Self> {
        Some(match name {
            "$process_task_start" => Self::ProcessStart,
            "$process_session_start" => Self::ProcessSessionStart,
            "$process_session_wait_line" => Self::ProcessWaitLine,
            "$process_session_close_stdin" => Self::ProcessCloseStdin,
            "$process_task_status" => Self::ProcessStatus,
            "$process_task_wait" => Self::ProcessWait,
            "$process_task_cancel" => Self::ProcessCancel,
            "$process_task_take" => Self::ProcessTake,
            "$tcp_task_send" => Self::TcpSend,
            "$tcp_task_receive" => Self::TcpReceive,
            "$tcp_task_receive_exact" => Self::TcpExact,
            "$tcp_task_status" => Self::TcpStatus,
            "$tcp_task_wait" => Self::TcpWait,
            "$tcp_task_cancel" => Self::TcpCancel,
            "$tcp_task_take" => Self::TcpTake,
            _ => return None,
        })
    }
    pub(crate) fn action_origin(self, calls: &super::call::Stack) -> Option<Origin> {
        calls.origin_at(self.caller_depth())
    }
    pub(crate) fn caller_depth(self) -> usize {
        // Both public poll functions call private status and take helpers.
        // Attribute those two operations to the same source call to poll.
        let inside_poll = matches!(
            self,
            Self::ProcessStatus | Self::ProcessTake | Self::TcpStatus | Self::TcpTake
        );
        usize::from(inside_poll)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::ProcessStart => "process.start",
            Self::ProcessSessionStart => "session.start",
            Self::ProcessWaitLine => "session.wait_line",
            Self::ProcessCloseStdin => "session.close_stdin",
            Self::ProcessStatus => "process.status",
            Self::ProcessWait => "process.wait",
            Self::ProcessCancel => "process.cancel",
            Self::ProcessTake => "process.take",
            Self::TcpSend => "tcp.send",
            Self::TcpReceive => "tcp.receive",
            Self::TcpExact => "tcp.receive_exact",
            Self::TcpStatus => "tcp.status",
            Self::TcpWait => "tcp.wait",
            Self::TcpCancel => "tcp.cancel",
            Self::TcpTake => "tcp.take",
        }
    }
    pub fn arity(self) -> usize {
        match self {
            Self::ProcessSessionStart => 3,
            Self::TcpSend | Self::TcpReceive | Self::TcpExact => 2,
            _ => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub operation: Operation,
    pub ticket: u64,
    /// Ticket registration site, or the action site if the ticket is unknown.
    pub origin: Origin,
    /// Source call that requested this operation. Shutdown has no caller.
    pub action: Option<Origin>,
    pub state: State,
    pub timeout_ms: u64,
    pub sent: u64,
    pub received: u64,
    pub stderr: u64,
    pub timed_out: bool,
    pub progress_known: Option<bool>,
    pub discarded: bool,
}
impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Cancelling => "Cancelling",
            Self::Ready => "Ready",
            Self::Cancelled => "Cancelled",
            Self::Unknown => "Unknown",
            Self::Busy => "Busy",
            Self::Unconfigured => "Unconfigured",
            Self::Unavailable => "Unavailable",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    fn origin() -> Origin {
        Origin {
            node_id: crate::ir::NodeId(8),
            span: crate::source::Span::new(5, 10),
        }
    }
    fn wait<T: Send + 'static>(jobs: &mut Slot<T>, id: u64) -> State {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let status = jobs.state(id);
            if !matches!(status, State::Pending | State::Cancelling) {
                return status;
            }
            assert!(Instant::now() < end);
            thread::yield_now()
        }
    }
    #[test]
    fn unavailable_worker_frees_the_slot_after_collection() {
        let mut slot = Slot::<u8>::default();
        let t = Duration::from_secs(1);
        let id = slot.start(origin(), t, |_| None).unwrap();
        assert_eq!(wait(&mut slot, id), State::Unavailable);
        assert_eq!(slot.take(id), Err(State::Unavailable));
        assert!(slot.start(origin(), t, |_| Some(4)).is_ok());
    }
    #[test]
    fn same_orders_are_replayable_without_timing_assumptions() {
        let mut slot = Slot::default();
        let timeout = Duration::from_secs(5);
        let (tx, rx) = mpsc::sync_channel(1);
        let id = slot
            .start(origin(), timeout, move |_| rx.recv_timeout(timeout).ok())
            .unwrap();
        assert_eq!(
            slot.start(origin(), timeout, |_| Some(12)),
            Err(State::Busy)
        );
        assert_eq!(slot.origin(id), Some((origin(), timeout)));
        assert_eq!(slot.state(id), State::Pending);
        assert_eq!(slot.take(id), Err(State::Pending));
        assert_eq!(slot.cancel(id), State::Cancelling);
        assert_eq!(slot.cancel(id), State::Cancelling);
        tx.send(11).unwrap();
        assert_eq!(wait(&mut slot, id), State::Cancelled);
        assert_eq!(slot.take(id), Ok((State::Cancelled, 11)));
        assert_eq!(slot.take(id), Err(State::Unknown));
        let next = slot.start(origin(), timeout, |_| Some(12)).unwrap();
        assert_ne!(id, next);
        assert_eq!(slot.cancel(id), State::Unknown);
        assert_eq!(wait(&mut slot, next), State::Ready);
        assert_eq!(slot.cancel(next), State::Ready);
        assert_eq!(slot.take(next), Ok((State::Ready, 12)));
    }
    #[test]
    fn waiting_keeps_the_result_until_collection() {
        let mut slot = Slot::default();
        let timeout = Duration::from_secs(5);
        let (tx, rx) = mpsc::sync_channel(1);
        let id = slot
            .start(origin(), timeout, move |_| rx.recv_timeout(timeout).ok())
            .unwrap();
        assert_eq!(slot.wait(id + 1), State::Unknown);
        assert_eq!(slot.state(id), State::Pending);
        tx.send(7).unwrap();
        assert_eq!(slot.wait(id), State::Ready);
        assert_eq!(slot.wait(id), State::Ready);
        assert_eq!(slot.cancel(id), State::Ready);
        assert_eq!(
            slot.start(origin(), timeout, |_| Some(99)),
            Err(State::Busy)
        );
        assert_eq!(slot.take(id), Ok((State::Ready, 7)));
        assert_eq!(slot.wait(id), State::Unknown);
        let next = slot.start(origin(), timeout, |_| None).unwrap();
        assert_eq!(slot.wait(next), State::Unavailable);
        assert_eq!(slot.take(next), Err(State::Unavailable));
        assert_eq!(slot.wait(next), State::Unknown);
    }

    #[test]
    fn teardown_requests_cancellation_and_reclaims_the_worker() {
        let (tx, rx) = mpsc::channel();
        let mut slot = Slot::default();
        let timeout = Duration::from_secs(5);
        slot.start(origin(), timeout, move |token| {
            while !token.cancelled() && !token.remaining(timeout).is_zero() {
                thread::sleep(SLICE)
            }
            tx.send(token.cancelled()).unwrap();
            Some(())
        })
        .unwrap();
        drop(slot);
        assert_eq!(rx.try_recv(), Ok(true));
    }
}
