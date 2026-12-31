//! Locks that survive a panic and nonblocking admission to bounded workers.
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Slots(Mutex<usize>);
pub struct Slot(Arc<Slots>);

impl Slots {
    pub fn new(n: usize) -> Arc<Self> {
        Arc::new(Self(Mutex::new(n)))
    }

    pub fn try_take(self: &Arc<Self>) -> Option<Slot> {
        let mut free = lock(&self.0);
        *free = free.checked_sub(1)?;
        Some(Slot(self.clone()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *lock(&self.0.0) += 1;
    }
}

// The front entry holds the provider until its Turn is dropped. Each waiter

// has a separate condition variable so release wakes only its successor.
use std::collections::VecDeque;
use std::sync::Condvar;
use crate::{network::Deadline, Msg, R};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Queue(Mutex<VecDeque<Arc<Condvar>>>);
pub struct Turn<'a>(&'a Queue);

impl Queue {
    // Short operations get their own bounded queue wait. A live board can
    // share the same waiting allowance across all its provider turns.
    pub fn enter(&self, deadline: Deadline, wait: Duration) -> R<Turn<'_>> {
        deadline.left()?;
        let until = Instant::now() + wait;
        self.wait(|| {
            let left = deadline.left()?;
            let queue_time = until.saturating_duration_since(Instant::now());
            if queue_time.is_zero() { return Err(m!("provider_busy")) }
            Ok(left.min(queue_time))
        })
    }

    pub fn plan(&self, mut disconnected: impl FnMut() -> bool) -> R<Turn<'_>> {
        self.wait(|| {
            if disconnected() { return Err(Msg::plain("Client disconnected")) }
            Ok(Duration::from_millis(250))
        })
    }

    fn wait(&self, mut remaining: impl FnMut() -> R<Duration>) -> R<Turn<'_>> {
        let mut queue = lock(&self.0);
        let me = Arc::new(Condvar::new());
        let queued = !queue.is_empty();
        queue.push_back(me.clone());
        while !Arc::ptr_eq(&queue[0], &me) {
            let delay = match remaining() {
                Ok(d) => d,
                Err(e) => {
                    queue.retain(|entry| !Arc::ptr_eq(entry, &me));
                    return Err(e);
                }
            };
            queue = me.wait_timeout(queue, delay).unwrap_or_else(PoisonError::into_inner).0;
        }
        drop(queue);
        let turn = Turn(self);
        if queued { remaining()?; }
        Ok(turn)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut queue = lock(&self.0.0);
        queue.pop_front();
        if let Some(next) = queue.front() {
            next.notify_one();
        }
    }
}
