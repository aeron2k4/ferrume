//! Shared timing primitives for the cooperative Java-thread scheduler.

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
        self.now_ms = self.now_ms.saturating_add(millis);
        millis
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
