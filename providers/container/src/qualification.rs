use crate::{
    ARTIFACT_INTEGRITY_EVALUATOR, Check, Container, IMAGE, Result, STUDENT, Scenario,
    SubmissionArtifactState,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    io::Write,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub const QUALIFICATION_CONTRACT: &str = "container-artifact-integrity/v1";

#[derive(Serialize)]
pub struct QualificationReport {
    pub contract: &'static str,
    pub evaluator: &'static str,
    pub scenario: String,
    pub version: u32,
    pub scenario_fingerprint: String,
    pub image: &'static str,
    pub case_count: u32,
    pub maximum: u32,
    pub variants: Vec<VariantQualificationReport>,
}

#[derive(Serialize)]
pub struct VariantQualificationReport {
    pub id: String,
    pub seeds: Vec<String>,
    pub initial_score: u32,
    pub incorrect_score: u32,
    pub partial_score: Option<u32>,
    pub reference_score: u32,
    pub alternative_score: u32,
    pub isolation_verified: bool,
    pub trusted_input_protected: bool,
    pub resource_limits_verified: bool,
    pub cleanup_verified: bool,
}

struct QualificationPlan {
    outputs: Vec<OutputPlan>,
    maximum: u32,
    partial_score: Option<u32>,
    variants: Vec<PlannedVariant>,
}

struct OutputPlan {
    path: String,
    kind: Check,
    expected: Option<String>,
    private: bool,
    points: u32,
}

struct PlannedVariant {
    id: String,
    index: Option<usize>,
    initial_score: u32,
}

impl QualificationPlan {
    fn compile(scenario: &Scenario) -> Result<Self> {
        let mut outputs: Vec<OutputPlan> = Vec::new();
        let mut maximum = 0_u32;
        for criterion in &scenario.criteria {
            maximum = maximum
                .checked_add(criterion.points)
                .ok_or("qualification rubric maximum overflow")?;
            if let Some(output) = outputs
                .iter_mut()
                .find(|output| output.path == criterion.path)
            {
                if criterion.kind == Check::PrivateFile {
                    output.private = true;
                } else if output.kind == Check::PrivateFile {
                    output.kind = criterion.kind;
                    output.expected = criterion.expected.clone();
                } else if output.kind != criterion.kind || output.expected != criterion.expected {
                    return Err("qualification rejects conflicting criterion kinds".into());
                }
                output.points = output
                    .points
                    .checked_add(criterion.points)
                    .ok_or("qualification output points overflow")?;
            } else {
                outputs.push(OutputPlan {
                    path: criterion.path.clone(),
                    kind: criterion.kind,
                    expected: criterion.expected.clone(),
                    private: criterion.kind == Check::PrivateFile,
                    points: criterion.points,
                });
            }
        }
        if maximum == 0 || outputs.is_empty() {
            return Err("qualification rubric is unsatisfiable".into());
        }
        let partial_score = outputs
            .first()
            .map(|output| output.points)
            .filter(|score| *score < maximum);
        let variants = scenario.troubleshooting.as_ref().map_or_else(
            || {
                vec![PlannedVariant {
                    id: "default".to_owned(),
                    index: None,
                    initial_score: 0,
                }]
            },
            |troubleshooting| {
                troubleshooting
                    .variants()
                    .enumerate()
                    .map(|(index, variant)| PlannedVariant {
                        id: variant.id.clone(),
                        index: Some(index),
                        initial_score: variant.expected_initial_score,
                    })
                    .collect()
            },
        );
        Ok(Self {
            outputs,
            maximum,
            partial_score,
            variants,
        })
    }
}

pub fn qualify_scenario(scenario: &Scenario) -> Result<QualificationReport> {
    // Compile every authored rule before contacting the container engine.
    let plan = QualificationPlan::compile(scenario)?;
    let mut used_seeds = HashSet::new();
    let mut variants = Vec::with_capacity(plan.variants.len());
    let mut case_count = 0_u32;

    for variant in &plan.variants {
        let mut seeds = Vec::with_capacity(if plan.partial_score.is_some() { 5 } else { 4 });
        let initial = run_case(
            scenario,
            &plan,
            variant,
            CaseAction::Initial,
            &mut used_seeds,
            &mut seeds,
        )?;
        let incorrect = run_case(
            scenario,
            &plan,
            variant,
            CaseAction::Incorrect,
            &mut used_seeds,
            &mut seeds,
        )?;
        let partial = if plan.partial_score.is_some() {
            Some(run_case(
                scenario,
                &plan,
                variant,
                CaseAction::Partial,
                &mut used_seeds,
                &mut seeds,
            )?)
        } else {
            None
        };
        let reference = run_case(
            scenario,
            &plan,
            variant,
            CaseAction::Reference,
            &mut used_seeds,
            &mut seeds,
        )?;
        let alternative = run_case(
            scenario,
            &plan,
            variant,
            CaseAction::Alternative,
            &mut used_seeds,
            &mut seeds,
        )?;
        case_count = case_count
            .checked_add(seeds.len() as u32)
            .ok_or("qualification case count overflow")?;
        variants.push(VariantQualificationReport {
            id: variant.id.clone(),
            seeds,
            initial_score: initial,
            incorrect_score: incorrect,
            partial_score: partial,
            reference_score: reference,
            alternative_score: alternative,
            isolation_verified: true,
            trusted_input_protected: true,
            resource_limits_verified: true,
            cleanup_verified: true,
        });
    }

    Ok(QualificationReport {
        contract: QUALIFICATION_CONTRACT,
        evaluator: ARTIFACT_INTEGRITY_EVALUATOR,
        scenario: scenario.id.clone(),
        version: scenario.version,
        scenario_fingerprint: scenario.fingerprint.clone(),
        image: IMAGE,
        case_count,
        maximum: plan.maximum,
        variants,
    })
}

#[derive(Clone, Copy)]
enum CaseAction {
    Initial,
    Incorrect,
    Partial,
    Reference,
    Alternative,
}

fn run_case(
    scenario: &Scenario,
    plan: &QualificationPlan,
    variant: &PlannedVariant,
    action: CaseAction,
    used_seeds: &mut HashSet<Uuid>,
    seeds: &mut Vec<String>,
) -> Result<u32> {
    let seed = distinct_seed(variant.index, plan.variants.len(), used_seeds);
    seeds.push(seed.to_string());
    in_fresh_lab(scenario, seed, |lab| {
        verify_runtime_policy(lab, scenario)?;
        let initial_score = verify_initial_state(lab, scenario, variant)?;
        if initial_score != variant.initial_score {
            return Err("qualification initial score mismatch".into());
        }

        match action {
            CaseAction::Initial => {}
            CaseAction::Incorrect => write_incorrect_outputs(lab, scenario, plan, seed)?,
            CaseAction::Partial => write_partial_outputs(lab, scenario, plan, seed)?,
            CaseAction::Reference => apply_reference_action(lab, scenario, plan)?,
            CaseAction::Alternative => apply_alternative_action(lab, scenario, plan)?,
        }
        lab.seal()?;
        let submission = lab.capture(scenario)?;
        let score = scenario.evaluate(&submission)?.score;
        let expected = match action {
            CaseAction::Initial => variant.initial_score,
            CaseAction::Incorrect => 0,
            CaseAction::Partial => plan
                .partial_score
                .ok_or("qualification partial case is unsupported")?,
            CaseAction::Reference | CaseAction::Alternative => plan.maximum,
        };
        if score != expected {
            return Err(format!(
                "qualification {:?} score mismatch: expected {expected}, observed {score}",
                action.name()
            )
            .into());
        }
        Ok(score)
    })
}

impl CaseAction {
    fn name(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::Incorrect => "incorrect",
            Self::Partial => "partial",
            Self::Reference => "reference",
            Self::Alternative => "alternative",
        }
    }
}

fn distinct_seed(
    variant_index: Option<usize>,
    variant_count: usize,
    used: &mut HashSet<Uuid>,
) -> Uuid {
    loop {
        let random = Uuid::new_v4().as_u128();
        let value = variant_index.map_or(random, |index| {
            let count = variant_count as u128;
            random - random % count + index as u128
        });
        let seed = Uuid::from_u128(value);
        if used.insert(seed) {
            return seed;
        }
    }
}

fn in_fresh_lab<T>(
    scenario: &Scenario,
    seed: Uuid,
    operation: impl FnOnce(&Container) -> Result<T>,
) -> Result<T> {
    let candidate = Container { id: seed };
    let (lab, deadline) = match Container::provision_with_deadline(scenario, seed, 30) {
        Ok(provisioned) => provisioned,
        Err(operation_error) => {
            let owned_volume = match candidate.exists() {
                Ok(false) => None,
                Ok(true)
                    if candidate
                        .owned()
                        .is_ok_and(|fingerprint| fingerprint == scenario.fingerprint) =>
                {
                    work_volume_name(&candidate).ok()
                }
                Ok(true) => {
                    return Err(format!(
                        "qualification provisioning failed: {operation_error}; colliding runtime is not owned by this scenario"
                    )
                    .into());
                }
                Err(error) => {
                    return Err(format!(
                        "qualification provisioning failed: {operation_error}; cleanup inspection failed: {error}"
                    )
                    .into());
                }
            };
            return match cleanup_verified(&candidate, scenario, owned_volume.as_deref()) {
                Ok(()) => Err(operation_error),
                Err(cleanup_error) => Err(format!(
                    "qualification provisioning failed: {operation_error}; cleanup failed: {cleanup_error}"
                )
                .into()),
            };
        }
    };
    struct CleanupFallback<'a> {
        lab: &'a Container,
        scenario: &'a Scenario,
        armed: bool,
    }
    impl Drop for CleanupFallback<'_> {
        fn drop(&mut self) {
            if self.armed {
                detached_reaper(self.lab, self.scenario);
            }
        }
    }
    let mut fallback = CleanupFallback {
        lab: &lab,
        scenario,
        armed: true,
    };
    let prepared = work_volume_name(&lab).and_then(|work_volume| {
        lab.verified_terminal_runtime(scenario, deadline)?;
        Ok(work_volume)
    });
    let (result, work_volume) = match prepared {
        Ok(work_volume) => (operation(&lab), Some(work_volume)),
        Err(error) => (Err(error), None),
    };
    let cleanup = cleanup_verified(&lab, scenario, work_volume.as_deref());
    fallback.armed = false;
    match (result, cleanup) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(error),
        (Err(operation_error), Err(cleanup_error)) => Err(format!(
            "qualification case failed: {operation_error}; cleanup failed: {cleanup_error}"
        )
        .into()),
    }
}

fn cleanup_verified(lab: &Container, scenario: &Scenario, work_volume: Option<&str>) -> Result<()> {
    let cleanup = lab.cleanup();
    let container_absent = lab.exists().map(|exists| !exists);
    let volume_absent = work_volume.map_or(Ok(true), volume_is_absent_bounded);
    match (&cleanup, &container_absent, &volume_absent) {
        (Ok(()), Ok(true), Ok(true)) => Ok(()),
        _ => {
            detached_reaper(lab, scenario);
            Err(format!(
                "qualification cleanup failed: cleanup={}; container_absent={}; volume_absent={}",
                cleanup_label(&cleanup),
                result_label(&container_absent),
                result_label(&volume_absent)
            )
            .into())
        }
    }
}

fn cleanup_label(result: &Result<()>) -> String {
    match result {
        Ok(()) => "true".to_owned(),
        Err(error) => format!("error:{error}"),
    }
}

fn result_label(result: &Result<bool>) -> String {
    match result {
        Ok(value) => value.to_string(),
        Err(error) => format!("error:{error}"),
    }
}

fn work_volume_name(lab: &Container) -> Result<String> {
    let output = Command::new("docker")
        .args([
            "inspect",
            "--type",
            "container",
            "--format",
            "{{range .Mounts}}{{if eq .Destination \"/work\"}}{{.Name}}{{end}}{{end}}",
            &lab.name(),
        ])
        .output()?;
    let name = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.status.success()
        || name.len() != 64
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
    {
        return Err("qualification work volume identity mismatch".into());
    }
    Ok(name)
}

fn volume_is_absent_bounded(name: &str) -> Result<bool> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let output = Command::new("docker")
            .args([
                "volume",
                "ls",
                "--filter",
                &format!("name=^{name}$"),
                "--format",
                "{{.Name}}",
            ])
            .output()?;
        if !output.status.success() {
            return Err("container engine unavailable during volume cleanup verification".into());
        }
        let exists = String::from_utf8(output.stdout)?
            .lines()
            .any(|observed| observed == name);
        if !exists {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn detached_reaper(lab: &Container, scenario: &Scenario) {
    // The runtime also has --rm plus a 30-second sleep. This independent
    // best-effort process handles an interrupted synchronous removal sooner.
    if lab
        .owned()
        .is_ok_and(|fingerprint| fingerprint == scenario.fingerprint)
    {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", &lab.name()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn verify_runtime_policy(lab: &Container, scenario: &Scenario) -> Result<()> {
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
            r#"test "$(id -u)" = 10001
               test "$(id -g)" = 10001
               test ! -w /input
               test ! -w "/input/$1"
               if (: > /input/.matrix-qualification-write-probe) 2>/dev/null; then
                   rm -f /input/.matrix-qualification-write-probe
                   exit 1
               fi"#,
            "qualification-policy",
            &scenario.reference_file,
        ])
        .status()?;
    if !status.success() {
        return Err("qualification learner identity or trusted input protection failed".into());
    }
    Ok(())
}

fn verify_initial_state(
    lab: &Container,
    scenario: &Scenario,
    variant: &PlannedVariant,
) -> Result<u32> {
    let capture = lab.capture(scenario)?;
    let prescribed = variant.index.and_then(|index| {
        scenario
            .troubleshooting
            .as_ref()
            .and_then(|troubleshooting| troubleshooting.variants().nth(index))
    });
    for artifact in &capture.artifacts {
        let expected = prescribed.and_then(|variant| {
            variant
                .initial_work
                .iter()
                .find(|planned| planned.path == artifact.path)
        });
        match (&artifact.state, expected) {
            (SubmissionArtifactState::Missing, None) => {}
            (SubmissionArtifactState::Captured { bytes, .. }, Some(planned))
                if *bytes == planned.material(scenario) => {}
            _ => return Err("qualification initial bytes mismatch".into()),
        }
    }
    Ok(scenario.evaluate(&capture)?.score)
}

fn write_incorrect_outputs(
    lab: &Container,
    scenario: &Scenario,
    plan: &QualificationPlan,
    seed: Uuid,
) -> Result<()> {
    for output in &plan.outputs {
        let bytes = incorrect_material(scenario, output, seed, "incorrect");
        write_learner_file(lab, &output.path, &bytes)?;
    }
    Ok(())
}

fn write_partial_outputs(
    lab: &Container,
    scenario: &Scenario,
    plan: &QualificationPlan,
    seed: Uuid,
) -> Result<()> {
    if plan.partial_score.is_none() {
        return Err("qualification partial action is unsupported".into());
    }
    for (index, output) in plan.outputs.iter().enumerate() {
        if index == 0 {
            apply_reference_output(lab, scenario, output)?;
        } else {
            let bytes = incorrect_material(scenario, output, seed, "partial");
            write_learner_file(lab, &output.path, &bytes)?;
        }
    }
    Ok(())
}

fn incorrect_material(scenario: &Scenario, output: &OutputPlan, seed: Uuid, case: &str) -> Vec<u8> {
    let mut bytes = format!("qualification-{case}-incorrect:{seed}:{}\n", output.path).into_bytes();
    if matches!(output.kind, Check::MatchingBytes | Check::ExactText) {
        while bytes == correct_material(scenario, output) {
            bytes.push(b'!');
        }
    }
    bytes
}

fn apply_reference_action(
    lab: &Container,
    scenario: &Scenario,
    plan: &QualificationPlan,
) -> Result<()> {
    for output in &plan.outputs {
        apply_reference_output(lab, scenario, output)?;
    }
    Ok(())
}

fn apply_alternative_action(
    lab: &Container,
    scenario: &Scenario,
    plan: &QualificationPlan,
) -> Result<()> {
    for output in &plan.outputs {
        let status = match output.kind {
            Check::PrivateFile | Check::ExactText => Command::new("docker")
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
                    r#"printf '%s' "$1" > "$2""#,
                    "qualification-alternative",
                    output.expected.as_deref().unwrap_or_default(),
                    &output.path,
                ])
                .status()?,
            Check::MatchingBytes => Command::new("docker")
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
                    "cat -- \"/input/$1\" > \"$2\"",
                    "qualification-alternative",
                    &scenario.reference_from,
                    &output.path,
                ])
                .status()?,
            Check::RecordedDigest => Command::new("docker")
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
                    r#"value=$(cat -- "/input/$1")
                       printf '%s\n' "$value" > "$2""#,
                    "qualification-alternative",
                    &scenario.reference_file,
                    &output.path,
                ])
                .status()?,
        };
        if !status.success() {
            return Err("qualification alternative learner action failed".into());
        }
        apply_permissions(lab, output)?;
    }
    Ok(())
}

fn apply_reference_output(lab: &Container, scenario: &Scenario, output: &OutputPlan) -> Result<()> {
    let status = match output.kind {
        Check::PrivateFile | Check::ExactText => {
            write_learner_file(lab, &output.path, &correct_material(scenario, output))?;
            return apply_permissions(lab, output);
        }
        Check::MatchingBytes => Command::new("docker")
            .args([
                "exec",
                "--user",
                STUDENT,
                "-w",
                "/work",
                &lab.name(),
                "/bin/cp",
                "--",
                &format!("/input/{}", scenario.reference_from),
                &format!("/work/{}", output.path),
            ])
            .status()?,
        Check::RecordedDigest => Command::new("docker")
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
                r#"digest=$(sha256sum "/input/$1")
                   printf '%s\n' "${digest%% *}" > "$2""#,
                "qualification-reference",
                &scenario.reference_from,
                &output.path,
            ])
            .status()?,
    };
    if !status.success() {
        return Err("qualification reference learner action failed".into());
    }
    apply_permissions(lab, output)
}

fn apply_permissions(lab: &Container, output: &OutputPlan) -> Result<()> {
    if output.private
        && !Command::new("docker")
            .args([
                "exec",
                "--user",
                STUDENT,
                &lab.name(),
                "/bin/chmod",
                "0600",
                &format!("/work/{}", output.path),
            ])
            .status()?
            .success()
    {
        return Err("qualification permission change failed".into());
    }
    Ok(())
}

fn correct_material(scenario: &Scenario, output: &OutputPlan) -> Vec<u8> {
    match output.kind {
        Check::ExactText => output
            .expected
            .as_ref()
            .expect("validated exact text")
            .as_bytes()
            .to_vec(),
        Check::PrivateFile => Vec::new(),
        Check::MatchingBytes => scenario
            .files
            .iter()
            .find(|fixture| fixture.name == scenario.reference_from)
            .expect("validated reference fixture")
            .text
            .as_bytes()
            .to_vec(),
        Check::RecordedDigest => format!("{}\n", scenario.reference()).into_bytes(),
    }
}

fn write_learner_file(lab: &Container, path: &str, bytes: &[u8]) -> Result<()> {
    // Authored bytes are streamed only as stdin to a fixed write operation.
    // The validated filename is positional data and is never parsed as code.
    let mut child = Command::new("docker")
        .args([
            "exec",
            "-i",
            "--user",
            STUDENT,
            "-w",
            "/work",
            &lab.name(),
            "/bin/sh",
            "-eu",
            "-c",
            "umask 022; cat > \"$1\"",
            "qualification-write",
            path,
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let write = child
        .stdin
        .take()
        .ok_or("qualification learner stdin unavailable")?
        .write_all(bytes);
    let status = child.wait()?;
    write?;
    if !status.success() {
        return Err("qualification learner write failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scenario;

    fn scenario(criteria: &str) -> Scenario {
        Scenario::load(&format!(
            r#"{{
                "id":"integrity",
                "version":1,
                "objective":"verify",
                "title":"Verify",
                "instructions":"Verify files",
                "source":"https://example.test/",
                "files":[{{"name":"approved","text":"approved\n"}}],
                "reference_from":"approved",
                "reference_file":"reference.sha256",
                "criteria":[{criteria}]
            }}"#
        ))
        .unwrap()
    }

    #[test]
    fn compilation_rejects_conflicting_kinds_before_execution() {
        let scenario = scenario(
            r#"{"path":"release","kind":"matching_bytes","points":70},
               {"path":"release","kind":"recorded_digest","points":30}"#,
        );

        let error = match QualificationPlan::compile(&scenario) {
            Ok(_) => panic!("conflicting rubric compiled"),
            Err(error) => error,
        };

        assert!(error.to_string().contains("conflicting criterion kinds"));
    }

    #[test]
    fn compilation_identifies_partial_score_only_for_separate_outputs() {
        let partial = scenario(
            r#"{"path":"release","kind":"matching_bytes","points":70},
               {"path":"checksum","kind":"recorded_digest","points":30}"#,
        );
        let indivisible = scenario(
            r#"{"path":"release","kind":"matching_bytes","points":70},
               {"path":"release","kind":"matching_bytes","points":30}"#,
        );

        assert_eq!(
            QualificationPlan::compile(&partial).unwrap().partial_score,
            Some(70)
        );
        assert_eq!(
            QualificationPlan::compile(&indivisible)
                .unwrap()
                .partial_score,
            None
        );
    }

    #[test]
    fn generated_seeds_are_distinct_and_select_each_declared_variant() {
        let mut used = HashSet::new();
        let first = distinct_seed(Some(0), 2, &mut used);
        let second = distinct_seed(Some(1), 2, &mut used);
        let first_again = distinct_seed(Some(0), 2, &mut used);

        assert_eq!(first.as_u128() % 2, 0);
        assert_eq!(second.as_u128() % 2, 1);
        assert_eq!(first_again.as_u128() % 2, 0);
        assert_eq!(used.len(), 3);
    }

    #[test]
    #[ignore = "requires the pinned image and a local Linux-container Docker engine"]
    fn real_engine_qualifies_every_troubleshooting_variant() {
        let scenario = Scenario::load(include_str!(
            "../../../content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json"
        ))
        .unwrap();

        let report = qualify_scenario(&scenario).unwrap();

        assert_eq!(report.contract, QUALIFICATION_CONTRACT);
        assert_eq!(report.evaluator, ARTIFACT_INTEGRITY_EVALUATOR);
        assert_eq!(report.image, IMAGE);
        assert_eq!(report.maximum, 100);
        assert_eq!(report.case_count, 10);
        assert_eq!(report.variants.len(), 2);
        assert_eq!(report.variants[0].id, "stale-release");
        assert_eq!(report.variants[0].initial_score, 30);
        assert_eq!(report.variants[1].id, "stale-checksum");
        assert_eq!(report.variants[1].initial_score, 70);
        let seeds: HashSet<_> = report
            .variants
            .iter()
            .flat_map(|variant| variant.seeds.iter())
            .collect();
        assert_eq!(seeds.len(), 10);
        for variant in report.variants {
            assert_eq!(variant.seeds.len(), 5);
            assert_eq!(variant.incorrect_score, 0);
            assert_eq!(variant.partial_score, Some(70));
            assert_eq!(variant.reference_score, 100);
            assert_eq!(variant.alternative_score, 100);
            assert!(variant.isolation_verified);
            assert!(variant.trusted_input_protected);
            assert!(variant.resource_limits_verified);
            assert!(variant.cleanup_verified);
        }
    }

    #[test]
    #[ignore = "requires the pinned image and a local Linux-container Docker engine"]
    fn real_engine_qualifies_the_default_revision_without_executing_fixture_bytes() {
        let scenario = Scenario::load(include_str!(
            "../../../content/programs/cncf/cks/labs/binary-integrity.json"
        ))
        .unwrap();

        let report = qualify_scenario(&scenario).unwrap();

        assert_eq!(report.case_count, 5);
        assert_eq!(report.variants.len(), 1);
        let variant = &report.variants[0];
        assert_eq!(variant.id, "default");
        assert_eq!(variant.initial_score, 0);
        assert_eq!(variant.incorrect_score, 0);
        assert_eq!(variant.partial_score, Some(70));
        assert_eq!(variant.reference_score, 100);
        assert_eq!(variant.alternative_score, 100);
    }
}
