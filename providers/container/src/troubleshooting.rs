use super::{
    Result, SUBMISSION_FORMAT, Scenario, SubmissionArtifact, SubmissionArtifactState,
    SubmissionEvidence, filename,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Troubleshooting {
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Variant {
    pub(super) id: String,
    pub(super) expected_initial_score: u32,
    pub(super) initial_work: Vec<InitialArtifact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InitialArtifact {
    pub(super) path: String,
    fixture: String,
    content: InitialContent,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum InitialContent {
    Bytes,
    Sha256,
}

impl Troubleshooting {
    pub(super) fn variants(&self) -> impl Iterator<Item = &Variant> {
        self.variants.iter()
    }

    pub(super) fn validate(&self, scenario: &Scenario) -> Result<()> {
        if !(2..=8).contains(&self.variants.len()) {
            return Err("invalid troubleshooting definition".into());
        }

        let rubric_paths: Vec<_> = scenario.criterion_paths().collect();
        let rubric_path_set: HashSet<&str> = rubric_paths.iter().copied().collect();
        let mut ids = HashSet::new();
        let mut initial_states = HashSet::new();

        for variant in &self.variants {
            if !filename(&variant.id)
                || !ids.insert(variant.id.as_str())
                || variant.initial_work.len() > 32
            {
                return Err("invalid troubleshooting variant".into());
            }

            let mut assigned_paths = HashSet::new();
            for artifact in &variant.initial_work {
                if !rubric_path_set.contains(artifact.path.as_str())
                    || !assigned_paths.insert(artifact.path.as_str())
                    || !scenario
                        .files
                        .iter()
                        .any(|fixture| fixture.name == artifact.fixture)
                {
                    return Err("invalid troubleshooting artifact".into());
                }
            }

            let submission = variant.submission(scenario, &rubric_paths);
            let assessment = scenario.evaluate(&submission)?;
            if assessment.score != variant.expected_initial_score
                || assessment.score == assessment.maximum
            {
                return Err("invalid troubleshooting initial score".into());
            }

            let state = submission
                .artifacts
                .into_iter()
                .map(|artifact| match artifact.state {
                    SubmissionArtifactState::Captured { bytes, .. } => Some(bytes),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if !initial_states.insert(state) {
                return Err("troubleshooting variants must prescribe different work".into());
            }
        }

        Ok(())
    }

    pub(super) fn variant(&self, seed: Uuid) -> &Variant {
        let index = (seed.as_u128() % self.variants.len() as u128) as usize;
        &self.variants[index]
    }
}

impl Variant {
    fn submission(&self, scenario: &Scenario, rubric_paths: &[&str]) -> SubmissionEvidence {
        let artifacts = rubric_paths
            .iter()
            .map(|path| {
                let state = self
                    .initial_work
                    .iter()
                    .find(|artifact| artifact.path == *path)
                    .map_or(SubmissionArtifactState::Missing, |artifact| {
                        let bytes = artifact.material(scenario);
                        SubmissionArtifactState::Captured {
                            sha256: format!("{:x}", Sha256::digest(&bytes)),
                            bytes,
                            mode: Some(0o644),
                        }
                    });
                SubmissionArtifact {
                    path: (*path).to_owned(),
                    state,
                }
            })
            .collect();

        SubmissionEvidence {
            format: SUBMISSION_FORMAT.to_owned(),
            scenario: scenario.id.clone(),
            version: scenario.version,
            fingerprint: scenario.fingerprint.clone(),
            artifacts,
        }
    }
}

impl InitialArtifact {
    pub(super) fn material(&self, scenario: &Scenario) -> Vec<u8> {
        let fixture = scenario
            .files
            .iter()
            .find(|fixture| fixture.name == self.fixture)
            .expect("validated troubleshooting fixture");
        match self.content {
            InitialContent::Bytes => fixture.text.as_bytes().to_vec(),
            InitialContent::Sha256 => {
                format!("{:x}\n", Sha256::digest(fixture.text.as_bytes())).into_bytes()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_SCENARIO: &str = r#"{
        "id":"integrity",
        "version":1,
        "objective":"verify",
        "title":"Verify",
        "instructions":"Verify files",
        "source":"https://example.test/",
        "files":[
            {"name":"approved","text":"approved\n"},
            {"name":"stale","text":"stale\n"}
        ],
        "reference_from":"approved",
        "reference_file":"reference.sha256",
        "criteria":[
            {"path":"release","kind":"matching_bytes","points":70},
            {"path":"checksum","kind":"recorded_digest","points":30}
        ],
        "troubleshooting":{"variants":[
            {
                "id":"stale-release",
                "expected_initial_score":30,
                "initial_work":[
                    {"path":"release","fixture":"stale","content":"bytes"},
                    {"path":"checksum","fixture":"approved","content":"sha256"}
                ]
            },
            {
                "id":"stale-checksum",
                "expected_initial_score":70,
                "initial_work":[
                    {"path":"release","fixture":"approved","content":"bytes"},
                    {"path":"checksum","fixture":"stale","content":"sha256"}
                ]
            }
        ]}
    }"#;

    #[test]
    fn loads_scored_faults_and_selects_in_authored_order() {
        let scenario = Scenario::load(VALID_SCENARIO).unwrap();
        let troubleshooting = scenario.troubleshooting.as_ref().unwrap();

        assert_eq!(
            troubleshooting.variant(Uuid::from_u128(0)).id,
            "stale-release"
        );
        assert_eq!(
            troubleshooting.variant(Uuid::from_u128(1)).id,
            "stale-checksum"
        );
        assert_eq!(
            troubleshooting.variant(Uuid::from_u128(2)).id,
            "stale-release"
        );
    }

    #[test]
    fn material_is_exact_fixture_bytes_or_lowercase_digest_with_newline() {
        let scenario = Scenario::load(VALID_SCENARIO).unwrap();
        let variant = scenario
            .troubleshooting
            .as_ref()
            .unwrap()
            .variant(Uuid::from_u128(0));

        assert_eq!(variant.initial_work[0].material(&scenario), b"stale\n");
        assert_eq!(
            variant.initial_work[1].material(&scenario),
            format!("{:x}\n", Sha256::digest(b"approved\n")).as_bytes()
        );
    }

    #[test]
    fn rejects_score_mismatch_and_a_fully_solved_initial_state() {
        let wrong_score = VALID_SCENARIO.replacen(
            r#""expected_initial_score":30"#,
            r#""expected_initial_score":31"#,
            1,
        );
        assert!(Scenario::load(&wrong_score).is_err());

        let solved = VALID_SCENARIO
            .replacen(
                r#"{"path":"release","fixture":"stale","content":"bytes"}"#,
                r#"{"path":"release","fixture":"approved","content":"bytes"}"#,
                1,
            )
            .replacen(
                r#""expected_initial_score":30"#,
                r#""expected_initial_score":100"#,
                1,
            );
        assert!(Scenario::load(&solved).is_err());
    }

    #[test]
    fn rejects_unknown_sources_paths_content_and_duplicate_material_states() {
        assert!(
            Scenario::load(&VALID_SCENARIO.replacen("stale\",\"content", "absent\",\"content", 1))
                .is_err()
        );
        assert!(
            Scenario::load(&VALID_SCENARIO.replacen("release\",\"fixture", "other\",\"fixture", 1))
                .is_err()
        );
        assert!(Scenario::load(&VALID_SCENARIO.replacen("\"bytes\"", "\"path\"", 1)).is_err());
        assert!(
            Scenario::load(&VALID_SCENARIO.replacen(
                r#""expected_initial_score":30"#,
                r#""expected_initial_score":30,"extra":true"#,
                1,
            ))
            .is_err()
        );

        let duplicate_state = VALID_SCENARIO
            .replacen(
                r#"{"path":"release","fixture":"approved","content":"bytes"}"#,
                r#"{"path":"release","fixture":"stale","content":"bytes"}"#,
                1,
            )
            .replacen(
                r#"{"path":"checksum","fixture":"stale","content":"sha256"}"#,
                r#"{"path":"checksum","fixture":"approved","content":"sha256"}"#,
                1,
            )
            .replacen(
                r#""expected_initial_score":70"#,
                r#""expected_initial_score":30"#,
                1,
            );
        assert!(Scenario::load(&duplicate_state).is_err());
    }
}
