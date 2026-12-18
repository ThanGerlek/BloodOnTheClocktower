//! Seeded uniform draws. The first sample can be fixed so a roster id is replayed.

use sim::Draw;

/// xorshift source. `pending` is returned once, before the generator runs.
pub struct SeededDraw {
    state: u64,
    pending: Option<usize>,
}

impl SeededDraw {
    /// `seed` selects the speaker stream. Zero is shifted off the all-zero state.
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed | 1,
            pending: None,
        }
    }

    /// The next [`Draw::uniform`] call returns `value` and does not advance the generator.
    pub fn queue_first(&mut self, value: usize) {
        self.pending = Some(value);
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }
}

impl Draw for SeededDraw {
    fn uniform(&mut self, upper: usize) -> usize {
        assert!(upper > 0, "uniform upper bound must be positive");
        if let Some(value) = self.pending.take() {
            assert!(value < upper, "queued draw {value} is outside 0..{upper}");
            return value;
        }
        if upper == 1 {
            return 0;
        }
        let zone = u64::MAX - (u64::MAX % upper as u64);
        loop {
            let next = self.next_u64();
            if next < zone {
                return (next % upper as u64) as usize;
            }
        }
    }
}
