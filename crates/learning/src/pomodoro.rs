//! The Pomodoro clock of a review session: cycles of 25 minutes of focus and
//! 5 of pause, four cycles per round, then the round starts again.

pub const FOCUS_SECONDS: u32 = 25 * 60;
pub const BREAK_SECONDS: u32 = 5 * 60;
pub const CYCLES: u32 = 4;
const CYCLE_SECONDS: u64 = (FOCUS_SECONDS + BREAK_SECONDS) as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Focus,
    Break,
}

/// Where the clock is after `elapsed` seconds of running time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// 1 to [`CYCLES`].
    pub cycle: u32,
    pub phase: Phase,
    /// Seconds already spent in the current phase.
    pub spent: u32,
    /// Seconds left in the current phase.
    pub remaining: u32,
}

pub fn clock(elapsed: u64) -> Clock {
    let cycle = (elapsed / CYCLE_SECONDS) % u64::from(CYCLES) + 1;
    let within = (elapsed % CYCLE_SECONDS) as u32;
    let (phase, spent, length) = if within < FOCUS_SECONDS {
        (Phase::Focus, within, FOCUS_SECONDS)
    } else {
        (Phase::Break, within - FOCUS_SECONDS, BREAK_SECONDS)
    };
    Clock {
        cycle: cycle as u32,
        phase,
        spent,
        remaining: length - spent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_then_break_then_the_next_cycle() {
        assert_eq!(
            clock(0),
            Clock {
                cycle: 1,
                phase: Phase::Focus,
                spent: 0,
                remaining: 1500
            }
        );
        assert_eq!(clock(1499).remaining, 1);
        assert_eq!(
            clock(1500),
            Clock {
                cycle: 1,
                phase: Phase::Break,
                spent: 0,
                remaining: 300
            }
        );
        assert_eq!(
            clock(1800 + 60),
            Clock {
                cycle: 2,
                phase: Phase::Focus,
                spent: 60,
                remaining: 1440
            }
        );
    }

    #[test]
    fn a_round_has_four_cycles() {
        assert_eq!(clock(3 * 1800).cycle, 4);
        assert_eq!(clock(4 * 1800).cycle, 1);
    }
}
