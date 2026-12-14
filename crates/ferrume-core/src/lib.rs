//! `ferrume-core`: nền tảng dùng chung của FerruME.
//!
//! Crate này không phụ thuộc bất kỳ crate nào khác trong workspace.
//! Khung issue #1: chưa có code JVM/LCDUI; chỉ API tối thiểu.

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

use std::collections::VecDeque;

mod instance_log;
mod metrics;
pub use instance_log::InstanceLog;
pub use metrics::{Metrics, MetricsSampler, RuntimeStats};

/// Input delivered in FIFO order by the host to the MIDP event thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    /// Logical pixel dimensions for a resizable device.
    Resize { width: i32, height: i32 },
    /// MIDP key code, including negative implementation-defined device keys.
    KeyPressed(i32),
    /// A repeated press of a held key.
    KeyRepeated(i32),
    /// Release of a previously pressed key.
    KeyReleased(i32),
    /// Pointer coordinates in Canvas pixels, independent of window scale.
    PointerPressed { x: i32, y: i32 },
    /// Movement while a pointer is pressed.
    PointerDragged { x: i32, y: i32 },
    /// End of a pointer gesture.
    PointerReleased { x: i32, y: i32 },
}

/// Bounded, nonblocking queue. A full queue rejects the newest event.
#[derive(Debug)]
pub struct EventQueue {
    events: VecDeque<InputEvent>,
    capacity: usize,
}

impl EventQueue {
    /// Create a queue with an explicit maximum number of pending events.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            events: VecDeque::new(),
            capacity,
        }
    }

    /// Enqueue an event, or return it unchanged when the queue is full.
    pub fn push(&mut self, event: InputEvent) -> Result<(), InputEvent> {
        if self.events.len() >= self.capacity {
            return Err(event);
        }
        self.events.push_back(event);
        Ok(())
    }

    /// Remove the oldest pending event.
    pub fn pop(&mut self) -> Option<InputEvent> {
        self.events.pop_front()
    }

    /// Number of pending events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether the queue has no pending events.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{EventQueue, InputEvent};

    #[test]
    fn fifo_and_overflow_preserve_existing_events() {
        let mut queue = EventQueue::new(2);
        queue.push(InputEvent::KeyPressed(50)).unwrap();
        queue.push(InputEvent::KeyReleased(50)).unwrap();
        assert_eq!(
            queue.push(InputEvent::KeyPressed(53)),
            Err(InputEvent::KeyPressed(53))
        );
        assert_eq!(queue.pop(), Some(InputEvent::KeyPressed(50)));
        assert_eq!(queue.pop(), Some(InputEvent::KeyReleased(50)));
        assert_eq!(queue.pop(), None);
        assert!(EventQueue::new(0).push(InputEvent::KeyPressed(1)).is_err());
    }
}
