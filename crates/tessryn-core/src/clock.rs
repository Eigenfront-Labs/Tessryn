use std::ops::Add;
use std::time::Duration;

/// A monotonic timestamp for a frame: time since the host started, from the platform's
/// display clock in real use or a [`VirtualClock`] in tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FrameTime(Duration);

impl FrameTime {
    /// The host's start time.
    pub const ZERO: FrameTime = FrameTime(Duration::ZERO);

    /// A timestamp this long after the start.
    pub const fn from_duration(since_start: Duration) -> Self {
        Self(since_start)
    }

    /// Time since the start.
    pub const fn as_duration(self) -> Duration {
        self.0
    }
}

impl Add<Duration> for FrameTime {
    type Output = FrameTime;
    fn add(self, rhs: Duration) -> FrameTime {
        FrameTime(self.0 + rhs)
    }
}

/// A clock that only moves when told to, so tests are deterministic.
#[derive(Debug, Clone, Default)]
pub struct VirtualClock {
    now: FrameTime,
}

impl VirtualClock {
    /// A clock at [`FrameTime::ZERO`].
    pub fn new() -> Self {
        Self::default()
    }

    /// The current time.
    pub fn now(&self) -> FrameTime {
        self.now
    }

    /// Moves the clock forward and returns the new time.
    pub fn advance(&mut self, by: Duration) -> FrameTime {
        self.now = self.now + by;
        self.now
    }
}
