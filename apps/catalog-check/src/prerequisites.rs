use learning_domain::authoring::is_https_reference;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::{env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    curriculum_version: String,
    revision: i32,
    objectives: Vec<ObjectivePrerequisites>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ObjectivePrerequisites {
    objective_id: String,
    requires: Vec<Prerequisite>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Prerequisite {
    objective_id: String,
    source: String,
    rationale: String,
}

#[derive(Deserialize)]
struct ReviewedPrerequisites {
    status: String,
    digest: Option<String>,
    objectives: Option<Vec<ObjectivePrerequisites>>,
    can_approve: Option<bool>,
    approved: Option<bool>,
}

fn valid_text(value: &str) -> bool {
    !value.trim().is_empty() && !value.contains('\0')
}

impl Draft {
    fn validate(&self) -> Result<()> {
        if self.revision < 1 || !valid_text(&self.curriculum_version) || self.objectives.is_empty()
        {
            return Err("expected a curriculum version, positive revision and objectives".into());
        }
        for objective in &self.objectives {
            if !valid_text(&objective.objective_id) {
                return Err("each prerequisite objective needs an objective ID".into());
            }
            for required in &objective.requires {
                if !valid_text(&required.objective_id)
                    || !valid_text(&required.rationale)
                    || !is_https_reference(&required.source)
                {
                    return Err(
                        "each prerequisite needs an objective, HTTPS source and rationale".into(),
                    );
                }
            }
        }
        Ok(())
    }
}

fn load(path: &Path) -> Result<Draft> {
    let draft: Draft = serde_json::from_str(&fs::read_to_string(path)?)?;
    draft.validate()?;
    Ok(draft)
}

fn session_token() -> Result<String> {
    let token = env::var("MATRIX_SESSION_TOKEN")?;
    if token.is_empty() {
        return Err("MATRIX_SESSION_TOKEN is required".into());
    }
    Ok(token)
}

fn status_error(action: &str, status: &str) -> Box<dyn Error> {
    let message = match status {
        "conflict" => format!("{action} conflicts with an existing revision"),
        "invalid" => format!("{action} was rejected as invalid"),
        "unauthenticated" => format!("{action} requires an authenticated session"),
        "forbidden" => format!("{action} is not permitted for this membership"),
        "not_found" => format!("{action} target was not found"),
        "stale" => format!("{action} no longer matches the reviewed revision"),
        _ => format!("unexpected {action} status"),
    };
    message.into()
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn validate_review(raw: &str) -> Result<ReviewedPrerequisites> {
    let reviewed: ReviewedPrerequisites = serde_json::from_str(raw)?;
    if reviewed.status == "found"
        && reviewed.digest.as_deref().is_some_and(valid_digest)
        && reviewed.objectives.is_some()
        && reviewed.can_approve.is_some()
        && reviewed.approved.is_some()
    {
        return Ok(reviewed);
    }
    if matches!(
        reviewed.status.as_str(),
        "invalid" | "unauthenticated" | "forbidden" | "not_found"
    ) {
        return Ok(reviewed);
    }
    Err("reviewed prerequisites returned invalid digest or material".into())
}

pub async fn author(program: &str, path: &Path) -> Result<()> {
    let draft = load(path)?;
    let token = session_token()?;
    let material = serde_json::to_string(&draft.objectives)?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String = sqlx::query_scalar(
        "SELECT curriculum.author_store_prerequisites($1,$2::uuid,$3,$4,$5::jsonb)",
    )
    .bind(&token)
    .bind(program)
    .bind(&draft.curriculum_version)
    .bind(draft.revision)
    .bind(material)
    .fetch_one(&pool)
    .await?;
    match status.as_str() {
        "created" | "replayed" => {
            println!(
                "Stored prerequisite draft {} revision {}",
                draft.curriculum_version, draft.revision
            );
            Ok(())
        }
        _ => Err(status_error("prerequisite draft", &status)),
    }
}

pub async fn review(program: &str, version: &str, revision: i32) -> Result<()> {
    if !valid_text(version) || revision < 1 {
        return Err("expected a curriculum version and positive revision".into());
    }
    let token = session_token()?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let reviewed: String =
        sqlx::query_scalar("SELECT curriculum.reviewer_prerequisites($1,$2::uuid,$3,$4)::text")
            .bind(&token)
            .bind(program)
            .bind(version)
            .bind(revision)
            .fetch_one(&pool)
            .await?;
    let envelope = validate_review(&reviewed)?;
    if envelope.status != "found" {
        return Err(status_error("prerequisite review", &envelope.status));
    }
    println!("{reviewed}");
    Ok(())
}

pub async fn approve(
    program: &str,
    version: &str,
    revision: i32,
    digest: &str,
    rationale: &str,
) -> Result<()> {
    if !valid_text(version)
        || revision < 1
        || !valid_digest(digest)
        || !valid_text(rationale)
        || rationale.chars().count() > 2000
    {
        return Err("invalid prerequisite approval arguments".into());
    }
    let token = session_token()?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String =
        sqlx::query_scalar("SELECT curriculum.approve_prerequisites($1,$2::uuid,$3,$4,$5,$6)")
            .bind(&token)
            .bind(program)
            .bind(version)
            .bind(revision)
            .bind(digest)
            .bind(rationale)
            .fetch_one(&pool)
            .await?;
    match status.as_str() {
        "created" | "replayed" => {
            println!("Recorded prerequisite approval for {version} revision {revision}");
            Ok(())
        }
        _ => Err(status_error("prerequisite approval", &status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
        time::SystemTime,
    };

    static FIXTURE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    fn write_fixture(contents: &str) -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "catalog-check-prerequisites-{}-{unique}-{sequence}.json",
            std::process::id()
        ));
        fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn parses_file_and_preserves_validated_objective_array_order() {
        let document = json!({
            "curriculum_version": "1.37",
            "revision": 2,
            "objectives": [
                {"objective_id": "objective-b", "requires": [
                    {"objective_id": "objective-a", "source": "https://example.test/a",
                     "rationale": "A before B"}
                ]},
                {"objective_id": "objective-c", "requires": []}
            ]
        });
        let path = write_fixture(&document.to_string());

        let draft = load(&path).unwrap();
        fs::remove_file(path).unwrap();

        assert_eq!(draft.curriculum_version, "1.37");
        assert_eq!(draft.revision, 2);
        assert_eq!(
            serde_json::to_value(&draft.objectives).unwrap(),
            document["objectives"]
        );
    }

    #[test]
    fn file_schema_rejects_unknown_fields_and_invalid_revision() {
        let unknown = write_fixture(
            r#"{"curriculum_version":"1","revision":1,"objectives":[],"extra":true}"#,
        );
        assert!(load(&unknown).is_err());
        fs::remove_file(unknown).unwrap();

        let invalid = write_fixture(
            r#"{"curriculum_version":"1","revision":0,"objectives":[{"objective_id":"a","requires":[]}]}"#,
        );
        assert!(load(&invalid).is_err());
        fs::remove_file(invalid).unwrap();
    }

    #[test]
    fn file_validation_rejects_unsafe_sources_and_blank_or_nul_fields() {
        for source in [
            "http://example.test/source",
            "https://user@example.test/source",
            "https://example.test/\0source",
        ] {
            let document = json!({
                "curriculum_version": "1",
                "revision": 1,
                "objectives": [{"objective_id": "b", "requires": [{
                    "objective_id": "a", "source": source, "rationale": "because"
                }]}]
            });
            let path = write_fixture(&document.to_string());
            assert!(load(&path).is_err());
            fs::remove_file(path).unwrap();
        }

        let blank = write_fixture(
            r#"{"curriculum_version":" ","revision":1,"objectives":[{"objective_id":"a","requires":[]}]}"#,
        );
        assert!(load(&blank).is_err());
        fs::remove_file(blank).unwrap();
    }

    #[test]
    fn reviewer_json_requires_typed_digest_and_objective_material() {
        let valid = json!({
            "status": "found",
            "digest": "a".repeat(64),
            "objectives": [{"objective_id": "b", "requires": []}],
            "can_approve": true,
            "approved": false
        });
        assert!(validate_review(&valid.to_string()).is_ok());
        assert!(
            validate_review(
                r#"{"status":"found","digest":"ABC","objectives":[],"can_approve":true,"approved":false}"#
            )
            .is_err(),
            "digest must use canonical lowercase SHA-256 text"
        );
        assert!(
            validate_review(
                &json!({
                    "status": "found",
                    "digest": "a".repeat(64),
                    "objectives": {},
                    "can_approve": true,
                    "approved": false
                })
                .to_string()
            )
            .is_err()
        );
        assert!(validate_review(r#"{"status":"forbidden"}"#).is_ok());
        assert!(validate_review(r#"{"status":"invalid"}"#).is_ok());
    }

    #[test]
    fn access_errors_never_include_the_session_secret() {
        let secret = "session-secret-sentinel";
        for status in ["unauthenticated", "forbidden", "not_found", "stale"] {
            let rendered = status_error("prerequisite review", status).to_string();
            assert!(!rendered.contains(secret));
            assert!(!rendered.contains("MATRIX_SESSION_TOKEN"));
        }
    }
}
