//! The tasks of a Kubernetes mock exam (ADR 0019) on the practical exam page:
//! a navigator, the open task with its cluster, a flag and a draft, and after
//! grading the points and time per task and the result per domain. Forms post
//! to the server; nothing here needs page script.

use crate::{LabCriterionResult, Locale};
use learning_domain::kubernetes_exam::{
    TaskOutcome, WeightedCriterion, domain_totals, task_outcome, task_totals,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamCheck {
    pub id: String,
    pub description: String,
    pub points: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamTask {
    /// 1-based position in the exam.
    pub ordinal: u32,
    pub id: String,
    pub title: String,
    pub instructions: String,
    /// The kubectl context of the task's cluster.
    pub context: String,
    pub weight: u32,
    pub domain: String,
    pub flagged: bool,
    pub draft: String,
    pub revision: i32,
    pub viewed_seconds: u32,
    /// The checks, shown only after grading.
    #[serde(default)]
    pub checks: Option<Vec<ExamCheck>>,
    /// The key of this task's draft form while the attempt is open.
    #[serde(default)]
    pub csrf: Option<String>,
    /// The solution script, shown only after grading.
    #[serde(default)]
    pub solution: Option<String>,
    /// The lesson on the task's objective, shown only after grading.
    #[serde(default)]
    pub lesson: Option<LessonLink>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonLink {
    pub edition: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AttemptScore {
    pub at: String,
    pub score: u32,
    pub maximum: u32,
    /// The attempt on screen.
    pub current: bool,
}

/// What the graded exam offers next: review cards from missed checks and
/// the learner's attempts at the same exam.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamReview {
    pub attempts: Vec<AttemptScore>,
    /// Missed checks whose task has a lesson, so a card can be made.
    pub missed: u32,
    /// Review cards already made from this attempt.
    pub cards: u32,
    pub csrf: String,
}

fn minutes(seconds: u32) -> String {
    format!("{}m {:02}s", seconds / 60, seconds % 60)
}

fn points(weighted: u32) -> String {
    format!("{}.{}", weighted / 100, (weighted % 100) / 10)
}

pub fn navigator(locale: Locale, route: &str, tasks: &[ExamTask], current: u32) -> AnyView {
    view! {
        <nav class="exam-task-nav" aria-label=locale.text("Exam tasks", "Tarefas da prova")>
            <ol>{tasks.iter().map(|task| {
                let open = task.ordinal == current;
                view! {
                    <li data-flagged=task.flagged.to_string()>
                        <a href=format!("{route}?task={}", task.ordinal) aria-current=open.then_some("step")>
                            <span class="exam-task-number">{format!("T{}", task.ordinal)}</span>
                            <span class="exam-task-name">{task.title.clone()}</span>
                            <small>{format!("{}% · {}", task.weight, task.context)}</small>
                            {task.flagged.then(|| view! {
                                <span class="exam-task-flag">{locale.text("flagged", "sinalizada")}</span>
                            })}
                        </a>
                    </li>
                }
            }).collect_view()}</ol>
        </nav>
    }
    .into_any()
}

pub fn task_panel(locale: Locale, route: &str, tasks: &[ExamTask], current: u32) -> AnyView {
    let Some(task) = tasks.iter().find(|task| task.ordinal == current).cloned() else {
        return ().into_any();
    };
    let total = tasks.len() as u32;
    let previous = (task.ordinal > 1).then(|| task.ordinal - 1);
    let next = (task.ordinal < total).then(|| task.ordinal + 1);
    let switch = format!("kubectl config use-context {}", task.context);
    view! {
        <section class="exam-task" aria-labelledby="exam-task-title">
            <p class="exam-task-meta">{format!("{} {} {} {} · {} {}% · {}",
                locale.text("Task", "Tarefa"), task.ordinal, locale.text("of", "de"), total,
                locale.text("weight", "peso"), task.weight, task.domain)}</p>
            <h2 id="exam-task-title">{task.title.clone()}</h2>
            <div class="exam-task-context">
                <p>{locale.text("Before you start, switch to the task's cluster:",
                    "Antes de começar, troque de cluster:")}</p>
                <code>{switch}</code>
            </div>
            <p class="exam-task-text">{task.instructions.clone()}</p>
            <p class="exam-task-note">{locale.text(
                "The grading checks stay hidden until the exam is graded. Partial credit is possible.",
                "Os critérios de correção ficam ocultos até o fim da prova. Nota parcial é possível.")}</p>
            {task.csrf.clone().map(|csrf| view! {
                <form class="exam-task-draft" method="post" action=format!("{route}/tasks/{}", task.ordinal)>
                    <input type="hidden" name="csrf" value=csrf/>
                    <input type="hidden" name="revision" value=task.revision/>
                    <label class="exam-task-flag-toggle">
                        <input type="checkbox" name="flagged" value="on" checked=task.flagged/>
                        {locale.text("Flag this task to come back later", "Sinalizar para voltar depois")}
                    </label>
                    <label for="exam-task-draft">{locale.text("Task notes", "Rascunho da tarefa")}</label>
                    <textarea id="exam-task-draft" name="draft" rows="5" maxlength="16384">{crate::textarea_text(&task.draft)}</textarea>
                    <button type="submit">{locale.text("Save notes", "Salvar rascunho")}</button>
                </form>
            })}
            <nav class="exam-task-pager" aria-label=locale.text("Previous and next task", "Tarefa anterior e próxima")>
                {previous.map(|ordinal| view! {
                    <a href=format!("{route}?task={ordinal}")>{locale.text("Previous", "Anterior")}</a>
                })}
                <span>{format!("{} {}", tasks.iter().filter(|task| task.flagged).count(),
                    locale.text("flagged", "sinalizadas"))}</span>
                {next.map(|ordinal| view! {
                    <a href=format!("{route}?task={ordinal}")>{locale.text("Next", "Próxima")}</a>
                })}
            </nav>
        </section>
    }
    .into_any()
}

fn outcome_label(locale: Locale, outcome: TaskOutcome) -> &'static str {
    match outcome {
        TaskOutcome::Complete => locale.text("Complete", "Completa"),
        TaskOutcome::Partial => locale.text("Partial", "Parcial"),
        TaskOutcome::NoPoints => locale.text("No points", "Sem pontos"),
    }
}

/// Points, time and checks per task, and the result per domain.
/// The question and answer of a review card made from a missed check.
pub fn review_card_text(
    locale: Locale,
    check: &learning_domain::kubernetes_exam::FailedCheck,
) -> (String, String) {
    let question = format!(
        "{} {}\n{} {}\n{}",
        locale.text("Mock exam:", "Simulado:"),
        check.task_title,
        locale.text("Check:", "Critério:"),
        check.description,
        locale.text("Which commands get it done?", "Quais comandos resolvem?")
    );
    (question, check.solution.clone())
}

fn attempt_percent(score: u32, maximum: u32) -> u32 {
    (score * 100 + maximum / 2)
        .checked_div(maximum)
        .unwrap_or(0)
}

fn review_section(locale: Locale, route: &str, review: ExamReview) -> AnyView {
    let code = locale.code();
    let cards = if review.cards > 0 {
        view! {
            <p class="exam-review-cards">{format!("{} {}", review.cards,
                locale.text("review cards made from your mistakes.", "cartões de revisão criados a partir dos seus erros."))}" "
                <a href=format!("/{code}/reviews")>{locale.text("Open spaced review", "Abrir a revisão espaçada")}</a></p>
        }
        .into_any()
    } else if review.missed > 0 {
        view! {
            <form method="post" action=format!("{route}/cards") class="exam-review-cards">
                <input type="hidden" name="csrf" value=review.csrf/>
                <button type="submit">{format!("{} ({})",
                    locale.text("Make flashcards from mistakes", "Gerar flashcards dos erros"), review.missed)}</button>
            </form>
        }
        .into_any()
    } else {
        ().into_any()
    };
    view! {
        <section class="exam-review" aria-labelledby="exam-review-title">
            <h3 id="exam-review-title">{locale.text("Next steps", "O que fazer agora")}</h3>
            {cards}
            {(review.attempts.len() > 1).then(|| view! {
                <h4>{locale.text("Your attempts", "Suas tentativas")}</h4>
                <ol class="exam-attempts">{review.attempts.into_iter().map(|attempt| view! {
                    <li aria-current=attempt.current.then_some("true")>
                        <time datetime=attempt.at.clone()>{attempt.at.chars().take(10).collect::<String>()}</time>
                        <strong>{format!("{}%", attempt_percent(attempt.score, attempt.maximum))}</strong>
                    </li>
                }).collect_view()}</ol>
            })}
        </section>
    }
    .into_any()
}

pub fn results(
    locale: Locale,
    route: &str,
    tasks: &[ExamTask],
    criteria: &[LabCriterionResult],
    review: Option<ExamReview>,
) -> AnyView {
    let code = locale.code();
    let criteria: Vec<WeightedCriterion> = criteria
        .iter()
        .map(|criterion| WeightedCriterion {
            path: criterion.path.clone(),
            earned: criterion.earned,
            possible: criterion.possible,
        })
        .collect();
    let counts = tasks.iter().fold([0_u32; 3], |mut counts, task| {
        let (earned, possible) = task_totals(&task.id, &criteria);
        counts[match task_outcome(earned, possible) {
            TaskOutcome::Complete => 0,
            TaskOutcome::Partial => 1,
            TaskOutcome::NoPoints => 2,
        }] += 1;
        counts
    });
    let used: u32 = tasks.iter().map(|task| task.viewed_seconds).sum();
    let domains = domain_totals(
        tasks
            .iter()
            .map(|task| (task.id.as_str(), task.domain.as_str())),
        &criteria,
    );
    view! {
        <section class="exam-results" aria-labelledby="exam-results-title">
            <h2 id="exam-results-title">{locale.text("Results by task", "Correção por tarefa")}</h2>
            <dl class="exam-result-counts">
                <div><dt>{locale.text("Complete", "Completas")}</dt><dd>{counts[0]}</dd></div>
                <div><dt>{locale.text("Partial", "Parciais")}</dt><dd>{counts[1]}</dd></div>
                <div><dt>{locale.text("No points", "Sem pontos")}</dt><dd>{counts[2]}</dd></div>
                <div><dt>{locale.text("Time on tasks", "Tempo nas tarefas")}</dt><dd>{minutes(used)}</dd></div>
            </dl>
            <ol class="exam-result-tasks">{tasks.iter().map(|task| {
                let (earned, possible) = task_totals(&task.id, &criteria);
                let outcome = task_outcome(earned, possible);
                let passed = |check: &str| criteria.iter()
                    .any(|criterion| criterion.path == format!("{}/{check}", task.id) && criterion.earned > 0);
                view! {
                    <li>
                        <details>
                            <summary>
                                <span class="exam-task-number">{format!("T{}", task.ordinal)}</span>
                                <span>{task.title.clone()}</span>
                                <span>{format!("{} / {}", points(earned), points(possible))}</span>
                                <span>{minutes(task.viewed_seconds)}</span>
                                <span class="exam-outcome" data-outcome=match outcome {
                                    TaskOutcome::Complete => "complete",
                                    TaskOutcome::Partial => "partial",
                                    TaskOutcome::NoPoints => "none",
                                }>{outcome_label(locale, outcome)}</span>
                            </summary>
                            <p class="exam-task-meta">{format!("{} · {} {}% · {}", task.domain,
                                locale.text("weight", "peso"), task.weight, task.context)}</p>
                            <ul class="exam-checks">{task.checks.clone().unwrap_or_default().into_iter().map(|check| {
                                let ok = passed(&check.id);
                                view! {
                                    <li data-passed=ok.to_string()>
                                        <span aria-hidden="true">{if ok { "✓" } else { "✗" }}</span>
                                        <span>{check.description}</span>
                                        <small>{format!("{} {}", check.points, locale.text("points", "pontos"))}</small>
                                        <span class="visually-hidden">{if ok {
                                            locale.text("passed", "aprovado")
                                        } else {
                                            locale.text("not passed", "não aprovado")
                                        }}</span>
                                    </li>
                                }
                            }).collect_view()}</ul>
                            {task.lesson.clone().map(|lesson| view! {
                                <p class="exam-task-lesson">{locale.text("Lesson:", "Aula:")}" "
                                    <a href=format!("/{code}/lessons/{}", lesson.edition)>{lesson.title}</a></p>
                            })}
                            {task.solution.clone().map(|solution| view! {
                                <details class="exam-solution">
                                    <summary>{locale.text("Solution", "Solução")}</summary>
                                    <pre><code>{solution}</code></pre>
                                </details>
                            })}
                        </details>
                    </li>
                }
            }).collect_view()}</ol>
            <h3>{locale.text("By domain", "Por domínio")}</h3>
            <ul class="exam-result-domains">{domains.into_iter().map(|(domain, earned, possible)| view! {
                <li><span>{domain}</span><strong>{format!("{} / {}", points(earned), points(possible))}</strong></li>
            }).collect_view()}</ul>
            {review.map(|review| review_section(locale, route, review))}
        </section>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn review_cards_ask_for_the_commands_behind_a_missed_check() {
        let check = learning_domain::kubernetes_exam::FailedCheck {
            task: "scale-web".into(),
            task_title: "Scale web".into(),
            objective: "workloads-1".into(),
            check: "ready".into(),
            description: "web is ready".into(),
            solution: "kubectl scale deployment/web --replicas=3".into(),
        };
        let (question, answer) = review_card_text(Locale::Portuguese, &check);
        assert_eq!(
            question,
            "Simulado: Scale web\nCritério: web is ready\nQuais comandos resolvem?"
        );
        assert_eq!(answer, "kubectl scale deployment/web --replicas=3");
    }

    fn tasks(graded: bool) -> Vec<ExamTask> {
        let task = |ordinal: u32, id: &str, weight: u32, flagged: bool| ExamTask {
            ordinal,
            id: id.into(),
            title: format!("Task {id}"),
            instructions: "Do it.".into(),
            context: format!("k8s-c{ordinal}"),
            weight,
            domain: "workloads".into(),
            flagged,
            draft: "my notes".into(),
            revision: 2,
            viewed_seconds: 125,
            checks: graded.then(|| {
                vec![
                    ExamCheck {
                        id: "a".into(),
                        description: "First check".into(),
                        points: 60,
                    },
                    ExamCheck {
                        id: "b".into(),
                        description: "Second check".into(),
                        points: 40,
                    },
                ]
            }),
            csrf: (!graded).then(|| "key".into()),
            solution: graded.then(|| format!("kubectl scale deployment/{id} --replicas=3")),
            lesson: (graded && ordinal == 1).then(|| LessonLink {
                edition: "e1".into(),
                title: "Rolling updates".into(),
            }),
        };
        vec![task(1, "one", 60, false), task(2, "two", 40, true)]
    }

    #[test]
    fn the_open_task_shows_its_cluster_flag_and_draft() {
        let tasks = tasks(false);
        let route = "/pt-BR/exams/practical/a1";
        let nav = navigator(Locale::Portuguese, route, &tasks, 2).to_html();
        assert!(
            nav.contains("href=\"/pt-BR/exams/practical/a1?task=2\"")
                && nav.contains("aria-current=\"step\"")
        );
        assert!(nav.contains(">sinalizada<"));
        let panel = task_panel(Locale::Portuguese, route, &tasks, 2).to_html();
        assert!(panel.contains("Tarefa 2 de 2 · peso 40% · workloads"));
        assert!(panel.contains("kubectl config use-context k8s-c2"));
        assert!(panel.contains("action=\"/pt-BR/exams/practical/a1/tasks/2\""));
        assert!(panel.contains(">my notes</textarea>"));
        assert!(panel.contains("href=\"/pt-BR/exams/practical/a1?task=1\">Anterior"));
        assert!(
            !panel.contains("First check"),
            "checks stay hidden before grading"
        );
    }

    #[test]
    fn graded_results_offer_solutions_lessons_cards_and_history() {
        let criteria = vec![LabCriterionResult {
            path: "one/a".into(),
            earned: 0,
            possible: 3_600,
        }];
        let review = ExamReview {
            attempts: vec![
                AttemptScore {
                    at: "2026-11-14T10:00:00+00:00".into(),
                    score: 64,
                    maximum: 100,
                    current: false,
                },
                AttemptScore {
                    at: "2026-11-29T10:00:00+00:00".into(),
                    score: 74,
                    maximum: 100,
                    current: true,
                },
            ],
            missed: 3,
            cards: 0,
            csrf: "cards-key".into(),
        };
        let route = "/pt-BR/exams/practical/a1";
        let html = results(
            Locale::Portuguese,
            route,
            &tasks(true),
            &criteria,
            Some(review.clone()),
        )
        .to_html();
        assert!(html.contains("Aula:") && html.contains("href=\"/pt-BR/lessons/e1\""));
        assert!(html.contains("<summary>Solução</summary>"));
        assert!(html.contains("kubectl scale deployment/one --replicas=3"));
        assert!(html.contains("action=\"/pt-BR/exams/practical/a1/cards\""));
        assert!(html.contains("Gerar flashcards dos erros (3)"));
        assert!(
            html.contains("Suas tentativas") && html.contains(">64%<") && html.contains(">74%<")
        );
        let made = results(
            Locale::Portuguese,
            route,
            &tasks(true),
            &criteria,
            Some(ExamReview { cards: 3, ..review }),
        )
        .to_html();
        assert!(made.contains("3 cartões de revisão criados"));
        assert!(!made.contains("/cards\""));
    }

    #[test]
    fn results_show_points_time_checks_and_domains() {
        let criteria = vec![
            LabCriterionResult {
                path: "one/a".into(),
                earned: 3_600,
                possible: 3_600,
            },
            LabCriterionResult {
                path: "one/b".into(),
                earned: 2_400,
                possible: 2_400,
            },
            LabCriterionResult {
                path: "two/a".into(),
                earned: 2_400,
                possible: 2_400,
            },
            LabCriterionResult {
                path: "two/b".into(),
                earned: 0,
                possible: 1_600,
            },
        ];
        let html = results(
            Locale::Portuguese,
            "/pt-BR/exams/practical/a1",
            &tasks(true),
            &criteria,
            None,
        )
        .to_html();
        assert!(html.contains("60.0 / 60.0") && html.contains("24.0 / 40.0"));
        assert!(html.contains(">Completa<") && html.contains(">Parcial<"));
        assert!(html.contains("2m 05s") && html.contains("4m 10s"));
        assert!(html.contains("Second check") && html.contains("data-passed=\"false\""));
        assert!(html.contains("<span>workloads</span><strong>84.0 / 100.0</strong>"));
    }
}
