use learning_domain::{kubernetes_exam, kubernetes_task};
use learning_lab::authoring::{Document, MAX_DRAFT_BYTES, MAX_STORED_DOCUMENT_BYTES, valid_scope};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{
    collections::HashSet,
    env,
    error::Error,
    fs::{self, File},
    io::Read,
    path::{Component, Path},
};
use uuid::{Builder, Uuid};

const MANIFEST_LIMIT: usize = 64 * 1024;
const MAX_SCENARIOS: usize = 128;
const ID_DOMAIN: &[u8] = b"matrix-learning-loader/scenario-package-id/v1";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format_version: u32,
    curriculum_version: String,
    scenarios: Vec<ManifestScenario>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestScenario {
    file: String,
    ttl_seconds: i32,
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct ScenarioKey {
    curriculum: String,
    objective: String,
    scenario: String,
    version: u32,
}

struct PreparedScenario {
    id: Uuid,
    objective: String,
    ttl_seconds: i32,
    document: serde_json::Value,
}

struct Package {
    program: Uuid,
    curriculum: String,
    scenarios: Vec<PreparedScenario>,
}

struct Adoption {
    program: Uuid,
    scenario: Uuid,
    curriculum: String,
    ttl_seconds: i32,
    document: serde_json::Value,
}

pub(crate) async fn import(program: &str, path: &Path) -> Result<()> {
    // Resolve and validate the entire passive package before opening a database
    // connection or beginning a transaction.
    let package = load(program, path)?;
    let token = session_token()?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let mut transaction = pool.begin().await?;
    let mut created = 0_usize;
    let mut replayed = 0_usize;
    for scenario in &package.scenarios {
        let status: String = match sqlx::query_scalar(
            "SELECT simulation.author_store_scenario(
                $1,$2::uuid,$3::uuid,$4,$5,$6,$7::text::jsonb
             )",
        )
        .bind(&token)
        .bind(package.program.to_string())
        .bind(scenario.id.to_string())
        .bind(&package.curriculum)
        .bind(&scenario.objective)
        .bind(scenario.ttl_seconds)
        .bind(scenario.document.to_string())
        .fetch_one(&mut *transaction)
        .await
        {
            Ok(status) => status,
            Err(error) => {
                let _ = transaction.rollback().await;
                return Err(error.into());
            }
        };
        match status.as_str() {
            "created" => created += 1,
            "replayed" => replayed += 1,
            _ => {
                transaction.rollback().await?;
                return Err(status_error("scenario package", &status));
            }
        }
    }
    transaction.commit().await?;
    println!(
        "Stored {} scenario revisions for {} curriculum {}: {} created, {} reused",
        package.scenarios.len(),
        package.program,
        package.curriculum,
        created,
        replayed
    );
    Ok(())
}

pub(crate) async fn adopt(
    program: &str,
    curriculum: &str,
    scenario: &str,
    ttl_seconds: i32,
    path: &Path,
) -> Result<()> {
    // Keep legacy adoption on the same typed, passive authoring boundary as a
    // package import. No credentials or database connection are used until the
    // exact local document and all caller scope are valid.
    let adoption = load_adoption(program, curriculum, scenario, ttl_seconds, path)?;
    let token = session_token()?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String = sqlx::query_scalar(
        "SELECT simulation.adopt_legacy_scenario(
            $1,$2::uuid,$3::uuid,$4,$5,$6::text::jsonb
         )",
    )
    .bind(&token)
    .bind(adoption.program.to_string())
    .bind(adoption.scenario.to_string())
    .bind(&adoption.curriculum)
    .bind(adoption.ttl_seconds)
    .bind(adoption.document.to_string())
    .fetch_one(&pool)
    .await?;
    match status.as_str() {
        "created" => println!("Adopted legacy scenario {}", adoption.scenario),
        "replayed" => println!("Legacy scenario {} was already adopted", adoption.scenario),
        _ => return Err(status_error("legacy scenario adoption", &status)),
    }
    Ok(())
}

fn load(program: &str, path: &Path) -> Result<Package> {
    let program = Uuid::parse_str(program)?;
    if program.is_nil() {
        return Err("scenario package requires a non-nil program UUID".into());
    }
    let manifest_path = fs::canonicalize(path)?;
    let manifest = parse_manifest(&read_bounded(&manifest_path, MANIFEST_LIMIT, "manifest")?)?;
    let package_directory = manifest_path
        .parent()
        .ok_or("scenario package manifest has no parent directory")?;
    let mut keys = HashSet::with_capacity(manifest.scenarios.len());
    let mut scenarios = Vec::with_capacity(manifest.scenarios.len());
    for entry in manifest.scenarios {
        let relative = safe_relative_path(&entry.file)?;
        let candidate = fs::canonicalize(package_directory.join(relative))?;
        if !candidate.starts_with(package_directory) {
            return Err("scenario path escapes its package directory".into());
        }
        let raw = read_bounded(&candidate, MAX_DRAFT_BYTES, "scenario")?;
        let text = String::from_utf8(raw)?;
        let task_directory = candidate.parent().ok_or("scenario file has no folder")?;
        let document = load_document(&text, |file| {
            let relative = safe_relative_task_path(file)?;
            let path = fs::canonicalize(task_directory.join(relative))?;
            if !path.starts_with(package_directory) {
                return Err("an exam task escapes its package directory".into());
            }
            String::from_utf8(read_bounded(&path, MAX_DRAFT_BYTES, "exam task")?)
                .map_err(Into::into)
        })?;
        if document
            .ttl_seconds
            .is_some_and(|ttl| i64::from(ttl) != i64::from(entry.ttl_seconds))
        {
            return Err(
                "a kubernetes task's or exam's package TTL must equal its ttl_seconds".into(),
            );
        }
        let key = ScenarioKey {
            curriculum: manifest.curriculum_version.clone(),
            objective: document.objective.clone(),
            scenario: document.id.clone(),
            version: document.version,
        };
        if !keys.insert(key.clone()) {
            return Err("scenario package contains a duplicate revision key".into());
        }
        scenarios.push(PreparedScenario {
            id: scenario_id(program, &key),
            objective: document.objective,
            ttl_seconds: entry.ttl_seconds,
            document: document.value,
        });
    }
    scenarios.sort_by_key(|scenario| scenario.id);
    Ok(Package {
        program,
        curriculum: manifest.curriculum_version,
        scenarios,
    })
}

struct LoadedDocument {
    id: String,
    version: u32,
    objective: String,
    ttl_seconds: Option<u32>,
    value: serde_json::Value,
}

/// Exam manifests name their task files with `..` to reach the program's labs.
fn safe_relative_task_path(value: &str) -> Result<&Path> {
    let path = Path::new(value);
    if value.is_empty()
        || value.contains('\0')
        || path.is_absolute()
        || !path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::ParentDir))
    {
        return Err("exam task paths must be relative".into());
    }
    Ok(path)
}

/// Largest composed exam document (ADR 0019).
const MAX_EXAM_BYTES: usize = 1024 * 1024;

/// A package scenario is a container document, a Kubernetes task
/// (`kubernetes-task/v1`, ADR 0018) or an exam manifest composed into a
/// `kubernetes-exam/v1` document (ADR 0019); `read_task` reads a task file
/// named by an exam manifest.
fn load_document(
    text: &str,
    mut read_task: impl FnMut(&str) -> Result<String>,
) -> Result<LoadedDocument> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    if value.get("format").and_then(serde_json::Value::as_str)
        == Some(kubernetes_exam::MANIFEST_FORMAT)
    {
        let manifest: kubernetes_exam::ExamManifest = serde_json::from_value(value)?;
        let exam = kubernetes_exam::compose(manifest, |file| -> Result<kubernetes_task::Task> {
            Ok(serde_json::from_str(&read_task(file)?)?)
        })?;
        exam.validate()?;
        let value = serde_json::to_value(&exam)?;
        if !valid_scope(&exam.objective) || value.to_string().len() > MAX_EXAM_BYTES {
            return Err("invalid exam scope or size".into());
        }
        return Ok(LoadedDocument {
            id: exam.id,
            version: exam.version,
            objective: exam.objective,
            ttl_seconds: Some(exam.ttl_seconds),
            value,
        });
    }
    if value.get("format").and_then(serde_json::Value::as_str) == Some(kubernetes_task::FORMAT) {
        let task: kubernetes_task::Task = serde_json::from_value(value.clone())?;
        task.validate()?;
        if !valid_scope(&task.objective) || text.len() > MAX_STORED_DOCUMENT_BYTES {
            return Err("invalid kubernetes task scope or size".into());
        }
        return Ok(LoadedDocument {
            id: task.id,
            version: task.version,
            objective: task.objective,
            ttl_seconds: Some(task.ttl_seconds),
            value,
        });
    }
    let document = Document::load(text)?;
    Ok(LoadedDocument {
        id: document.id,
        version: document.version,
        objective: document.objective,
        ttl_seconds: None,
        value: document.value,
    })
}

fn load_adoption(
    program: &str,
    curriculum: &str,
    scenario: &str,
    ttl_seconds: i32,
    path: &Path,
) -> Result<Adoption> {
    let program = Uuid::parse_str(program)?;
    let scenario = Uuid::parse_str(scenario)?;
    if program.is_nil()
        || scenario.is_nil()
        || !valid_scope(curriculum)
        || !(5..=7200).contains(&ttl_seconds)
    {
        return Err("invalid legacy scenario adoption scope".into());
    }
    let raw = read_bounded(path, MAX_STORED_DOCUMENT_BYTES, "legacy scenario")?;
    let text = String::from_utf8(raw)?;
    let document = Document::load(&text)?;
    Ok(Adoption {
        program,
        scenario,
        curriculum: curriculum.to_owned(),
        ttl_seconds,
        document: document.value,
    })
}

fn parse_manifest(raw: &[u8]) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_slice(raw)?;
    if manifest.format_version != 1
        || manifest.scenarios.is_empty()
        || manifest.scenarios.len() > MAX_SCENARIOS
        || !valid_scope(&manifest.curriculum_version)
        || manifest.curriculum_version.trim() != manifest.curriculum_version
    {
        return Err("invalid scenario package manifest".into());
    }
    for scenario in &manifest.scenarios {
        safe_relative_path(&scenario.file)?;
        if !(5..=7200).contains(&scenario.ttl_seconds) {
            return Err("scenario package TTL must be 5 to 7200 seconds".into());
        }
    }
    Ok(manifest)
}

fn safe_relative_path(value: &str) -> Result<&Path> {
    let path = Path::new(value);
    if value.is_empty()
        || value.contains('\0')
        || path.is_absolute()
        || !path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err("scenario package paths must be plain relative paths".into());
    }
    Ok(path)
}

fn read_bounded(path: &Path, limit: usize, kind: &str) -> Result<Vec<u8>> {
    let allowed = |metadata: &fs::Metadata| metadata.is_file() && metadata.len() <= limit as u64;
    let invalid_input = || format!("{kind} must be a regular file of at most {limit} bytes");
    // Reject special files before open, which can block on a named pipe.
    if !allowed(&fs::metadata(path)?) {
        return Err(invalid_input().into());
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !allowed(&metadata) {
        return Err(invalid_input().into());
    }
    let mut bytes = Vec::with_capacity((metadata.len() as usize).min(limit));
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(format!("{kind} exceeded its size limit while reading").into());
    }
    Ok(bytes)
}

fn scenario_id(program: Uuid, key: &ScenarioKey) -> Uuid {
    let mut digest = Sha256::new();
    digest.update(ID_DOMAIN);
    for field in [
        program.to_string(),
        key.curriculum.clone(),
        key.objective.clone(),
        key.scenario.clone(),
        key.version.to_string(),
    ] {
        let bytes = field.as_bytes();
        digest.update(
            u32::try_from(bytes.len())
                .expect("bounded identity field")
                .to_be_bytes(),
        );
        digest.update(bytes);
    }
    let digest = digest.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    Builder::from_custom_bytes(bytes).into_uuid()
}

fn session_token() -> Result<String> {
    env::var("MATRIX_SESSION_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "MATRIX_SESSION_TOKEN is required".into())
}

fn status_error(subject: &str, status: &str) -> Box<dyn Error> {
    match status {
        "conflict" => format!("{subject} conflicts with existing authored material").into(),
        "invalid" => format!("{subject} was rejected as invalid").into(),
        "unauthenticated" => format!("{subject} requires an authenticated session").into(),
        "forbidden" => format!("{subject} is not permitted for this membership").into(),
        "not_found" => format!("{subject} program, objective or scenario was not found").into(),
        _ => format!("unexpected {subject} storage status").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(scenarios: &str) -> Vec<u8> {
        format!(r#"{{"format_version":1,"curriculum_version":"1.37","scenarios":{scenarios}}}"#)
            .into_bytes()
    }

    #[test]
    fn exam_manifests_compose_their_tasks_inside_the_package() {
        let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs/cncf/cka");
        let directory = std::env::temp_dir().join(format!("exam-package-{}", Uuid::new_v4()));
        fs::create_dir_all(directory.join("labs")).unwrap();
        fs::create_dir_all(directory.join("exams")).unwrap();
        for lab in ["cka-rollout-recovery.json", "cka-scale-and-expose.json"] {
            fs::copy(
                program.join("labs").join(lab),
                directory.join("labs").join(lab),
            )
            .unwrap();
        }
        fs::copy(
            program.join("exams/cka-mock-a.json"),
            directory.join("exams/cka-mock-a.json"),
        )
        .unwrap();
        fs::write(
            directory.join("manifest.json"),
            manifest(r#"[{"file":"exams/cka-mock-a.json","ttl_seconds":3600}]"#),
        )
        .unwrap();
        let package = load(
            &Uuid::new_v4().to_string(),
            &directory.join("manifest.json"),
        )
        .unwrap();
        let exam = &package.scenarios[0].document;
        assert_eq!(exam["format"], "kubernetes-exam/v1");
        assert_eq!(exam["tasks"][0]["task"]["id"], "cka-rollout-recovery");

        // A task outside the package cannot be embedded.
        let escaping = fs::read_to_string(directory.join("exams/cka-mock-a.json"))
            .unwrap()
            .replace("../labs/cka-scale-and-expose.json", "../../outside.json");
        fs::write(directory.join("exams/cka-mock-a.json"), escaping).unwrap();
        assert!(
            load(
                &Uuid::new_v4().to_string(),
                &directory.join("manifest.json")
            )
            .is_err()
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn kubernetes_tasks_load_with_their_ttl_and_must_match_the_package() {
        let task = include_str!("../../../providers/kubernetes/examples/scale-web.task.json");
        let loaded = load_document(task, |_| Err("no files".into())).unwrap();
        assert_eq!(loaded.ttl_seconds, Some(1800));
        assert_eq!(loaded.value["format"], "kubernetes-task/v1");

        let directory = std::env::temp_dir().join(format!("task-package-{}", Uuid::new_v4()));
        fs::create_dir_all(directory.join("labs")).unwrap();
        fs::write(directory.join("labs/task.json"), task).unwrap();
        let program = Uuid::new_v4().to_string();
        for (ttl, ok) in [(1800, true), (900, false)] {
            fs::write(
                directory.join("manifest.json"),
                manifest(&format!(
                    r#"[{{"file":"labs/task.json","ttl_seconds":{ttl}}}]"#
                )),
            )
            .unwrap();
            assert_eq!(load(&program, &directory.join("manifest.json")).is_ok(), ok);
        }
        fs::remove_dir_all(directory).unwrap();

        let mut broken: serde_json::Value = serde_json::from_str(task).unwrap();
        broken["checks"] = serde_json::json!([]);
        assert!(load_document(&broken.to_string(), |_| Err("no files".into())).is_err());
    }

    #[test]
    fn manifest_is_strict_bounded_and_preserves_exact_curriculum_scope() {
        assert!(parse_manifest(
            br#"{"format_version":1,"curriculum_version":" 1.37 ","scenarios":[{"file":"labs/integrity.json","ttl_seconds":900}]}"#,
        )
        .is_err());
        assert!(
            parse_manifest(br#"{"format_version":2,"curriculum_version":"1","scenarios":[]}"#)
                .is_err()
        );
        assert!(
            parse_manifest(
                br#"{"format_version":1,"curriculum_version":"1","scenarios":[],"extra":true}"#
            )
            .is_err()
        );
        assert!(
            parse_manifest(&manifest(
                r#"[{"file":"labs/integrity.json","ttl_seconds":4}]"#
            ))
            .is_err()
        );
        let entries = (0..=MAX_SCENARIOS)
            .map(|index| format!(r#"{{"file":"labs/{index}.json","ttl_seconds":5}}"#))
            .collect::<Vec<_>>()
            .join(",");
        assert!(parse_manifest(&manifest(&format!("[{entries}]"))).is_err());
    }

    #[test]
    fn package_paths_reject_absolute_and_parent_components() {
        assert!(safe_relative_path("labs/binary-integrity.json").is_ok());
        assert!(safe_relative_path("../binary-integrity.json").is_err());
        assert!(safe_relative_path("labs/../../binary-integrity.json").is_err());
        assert!(safe_relative_path("/tmp/binary-integrity.json").is_err());
    }

    #[test]
    fn deterministic_identity_is_scoped_and_excludes_document_content() {
        let program = Uuid::parse_str("123e4567-e89b-12d3-a456-426614174000").unwrap();
        let key = ScenarioKey {
            curriculum: "1.37".to_owned(),
            objective: "setup-5".to_owned(),
            scenario: "binary-integrity".to_owned(),
            version: 1,
        };
        let id = scenario_id(program, &key);

        assert_eq!(id, scenario_id(program, &key));
        assert_eq!(id.to_string(), "78bddba6-9b34-8834-92df-64d6e1346d45");
        assert_eq!(id.get_version_num(), 8);
        assert_ne!(
            id,
            scenario_id(
                Uuid::parse_str("123e4567-e89b-12d3-a456-426614174001").unwrap(),
                &key
            )
        );
        let mut changed = key.clone();
        changed.objective = "setup-6".to_owned();
        assert_ne!(id, scenario_id(program, &changed));

        let mut keys = HashSet::new();
        assert!(keys.insert(key.clone()));
        assert!(!keys.insert(key));
    }

    #[test]
    fn tracked_passive_package_loads_and_sorts_every_scenario_before_database_use() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../content/programs/cncf/cks/scenario-package.json");

        let package = load("123e4567-e89b-12d3-a456-426614174000", &path).unwrap();

        assert_eq!(package.curriculum, "1.37");
        assert_eq!(package.scenarios.len(), 2);
        assert!(
            package
                .scenarios
                .windows(2)
                .all(|pair| pair[0].id < pair[1].id)
        );
        assert!(
            package
                .scenarios
                .iter()
                .all(|scenario| scenario.objective == "setup-5" && scenario.ttl_seconds == 900)
        );
    }

    #[test]
    fn kind_lab_packages_list_every_kubernetes_task_of_their_program() {
        for program in ["cka", "ckad", "cks"] {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../content/programs/cncf/{program}"));
            let package = load(
                "123e4567-e89b-12d3-a456-426614174000",
                &root.join("kind-labs-package.json"),
            )
            .unwrap();
            let tasks = std::fs::read_dir(root.join("labs"))
                .unwrap()
                .filter_map(|entry| {
                    let path = entry.ok()?.path();
                    let raw = std::fs::read_to_string(&path).ok()?;
                    raw.contains("\"kubernetes-task/v1\"").then_some(path)
                })
                .count();
            assert_eq!(
                package.scenarios.len(),
                tasks,
                "{program}: every kind task is published"
            );
            assert!(
                package
                    .scenarios
                    .iter()
                    .all(|scenario| (300..=7200).contains(&scenario.ttl_seconds))
            );
        }
    }

    #[test]
    fn legacy_adoption_canonicalizes_ids_and_reuses_the_passive_document_boundary() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../content/programs/cncf/cks/labs/binary-integrity.json");

        let adoption = load_adoption(
            "123e4567e89b12d3a456426614174000",
            "1.37",
            "123e4567e89b12d3a456426614174001",
            900,
            &path,
        )
        .unwrap();

        assert_eq!(
            adoption.program.to_string(),
            "123e4567-e89b-12d3-a456-426614174000"
        );
        assert_eq!(
            adoption.scenario.to_string(),
            "123e4567-e89b-12d3-a456-426614174001"
        );
        assert_eq!(adoption.curriculum, "1.37");
        assert_eq!(adoption.ttl_seconds, 900);
        assert_eq!(adoption.document["id"], "binary-integrity");

        assert!(
            load_adoption(
                "00000000-0000-0000-0000-000000000000",
                "1.37",
                "123e4567-e89b-12d3-a456-426614174001",
                900,
                &path,
            )
            .is_err()
        );
        assert_eq!(
            load_adoption(
                "123e4567-e89b-12d3-a456-426614174000",
                "1.37 ",
                "123e4567-e89b-12d3-a456-426614174001",
                900,
                &path,
            )
            .unwrap()
            .curriculum,
            "1.37 ",
        );
        assert!(
            load_adoption(
                "123e4567-e89b-12d3-a456-426614174000",
                "1.37",
                "123e4567-e89b-12d3-a456-426614174001",
                7201,
                &path,
            )
            .is_err()
        );
    }
}
