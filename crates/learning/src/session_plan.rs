//! Today's study session (the design's "Hoje"): the learner says how much
//! time they have, their energy and a focus, and the plan fills that time
//! with blocks in the order that helps memory most: retrieval first (due
//! reviews), new content in the middle (a lesson, a laboratory), practice
//! last, while the lesson is still fresh.
//!
//! The plan only arranges what the caller found: each [`Candidate`] is real
//! work (cards due, a lesson in progress, questions of a topic). A kind with
//! no candidate is left out instead of being invented.

use crate::planner::REVIEW_MINUTES;

/// The session lengths the screen offers, in minutes.
pub const LENGTHS: [u16; 4] = [10, 25, 45, 90];

/// Seconds one practice question takes, to turn practice minutes into a
/// number of questions.
pub const QUESTION_SECONDS: u32 = 90;

/// Seconds one review card takes ([`REVIEW_MINUTES`]).
pub const CARD_SECONDS: u32 = REVIEW_MINUTES as u32 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Energy {
    Tired,
    Normal,
    Focused,
}

impl Energy {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "tired" => Some(Self::Tired),
            "normal" => Some(Self::Normal),
            "focused" => Some(Self::Focused),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tired => "tired",
            Self::Normal => "normal",
            Self::Focused => "focused",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Review,
    Lesson,
    Lab,
    Practice,
}

/// How much of a candidate fits in a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Countable work (cards, questions): any number up to `count`, each
    /// taking `seconds`.
    Units { count: u32, seconds: u32 },
    /// A piece read or run as a whole, which can stop after `min` minutes
    /// (a lesson) or not at all (`min == minutes`, a laboratory).
    Fixed { minutes: u16, min: u16 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Stable id, used to swap a block for the next candidate of its kind.
    pub id: String,
    pub kind: Kind,
    pub size: Size,
    /// The track (program) the work belongs to; `None` matches every focus.
    pub track: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub id: String,
    pub kind: Kind,
    pub minutes: u16,
    /// Cards or questions that fit in `minutes`, for countable work.
    pub units: Option<u32>,
}

impl Size {
    /// The fewest minutes worth scheduling.
    fn min(self) -> u16 {
        match self {
            Size::Units { count, seconds } => {
                whole_minutes(count.min(per(3, seconds)), seconds).max(1)
            }
            Size::Fixed { min, .. } => min,
        }
    }

    /// All of it.
    fn max(self) -> u16 {
        match self {
            Size::Units { count, seconds } => whole_minutes(count, seconds),
            Size::Fixed { minutes, .. } => minutes,
        }
    }
}

/// Units that fit in `minutes`.
fn per(minutes: u32, seconds: u32) -> u32 {
    (minutes * 60) / seconds.max(1)
}

fn whole_minutes(count: u32, seconds: u32) -> u16 {
    u16::try_from((count * seconds).div_ceil(60)).unwrap_or(u16::MAX)
}

/// The kinds a session of this length and energy holds, in order. Tired
/// learners skip labs. Focused learners can also fit one into 45 minutes.
fn slots(length: u16, energy: Energy) -> &'static [Kind] {
    match (length, energy) {
        (..=15, _) => &[Kind::Review, Kind::Practice],
        (..=60, Energy::Tired) => &[Kind::Review, Kind::Practice, Kind::Lesson],
        (..45, _) | (..=60, Energy::Normal) => &[Kind::Review, Kind::Lesson, Kind::Practice],
        (_, Energy::Tired) => &[Kind::Review, Kind::Lesson, Kind::Practice],
        _ => &[Kind::Review, Kind::Lesson, Kind::Lab, Kind::Practice],
    }
}

/// The largest share of the session a kind may take before the rest is
/// filled: reviews never crowd out the other blocks, and a tired learner
/// reads less.
fn share(kind: Kind, length: u16, energy: Energy) -> u16 {
    let percent: u32 = match (kind, energy) {
        (Kind::Review, _) if length <= 15 => 100,
        (Kind::Review, _) => 40,
        (Kind::Lesson, Energy::Tired) => 35,
        (Kind::Lesson, Energy::Focused) => 60,
        (Kind::Lesson, Energy::Normal) => 50,
        (Kind::Lab, _) => 50,
        (Kind::Practice, _) => 100,
    };
    u16::try_from(u32::from(length) * percent / 100).unwrap_or(length)
}

/// Fills `length` minutes from the candidates. Candidates come in priority
/// order within each kind; `focus` keeps one track's work (and work of no
/// track); `skipped` holds ids the learner swapped away. Blocks keep the
/// order of [`slots`]: reviews, then new content, then practice. On a short
/// session with nothing due, practice comes first.
pub fn plan(
    length: u16,
    energy: Energy,
    focus: Option<&str>,
    candidates: &[Candidate],
    skipped: &[String],
) -> Vec<Block> {
    let pick = |kind: Kind| {
        candidates.iter().find(|candidate| {
            candidate.kind == kind
                && !skipped.contains(&candidate.id)
                && match (focus, candidate.track.as_deref()) {
                    (Some(focus), Some(track)) => focus == track,
                    _ => true,
                }
                && candidate.size.max() > 0
        })
    };
    let mut chosen: Vec<&Candidate> = slots(length, energy)
        .iter()
        .filter_map(|&kind| pick(kind))
        .collect();
    // A short session is only the essentials: the reviews due, or practice
    // when nothing is due.
    if length <= 15 {
        chosen.truncate(1);
    }
    // Each block starts at its minimum; while they do not fit, the largest
    // one after the first leaves (a long laboratory before short practice).
    while chosen.iter().map(|c| c.size.min()).sum::<u16>() > length && chosen.len() > 1 {
        let largest = (1..chosen.len())
            .max_by_key(|&index| chosen[index].size.min())
            .unwrap_or(chosen.len() - 1);
        chosen.remove(largest);
    }
    let mut minutes: Vec<u16> = chosen.iter().map(|c| c.size.min().min(length)).collect();
    // Grow each block toward its share, in order, then let any block take
    // what is still free, so the session is used when there is work for it.
    for pass in 0..2 {
        for (index, candidate) in chosen.iter().enumerate() {
            let used: u16 = minutes.iter().sum();
            let free = length.saturating_sub(used);
            let cap = if pass == 0 {
                share(candidate.kind, length, energy)
            } else {
                length
            };
            let room = candidate.size.max().min(cap).saturating_sub(minutes[index]);
            minutes[index] += room.min(free);
        }
    }
    chosen
        .into_iter()
        .zip(minutes)
        .filter_map(|(candidate, minutes)| {
            let (minutes, units) = match candidate.size {
                Size::Units { count, seconds } => {
                    let units = per(u32::from(minutes), seconds).min(count);
                    (whole_minutes(units, seconds), Some(units))
                }
                Size::Fixed { .. } => (minutes, None),
            };
            (minutes > 0 && units != Some(0)).then(|| Block {
                id: candidate.id.clone(),
                kind: candidate.kind,
                minutes,
                units,
            })
        })
        .collect()
}

/// A timed mock can replace the study and practice blocks after the due
/// reviews. The exam runs separately, with its own timer and access policy.
pub fn timed_alternative(
    length: u16,
    energy: Energy,
    blocks: &[Block],
    seconds: u32,
) -> Option<u16> {
    if energy == Energy::Tired || seconds == 0 {
        return None;
    }
    let reviews: u16 = blocks
        .iter()
        .filter(|block| block.kind == Kind::Review)
        .map(|block| block.minutes)
        .sum();
    let minutes = whole_minutes(1, seconds);
    (minutes <= length.saturating_sub(reviews)).then_some(minutes)
}

/// One step of the guided session: each card and question on its own, the
/// lesson, the laboratory and the error notebook as one step each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The `ordinal`th card of the review block (the next card due).
    Review { ordinal: u32 },
    /// The lesson of `edition`, as a concept card.
    Lesson { edition: String },
    /// The `ordinal`th question of the objective of `edition`.
    Practice { edition: String, ordinal: u32 },
    /// The laboratory `scenario` of the lesson `edition`.
    Lab { scenario: String, edition: String },
    /// The latest error notebook entries.
    Mistakes,
}

/// The steps of a plan, in its order.
pub fn steps(blocks: &[Block]) -> Vec<Step> {
    let mut steps = Vec::new();
    for block in blocks {
        let (kind, key) = block.id.split_once(':').unwrap_or((block.id.as_str(), ""));
        match (kind, block.kind) {
            ("review", Kind::Review) => {
                steps.extend((0..block.units.unwrap_or(0)).map(|ordinal| Step::Review { ordinal }));
            }
            ("lesson", Kind::Lesson) if !key.is_empty() => {
                steps.push(Step::Lesson {
                    edition: key.to_owned(),
                });
            }
            ("practice", Kind::Practice) if !key.is_empty() => {
                steps.extend((0..block.units.unwrap_or(0)).map(|ordinal| Step::Practice {
                    edition: key.to_owned(),
                    ordinal,
                }));
            }
            ("lab", Kind::Lab) => {
                if let Some((scenario, edition)) = key.split_once('@') {
                    steps.push(Step::Lab {
                        scenario: scenario.to_owned(),
                        edition: edition.to_owned(),
                    });
                }
            }
            ("mistakes", Kind::Practice) => steps.push(Step::Mistakes),
            _ => {}
        }
    }
    steps
}

fn kind_code(kind: Kind) -> char {
    match kind {
        Kind::Review => 'r',
        Kind::Lesson => 'l',
        Kind::Lab => 'b',
        Kind::Practice => 'p',
    }
}

/// The plan written into the session's address, so its steps stay put while
/// the learner works (each review changes what is due): `kind~id~minutes~units`
/// per block, joined by `.`.
pub fn encode(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(|block| {
            format!(
                "{}~{}~{}~{}",
                kind_code(block.kind),
                block.id,
                block.minutes,
                block
                    .units
                    .map(|units| units.to_string())
                    .unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// Reads [`encode`]'s text back; `None` when any part is malformed or the
/// plan is implausible (more than 12 blocks or two hours).
pub fn decode(text: &str) -> Option<Vec<Block>> {
    if text.is_empty() || text.len() > 2000 {
        return None;
    }
    let blocks = text
        .split('.')
        .map(|part| {
            let mut fields = part.split('~');
            let kind = match fields.next()? {
                "r" => Kind::Review,
                "l" => Kind::Lesson,
                "b" => Kind::Lab,
                "p" => Kind::Practice,
                _ => return None,
            };
            let id = fields.next()?;
            if id.is_empty()
                || id.len() > 120
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-:@_".contains(c))
            {
                return None;
            }
            let minutes = fields.next()?.parse::<u16>().ok()?;
            let units = match fields.next()? {
                "" => None,
                value => Some(value.parse::<u32>().ok().filter(|units| *units <= 200)?),
            };
            fields.next().is_none().then(|| Block {
                id: id.to_owned(),
                kind,
                minutes,
                units,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let total: u32 = blocks.iter().map(|block| u32::from(block.minutes)).sum();
    (blocks.len() <= 12 && total <= 120).then_some(blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reviews(count: u32) -> Candidate {
        Candidate {
            id: "review".into(),
            kind: Kind::Review,
            size: Size::Units {
                count,
                seconds: CARD_SECONDS,
            },
            track: None,
        }
    }

    fn lesson(id: &str, minutes: u16, track: &str) -> Candidate {
        Candidate {
            id: id.into(),
            kind: Kind::Lesson,
            size: Size::Fixed { minutes, min: 5 },
            track: Some(track.into()),
        }
    }

    fn questions(id: &str, count: u32, track: &str) -> Candidate {
        Candidate {
            id: id.into(),
            kind: Kind::Practice,
            size: Size::Units {
                count,
                seconds: QUESTION_SECONDS,
            },
            track: Some(track.into()),
        }
    }

    fn lab(id: &str, minutes: u16) -> Candidate {
        Candidate {
            id: id.into(),
            kind: Kind::Lab,
            size: Size::Fixed {
                minutes,
                min: minutes,
            },
            track: Some("cka".into()),
        }
    }

    fn total(blocks: &[Block]) -> u16 {
        blocks.iter().map(|block| block.minutes).sum()
    }

    fn kinds(blocks: &[Block]) -> Vec<Kind> {
        blocks.iter().map(|block| block.kind).collect()
    }

    #[test]
    fn timed_alternative_preserves_reviews_and_requires_the_full_timer() {
        let blocks = [
            Block {
                id: "review".into(),
                kind: Kind::Review,
                minutes: 6,
                units: Some(3),
            },
            Block {
                id: "lesson:e".into(),
                kind: Kind::Lesson,
                minutes: 12,
                units: None,
            },
        ];
        assert_eq!(
            timed_alternative(25, Energy::Normal, &blocks, 19 * 60),
            Some(19)
        );
        assert_eq!(
            timed_alternative(25, Energy::Normal, &blocks, 19 * 60 + 1),
            None
        );
        assert_eq!(timed_alternative(25, Energy::Tired, &blocks, 600), None);
        assert_eq!(timed_alternative(10, Energy::Focused, &[], 300), Some(5));
    }

    #[test]
    fn a_focused_session_retries_a_short_lab_without_displacing_reviews() {
        let pool = [
            reviews(5),
            lesson("l", 12, "cka"),
            lab("retry", 30),
            questions("q", 5, "cka"),
        ];
        let blocks = plan(45, Energy::Focused, Some("cka"), &pool, &[]);
        assert_eq!(
            kinds(&blocks),
            [Kind::Review, Kind::Lesson, Kind::Lab, Kind::Practice]
        );
        assert_eq!(blocks[2].minutes, 30);
        assert!(total(&blocks) <= 45);
        assert!(!kinds(&plan(45, Energy::Tired, None, &pool, &[])).contains(&Kind::Lab));
        assert!(!kinds(&plan(45, Energy::Focused, Some("aws"), &pool, &[])).contains(&Kind::Lab));
    }

    #[test]
    fn a_pomodoro_puts_retrieval_first_new_content_next_and_practice_last() {
        let pool = [
            reviews(12),
            lesson("l1", 14, "cka"),
            questions("q1", 20, "cka"),
        ];
        let blocks = plan(25, Energy::Normal, None, &pool, &[]);
        assert_eq!(kinds(&blocks), [Kind::Review, Kind::Lesson, Kind::Practice]);
        assert_eq!(total(&blocks), 25);
        let review = &blocks[0];
        assert_eq!(
            review.minutes, 10,
            "reviews take at most 40% of the session"
        );
        assert_eq!(review.units, Some(5), "two minutes a card");
        assert!(
            blocks[1].minutes <= 12,
            "the lesson keeps to half the session"
        );
    }

    #[test]
    fn ten_minutes_are_the_essentials() {
        let pool = [
            reviews(30),
            lesson("l1", 14, "cka"),
            questions("q1", 20, "cka"),
        ];
        let blocks = plan(10, Energy::Normal, None, &pool, &[]);
        assert_eq!(kinds(&blocks), [Kind::Review]);
        assert_eq!(blocks[0].units, Some(5));
        // Nothing due: the short session practises instead.
        let blocks = plan(10, Energy::Normal, None, &pool[1..], &[]);
        assert_eq!(kinds(&blocks), [Kind::Practice]);
        assert_eq!(blocks[0].units, Some(6));
        assert_eq!(total(&blocks), 9, "whole questions only");
    }

    #[test]
    fn a_long_focused_session_adds_the_laboratory_and_tired_learners_skip_it() {
        let pool = [
            reviews(6),
            lesson("l1", 20, "cka"),
            lab("lab1", 30),
            questions("q1", 40, "cka"),
        ];
        let focused = plan(90, Energy::Focused, None, &pool, &[]);
        assert_eq!(
            kinds(&focused),
            [Kind::Review, Kind::Lesson, Kind::Lab, Kind::Practice]
        );
        assert_eq!(focused[2].minutes, 30, "a laboratory runs whole");
        assert!(
            (89..=90).contains(&total(&focused)),
            "filled up to the last whole question"
        );
        let tired = plan(90, Energy::Tired, None, &pool, &[]);
        assert!(!kinds(&tired).contains(&Kind::Lab));
        let tired_short = plan(25, Energy::Tired, None, &pool, &[]);
        assert_eq!(
            kinds(&tired_short),
            [Kind::Review, Kind::Practice, Kind::Lesson]
        );
    }

    #[test]
    fn focus_keeps_one_track_and_swapping_takes_the_next_candidate() {
        let pool = [
            lesson("cka-lesson", 14, "cka"),
            lesson("aws-lesson", 14, "aws"),
            questions("cka-q", 20, "cka"),
            questions("aws-q", 20, "aws"),
        ];
        let blocks = plan(45, Energy::Normal, Some("aws"), &pool, &[]);
        assert_eq!(
            blocks.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(),
            ["aws-lesson", "aws-q"]
        );
        let swapped = plan(45, Energy::Normal, None, &pool, &["cka-lesson".into()]);
        assert_eq!(swapped[0].id, "aws-lesson");
        let none_left = plan(
            45,
            Energy::Normal,
            Some("aws"),
            &pool,
            &["aws-lesson".into()],
        );
        assert_eq!(
            kinds(&none_left),
            [Kind::Practice],
            "no other lesson: the block goes"
        );
    }

    #[test]
    fn short_work_leaves_the_rest_of_the_time_free() {
        let pool = [reviews(2), questions("q1", 3, "cka")];
        let blocks = plan(45, Energy::Normal, None, &pool, &[]);
        assert_eq!(blocks[0].minutes, 4);
        assert_eq!(blocks[1].units, Some(3));
        assert_eq!(total(&blocks), 9, "no padding beyond the work that exists");
        assert!(plan(25, Energy::Normal, None, &[], &[]).is_empty());
    }

    #[test]
    fn a_plan_travels_in_the_address_and_becomes_steps() {
        let blocks = vec![
            Block {
                id: "review".into(),
                kind: Kind::Review,
                minutes: 4,
                units: Some(2),
            },
            Block {
                id: "lesson:e1".into(),
                kind: Kind::Lesson,
                minutes: 12,
                units: None,
            },
            Block {
                id: "lab:s1@e1".into(),
                kind: Kind::Lab,
                minutes: 30,
                units: None,
            },
            Block {
                id: "practice:e1".into(),
                kind: Kind::Practice,
                minutes: 3,
                units: Some(2),
            },
            Block {
                id: "mistakes".into(),
                kind: Kind::Practice,
                minutes: 3,
                units: Some(2),
            },
        ];
        let text = encode(&blocks);
        assert_eq!(
            text,
            "r~review~4~2.l~lesson:e1~12~.b~lab:s1@e1~30~.p~practice:e1~3~2.p~mistakes~3~2"
        );
        assert_eq!(decode(&text).as_deref(), Some(blocks.as_slice()));
        assert_eq!(
            steps(&blocks),
            [
                Step::Review { ordinal: 0 },
                Step::Review { ordinal: 1 },
                Step::Lesson {
                    edition: "e1".into()
                },
                Step::Lab {
                    scenario: "s1".into(),
                    edition: "e1".into()
                },
                Step::Practice {
                    edition: "e1".into(),
                    ordinal: 0
                },
                Step::Practice {
                    edition: "e1".into(),
                    ordinal: 1
                },
                Step::Mistakes,
            ]
        );
        for bad in [
            "",
            "x~review~4~2",
            "r~rev iew~4~2",
            "r~review~4",
            "r~review~4~2~9",
            "r~review~400~2",
        ] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_laboratory_that_does_not_fit_is_left_out() {
        let pool = [
            reviews(20),
            lesson("l1", 30, "cka"),
            lab("lab1", 90),
            questions("q1", 40, "cka"),
        ];
        let blocks = plan(90, Energy::Focused, None, &pool, &[]);
        assert!(!kinds(&blocks).contains(&Kind::Lab));
        assert!((89..=90).contains(&total(&blocks)));
    }
}
