//! Curated flashcard deck files (ADR 0016).

use crate::authoring::is_https_reference;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeckCard {
    pub id: String,
    pub front: String,
    pub back: String,
    #[serde(default)]
    pub references: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    pub program: String,
    pub curriculum_version: String,
    pub objective: String,
    pub deck: String,
    pub revision: i32,
    pub locale: String,
    pub title: String,
    pub cards: Vec<DeckCard>,
}

fn identifier(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn text(value: &str, max: usize) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= max && !value.contains('\0')
}

impl Deck {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !identifier(&self.deck, 64)
            || self.revision < 1
            || !matches!(self.locale.as_str(), "en-US" | "pt-BR")
        {
            return Err("a deck needs a kebab-case ID, a positive revision and a supported locale");
        }
        if !text(&self.title, 160)
            || self.program.is_empty()
            || self.curriculum_version.is_empty()
            || self.objective.is_empty()
        {
            return Err("a deck needs a program, curriculum version, objective and title");
        }
        if self.cards.is_empty() || self.cards.len() > 60 {
            return Err("a deck has 1 to 60 cards");
        }
        let mut ids = HashSet::new();
        for card in &self.cards {
            if !identifier(&card.id, 64) || !ids.insert(card.id.as_str()) {
                return Err("each card needs a unique kebab-case ID");
            }
            if !text(&card.front, 300) || !text(&card.back, 800) {
                return Err("card fronts have at most 300 characters and backs at most 800");
            }
            if card.references.len() > 3
                || card
                    .references
                    .iter()
                    .any(|reference| !is_https_reference(reference))
            {
                return Err("cards cite at most 3 HTTPS references");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> Deck {
        Deck {
            program: "cka".into(),
            curriculum_version: "1.37".into(),
            objective: "networking-6".into(),
            deck: "dns-coredns".into(),
            revision: 1,
            locale: "en-US".into(),
            title: "DNS and CoreDNS".into(),
            cards: vec![DeckCard {
                id: "ndots".into(),
                front: "What does ndots:5 change?".into(),
                back: "Short names try each search domain first.".into(),
                references: vec![
                    "https://kubernetes.io/docs/concepts/services-networking/dns-pod-service/"
                        .into(),
                ],
            }],
        }
    }

    #[test]
    fn every_package_deck_is_valid() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        for vendor in std::fs::read_dir(&root).unwrap() {
            for program in std::fs::read_dir(vendor.unwrap().path()).unwrap() {
                let Ok(entries) = std::fs::read_dir(program.unwrap().path().join("flashcards"))
                else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    let deck: Deck = serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    assert_eq!(deck.validate(), Ok(()), "{}", path.display());
                }
            }
        }
    }

    #[test]
    fn valid_decks_pass() {
        assert_eq!(deck().validate(), Ok(()));
    }

    #[test]
    fn invalid_decks_are_rejected() {
        let mut duplicate = deck();
        duplicate.cards.push(duplicate.cards[0].clone());
        assert!(duplicate.validate().is_err());
        let mut long = deck();
        long.cards[0].front = "x".repeat(301);
        assert!(long.validate().is_err());
        let mut insecure = deck();
        insecure.cards[0].references = vec!["http://example.com".into()];
        assert!(insecure.validate().is_err());
        let mut id = deck();
        id.deck = "DNS".into();
        assert!(id.validate().is_err());
        let mut empty = deck();
        empty.cards.clear();
        assert!(empty.validate().is_err());
        assert!(serde_json::from_str::<Deck>(r#"{"extra":1}"#).is_err());
    }
}
