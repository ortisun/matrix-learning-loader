use super::*;

const LOGS: &str =
    include_str!("../../../content/programs/linux-foundation/lfcs/labs/lfcs-log-triage.json");
const CONFIG: &str =
    include_str!("../../../content/programs/linux-foundation/lfcs/labs/lfcs-service-config.json");
const BACKUP: &str =
    include_str!("../../../content/programs/linux-foundation/lfcs/labs/lfcs-private-backup.json");

#[test]
fn lfcs_labs_have_a_qualifiable_rubric() {
    for text in [LOGS, CONFIG, BACKUP] {
        let scenario = Scenario::load(text).unwrap();
        assert_eq!(
            scenario
                .criteria
                .iter()
                .map(|criterion| criterion.points)
                .sum::<u32>(),
            100
        );
    }
}

fn run(lab: &Container, script: &str) {
    let status = Command::new("docker")
        .args([
            "exec",
            "--user",
            STUDENT,
            "-w",
            "/work",
            &lab.name(),
            "/bin/sh",
            "-eu",
            "-c",
            script,
        ])
        .status()
        .unwrap();
    assert!(status.success());
}

struct Attempt(Container);
impl Drop for Attempt {
    fn drop(&mut self) {
        let _ = self.0.cleanup();
    }
}

#[test]
#[ignore = "requires the pinned Docker image"]
fn lfcs_real_commands_partial_credit_clean_retries_and_sealed_replay() {
    let cases = [
        (
            LOGS,
            r#"awk '$3=="api" && $4=="ERROR"' /input/events.log > failures.log"#,
            45,
            r#"awk '{print $2}' failures.log | sort -u > nodes.txt
           wc -l < failures.log > count.txt"#,
        ),
        (
            CONFIG,
            "cp /input/collector.conf previous.conf",
            25,
            r#"sed -e 's/^LISTEN=.*/LISTEN=127.0.0.1/' -e 's/^RETRIES=.*/RETRIES=3/' previous.conf > collector.conf
           awk -F= '$1=="LISTEN"{ip=$2} $1=="PORT"{print ip ":" $2}' collector.conf > endpoints.txt"#,
        ),
        (
            BACKUP,
            "cp /input/accounts.csv backup.csv; chmod 0644 backup.csv",
            45,
            "chmod 0600 backup.csv; sha256sum backup.csv | cut -d' ' -f1 > backup.sha256",
        ),
    ];
    for (text, first, partial, rest) in cases {
        let scenario = Scenario::load(text).unwrap();
        let attempt = Attempt(Container::provision(&scenario, Uuid::new_v4(), 90).unwrap());
        let lab = &attempt.0;
        assert_eq!(lab.assess(&scenario).unwrap().score, 0);
        run(lab, first);
        assert_eq!(lab.assess(&scenario).unwrap().score, partial);
        run(lab, rest);
        let retry = Attempt(Container::provision(&scenario, Uuid::new_v4(), 90).unwrap());
        assert_eq!(retry.0.assess(&scenario).unwrap().score, 0);
        if text == BACKUP {
            run(&retry.0, "ln -s /input/accounts.csv backup.csv");
            let rejected = retry.0.capture(&scenario).unwrap();
            assert!(matches!(
                rejected.artifacts[0].state,
                SubmissionArtifactState::Rejected
            ));
            assert_eq!(scenario.evaluate(&rejected).unwrap().score, 0);
        }
        lab.seal().unwrap();
        let snapshot = serde_json::to_string(&lab.capture(&scenario).unwrap()).unwrap();
        drop(attempt);
        let replay = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(scenario.evaluate(&replay).unwrap().score, 100);
    }
}

#[test]
#[ignore = "requires the pinned Docker image"]
fn lfcs_qualification_exercises_incorrect_partial_and_complete_outputs() {
    for text in [LOGS, CONFIG, BACKUP] {
        let scenario = Scenario::load(text).unwrap();
        let report = qualify_scenario(&scenario).unwrap();
        assert_eq!(report.maximum, 100);
        assert_eq!(report.case_count, 5);
        let variant = &report.variants[0];
        assert_eq!(variant.incorrect_score, 0);
        assert!(
            variant
                .partial_score
                .is_some_and(|score| score > 0 && score < 100)
        );
        assert_eq!(variant.reference_score, 100);
        assert_eq!(variant.alternative_score, 100);
        assert!(variant.cleanup_verified);
    }
}

#[test]
fn lfcs_legacy_bytes_can_earn_content_credit_but_do_not_prove_permissions() {
    let scenario = Scenario::load(BACKUP).unwrap();
    let source = &scenario.files[0].text;
    let mut submission: SubmissionEvidence = serde_json::from_value(serde_json::json!({
        "format": SUBMISSION_FORMAT,
        "scenario": scenario.id,
        "version": scenario.version,
        "fingerprint": scenario.fingerprint,
        "artifacts": [
            {"path":"backup.csv","state":{"status":"captured","sha256":scenario.reference(),"bytes":source.as_bytes()}},
            {"path":"backup.sha256","state":{"status":"missing"}}
        ]
    })).unwrap();
    for (permissions, score) in [
        (None, 45),
        (Some(0o4600), 45),
        (Some(0o640), 45),
        (Some(0o600), 80),
    ] {
        let SubmissionArtifactState::Captured { mode, .. } = &mut submission.artifacts[0].state
        else {
            unreachable!()
        };
        *mode = permissions;
        let result = scenario.evaluate(&submission).unwrap();
        assert_eq!(result.score, score);
        assert_eq!(result.criteria[1].path, "backup.csv (0600)");
    }
}

#[test]
fn lfcs_rejects_missing_or_ambiguous_text_expectations() {
    let mut value: serde_json::Value = serde_json::from_str(LOGS).unwrap();
    value["criteria"][0]["expected"] = serde_json::Value::Null;
    assert!(Scenario::load(&value.to_string()).is_err());
    let mut value: serde_json::Value = serde_json::from_str(BACKUP).unwrap();
    value["criteria"][0]["expected"] = "wrong".into();
    assert!(Scenario::load(&value.to_string()).is_err());
}
