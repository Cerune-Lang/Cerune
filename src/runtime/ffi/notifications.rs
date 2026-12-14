//! Accept scalar notifications from trusted C code. The embedding host
//! dequeues each event before it decides whether to call a Cerune function.
//! No executor or user callback ever runs with the registration lock held.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, MutexGuard},
};

/// C receives the callback and token together. The host must keep the code
/// loaded until all producers have stopped. See cerune_ffi_notify_v1.h.
pub type Notify = extern "C" fn(token: u64, value: i64) -> i32;
/// Status codes in the C header.
pub const ACCEPTED: i32 = 0;
pub const CLOSED: i32 = 1;
pub const FULL: i32 = 2;
pub const EXHAUSTED: i32 = 3;

pub const MAX_PENDING: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpenError {
    InvalidCapacity,
    AllocationFailed,
    TokensExhausted,
}

/// A read-only count. At close, pending is the number discarded.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub accepted: u64,
    pub pending: usize,
    pub rejected_full: u64,
}

/// Payload for the host. Only the host decides whether to save it for replay.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Event {
    /// Starts at one and increments only on acceptance.
    pub sequence: u64,
    pub value: i64,
}

struct Inbox {
    capacity: usize,
    values: VecDeque<i64>,
    accepted: u64,
    rejected_full: u64,
}

impl Inbox {
    fn counts(&self) -> Counts {
        Counts {
            accepted: self.accepted,
            pending: self.values.len(),
            rejected_full: self.rejected_full,
        }
    }
}

struct Registry {
    last_token: u64,
    active: BTreeMap<u64, Inbox>,
}

// A late producer carries only an integer. Never dereference a C-supplied
// address or recycle a token while this copy of the runtime is loaded.
static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    last_token: 0,
    active: BTreeMap::new(),
});

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

extern "C" fn notify(token: u64, value: i64) -> i32 {
    let mut table = registry();
    let Some(inbox) = table.active.get_mut(&token) else {
        return CLOSED;
    };
    if inbox.values.len() == inbox.capacity {
        inbox.rejected_full = inbox.rejected_full.saturating_add(1);
        return FULL;
    }
    let Some(next) = inbox.accepted.checked_add(1) else {
        return EXHAUSTED;
    };
    // open reserves every slot before the first call from C.
    inbox.values.push_back(value);
    inbox.accepted = next;
    ACCEPTED
}

/// A single consumer. Dropping it removes the registration. To keep a final
/// count of undelivered events, call close explicitly.
#[must_use]
pub struct Subscription {
    token: u64,
}

impl Subscription {
    /// Reserve one to MAX_PENDING slots. A full queue rejects the incoming
    /// event and preserves every earlier acceptance in order.
    pub fn open(capacity: usize) -> Result<Self, OpenError> {
        if !(1..=MAX_PENDING).contains(&capacity) {
            return Err(OpenError::InvalidCapacity);
        }
        let mut values = VecDeque::new();
        values
            .try_reserve_exact(capacity)
            .map_err(|_| OpenError::AllocationFailed)?;
        let mut table = registry();
        let token = table
            .last_token
            .checked_add(1)
            .ok_or(OpenError::TokensExhausted)?;
        table.last_token = token;
        table.active.insert(
            token,
            Inbox {
                capacity,
                values,
                accepted: 0,
                rejected_full: 0,
            },
        );
        Ok(Self { token })
    }

    /// Give this pair only to a trusted adapter in the current process.
    pub fn endpoint(&self) -> (Notify, u64) {
        (notify, self.token)
    }

    pub fn counts(&self) -> Counts {
        registry().active[&self.token].counts()
    }

    /// Return immediately if the queue is empty. The registration lock is
    /// released before the host receives the event.
    pub fn try_recv(&mut self) -> Option<Event> {
        let mut table = registry();
        let inbox = table.active.get_mut(&self.token)?;
        let value = inbox.values.pop_front()?;
        Some(Event {
            sequence: inbox.accepted - inbox.values.len() as u64,
            value,
        })
    }

    /// Close admission and discard pending values in the same critical section
    /// used by producers. The host still has to stop and join the producers.
    pub fn close(mut self) -> Counts {
        let removed = self.remove();
        removed.counts()
    }

    fn remove(&mut self) -> Inbox {
        let id = std::mem::take(&mut self.token);
        registry().active.remove(&id).expect("live subscription")
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if self.token != 0 {
            self.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaching_the_last_sequence_rejects_new_values_and_preserves_the_queue() {
        let mut sub = Subscription::open(2).unwrap();
        let (post, token) = sub.endpoint();
        registry().active.get_mut(&token).unwrap().accepted = u64::MAX - 1;
        assert_eq!(post(token, 18), ACCEPTED);
        assert_eq!(post(token, 19), EXHAUSTED);
        let last = sub.try_recv().unwrap();
        assert_eq!((last.sequence, last.value), (u64::MAX, 18));
        assert!(sub.try_recv().is_none());
        assert_eq!(post(token, 20), EXHAUSTED);
    }
}
