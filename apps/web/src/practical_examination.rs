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
fn Grade(
    locale: Locale,
    result: PracticalResult,
    /// A mock exam lists its checks per task instead.
    #[prop(optional)]
    score_only: bool,
) -> impl IntoView {
    let criteria = (!score_only)
        .then(|| view! { <GradeCriteria locale criteria=result.criteria/> }.into_any());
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
fn ClosedBookPolicy(locale: Locale) -> impl IntoView {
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
pub fn PracticalBlueprintList(
    locale: Locale,
    blueprints: Vec<PracticalBlueprint>,
) -> impl IntoView {
    view! {
        <section id="practical-blueprints" class="exam-index practical-blueprints"
            aria-labelledby="practical-blueprints-title">
            <div class="practical-section-heading">
                <div>
                    <p class="exam-eyebrow">{locale.text("Live environment", "Ambiente real")}</p>
                    <h2 id="practical-blueprints-title">{locale.text(
                        "Timed practical exams",
                        "Provas práticas cronometradas",
                    )}</h2>
                </div>
                <p>{locale.text(
                    "Time starts when your start request enters the queue, including environment preparation.",
                    "O tempo começa quando a solicitação entra na fila, incluindo a preparação do ambiente.",
                )}</p>
            </div>
            {if blueprints.is_empty() {
                view! { <p class="exam-empty" role="status">{locale.text(
                    "No practical exam is available in this language.",
                    "Nenhuma prova prática está disponível neste idioma.",
                )}</p> }.into_any()
            } else {
                view! { <ul>{blueprints.into_iter().map(|blueprint| {
                    let duration = format_duration(blueprint.duration_seconds);
                    view! { <li>
                        <div class="exam-card-heading">
                            <div><span>{blueprint.program}</span><h3>{blueprint.title}</h3></div>
                            <dl><div>
                                <dt>{locale.text("Total time", "Tempo total")}</dt>
                                <dd>{duration}</dd>
                            </div></dl>
                        </div>
                        {(blueprint.access_profile == AccessProfile::StrictClosedBook)
                            .then(|| view! { <ClosedBookPolicy locale/> })}
                        {if let Some(attempt_id) = blueprint.attempt_id {
                            view! { <a class="exam-primary-link" href=format!(
                                "/{}/exams/practical/{attempt_id}", locale.code()
                            )>{locale.text("Resume practical exam", "Retomar prova prática")}</a> }.into_any()
                        } else {
                            view! { <form class="exam-start-form" method="post"
                                action=format!("/{}/exams/practical/start", locale.code())>
                                <input type="hidden" name="blueprint" value=blueprint.id/>
                                <input type="hidden" name="csrf" value=blueprint.csrf/>
                                <button class="exam-primary" type="submit">{locale.text(
                                    "Start practical exam",
                                    "Iniciar prova prática",
                                )}</button>
                            </form> }.into_any()
                        }}
                    </li> }
                }).collect_view()}</ul> }.into_any()
            }}
        </section>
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
    let terminal = ready
        .then_some(terminal_csrf)
        .flatten()
        .map(|csrf| view! { <Terminal locale attempt_id=id.clone() csrf/> }.into_any());
    let route = format!("/{}/exams/practical/{id}", locale.code());
    let exam_results = result.as_ref().filter(|_| !tasks.is_empty()).map(|result| {
        crate::practical_exam_tasks::results(locale, &route, &tasks, &result.criteria, review)
    });
    let exam_tasks = (!tasks.is_empty() && result.is_none()).then(|| {
        view! {
            <div class="exam-task-layout">
                {crate::practical_exam_tasks::navigator(locale, &route, &tasks, current)}
                {crate::practical_exam_tasks::task_panel(locale, &route, &tasks, current)}
            </div>
        }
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
                view! { <div class="practical-layout completed">
                    <div><Grade locale result score_only=mock/>{exam_results}</div>
                    <aside class="practical-brief">
                        <h2>{locale.text("Task instructions", "Instruções da tarefa")}</h2>
                        <p>{instructions}</p>
                    </aside>
                </div> }.into_any()
            } else {
                view! { <div class="practical-layout">
                    <section class="practical-brief" aria-labelledby="practical-task-title">
                        <h2 id="practical-task-title">{locale.text("Task instructions", "Instruções da tarefa")}</h2>
                        <p>{instructions}</p>
                        {exam_tasks}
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
