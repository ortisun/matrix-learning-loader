//! Deterministic cloze suggestions derived from an already verified citation quote.
//!
//! This policy only proposes an editable draft; saving and any alternate cue that
//! combines a claim with its quote remain the caller's responsibility. The
//! deletion is deliberately small and lexical so the answer is always an exact
//! slice of the quote rather than generated text.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub const POLICY: &str = "citation-cloze/1";

const MASK: &str = "[…]";
const MAX_QUOTE_CHARS: usize = 200;
const MIN_CUE_TERMS: usize = 2;
const MAX_ANSWER_TERMS: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClozeDraft {
    pub question: String,
    pub answer: String,
}

/// Suggests a small, unambiguous deletion at the lexical end of `quote`.
///
/// One final term is preferred to retain the strongest cue. When that term is
/// already visible earlier in the quote, a two-term suffix is tried. Returning
/// `None` tells the caller to offer its alternate cue rather than present an
/// ambiguous or low-information cloze.
pub fn suggest_cloze(quote: &str) -> Option<ClozeDraft> {
    if quote.chars().count() > MAX_QUOTE_CHARS
        || quote
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return None;
    }

    let terms = lexical_terms(quote);
    if terms.len() < MIN_CUE_TERMS + 1 {
        return None;
    }

    for answer_terms in 1..=MAX_ANSWER_TERMS {
        if terms.len() < MIN_CUE_TERMS + answer_terms {
            break;
        }
        let first_answer = terms.len() - answer_terms;
        let start = terms[first_answer].start;
        let end = terms.last()?.end;
        let answer = &quote[start..end];
        let prefix = &quote[..start];
        let suffix = &quote[end..];
        if visible_contains(prefix, suffix, answer) {
            continue;
        }

        return Some(ClozeDraft {
            question: [prefix, MASK, suffix].concat(),
            answer: answer.to_owned(),
        });
    }

    None
}

#[derive(Clone, Copy)]
struct Term {
    start: usize,
    end: usize,
}

fn lexical_terms(text: &str) -> Vec<Term> {
    let mut terms = Vec::new();
    let mut run_start = None;

    for (offset, character) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        if is_term_character(character) {
            run_start.get_or_insert(offset);
        } else if let Some(start) = run_start.take()
            && let Some(term) = trim_term(text, start, offset)
        {
            terms.push(term);
        }
    }

    terms
}

fn trim_term(text: &str, run_start: usize, run_end: usize) -> Option<Term> {
    let run = &text[run_start..run_end];
    let (first_core, _) = run.char_indices().find(|(_, ch)| ch.is_alphanumeric())?;
    let (last_core, last_character) = run.char_indices().rfind(|(_, ch)| ch.is_alphanumeric())?;

    // Leading ASCII hyphens are retained for command flags. Other surrounding
    // punctuation is a cue and therefore stays visible in the question.
    let prefix = &run[..first_core];
    let start = if !prefix.is_empty() && prefix.bytes().all(|byte| byte == b'-') {
        run_start
    } else {
        run_start + first_core
    };
    let core_end = last_core + last_character.len_utf8();
    // Accents belong to the preceding letter. A technical suffix such as C++
    // or C# also stays inside the answer while sentence punctuation stays out.
    let suffix_length = run[core_end..]
        .chars()
        .take_while(|&character| is_combining_mark(character) || matches!(character, '+' | '#'))
        .map(char::len_utf8)
        .sum::<usize>();
    Some(Term {
        start,
        end: run_start + core_end + suffix_length,
    })
}

fn is_term_character(character: char) -> bool {
    character.is_alphanumeric()
        || is_combining_mark(character)
        || matches!(
            character,
            '_' | '-' | '\'' | '’' | '.' | '/' | ':' | '=' | '+' | '#' | '@' | '\\'
        )
}

fn visible_contains(prefix: &str, suffix: &str, answer: &str) -> bool {
    let comparable = |text: &str| {
        text.chars()
            .flat_map(char::to_lowercase)
            .nfc()
            .collect::<String>()
    };
    let answer = comparable(answer);
    comparable(prefix).contains(&answer) || comparable(suffix).contains(&answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_versioned_policy() {
        assert_eq!(POLICY, "citation-cloze/1");
    }

    #[test]
    fn masks_the_shortest_unambiguous_suffix_and_keeps_exact_punctuation() {
        assert_eq!(
            suggest_cloze("A mediana é o valor central."),
            Some(ClozeDraft {
                question: "A mediana é o valor […].".to_owned(),
                answer: "central".to_owned(),
            })
        );
    }

    #[test]
    fn expands_the_suffix_when_the_final_term_is_already_visible() {
        assert_eq!(
            suggest_cloze("Delta follows alpha delta."),
            Some(ClozeDraft {
                question: "Delta follows […].".to_owned(),
                answer: "alpha delta".to_owned(),
            })
        );
    }

    #[test]
    fn treats_canonically_equivalent_visible_answers_as_repeats() {
        let result = suggest_cloze("O café seguro pede Cafe\u{301}.").unwrap();
        assert_eq!(result.question, "O café seguro […].");
        assert_eq!(result.answer, "pede Cafe\u{301}");
    }

    #[test]
    fn rejects_a_suffix_that_would_still_be_visible() {
        assert_eq!(suggest_cloze("A pod references a pod."), None);
    }

    #[test]
    fn preserves_serial_punctuation_outside_the_answer() {
        assert_eq!(
            suggest_cloze("Select pods, deployments, and services."),
            Some(ClozeDraft {
                question: "Select pods, deployments, and […].".to_owned(),
                answer: "services".to_owned(),
            })
        );
    }

    #[test]
    fn treats_a_code_like_tail_as_one_term_without_normalizing_it() {
        assert_eq!(
            suggest_cloze("Run kubectl apply --filename=config.yaml."),
            Some(ClozeDraft {
                question: "Run kubectl apply […].".to_owned(),
                answer: "--filename=config.yaml".to_owned(),
            })
        );
    }

    #[test]
    fn retains_technical_suffixes_and_decomposed_accents_in_the_answer() {
        for (quote, answer) in [
            ("This example uses C++.", "C++"),
            ("O local indica Cafe\u{301}.", "Cafe\u{301}"),
        ] {
            let draft = suggest_cloze(quote).unwrap();
            assert_eq!(draft.answer, answer);
            assert!(draft.question.ends_with("[…]."));
        }
    }

    #[test]
    fn rejects_short_non_word_control_and_oversized_input() {
        for quote in ["", "two terms", "... — ...", "one two three\0"] {
            assert_eq!(suggest_cloze(quote), None, "{quote:?}");
        }
        assert_eq!(suggest_cloze(&"a ".repeat(101)), None);
    }

    #[test]
    fn keeps_utf8_and_whitespace_outside_the_answer_byte_for_byte() {
        assert_eq!(
            suggest_cloze("Ação\tsegura exige revisão!  \n"),
            Some(ClozeDraft {
                question: "Ação\tsegura exige […]!  \n".to_owned(),
                answer: "revisão".to_owned(),
            })
        );
    }
}
