//! Shared timing primitives for the cooperative Java-thread scheduler.

use super::MonitorKey;

/// Stable identifier for one Java green thread.
pub type ThreadId = usize;

/// Scheduler-visible state for one Java thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadStatus {
    /// Thread object exists but has not been started.
    New,
    /// Thread may execute at the next cooperative turn.
    Runnable,
    /// Thread owns the VM execution slot.
    Running,
    /// Thread waits for virtual time.
    Sleeping { until_ms: u64 },
    /// Thread waits for notification or timeout while owning no monitor.
    Waiting {
        monitor: MonitorKey,
        deadline_ms: Option<u64>,
        depth: usize,
    },
    /// Thread waits to acquire a monitor.
    Blocked {
        monitor: MonitorKey,
        depth: usize,
        acquire_on_wake: bool,
    },
    /// Thread run method returned.
    Terminated,
}

/// Internal request emitted by a Java native operation at a safe point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SchedulerRequest {
    Yield,
    Sleep(u64),
    Wait {
        monitor: MonitorKey,
        deadline_ms: Option<u64>,
        depth: usize,
    },
    Block {
        monitor: MonitorKey,
        depth: usize,
        acquire_on_wake: bool,
    },
}

/// Monotonic game time owned by one VM instance.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VirtualClock {
    now_ms: u64,
    paused: bool,
}

impl VirtualClock {
    /// Create a clock at game time zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Current game time in milliseconds.
    #[must_use]
    pub fn now_millis(&self) -> u64 {
        self.now_ms
    }

    /// Whether manager pause currently freezes this clock.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Freeze game time.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Allow game time to advance again.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// Advance game time unless paused. Return actual elapsed milliseconds.
    pub fn advance(&mut self, millis: u64) -> u64 {
        if self.paused {
            return 0;
        }
        let before = self.now_ms;
        self.now_ms = self.now_ms.saturating_add(millis);
        self.now_ms - before
    }
}

#[cfg(test)]
mod tests {
    use super::VirtualClock;

    #[test]
    fn paused_clock_does_not_advance() {
        let mut clock = VirtualClock::new();
        assert_eq!(clock.advance(25), 25);
        clock.pause();
        assert_eq!(clock.advance(100), 0);
        assert_eq!(clock.now_millis(), 25);
        clock.resume();
        assert_eq!(clock.advance(75), 75);
        assert_eq!(clock.now_millis(), 100);
    }
}
