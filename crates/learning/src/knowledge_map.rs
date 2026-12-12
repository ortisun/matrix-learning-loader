//! The knowledge map (the design's "Mapa do conhecimento"): each curriculum
//! objective of a track as a topic, with how much of it the learner has
//! mastered and how well its flashcards are remembered on a chosen day.
//!
//! Mastery and recall are separate signals. Mastery is how many of the
//! topic's questions the learner last answered correctly. Recall is the
//! scheduler's predicted probability of remembering the topic's cards, so a
//! topic can be mastered and still be fading from memory.
//!
//! The caller measures both signals. This module only classifies them and
//! picks the topics to study next.

/// Predicted recall at or above which a memory is firm. It matches the
/// scheduler's default desired retention.
pub const FIRM: f32 = 0.9;

/// Predicted recall at or above which a memory is cooling rather than
/// fading.
pub const COOLING: f32 = 0.8;

/// Mastery, in percent, at which a topic no longer needs its lesson again.
pub const MASTERED: u8 = 70;

/// How well the cards of a topic are remembered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    Firm,
    Cooling,
    Fading,
    /// No card of the topic has been reviewed yet.
    Unknown,
}

impl Memory {
    pub fn of(recall: Option<f32>) -> Self {
        match recall {
            None => Self::Unknown,
            Some(recall) if recall >= FIRM => Self::Firm,
            Some(recall) if recall >= COOLING => Self::Cooling,
            Some(_) => Self::Fading,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Firm => "firm",
            Self::Cooling => "cooling",
            Self::Fading => "fading",
            Self::Unknown => "unknown",
        }
    }

    /// Below the firm threshold: a review now saves relearning later.
    pub fn needs_review(self) -> bool {
        matches!(self, Self::Cooling | Self::Fading)
    }
}

/// The day on which recall is predicted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Horizon {
    Today,
    Week,
    /// The exam date of the track.
    Exam,
}

impl Horizon {
    pub const ALL: [Self; 3] = [Self::Today, Self::Week, Self::Exam];

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "today" => Some(Self::Today),
            "week" => Some(Self::Week),
            "exam" => Some(Self::Exam),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Week => "week",
            Self::Exam => "exam",
        }
    }

    /// Days from now, or `None` for the exam when the track has no future
    /// exam date.
    pub fn days(self, days_to_exam: Option<i64>) -> Option<u32> {
        match self {
            Self::Today => Some(0),
            Self::Week => Some(7),
            Self::Exam => days_to_exam
                .filter(|days| *days >= 0)
                .and_then(|days| u32::try_from(days).ok()),
        }
    }
}

/// Mastery in percent: the share of the topic's questions whose latest
/// answer was correct. An unanswered question counts as not mastered, so
/// answering two of forty questions correctly is 5%, not 100%.
pub fn mastery(correct: u32, questions: u32) -> Option<u8> {
    if questions == 0 {
        return None;
    }
    let correct = correct.min(questions);
    Some(((correct * 100 + questions / 2) / questions) as u8)
}

/// What the map knows about one topic when choosing what to study next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    pub id: String,
    /// Mastery in percent, when the topic has questions.
    pub mastery: Option<u8>,
    pub memory: Memory,
    /// The learner has done something in the topic: a lesson, an answer or
    /// a reviewed card.
    pub started: bool,
    /// Topics that must be mastered first.
    pub requires: Vec<String>,
}

impl Topic {
    fn mastered(&self) -> bool {
        self.mastery.is_some_and(|mastery| mastery >= MASTERED)
    }
}

/// How many topics the suggested path shows.
pub const PATH_LENGTH: usize = 3;

/// Up to [`PATH_LENGTH`] topics to study next, in order. Fading memories
/// come first because they cost least to recover now. Cooling memories come
/// next, then started topics that are not mastered yet, weakest first. The
/// rest of the path is new topics in curriculum order whose prerequisites
/// are all mastered.
pub fn suggested_path(topics: &[Topic]) -> Vec<String> {
    let rank = |memory: Memory| match memory {
        Memory::Fading => 0,
        Memory::Cooling => 1,
        _ => 2,
    };
    let mut started: Vec<&Topic> = topics
        .iter()
        .filter(|topic| topic.started && (topic.memory.needs_review() || !topic.mastered()))
        .collect();
    started.sort_by_key(|topic| (rank(topic.memory), topic.mastery.unwrap_or(0)));
    let mastered = |id: &String| {
        topics
            .iter()
            .any(|topic| &topic.id == id && topic.mastered())
    };
    let fresh = topics
        .iter()
        .filter(|topic| !topic.started && topic.requires.iter().all(mastered));
    started
        .into_iter()
        .chain(fresh)
        .take(PATH_LENGTH)
        .map(|topic| topic.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn topic(id: &str, mastery: Option<u8>, memory: Memory, started: bool) -> Topic {
        Topic {
            id: id.into(),
            mastery,
            memory,
            started,
            requires: Vec::new(),
        }
    }

    #[test]
    fn memory_follows_the_retention_thresholds() {
        assert_eq!(Memory::of(None), Memory::Unknown);
        assert_eq!(Memory::of(Some(0.95)), Memory::Firm);
        assert_eq!(Memory::of(Some(0.9)), Memory::Firm);
        assert_eq!(Memory::of(Some(0.85)), Memory::Cooling);
        assert_eq!(Memory::of(Some(0.8)), Memory::Cooling);
        assert_eq!(Memory::of(Some(0.5)), Memory::Fading);
        assert!(Memory::Fading.needs_review());
        assert!(!Memory::Firm.needs_review());
        assert!(!Memory::Unknown.needs_review());
    }

    #[test]
    fn the_exam_horizon_needs_a_future_exam_date() {
        assert_eq!(Horizon::Today.days(None), Some(0));
        assert_eq!(Horizon::Week.days(None), Some(7));
        assert_eq!(Horizon::Exam.days(Some(23)), Some(23));
        assert_eq!(Horizon::Exam.days(None), None);
        assert_eq!(Horizon::Exam.days(Some(-2)), None);
        for horizon in Horizon::ALL {
            assert_eq!(Horizon::parse(horizon.as_str()), Some(horizon));
        }
        assert_eq!(Horizon::parse("month"), None);
    }

    #[test]
    fn unanswered_questions_count_against_mastery() {
        assert_eq!(mastery(0, 0), None);
        assert_eq!(mastery(2, 40), Some(5));
        assert_eq!(mastery(31, 40), Some(78));
        assert_eq!(mastery(40, 40), Some(100));
        assert_eq!(mastery(50, 40), Some(100), "never above 100%");
    }

    #[test]
    fn the_path_recovers_fading_memories_before_new_topics() {
        let topics = [
            topic("pods", Some(95), Memory::Firm, true),
            topic("services", Some(88), Memory::Cooling, true),
            topic("netpol", Some(62), Memory::Fading, true),
            topic("probes", Some(40), Memory::Unknown, true),
            topic("gateway", None, Memory::Unknown, false),
        ];
        assert_eq!(suggested_path(&topics), ["netpol", "services", "probes"]);
    }

    #[test]
    fn new_topics_wait_for_their_prerequisites() {
        let mut gateway = topic("gateway", None, Memory::Unknown, false);
        gateway.requires = vec!["ingress".into()];
        let topics = [
            topic("ingress", Some(40), Memory::Firm, true),
            gateway,
            topic("dns", None, Memory::Unknown, false),
        ];
        assert_eq!(suggested_path(&topics), ["ingress", "dns"]);
    }

    #[test]
    fn a_mastered_firm_track_suggests_only_new_topics() {
        let topics = [
            topic("pods", Some(95), Memory::Firm, true),
            topic("deployments", Some(90), Memory::Unknown, true),
        ];
        assert!(suggested_path(&topics).is_empty());
    }
}
