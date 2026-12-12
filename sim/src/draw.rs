//! Random draws used by a play.
//!
//! The roster draw and each broadcast draw are the only calls. Tail checks and
//! belief updates do not draw. There is no `rand` dependency; tests supply a
//! [`ScriptedDraw`].

/// Uniform integer source.
///
/// `uniform(upper)` returns an integer in `0..upper`. `upper > 0`.
pub trait Draw {
    /// Sample uniformly from `0..upper`.
    fn uniform(&mut self, upper: usize) -> usize;
}

/// Draw sequence fixed in advance.
///
/// Panics if a caller asks for a value the queue does not contain, if `upper`
/// is 0, or if the scripted value is not in `0..upper`.
#[derive(Clone, Debug)]
pub struct ScriptedDraw {
    values: Vec<usize>,
    next: usize,
}

impl ScriptedDraw {
    /// Queue `values` in the order [`Draw::uniform`] will return them.
    pub fn new(values: impl Into<Vec<usize>>) -> Self {
        Self {
            values: values.into(),
            next: 0,
        }
    }
}

impl Draw for ScriptedDraw {
    fn uniform(&mut self, upper: usize) -> usize {
        assert!(upper > 0, "uniform upper bound must be positive");
        let value = self.values.get(self.next).copied().unwrap_or_else(|| {
            panic!(
                "scripted draw exhausted at call {} (next upper bound {upper})",
                self.next
            )
        });
        self.next += 1;
        assert!(value < upper, "scripted draw {value} is outside 0..{upper}");
        value
    }
}
