//! The teaching coach (ADR 0022): deterministic rules that turn the learner's
//! own evidence into suggested adjustments and a descriptive learning
//! profile. The rules never guess: each insight and fact needs a minimum
//! amount of evidence and a clear gap.

use serde::{Deserialize, Serialize};

/// Wrong answers on one topic within the evidence window that make the coach
/// suggest remedial practice.
pub const MIN_TOPIC_MISTAKES: u32 = 3;
/// The evidence window for mistakes, in days.
pub const MISTAKE_WINDOW_DAYS: u32 = 14;
/// Reviews needed in each band before two bands are compared.
pub const MIN_BAND_REVIEWS: u32 = 20;
/// The gap, in basis points, that makes a difference between bands worth
/// telling the learner.
pub const MIN_GAP_BPS: u32 = 1_000;
/// Reviews after this many minutes of a session count as late.
pub const LATE_SESSION_MINUTES: u32 = 40;
/// At most this many suggestions at once.
pub const MAX_INSIGHTS: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicMistakes {
    pub program: String,
    pub version: String,
    pub objective: String,
    pub title: String,
    pub wrong: u32,
    /// Approved practice items on the topic in the learner's language.
    pub items: u32,
    /// The lesson edition on the topic, when one is published.
    pub lesson: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Remedy {
    /// Build a question notebook on the topic.
    Notebook,
    /// Reread the lesson on the topic.
    Lesson { edition: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Insight {
    /// Stable identity of the suggestion, so a decision about it persists.
    pub key: String,
    pub topic: TopicMistakes,
    pub remedy: Remedy,
}

pub fn insight_key(topic: &TopicMistakes) -> String {
    format!(
        "repeated-mistakes:{}:{}:{}",
        topic.program, topic.version, topic.objective
    )
}

/// Topics with repeated recent mistakes, most mistakes first, each with the
/// remedy the platform can offer: a notebook when practice items exist,
/// otherwise the lesson.
pub fn topic_insights(topics: Vec<TopicMistakes>) -> Vec<Insight> {
    let mut insights = topics
        .into_iter()
        .filter(|topic| topic.wrong >= MIN_TOPIC_MISTAKES)
        .filter_map(|topic| {
            let remedy = if topic.items > 0 {
                Remedy::Notebook
            } else {
                Remedy::Lesson {
                    edition: topic.lesson.clone()?,
                }
            };
            Some(Insight {
                key: insight_key(&topic),
                topic,
                remedy,
            })
        })
        .collect::<Vec<_>>();
    insights.sort_by(|left, right| {
        right
            .topic
            .wrong
            .cmp(&left.topic.wrong)
            .then_with(|| left.key.cmp(&right.key))
    });
    insights.truncate(MAX_INSIGHTS);
    insights
}

/// Reviews and how many of them were recalled (any rating above Again).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Band {
    pub reviews: u32,
    pub recalled: u32,
}

impl Band {
    pub fn rate_bps(self) -> Option<u32> {
        (self.reviews > 0).then(|| self.recalled.min(self.reviews) * 10_000 / self.reviews)
    }

    fn sufficient(self) -> Option<u32> {
        (self.reviews >= MIN_BAND_REVIEWS)
            .then(|| self.rate_bps())
            .flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Fact {
    /// Recall drops late in long sessions.
    ShorterSessions {
        minutes: u32,
        early_bps: u32,
        late_bps: u32,
    },
    /// The two-hour window of the day with the best recall.
    BestHours {
        from: u8,
        to: u8,
        window_bps: u32,
        overall_bps: u32,
    },
    /// Image cards are recalled better than text cards.
    LearnsWithImages { image_bps: u32, text_bps: u32 },
}

impl Fact {
    /// Stable identity, so the learner can hide a fact.
    pub fn key(&self) -> &'static str {
        match self {
            Self::ShorterSessions { .. } => "session-length",
            Self::BestHours { .. } => "best-hours",
            Self::LearnsWithImages { .. } => "images",
        }
    }
}

pub fn session_fact(early: Band, late: Band) -> Option<Fact> {
    let (early_bps, late_bps) = (early.sufficient()?, late.sufficient()?);
    (early_bps >= late_bps + MIN_GAP_BPS).then_some(Fact::ShorterSessions {
        minutes: LATE_SESSION_MINUTES,
        early_bps,
        late_bps,
    })
}

/// `windows` holds the recall of each two-hour window, keyed by its first
/// local hour (0, 2, … 22). The best window must beat the overall rate by
/// the minimum gap.
pub fn hours_fact(windows: &[(u8, Band)]) -> Option<Fact> {
    let overall = windows
        .iter()
        .fold(Band::default(), |total, (_, band)| Band {
            reviews: total.reviews + band.reviews,
            recalled: total.recalled + band.recalled,
        });
    let overall_bps = overall.rate_bps()?;
    let (from, window_bps) = windows
        .iter()
        .filter(|(hour, _)| *hour < 24 && hour % 2 == 0)
        .filter_map(|(hour, band)| band.sufficient().map(|bps| (*hour, bps)))
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))?;
    (window_bps >= overall_bps + MIN_GAP_BPS / 2).then_some(Fact::BestHours {
        from,
        to: (from + 2) % 24,
        window_bps,
        overall_bps,
    })
}

pub fn images_fact(image: Band, text: Band) -> Option<Fact> {
    let (image_bps, text_bps) = (image.sufficient()?, text.sufficient()?);
    (image_bps >= text_bps + MIN_GAP_BPS).then_some(Fact::LearnsWithImages {
        image_bps,
        text_bps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn topic(objective: &str, wrong: u32, items: u32, lesson: Option<&str>) -> TopicMistakes {
        TopicMistakes {
            program: "cka".into(),
            version: "1.37".into(),
            objective: objective.into(),
            title: objective.into(),
            wrong,
            items,
            lesson: lesson.map(str::to_owned),
        }
    }

    #[test]
    fn repeated_mistakes_suggest_a_notebook_or_the_lesson() {
        let insights = topic_insights(vec![
            topic("few", 2, 5, Some("e0")),
            topic("practice", 3, 4, Some("e1")),
            topic("reading", 5, 0, Some("e2")),
            topic("nothing", 6, 0, None),
        ]);
        assert_eq!(insights.len(), 2);
        assert_eq!(insights[0].topic.objective, "reading");
        assert_eq!(
            insights[0].remedy,
            Remedy::Lesson {
                edition: "e2".into()
            }
        );
        assert_eq!(insights[1].remedy, Remedy::Notebook);
        assert_eq!(insights[1].key, "repeated-mistakes:cka:1.37:practice");
    }

    #[test]
    fn suggestions_are_capped_and_ordered() {
        let insights = topic_insights(
            (1..=5)
                .map(|n| topic(&format!("t{n}"), 3 + n, 1, None))
                .collect(),
        );
        assert_eq!(insights.len(), MAX_INSIGHTS);
        assert_eq!(insights[0].topic.objective, "t5");
    }

    #[test]
    fn late_session_drop_needs_evidence_and_a_gap() {
        let early = Band {
            reviews: 60,
            recalled: 54,
        };
        let late = Band {
            reviews: 25,
            recalled: 18,
        };
        assert_eq!(
            session_fact(early, late),
            Some(Fact::ShorterSessions {
                minutes: 40,
                early_bps: 9_000,
                late_bps: 7_200
            })
        );
        let close = Band {
            reviews: 25,
            recalled: 21,
        };
        assert_eq!(session_fact(early, close), None, "84% is within 10 points");
        let thin = Band {
            reviews: 19,
            recalled: 5,
        };
        assert_eq!(session_fact(early, thin), None, "too few late reviews");
    }

    #[test]
    fn best_hours_must_beat_the_overall_rate() {
        let windows = [
            (
                6,
                Band {
                    reviews: 40,
                    recalled: 38,
                },
            ),
            (
                20,
                Band {
                    reviews: 60,
                    recalled: 42,
                },
            ),
            (
                14,
                Band {
                    reviews: 5,
                    recalled: 5,
                },
            ),
        ];
        assert_eq!(
            hours_fact(&windows),
            Some(Fact::BestHours {
                from: 6,
                to: 8,
                window_bps: 9_500,
                overall_bps: 8_095
            })
        );
        let flat = [
            (
                6,
                Band {
                    reviews: 40,
                    recalled: 32,
                },
            ),
            (
                20,
                Band {
                    reviews: 40,
                    recalled: 31,
                },
            ),
        ];
        assert_eq!(hours_fact(&flat), None);
        assert_eq!(hours_fact(&[]), None);
    }

    #[test]
    fn image_cards_are_compared_with_text_cards() {
        let image = Band {
            reviews: 30,
            recalled: 28,
        };
        let text = Band {
            reviews: 80,
            recalled: 64,
        };
        assert_eq!(
            images_fact(image, text),
            Some(Fact::LearnsWithImages {
                image_bps: 9_333,
                text_bps: 8_000
            })
        );
        assert_eq!(images_fact(text, image), None);
        assert_eq!(
            Fact::LearnsWithImages {
                image_bps: 0,
                text_bps: 0
            }
            .key(),
            "images"
        );
    }
}
