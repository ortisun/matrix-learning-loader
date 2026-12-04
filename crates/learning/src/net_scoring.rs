//! Net scoring for exams that penalize wrong answers (ADR 0021). In Cebraspe's
//! true/false exams each wrong item cancels one right item and a blank item
//! neither scores nor costs. From the learner's accuracy at each confidence
//! level this module also says whether answering is worth the risk.

use serde::{Deserialize, Serialize};

/// Below this many answered items at a confidence level the advice stays
/// silent: a handful of answers says little about the learner's accuracy.
pub const MIN_ANSWERS_FOR_ADVICE: u32 = 10;

/// A wrong answer cancels this share of a right answer, in percent. Cebraspe
/// uses 100: one wrong item cancels one right item.
pub const CEBRASPE_PENALTY_PERCENT: u16 = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Sure,
    Doubt,
    Guess,
}

impl Confidence {
    pub const ALL: [Self; 3] = [Self::Sure, Self::Doubt, Self::Guess];

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "sure" => Some(Self::Sure),
            "doubt" => Some(Self::Doubt),
            "guess" => Some(Self::Guess),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sure => "sure",
            Self::Doubt => "doubt",
            Self::Guess => "guess",
        }
    }
}

/// A true/false (Certo/Errado) item is a single-choice item whose options are
/// exactly `certo` and `errado`, in that order.
pub const TRUE_OPTION: &str = "certo";
pub const FALSE_OPTION: &str = "errado";

pub fn is_true_false<'a>(option_ids: impl IntoIterator<Item = &'a str>) -> bool {
    option_ids.into_iter().eq([TRUE_OPTION, FALSE_OPTION])
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Right,
    Wrong,
    Blank,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Tally {
    pub right: u32,
    pub wrong: u32,
    pub blank: u32,
}

impl Tally {
    pub fn add(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Right => self.right += 1,
            Outcome::Wrong => self.wrong += 1,
            Outcome::Blank => self.blank += 1,
        }
    }

    /// Net score in hundredths of an item: each right item adds 100 and each
    /// wrong item subtracts the penalty. It can be negative.
    pub fn net_hundredths(&self, penalty_percent: u16) -> i64 {
        i64::from(self.right) * 100 - i64::from(self.wrong) * i64::from(penalty_percent)
    }
}

/// The accuracy, in basis points, above which answering raises the expected
/// net score. With penalty k (as a fraction of a right item) the expected
/// gain of answering with accuracy p is p − (1 − p)·k, positive exactly when
/// p > k / (1 + k): 50% for Cebraspe.
pub fn break_even_bps(penalty_percent: u16) -> u16 {
    let penalty = u32::from(penalty_percent);
    (penalty * 10_000 / (100 + penalty)) as u16
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Advice {
    Answer,
    LeaveBlank,
    NotEnoughData,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LevelCalibration {
    pub confidence: Confidence,
    pub answered: u32,
    pub right: u32,
    pub accuracy_bps: Option<u16>,
    pub advice: Advice,
}

/// Whether to answer items marked at this confidence level. The comparison
/// uses the exact fraction: right / answered > penalty / (100 + penalty).
pub fn calibrate(
    confidence: Confidence,
    right: u32,
    answered: u32,
    penalty_percent: u16,
) -> LevelCalibration {
    let right = right.min(answered);
    let accuracy_bps =
        (answered > 0).then(|| ((u64::from(right) * 10_000) / u64::from(answered)) as u16);
    let advice = if answered < MIN_ANSWERS_FOR_ADVICE {
        Advice::NotEnoughData
    } else if u64::from(right) * (100 + u64::from(penalty_percent))
        > u64::from(answered) * u64::from(penalty_percent)
    {
        Advice::Answer
    } else {
        Advice::LeaveBlank
    };
    LevelCalibration {
        confidence,
        answered,
        right,
        accuracy_bps,
        advice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_item_cancels_a_right_one_and_blanks_are_neutral() {
        let mut tally = Tally::default();
        for outcome in [
            Outcome::Right,
            Outcome::Right,
            Outcome::Right,
            Outcome::Wrong,
            Outcome::Blank,
        ] {
            tally.add(outcome);
        }
        assert_eq!(
            tally,
            Tally {
                right: 3,
                wrong: 1,
                blank: 1
            }
        );
        assert_eq!(tally.net_hundredths(CEBRASPE_PENALTY_PERCENT), 200);
        assert_eq!(tally.net_hundredths(0), 300);
        assert_eq!(tally.net_hundredths(25), 275);
        let losing = Tally {
            right: 1,
            wrong: 4,
            blank: 0,
        };
        assert_eq!(losing.net_hundredths(CEBRASPE_PENALTY_PERCENT), -300);
    }

    #[test]
    fn break_even_follows_the_penalty() {
        assert_eq!(break_even_bps(CEBRASPE_PENALTY_PERCENT), 5_000);
        assert_eq!(break_even_bps(25), 2_000);
        assert_eq!(break_even_bps(0), 0);
    }

    #[test]
    fn advice_answers_only_strictly_above_break_even_with_enough_answers() {
        let doubt = calibrate(Confidence::Doubt, 16, 25, CEBRASPE_PENALTY_PERCENT);
        assert_eq!(doubt.accuracy_bps, Some(6_400));
        assert_eq!(doubt.advice, Advice::Answer);
        let even = calibrate(Confidence::Guess, 10, 20, CEBRASPE_PENALTY_PERCENT);
        assert_eq!(even.advice, Advice::LeaveBlank);
        let below = calibrate(Confidence::Guess, 9, 20, CEBRASPE_PENALTY_PERCENT);
        assert_eq!(below.advice, Advice::LeaveBlank);
        let few = calibrate(Confidence::Sure, 9, 9, CEBRASPE_PENALTY_PERCENT);
        assert_eq!(few.advice, Advice::NotEnoughData);
        assert_eq!(few.accuracy_bps, Some(10_000));
        let none = calibrate(Confidence::Sure, 0, 0, CEBRASPE_PENALTY_PERCENT);
        assert_eq!(
            (none.accuracy_bps, none.advice),
            (None, Advice::NotEnoughData)
        );
        assert_eq!(
            calibrate(Confidence::Guess, 3, 12, 25).advice,
            Advice::Answer,
            "25% beats a 20% break-even"
        );
    }

    #[test]
    fn true_false_items_have_exactly_certo_then_errado() {
        assert!(is_true_false(["certo", "errado"]));
        assert!(!is_true_false(["errado", "certo"]));
        assert!(!is_true_false(["certo", "errado", "talvez"]));
        assert!(!is_true_false(["a", "b"]));
    }

    #[test]
    fn confidence_round_trips_through_its_form_value() {
        for level in Confidence::ALL {
            assert_eq!(Confidence::parse(level.as_str()), Some(level));
        }
        assert_eq!(Confidence::parse("maybe"), None);
    }
}
