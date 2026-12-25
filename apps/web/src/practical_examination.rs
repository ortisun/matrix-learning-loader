use crate::{Locale, terminal::Terminal};
use learning_domain::examination::AccessProfile;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PracticalBlueprint {
    pub id: String,
    pub title: String,
    pub program: String,
    pub duration_seconds: i32,
    pub access_profile: AccessProfile,
    pub attempt_id: Option<String>,
    pub csrf: String,
    /// The program's id, for the Simulados filter.
    #[serde(default)]
    pub program_key: String,
    /// The program's passing percentage, when its exam facts give one.
    #[serde(default)]
    pub passing: Option<u8>,
    #[serde(default)]
    pub outcome: Option<ExamOutcome>,
    #[serde(default)]
    pub previous: Vec<(String, ExamOutcome)>,
    #[serde(default)]
    pub retake_csrf: Option<String>,
}

/// The learner's outcome for a single attempt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamOutcome {
    /// `active` or `submitted` for theory; a laboratory state, `completed`
    /// when graded, for practical exams.
    pub state: String,
    pub score: Option<f64>,
    pub maximum: Option<f64>,
    /// UTC date and time of completion.
    pub finished: Option<String>,
    /// Minutes from start to finish.
    pub minutes: Option<i64>,
}

impl ExamOutcome {
    pub fn done(&self) -> bool {
        matches!(self.state.as_str(), "submitted" | "completed")
    }

    pub fn closed(&self) -> bool {
        self.done() || matches!(self.state.as_str(), "failed" | "expired")
    }

    pub fn percent(&self) -> Option<u8> {
        match (self.score, self.maximum) {
            (Some(score), Some(maximum)) if maximum > 0.0 => {
                Some((score / maximum * 100.0).round().clamp(0.0, 100.0) as u8)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PracticalExam {
    pub id: String,
    pub title: String,
    pub state: String,
    pub access_profile: AccessProfile,
    pub instructions: String,
    pub remaining_seconds: i32,
    pub submit_csrf: Option<String>,
    pub terminal_csrf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<PracticalResult>,
    /// The tasks of a Kubernetes mock exam; empty for a single laboratory.
    #[serde(default)]
    pub tasks: Vec<crate::practical_exam_tasks::ExamTask>,
    /// The open task (1-based) of a mock exam.
    #[serde(default)]
    pub current: u32,
    /// Review cards and attempt history of a graded mock exam.
    #[serde(default)]
    pub review: Option<crate::practical_exam_tasks::ExamReview>,
    /// The graded mock exam's review window in its own clusters (ADR 0032).
    #[serde(default)]
    pub review_window: Option<ReviewWindow>,
}

/// The time left to review a graded mock exam in its environment, whether
/// its terminal is open yet, and the key of the form that ends it early.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReviewWindow {
    pub seconds_left: i64,
    pub opened: bool,
    pub end_csrf: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PracticalResult {
    pub score: u32,
    pub maximum: u32,
    pub criteria: Vec<crate::LabCriterionResult>,
}

fn format_duration(seconds: i32) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let seconds = seconds % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[component]
fn Countdown(locale: Locale, seconds: i32) -> impl IntoView {
    let seconds = seconds.max(0);
    let label = locale.text("Time to server deadline", "Tempo até o prazo do servidor");
    view! {
        <div class="exam-timer practical-timer" data-expired=(seconds == 0).to_string()>
            <span>{label}</span>
            <time id="exam-countdown" datetime=format!("PT{seconds}S")
                data-seconds=seconds data-label=label
                aria-label=format!("{label}: {}", format_duration(seconds))>
                {format_duration(seconds)}
            </time>
            <small>{locale.text(
                "The terminal and submission seal at this deadline.",
                "O terminal e a entrega são encerrados neste prazo.",
            )}</small>
        </div>
    }
}

#[component]
fn Grade(locale: Locale, result: PracticalResult) -> impl IntoView {
    let criteria = view! { <GradeCriteria locale criteria=result.criteria/> }.into_any();
    view! {
        <section class="practical-grade" aria-labelledby="practical-score-title">
            <div class="practical-score" data-practical-result="durable">
                <div>
                    <p id="practical-score-title">{locale.text("Practical score", "Pontuação prática")}</p>
                    <strong>{result.score}<span>{format!("/{}", result.maximum)}</span></strong>
                </div>
                <p>{locale.text(
                    "This score reflects the sealed submission recorded by the server.",
                    "Esta pontuação corresponde à entrega lacrada registrada pelo servidor.",
                )}</p>
            </div>
            {criteria}
        </section>
    }
    .into_any()
}

#[component]
fn GradeCriteria(locale: Locale, criteria: Vec<crate::LabCriterionResult>) -> impl IntoView {
    view! {
        <div>
            <h2 id="practical-grade-title">{locale.text("Grading criteria", "Critérios de avaliação")}</h2>
            <div class="criteria-label">
                <span>{locale.text("Criterion", "Critério")}</span>
                <span>{locale.text("Points", "Pontos")}</span>
            </div>
            <ul class="lab-criteria practical-criteria">{criteria.into_iter().map(|criterion| {
                let met = criterion.earned == criterion.possible;
                let (icon, outcome) = if met {
                    ("✓", locale.text("Met", "Atendido"))
                } else if criterion.earned > 0 {
                    ("◐", locale.text("Partially met", "Parcialmente atendido"))
                } else {
                    ("−", locale.text("Not met", "Não atendido"))
                };
                view! {
                    <li>
                        <div class="criterion-name">
                            <span class="criterion-icon" class:passed=met aria-hidden="true">{icon}</span>
                            <span><code>{criterion.path}</code><small>{outcome}</small></span>
                        </div>
                        <strong>{format!("{}/{}", criterion.earned, criterion.possible)}</strong>
                    </li>
                }
            }).collect_view()}</ul>
        </div>
    }
}

#[component]
pub(crate) fn ClosedBookPolicy(locale: Locale) -> impl IntoView {
    view! {
        <div class="exam-policy">
            <strong>{locale.text("Strict mode", "Modo estrito")}</strong>
            <p>{locale.text(
                "Only this exam and its terminal stay available. Lessons, notes, search and other labs are locked until you submit or time runs out.",
                "Somente esta prova e o terminal dela ficam disponíveis. Aulas, notas, busca e outros laboratórios ficam bloqueados até a entrega ou o fim do prazo.",
            )}</p>
        </div>
    }
}

#[component]
pub fn PracticalExamScreen(locale: Locale, exam: PracticalExam) -> AnyView {
    let PracticalExam {
        id,
        title,
        state,
        access_profile,
        instructions,
        remaining_seconds,
        submit_csrf,
        terminal_csrf,
        result,
        tasks,
        current,
        review,
        review_window,
    } = exam;
    let strict = access_profile == AccessProfile::StrictClosedBook;
    // An open mock exam works side by side: the task on the left, the
    // terminal on the right.
    let workspace = (!tasks.is_empty() && result.is_none()).then_some("tasks");
    let mock = !tasks.is_empty();
    let ready = state == "ready";
    let preparing = matches!(state.as_str(), "queued" | "provisioning");
    let capturing = state == "capturing";
    let assessing = state == "assessing";
    // A ready attempt's terminal, or the review terminal of a graded mock exam.
    let review_terminal = (state == "completed")
        .then(|| terminal_csrf.clone())
        .flatten()
        .map(|csrf| view! { <Terminal locale attempt_id=id.clone() csrf/> }.into_any())
        .unwrap_or_else(|| ().into_any());
    let terminal = ready
        .then_some(terminal_csrf)
        .flatten()
        .map(|csrf| view! { <Terminal locale attempt_id=id.clone() csrf/> }.into_any());
    let route = format!("/{}/exams/practical/{id}", locale.code());
    let exam_results = result.as_ref().filter(|_| !tasks.is_empty()).map(|result| {
        crate::practical_exam_tasks::results(locale, &route, &tasks, &result.criteria, review)
    });
    let state_label = match state.as_str() {
        "queued" => locale.text("Queued", "Na fila"),
        "provisioning" => locale.text("Preparing environment", "Preparando ambiente"),
        "ready" => locale.text("Ready", "Pronto"),
        "capturing" => locale.text("Sealing submission", "Lacrando entrega"),
        "assessing" => locale.text("Grading", "Em avaliação"),
        "completed" => locale.text("Completed", "Concluída"),
        "expired" => locale.text("Expired", "Expirada"),
        _ => locale.text("Unavailable", "Indisponível"),
    };
    let show_countdown = matches!(state.as_str(), "queued" | "provisioning" | "ready");

    // An open mock exam is a workspace (the design's "Exame prático em VM"):
    // a thin bar with the task chips, the clock and the submission, the task
    // on the left and the terminal on the right, filling the screen.
    if workspace.is_some() {
        let status = if preparing {
            Some(locale.text(
                "The environment is being prepared. The exam clock is already running; refresh for the latest state.",
                "O ambiente está sendo preparado. O tempo da prova já está correndo; atualize para ver o estado.",
            ))
        } else if capturing {
            Some(locale.text(
                "The server is sealing the submission. It is not recorded yet.",
                "O servidor está lacrando a entrega. Ela ainda não foi registrada.",
            ))
        } else if assessing {
            Some(locale.text(
                "Submission captured. A score appears once it is assessed.",
                "Entrega capturada. A nota aparece depois da avaliação.",
            ))
        } else if state == "expired" {
            Some(locale.text(
                "The deadline has passed. No score was recorded.",
                "O prazo terminou. Nenhuma nota foi registrada.",
            ))
        } else if !ready {
            Some(locale.text(
                "Refresh to confirm the latest server state.",
                "Atualize para confirmar o estado mais recente no servidor.",
            ))
        } else {
            None
        };
        let refresh = (preparing
            || capturing
            || assessing
            || (ready && (terminal.is_none() || submit_csrf.is_none())))
        .then(|| {
            view! { <form class="practical-refresh" method="get" action=route.clone()>
                <button type="submit">{locale.text("Refresh status", "Atualizar estado")}</button>
            </form> }
        });
        let submit = ready.then_some(submit_csrf).flatten().map(|csrf| view! {
            <form id="practical-exam-submit" method="post" action=route.clone()>
                <input type="hidden" name="csrf" value=csrf/>
                <button class="exam-primary" type="submit">{locale.text("Finish and grade", "Encerrar e corrigir")}</button>
            </form>
        });
        let chips = crate::practical_exam_tasks::task_chips(locale, &route, &tasks, current);
        let panel = crate::practical_exam_tasks::task_panel(locale, &route, &tasks, current);
        return view! {
            <article id="practical-exam" class="exam-sheet practical-exam exam-workspace"
                data-practical-state=state.clone() data-workspace="tasks">
                <header class="exam-bar">
                    <a class="exam-bar-exit" href=format!("/{}/exams", locale.code())
                        aria-label=locale.text("Leave to mock exams", "Sair para Simulados e exames")>
                        <span aria-hidden="true">"←"</span>
                        <span class="exam-bar-title"><strong>{title}</strong>
                            <small>{if strict {
                                locale.text("Strict practical exam", "Prova prática em modo estrito")
                            } else {
                                locale.text("Timed practical exam", "Prova prática cronometrada")
                            }}</small></span>
                    </a>
                    {chips}
                    <span class="lab-state" data-state=state.clone() role="status" aria-live="polite">{state_label}</span>
                    {show_countdown.then(|| view! { <Countdown locale seconds=remaining_seconds/> })}
                    {submit}
                </header>
                {(strict && show_countdown).then(|| view! { <ClosedBookPolicy locale/> })}
                <div class="exam-desk">
                    <div class="exam-statement">{panel}</div>
                    <div class="exam-console">
                        {status.map(|status| view! { <p class="practical-readiness" role="status">{status}</p> })}
                        {refresh}
                        {terminal}
                    </div>
                </div>
            </article>
        }
        .into_any();
    }

    view! {
        <article id="practical-exam" class="exam-sheet practical-exam"
            data-practical-state=state.clone() data-workspace=workspace>
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/exams", locale.code())>{locale.text("Practice exams", "Simulados")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Practical exam", "Prova prática")}</span>
            </nav>
            <header class="exam-session-heading practical-heading">
                <div>
                    <p class="exam-eyebrow">{if strict {
                        locale.text("Strict practical exam", "Prova prática em modo estrito")
                    } else {
                        locale.text("Timed practical exam", "Prova prática cronometrada")
                    }}</p>
                    <h1>{title}</h1>
                </div>
                {show_countdown.then(|| view! { <Countdown locale seconds=remaining_seconds/> })}
            </header>
            <div class="practical-status-line">
                <span class="lab-state" data-state=state.clone() role="status" aria-live="polite">{state_label}</span>
                <span>{locale.text(
                    "The server deadline is fixed from queue admission.",
                    "O prazo do servidor é fixado na entrada da fila.",
                )}</span>
            </div>
            {(strict && show_countdown).then(|| view! { <ClosedBookPolicy locale/> })}
            {if let Some(result) = result {
                if mock {
                    // A graded mock exam is its report, full width; the
                    // general instructions stay one click away.
                    let review_panel = review_window.map(|window| {
                        let minutes = (window.seconds_left.max(0) + 59) / 60;
                        let left = match locale {
                            Locale::English => format!("{minutes} min left"),
                            Locale::Portuguese => format!("{minutes} min restantes"),
                        };
                        view! {
                            <section class="exam-review-window" aria-labelledby="exam-review-window-title">
                                <div class="exam-review-window-head">
                                    <div>
                                        <h2 id="exam-review-window-title">{locale.text("Review in the environment", "Revisar no ambiente")}" · "{left}</h2>
                                        <p>{locale.text(
                                            "Your clusters stay as you left them. Try the solution where the check failed; the grade does not change.",
                                            "Seus clusters continuam como você os deixou. Tente a solução onde o critério falhou; a nota não muda.",
                                        )}</p>
                                    </div>
                                    <form method="post" action=format!("{route}/review/end")>
                                        <input type="hidden" name="csrf" value=window.end_csrf/>
                                        <button type="submit">{locale.text("End review", "Encerrar revisão")}</button>
                                    </form>
                                </div>
                                {if window.opened {
                                    review_terminal
                                } else {
                                    view! {
                                        <form class="practical-refresh" method="get" action=route.clone()>
                                            <p role="status">{locale.text(
                                                "Opening your clusters for review…",
                                                "Abrindo seus clusters para revisão…",
                                            )}</p>
                                            <button type="submit">{locale.text("Refresh status", "Atualizar estado")}</button>
                                        </form>
                                    }.into_any()
                                }}
                            </section>
                        }
                    });
                    view! { <div class="practical-report">
                        {review_panel}
                        {exam_results}
                        <details class="practical-instructions">
                            <summary>{locale.text("Exam instructions", "Instruções da prova")}</summary>
                            <p>{instructions}</p>
                        </details>
                    </div> }.into_any()
                } else {
                    view! { <div class="practical-layout completed">
                        <div><Grade locale result/></div>
                        <aside class="practical-brief">
                            <h2>{locale.text("Task instructions", "Instruções da tarefa")}</h2>
                            <p>{instructions}</p>
                        </aside>
                    </div> }.into_any()
                }
            } else {
                view! { <div class="practical-layout">
                    <section class="practical-brief" aria-labelledby="practical-task-title">
                        <h2 id="practical-task-title">{locale.text("Task instructions", "Instruções da tarefa")}</h2>
                        <p>{instructions}</p>
                    </section>
                    <aside class="practical-control">
                        {if preparing {
                            view! { <div class="practical-readiness" role="status">
                                <strong>{locale.text("Environment is being prepared", "O ambiente está sendo preparado")}</strong>
                                <p>{locale.text(
                                    "The exam clock is already running. Refresh for the latest readiness state.",
                                    "O tempo da prova já está correndo. Atualize para consultar o estado do ambiente.",
                                )}</p>
                            </div> }.into_any()
                        } else if capturing {
                            view! { <div class="practical-readiness captured" role="status">
                                <strong>{locale.text("Submission requested", "Entrega solicitada")}</strong>
                                <p>{locale.text(
                                    "The server is sealing the submission. It is not recorded yet and may still expire before the seal completes.",
                                    "O servidor está lacrando a entrega. Ela ainda não foi registrada e pode expirar antes da conclusão do lacre.",
                                )}</p>
                            </div> }.into_any()
                        } else if assessing {
                            view! { <div class="practical-readiness captured" role="status">
                                <strong>{locale.text("Submission captured", "Entrega capturada")}</strong>
                                <p>{locale.text(
                                    "Grading is pending. A score appears only after the sealed submission is recorded and assessed.",
                                    "A avaliação está pendente. A pontuação aparece somente após o registro e a avaliação da entrega lacrada.",
                                )}</p>
                            </div> }.into_any()
                        } else if state == "expired" {
                            view! { <div class="practical-readiness expired" role="status">
                                <strong>{locale.text("The deadline has passed", "O prazo terminou")}</strong>
                                <p>{locale.text(
                                    "No score was recorded for this attempt.",
                                    "Nenhuma pontuação foi registrada para esta tentativa.",
                                )}</p>
                            </div> }.into_any()
                        } else if ready {
                            view! { <div class="practical-readiness ready" role="status">
                                <strong>{locale.text("Environment ready", "Ambiente pronto")}</strong>
                                <p>{locale.text(
                                    "Complete the task in the terminal and submit before the server deadline.",
                                    "Conclua a tarefa no terminal e entregue antes do prazo do servidor.",
                                )}</p>
                            </div> }.into_any()
                        } else {
                            view! { <div class="practical-readiness expired" role="alert">
                                <strong>{locale.text("Attempt unavailable", "Tentativa indisponível")}</strong>
                                <p>{locale.text(
                                    "Refresh to confirm the latest server state.",
                                    "Atualize para confirmar o estado mais recente no servidor.",
                                )}</p>
                            </div> }.into_any()
                        }}
                        {(preparing || capturing || assessing || (ready && (terminal.is_none() || submit_csrf.is_none())))
                            .then(|| view! { <form class="practical-refresh" method="get" action=route.clone()>
                                <button type="submit">{locale.text("Refresh status", "Atualizar estado")}</button>
                            </form> })}
                        {if ready {
                            submit_csrf.map(|csrf| view! {
                                <form id="practical-exam-submit" method="post" action=route.clone()>
                                    <input type="hidden" name="csrf" value=csrf/>
                                    <button class="exam-primary" type="submit">{locale.text(
                                        "Submit practical exam",
                                        "Entregar prova prática",
                                    )}</button>
                                </form>
                            })
                        } else { None }}
                    </aside>
                </div> }.into_any()
            }}
            {terminal}
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    fn exam(state: &str) -> PracticalExam {
        PracticalExam {
            id: "attempt-uuid".into(),
            title: "Incident response".into(),
            state: state.into(),
            access_profile: AccessProfile::TimedPractice,
            instructions: "Restore service and preserve evidence.".into(),
            remaining_seconds: 305,
            submit_csrf: None,
            terminal_csrf: None,
            result: None,
            tasks: Vec::new(),
            current: 0,
            review: None,
            review_window: None,
        }
    }

    #[test]
    fn ready_exam_exposes_terminal_and_native_submission_only_with_server_tokens() {
        let mut ready = exam("ready");
        ready.submit_csrf = Some("submit-csrf".into());
        ready.terminal_csrf = Some("terminal-csrf".into());
        let html = view! { <PracticalExamScreen locale=Locale::English exam=ready/> }.to_html();

        assert!(html.contains("id=\"practical-exam\""));
        assert!(html.contains("data-practical-state=\"ready\""));
        assert!(html.contains("id=\"exam-countdown\""));
        assert!(html.contains("id=\"lab-terminal\""));
        assert!(html.contains("id=\"practical-exam-submit\""));
        assert!(html.contains("action=\"/en-US/exams/practical/attempt-uuid\""));
        assert!(html.contains("name=\"csrf\" value=\"submit-csrf\""));

        let html = view! {
            <PracticalExamScreen locale=Locale::English exam=exam("ready")/>
        }
        .to_html();
        assert!(!html.contains("id=\"lab-terminal\""));
        assert!(!html.contains("id=\"practical-exam-submit\""));
    }

    #[test]
    fn an_open_mock_exam_is_a_workspace_with_chips_task_and_terminal() {
        let mut ready = exam("ready");
        ready.submit_csrf = Some("submit-csrf".into());
        ready.terminal_csrf = Some("terminal-csrf".into());
        ready.current = 1;
        ready.tasks = vec![crate::practical_exam_tasks::ExamTask {
            ordinal: 1,
            id: "scale".into(),
            title: "Scale web".into(),
            instructions: "Scale web to 5 replicas.".into(),
            context: "k8s-c1".into(),
            weight: 10,
            domain: "Workloads".into(),
            csrf: Some("draft".into()),
            ..Default::default()
        }];
        let html = view! { <PracticalExamScreen locale=Locale::Portuguese exam=ready/> }.to_html();
        assert!(html.contains("class=\"exam-bar\""));
        assert!(html.contains("aria-label=\"Sair para Simulados e exames\""));
        assert!(html.contains("class=\"exam-chips\"") && html.contains(">T1<"));
        assert!(html.contains("id=\"exam-countdown\""));
        assert!(
            html.contains("id=\"practical-exam-submit\"") && html.contains("Encerrar e corrigir")
        );
        assert!(html.contains("kubectl config use-context k8s-c1"));
        let statement = html.find("class=\"exam-statement\"").unwrap();
        let console = html.find("class=\"exam-console\"").unwrap();
        let terminal = html.find("id=\"lab-terminal\"").unwrap();
        assert!(
            statement < console && console < terminal,
            "the terminal sits beside the task"
        );
        assert!(
            !html.contains("lab-path"),
            "the workspace has no breadcrumb"
        );
    }

    #[test]
    fn a_graded_mock_exam_offers_its_review_window_with_the_terminal() {
        let mut graded = exam("completed");
        graded.result = Some(PracticalResult {
            score: 7_000,
            maximum: 10_000,
            criteria: Vec::new(),
        });
        graded.tasks = vec![crate::practical_exam_tasks::ExamTask {
            ordinal: 1,
            id: "scale".into(),
            title: "Scale web".into(),
            ..Default::default()
        }];
        graded.terminal_csrf = Some("terminal-csrf".into());
        graded.review_window = Some(ReviewWindow {
            seconds_left: 45 * 60,
            opened: true,
            end_csrf: "end-csrf".into(),
        });
        let html = view! { <PracticalExamScreen locale=Locale::Portuguese exam=graded.clone()/> }
            .to_html();
        assert!(
            html.contains("Revisar no ambiente<!> · <!>45 min restantes")
                || html.contains("Revisar no ambiente · 45 min restantes"),
            "{html}"
        );
        assert!(html.contains("id=\"lab-terminal\""));
        assert!(html.contains("action=\"/pt-BR/exams/practical/attempt-uuid/review/end\""));
        assert!(html.contains("name=\"csrf\" value=\"end-csrf\""));
        let review = html.find("exam-review-window").unwrap();
        let report = html.find("class=\"exam-report\"").unwrap();
        assert!(review < report, "the review comes before the correction");

        graded.review_window = Some(ReviewWindow {
            seconds_left: 60,
            opened: false,
            end_csrf: "end-csrf".into(),
        });
        let html = view! { <PracticalExamScreen locale=Locale::Portuguese exam=graded.clone()/> }
            .to_html();
        assert!(
            html.contains("Abrindo seus clusters para revisão")
                && !html.contains("id=\"lab-terminal\"")
        );

        graded.review_window = None;
        let html = view! { <PracticalExamScreen locale=Locale::Portuguese exam=graded/> }.to_html();
        assert!(!html.contains("exam-review-window"), "no window, no panel");
    }

    #[test]
    fn strict_exam_states_the_closed_book_policy_only_while_it_applies() {
        let mut ready = exam("ready");
        ready.access_profile = AccessProfile::StrictClosedBook;
        let html = view! { <PracticalExamScreen locale=Locale::Portuguese exam=ready/> }.to_html();
        assert!(html.contains("Prova prática em modo estrito"));
        assert!(html.contains("class=\"exam-policy\""));

        let mut submitted = exam("assessing");
        submitted.access_profile = AccessProfile::StrictClosedBook;
        let html = view! { <PracticalExamScreen locale=Locale::English exam=submitted/> }.to_html();
        assert!(!html.contains("class=\"exam-policy\""));

        let html =
            view! { <PracticalExamScreen locale=Locale::English exam=exam("ready")/> }.to_html();
        assert!(html.contains("Timed practical exam"));
        assert!(!html.contains("class=\"exam-policy\""));
    }

    #[test]
    fn captured_submission_is_pending_without_a_result_or_another_submit_action() {
        let html = view! {
            <PracticalExamScreen locale=Locale::English exam=exam("assessing")/>
        }
        .to_html();

        assert!(html.contains("Submission captured"));
        assert!(html.contains("Grading is pending"));
        assert!(html.contains("method=\"get\""));
        assert!(!html.contains("id=\"practical-exam-submit\""));
        assert!(!html.contains("practical-score"));
    }

    #[test]
    fn capturing_submission_does_not_claim_the_seal_is_durable() {
        let html = view! {
            <PracticalExamScreen locale=Locale::English exam=exam("capturing")/>
        }
        .to_html();

        assert!(html.contains("Submission requested"));
        assert!(html.contains("It is not recorded yet"));
        assert!(!html.contains("Submission captured"));
        assert!(!html.contains("Grading is pending"));
        assert!(!html.contains("id=\"practical-exam-submit\""));
    }

    #[test]
    fn expired_exam_reports_no_score_when_no_durable_result_exists() {
        let html = view! {
            <PracticalExamScreen locale=Locale::Portuguese exam=exam("expired")/>
        }
        .to_html();

        assert!(html.contains("O prazo terminou"));
        assert!(html.contains("Nenhuma pontuação foi registrada"));
        assert!(!html.contains("practical-score"));
        assert!(!html.contains("id=\"lab-terminal\""));
    }

    #[test]
    fn pre_grade_hydration_payload_excludes_result_fields() {
        let payload = serde_json::to_string(&exam("capturing")).unwrap();

        assert!(!payload.contains("result"));
        assert!(!payload.contains("score"));
        assert!(!payload.contains("maximum"));
        assert!(!payload.contains("criteria"));
    }
}
