//! What waits: to be sent to someone, to be read by the app; and the memory
//! that incoming messages take.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// So many bytes for all the messages being read or waiting to be.
#[derive(Debug)]
pub struct Budget {
    left: Mutex<usize>,
    freed: Condvar,
}

/// A part of a [`Budget`], given back when dropped.
#[derive(Debug)]
pub struct Share(Arc<Budget>, usize);

impl Budget {
    pub fn new(bytes: usize) -> Arc<Budget> {
        Arc::new(Budget { left: Mutex::new(bytes), freed: Condvar::new() })
    }

    /// Take `bytes` of it, once there are as many; `None` if there are not
    /// for `most`.
    pub fn take(self: &Arc<Self>, bytes: usize, most: Duration) -> Option<Share> {
        let (mut left, _) = self.freed.wait_timeout_while(lock(&self.left), most, |left| *left < bytes).unwrap_or_else(PoisonError::into_inner);
        *left = left.checked_sub(bytes)?;
        Some(Share(self.clone(), bytes))
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        *lock(&self.0.left) += self.1;
        self.0.freed.notify_all();
    }
}

/// A queue between two threads, whose bytes are counted.
#[derive(Debug)]
pub struct Queue<T> {
    inner: Mutex<Inner<T>>,
    news: Condvar,
}

#[derive(Debug)]
struct Inner<T> {
    items: VecDeque<(T, usize)>,
    bytes: usize,
    closed: bool,
}

/// What [`Queue::wait`] brought.
pub enum Waited<T> {
    Item(T),
    Nothing,
    Closed,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue { inner: Mutex::new(Inner { items: VecDeque::new(), bytes: 0, closed: false }), news: Condvar::new() }
    }
}

impl<T> Queue<T> {
    /// Put `item`, of `bytes`, at the end. False when `most` bytes would be
    /// passed (the first item always goes in) or it is closed.
    pub fn push(&self, item: T, bytes: usize, most: usize) -> bool {
        let mut q = lock(&self.inner);
        if q.closed || (!q.items.is_empty() && q.bytes + bytes > most) {
            return false;
        }
        q.bytes += bytes;
        q.items.push_back((item, bytes));
        self.news.notify_all();
        true
    }

    /// Put `item` at the end, in place of those before that `old` tells.
    pub fn renew(&self, item: T, old: impl Fn(&T) -> bool) {
        lock(&self.inner).items.retain(|(i, _)| !old(i));
        self.push(item, 0, usize::MAX);
    }

    pub fn pop(&self) -> Option<T> {
        let mut q = lock(&self.inner);
        let (item, bytes) = q.items.pop_front()?;
        q.bytes -= bytes;
        Some(item)
    }

    /// The next, waited for as long as `most`. What was put before it closed
    /// still comes.
    pub fn wait(&self, most: Duration) -> Waited<T> {
        let q = lock(&self.inner);
        let (q, _) = self.news.wait_timeout_while(q, most, |q| q.items.is_empty() && !q.closed).unwrap_or_else(PoisonError::into_inner);
        let closed = q.closed;
        drop(q);
        match self.pop() {
            Some(item) => Waited::Item(item),
            None if closed => Waited::Closed,
            None => Waited::Nothing,
        }
    }

    pub fn len(&self) -> usize {
        lock(&self.inner).items.len()
    }

    pub fn is_closed(&self) -> bool {
        lock(&self.inner).closed
    }

    pub fn close(&self) {
        lock(&self.inner).closed = true;
        self.news.notify_all();
    }
}
