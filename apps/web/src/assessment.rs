use super::Locale;
use learning_domain::assessment::{SingleChoiceOutcome, SingleChoicePrompt, SingleChoiceResult};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct PracticeOption {
    pub id: String,
    pub revision: i32,
    pub title: String,
    pub request: String,
    pub csrf: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PracticeList {
    pub edition: String,
    pub title: String,
    pub page: u32,
    pub has_next: bool,
    pub options: Vec<PracticeOption>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PracticeAttempt {
    pub edition: String,
    pub id: String,
    pub csrf: String,
    pub prompt: SingleChoicePrompt,
    pub result: Option<SingleChoiceResult>,
    pub source_urls: Vec<String>,
    #[serde(default)]
    pub mistake_csrf: Option<String>,
}

fn practice_page_path(locale: Locale, edition: &str, page: u32) -> String {
    let base = format!("/{}/lessons/{edition}/assessments", locale.code());
    if page <= 1 {
        base
    } else {
        format!("{base}?page={page}")
    }
}

fn practice_pages(locale: Locale, practice: &PracticeList) -> AnyView {
    if practice.page <= 1 && !practice.has_next {
        return ().into_any();
    }
    view! {
        <nav class="question-queue-pages" aria-label=locale.text("Pages", "Páginas")>
            {(practice.page > 1).then(|| view! {
                <a rel="prev" href=practice_page_path(locale, &practice.edition, practice.page - 1)>
                    {locale.text("Previous", "Anterior")}
                </a>
            })}
            <span>{format!("{} {}", locale.text("Page", "Página"), practice.page)}</span>
            {practice.has_next.then(|| view! {
                <a rel="next" href=practice_page_path(locale, &practice.edition, practice.page + 1)>
                    {locale.text("Next", "Próxima")}
                </a>
            })}
        </nav>
    }
    .into_any()
}

#[component]
pub fn List(locale: Locale, practice: PracticeList) -> impl IntoView {
    let lesson = format!("/{}/lessons/{}", locale.code(), practice.edition);
    let pages = practice_pages(locale, &practice);
    view! {
        <article class="lab-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a class="lab-back" href=lesson>{practice.title}</a>
                <span aria-hidden="true">"/"</span><span>{locale.text("Practice", "Prática")}</span>
            </nav>
            <div class="lab-heading"><h1>{locale.text("Practice questions", "Questões de prática")}</h1></div>
            <div class="lab-layout">
                <div class="lab-brief">
                    {if practice.options.is_empty() {
                        view! { <p>{locale.text(
                            "No approved practice questions are available for this lesson.",
                            "Esta aula ainda não tem questões de prática aprovadas.",
                        )}</p> }.into_any()
                    } else {
                        view! { <>{practice.options.into_iter().map(|option| view! {
                            <section>
                                <h2>{crate::lesson_text::rich_text(&option.title)}</h2>
                                <form method="post">
                                    <input type="hidden" name="item" value=option.id/>
                                    <input type="hidden" name="revision" value=option.revision/>
                                    <input type="hidden" name="request" value=option.request/>
                                    <input type="hidden" name="csrf" value=option.csrf/>
                                    <button type="submit">{locale.text("Start question", "Iniciar questão")}</button>
                                </form>
                            </section>
                        }).collect_view()}</> }.into_any()
                    }}
                    {pages}
                </div>
                <aside class="lab-console">
                    <h2>{locale.text("How it works", "Como funciona")}</h2>
                    <p>{locale.text(
                        "Choose a question, select one answer, and submit it for immediate feedback.",
                        "Escolha uma questão, selecione uma resposta e envie para receber feedback imediato.",
                    )}</p>
                </aside>
            </div>
        </article>
    }
}

#[component]
pub fn Attempt(locale: Locale, practice: PracticeAttempt) -> impl IntoView {
    let list = format!(
        "/{}/lessons/{}/assessments",
        locale.code(),
        practice.edition
    );
    let form_id = format!("practice-attempt-{}", practice.id);
    let mistake_action = format!("/{}/mistakes/practice/{}/1", locale.code(), practice.id);
    let mistake_csrf = practice.mistake_csrf;
    let SingleChoicePrompt {
        id: prompt_id,
        stem,
        options,
    } = practice.prompt;
    let submitted = practice.result.is_some();

    let answer = match practice.result {
        None => view! {
            <form id=form_id method="post">
                <input type="hidden" name="csrf" value=practice.csrf/>
                {crate::lesson_text::stem_before(&stem, locale)}
                <fieldset>
                    <legend>{crate::lesson_text::stem_legend(&stem, locale)}</legend>
                    {options.into_iter().map(|option| {
                        let input_id = format!("choice-{prompt_id}-{}", option.id);
                        view! { <div>
                            <input id=input_id.clone() type="radio" name="choice_id"
                                value=option.id required/>
                            <label for=input_id>{crate::lesson_text::rich_text(&option.text)}</label>
                        </div> }
                    }).collect_view()}
                </fieldset>
                <button type="submit">{locale.text("Submit answer", "Enviar resposta")}</button>
            </form>
        }
        .into_any(),
        Some(result) => {
            let (state, outcome, incorrect) = match result.feedback.outcome {
                SingleChoiceOutcome::Correct => (
                    "completed",
                    locale.text("Correct answer", "Resposta correta"),
                    false,
                ),
                SingleChoiceOutcome::Incorrect => (
                    "failed",
                    locale.text("Review this answer", "Revise esta resposta"),
                    true,
                ),
            };
            let selected = result.selected_option_id;
            let correct = result.correct_option_id;
            view! { <>
                <div class="score-report" role="status">
                    <div><h2>{locale.text("Score", "Pontuação")}</h2>
                        <p class="lab-score"><b>{result.score}</b><span>{format!("/{}", result.maximum)}</span></p>
                    </div>
                    <div class="result-meta">
                        <span class="lab-state" data-state=state>{outcome}</span>
                        <p>{crate::lesson_text::rich_text(&result.feedback.message)}</p>
                    </div>
                </div>
                {if crate::lesson_text::stem_has_blocks(&stem) {
                    crate::lesson_text::stem_blocks(&stem, locale)
                } else {
                    view! { <h2>{crate::lesson_text::rich_text(&stem)}</h2> }.into_any()
                }}
                <ul>{options.into_iter().map(|option| {
                    let is_selected = option.id == selected;
                    let is_correct = option.id == correct;
                    let label = match (is_selected, is_correct) {
                        (true, true) => Some(locale.text("Your answer · Correct answer", "Sua resposta · Resposta correta")),
                        (true, false) => Some(locale.text("Your answer", "Sua resposta")),
                        (false, true) => Some(locale.text("Correct answer", "Resposta correta")),
                        (false, false) => None,
                    };
                    view! { <li>
                        <span>{crate::lesson_text::rich_text(&option.text)}</span>
                        {label.map(|text| view! { <strong>" — "{text}</strong> })}
                    </li> }
                }).collect_view()}</ul>
                {(incorrect).then(|| mistake_csrf.map(|csrf| view! {
                    <form class="mistake-capture" method="post" action=mistake_action>
                        <input type="hidden" name="csrf" value=csrf/>
                        <button type="submit">{locale.text(
                            "Save to error notebook",
                            "Salvar no caderno de erros",
                        )}</button>
                    </form>
                })).flatten()}
            </> }.into_any()
        }
    };

    let sources = practice
        .source_urls
        .into_iter()
        .filter(|url| url.starts_with("https://"))
        .collect::<Vec<_>>();
    view! {
        <article class="lab-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a class="lab-back" href=list>{locale.text("Practice questions", "Questões de prática")}</a>
                <span aria-hidden="true">"/"</span><span>{locale.text("Attempt", "Tentativa")}</span>
            </nav>
            <div class="lab-heading"><h1>{locale.text("Practice question", "Questão de prática")}</h1></div>
            <div class="lab-layout">
                <div class="lab-brief">{answer}</div>
                {if submitted {
                    view! { <aside class="lab-console">
                        <h2>{locale.text("References", "Referências")}</h2>
                        {if sources.is_empty() {
                            view! { <p>{locale.text(
                                "No approved references are attached to this question.",
                                "Esta questão não tem referências aprovadas.",
                            )}</p> }.into_any()
                        } else {
                            view! { <ul>{sources.into_iter().map(|url| {
                                let href = url.clone();
                                view! { <li><a href=href>{url}</a></li> }
                            }).collect_view()}</ul> }.into_any()
                        }}
                    </aside> }.into_any()
                } else {
                    view! { <aside class="lab-console">
                        <h2>{locale.text("Choose one answer", "Escolha uma resposta")}</h2>
                        <p>{locale.text(
                            "Your feedback and supporting references appear after submission.",
                            "O feedback e as referências de apoio aparecem após o envio.",
                        )}</p>
                    </aside> }.into_any()
                }}
            </div>
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use learning_domain::assessment::{
        SINGLE_CHOICE_EXACT_POLICY, SingleChoiceFeedback, SingleChoiceOption,
    };

    fn prompt() -> SingleChoicePrompt {
        SingleChoicePrompt {
            id: "setup-5-digest".into(),
            stem: "Which digest matches the trusted reference?".into(),
            options: vec![
                SingleChoiceOption {
                    id: "first".into(),
                    text: "First digest".into(),
                },
                SingleChoiceOption {
                    id: "second".into(),
                    text: "Second digest".into(),
                },
            ],
        }
    }

    #[test]
    fn list_posts_composite_item_identity_and_request() {
        let html = view! { <List locale=Locale::English practice=PracticeList {
            edition: "cks-v1".into(), title: "Binary integrity".into(),
            page: 1, has_next: false,
            options: vec![PracticeOption { id: "digest-check".into(), revision: 3,
                title: "Verify a digest".into(), request: "signed-request".into(), csrf: "csrf-token".into() }],
        }/> }.to_html();
        for field in [
            "name=\"item\" value=\"digest-check\"",
            "name=\"revision\" value=\"3\"",
            "name=\"request\" value=\"signed-request\"",
            "name=\"csrf\" value=\"csrf-token\"",
        ] {
            assert!(html.contains(field), "missing {field} in {html}");
        }
    }

    #[test]
    fn list_renders_clickable_markdown_titles_and_page_navigation() {
        let html = view! { <List locale=Locale::English practice=PracticeList {
            edition: "cks-v1".into(), title: "Binary integrity".into(),
            page: 2, has_next: true,
            options: vec![PracticeOption { id: "digest-check".into(), revision: 3,
                title: "Verify **the digest** in the [official source](https://example.com/source.pdf)".into(),
                request: "signed-request".into(), csrf: "csrf-token".into() }],
        }/> }.to_html();

        assert!(
            html.contains("<strong>the digest"),
            "missing markdown in {html}"
        );
        assert!(
            html.contains("href=\"https://example.com/source.pdf\""),
            "title link is not clickable in {html}"
        );
        assert_eq!(html.matches("Start question</button>").count(), 1);
        assert!(html.contains("rel=\"prev\" href=\"/en-US/lessons/cks-v1/assessments\""));
        assert!(html.contains("rel=\"next\" href=\"/en-US/lessons/cks-v1/assessments?page=3\""));
        assert!(html.contains("Page 2"));
    }

    #[test]
    fn pending_attempt_exposes_choices_but_not_feedback_sources_or_correct_id() {
        let html = view! { <Attempt locale=Locale::English practice=PracticeAttempt {
            edition: "cks-v1".into(), id: "attempt-1".into(), csrf: "csrf-token".into(),
            prompt: prompt(), result: None, source_urls: vec!["https://kubernetes.io/docs/".into()],
            mistake_csrf: None,
        }/> }
        .to_html();
        assert!(html.contains("name=\"choice_id\""));
        assert!(html.contains("Submit answer"));
        assert!(!html.contains("kubernetes.io"));
        assert!(!html.contains("Correct answer"));
    }

    #[test]
    fn submitted_attempt_shows_review_and_only_safe_sources() {
        let html = view! { <Attempt locale=Locale::Portuguese practice=PracticeAttempt {
            edition: "cks-v1".into(), id: "attempt-1".into(), csrf: "csrf-token".into(), prompt: prompt(),
            result: Some(SingleChoiceResult { policy: SINGLE_CHOICE_EXACT_POLICY.into(),
                prompt_id: "setup-5-digest".into(), selected_option_id: "second".into(),
                correct_option_id: "second".into(), score: 1, maximum: 1,
                feedback: SingleChoiceFeedback { outcome: SingleChoiceOutcome::Correct,
                    message: "A comparação está correta.".into() } }),
            source_urls: vec!["javascript:alert(1)".into(), "https://kubernetes.io/docs/".into()],
            mistake_csrf: None,
        }/> }.to_html();
        assert!(html.contains("Sua resposta · Resposta correta"));
        assert!(html.contains("A comparação está correta."));
        assert!(html.contains("https://kubernetes.io/docs/"));
        assert!(!html.contains("javascript:alert"));
        assert!(!html.contains("name=\"choice_id\""));
    }

    #[test]
    fn incorrect_attempt_offers_authorized_native_notebook_capture() {
        let html = view! { <Attempt locale=Locale::English practice=PracticeAttempt {
            edition: "cks-v1".into(), id: "attempt-1".into(), csrf: "unused".into(), prompt: prompt(),
            result: Some(SingleChoiceResult { policy: SINGLE_CHOICE_EXACT_POLICY.into(),
                prompt_id: "setup-5-digest".into(), selected_option_id: "first".into(),
                correct_option_id: "second".into(), score: 0, maximum: 1,
                feedback: SingleChoiceFeedback { outcome: SingleChoiceOutcome::Incorrect,
                    message: "Use an independently trusted value.".into() } }),
            source_urls: vec![], mistake_csrf: Some("mistake-csrf".into()),
        }/> }.to_html();
        assert!(html.contains("action=\"/en-US/mistakes/practice/attempt-1/1\""));
        assert!(html.contains("name=\"csrf\" value=\"mistake-csrf\""));
        assert!(html.contains("Save to error notebook"));
    }
}
