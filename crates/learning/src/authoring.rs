//! Shared validation for immutable curriculum inventories and lesson drafts.
//!
//! An inventory is the validation view of an authoring document. Importers must
//! retain the original document when storing metadata outside these fields.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

#[derive(Serialize, Deserialize)]
pub struct Inventory {
    pub program: String,
    pub version: String,
    pub domains: Vec<Domain>,
}

#[derive(Serialize, Deserialize)]
pub struct Domain {
    pub id: String,
    pub objectives: Vec<Objective>,
}

#[derive(Serialize, Deserialize)]
pub struct Objective {
    pub id: String,
    pub competency: String,
}

impl Inventory {
    pub fn inventory(&self) -> Result<usize, &'static str> {
        if !valid_text(&self.program) || !valid_text(&self.version) || self.domains.is_empty() {
            return Err("expected a program, version and at least one domain");
        }
        let mut domains = HashSet::new();
        let mut objectives = HashSet::new();
        for domain in &self.domains {
            if !valid_text(&domain.id)
                || !domains.insert(domain.id.trim())
                || domain.objectives.is_empty()
            {
                return Err("each domain needs a unique ID and at least one objective");
            }
            for objective in &domain.objectives {
                if !valid_text(&objective.id)
                    || !objectives.insert(objective.id.trim())
                    || !valid_text(&objective.competency)
                {
                    return Err("each objective needs a unique ID and a competency");
                }
            }
        }
        Ok(objectives.len())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LessonDraft {
    pub program: String,
    pub curriculum_version: String,
    pub objective: String,
    pub lesson: String,
    pub revision: i32,
    pub locale: String,
    pub title: String,
    pub body: String,
    pub sources: Vec<String>,
}

impl LessonDraft {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.revision < 1 || !matches!(self.locale.as_str(), "en-US" | "pt-BR") {
            return Err("unsupported revision or locale");
        }
        if [
            &self.program,
            &self.curriculum_version,
            &self.objective,
            &self.lesson,
            &self.title,
            &self.body,
        ]
        .into_iter()
        .any(|value| !valid_text(value))
        {
            return Err("lesson identifiers, title and body are required");
        }
        if self.sources.is_empty() || !self.sources.iter().all(|source| is_https_reference(source))
        {
            return Err("expected HTTPS source URLs without credentials");
        }
        Ok(())
    }
}

pub fn is_https_reference(source: &str) -> bool {
    !source.contains('\0')
        && Url::parse(source).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
}

fn valid_text(value: &str) -> bool {
    !value.trim().is_empty() && !value.contains('\0')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    const INVENTORY: &str = include_str!("../../../content/programs/cncf/cks/coverage.json");
    const LESSON: &str = include_str!("../../../content/programs/cncf/cks/lessons/rbac.en-US.json");

    #[test]
    fn actual_cks_inventory_and_lessons_remain_valid() {
        let inventory: Inventory = serde_json::from_str(INVENTORY).unwrap();
        assert_eq!(inventory.inventory(), Ok(26));
        let lesson_dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs/cncf/cks/lessons");
        for entry in fs::read_dir(lesson_dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let document = fs::read_to_string(&path).unwrap();
            let lesson: LessonDraft = serde_json::from_str(&document)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert_eq!(lesson.validate(), Ok(()), "{}", path.display());
            assert_eq!(
                serde_json::to_value(&lesson).unwrap(),
                serde_json::from_str::<serde_json::Value>(&document).unwrap()
            );
        }
    }

    #[test]
    fn inventory_round_trip_preserves_entered_fields_and_order() {
        let inventory: Inventory = serde_json::from_str(INVENTORY).unwrap();
        let encoded = serde_json::to_string(&inventory).unwrap();
        let decoded: Inventory = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.inventory(), Ok(26));
        assert_eq!(decoded.domains[0].id, "setup");
        assert_eq!(decoded.domains[0].objectives[0].id, "setup-1");
    }

    #[test]
    fn rejects_empty_inventory_and_duplicate_trimmed_ids() {
        let mut inventory: Inventory = serde_json::from_str(INVENTORY).unwrap();
        inventory.domains[1].id = format!(" {} ", inventory.domains[0].id);
        assert!(inventory.inventory().is_err());
        let mut inventory: Inventory = serde_json::from_str(INVENTORY).unwrap();
        inventory.domains[1].objectives[0].id =
            format!(" {} ", inventory.domains[0].objectives[0].id);
        assert!(inventory.inventory().is_err());
        inventory.domains.clear();
        assert!(inventory.inventory().is_err());
    }

    #[test]
    fn rejects_nul_in_inventory_and_lesson_text() {
        let mut inventory: Inventory = serde_json::from_str(INVENTORY).unwrap();
        inventory.domains[0].objectives[0].competency.push('\0');
        assert!(inventory.inventory().is_err());
        let mut lesson: LessonDraft = serde_json::from_str(LESSON).unwrap();
        lesson.body.push('\0');
        assert!(lesson.validate().is_err());
    }

    #[test]
    fn lesson_rejects_unsupported_revision_locale_and_blank_body() {
        let mut lesson: LessonDraft = serde_json::from_str(LESSON).unwrap();
        lesson.revision = 0;
        assert_eq!(lesson.validate(), Err("unsupported revision or locale"));
        lesson.revision = 1;
        lesson.locale = "fr-FR".into();
        assert_eq!(lesson.validate(), Err("unsupported revision or locale"));
        lesson.locale = "en-US".into();
        lesson.body = " \n\t".into();
        assert_eq!(
            lesson.validate(),
            Err("lesson identifiers, title and body are required")
        );
    }

    #[test]
    fn lesson_requires_https_references_without_credentials_or_nul() {
        let mut lesson: LessonDraft = serde_json::from_str(LESSON).unwrap();
        for source in [
            "http://example.com/docs",
            "https://name@example.com/docs",
            "https://:secret@example.com/docs",
            "https://example.com/\0",
            "not a URL",
        ] {
            lesson.sources = vec![source.into()];
            assert_eq!(
                lesson.validate(),
                Err("expected HTTPS source URLs without credentials")
            );
        }
        lesson.sources.clear();
        assert!(lesson.validate().is_err());
    }

    #[test]
    fn lesson_keeps_strict_field_decoding() {
        let mut document: serde_json::Value = serde_json::from_str(LESSON).unwrap();
        document["approved"] = true.into();
        assert!(serde_json::from_value::<LessonDraft>(document).is_err());
    }
}
