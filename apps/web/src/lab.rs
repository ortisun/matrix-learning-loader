use super::practical::{PracticalRecord, PracticeNext};
use super::terminal::Terminal;
use super::{LabCriterionResult, LabStatus, Locale};
use leptos::prelude::*;

#[component]
fn Criteria(locale: Locale, results: Vec<LabCriterionResult>) -> impl IntoView {
    view! {
        <h2>{locale.text("Assessment details","Detalhes da avaliação")}</h2>
        <div class="criteria-label"><span>{locale.text("Criterion","Critério")}</span><span>{locale.text("Points","Pontos")}</span></div>
        <ul class="lab-criteria">{results.into_iter().map(|criterion|{
            let (icon, outcome) = if criterion.earned == criterion.possible {
                ("✓",locale.text("Met","Atendido"))
            } else if criterion.earned > 0 {
                ("◐",locale.text("Partially met","Parcialmente atendido"))
            } else { ("−",locale.text("Not met","Não atendido")) };
            view!{
                <li><div class="criterion-name"><span class="criterion-icon" class:passed=(criterion.earned==criterion.possible) aria-hidden="true">{icon}</span>
                <span><code>{criterion.path}</code><small>{outcome}</small></span></div>
                <strong>{format!("{}/{}",criterion.earned,criterion.possible)}</strong></li>
            }
        }).collect_view()}</ul>
    }
}

#[component]
fn NextStudy(
    locale: Locale,
    viewed_attempt: String,
    record: PracticalRecord,
    next: PracticeNext,
) -> impl IntoView {
    let activity = match next {
        PracticeNext::ReviewLesson { criterion, earned, possible, href, locale: content_locale } => view!{
            <p>{if locale==Locale::Portuguese {format!("Na última entrega, o critério {criterion} recebeu {earned}/{possible} pontos.")} else {format!("In your latest submission, {criterion} earned {earned}/{possible} points.")}}</p>
            <a href=href hreflang=content_locale.clone()>{locale.text("Review the lesson","Revisar a aula")}
                {(content_locale!=locale.code()).then(||format!(" ({content_locale})"))}</a>
        }.into_any(),
        PracticeNext::ResumeAttempt {href} => view!{<a href=href>{locale.text("Open your current attempt","Abrir a tentativa em andamento")}</a>}.into_any(),
        PracticeNext::PracticeLab {href,title} => view!{<p>{locale.text("Another exercise for this objective","Outro exercício para este objetivo")}</p><a href=href>{title}</a>}.into_any(),
        PracticeNext::None => view!{<p>{locale.text("No additional approved activity is available for this objective.","Ainda não há outra atividade aprovada para este objetivo.")}</p>}.into_any(),
    };
    let evidence_label = if locale == Locale::Portuguese {
        format!(
            "{} {} nesta versão · {} UTC",
            record.assessed_count,
            if record.assessed_count == 1 {
                "entrega avaliada"
            } else {
                "entregas avaliadas"
            },
            record.submitted_at
        )
    } else {
        format!(
            "Assessed submissions for this version ({}) · {} UTC",
            record.assessed_count, record.submitted_at
        )
    };
    let latest_score = (record.latest_attempt_id != viewed_attempt)
        .then(|| format!(" · {}/{}", record.score, record.maximum));
    view! {<div class="next-study"><h2>{locale.text("Next study activity","Próxima atividade")}</h2>
    {activity}<small><a href=format!("/{}/labs/{}",locale.code(),record.latest_attempt_id)>{locale.text("Latest submission","Última entrega")}</a>{latest_score}" · "{evidence_label}</small></div>}
}

#[component]
pub(super) fn Attempt(locale: Locale, lab: LabStatus) -> impl IntoView {
    let state = match lab.state.as_str() {
        "queued" => locale.text("Queued", "Na fila"),
        "provisioning" => locale.text("Preparing environment", "Preparando ambiente"),
        "ready" => locale.text("Ready", "Pronto"),
        "capturing" => locale.text("Preparing submission", "Preparando entrega"),
        "assessing" => locale.text("Assessing", "Em avaliação"),
        "completed" => locale.text("Completed", "Concluído"),
        "expired" => locale.text("Expired", "Expirado"),
        _ => locale.text("Failed", "Falhou"),
    };
    let score = lab.score.zip(lab.maximum);
    let mistake_action = format!("/{}/mistakes/lab/{}/1", locale.code(), lab.id);
    let mistake_csrf = lab.mistake_csrf;
    let lesson = lab
        .edition_locale
        .map(|code| format!("/{code}/lessons/{}", lab.edition));
    let labs = lesson
        .as_ref()
        .map(|url| format!("{url}/labs"))
        .unwrap_or_else(|| format!("/{}", locale.code()));
    let pending = matches!(
        lab.state.as_str(),
        "queued" | "provisioning" | "capturing" | "assessing"
    );
    let completed = lab.state == "completed";
    let criteria_count = lab.criteria.len();
    let met = lab
        .criteria
        .iter()
        .filter(|c| c.earned == c.possible)
        .count();
    let task = view! {
        <h2 class="task-title">{locale.text("Task instructions","Instruções da tarefa")}</h2>
        <p class="task-copy">{lab.instructions}</p>
        {lesson.map(|url|view!{<a class="lesson-link" href=url>{locale.text("Open lesson","Consultar aula")}<span aria-hidden="true">" ↗"</span></a>})}
    };
    let status =
        view! {<span class="lab-state" data-state=lab.state.clone() role="status">{state}</span>};
    view! {
        <article class="lab-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a class="lab-back" href=labs>{locale.text("Laboratories","Laboratórios")}</a>
                <span aria-hidden="true">"/"</span><span>{locale.text("Attempt","Tentativa")}</span>
            </nav>
            <div class="lab-heading"><h1>{lab.title}</h1></div>
            {if completed {
                view!{<div class="lab-layout report"><div class="lab-brief">
                    <div class="score-report"><div><h2>{locale.text("Practical score","Pontuação prática")}</h2>
                    {score.map(|(earned,max)|view!{<p class="lab-score"><b>{earned}</b><span>{format!("/{max}")}</span></p>})}</div>
                    <div class="result-meta">{status}<p>{if locale==Locale::Portuguese {
                        format!("{met} de {criteria_count} critérios atendidos")
                    } else {format!("{met} of {criteria_count} criteria met")}}</p></div></div>
                    <Criteria locale results=lab.criteria/>
                    {mistake_csrf.map(|csrf| view! {
                        <form class="mistake-capture lab-mistake-capture" method="post" action=mistake_action>
                            <input type="hidden" name="csrf" value=csrf/>
                            <button type="submit">{locale.text(
                                "Save to error notebook",
                                "Salvar no caderno de erros",
                            )}</button>
                        </form>
                    })}
                    {lab.study.map(|(record,next)|view!{<NextStudy locale viewed_attempt=lab.id record next/>})}
                </div><aside class="lab-console task-panel">{task}</aside></div>}.into_any()
            } else {
                let terminal = (lab.state == "ready")
                    .then_some(lab.terminal_csrf)
                    .flatten()
                    .map(|csrf| view! { <Terminal locale attempt_id=lab.id.clone() csrf/> });
                view!{<div class="lab-layout"><div class="lab-brief">{task}</div><aside class="lab-console">
                    {status}<div class="lab-deadline"><span>{locale.text("Runtime deadline","Prazo do ambiente")}</span><time>{format!("{} UTC",lab.expires)}</time></div>
                    {(lab.state=="ready").then(||view!{<form method="post"><input type="hidden" name="csrf" value=lab.csrf/><button>{locale.text("Submit laboratory","Entregar laboratório")}</button></form>})}
                    {pending.then(||view!{<a href="">{locale.text("Refresh status","Atualizar estado")}</a>})}
                </aside></div>{terminal}}.into_any()
            }}
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn completed_lab(mistake_csrf: Option<&str>) -> LabStatus {
        LabStatus {
            terminal_csrf: None,
            study: None,
            mistake_csrf: mistake_csrf.map(str::to_owned),
            id: "attempt-uuid".into(),
            edition_locale: Some("pt-BR".into()),
            edition: "edition-uuid".into(),
            title: "Integridade de binários".into(),
            state: "completed".into(),
            instructions: "Compare os resumos.".into(),
            expires: "2026-11-30 12:00:00".into(),
            score: Some("70".into()),
            maximum: Some("100".into()),
            criteria: vec![LabCriterionResult {
                path: "checksum".into(),
                earned: 0,
                possible: 30,
            }],
            csrf: "unused".into(),
        }
    }

    #[test]
    fn completed_partial_lab_offers_authorized_native_notebook_capture() {
        let html = view! {
            <Attempt locale=Locale::Portuguese lab=completed_lab(Some("mistake-csrf"))/>
        }
        .to_html();

        assert!(html.contains("action=\"/pt-BR/mistakes/lab/attempt-uuid/1\""));
        assert!(html.contains("name=\"csrf\" value=\"mistake-csrf\""));
        assert!(html.contains("Salvar no caderno de erros"));
    }

    #[test]
    fn completed_lab_without_server_token_has_no_notebook_capture() {
        let html = view! {
            <Attempt locale=Locale::English lab=completed_lab(None)/>
        }
        .to_html();

        assert!(!html.contains("/mistakes/lab/"));
        assert!(!html.contains("Save to error notebook"));
    }
}
