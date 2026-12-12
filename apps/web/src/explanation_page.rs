//! "Explain another way" (ADR 0033): a topic's lesson explained again with an
//! analogy, as a flow of steps or with a worked example. The page shows the
//! request while the worker answers it, then the explanation with a question
//! to check understanding. Forms and links only, no script.

use crate::Locale;
use learning_domain::explanation::{Explanation, Style};
use leptos::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct ExplanationPage {
    pub id: String,
    /// The lesson edition it explains, and its title.
    pub edition: String,
    pub lesson_title: String,
    pub style: Style,
    /// `queued`, `leased`, `completed` or `failed`.
    pub state: String,
    pub result: Option<Explanation>,
    /// The key of the form that asks for an explanation (another style, or
    /// this one again after a failure).
    pub csrf: String,
}

pub fn style_label(locale: Locale, style: Style) -> &'static str {
    match style {
        Style::Analogy => locale.text("With an analogy", "Com analogia"),
        Style::Diagram => locale.text("As a diagram", "Em diagrama"),
        Style::Example => locale.text("With a practical example", "Com exemplo prático"),
    }
}

/// The buttons that ask for an explanation of `edition` in each style, as
/// forms posting to the explanation queue.
pub fn style_forms(locale: Locale, edition: &str, csrf: &str, except: Option<Style>) -> AnyView {
    let code = locale.code();
    Style::ALL
        .into_iter()
        .filter(|style| Some(*style) != except)
        .map(|style| {
            view! {
                <form class="explain-form" method="post" action=format!("/{code}/explanations")>
                    <input type="hidden" name="csrf" value=csrf.to_owned()/>
                    <input type="hidden" name="edition" value=edition.to_owned()/>
                    <input type="hidden" name="style" value=style.as_str()/>
                    <button type="submit" class="chip">{style_label(locale, style)}</button>
                </form>
            }
        })
        .collect_view()
        .into_any()
}

pub fn explanation_screen(locale: Locale, page: ExplanationPage) -> AnyView {
    let code = locale.code();
    let lesson = format!("/{code}/lessons/{}", page.edition);
    let body = match (page.state.as_str(), page.result) {
        ("completed", Some(result)) => {
            let flow = (!result.steps.is_empty()).then(|| {
                view! {
                    <figure class="lesson-flow explain-flow">
                        <figcaption>{locale.text("Step by step", "Passo a passo")}</figcaption>
                        <ol class="lesson-flow-steps">{result.steps.into_iter().map(|step| view! {
                            <li><strong>{step.label}</strong><span>{step.detail}</span></li>
                        }).collect_view()}</ol>
                    </figure>
                }
            });
            view! {
                <article class="explain-result">
                    <h2>{result.title}</h2>
                    {result.paragraphs.into_iter().map(|text| view! { <p>{text}</p> }).collect_view()}
                    {flow}
                    <aside class="explain-check" aria-labelledby="explain-check-title">
                        <h3 id="explain-check-title">{locale.text("Check your understanding", "Teste seu entendimento")}</h3>
                        <p>{result.check}</p>
                    </aside>
                    <p class="explain-note">{locale.text(
                        "Generated from the approved lesson and not reviewed. When in doubt, the lesson is the reference.",
                        "Gerada a partir da aula aprovada e não revisada. Em caso de dúvida, a aula é a referência.",
                    )}</p>
                </article>
            }
            .into_any()
        }
        ("failed", _) => view! {
            <section class="explain-status" role="alert">
                <p>{locale.text(
                    "The explanation could not be prepared. You can ask again.",
                    "Não foi possível preparar a explicação. Você pode pedir de novo.",
                )}</p>
                <form method="post" action=format!("/{code}/explanations")>
                    <input type="hidden" name="csrf" value=page.csrf.clone()/>
                    <input type="hidden" name="edition" value=page.edition.clone()/>
                    <input type="hidden" name="style" value=page.style.as_str()/>
                    <button type="submit" class="button primary">{locale.text("Ask again", "Pedir de novo")}</button>
                </form>
            </section>
        }
        .into_any(),
        _ => view! {
            <section class="explain-status" role="status">
                <p>{locale.text(
                    "The explanation is being prepared from the lesson. It usually takes under a minute.",
                    "A explicação está sendo preparada a partir da aula. Costuma levar menos de um minuto.",
                )}</p>
                <form method="get" action=format!("/{code}/explanations/{}", page.id)>
                    <button type="submit" class="button">{locale.text("Refresh", "Atualizar")}</button>
                </form>
            </section>
        }
        .into_any(),
    };
    view! {
        <div class="page explain-page">
            <header class="page-heading">
                <p class="eyebrow">{locale.text("Explain another way", "Explicar de outro jeito")}" · "{style_label(locale, page.style)}</p>
                <h1>{page.lesson_title.clone()}</h1>
                <p><a href=lesson.clone()>{locale.text("Back to the lesson", "Voltar à aula")}</a></p>
            </header>
            {body}
            <nav class="explain-others" aria-label=locale.text("Other ways", "Outros jeitos")>
                <span>{locale.text("Other ways:", "Outros jeitos:")}</span>
                {style_forms(locale, &page.edition, &page.csrf, Some(page.style))}
            </nav>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use learning_domain::explanation::Step;

    fn page(state: &str, result: Option<Explanation>) -> ExplanationPage {
        ExplanationPage {
            id: "x1".into(),
            edition: "e1".into(),
            lesson_title: "NetworkPolicy".into(),
            style: Style::Diagram,
            state: state.into(),
            result,
            csrf: "key".into(),
        }
    }

    #[test]
    fn a_completed_diagram_shows_its_flow_and_check() {
        let result = Explanation {
            title: "Do pacote à política".into(),
            paragraphs: vec!["Uma política seleciona Pods.".into()],
            steps: (1..=3)
                .map(|n| Step {
                    label: format!("Passo {n}"),
                    detail: "Detalhe.".into(),
                })
                .collect(),
            check: "O que acontece sem política?".into(),
        };
        let html =
            explanation_screen(Locale::Portuguese, page("completed", Some(result))).to_html();
        assert!(
            html.contains("Explicar de outro jeito<!> · <!>Em diagrama")
                || html.contains("Em diagrama")
        );
        assert!(html.contains("<li><strong>Passo 3</strong><span>Detalhe.</span></li>"));
        assert!(
            html.contains("Teste seu entendimento")
                && html.contains("O que acontece sem política?")
        );
        assert!(html.contains("não revisada"));
        assert!(html.contains("href=\"/pt-BR/lessons/e1\""));
        assert!(
            html.contains("value=\"analogy\"") && !html.contains("value=\"diagram\""),
            "the other styles are offered"
        );
    }

    #[test]
    fn waiting_and_failed_requests_say_what_to_do() {
        let html = explanation_screen(Locale::English, page("queued", None)).to_html();
        assert!(
            html.contains("being prepared") && html.contains("action=\"/en-US/explanations/x1\"")
        );
        let html = explanation_screen(Locale::English, page("failed", None)).to_html();
        assert!(html.contains("Ask again") && html.contains("value=\"diagram\""));
    }
}
