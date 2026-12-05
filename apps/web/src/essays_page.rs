//! Essay questions (ADR 0025): the list of approved essays, one essay with its
//! statement and criteria, the answer form with consent to send the text to
//! the grading model, and each graded answer with scores per criterion.
//! Server-rendered forms only.

use crate::Locale;
use learning_domain::essay::{Criterion, EssayGrade};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LastAnswer {
    pub state: String,
    #[serde(default)]
    pub score_tenths: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EssaySummary {
    pub prompt: String,
    pub title: String,
    pub program: String,
    pub max_lines: u16,
    pub maximum: u32,
    #[serde(default)]
    pub last: Option<LastAnswer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EssayList {
    pub essays: Vec<EssaySummary>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EssayAnswer {
    pub answer: String,
    pub text: String,
    pub state: String,
    pub grade: Option<EssayGrade>,
    pub failure: Option<String>,
    pub provider_model: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EssayPage {
    pub prompt: String,
    pub title: String,
    pub statement: String,
    pub max_lines: u16,
    pub criteria: Vec<Criterion>,
    pub references: Vec<String>,
    /// The grading model's label, when one is configured and enabled.
    pub model: Option<String>,
    pub answers: Vec<EssayAnswer>,
    pub request: String,
    pub csrf: String,
    /// A rejected draft shown again with the reason.
    #[serde(default)]
    pub draft: Option<String>,
    #[serde(default)]
    pub problem: Option<String>,
}

/// "28,5" in Portuguese, "28.5" in English.
pub fn points(locale: Locale, tenths: u32) -> String {
    if tenths.is_multiple_of(10) {
        return (tenths / 10).to_string();
    }
    let separator = match locale {
        Locale::English => ".",
        Locale::Portuguese => ",",
    };
    format!("{}{separator}{}", tenths / 10, tenths % 10)
}

fn state_label(locale: Locale, state: &str) -> &'static str {
    match state {
        "queued" => locale.text("Waiting for grading", "Aguardando correção"),
        "leased" => locale.text("Being graded", "Em correção"),
        "completed" => locale.text("Graded", "Corrigida"),
        _ => locale.text("Could not be graded", "Não foi possível corrigir"),
    }
}

pub fn essay_list_screen(locale: Locale, list: EssayList) -> AnyView {
    let code = locale.code();
    view! {
        <article class="essays page">
            <header class="page-heading">
                <h1>{locale.text("Essay questions", "Discursivas")}</h1>
                <p>{locale.text(
                    "Write within the line limit and get a grade per criterion of the examining board.",
                    "Escreva dentro do limite de linhas e receba a nota por critério da banca.")}</p>
            </header>
            {if list.essays.is_empty() {
                view! { <p class="muted">{locale.text("No essay questions in this language yet.",
                    "Ainda não há discursivas neste idioma.")}</p> }.into_any()
            } else {
                view! { <ul class="essay-list">{list.essays.into_iter().map(|essay| {
                    let status = essay.last.map(|last| match last.score_tenths {
                        Some(score) if last.state == "completed" => format!("{} {} / {}",
                            locale.text("Last grade:", "Última nota:"), points(locale, score), essay.maximum),
                        _ => state_label(locale, &last.state).to_owned(),
                    });
                    view! {
                        <li class="essay-card card">
                            <a href=format!("/{code}/essays/{}", essay.prompt)><h2>{essay.title}</h2></a>
                            <p class="eyebrow">{format!("{} · {} {} · {} {}", essay.program, essay.max_lines,
                                locale.text("lines", "linhas"), essay.maximum, locale.text("points", "pontos"))}</p>
                            {status.map(|status| view! { <p class="essay-status">{status}</p> })}
                        </li>
                    }
                }).collect_view()}</ul> }.into_any()
            }}
        </article>
    }
    .into_any()
}

fn graded(locale: Locale, criteria: &[Criterion], answer: EssayAnswer) -> AnyView {
    let maximum: u32 = criteria
        .iter()
        .map(|criterion| u32::from(criterion.points))
        .sum();
    let body = match (answer.state.as_str(), answer.grade) {
        ("completed", Some(grade)) => view! {
            <p class="essay-total">{format!("{} / {maximum}", points(locale, grade.total_tenths()))}</p>
            <ol class="essay-criteria">{grade.criteria.iter().map(|scored| {
                let rubric = criteria.iter().find(|criterion| criterion.id == scored.id);
                view! {
                    <li>
                        <strong>{format!("{} / {}", points(locale, scored.score_tenths),
                            rubric.map_or(0, |criterion| criterion.points))}</strong>
                        <span>{rubric.map(|criterion| criterion.description.clone()).unwrap_or_default()}</span>
                        <p>{scored.comment.clone()}</p>
                    </li>
                }
            }).collect_view()}</ol>
            <p class="essay-summary">{grade.summary.clone()}</p>
            <p class="essay-disclaimer">{format!("{} {}. {}", locale.text("Graded by a model:", "Corrigida por um modelo:"),
                answer.provider_model, locale.text(
                    "Check each comment against the criteria; the grade is an estimate.",
                    "Confira cada comentário com os critérios; a nota é uma estimativa."))}</p>
        }
        .into_any(),
        (state, _) => view! {
            <p class="essay-state" data-state=state.to_owned()>{state_label(locale, state)}</p>
            {matches!(state, "queued" | "leased").then(|| view! {
                <p><a href="">{locale.text("Refresh", "Atualizar")}</a></p>
            })}
        }
        .into_any(),
    };
    view! {
        <li class="essay-answer card">
            <details open=answer.state != "completed">
                <summary>{format!("{} · {}", answer.created_at.chars().take(10).collect::<String>(),
                    state_label(locale, &answer.state))}</summary>
                <pre class="essay-text">{answer.text}</pre>
            </details>
            {body}
        </li>
    }
    .into_any()
}

pub fn essay_screen(locale: Locale, page: EssayPage) -> AnyView {
    let code = locale.code();
    let EssayPage {
        prompt,
        title,
        statement,
        max_lines,
        criteria,
        references,
        model,
        answers,
        request,
        csrf,
        draft,
        problem,
    } = page;
    let waiting = answers
        .iter()
        .any(|answer| matches!(answer.state.as_str(), "queued" | "leased"));
    let form = match (&model, waiting) {
        (None, _) => view! { <p class="essay-unavailable">{locale.text(
            "Grading is not configured on this server.",
            "A correção não está configurada neste servidor.")}</p> }.into_any(),
        (Some(_), true) => view! { <p>{locale.text(
            "Your last answer is still being graded.",
            "Sua última resposta ainda está em correção.")}</p> }.into_any(),
        (Some(model), false) => view! {
            <form method="post" action=format!("/{code}/essays/{prompt}") class="essay-form">
                <input type="hidden" name="csrf" value=csrf/>
                <input type="hidden" name="request" value=request/>
                {problem.map(|problem| view! { <p class="essay-problem" role="alert">{problem}</p> })}
                <label for="essay-answer">{format!("{} ({} {} {})", locale.text("Your answer", "Sua resposta"),
                    locale.text("up to", "até"), max_lines, locale.text("lines", "linhas"))}</label>
                <textarea id="essay-answer" name="answer" rows="18" required maxlength="12000">{crate::textarea_text(draft.as_deref().unwrap_or_default())}</textarea>
                <label class="essay-consent">
                    <input type="checkbox" name="consent" value="1" required/>
                    {format!("{} {model}.", locale.text(
                        "I agree to send this text to the grading model", "Concordo em enviar este texto ao modelo de correção"))}
                </label>
                <button type="submit" class="primary">{locale.text("Submit for grading", "Enviar para correção")}</button>
            </form>
        }
        .into_any(),
    };
    view! {
        <article class="essay page">
            <header class="page-heading">
                <p class="eyebrow"><a href=format!("/{code}/essays")>{locale.text("Essay questions", "Discursivas")}</a></p>
                <h1>{title}</h1>
            </header>
            <div class="essay-layout">
            {view! { <div class="essay-main">
            <section class="essay-statement card">
                {statement.split('\n').map(|line| view! { <p>{line.to_owned()}</p> }).collect_view()}
            </section>
            {form}
            {(!answers.is_empty()).then(|| view! {
                <section class="essay-answers-section" aria-labelledby="essay-answers-title">
                    <h2 id="essay-answers-title">{locale.text("Your answers", "Suas respostas")}</h2>
                    <ol class="essay-answers">{answers.into_iter()
                        .map(|answer| graded(locale, &criteria, answer)).collect_view()}</ol>
                </section>
            })}
            </div> }.into_any()}
            <aside class="essay-side">
            <section class="essay-rubric-card card" aria-labelledby="essay-criteria-title">
                <h2 id="essay-criteria-title">{locale.text("Criteria", "Critérios")}</h2>
                <ul class="essay-rubric">{criteria.iter().map(|criterion| view! {
                    <li><strong>{format!("{} {}", criterion.points, locale.text("pts", "pts"))}</strong>
                        " "{criterion.description.clone()}</li>
                }).collect_view()}</ul>
                <ul class="essay-references">{references.into_iter().map(|reference| {
                    let href = reference.clone();
                    view! { <li><a href=href rel="noreferrer">{reference}</a></li> }
                }).collect_view()}</ul>
            </section>
            </aside>
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use learning_domain::essay::CriterionGrade;

    fn page(answers: Vec<EssayAnswer>, model: Option<&str>) -> EssayPage {
        EssayPage {
            prompt: "p1".into(),
            title: "Governança de dados".into(),
            statement: "Redija um texto.\n1 conceito".into(),
            max_lines: 30,
            criteria: vec![
                Criterion {
                    id: "estrutura".into(),
                    description: "Estrutura textual".into(),
                    points: 10,
                },
                Criterion {
                    id: "conceito".into(),
                    description: "Conceito".into(),
                    points: 10,
                },
            ],
            references: vec!["https://www.planalto.gov.br/".into()],
            model: model.map(str::to_owned),
            answers,
            request: "r1".into(),
            csrf: "c1".into(),
            draft: None,
            problem: None,
        }
    }

    fn answer(state: &str) -> EssayAnswer {
        EssayAnswer {
            answer: "a1".into(),
            text: "Meu texto.".into(),
            state: state.into(),
            grade: (state == "completed").then(|| EssayGrade {
                criteria: vec![
                    CriterionGrade {
                        id: "estrutura".into(),
                        score_tenths: 85,
                        comment: "Boa divisão.".into(),
                    },
                    CriterionGrade {
                        id: "conceito".into(),
                        score_tenths: 60,
                        comment: "Faltou importância.".into(),
                    },
                ],
                summary: "Texto claro.".into(),
            }),
            failure: None,
            provider_model: "gpt-x-2026-01-01".into(),
            created_at: "2026-12-04T10:00:00+00:00".into(),
        }
    }

    #[test]
    fn the_form_asks_for_consent_to_the_named_model() {
        let html =
            essay_screen(Locale::Portuguese, page(Vec::new(), Some("OpenAI · gpt-x"))).to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("action=\"/pt-BR/essays/p1\""));
        assert!(
            html.contains("Concordo em enviar este texto ao modelo de correção OpenAI · gpt-x.")
        );
        assert!(html.contains("name=\"consent\"") && html.contains("required"));
        assert!(html.contains("Sua resposta (até 30 linhas)"));
        assert!(html.contains("10 pts"));
        let off = essay_screen(Locale::Portuguese, page(Vec::new(), None)).to_html();
        assert!(off.contains("A correção não está configurada"));
        assert!(!off.contains("<textarea"));
    }

    #[test]
    fn graded_answers_show_scores_comments_and_a_disclaimer() {
        let html = essay_screen(
            Locale::Portuguese,
            page(vec![answer("completed")], Some("m")),
        )
        .to_html();
        assert!(html.contains("14,5 / 20"));
        assert!(html.contains("8,5 / 10") && html.contains("Boa divisão."));
        assert!(html.contains("Corrigida por um modelo: gpt-x-2026-01-01."));
        let waiting =
            essay_screen(Locale::Portuguese, page(vec![answer("queued")], Some("m"))).to_html();
        assert!(waiting.contains("Aguardando correção"));
        assert!(waiting.contains("ainda está em correção"));
        assert!(!waiting.contains("<textarea"));
    }

    #[test]
    fn the_list_shows_the_last_grade() {
        let html = essay_list_screen(
            Locale::English,
            EssayList {
                essays: vec![EssaySummary {
                    prompt: "p1".into(),
                    title: "Data governance".into(),
                    program: "Analista".into(),
                    max_lines: 30,
                    maximum: 40,
                    last: Some(LastAnswer {
                        state: "completed".into(),
                        score_tenths: Some(305),
                    }),
                }],
            },
        )
        .to_html();
        assert!(html.contains("href=\"/en-US/essays/p1\""));
        assert!(html.contains("Last grade: 30.5 / 40"));
    }
}
