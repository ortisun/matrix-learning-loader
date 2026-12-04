//! The speaking coach (ADR 0026): deterministic measures of a transcribed
//! talk from per-word timestamps — pace overall and over time, filler words,
//! long pauses — and the suggestions they justify. The transcription model
//! only supplies the words and their times.

use serde::{Deserialize, Serialize};

/// A comfortable pace for explaining technical content to an audience.
pub const PACE_RANGE: (u32, u32) = (120, 160);
/// A silence between words at least this long counts as a pause.
pub const PAUSE_SECONDS: f32 = 1.0;
/// Pauses longer than this usually lose the audience.
pub const LONG_PAUSE_SECONDS: f32 = 3.0;
/// Pace is also measured over windows of this length.
pub const WINDOW_SECONDS: f32 = 30.0;
/// More filler words per minute than this is worth working on.
pub const FILLERS_PER_MINUTE: f32 = 3.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub word: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillerCount {
    pub filler: String,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Suggestion {
    SlowDown,
    SpeedUp,
    FewerFillers,
    ShorterPauses,
    SteadierPace,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub duration_seconds: f32,
    pub words: u32,
    pub words_per_minute: u32,
    /// Words per minute in each window, in order.
    pub windows: Vec<u32>,
    pub fillers: Vec<FillerCount>,
    pub fillers_per_minute: f32,
    pub pauses: u32,
    pub long_pauses: u32,
    pub longest_pause_seconds: f32,
    pub suggestions: Vec<Suggestion>,
}

/// Fillers per language, single words and two-word phrases, lowercase.
fn fillers(locale: &str) -> &'static [&'static str] {
    match locale {
        "pt-BR" => &[
            "né", "tipo", "então", "aí", "assim", "ahn", "hum", "éé", "tá", "sabe",
        ],
        _ => &[
            "um",
            "uh",
            "erm",
            "like",
            "basically",
            "actually",
            "literally",
            "you know",
            "i mean",
        ],
    }
}

fn normalize(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

pub fn analyze(locale: &str, words: &[Word], duration_seconds: f32) -> Analysis {
    let tokens = words
        .iter()
        .map(|word| normalize(&word.word))
        .collect::<Vec<_>>();
    let mut counts: Vec<FillerCount> = Vec::new();
    for filler in fillers(locale) {
        let parts = filler.split(' ').collect::<Vec<_>>();
        let count = tokens
            .windows(parts.len())
            .filter(|window| window.iter().zip(&parts).all(|(token, part)| token == part))
            .count() as u32;
        if count > 0 {
            counts.push(FillerCount {
                filler: (*filler).to_owned(),
                count,
            });
        }
    }
    counts.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then(left.filler.cmp(&right.filler))
    });
    let duration = duration_seconds
        .max(words.last().map_or(0.0, |word| word.end))
        .max(0.0);
    let minutes = duration / 60.0;
    let total_fillers: u32 = counts.iter().map(|filler| filler.count).sum();
    let words_per_minute = if minutes > 0.0 {
        (words.len() as f32 / minutes).round() as u32
    } else {
        0
    };
    let window_count = (duration / WINDOW_SECONDS).ceil().max(1.0) as usize;
    let mut window_words = vec![0_u32; window_count];
    for word in words {
        let index = ((word.start.max(0.0) / WINDOW_SECONDS) as usize).min(window_count - 1);
        window_words[index] += 1;
    }
    let windows = window_words
        .iter()
        .enumerate()
        .map(|(index, count)| {
            let length = (duration - index as f32 * WINDOW_SECONDS).clamp(1.0, WINDOW_SECONDS);
            (*count as f32 * 60.0 / length).round() as u32
        })
        .collect::<Vec<_>>();
    let gaps = words
        .windows(2)
        .map(|pair| (pair[1].start - pair[0].end).max(0.0))
        .filter(|gap| *gap >= PAUSE_SECONDS)
        .collect::<Vec<_>>();
    let longest = gaps.iter().copied().fold(0.0_f32, f32::max);
    let long_pauses = gaps
        .iter()
        .filter(|gap| **gap >= LONG_PAUSE_SECONDS)
        .count() as u32;
    let fillers_per_minute = if minutes > 0.0 {
        total_fillers as f32 / minutes
    } else {
        0.0
    };
    let mut suggestions = Vec::new();
    if words.len() >= 20 {
        if words_per_minute > PACE_RANGE.1 {
            suggestions.push(Suggestion::SlowDown);
        } else if words_per_minute < PACE_RANGE.0 {
            suggestions.push(Suggestion::SpeedUp);
        }
        let full = &windows[..windows.len().saturating_sub(1).max(1).min(windows.len())];
        if full.len() >= 2 {
            let (low, high) = full.iter().fold((u32::MAX, 0), |(low, high), pace| {
                (low.min(*pace), high.max(*pace))
            });
            if high.saturating_sub(low) > 50 {
                suggestions.push(Suggestion::SteadierPace);
            }
        }
        if fillers_per_minute > FILLERS_PER_MINUTE {
            suggestions.push(Suggestion::FewerFillers);
        }
        if long_pauses > 0 {
            suggestions.push(Suggestion::ShorterPauses);
        }
    }
    Analysis {
        duration_seconds: duration,
        words: words.len() as u32,
        words_per_minute,
        windows,
        fillers: counts,
        fillers_per_minute,
        pauses: gaps.len() as u32,
        long_pauses,
        longest_pause_seconds: longest,
        suggestions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` spoken one word every `step` seconds, starting at `start`.
    fn speak(text: &str, start: f32, step: f32) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(index, word)| Word {
                word: word.to_owned(),
                start: start + index as f32 * step,
                end: start + index as f32 * step + step * 0.8,
            })
            .collect()
    }

    #[test]
    fn pace_fillers_and_pauses_are_measured() {
        // 60 words in 20 s (180 wpm), a 4 s silence, then 20 words in 10 s.
        let mut words = speak(&"então o pod né recebe tráfego ".repeat(10), 0.0, 1.0 / 3.0);
        let resume = words.last().unwrap().end + 4.0;
        words.extend(speak(
            &"tipo a política seleciona o pod ".repeat(3),
            resume,
            0.5,
        ));
        let analysis = analyze("pt-BR", &words, 0.0);
        assert_eq!(analysis.words, 78);
        assert!(analysis.words_per_minute > 120);
        assert_eq!(analysis.pauses, 1);
        assert_eq!(analysis.long_pauses, 1);
        assert!((analysis.longest_pause_seconds - 4.0).abs() < 0.1);
        assert_eq!(
            analysis.fillers[0],
            FillerCount {
                filler: "então".into(),
                count: 10
            }
        );
        assert!(
            analysis
                .fillers
                .iter()
                .any(|filler| filler.filler == "tipo" && filler.count == 3)
        );
        assert!(analysis.suggestions.contains(&Suggestion::FewerFillers));
        assert!(analysis.suggestions.contains(&Suggestion::ShorterPauses));
    }

    #[test]
    fn pace_outside_the_range_is_flagged() {
        let fast = analyze("en-US", &speak(&"word ".repeat(100), 0.0, 0.3), 0.0);
        assert!(fast.words_per_minute > 160);
        assert_eq!(fast.suggestions, vec![Suggestion::SlowDown]);
        let slow = analyze("en-US", &speak(&"word ".repeat(40), 0.0, 0.8), 0.0);
        assert!(slow.words_per_minute < 120);
        assert_eq!(slow.suggestions[0], Suggestion::SpeedUp);
        let steady = analyze("en-US", &speak(&"word ".repeat(70), 0.0, 0.43), 0.0);
        assert!(steady.suggestions.is_empty(), "{steady:?}");
    }

    #[test]
    fn english_phrases_count_as_fillers() {
        let words = speak("so you know the pod you know restarts like twice", 0.0, 0.4);
        let analysis = analyze("en-US", &words, 0.0);
        assert!(analysis.fillers.contains(&FillerCount {
            filler: "you know".into(),
            count: 2
        }));
        assert!(analysis.fillers.contains(&FillerCount {
            filler: "like".into(),
            count: 1
        }));
        assert!(analysis.suggestions.is_empty(), "too few words to advise");
    }

    #[test]
    fn an_empty_transcript_is_harmless() {
        let analysis = analyze("pt-BR", &[], 0.0);
        assert_eq!(
            (analysis.words, analysis.words_per_minute, analysis.pauses),
            (0, 0, 0)
        );
        assert_eq!(analysis.windows, vec![0]);
    }
}
