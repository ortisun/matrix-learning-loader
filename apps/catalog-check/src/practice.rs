use learning_domain::assessment::{
    SINGLE_CHOICE_EXACT_POLICY, SingleChoiceEvaluator, SingleChoiceGrading, SingleChoicePrompt,
};
use learning_domain::authoring::{
    is_https_reference, referenced_question_figures, validate_question_figure,
};
use serde::Deserialize;
use sqlx::PgPool;
use std::{env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    program: String,
    curriculum_version: String,
    objective: String,
    revision: i32,
    locale: String,
    prompt: SingleChoicePrompt,
    grading: SingleChoiceGrading,
    references: Vec<String>,
}

fn load(path: &Path) -> Result<Draft> {
    let draft: Draft = serde_json::from_str(&fs::read_to_string(path)?)?;
    if draft.revision < 1
        || !matches!(draft.locale.as_str(), "en-US" | "pt-BR")
        || draft.references.is_empty()
        || draft.references.len() > 32
        || draft
            .references
            .iter()
            .any(|reference| !is_https_reference(reference))
    {
        return Err("invalid assessment revision, locale or references".into());
    }
    SingleChoiceEvaluator::new(draft.prompt.clone(), draft.grading.clone())?;
    Ok(draft)
}

pub async fn import(path: &Path) -> Result<()> {
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    import_with(&pool, path).await
}

/// Import every question of a directory over one connection pool; the
/// per-file rules are the same as `import`, and the first failure stops.
pub async fn import_dir(directory: &Path) -> Result<()> {
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let files = crate::json_files(directory)?;
    for path in &files {
        import_with(&pool, path)
            .await
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    println!(
        "Imported {} assessment drafts from {}",
        files.len(),
        directory.display()
    );
    Ok(())
}

/// Store which questions belong to each lesson, from the package's
/// `lesson-questions.json`: `{"lesson id": ["question id", ...]}`.
pub async fn link_lessons(package: &Path) -> Result<()> {
    let coverage: serde_json::Value =
        serde_json::from_slice(&fs::read(package.join("coverage.json"))?)?;
    let links = fs::read_to_string(package.join("lesson-questions.json"))?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String =
        sqlx::query_scalar("SELECT assessment.store_lesson_items($1,$2,$3::jsonb)")
            .bind(coverage["program"].as_str())
            .bind(coverage["version"].as_str())
            .bind(links)
            .fetch_one(&pool)
            .await?;
    match status.as_str() {
        "stored" => {}
        "unknown" => {
            return Err("a lesson or question is missing, or they have different topics".into());
        }
        _ => return Err("invalid lesson questions".into()),
    }
    println!("Linked questions to lessons in {}", package.display());
    Ok(())
}

/// Store the reading order of a package's lessons, from `lesson-order.json`:
/// `["lesson id", ...]`.
pub async fn order_lessons(package: &Path) -> Result<()> {
    let coverage: serde_json::Value =
        serde_json::from_slice(&fs::read(package.join("coverage.json"))?)?;
    let order = fs::read_to_string(package.join("lesson-order.json"))?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String = sqlx::query_scalar("SELECT content.store_lesson_order($1,$2,$3::jsonb)")
        .bind(coverage["program"].as_str())
        .bind(coverage["version"].as_str())
        .bind(order)
        .fetch_one(&pool)
        .await?;
    match status.as_str() {
        "stored" => {}
        "unknown" => return Err("the order names a lesson that is not stored".into()),
        _ => return Err("invalid lesson order".into()),
    }
    println!("Ordered lessons in {}", package.display());
    Ok(())
}

/// Store the lessons another lesson replaces, from `retired-lessons.json`:
/// `{"old lesson id": "new lesson id"}`.
pub async fn retire_lessons(package: &Path) -> Result<()> {
    let coverage: serde_json::Value =
        serde_json::from_slice(&fs::read(package.join("coverage.json"))?)?;
    let retired = fs::read_to_string(package.join("retired-lessons.json"))?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String =
        sqlx::query_scalar("SELECT content.store_retired_lessons($1,$2,$3::jsonb)")
            .bind(coverage["program"].as_str())
            .bind(coverage["version"].as_str())
            .bind(retired)
            .fetch_one(&pool)
            .await?;
    match status.as_str() {
        "stored" => {}
        "unknown" => {
            return Err(
                "a retired lesson is not stored, or its replacement is not approved".into(),
            );
        }
        _ => return Err("invalid retired lessons".into()),
    }
    println!("Retired lessons in {}", package.display());
    Ok(())
}

/// Store which lessons a laboratory practises, from `lesson-labs.json`:
/// `{"lesson id": ["laboratory id", ...]}`.
pub async fn link_labs(package: &Path) -> Result<()> {
    let coverage: serde_json::Value =
        serde_json::from_slice(&fs::read(package.join("coverage.json"))?)?;
    let links = fs::read_to_string(package.join("lesson-labs.json"))?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String = sqlx::query_scalar("SELECT simulation.store_lesson_labs($1,$2,$3::jsonb)")
        .bind(coverage["program"].as_str())
        .bind(coverage["version"].as_str())
        .bind(links)
        .fetch_one(&pool)
        .await?;
    match status.as_str() {
        "stored" => {}
        "unknown" => {
            return Err("a lesson or laboratory is missing, or they have different topics".into());
        }
        _ => return Err("invalid lesson laboratories".into()),
    }
    println!("Linked laboratories to lessons in {}", package.display());
    Ok(())
}

/// The figures a stem references, read from the package's `assets/`
/// directory next to `questions/` and checked before anything is stored.
fn figures(path: &Path, stem: &str) -> Result<Vec<(String, &'static str, Vec<u8>)>> {
    let names = referenced_question_figures(stem);
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let assets = path
        .parent()
        .and_then(Path::parent)
        .ok_or("question file must be inside a package questions/ directory")?
        .join("assets");
    names
        .into_iter()
        .map(|name| {
            let bytes = fs::read(assets.join(&name))
                .map_err(|_| format!("missing figure assets/{name}"))?;
            let media = validate_question_figure(&name, &bytes)
                .map_err(|reason| format!("figure {name}: {reason}"))?;
            Ok((name, media, bytes))
        })
        .collect()
}

async fn import_with(pool: &PgPool, path: &Path) -> Result<()> {
    let draft = load(path)?;
    let figures = figures(path, &draft.prompt.stem)?;
    let key = draft.grading.import_material();
    let material = serde_json::json!({
        "stem": draft.prompt.stem, "options": draft.prompt.options, "references": draft.references,
        "correct_option_id": key.correct_option_id, "correct_feedback": key.correct_feedback,
        "incorrect_feedback": key.incorrect_feedback
    });
    let status: String = sqlx::query_scalar(
        "SELECT status FROM assessment.store_practice_draft($1,$2,$3,$4,$5,$6,$7::jsonb)",
    )
    .bind(&draft.program)
    .bind(&draft.curriculum_version)
    .bind(&draft.objective)
    .bind(&draft.prompt.id)
    .bind(draft.revision)
    .bind(&draft.locale)
    .bind(material.to_string())
    .fetch_one(pool)
    .await?;
    match status.as_str() {
        "created" | "replayed" => {}
        "conflict" => return Err("assessment revision already contains different material".into()),
        "invalid" => return Err("invalid assessment draft".into()),
        _ => return Err("unexpected assessment import status".into()),
    }
    for (name, media, bytes) in &figures {
        let status: String =
            sqlx::query_scalar("SELECT assessment.attach_item_figure($1,$2,$3,$4,$5,$6,$7,$8,$9)")
                .bind(&draft.program)
                .bind(&draft.curriculum_version)
                .bind(&draft.objective)
                .bind(&draft.prompt.id)
                .bind(draft.revision)
                .bind(&draft.locale)
                .bind(name)
                .bind(media)
                .bind(bytes)
                .fetch_one(pool)
                .await?;
        match status.as_str() {
            "created" | "replayed" => {}
            "conflict" => return Err(format!("figure {name} already holds other bytes").into()),
            "approved" => {
                return Err(
                    format!("figure {name} cannot be added to an approved question").into(),
                );
            }
            _ => return Err(format!("figure {name} was rejected").into()),
        }
    }
    println!(
        "Imported assessment draft {} revision {} ({})",
        draft.prompt.id, draft.revision, draft.locale
    );
    Ok(())
}

async fn matches_import(draft: &Draft, db: &mut sqlx::PgConnection) -> Result<bool> {
    let options = serde_json::to_string(&draft.prompt.options)?;
    let key = draft.grading.import_material();
    let matched = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(
             SELECT FROM assessment.item_version i JOIN assessment.item_key k
                   USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
              WHERE i.program_id=$1 AND i.curriculum_version=$2 AND i.objective_id=$3 AND i.item_id=$4
                AND i.revision=$5 AND i.locale=$6 AND i.stem=$7 AND i.options=$8::jsonb
                AND i.policy=$9 AND i.authoritative_references=$10
                AND k.correct_option_id=$11 AND k.correct_feedback=$12 AND k.incorrect_feedback=$13
         )",
    )
    .bind(&draft.program).bind(&draft.curriculum_version).bind(&draft.objective)
    .bind(&draft.prompt.id).bind(draft.revision).bind(&draft.locale)
    .bind(&draft.prompt.stem).bind(options).bind(SINGLE_CHOICE_EXACT_POLICY).bind(&draft.references)
    .bind(key.correct_option_id).bind(key.correct_feedback).bind(key.incorrect_feedback)
    .fetch_one(db).await?;
    Ok(matched)
}

pub async fn approve(path: &Path, rationale: &str) -> Result<()> {
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    approve_with(&pool, path, rationale).await
}

/// Approve every question of a directory over one connection pool, each
/// against exactly the imported material, as `approve` does for one file.
pub async fn approve_dir(directory: &Path, rationale: &str) -> Result<()> {
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let files = crate::json_files(directory)?;
    for path in &files {
        approve_with(&pool, path, rationale)
            .await
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    println!(
        "Reviewed {} assessments from {}",
        files.len(),
        directory.display()
    );
    Ok(())
}

async fn approve_with(pool: &PgPool, path: &Path, rationale: &str) -> Result<()> {
    let draft = load(path)?;
    let rationale = rationale.trim();
    if rationale.is_empty() || rationale.chars().count() > 8192 {
        return Err(
            "expected a nonempty assessment review rationale of at most 8192 characters".into(),
        );
    }
    let mut tx = pool.begin().await?;
    if !matches_import(&draft, &mut tx).await? {
        return Err("reviewed file does not match the imported assessment draft".into());
    }
    let inserted = sqlx::query(
        "INSERT INTO assessment.approval(
            program_id,curriculum_version,objective_id,item_id,revision,locale,rationale
         ) VALUES($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
    )
    .bind(&draft.program)
    .bind(&draft.curriculum_version)
    .bind(&draft.objective)
    .bind(&draft.prompt.id)
    .bind(draft.revision)
    .bind(&draft.locale)
    .bind(rationale)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    if inserted == 1 {
        println!(
            "Approved assessment {} revision {} ({})",
            draft.prompt.id, draft.revision, draft.locale
        );
    } else {
        println!(
            "Assessment {} revision {} ({}) was already approved",
            draft.prompt.id, draft.revision, draft.locale
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_package_question_loads_and_targets_a_listed_objective() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut true_false = 0;
        for vendor in fs::read_dir(&root).unwrap() {
            for program in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let program = program.unwrap().path();
                let coverage: serde_json::Value = serde_json::from_str(
                    &fs::read_to_string(program.join("coverage.json")).unwrap(),
                )
                .unwrap();
                let objectives: BTreeSet<&str> = coverage["domains"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|domain| domain["objectives"].as_array().unwrap())
                    .map(|objective| objective["id"].as_str().unwrap())
                    .collect();
                let Ok(entries) = fs::read_dir(program.join("questions")) else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    let draft =
                        load(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    assert_eq!(draft.program, coverage["program"], "{}", path.display());
                    assert_eq!(
                        draft.curriculum_version,
                        coverage["version"],
                        "{}",
                        path.display()
                    );
                    assert!(
                        objectives.contains(draft.objective.as_str()),
                        "{}",
                        path.display()
                    );
                    if draft.prompt.id.starts_with("caderno-publico-") {
                        let paper_link = format!("]({})", draft.references[0]);
                        assert!(
                            draft.prompt.stem.contains(&paper_link),
                            "guided question must link to its source paper before grading: {}",
                            path.display()
                        );
                    }
                    if learning_domain::net_scoring::is_true_false(
                        draft.prompt.options.iter().map(|option| option.id.as_str()),
                    ) {
                        true_false += 1;
                    }
                }
            }
        }
        assert!(
            true_false >= 20,
            "the concurso package has true/false items"
        );
    }

    #[test]
    fn aws_security_practice_can_be_answered_without_an_external_exam_paper() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../content/programs/aws/security-specialty/questions");
        for path in crate::json_files(&directory).unwrap() {
            let draft = load(&path).unwrap();
            assert!(
                draft.prompt.options.iter().all(|option| {
                    option.text.len() > 1 || !option.text.eq_ignore_ascii_case(&option.id)
                }),
                "provide the answer choices in Matrix: {}",
                path.display()
            );
        }
    }

    /// A learner should not be able to find the key by its length: by picking
    /// the longest or the shortest option, or by ruling either one out. With
    /// four options chance gives about 25%, so each objective with enough
    /// questions must keep both shares between 10% and 30%.
    #[test]
    fn option_length_does_not_give_away_the_key() {
        use std::collections::BTreeMap;
        const MIN_QUESTIONS: usize = 20;
        const MIN_PERCENT: usize = 10;
        const MAX_PERCENT: usize = 30;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut failures = Vec::new();
        for vendor in fs::read_dir(&root).unwrap() {
            for program in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let program = program.unwrap().path();
                let Ok(entries) = fs::read_dir(program.join("questions")) else {
                    continue;
                };
                // Learners see only the highest approved revision of a question.
                let mut latest: BTreeMap<(String, String, String), Draft> = BTreeMap::new();
                for entry in entries {
                    let path = entry.unwrap().path();
                    let draft = load(&path).unwrap();
                    let key = (
                        draft.objective.clone(),
                        draft.locale.clone(),
                        draft.prompt.id.clone(),
                    );
                    if latest
                        .get(&key)
                        .is_none_or(|current| current.revision < draft.revision)
                    {
                        latest.insert(key, draft);
                    }
                }
                let mut tally: BTreeMap<(String, String), [usize; 3]> = BTreeMap::new();
                for ((objective, locale, _), draft) in &latest {
                    let lengths: Vec<(usize, bool)> = draft
                        .prompt
                        .options
                        .iter()
                        .map(|option| {
                            (
                                option.text.chars().count(),
                                option.id == draft.grading.import_material().correct_option_id,
                            )
                        })
                        .collect();
                    // Guided questions display the alternatives in the source paper.
                    // The answer letters alone have no meaningful length distribution.
                    let answer_letters = draft
                        .prompt
                        .options
                        .iter()
                        .all(|option| matches!(option.text.as_bytes(), [b'A'..=b'F']));
                    // A question transcribed from a public exam keeps the board's
                    // alternatives; their lengths are not ours to balance.
                    let transcribed =
                        draft.prompt.stem.lines().next().is_some_and(|line| {
                            line.starts_with("**") && line.contains(" · questão ")
                        });
                    if lengths.len() < 3 || answer_letters || transcribed {
                        continue;
                    }
                    let key = lengths.iter().find(|(_, correct)| *correct).unwrap().0;
                    let longest = lengths.iter().map(|(length, _)| *length).max().unwrap();
                    let shortest = lengths.iter().map(|(length, _)| *length).min().unwrap();
                    let only = |target: usize| {
                        lengths
                            .iter()
                            .filter(|(length, _)| *length == target)
                            .count()
                            == 1
                    };
                    let counts = tally
                        .entry((objective.clone(), locale.clone()))
                        .or_default();
                    counts[0] += 1;
                    counts[1] += usize::from(key == longest && only(longest));
                    counts[2] += usize::from(key == shortest && only(shortest));
                }
                for ((objective, locale), [total, longest, shortest]) in tally {
                    let outside = |count: usize| {
                        count * 100 > total * MAX_PERCENT || count * 100 < total * MIN_PERCENT
                    };
                    if total >= MIN_QUESTIONS && (outside(longest) || outside(shortest)) {
                        failures.push(format!(
                            "{} {objective} {locale}: key longest {longest}/{total}, shortest {shortest}/{total}",
                            program.display()
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// In true/false (certo/errado) items, always answering the same way must
    /// not pay off: each objective with enough items keeps the share of
    /// `certo` keys between 40% and 60%.
    #[test]
    fn true_false_keys_are_balanced() {
        use std::collections::BTreeMap;
        const MIN_ITEMS: usize = 20;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut failures = Vec::new();
        for vendor in fs::read_dir(&root).unwrap() {
            for program in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let program = program.unwrap().path();
                let Ok(entries) = fs::read_dir(program.join("questions")) else {
                    continue;
                };
                // Learners see only the highest approved revision of an item.
                let mut latest: BTreeMap<(String, String, String), Draft> = BTreeMap::new();
                for entry in entries {
                    let draft = load(&entry.unwrap().path()).unwrap();
                    let key = (
                        draft.objective.clone(),
                        draft.locale.clone(),
                        draft.prompt.id.clone(),
                    );
                    if latest
                        .get(&key)
                        .is_none_or(|current| current.revision < draft.revision)
                    {
                        latest.insert(key, draft);
                    }
                }
                let mut tally: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
                for ((objective, locale, _), draft) in &latest {
                    if !learning_domain::net_scoring::is_true_false(
                        draft.prompt.options.iter().map(|option| option.id.as_str()),
                    ) {
                        continue;
                    }
                    let counts = tally
                        .entry((objective.clone(), locale.clone()))
                        .or_default();
                    counts.0 += 1;
                    counts.1 +=
                        usize::from(draft.grading.import_material().correct_option_id == "certo");
                }
                for ((objective, locale), (total, certo)) in tally {
                    if total >= MIN_ITEMS && (certo * 100 < total * 40 || certo * 100 > total * 60)
                    {
                        failures.push(format!(
                            "{} {objective} {locale}: {certo}/{total} items are certo",
                            program.display()
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn cks_question_editions_keep_the_same_choices_and_grading_key() {
        let directory =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs/cncf/cks/questions");
        for entry in fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let draft = load(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let translation_locale = if draft.locale == "en-US" {
                "pt-BR"
            } else {
                "en-US"
            };
            // Editions pair by file name, so `<id>-r2.en-US.json` pairs with
            // `<id>-r2.pt-BR.json` rather than with revision 1.
            let file_name = path.file_name().unwrap().to_str().unwrap();
            let stem = file_name
                .strip_suffix(&format!(".{}.json", draft.locale))
                .unwrap_or_else(|| panic!("{file_name} does not end with its locale"));
            let translation_path = directory.join(format!("{stem}.{translation_locale}.json"));
            let translation = load(&translation_path)
                .unwrap_or_else(|error| panic!("{}: {error}", translation_path.display()));

            assert_eq!(translation.locale, translation_locale);
            assert_eq!(draft.program, translation.program);
            assert_eq!(draft.curriculum_version, translation.curriculum_version);
            assert_eq!(draft.objective, translation.objective);
            assert_eq!(draft.revision, translation.revision);
            assert_eq!(draft.prompt.id, translation.prompt.id);
            assert_eq!(
                draft
                    .prompt
                    .options
                    .iter()
                    .map(|option| &option.id)
                    .collect::<BTreeSet<_>>(),
                translation
                    .prompt
                    .options
                    .iter()
                    .map(|option| &option.id)
                    .collect::<BTreeSet<_>>(),
                "option identifiers differ for {}",
                draft.prompt.id,
            );
            assert_eq!(
                draft.grading.import_material().correct_option_id,
                translation.grading.import_material().correct_option_id,
                "grading key differs for {}",
                draft.prompt.id
            );
        }
    }
}
