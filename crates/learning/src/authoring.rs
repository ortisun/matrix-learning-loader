//! Shared validation for immutable curriculum inventories and lesson drafts.
//!
//! An inventory is the validation view of an authoring document. Importers must
//! retain the original document when storing metadata outside these fields.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use url::Url;

#[derive(Serialize, Deserialize)]
pub struct Inventory {
    pub program: String,
    pub version: String,
    pub domains: Vec<Domain>,
    /// How the certification exam is taken and passed, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exam: Option<ExamFacts>,
}

/// Facts about a certification exam from its official guide (ADR 0020).
/// Every field is optional; guides publish different facts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The examining board of a public-service exam, such as `Cebraspe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    /// `performance-based`, `multiple-choice` or `true-false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scored_questions: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passing_percent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passing_scaled_score: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scaled_score_maximum: Option<u32>,
    /// How much of a right answer a wrong answer cancels, in percent (ADR
    /// 0021). Cebraspe's true/false exams use 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrong_answer_penalty_percent: Option<u16>,
}

impl ExamFacts {
    pub fn valid(&self) -> bool {
        self.format.as_deref().is_none_or(|format| {
            matches!(
                format,
                "performance-based" | "multiple-choice" | "true-false"
            )
        }) && self
            .board
            .as_deref()
            .is_none_or(|board| valid_text(board) && board.chars().count() <= 60)
            && self
                .wrong_answer_penalty_percent
                .is_none_or(|penalty| penalty <= 100)
            && self
                .duration_minutes
                .is_none_or(|minutes| (1..=600).contains(&minutes))
            && self
                .passing_percent
                .is_none_or(|percent| (1..=100).contains(&percent))
            && match (self.passing_scaled_score, self.scaled_score_maximum) {
                (Some(passing), Some(maximum)) => passing <= maximum,
                _ => true,
            }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Domain {
    pub id: String,
    /// Optional display title per locale, such as `{"en-US": "Cluster Setup"}`.
    /// It names the course module in the learner outline.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub title: BTreeMap<String, String>,
    pub objectives: Vec<Objective>,
}

const TITLE_LOCALES: [&str; 2] = ["en-US", "pt-BR"];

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
        if self.exam.as_ref().is_some_and(|exam| !exam.valid()) {
            return Err("exam facts are out of range");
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
            if domain.title.iter().any(|(locale, title)| {
                !TITLE_LOCALES.contains(&locale.as_str())
                    || !valid_text(title)
                    || title.chars().count() > 120
            }) {
                return Err("domain titles need a supported locale and 1 to 120 characters");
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
    fn domain_titles_are_optional_and_validated() {
        let mut inventory: Inventory = serde_json::from_str(INVENTORY).unwrap();
        assert!(
            inventory
                .domains
                .iter()
                .all(|domain| domain.title.contains_key("pt-BR"))
        );
        inventory.domains[0]
            .title
            .insert("fr-FR".into(), "Mise en place".into());
        assert!(inventory.inventory().is_err());
        inventory.domains[0].title.clear();
        assert_eq!(inventory.inventory(), Ok(26));
        inventory.domains[0]
            .title
            .insert("en-US".into(), " ".into());
        assert!(inventory.inventory().is_err());
    }

    /// The YAML and JSON examples of a lesson, in order, without comment lines.
    fn manifest_blocks(body: &str) -> Vec<String> {
        let mut blocks = Vec::new();
        let mut current: Option<String> = None;
        for line in body.lines() {
            match current.as_mut() {
                Some(block) if line.trim_start().starts_with("```") => {
                    blocks.push(std::mem::take(block));
                    current = None;
                }
                // Comments may be translated; the manifest itself may not.
                Some(_) if line.trim_start().starts_with('#') => {}
                Some(block) => {
                    block.push_str(line);
                    block.push('\n');
                }
                None => {
                    if let Some(info) = line.trim_start().strip_prefix("```") {
                        let language = info.split_whitespace().next().unwrap_or("");
                        // Other fenced blocks are skipped: their lines and
                        // closing fence never open a manifest block.
                        if matches!(language, "yaml" | "json") {
                            current = Some(String::new());
                        }
                    }
                }
            }
        }
        blocks
    }

    /// CKS ships in English and Brazilian Portuguese: each lesson edition has
    /// a counterpart with the same lesson, revision, objective and figures,
    /// where a figure may be a translated `<name>-pt-br.svg` copy,
    /// and its YAML and JSON examples are the same apart from comment lines.
    #[test]
    fn cks_lesson_editions_pair_up() {
        let directory =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs/cncf/cks/lessons");
        let read = |path: &Path| -> LessonDraft {
            serde_json::from_str(&fs::read_to_string(path).unwrap())
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        };
        for entry in fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            let lesson = read(&path);
            let other = if lesson.locale == "en-US" {
                "pt-BR"
            } else {
                "en-US"
            };
            let name = path.file_name().unwrap().to_str().unwrap();
            let stem = name
                .strip_suffix(&format!(".{}.json", lesson.locale))
                .unwrap_or_else(|| panic!("{name} does not end with its locale"));
            let counterpart = read(&directory.join(format!("{stem}.{other}.json")));
            assert_eq!(counterpart.locale, other, "{name}");
            assert_eq!(
                (&lesson.objective, &lesson.lesson, lesson.revision),
                (
                    &counterpart.objective,
                    &counterpart.lesson,
                    counterpart.revision
                ),
                "{name}"
            );
            // A Portuguese edition may use a translated copy of a figure,
            // `<name>-pt-br.svg` in place of `<name>.svg` (figure names are lowercase).
            let figures = |body: &str| {
                referenced_figures(body)
                    .into_iter()
                    .map(|figure| figure.replace("-pt-br.svg", ".svg"))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                figures(&lesson.body),
                figures(&counterpart.body),
                "figures differ in {name}"
            );
            assert_eq!(
                manifest_blocks(&lesson.body),
                manifest_blocks(&counterpart.body),
                "YAML or JSON examples differ in {name}"
            );
        }
    }

    /// `retired-lessons.json` of a package: old lesson to the one that replaces it.
    fn retired_lessons(package: &Path) -> std::collections::BTreeMap<String, String> {
        fs::read_to_string(package.join("retired-lessons.json"))
            .map(|text| serde_json::from_str(&text).unwrap())
            .unwrap_or_default()
    }

    /// `lesson-order.json` lists every lesson of the course, so none of them
    /// falls to the end. Lessons another one replaced are out of the course,
    /// and out of the list.
    #[test]
    fn lesson_order_covers_the_course() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut packages = 0;
        for vendor in fs::read_dir(root).unwrap() {
            for package in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let package = package.unwrap().path();
                let Ok(order) = fs::read_to_string(package.join("lesson-order.json")) else {
                    continue;
                };
                packages += 1;
                let order: Vec<String> = serde_json::from_str(&order).unwrap();
                let listed: HashSet<_> = order.iter().cloned().collect();
                assert_eq!(listed.len(), order.len(), "{}", package.display());
                let mut topics: std::collections::BTreeMap<String, HashSet<String>> =
                    Default::default();
                for entry in fs::read_dir(package.join("lessons")).unwrap() {
                    let text = fs::read_to_string(entry.unwrap().path()).unwrap();
                    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
                    topics
                        .entry(json["objective"].as_str().unwrap().to_owned())
                        .or_default()
                        .insert(json["lesson"].as_str().unwrap().to_owned());
                }
                let known: HashSet<_> = topics.values().flatten().cloned().collect();
                let retired = retired_lessons(&package);
                for (old, new) in &retired {
                    assert!(
                        known.contains(old)
                            && known.contains(new)
                            && !retired.contains_key(new)
                            && !listed.contains(old),
                        "{}: {old} cannot be replaced by {new}",
                        package.display()
                    );
                }
                for lessons in topics.values_mut() {
                    lessons.retain(|lesson| !retired.contains_key(lesson));
                }
                assert!(
                    listed.is_subset(&known),
                    "{}: unknown lesson",
                    package.display()
                );
                for (topic, lessons) in &topics {
                    assert!(
                        lessons.is_subset(&listed),
                        "{}: {topic} is missing {:?}",
                        package.display(),
                        lessons.difference(&listed).collect::<Vec<_>>()
                    );
                }
            }
        }
        assert!(packages > 0);
    }

    /// `lesson-questions.json` names lessons and questions of the same topic.
    #[test]
    fn lesson_questions_name_items_of_the_lesson_topic() {
        type Links = std::collections::BTreeMap<String, Vec<String>>;
        let topics = |directory: std::path::PathBuf, id: &str| -> HashSet<(String, String)> {
            fs::read_dir(directory)
                .into_iter()
                .flatten()
                .map(|entry| {
                    let text = fs::read_to_string(entry.unwrap().path()).unwrap();
                    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
                    let name = json.pointer(id).unwrap().as_str().unwrap();
                    (
                        name.to_owned(),
                        json["objective"].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut packages = 0;
        for vendor in fs::read_dir(root).unwrap() {
            for package in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let package = package.unwrap().path();
                let Ok(links) = fs::read_to_string(package.join("lesson-questions.json")) else {
                    continue;
                };
                packages += 1;
                let links: Links = serde_json::from_str(&links).unwrap();
                let lessons = topics(package.join("lessons"), "/lesson");
                let items = topics(package.join("questions"), "/prompt/id");
                for (lesson, listed) in links {
                    for item in &listed {
                        assert!(
                            lessons.iter().any(|(id, topic)| *id == lesson
                                && items.contains(&(item.clone(), topic.clone()))),
                            "{}: {lesson} lists {item}",
                            package.display()
                        );
                    }
                    let unique: HashSet<_> = listed.iter().collect();
                    assert_eq!(unique.len(), listed.len(), "{lesson} repeats a question");
                }
            }
        }
        assert!(packages > 0);
    }

    /// `lesson-labs.json` names lessons and laboratories of the same topic.
    #[test]
    fn lesson_labs_name_laboratories_of_the_lesson_topic() {
        type Links = std::collections::BTreeMap<String, Vec<String>>;
        let topics = |directory: std::path::PathBuf, id: &str| -> HashSet<(String, String)> {
            fs::read_dir(directory)
                .unwrap()
                .filter_map(|entry| {
                    let text = fs::read_to_string(entry.unwrap().path()).unwrap();
                    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
                    Some((
                        json[id].as_str()?.to_owned(),
                        json["objective"].as_str()?.to_owned(),
                    ))
                })
                .collect()
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut packages = 0;
        for vendor in fs::read_dir(root).unwrap() {
            for package in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let package = package.unwrap().path();
                let Ok(links) = fs::read_to_string(package.join("lesson-labs.json")) else {
                    continue;
                };
                packages += 1;
                let links: Links = serde_json::from_str(&links).unwrap();
                let lessons = topics(package.join("lessons"), "lesson");
                let labs = topics(package.join("labs"), "id");
                let retired = retired_lessons(&package);
                for (lesson, listed) in links {
                    assert!(!retired.contains_key(&lesson), "{lesson} is retired");
                    for lab in listed {
                        assert!(
                            lessons.iter().any(|(id, topic)| *id == lesson
                                && labs.contains(&(lab.clone(), topic.clone()))),
                            "{}: {lesson} lists {lab}",
                            package.display()
                        );
                    }
                }
            }
        }
        assert!(packages > 0);
    }

    #[test]
    fn every_package_lesson_is_valid() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        for vendor in fs::read_dir(&root).unwrap() {
            for program in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let program = program.unwrap().path();
                let inventory: Inventory = serde_json::from_str(
                    &fs::read_to_string(program.join("coverage.json")).unwrap(),
                )
                .unwrap();
                assert!(inventory.inventory().is_ok(), "{}", program.display());
                let objectives: HashSet<String> = inventory
                    .domains
                    .iter()
                    .flat_map(|domain| {
                        domain
                            .objectives
                            .iter()
                            .map(|objective| objective.id.clone())
                    })
                    .collect();
                let Ok(entries) = fs::read_dir(program.join("lessons")) else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    let lesson: LessonDraft =
                        serde_json::from_str(&fs::read_to_string(&path).unwrap())
                            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    assert_eq!(lesson.validate(), Ok(()), "{}", path.display());
                    assert!(
                        objectives.contains(&lesson.objective),
                        "{} names an unknown objective",
                        path.display()
                    );
                    // Figures are otherwise only checked on import, so a
                    // broken one would first fail when a package is seeded.
                    for figure in referenced_figures(&lesson.body) {
                        let asset = program.join("assets").join(&figure);
                        let bytes = fs::read(&asset).unwrap_or_else(|_| {
                            panic!("{} references missing figure {figure}", path.display())
                        });
                        assert_eq!(
                            validate_svg(&bytes),
                            Ok(()),
                            "{}: figure {figure}",
                            path.display()
                        );
                    }
                }
            }
        }
    }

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

/// Largest lesson figure accepted by the importer and storage.
pub const MAX_FIGURE_BYTES: usize = 256 * 1024;

/// Figure names referenced by `![alt](asset:name.svg "caption")` lines.
pub fn referenced_figures(body: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in body.lines().map(str::trim) {
        let Some(rest) = line.strip_prefix("![") else {
            continue;
        };
        let Some((_, rest)) = rest.split_once("](asset:") else {
            continue;
        };
        let Some(inner) = rest.strip_suffix(')') else {
            continue;
        };
        let name = inner.split_once(" \"").map_or(inner, |(name, _)| name);
        if valid_figure_name(name) && !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    names
}

pub fn valid_figure_name(name: &str) -> bool {
    name.len() <= 96
        && name.ends_with(".svg")
        && name
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        })
}

/// Reject figures that could run code or load external material. Delivery
/// also sends a restrictive Content-Security-Policy; this keeps unsafe files
/// out of storage in the first place.
pub fn validate_svg(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.is_empty() || bytes.len() > MAX_FIGURE_BYTES {
        return Err("figure is empty or larger than 256 KiB");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "figure is not UTF-8")?;
    let lower = text.to_ascii_lowercase();
    if !lower.contains("<svg") || !lower.contains("viewbox") {
        return Err("figure must be an SVG document with a viewBox");
    }
    for forbidden in [
        "<script",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
        "<image",
        "javascript:",
        "@import",
        "<!entity",
        "<!doctype",
    ] {
        if lower.contains(forbidden) {
            return Err("figure contains a forbidden element or reference");
        }
    }
    let bytes = lower.as_bytes();
    for (index, window) in bytes.windows(3).enumerate() {
        // Event handler attributes: whitespace, then `on` and a letter.
        if window[0].is_ascii_whitespace() && &window[1..] == b"on" {
            let rest = &bytes[index + 3..];
            let name_len = rest
                .iter()
                .take_while(|byte| byte.is_ascii_alphabetic())
                .count();
            if name_len > 0
                && rest[name_len..]
                    .iter()
                    .find(|byte| !byte.is_ascii_whitespace())
                    == Some(&b'=')
            {
                return Err("figure contains an event handler attribute");
            }
        }
    }
    for attribute in ["href=\"", "href='"] {
        let mut rest = lower.as_str();
        while let Some(position) = rest.find(attribute) {
            rest = &rest[position + attribute.len()..];
            if !rest.starts_with('#') {
                return Err("figure links outside itself");
            }
        }
    }
    let mut rest = lower.as_str();
    while let Some(position) = rest.find("url(") {
        rest = rest[position + 4..].trim_start_matches(['"', '\'', ' ']);
        if !rest.starts_with('#') {
            return Err("figure references an external resource");
        }
    }
    Ok(())
}

/// Largest question figure: a PNG cut from an exam paper or an SVG.
pub const MAX_QUESTION_FIGURE_BYTES: usize = 512 * 1024;

/// A question figure name: like a lesson figure, but a PNG is also accepted.
pub fn valid_question_figure_name(name: &str) -> bool {
    match name.strip_suffix(".png") {
        Some(stem) => valid_figure_name(&format!("{stem}.svg")),
        None => valid_figure_name(name),
    }
}

/// Figure names referenced by `![alt](asset:name "caption")` lines of a
/// question stem, SVG or PNG.
pub fn referenced_question_figures(stem: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in stem.lines().map(str::trim) {
        let Some(rest) = line.strip_prefix("![") else {
            continue;
        };
        let Some((_, rest)) = rest.split_once("](asset:") else {
            continue;
        };
        let Some(inner) = rest.strip_suffix(')') else {
            continue;
        };
        let name = inner.split_once(" \"").map_or(inner, |(name, _)| name);
        if valid_question_figure_name(name) && !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// Check a question figure by its name: SVGs pass `validate_svg`, PNGs must
/// be a PNG stream of at most 512 KiB and 4000 × 4000 pixels. Returns the
/// media type to store.
pub fn validate_question_figure(name: &str, bytes: &[u8]) -> Result<&'static str, &'static str> {
    if !valid_question_figure_name(name) {
        return Err(
            "figure name must be lowercase letters, digits, -, _ or . ending in .svg or .png",
        );
    }
    if name.ends_with(".svg") {
        validate_svg(bytes)?;
        return Ok("image/svg+xml");
    }
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.is_empty() || bytes.len() > MAX_QUESTION_FIGURE_BYTES {
        return Err("figure is empty or larger than 512 KiB");
    }
    if bytes.len() < 33 || !bytes.starts_with(SIGNATURE) || &bytes[12..16] != b"IHDR" {
        return Err("figure is not a PNG image");
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 || width > 4000 || height > 4000 {
        return Err("figure must be at most 4000 × 4000 pixels");
    }
    Ok("image/png")
}

#[cfg(test)]
mod figure_tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        bytes
    }

    #[test]
    fn question_figures_accept_png_and_safe_svg_only() {
        assert_eq!(
            validate_question_figure("cfc-q12.png", &png(800, 300)),
            Ok("image/png")
        );
        assert_eq!(
            validate_question_figure("cfc-q12.svg", SAFE.as_bytes()),
            Ok("image/svg+xml")
        );
        assert!(validate_question_figure("cfc-q12.png", SAFE.as_bytes()).is_err());
        assert!(validate_question_figure("cfc-q12.png", &png(5000, 300)).is_err());
        assert!(validate_question_figure("CFC.png", &png(10, 10)).is_err());
        assert!(validate_question_figure("cfc.gif", &png(10, 10)).is_err());
        assert_eq!(
            referenced_question_figures(
                "Text.\n\n![Chart](asset:q-1.png \"Prices\")\n![x](asset:q-2.svg)\n![y](asset:q-1.png)"
            ),
            vec!["q-1.png".to_owned(), "q-2.svg".to_owned()]
        );
    }

    const SAFE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 200"><defs><marker id="a"/></defs><path d="M0 0" marker-end="url(#a)"/><use href="#a"/><text font-family="system-ui">DNS</text></svg>"##;

    #[test]
    fn accepts_self_contained_svg() {
        assert_eq!(validate_svg(SAFE.as_bytes()), Ok(()));
    }

    #[test]
    fn rejects_active_or_external_content() {
        for unsafe_svg in [
            r##"<svg viewBox="0 0 1 1"><script>alert(1)</script></svg>"##,
            r##"<svg viewBox="0 0 1 1" onload="x()"></svg>"##,
            r##"<svg viewBox="0 0 1 1"><a href="https://example.com">x</a></svg>"##,
            r##"<svg viewBox="0 0 1 1"><rect style="fill:url(https://x)"/></svg>"##,
            r##"<svg viewBox="0 0 1 1"><foreignObject/></svg>"##,
            r##"<svg viewBox="0 0 1 1"><image href="#x"/></svg>"##,
            r##"<svg><rect/></svg>"##,
            "",
        ] {
            assert!(
                validate_svg(unsafe_svg.as_bytes()).is_err(),
                "accepted {unsafe_svg}"
            );
        }
        assert!(validate_svg(&vec![b' '; MAX_FIGURE_BYTES + 1]).is_err());
    }

    #[test]
    fn finds_referenced_figures_once_and_ignores_invalid_names() {
        let body = "Intro\n\n![A](asset:dns-path.svg \"Caption\")\n![B](asset:dns-path.svg)\n![C](asset:../x.svg)\n![D](asset:pic.png)\n  ![E](asset:tls-1.svg)";
        assert_eq!(referenced_figures(body), ["dns-path.svg", "tls-1.svg"]);
    }
}

/// The two lesson forms: the one lessons are moving to, in
/// `docs/content-authoring/lesson-discovery.md`, and the earlier fixed arc of
/// `docs/content-authoring/lesson-narrative.md`.
#[cfg(test)]
mod narrative {
    use super::LessonDraft;
    use std::{collections::BTreeMap, fs, path::Path};

    /// A package's `narrative.json` lists the lessons rewritten to the arc,
    /// `{"lessons": ["id", ...]}`, or `{"all": true}` once every lesson is.
    /// Lessons in `discovery` follow the newer form instead.
    #[derive(serde::Deserialize)]
    struct Rewritten {
        #[serde(default)]
        all: bool,
        #[serde(default)]
        lessons: Vec<String>,
        #[serde(default)]
        discovery: Vec<String>,
    }

    struct Headings {
        what: &'static [&'static str],
        real_life: &'static str,
        exam: &'static str,
        fundamentals: &'static str,
        check: &'static str,
        summary: &'static str,
    }

    fn headings(locale: &str) -> Headings {
        match locale {
            "pt-BR" => Headings {
                what: &["O que é ", "O que são "],
                real_life: "Na vida real",
                exam: "O que cai na prova",
                fundamentals: "Fundamentos que você precisa dominar",
                check: "Teste seu entendimento",
                summary: "Resumo",
            },
            _ => Headings {
                what: &["What "],
                real_life: "In real life",
                exam: "What the exam asks",
                fundamentals: "Fundamentals you must master",
                check: "Check your understanding",
                summary: "Summary",
            },
        }
    }

    /// `(level, text)` of each `##` and `###` heading outside code fences.
    fn outline(body: &str) -> Vec<(usize, &str)> {
        let mut fenced = false;
        let mut outline = Vec::new();
        for line in body.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            } else if !fenced {
                if let Some(text) = line.strip_prefix("### ") {
                    outline.push((3, text.trim()));
                } else if let Some(text) = line.strip_prefix("## ") {
                    outline.push((2, text.trim()));
                }
            }
        }
        outline
    }

    pub(super) fn check(lesson: &LessonDraft) -> Result<(), String> {
        let expected = headings(&lesson.locale);
        let before_first_section = lesson.body.split("\n## ").next().unwrap_or_default();
        let lead = before_first_section.trim_start();
        if lead.starts_with('#') || lead.starts_with('>') || lead.is_empty() {
            return Err("the body must open with a lead paragraph".into());
        }
        if !before_first_section.contains("> [!OBJECTIVES]") {
            return Err("an objectives box must precede the first section".into());
        }
        let outline = outline(&lesson.body);
        let sections: Vec<&str> = outline
            .iter()
            .filter(|(level, _)| *level == 2)
            .map(|(_, text)| *text)
            .collect();
        let first = sections.first().ok_or("the lesson has no sections")?;
        if !expected.what.iter().any(|prefix| first.starts_with(prefix)) {
            return Err(format!(
                "the first section must say what the subject is, found `{first}`"
            ));
        }
        let position = |title: &str| {
            sections
                .iter()
                .position(|section| *section == title)
                .ok_or(format!("missing section `{title}`"))
        };
        let real_life = position(expected.real_life)?;
        let exam = position(expected.exam)?;
        let check = position(expected.check)?;
        let summary = position(expected.summary)?;
        if !(0 < real_life && real_life < exam && exam < check && check < summary) {
            return Err("sections are out of order".into());
        }
        if summary + 1 != sections.len() {
            return Err("the summary must be the last section".into());
        }
        let subsections = |section: &str| {
            let start = outline
                .iter()
                .position(|(level, text)| *level == 2 && *text == section)
                .unwrap();
            outline[start + 1..]
                .iter()
                .take_while(|(level, _)| *level == 3)
                .map(|(_, text)| *text)
                .collect::<Vec<_>>()
        };
        if subsections(expected.real_life).len() < 2 {
            return Err("real life needs at least two stories".into());
        }
        if !subsections(expected.exam).contains(&expected.fundamentals) {
            return Err(format!(
                "the exam section needs `### {}`",
                expected.fundamentals
            ));
        }
        Ok(())
    }

    /// A lesson that is discovered rather than announced: it opens on a case,
    /// names things after showing them, asks before answering and captions
    /// everything it shows.
    pub(super) fn check_discovery(lesson: &LessonDraft) -> Result<(), String> {
        let expected = headings(&lesson.locale);
        let body = &lesson.body;
        let lead = body.split("\n## ").next().unwrap_or_default().trim_start();
        if lead.is_empty() || lead.starts_with(['#', '>']) {
            return Err("the body must open with a lead paragraph".into());
        }
        if body.contains('\u{2014}') {
            return Err("write the sentence without an em dash".into());
        }
        if body.contains("> [!OBJECTIVES]") {
            return Err("open on the case, not on a list of objectives".into());
        }
        let outline = outline(body);
        let mut sections = outline.iter().filter(|(level, _)| *level == 2);
        let (_, first) = sections.next().ok_or("the lesson has no sections")?;
        if expected.what.iter().any(|prefix| first.starts_with(prefix)) {
            return Err(format!("`{first}` opens with a definition"));
        }
        for (_, heading) in &outline {
            let template = [
                expected.real_life,
                expected.exam,
                expected.fundamentals,
                expected.check,
                expected.summary,
            ];
            if template.contains(heading) {
                return Err(format!("`{heading}` names a template, not the content"));
            }
        }
        if body.matches("> [!PAUSE] ").count() < 4 {
            return Err("ask at least four questions before their answers".into());
        }
        let visuals = ["](asset:", "\n```simulation", "\n```chart"];
        if visuals
            .iter()
            .map(|v| body.matches(v).count())
            .sum::<usize>()
            < 2
        {
            return Err("show the idea in at least two figures, charts or simulations".into());
        }
        if body.split_whitespace().count() < 3_500 {
            return Err("below the depth floor of 3,500 words".into());
        }
        let lines: Vec<&str> = body.lines().collect();
        let mut fence: Option<&str> = None;
        for (index, line) in lines.iter().enumerate() {
            let next = lines.get(index + 1).copied().unwrap_or_default();
            if let Some(asset) = line.strip_prefix("![")
                && !asset.contains(" \"")
            {
                return Err(format!("figure without a caption: {line}"));
            }
            match fence {
                None if line.starts_with("```") => fence = Some(line),
                Some(opening) if line.trim_end() == "```" => {
                    fence = None;
                    // A flow's first line is its caption, and a command
                    // shares the caption of the output right below it.
                    if !opening.starts_with("```flow")
                        && !next.starts_with(": ")
                        && !next.starts_with("```")
                    {
                        return Err(format!("line {}: block without a caption", index + 1));
                    }
                }
                None if line.starts_with('|')
                    && !next.starts_with('|')
                    && !next.starts_with(": ") =>
                {
                    return Err(format!("line {}: table without a caption", index + 1));
                }
                _ => {}
            }
        }
        Ok(())
    }

    #[test]
    fn rewritten_lessons_follow_the_arc_in_both_locales() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        // Newest revision per (program, lesson, locale).
        let mut newest: BTreeMap<(String, String, String), LessonDraft> = BTreeMap::new();
        let mut listed = Vec::new();
        let mut discovery = std::collections::BTreeSet::new();
        for vendor in fs::read_dir(&root).unwrap() {
            for program in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let program = program.unwrap().path();
                let Ok(document) = fs::read_to_string(program.join("narrative.json")) else {
                    continue;
                };
                let rewritten: Rewritten = serde_json::from_str(&document)
                    .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
                for entry in fs::read_dir(program.join("lessons")).unwrap() {
                    let path = entry.unwrap().path();
                    let lesson: LessonDraft =
                        serde_json::from_str(&fs::read_to_string(&path).unwrap())
                            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    if rewritten.discovery.contains(&lesson.lesson) {
                        discovery.insert((lesson.program.clone(), lesson.lesson.clone()));
                    } else if !rewritten.all && !rewritten.lessons.contains(&lesson.lesson) {
                        continue;
                    }
                    let key = (
                        lesson.program.clone(),
                        lesson.lesson.clone(),
                        lesson.locale.clone(),
                    );
                    if newest
                        .get(&key)
                        .is_none_or(|current| current.revision < lesson.revision)
                    {
                        newest.insert(key, lesson);
                    }
                }
                listed.extend(
                    rewritten
                        .lessons
                        .into_iter()
                        .chain(rewritten.discovery)
                        .map(|lesson| (program.clone(), lesson)),
                );
            }
        }
        let mut failures = Vec::new();
        for ((program, lesson, locale), edition) in &newest {
            let form = if discovery.contains(&(program.clone(), lesson.clone())) {
                check_discovery(edition)
            } else {
                check(edition)
            };
            if let Err(reason) = form {
                failures.push(format!(
                    "{program}/{lesson} r{} {locale}: {reason}",
                    edition.revision
                ));
            }
            let other = if locale == "en-US" { "pt-BR" } else { "en-US" };
            let counterpart = newest.get(&(program.clone(), lesson.clone(), other.to_owned()));
            if counterpart.is_none_or(|counterpart| counterpart.revision != edition.revision) {
                failures.push(format!(
                    "{program}/{lesson} r{} {locale}: no {other} edition at the same revision",
                    edition.revision
                ));
            }
        }
        for (program, lesson) in listed {
            if !newest.keys().any(|(_, l, _)| *l == lesson) {
                failures.push(format!(
                    "{}: lists unknown lesson {lesson}",
                    program.display()
                ));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn the_arc_check_rejects_a_reference_style_lesson() {
        let lesson = LessonDraft {
            program: "cka".into(),
            curriculum_version: "1.37".into(),
            objective: "workloads-1".into(),
            lesson: "x".into(),
            revision: 1,
            locale: "en-US".into(),
            title: "X".into(),
            body: "Lead.\n\n> [!OBJECTIVES]\n> - Do it.\n\n## Foundations\n\nText.\n\n## Exam notes\n\nText.".into(),
            sources: vec![],
        };
        assert!(check(&lesson).unwrap_err().contains("what the subject is"));
        let arc = "Lead.\n\n> [!OBJECTIVES]\n> - Do it.\n\n## What X is\n\nA.\n\n## In real life\n\n### One\n\nB.\n\n### Two\n\nC.\n\n## What the exam asks\n\n### Fundamentals you must master\n\nD.\n\n## Check your understanding\n\n1. Q?\n\n## Summary\n\nE.";
        let lesson = LessonDraft {
            body: arc.into(),
            ..lesson
        };
        assert_eq!(check(&lesson), Ok(()));
        let one_story = arc.replace("### Two\n\nC.\n\n", "");
        let lesson = LessonDraft {
            body: one_story,
            ..lesson
        };
        assert!(check(&lesson).unwrap_err().contains("two stories"));
    }

    #[test]
    fn the_discovery_check_wants_a_case_questions_and_captions() {
        let good = "Two Pods broke and nobody noticed.\n\n## The mistake\n\n```bash\ntrue\n```\n```console\nok\n```\n: It worked.\n\n![Stacks](asset:a.svg \"The floor held.\")\n\n![Line](asset:b.svg \"It stopped.\")\n\n| a |\n|---|\n| b |\n: One row.\n\n> [!PAUSE] How many?\n> Five.";
        let good = &format!(
            "{good}{}\n\n{}",
            "\n\n> [!PAUSE] And then?\n> Five.".repeat(3),
            "word ".repeat(3_500)
        );
        let lesson = |body: String| LessonDraft {
            program: "cka".into(),
            curriculum_version: "1.37".into(),
            objective: "workloads-1".into(),
            lesson: "x".into(),
            revision: 1,
            locale: "en-US".into(),
            title: "X".into(),
            body,
            sources: vec![],
        };
        assert_eq!(check_discovery(&lesson(good.into())), Ok(()));
        for (from, to, reason) in [
            ("## The mistake", "## What a rollout is", "definition"),
            ("## The mistake", "## Summary", "template"),
            ("\n: It worked.", "", "block without a caption"),
            ("\n: One row.", "", "table without a caption"),
            (" \"The floor held.\"", "", "figure without a caption"),
            ("[!PAUSE]", "[!NOTE]", "question"),
            ("(asset:b.svg", "(https://b", "two figures"),
            ("word word word", "word", "depth floor"),
        ] {
            let error = check_discovery(&lesson(if from.starts_with("word") {
                good.replace(from, to)
            } else {
                good.replacen(from, to, 1)
            }))
            .unwrap_err();
            assert!(error.contains(reason), "{from}: {error}");
        }
    }
}
