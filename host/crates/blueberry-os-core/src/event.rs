//! Topic-based publish/subscribe.
//!
//! The bus is intentionally tiny: a map from topic name to a list of
//! [`std::sync::mpsc`] senders. Publishing clones the payload once per
//! subscriber, so a slow subscriber never blocks the publisher and never loses
//! messages (unbounded channels).
//!
//! # Example
//!
//! ```
//! use blueberry_os_core::event::EventBus;
//!
//! let bus = EventBus::new();
//! let sub = bus.subscribe("boot");
//! bus.publish("boot", "stage-2");
//!
//! assert_eq!(sub.try_recv().unwrap(), "stage-2");
//! ```

use std::collections::HashMap;
use std::fmt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

/// A handle that receives every message published to one topic.
///
/// Dropping the subscription unsubscribes it from the bus. The receiver is
/// never closed early: a dropped subscription simply stops receiving.
pub struct Subscription {
    topic: String,
    id: u64,
    receiver: Receiver<String>,
    bus: Weak<Mutex<BusInner>>,
}

impl Subscription {
    /// The topic this subscription listens to.
    pub fn topic(&self) -> &str {
        &self.topic
    }

    /// Returns the next pending message without blocking.
    ///
    /// [`TryRecvError::Empty`] means "nothing published yet";
    /// [`TryRecvError::Disconnected`] can only happen once the [`EventBus`]
    /// itself has been dropped.
    pub fn try_recv(&self) -> Result<String, TryRecvError> {
        self.receiver.try_recv()
    }

    /// Blocks for at most `timeout` waiting for the next message.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<String, RecvTimeoutError> {
        self.receiver.recv_timeout(timeout)
    }
}

impl fmt::Debug for Subscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subscription")
            .field("topic", &self.topic)
            .field("id", &self.id)
            .finish()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let Some(inner) = self.bus.upgrade() else {
            return;
        };
        let mut guard = lock(&inner);
        if let Some(entries) = guard.subscribers.get_mut(&self.topic) {
            entries.retain(|entry| entry.id != self.id);
            if entries.is_empty() {
                guard.subscribers.remove(&self.topic);
            }
        }
    }
}

struct Entry {
    id: u64,
    sender: Sender<String>,
}

#[derive(Default)]
struct BusInner {
    subscribers: HashMap<String, Vec<Entry>>,
    next_id: u64,
}

/// A cloneable, thread-safe topic bus.
///
/// Cloning an [`EventBus`] yields another handle to the same set of
/// subscribers, which makes it easy to share between tasks.
#[derive(Clone, Default)]
pub struct EventBus {
    inner: Arc<Mutex<BusInner>>,
}

impl EventBus {
    /// Creates an empty bus.
    pub fn new() -> Self {
        Self::default()
    }

    /// Subscribes to `topic` and returns a handle for the incoming messages.
    ///
    /// Several subscriptions may exist for the same topic; each of them
    /// receives an independent copy of every message.
    pub fn subscribe(&self, topic: &str) -> Subscription {
        let (sender, receiver) = mpsc::channel();
        let mut guard = lock(&self.inner);
        let id = guard.next_id;
        guard.next_id = guard.next_id.wrapping_add(1);
        guard
            .subscribers
            .entry(topic.to_string())
            .or_default()
            .push(Entry { id, sender });
        drop(guard);

        Subscription {
            topic: topic.to_string(),
            id,
            receiver,
            bus: Arc::downgrade(&self.inner),
        }
    }

    /// Publishes `payload` to every subscriber of `topic`.
    ///
    /// Unknown topics (or topics whose subscribers have all gone away) are a
    /// no-op. Subscribers that were dropped are pruned lazily.
    pub fn publish(&self, topic: &str, payload: impl Into<String>) {
        let payload = payload.into();
        let mut guard = lock(&self.inner);
        let Some(entries) = guard.subscribers.get_mut(topic) else {
            return;
        };
        entries.retain(|entry| entry.sender.send(payload.clone()).is_ok());
        if entries.is_empty() {
            guard.subscribers.remove(topic);
        }
    }

    /// Number of live subscriptions for `topic`.
    pub fn subscriber_count(&self, topic: &str) -> usize {
        lock(&self.inner).subscribers.get(topic).map_or(0, Vec::len)
    }

    /// Total number of live subscriptions across all topics.
    pub fn len(&self) -> usize {
        lock(&self.inner).subscribers.values().map(Vec::len).sum()
    }

    /// Returns `true` when nothing is subscribed to anything.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl fmt::Debug for EventBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts: Vec<(String, usize)> = lock(&self.inner)
            .subscribers
            .iter()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|(topic, entries)| (topic.clone(), entries.len()))
            .collect();
        f.debug_struct("EventBus")
            .field("subscribers", &counts)
            .finish()
    }
}

/// Locks the bus, recovering the data if a previous holder panicked.
///
/// Poisoning is reported as a bug, but the bus state itself is a plain map of
/// channels, so recovering is strictly better than panicking.
fn lock(inner: &Mutex<BusInner>) -> MutexGuard<'_, BusInner> {
    inner
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn delivers_to_every_subscriber() {
        let bus = EventBus::new();
        let first = bus.subscribe("net");
        let second = bus.subscribe("net");

        bus.publish("net", "up");

        assert_eq!(first.try_recv(), Ok("up".to_string()));
        assert_eq!(second.try_recv(), Ok("up".to_string()));
        assert_eq!(first.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(bus.subscriber_count("net"), 2);
    }

    #[test]
    fn isolates_topics() {
        let bus = EventBus::new();
        let net = bus.subscribe("net");
        let fs = bus.subscribe("fs");

        bus.publish("net", "dhcp");

        assert_eq!(net.try_recv(), Ok("dhcp".to_string()));
        assert_eq!(fs.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn publish_without_subscribers_is_a_noop() {
        let bus = EventBus::new();
        bus.publish("nobody", "listens");
        assert!(bus.is_empty());
        assert_eq!(bus.subscriber_count("nobody"), 0);
    }

    #[test]
    fn dropping_a_subscription_unsubscribes() {
        let bus = EventBus::new();
        let sub = bus.subscribe("temp");
        assert_eq!(bus.len(), 1);
        drop(sub);
        assert_eq!(bus.len(), 0);
        bus.publish("temp", "nobody home");
    }

    #[test]
    fn accepts_owned_and_borrowed_payloads() {
        let bus = EventBus::new();
        let sub = bus.subscribe("t");
        bus.publish("t", "borrowed");
        bus.publish("t", String::from("owned"));
        assert_eq!(sub.try_recv(), Ok("borrowed".to_string()));
        assert_eq!(sub.try_recv(), Ok("owned".to_string()));
    }

    #[test]
    fn works_across_threads() {
        let bus = EventBus::new();
        let sub = bus.subscribe("irq");

        let publisher = bus.clone();
        let handle = thread::spawn(move || publisher.publish("irq", "tick"));

        let received = sub.recv_timeout(Duration::from_secs(5));
        handle.join().expect("publisher thread panicked");

        assert_eq!(received, Ok("tick".to_string()));
        assert_eq!(
            sub.recv_timeout(Duration::from_millis(1)),
            Err(RecvTimeoutError::Timeout)
        );
    }

    #[test]
    fn subscriptions_are_independent_after_drop() {
        let bus = EventBus::new();
        let keep = bus.subscribe("log");
        drop(bus.subscribe("log"));

        bus.publish("log", "one");
        assert_eq!(keep.try_recv(), Ok("one".to_string()));
        assert_eq!(bus.subscriber_count("log"), 1);
    }
}
