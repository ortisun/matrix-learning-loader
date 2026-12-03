//! Flashcards from highlighted passages. A highlight with a note becomes a
//! question (the note) and answer (the passage). Without a note, the passage
//! becomes a cloze card: its most specific term is blanked.

/// The blank shown in place of the hidden term.
pub const BLANK: &str = "_____";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightCard {
    pub question: String,
    pub answer: String,
}

const STOPWORDS: [&str; 40] = [
    "about", "after", "again", "also", "because", "before", "being", "between", "could", "does",
    "every", "from", "have", "into", "only", "other", "same", "should", "since", "some", "such",
    "than", "that", "their", "there", "these", "they", "this", "through", "until", "when", "where",
    "which", "while", "with", "would", "para", "como", "quando", "porque",
];

fn trim_term(word: &str) -> &str {
    word.trim_matches(|c: char| !(c.is_alphanumeric() || "_-./:=".contains(c)))
        .trim_end_matches(['.', ':', '/'])
}

/// Technical terms read as identifiers: inner punctuation, digits, inner
/// capitals (podSelector) or all capitals (RBAC).
fn technical(term: &str) -> bool {
    let inner = term.get(1..).unwrap_or("");
    term.chars().any(|c| c.is_ascii_digit())
        || inner.contains(['.', '/', ':', '=', '_', '-'])
        || inner.chars().any(char::is_uppercase)
        || (term.len() >= 3 && term.chars().all(|c| c.is_ascii_uppercase()))
}

/// The term to hide: the first technical term, otherwise the longest word of
/// at least five letters that is not a common word.
pub fn cloze_term(passage: &str) -> Option<&str> {
    let terms: Vec<&str> = passage
        .split_whitespace()
        .map(trim_term)
        .filter(|term| !term.is_empty())
        .collect();
    if let Some(term) = terms
        .iter()
        .find(|term| term.chars().count() >= 2 && technical(term))
    {
        return Some(term);
    }
    terms
        .into_iter()
        .filter(|term| term.chars().count() >= 5 && term.chars().all(char::is_alphabetic))
        .filter(|term| !STOPWORDS.contains(&term.to_lowercase().as_str()))
        .fold(None, |best: Option<&str>, term| match best {
            Some(best) if best.chars().count() >= term.chars().count() => Some(best),
            _ => Some(term),
        })
}

/// A card for one highlight, or `None` when the passage has nothing to hide.
pub fn highlight_card(passage: &str, note: Option<&str>) -> Option<HighlightCard> {
    let passage = passage.trim();
    if passage.is_empty() {
        return None;
    }
    if let Some(note) = note.map(str::trim).filter(|note| !note.is_empty()) {
        return Some(HighlightCard {
            question: note.to_owned(),
            answer: passage.to_owned(),
        });
    }
    let term = cloze_term(passage)?;
    let question = passage.replacen(term, BLANK, 1);
    Some(HighlightCard {
        question,
        answer: format!("{term}\n\n{passage}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_become_questions() {
        assert_eq!(
            highlight_card(
                "Policies are additive.",
                Some("  Can a policy deny traffic? ")
            ),
            Some(HighlightCard {
                question: "Can a policy deny traffic?".into(),
                answer: "Policies are additive.".into(),
            })
        );
    }

    #[test]
    fn technical_terms_are_hidden_first() {
        let card = highlight_card("The podSelector chooses the protected Pods.", None).unwrap();
        assert_eq!(card.question, "The _____ chooses the protected Pods.");
        assert!(card.answer.starts_with("podSelector\n\n"));
        assert_eq!(cloze_term("Grant access with RBAC roles."), Some("RBAC"));
        assert_eq!(
            cloze_term("Use policyTypes: Ingress here"),
            Some("policyTypes")
        );
        assert_eq!(cloze_term("Port 8443 is open"), Some("8443"));
        assert_eq!(
            cloze_term("apply networking.k8s.io/v1 objects"),
            Some("networking.k8s.io/v1")
        );
    }

    #[test]
    fn otherwise_the_longest_uncommon_word() {
        assert_eq!(
            cloze_term("A Pod becomes isolated when selected."),
            Some("isolated")
        );
        assert_eq!(
            cloze_term("o Pod fica isolado quando selecionado"),
            Some("selecionado")
        );
        assert_eq!(highlight_card("It is so.", None), None);
        assert_eq!(highlight_card("   ", Some("note")), None);
    }
}
