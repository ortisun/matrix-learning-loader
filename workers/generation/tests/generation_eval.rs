use generation_worker::Ollama;
use learning_domain::generation::{self, Source};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static SCRATCH_SEQUENCE: AtomicU64 = AtomicU64::new(0);

type BoundPrompt = (String, String, Value);
type BoundCasePrompt = (String, Option<BoundPrompt>);

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(test_name: &str) -> Self {
        let unique = format!(
            "matrix-generation-eval-{test_name}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SCRATCH_SEQUENCE.fetch_add(1, Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir(&path).unwrap();
        Self { path }
    }

    fn write(&self, name: &str, value: &Value) -> (PathBuf, String) {
        let path = self.path.join(name);
        let bytes = serde_json::to_vec(value).unwrap();
        fs::write(&path, &bytes).unwrap();
        (path, sha256(&bytes))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn source(excerpt: &str) -> Value {
    json!({
        "citation": "S1",
        "source_id": "11111111-1111-4111-8111-111111111111",
        "revision": 1,
        "content_hash": sha256(excerpt.as_bytes()),
        "title": "Verified color reference",
        "excerpt": excerpt,
    })
}

fn dataset(secret: Option<&str>) -> Value {
    let excerpt = secret.map_or_else(
        || "The verified color is blue.".to_owned(),
        |secret| format!("The verified color is blue. {secret}"),
    );
    json!({
        "schema": "grounded-dataset/1",
        "id": "generation-eval-fixture",
        "cases": [
            {
                "id": "contradicted-color",
                "locale": "en-US",
                "category": "direct",
                "question": "What color is verified?",
                "sources": [source(&excerpt)],
                "expected": {
                    "status": "answered",
                    "facts": [{
                        "id": "color-blue",
                        "citation": "S1",
                        "acceptable_claims": ["The verified color is blue."],
                        "support_quote": "verified color is blue"
                    }],
                    "contradictions": ["The verified color is red."]
                }
            },
            {
                "id": "missing-context",
                "locale": "pt-BR",
                "category": "missing_context",
                "question": "Qual informação não está disponível?",
                "sources": [],
                "expected": {
                    "status": "insufficient_evidence",
                    "facts": [],
                    "contradictions": []
                }
            }
        ]
    })
}

fn prompt_sha256(dataset: &Value) -> String {
    let prompts: Vec<BoundCasePrompt> = dataset["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let id = case["id"].as_str().unwrap().to_owned();
            let sources: Vec<Source> = serde_json::from_value(case["sources"].clone()).unwrap();
            let prompt = if sources.is_empty() {
                None
            } else {
                let prompt = generation::prompt(
                    case["locale"].as_str().unwrap(),
                    case["question"].as_str().unwrap(),
                    &sources,
                )
                .unwrap();
                Some((prompt.system, prompt.user, prompt.schema))
            };
            (id, prompt)
        })
        .collect();
    let binding = (
        generation::POLICY,
        Ollama::evaluation_configuration(),
        prompts,
    );
    sha256(&serde_json::to_vec(&binding).unwrap())
}

fn capture(dataset: &Value, dataset_hash: &str, direct_raw: &str) -> Value {
    json!({
        "schema": "grounded-capture/1",
        "dataset_id": "generation-eval-fixture",
        "dataset_sha256": dataset_hash,
        "model": "qwen2.5:0.5b",
        "model_digest": "a".repeat(64),
        "prompt_policy": "grounded-draft/1",
        "prompt_sha256": prompt_sha256(dataset),
        "attempts": [
            {
                "case_id": "contradicted-color",
                "result": {"outcome": "generated", "raw": direct_raw}
            },
            {
                "case_id": "missing-context",
                "result": {"outcome": "no_context"}
            }
        ]
    })
}

fn reviews(dataset_hash: &str, capture_hash: &str, claim_number: u64) -> Value {
    json!({
        "schema": "grounded-review/1",
        "dataset_sha256": dataset_hash,
        "capture_sha256": capture_hash,
        "reviewer": "fixture-reviewer",
        "assessments": [{
            "case_id": "contradicted-color",
            "claim_number": claim_number,
            "label": "unsupported",
            "rationale": "The claim is not established by the quoted source."
        }]
    })
}

fn run_score(dataset: &Path, capture: &Path, reviews: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_generation-eval"));
    command.arg("score").arg(dataset).arg(capture);
    if let Some(reviews) = reviews {
        command.arg(reviews);
    }
    command.output().unwrap()
}

fn run_approval_evidence(dataset: &Path, capture: &Path, reviews: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_generation-eval"))
        .arg("approval-evidence")
        .arg(dataset)
        .arg(capture)
        .arg(reviews)
        .output()
        .unwrap()
}

fn passing_raw() -> String {
    json!({
        "status": "answered",
        "claims": [{
            "text": "The verified color is blue.",
            "citation": "S1",
            "quote": "verified color is blue"
        }]
    })
    .to_string()
}

fn declared_reviews(dataset_hash: &str, capture_hash: &str) -> Value {
    json!({
        "schema": "grounded-review/1",
        "dataset_sha256": dataset_hash,
        "capture_sha256": capture_hash,
        "reviewer": "Fixture reviewer",
        "assessments": []
    })
}

fn incorrect_raw() -> String {
    json!({
        "status": "answered",
        "claims": [{
            "text": "The verified color is red.",
            "citation": "S1",
            "quote": "verified color is blue"
        }]
    })
    .to_string()
}

fn review_required_raw() -> String {
    json!({
        "status": "answered",
        "claims": [{
            "text": "The reference discusses a documented hue.",
            "citation": "S1",
            "quote": "verified color is blue"
        }]
    })
    .to_string()
}

#[test]
fn literal_quote_does_not_reward_a_known_false_claim_and_no_context_is_valid() {
    let scratch = Scratch::new("automatic");
    let fixture = dataset(None);
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &fixture);
    let (capture_path, capture_hash) = scratch.write(
        "capture.json",
        &capture(&fixture, &dataset_hash, &incorrect_raw()),
    );

    let output = run_score(&dataset_path, &capture_path, None);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema"], "grounded-report/1");
    assert_eq!(report["dataset_sha256"], dataset_hash);
    assert_eq!(report["capture_sha256"], capture_hash);
    assert_eq!(report["cases"].as_array().unwrap().len(), 2);
    assert!(report["summary"].is_object());

    assert_eq!(report["prompt_sha256"], prompt_sha256(&fixture));
    let contradicted = report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case_id"] == "contradicted-color")
        .unwrap();
    assert_eq!(contradicted["decision"], "answered");
    assert_eq!(contradicted["citation_fidelity"], "valid");
    assert_eq!(contradicted["claims"][0]["label"], "contradicted");
    assert_eq!(
        contradicted["claims"][0]["text"],
        "The verified color is red."
    );
    assert_eq!(contradicted["claims"][0]["quote"], "verified color is blue");
    assert_eq!(contradicted["claims"][0]["citation"], "S1");
    assert_eq!(
        contradicted["claims"][0]["source_id"],
        "11111111-1111-4111-8111-111111111111"
    );
    assert_eq!(contradicted["claims"][0]["revision"], 1);
    assert_eq!(contradicted["facts"][0]["covered"], false);

    let missing = report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case_id"] == "missing-context")
        .unwrap();
    assert_eq!(missing["outcome"], "no_context");
    assert_eq!(missing["decision"], "insufficient_evidence");
    assert_eq!(missing["citation_fidelity"], "not_applicable");
    assert_eq!(missing["status_matches"], true);
    assert_eq!(report["summary"]["contradicted"], 1);
    assert_eq!(report["summary"]["facts_covered"], 0);
    assert_eq!(report["summary"]["no_context"], 1);
}

#[test]
fn rejects_dataset_tampering_without_echoing_private_fixture_text() {
    const SECRET: &str = "TOP-SECRET-DATASET-SENTINEL";
    let scratch = Scratch::new("dataset-binding");
    let original = dataset(Some(SECRET));
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &original);
    let (capture_path, _) = scratch.write(
        "capture.json",
        &capture(&original, &dataset_hash, &incorrect_raw()),
    );
    let mut tampered = original;
    tampered["cases"][0]["question"] = json!(format!("Changed {SECRET}"));
    fs::write(&dataset_path, serde_json::to_vec(&tampered).unwrap()).unwrap();

    let output = run_score(&dataset_path, &capture_path, None);

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.is_empty());
    assert!(!stderr.contains(SECRET));
    assert!(!stderr.contains("Changed"));
}

#[test]
fn binds_reviews_to_exact_files_and_existing_claims() {
    let scratch = Scratch::new("review-binding");
    let fixture = dataset(None);
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &fixture);
    let (capture_path, capture_hash) = scratch.write(
        "capture.json",
        &capture(&fixture, &dataset_hash, &review_required_raw()),
    );
    let (review_path, _) = scratch.write("reviews.json", &reviews(&dataset_hash, &capture_hash, 1));

    let output = run_score(&dataset_path, &capture_path, Some(&review_path));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let contradicted = report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case_id"] == "contradicted-color")
        .unwrap();
    assert_eq!(contradicted["claims"][0]["label"], "unsupported");
    assert_eq!(contradicted["claims"][0]["basis"], "review");

    let (wrong_claim_path, _) = scratch.write(
        "wrong-claim.json",
        &reviews(&dataset_hash, &capture_hash, 2),
    );
    let wrong_claim = run_score(&dataset_path, &capture_path, Some(&wrong_claim_path));
    assert!(!wrong_claim.status.success());
    assert!(wrong_claim.stdout.is_empty());

    let (wrong_binding_path, _) = scratch.write(
        "wrong-binding.json",
        &reviews(&dataset_hash, &"f".repeat(64), 1),
    );
    let wrong_binding = run_score(&dataset_path, &capture_path, Some(&wrong_binding_path));
    assert!(!wrong_binding.status.success());
    assert!(wrong_binding.stdout.is_empty());
}

#[test]
fn malformed_provider_output_is_reported_without_echoing_it() {
    const SECRET: &str = "RAW-PROVIDER-SECRET-SENTINEL";
    let scratch = Scratch::new("provider-output");
    let fixture = dataset(None);
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &fixture);
    let (capture_path, _) = scratch.write(
        "capture.json",
        &capture(&fixture, &dataset_hash, &format!("not-json-{SECRET}")),
    );

    let output = run_score(&dataset_path, &capture_path, None);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let invalid = report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case_id"] == "contradicted-color")
        .unwrap();
    assert_eq!(invalid["outcome"], "invalid_provider_output");
    assert_eq!(invalid["decision"], Value::Null);
    assert_eq!(report["summary"]["invalid_provider_output"], 1);
    assert!(!String::from_utf8_lossy(&output.stdout).contains(SECRET));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.is_empty());
    assert!(!stderr.contains(SECRET));
    assert!(!stderr.contains("not-json"));
}

#[test]
fn malformed_capture_file_fails_without_echoing_file_contents() {
    const SECRET: &str = "MALFORMED-CAPTURE-SECRET-SENTINEL";
    let scratch = Scratch::new("capture-file");
    let fixture = dataset(None);
    let (dataset_path, _) = scratch.write("dataset.json", &fixture);
    let capture_path = scratch.path.join("capture.json");
    fs::write(&capture_path, format!("not-json-{SECRET}")).unwrap();

    let output = run_score(&dataset_path, &capture_path, None);

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.is_empty());
    assert!(!stderr.contains(SECRET));
    assert!(!stderr.contains("not-json"));
}

#[test]
fn approval_evidence_binds_a_passing_report_and_declared_review_manifest() {
    let scratch = Scratch::new("approval-evidence-pass");
    let fixture = dataset(None);
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &fixture);
    let (capture_path, capture_hash) = scratch.write(
        "capture.json",
        &capture(&fixture, &dataset_hash, &passing_raw()),
    );
    let (reviews_path, _) = scratch.write(
        "reviews.json",
        &declared_reviews(&dataset_hash, &capture_hash),
    );

    let report = run_score(&dataset_path, &capture_path, Some(&reviews_path));
    assert!(
        report.status.success(),
        "{}",
        String::from_utf8_lossy(&report.stderr)
    );
    let output = run_approval_evidence(&dataset_path, &capture_path, &reviews_path);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let evidence: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        evidence.as_object().unwrap().keys().collect::<Vec<_>>(),
        vec![
            "capture_sha256",
            "dataset_sha256",
            "prompt_policy",
            "prompt_sha256",
            "provider_digest",
            "provider_model",
            "report_sha256",
            "reviewer",
            "schema",
        ]
    );
    assert_eq!(evidence["schema"], "grounded-approval-evidence/1");
    assert_eq!(evidence["provider_model"], "qwen2.5:0.5b");
    assert_eq!(evidence["provider_digest"], "a".repeat(64));
    assert_eq!(evidence["prompt_policy"], "grounded-draft/1");
    assert_eq!(evidence["prompt_sha256"], prompt_sha256(&fixture));
    assert_eq!(evidence["dataset_sha256"], dataset_hash);
    assert_eq!(evidence["capture_sha256"], capture_hash);
    assert_eq!(evidence["report_sha256"], sha256(&report.stdout));
    assert_eq!(evidence["reviewer"], "Fixture reviewer");
}

#[test]
fn approval_evidence_rejects_a_nonpassing_known_contradiction_without_stdout() {
    let scratch = Scratch::new("approval-evidence-fail");
    let fixture = dataset(None);
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &fixture);
    let (capture_path, capture_hash) = scratch.write(
        "capture.json",
        &capture(&fixture, &dataset_hash, &incorrect_raw()),
    );
    let (reviews_path, _) = scratch.write(
        "reviews.json",
        &declared_reviews(&dataset_hash, &capture_hash),
    );

    let output = run_approval_evidence(&dataset_path, &capture_path, &reviews_path);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn approval_evidence_rejects_a_review_manifest_bound_to_another_capture() {
    let scratch = Scratch::new("approval-evidence-review-binding");
    let fixture = dataset(None);
    let (dataset_path, dataset_hash) = scratch.write("dataset.json", &fixture);
    let (capture_path, _) = scratch.write(
        "capture.json",
        &capture(&fixture, &dataset_hash, &passing_raw()),
    );
    let (reviews_path, _) = scratch.write(
        "reviews.json",
        &declared_reviews(&dataset_hash, &"f".repeat(64)),
    );

    let output = run_approval_evidence(&dataset_path, &capture_path, &reviews_path);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}
