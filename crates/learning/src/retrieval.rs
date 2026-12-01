use std::{collections::HashSet, fmt};

const MAX_QUESTION_CHARS: usize = 512;
const MAX_PASSAGES: usize = 3;
const MAX_PASSAGE_CHARS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source<'a> {
    pub citation: &'a str,
    pub excerpt: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub citation: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Draft {
    InsufficientEvidence,
    Passages(Vec<Span>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifiedPassage<'a> {
    pub citation: &'a str,
    pub start: usize,
    pub end: usize,
    pub text: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassageError {
    InvalidQuestion,
    InvalidSource,
    MissingPassages,
    TooManyPassages,
    UnknownCitation,
    DuplicateSpan,
    OverlappingSpan,
    EmptyPassage,
    PassageTooLong,
    OutOfRangeSpan,
}

impl fmt::Display for PassageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidQuestion => "question must contain 1 to 512 characters",
            Self::InvalidSource => "passage source citations must be unique and nonempty",
            Self::MissingPassages => "an extractive answer must contain a passage",
            Self::TooManyPassages => "an extractive answer may contain at most three passages",
            Self::UnknownCitation => "passage citation does not identify a source",
            Self::DuplicateSpan => "passage span is duplicated",
            Self::OverlappingSpan => "passage spans overlap",
            Self::EmptyPassage => "passage span is empty",
            Self::PassageTooLong => "passage exceeds 500 characters",
            Self::OutOfRangeSpan => "passage span is outside its source",
        })
    }
}

impl std::error::Error for PassageError {}

pub fn validate_question(question: &str) -> Result<(), PassageError> {
    let characters = question.trim().chars().count();
    if (1..=MAX_QUESTION_CHARS).contains(&characters) && !question.contains('\0') {
        Ok(())
    } else {
        Err(PassageError::InvalidQuestion)
    }
}

pub fn select_passages(question: &str, sources: &[Source<'_>]) -> Result<Draft, PassageError> {
    validate_question(question)?;
    validate_sources(sources)?;
    let question_tokens = informative_tokens(question);
    if question_tokens.is_empty() {
        return Ok(Draft::InsufficientEvidence);
    }

    #[derive(Debug)]
    struct Candidate {
        coverage: usize,
        source: usize,
        start: usize,
        end: usize,
    }

    let mut candidates = Vec::new();
    for (source_index, source) in sources.iter().enumerate() {
        if source.excerpt.trim().is_empty() {
            continue;
        }
        let characters: Vec<char> = source.excerpt.chars().collect();
        for (start, end) in excerpt_segments(&characters) {
            let segment: String = characters[start..end].iter().collect();
            let segment_tokens = informative_tokens(&segment);
            let coverage = question_tokens.intersection(&segment_tokens).count();
            if coverage > 0 {
                candidates.push(Candidate {
                    coverage,
                    source: source_index,
                    start,
                    end,
                });
            }
        }
    }
    candidates.sort_by(|left, right| {
        right
            .coverage
            .cmp(&left.coverage)
            .then_with(|| left.source.cmp(&right.source))
            .then_with(|| left.start.cmp(&right.start))
    });
    if candidates.is_empty() {
        return Ok(Draft::InsufficientEvidence);
    }
    Ok(Draft::Passages(
        candidates
            .into_iter()
            .take(MAX_PASSAGES)
            .map(|candidate| Span {
                citation: sources[candidate.source].citation.to_owned(),
                start: candidate.start,
                end: candidate.end,
            })
            .collect(),
    ))
}

pub fn validate_passages<'a>(
    draft: &Draft,
    sources: &[Source<'a>],
) -> Result<Vec<VerifiedPassage<'a>>, PassageError> {
    let Draft::Passages(spans) = draft else {
        return Ok(Vec::new());
    };
    if spans.is_empty() {
        return Err(PassageError::MissingPassages);
    }
    if spans.len() > MAX_PASSAGES {
        return Err(PassageError::TooManyPassages);
    }
    validate_sources(sources)?;

    let mut seen = HashSet::new();
    let mut accepted: Vec<(&str, usize, usize)> = Vec::with_capacity(spans.len());
    let mut verified = Vec::with_capacity(spans.len());
    for span in spans {
        let source = sources
            .iter()
            .find(|source| source.citation == span.citation)
            .ok_or(PassageError::UnknownCitation)?;
        if span.start == span.end {
            return Err(PassageError::EmptyPassage);
        }
        let source_characters = source.excerpt.chars().count();
        if span.start > span.end || span.end > source_characters {
            return Err(PassageError::OutOfRangeSpan);
        }
        if span.end - span.start > MAX_PASSAGE_CHARS {
            return Err(PassageError::PassageTooLong);
        }
        if !seen.insert((span.citation.as_str(), span.start, span.end)) {
            return Err(PassageError::DuplicateSpan);
        }
        if accepted.iter().any(|(citation, start, end)| {
            *citation == span.citation && span.start < *end && *start < span.end
        }) {
            return Err(PassageError::OverlappingSpan);
        }
        let start_byte =
            scalar_byte_offset(source.excerpt, span.start).ok_or(PassageError::OutOfRangeSpan)?;
        let end_byte =
            scalar_byte_offset(source.excerpt, span.end).ok_or(PassageError::OutOfRangeSpan)?;
        let text = &source.excerpt[start_byte..end_byte];
        if text.trim().is_empty() {
            return Err(PassageError::EmptyPassage);
        }
        accepted.push((source.citation, span.start, span.end));
        verified.push(VerifiedPassage {
            citation: source.citation,
            start: span.start,
            end: span.end,
            text,
        });
    }
    Ok(verified)
}

fn validate_sources(sources: &[Source<'_>]) -> Result<(), PassageError> {
    let mut citations = HashSet::new();
    if sources
        .iter()
        .any(|source| source.citation.trim().is_empty() || !citations.insert(source.citation))
    {
        Err(PassageError::InvalidSource)
    } else {
        Ok(())
    }
}

fn informative_tokens(text: &str) -> HashSet<String> {
    let mut tokens = HashSet::new();
    let mut token = String::new();
    for character in text.chars().chain(std::iter::once(' ')) {
        if character.is_alphanumeric() {
            token.extend(character.to_lowercase());
        } else if !token.is_empty() {
            if !is_stop_word(&token) {
                tokens.insert(std::mem::take(&mut token));
            } else {
                token.clear();
            }
        }
    }
    tokens
}

fn is_stop_word(token: &str) -> bool {
    matches!(
        token,
        "a" | "ao"
            | "aos"
            | "as"
            | "como"
            | "com"
            | "da"
            | "das"
            | "de"
            | "do"
            | "dos"
            | "e"
            | "em"
            | "entre"
            | "é"
            | "na"
            | "nas"
            | "no"
            | "nos"
            | "o"
            | "os"
            | "ou"
            | "para"
            | "por"
            | "que"
            | "se"
            | "sem"
            | "um"
            | "uma"
            | "the"
            | "an"
            | "and"
            | "or"
            | "to"
            | "of"
            | "in"
            | "on"
            | "for"
            | "from"
            | "with"
            | "without"
            | "how"
            | "what"
            | "which"
            | "is"
            | "are"
            | "be"
            | "this"
            | "that"
    )
}

fn excerpt_segments(characters: &[char]) -> Vec<(usize, usize)> {
    let mut segments = Vec::new();
    let mut start = 0;
    for (index, character) in characters.iter().enumerate() {
        if matches!(character, '.' | '!' | '?' | '\n' | '\r') {
            push_bounded_segments(characters, start, index + 1, &mut segments);
            start = index + 1;
        }
    }
    push_bounded_segments(characters, start, characters.len(), &mut segments);
    segments
}

fn push_bounded_segments(
    characters: &[char],
    mut start: usize,
    mut end: usize,
    segments: &mut Vec<(usize, usize)>,
) {
    while start < end && characters[start].is_whitespace() {
        start += 1;
    }
    while end > start && characters[end - 1].is_whitespace() {
        end -= 1;
    }
    while end.saturating_sub(start) > MAX_PASSAGE_CHARS {
        let limit = start + MAX_PASSAGE_CHARS;
        let split = (start + 1..limit)
            .rev()
            .find(|index| characters[*index].is_whitespace())
            .unwrap_or(limit);
        let mut bounded_end = split;
        while bounded_end > start && characters[bounded_end - 1].is_whitespace() {
            bounded_end -= 1;
        }
        if bounded_end > start {
            segments.push((start, bounded_end));
        }
        start = split;
        while start < end && characters[start].is_whitespace() {
            start += 1;
        }
    }
    if end > start {
        segments.push((start, end));
    }
}

fn scalar_byte_offset(text: &str, offset: usize) -> Option<usize> {
    if offset == text.chars().count() {
        Some(text.len())
    } else {
        text.char_indices().nth(offset).map(|(byte, _)| byte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_limits_use_trimmed_unicode_characters() {
        assert_eq!(
            validate_question(" \n\t "),
            Err(PassageError::InvalidQuestion)
        );
        assert_eq!(validate_question(&format!(" {} ", "á".repeat(512))), Ok(()));
        assert_eq!(
            validate_question("before\0after"),
            Err(PassageError::InvalidQuestion)
        );
        assert_eq!(
            validate_question(&"á".repeat(513)),
            Err(PassageError::InvalidQuestion)
        );
    }

    #[test]
    fn selection_is_extractive_case_insensitive_and_stably_ranked() {
        let sources = [
            Source {
                citation: "S1",
                excerpt: "Compare o CHECKSUM com uma referência confiável.",
            },
            Source {
                citation: "S2",
                excerpt: "O digest identifica o conteúdo esperado.",
            },
            Source {
                citation: "S3",
                excerpt: "Checksum e digest devem ser registrados antes da instalação.",
            },
            Source {
                citation: "S4",
                excerpt: "Este trecho não trata do assunto.",
            },
        ];
        let draft =
            select_passages("Como comparar checksum confiável e digest?", &sources).unwrap();
        let Draft::Passages(spans) = &draft else {
            panic!("substantive matches should produce passages");
        };
        assert_eq!(
            spans
                .iter()
                .map(|span| span.citation.as_str())
                .collect::<Vec<_>>(),
            ["S1", "S3", "S2"]
        );
        let verified = validate_passages(&draft, &sources).unwrap();
        assert_eq!(verified[0].text, sources[0].excerpt);
        assert!(
            verified
                .iter()
                .all(|passage| passage.text.chars().count() <= 500)
        );
    }

    #[test]
    fn whole_word_matching_abstains_without_informative_evidence() {
        let sources = [Source {
            citation: "S1",
            excerpt: "Um podcast explica redes.",
        }];
        assert_eq!(
            select_passages("pod", &sources),
            Ok(Draft::InsufficientEvidence)
        );
        assert_eq!(
            select_passages("como e para", &sources),
            Ok(Draft::InsufficientEvidence)
        );
    }

    #[test]
    fn unicode_offsets_recover_the_exact_selected_segment() {
        let excerpt =
            "Introdução sem relação. Verifique o CHECKSUM confiável antes de instalar. Fim.";
        let sources = [Source {
            citation: "S1",
            excerpt,
        }];
        let draft = select_passages("checksum confiável", &sources).unwrap();
        let verified = validate_passages(&draft, &sources).unwrap();
        assert_eq!(verified.len(), 1);
        assert_eq!(
            verified[0].text,
            "Verifique o CHECKSUM confiável antes de instalar."
        );
        assert_eq!(
            verified[0].start,
            excerpt
                .chars()
                .position(|character| character == 'V')
                .unwrap()
        );
    }

    #[test]
    fn long_matching_segments_are_split_into_bounded_extracts() {
        let excerpt = format!("{} checksum final.", "contexto ".repeat(80));
        let sources = [Source {
            citation: "S1",
            excerpt: &excerpt,
        }];
        let draft = select_passages("checksum", &sources).unwrap();
        let verified = validate_passages(&draft, &sources).unwrap();
        assert_eq!(verified.len(), 1);
        assert!(verified[0].text.contains("checksum"));
        assert!(verified[0].text.chars().count() <= 500);
    }

    #[test]
    fn validator_accepts_abstention_and_rejects_bad_bounds() {
        let sources = [Source {
            citation: "S1",
            excerpt: "ábc def",
        }];
        assert!(
            validate_passages(&Draft::InsufficientEvidence, &sources)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            validate_passages(&Draft::Passages(vec![]), &sources),
            Err(PassageError::MissingPassages)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(vec![Span {
                    citation: "missing".into(),
                    start: 0,
                    end: 1
                }]),
                &sources,
            ),
            Err(PassageError::UnknownCitation)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(vec![Span {
                    citation: "S1".into(),
                    start: 2,
                    end: 2
                }]),
                &sources,
            ),
            Err(PassageError::EmptyPassage)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(vec![Span {
                    citation: "S1".into(),
                    start: 3,
                    end: 4
                }]),
                &sources,
            ),
            Err(PassageError::EmptyPassage)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(vec![Span {
                    citation: "S1".into(),
                    start: 0,
                    end: 99
                }]),
                &sources,
            ),
            Err(PassageError::OutOfRangeSpan)
        );
    }

    #[test]
    fn validator_rejects_duplicate_overlap_overlong_and_excess() {
        let excerpt = "x".repeat(600);
        let sources = [Source {
            citation: "S1",
            excerpt: &excerpt,
        }];
        let span = Span {
            citation: "S1".into(),
            start: 0,
            end: 10,
        };
        assert_eq!(
            validate_passages(&Draft::Passages(vec![span.clone(), span.clone()]), &sources),
            Err(PassageError::DuplicateSpan)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(vec![
                    span,
                    Span {
                        citation: "S1".into(),
                        start: 5,
                        end: 12
                    }
                ]),
                &sources,
            ),
            Err(PassageError::OverlappingSpan)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(vec![Span {
                    citation: "S1".into(),
                    start: 0,
                    end: 501
                }]),
                &sources,
            ),
            Err(PassageError::PassageTooLong)
        );
        assert_eq!(
            validate_passages(
                &Draft::Passages(
                    (0..4)
                        .map(|start| Span {
                            citation: "S1".into(),
                            start,
                            end: start + 1,
                        })
                        .collect()
                ),
                &sources,
            ),
            Err(PassageError::TooManyPassages)
        );
    }
}
