//! `kubernetes-exam/v1`: a timed practical exam made of Kubernetes tasks on a
//! few named clusters (ADR 0019). Each task keeps its own setup, checks and
//! reference solution; the exam adds the cluster (kubectl context) it runs on,
//! its weight and its curriculum domain.

use crate::kubernetes_task::{Access, Task, dns_label};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: &str = "kubernetes-exam/v1";
pub const MAX_CLUSTERS: usize = 4;
pub const MAX_TASKS: usize = 25;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExamCluster {
    /// The kubectl context the learner switches to, such as `k8s-c1`.
    pub context: String,
    pub nodes: u8,
    pub access: Access,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExamTask {
    pub context: String,
    /// Percent of the exam; the weights add up to 100.
    pub weight: u8,
    /// The curriculum domain the task belongs to.
    pub domain: String,
    pub task: Task,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exam {
    pub format: String,
    pub id: String,
    pub version: u32,
    pub program: String,
    /// The objective whose lesson offers the exam.
    pub objective: String,
    pub title: String,
    pub instructions: String,
    pub source: String,
    /// The exam duration, which is also the attempt's lifetime.
    pub ttl_seconds: u32,
    pub pass_percent: u8,
    pub clusters: Vec<ExamCluster>,
    pub tasks: Vec<ExamTask>,
}

pub const MANIFEST_FORMAT: &str = "kubernetes-exam-manifest/v1";

/// How authors write an exam: the tasks are references to task files, so a
/// task has one source; [`compose`] embeds them into the published document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExamManifest {
    pub format: String,
    pub id: String,
    pub version: u32,
    pub program: String,
    pub objective: String,
    pub title: String,
    pub instructions: String,
    pub source: String,
    pub ttl_seconds: u32,
    pub pass_percent: u8,
    pub clusters: Vec<ExamCluster>,
    pub tasks: Vec<ManifestTask>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestTask {
    /// A task file relative to the manifest.
    pub file: String,
    pub context: String,
    pub weight: u8,
    pub domain: String,
}

/// The published exam: each task file loaded by `load` and embedded.
pub fn compose<E>(
    manifest: ExamManifest,
    mut load: impl FnMut(&str) -> Result<Task, E>,
) -> Result<Exam, E> {
    let tasks = manifest
        .tasks
        .into_iter()
        .map(|item| {
            Ok(ExamTask {
                task: load(&item.file)?,
                context: item.context,
                weight: item.weight,
                domain: item.domain,
            })
        })
        .collect::<Result<_, E>>()?;
    Ok(Exam {
        format: FORMAT.to_owned(),
        id: manifest.id,
        version: manifest.version,
        program: manifest.program,
        objective: manifest.objective,
        title: manifest.title,
        instructions: manifest.instructions,
        source: manifest.source,
        ttl_seconds: manifest.ttl_seconds,
        pass_percent: manifest.pass_percent,
        clusters: manifest.clusters,
        tasks,
    })
}

/// One graded check, with points scaled by its task's weight so that the
/// maximum of the whole exam is 10 000 (100 points × 100%).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeightedCriterion {
    /// `task-id/check-id`.
    pub path: String,
    pub earned: u32,
    pub possible: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamGrade {
    pub score: u32,
    pub maximum: u32,
    pub criteria: Vec<WeightedCriterion>,
}

impl ExamGrade {
    /// The exam result in percent, rounded half up.
    pub fn percent(&self) -> u32 {
        if self.maximum == 0 {
            return 0;
        }
        (self.score * 100 + self.maximum / 2) / self.maximum
    }
}

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl Exam {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.format != FORMAT {
            return Err("an exam must declare kubernetes-exam/v1");
        }
        if !identifier(&self.id)
            || !identifier(&self.program)
            || !identifier(&self.objective)
            || self.version == 0
        {
            return Err("an exam needs kebab-case identifiers and a positive version");
        }
        if self.title.trim().is_empty()
            || self.title.len() > 512
            || self.instructions.trim().is_empty()
            || !self.source.starts_with("https://")
        {
            return Err("an exam needs a title, instructions and an https source");
        }
        if !(300..=7200).contains(&self.ttl_seconds) || !(1..=100).contains(&self.pass_percent) {
            return Err("an exam lasts 5 to 120 minutes and passes at 1 to 100 percent");
        }
        if self.clusters.is_empty() || self.clusters.len() > MAX_CLUSTERS {
            return Err("an exam uses one to four clusters");
        }
        let mut clusters = BTreeMap::new();
        for cluster in &self.clusters {
            if !dns_label(&cluster.context)
                || cluster.context.len() > 16
                || !(1..=2).contains(&cluster.nodes)
                || clusters.insert(cluster.context.as_str(), cluster).is_some()
            {
                return Err("cluster contexts are unique short DNS labels with one or two nodes");
            }
        }
        if self.tasks.is_empty() || self.tasks.len() > MAX_TASKS {
            return Err("an exam has one to twenty-five tasks");
        }
        let mut ids = BTreeSet::new();
        let mut namespaces: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut total = 0_u32;
        for item in &self.tasks {
            item.task.validate()?;
            let cluster = clusters
                .get(item.context.as_str())
                .ok_or("a task runs on a declared cluster")?;
            if item.task.cluster.nodes > cluster.nodes || item.task.cluster.access != cluster.access
            {
                return Err("a task needs no more nodes or access than its cluster provides");
            }
            if item.weight == 0 || !identifier(&item.domain) || !ids.insert(item.task.id.as_str()) {
                return Err("tasks have unique ids, a domain and a positive weight");
            }
            let used = namespaces.entry(item.context.as_str()).or_default();
            for namespace in item.task.namespaces() {
                if !used.insert(namespace) {
                    return Err("two tasks on the same cluster use the same namespace");
                }
            }
            total += u32::from(item.weight);
        }
        if total != 100 {
            return Err("task weights add up to 100");
        }
        Ok(())
    }

    /// Weighted grade from the checks each task passed, in task order.
    pub fn grade(&self, passed: &[Vec<&str>]) -> Result<ExamGrade, &'static str> {
        if passed.len() != self.tasks.len() {
            return Err("one list of passed checks per task");
        }
        let mut criteria = Vec::new();
        for (item, passed) in self.tasks.iter().zip(passed) {
            let weight = u32::from(item.weight);
            for check in &item.task.checks {
                let possible = check.points * weight;
                criteria.push(WeightedCriterion {
                    path: format!("{}/{}", item.task.id, check.id),
                    earned: if passed.contains(&check.id.as_str()) {
                        possible
                    } else {
                        0
                    },
                    possible,
                });
            }
        }
        Ok(ExamGrade {
            score: criteria.iter().map(|criterion| criterion.earned).sum(),
            maximum: criteria.iter().map(|criterion| criterion.possible).sum(),
            criteria,
        })
    }

    /// Earned and possible weighted points per domain, in first-seen order.
    pub fn domains(&self, grade: &ExamGrade) -> Vec<(String, u32, u32)> {
        domain_totals(
            self.tasks
                .iter()
                .map(|item| (item.task.id.as_str(), item.domain.as_str())),
            &grade.criteria,
        )
    }
}

/// How a task ended: every point, some points or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskOutcome {
    Complete,
    Partial,
    NoPoints,
}

/// Earned and possible weighted points of one task, from criteria named
/// `task/check`.
pub fn task_totals(task: &str, criteria: &[WeightedCriterion]) -> (u32, u32) {
    let prefix = format!("{task}/");
    criteria
        .iter()
        .filter(|criterion| criterion.path.starts_with(&prefix))
        .fold((0, 0), |(earned, possible), criterion| {
            (earned + criterion.earned, possible + criterion.possible)
        })
}

pub fn task_outcome(earned: u32, possible: u32) -> TaskOutcome {
    if possible > 0 && earned >= possible {
        TaskOutcome::Complete
    } else if earned > 0 {
        TaskOutcome::Partial
    } else {
        TaskOutcome::NoPoints
    }
}

/// Earned and possible weighted points per domain, in first-seen order of
/// the `(task, domain)` pairs.
pub fn domain_totals<'a>(
    tasks: impl IntoIterator<Item = (&'a str, &'a str)>,
    criteria: &[WeightedCriterion],
) -> Vec<(String, u32, u32)> {
    let mut rows: Vec<(String, u32, u32)> = Vec::new();
    for (task, domain) in tasks {
        let (earned, possible) = task_totals(task, criteria);
        match rows.iter_mut().find(|row| row.0 == domain) {
            Some(row) => {
                row.1 += earned;
                row.2 += possible;
            }
            None => rows.push((domain.to_owned(), earned, possible)),
        }
    }
    rows
}

/// What a graded mock exam suggests doing next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Advice {
    /// Tasks never opened and worth no points: time ran out before them.
    pub blank: Vec<String>,
    /// Weighted points those tasks were worth.
    pub blank_points: u32,
    /// The domain with the lowest share of its points, unless every domain
    /// earned all of them: name, earned and possible weighted points.
    pub weakest: Option<(String, u32, u32)>,
}

/// One task as the advice reads it: id, domain and seconds spent on it.
pub struct TaskTime<'a> {
    pub task: &'a str,
    pub domain: &'a str,
    pub seconds: u32,
}

/// Blank tasks point to time management; the weakest domain points to the
/// topic to train. A blank task is one that earned nothing and was never
/// opened, so a hard task the learner tried is not counted as blank.
pub fn advice(tasks: &[TaskTime<'_>], criteria: &[WeightedCriterion]) -> Advice {
    let mut out = Advice::default();
    for task in tasks {
        let (earned, possible) = task_totals(task.task, criteria);
        if earned == 0 && task.seconds == 0 && possible > 0 {
            out.blank.push(task.task.to_owned());
            out.blank_points += possible;
        }
    }
    out.weakest = domain_totals(tasks.iter().map(|task| (task.task, task.domain)), criteria)
        .into_iter()
        .filter(|(_, earned, possible)| *possible > 0 && earned < possible)
        .min_by(|a, b| {
            // a.1 / a.2 < b.1 / b.2 without floating point.
            (u64::from(a.1) * u64::from(b.2)).cmp(&(u64::from(b.1) * u64::from(a.2)))
        });
    out
}

/// A check the learner did not pass, with what a review card needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedCheck {
    pub task: String,
    pub task_title: String,
    pub objective: String,
    pub check: String,
    pub description: String,
    /// The task's solution as a script ([`crate::kubernetes_task::solution_script`]).
    pub solution: String,
}

/// The checks of a graded exam that earned fewer points than possible, in
/// task and check order. A check missing from the grade counts as failed.
pub fn failed_checks(exam: &Exam, criteria: &[WeightedCriterion]) -> Vec<FailedCheck> {
    exam.tasks
        .iter()
        .flat_map(|item| {
            let task = &item.task;
            let solution = crate::kubernetes_task::solution_script(&task.solution);
            task.checks
                .iter()
                .filter(|check| {
                    let path = format!("{}/{}", task.id, check.id);
                    !criteria.iter().any(|criterion| {
                        criterion.path == path && criterion.earned >= criterion.possible
                    })
                })
                .map(move |check| FailedCheck {
                    task: task.id.clone(),
                    task_title: task.title.clone(),
                    objective: task.objective.clone(),
                    check: check.id.clone(),
                    description: check.description.clone(),
                    solution: solution.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_checks_carry_the_solution_of_their_task() {
        let exam = exam();
        let first = &exam.tasks[0].task;
        let criteria = vec![
            WeightedCriterion {
                path: format!("{}/replicas", first.id),
                earned: 60,
                possible: 60,
            },
            WeightedCriterion {
                path: format!("{}/ready", first.id),
                earned: 0,
                possible: 40,
            },
        ];
        let failed = failed_checks(&exam, &criteria);
        assert_eq!(failed[0].task, first.id);
        assert_eq!(failed[0].check, "ready");
        assert!(failed[0].solution.starts_with("kubectl -n "));
        assert!(failed[0].solution.contains("--replicas=3"));
        let total_checks: usize = exam.tasks.iter().map(|item| item.task.checks.len()).sum();
        assert_eq!(
            failed.len(),
            total_checks - 1,
            "checks absent from the grade count as failed"
        );
    }

    fn task(id: &str, namespace: &str) -> serde_json::Value {
        serde_json::json!({
            "format": "kubernetes-task/v1", "id": id, "version": 1, "program": "cka",
            "objective": "workloads-1", "title": "Scale web", "instructions": "Scale web to three replicas.",
            "source": "https://kubernetes.io/docs/concepts/workloads/controllers/deployment/",
            "ttl_seconds": 1800, "cluster": {"nodes": 1, "access": "namespace"},
            "setup": [{"kubectl": ["create", "namespace", namespace]}],
            "checks": [
                {"id": "replicas", "description": "three replicas", "points": 60, "type": "jsonpath",
                 "resource": "deployment/web", "namespace": namespace, "path": "{.spec.replicas}", "equals": "3"},
                {"id": "ready", "description": "ready", "points": 40, "type": "ready",
                 "resource": "deployment/web", "namespace": namespace}
            ],
            "solution": [{"kubectl": ["-n", namespace, "scale", "deployment/web", "--replicas=3"]}]
        })
    }

    fn exam() -> Exam {
        serde_json::from_value(serde_json::json!({
            "format": FORMAT, "id": "cka-mock-a", "version": 1, "program": "cka", "objective": "workloads-1",
            "title": "CKA mock exam A", "instructions": "Solve every task in its context.",
            "source": "https://training.linuxfoundation.org/certification/certified-kubernetes-administrator-cka/",
            "ttl_seconds": 7200, "pass_percent": 66,
            "clusters": [{"context": "k8s-c1", "nodes": 1, "access": "namespace"},
                         {"context": "k8s-c2", "nodes": 2, "access": "namespace"}],
            "tasks": [
                {"context": "k8s-c1", "weight": 30, "domain": "workloads", "task": task("t-one", "one")},
                {"context": "k8s-c1", "weight": 30, "domain": "workloads", "task": task("t-two", "two")},
                {"context": "k8s-c2", "weight": 40, "domain": "storage", "task": task("t-three", "one")}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn package_exam_manifests_compose_into_valid_exams() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut found = 0;
        for vendor in std::fs::read_dir(&root).unwrap() {
            for program in std::fs::read_dir(vendor.unwrap().path()).unwrap() {
                let Ok(entries) = std::fs::read_dir(program.unwrap().path().join("exams")) else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    let manifest: ExamManifest =
                        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                    assert_eq!(manifest.format, MANIFEST_FORMAT);
                    let directory = path.parent().unwrap().to_owned();
                    let exam = compose(manifest, |file| {
                        serde_json::from_str::<Task>(
                            &std::fs::read_to_string(directory.join(file))
                                .map_err(|e| e.to_string())?,
                        )
                        .map_err(|e| e.to_string())
                    })
                    .unwrap();
                    assert_eq!(exam.validate(), Ok(()), "{}", path.display());
                    found += 1;
                }
            }
        }
        assert!(found > 0, "the packages contain at least one exam");
    }

    #[test]
    fn a_valid_exam_spreads_tasks_over_clusters() {
        assert_eq!(exam().validate(), Ok(()));
    }

    #[test]
    fn tasks_on_one_cluster_cannot_share_a_namespace() {
        let mut exam = exam();
        exam.tasks[1].task = serde_json::from_value(task("t-two", "one")).unwrap();
        assert_eq!(
            exam.validate(),
            Err("two tasks on the same cluster use the same namespace")
        );
    }

    #[test]
    fn weights_clusters_and_access_are_checked() {
        let mut uneven = exam();
        uneven.tasks[0].weight = 20;
        assert_eq!(uneven.validate(), Err("task weights add up to 100"));
        let mut unknown = exam();
        unknown.tasks[0].context = "k8s-c9".into();
        assert!(unknown.validate().is_err());
        let mut bigger = exam();
        bigger.tasks[0].task.cluster.nodes = 2;
        assert!(bigger.validate().is_err());
    }

    #[test]
    fn grades_weigh_each_task_and_group_by_domain() {
        let exam = exam();
        let grade = exam
            .grade(&[vec!["replicas", "ready"], vec!["replicas"], vec![]])
            .unwrap();
        // 30 × 100 + 30 × 60 + 0 = 4 800 of 10 000.
        assert_eq!((grade.score, grade.maximum), (4_800, 10_000));
        assert_eq!(grade.percent(), 48);
        assert_eq!(grade.criteria[0].path, "t-one/replicas");
        assert_eq!(
            exam.domains(&grade),
            vec![
                ("workloads".into(), 4_800, 6_000),
                ("storage".into(), 0, 4_000)
            ]
        );
        assert!(exam.grade(&[vec![]]).is_err());
        assert_eq!(task_totals("t-two", &grade.criteria), (1_800, 3_000));
        assert_eq!(task_outcome(1_800, 3_000), TaskOutcome::Partial);
        assert_eq!(task_outcome(3_000, 3_000), TaskOutcome::Complete);
        assert_eq!(task_outcome(0, 4_000), TaskOutcome::NoPoints);
    }

    #[test]
    fn advice_separates_blank_tasks_from_the_weakest_domain() {
        let criteria = vec![
            WeightedCriterion {
                path: "a/x".into(),
                earned: 600,
                possible: 600,
            },
            WeightedCriterion {
                path: "b/x".into(),
                earned: 100,
                possible: 900,
            },
            WeightedCriterion {
                path: "c/x".into(),
                earned: 0,
                possible: 800,
            },
            WeightedCriterion {
                path: "d/x".into(),
                earned: 0,
                possible: 500,
            },
        ];
        let tasks = [
            TaskTime {
                task: "a",
                domain: "workloads",
                seconds: 120,
            },
            TaskTime {
                task: "b",
                domain: "troubleshooting",
                seconds: 600,
            },
            TaskTime {
                task: "c",
                domain: "networking",
                seconds: 0,
            },
            TaskTime {
                task: "d",
                domain: "troubleshooting",
                seconds: 30,
            },
        ];
        let advice = advice(&tasks, &criteria);
        assert_eq!(advice.blank, ["c"], "d was opened, so it is not blank");
        assert_eq!(advice.blank_points, 800);
        assert_eq!(advice.weakest, Some(("networking".into(), 0, 800)));
        let perfect = [TaskTime {
            task: "a",
            domain: "workloads",
            seconds: 1,
        }];
        assert_eq!(super::advice(&perfect, &criteria).weakest, None);
    }
}
