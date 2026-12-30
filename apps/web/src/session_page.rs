//! The guided study session (the design's "Sessão de estudo"): Today's plan
//! run one step at a time in a focused screen. Cards are recalled and rated,
//! questions answered with their feedback, the lesson shown as a concept
//! card, then the laboratory and the error notebook, and a summary at the
//! end. Forms post to the same endpoints as the review queue and the lesson,
//! which return here. The keys (Space, 1–4, E) come from `session.js`; every
//! step also works with links and buttons alone.

use crate::{Locale, Recall, lesson_page::LessonQuestion, lesson_text::rich_text};
use leptos::prelude::*;

#[derive(Clone)]
pub enum Step {
    /// A card to recall and rate. `back` is where rating returns.
    Card {
        card: Recall,
        back: String,
    },
    /// Nothing is due any more: the review block ended early.
    NoCard,
    /// The lesson as a concept card.
    Concept {
        title: String,
        lead: Option<String>,
        objectives: Vec<String>,
        minutes: usize,
        href: String,
    },
    /// A question of the lesson's objective. `back` is where answering
    /// returns; `answered` shows the feedback of the answer just given.
    Question {
        question: Box<LessonQuestion>,
        action: String,
        back: String,
        answered: bool,
        lesson: String,
    },
    /// The objective has fewer questions than the block planned.
    NoQuestion,
    Lab {
        title: String,
        facts: String,
        action: String,
        scenario: String,
        request: String,
        csrf: String,
    },
    Mistakes {
        count: u32,
        href: String,
    },
    Summary {
        right: u32,
        answered: u32,
        cards: u32,
        lesson: Option<(String, String)>,
        today: String,
        more: String,
    },
}

#[derive(Clone)]
pub struct SessionPage {
    pub minutes: u16,
    /// 1-based position of the step; the summary is past the last step.
    pub position: usize,
    pub total: usize,
    /// Seconds left of the planned time, when the start is known.
    pub remaining: Option<i64>,
    /// Steps of each kind, for "In this session".
    pub counts: Vec<(&'static str, usize)>,
    pub exit: String,
    pub previous: Option<String>,
    pub next: String,
    /// Where E leads: the lesson behind the step.
    pub explain: Option<String>,
    pub step: Step,
}

fn kind_label(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "review" => locale.text("Flashcards", "Flashcards"),
        "lesson" => locale.text("Concepts", "Conceitos"),
        "practice" => locale.text("Questions", "Perguntas"),
        "lab" => locale.text("Lab", "Lab"),
        _ => locale.text("Error notebook", "Caderno de erros"),
    }
}

fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn card_view(locale: Locale, card: Recall, back: String) -> AnyView {
    let action = format!("/{}/reviews/{}", locale.code(), card.id);
    let ratings = [
        (1, locale.text("Again", "Errei")),
        (2, locale.text("Hard", "Difícil")),
        (3, locale.text("Good", "Bom")),
        (4, locale.text("Easy", "Fácil")),
    ];
    let intervals = card.intervals.clone();
    let prompt = if card.visual.is_some() {
        view! { <img class="session-card-image" alt=locale.text("Card prompt", "Frente do cartão")
        src=format!("/{}/reviews/{}/image/prompt", locale.code(), card.id)/> }
        .into_any()
    } else {
        let long = card.question.chars().count() > 160;
        view! { <h2 class="session-title" class:long=long>{rich_text(&card.question.replace("_____", "[ … ]"))}</h2> }.into_any()
    };
    let answer = if card.visual.is_some() {
        view! { <img class="session-card-image" alt=locale.text("Card answer", "Verso do cartão")
        src=format!("/{}/reviews/{}/image/answer", locale.code(), card.id)/> }
        .into_any()
    } else {
        view! { <p class="session-answer">{rich_text(&card.answer)}</p> }.into_any()
    };
    view! {
        {prompt}
        <details class="session-reveal">
            <summary data-key="space">{locale.text("Try to remember, then reveal the answer", "Tente lembrar e toque para ver a resposta")}</summary>
            {answer}
            <form class="session-grades" method="post" action=action>
                <input type="hidden" name="sequence" value=card.sequence.to_string()/>
                <input type="hidden" name="csrf" value=card.csrf/>
                <input type="hidden" name="session" value=back/>
                {ratings.into_iter().map(|(rating, label)| {
                    let days = intervals.get(rating as usize - 1).copied();
                    view! {
                        <button type="submit" name="rating" value=rating.to_string() data-key=rating.to_string()>
                            <b>{label}</b>
                            {days.map(|days| view! { <small>{crate::review_page::interval_label(locale, days)}</small> })}
                            <kbd>{rating}</kbd>
                        </button>
                    }
                }).collect_view()}
            </form>
        </details>
    }
    .into_any()
}

fn question_view(
    locale: Locale,
    question: LessonQuestion,
    action: String,
    back: String,
    answered: bool,
) -> AnyView {
    use learning_domain::assessment::SingleChoiceOutcome;
    let result = question.result.clone().filter(|_| answered);
    let outcome = result.as_ref().map(|result| {
        let correct = result.feedback.outcome == SingleChoiceOutcome::Correct;
        view! {
            <div class="session-feedback" class:correct=correct role="status">
                <strong>{if correct { locale.text("Correct.", "Correto.") } else { locale.text("Not yet.", "Ainda não.") }}</strong>
                " "{rich_text(&result.feedback.message)}
            </div>
        }
    });
    let selected = result
        .as_ref()
        .map(|result| result.selected_option_id.clone());
    let right = result
        .as_ref()
        .map(|result| result.correct_option_id.clone());
    let options = question
        .prompt
        .options
        .iter()
        .enumerate()
        .map(|(position, option)| {
            let id = format!("session-option-{position}");
            let key = (position + 1).to_string();
            let state = if right.as_deref() == Some(option.id.as_str()) {
                "right"
            } else if selected.as_deref() == Some(option.id.as_str()) {
                "wrong"
            } else {
                ""
            };
            view! {
                <li data-state=state>
                    <input type="radio" id=id.clone() name="choice_id" value=option.id.clone() required disabled=answered/>
                    <label for=id data-key=(position < 9).then(|| key.clone())>
                        <span aria-hidden="true">{key.clone()}</span><span class="option-text">{rich_text(&option.text)}</span></label>
                </li>
            }
        })
        .collect_view();
    let long = question.prompt.stem.chars().count() > 160;
    view! {
        <form class="session-question" method="post" action=action>
            {crate::lesson_text::stem_before(&question.prompt.stem, locale)}
            <fieldset>
                <legend class="session-title" class:long=long>{crate::lesson_text::stem_legend(&question.prompt.stem, locale)}</legend>
                <ul>{options}</ul>
            </fieldset>
            <input type="hidden" name="item" value=question.item/>
            <input type="hidden" name="revision" value=question.revision.to_string()/>
            <input type="hidden" name="request" value=question.request/>
            <input type="hidden" name="csrf" value=question.csrf/>
            <input type="hidden" name="session" value=back/>
            {outcome}
            {(!answered).then(|| view! {
                <button type="submit" class="button primary">{locale.text("Answer", "Responder")}</button>
            })}
        </form>
    }
    .into_any()
}

fn step_view(locale: Locale, step: Step) -> (String, AnyView) {
    match step {
        Step::Card { card, back } => (
            locale.text("Flashcard · review", "Flashcard · revisão").to_owned(),
            card_view(locale, card, back),
        ),
        Step::NoCard => (
            locale.text("Flashcard", "Flashcard").to_owned(),
            view! { <p class="session-note">{locale.text(
                "This card is no longer due. Continue to the next step.",
                "Este cartão já saiu da fila. Continue para o próximo passo.")}</p> }
            .into_any(),
        ),
        Step::Concept { title, lead, objectives, minutes, href } => (
            locale.text("Concept", "Conceito").to_owned(),
            view! {
                <h2 class="session-title">{title}</h2>
                {lead.map(|lead| view! { <p class="session-lead">{lead}</p> })}
                {(!objectives.is_empty()).then(|| view! {
                    <div class="session-objectives">
                        <p>{locale.text("By the end you will be able to", "Ao final você vai conseguir")}</p>
                        <ul>{objectives.into_iter().map(|item| view! { <li>{item}</li> }).collect_view()}</ul>
                    </div>
                })}
                <a class="button primary" href=href>{format!("{} · {minutes} min", locale.text("Open the lesson", "Abrir a aula"))}</a>
            }
            .into_any(),
        ),
        Step::Question { question, action, back, answered, lesson: _ } => (
            locale.text("Question", "Pergunta").to_owned(),
            question_view(locale, *question, action, back, answered),
        ),
        Step::NoQuestion => (
            locale.text("Question", "Pergunta").to_owned(),
            view! { <p class="session-note">{locale.text(
                "This topic has no more questions for now.",
                "Este tema não tem mais questões por enquanto.")}</p> }
            .into_any(),
        ),
        Step::Lab { title, facts, action, scenario, request, csrf } => (
            locale.text("Lab · automatic grading", "Lab · correção automática").to_owned(),
            view! {
                <h2 class="session-title">{title}</h2>
                <p class="session-lead">{facts}</p>
                <form method="post" action=action class="session-lab">
                    <input type="hidden" name="scenario" value=scenario/>
                    <input type="hidden" name="request" value=request/>
                    <input type="hidden" name="csrf" value=csrf/>
                    <button type="submit" class="button primary">{locale.text("Start lab", "Iniciar lab")}</button>
                </form>
            }
            .into_any(),
        ),
        Step::Mistakes { count, href } => (
            locale.text("Error notebook", "Caderno de erros").to_owned(),
            view! {
                <h2 class="session-title">{format!("{} {count} {}", locale.text("Redo", "Refazer"),
                    if count == 1 { locale.text("recent mistake", "erro recente") } else { locale.text("recent mistakes", "erros recentes") })}</h2>
                <p class="session-lead">{locale.text("Recent mistakes are what pays most to redo.", "Erros recentes são o que mais rende refazer.")}</p>
                <a class="button primary" href=href>{locale.text("Open the error notebook", "Abrir o caderno de erros")}</a>
            }
            .into_any(),
        ),
        Step::Summary { right, answered, cards, lesson, today, more } => (
            locale.text("Summary", "Resumo").to_owned(),
            view! {
                <h2 class="session-title">{locale.text("Session complete", "Sessão concluída")}</h2>
                <ul class="session-results">
                    <li><b>{format!("{right} {} {answered}", locale.text("of", "de"))}</b><span>{locale.text("correct answers", "respostas certas")}</span></li>
                    <li><b>{cards}</b><span>{locale.text("cards reviewed", "cartões revisados")}</span></li>
                    {lesson.map(|(title, href)| view! {
                        <li><a href=href><b>{locale.text("Lesson", "Aula")}</b><span>{title}</span></a></li>
                    })}
                </ul>
                <div class="session-actions">
                    <a class="button primary" href=today>{locale.text("Back to Today", "Voltar ao início")}</a>
                    <a class="button" href=more>{locale.text("10 more minutes", "Mais 10 minutos")}</a>
                </div>
            }
            .into_any(),
        ),
    }
}

pub fn session_screen(locale: Locale, page: SessionPage) -> AnyView {
    let summary = matches!(page.step, Step::Summary { .. });
    let waiting = matches!(page.step, Step::Card { .. })
        || matches!(
            &page.step,
            Step::Question {
                answered: false,
                ..
            }
        );
    let (kind, body) = step_view(locale, page.step);
    let position = if summary {
        locale.text("Done", "Concluída").to_owned()
    } else {
        format!(
            "{} {} {}",
            page.position,
            locale.text("of", "de"),
            page.total
        )
    };
    let remaining = page.remaining.filter(|_| !summary).map(|seconds| {
        view! { <span class="session-clock" data-remaining=seconds.to_string()>{format!("{} {}", clock(seconds), locale.text("left", "restantes"))}</span> }
    });
    let counts = page
        .counts
        .iter()
        .map(|(kind, count)| view! { <li><span>{kind_label(locale, kind)}</span><b>{*count}</b></li> })
        .collect_view();
    view! {
        <div class="session" data-step=page.position.to_string()>
            <header class="session-bar">
                <a class="session-exit" href=page.exit.clone() data-key="escape">
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"></path></svg>
                    {locale.text("Leave session", "Sair da sessão")}</a>
                <p class="session-name">{format!("{} {} min", locale.text("Session of", "Sessão de"), page.minutes)}</p>
                <p class="session-progress">{position}{remaining.map(|clock| view! { " · " {clock} })}</p>
            </header>
            <div class="session-stage">
                <article class="session-card" aria-labelledby="session-kind">
                    <p class="session-kind" id="session-kind">{kind}</p>
                    {body}
                </article>
                <aside class="session-side" aria-label=locale.text("In this session", "Nesta sessão")>
                    <p>{locale.text("In this session", "Nesta sessão")}</p>
                    <ul>{counts}</ul>
                    <small>{locale.text("Retrieval first, new content next, practice last.",
                        "Recuperar da memória primeiro, conteúdo novo no meio, prática por último.")}</small>
                </aside>
            </div>
            {(!summary).then(|| view! {
                <nav class="session-nav" aria-label=locale.text("Session steps", "Passos da sessão")>
                    {page.previous.clone().map(|href| view! {
                        <a class="button" href=href data-key="previous">{locale.text("← Previous", "← Anterior")}</a>
                    })}
                    <p class="session-keys">
                        <kbd>{locale.text("Space", "Espaço")}</kbd>" "{locale.text("continue", "continuar")}
                        " · "<kbd>"1–4"</kbd>" "{locale.text("answer", "responder")}
                        {page.explain.is_some().then(|| view! { " · "<kbd>"E"</kbd>" "{locale.text("see it in the lesson", "rever na aula")} })}
                    </p>
                    {page.explain.clone().map(|href| view! {
                        <a class="button session-explain" href=href data-key="e">{locale.text("I did not get it, see it in the lesson", "Não entendi, rever na aula")}</a>
                    })}
                    <a class="button primary session-next" href=page.next.clone() data-key="next">
                        {if waiting { locale.text("Skip →", "Pular →") } else { locale.text("Continue →", "Continuar →") }}</a>
                </nav>
            })}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(step: Step) -> SessionPage {
        SessionPage {
            minutes: 25,
            position: 2,
            total: 6,
            remaining: Some(760),
            counts: vec![("review", 2), ("lesson", 1), ("practice", 3)],
            exit: "/pt-BR?minutes=25".into(),
            previous: Some("/pt-BR/session?step=0".into()),
            next: "/pt-BR/session?step=2".into(),
            explain: Some("/pt-BR/lessons/e1".into()),
            step,
        }
    }

    fn card() -> Recall {
        Recall {
            id: "c1".into(),
            question: "Which flag points etcdctl at the CA?".into(),
            answer: "`--cacert`".into(),
            sequence: 3,
            csrf: "seal".into(),
            mistake_entry: None,
            visual: None,
            kind: "basic".into(),
            intervals: vec![1, 3, 7, 20],
            source: None,
            typed: None,
            typed_matches: None,
        }
    }

    #[test]
    fn a_card_step_reveals_and_rates_back_into_the_session() {
        let html = session_screen(
            Locale::Portuguese,
            page(Step::Card {
                card: card(),
                back: "/pt-BR/session?step=2".into(),
            }),
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("Sair da sessão") && html.contains("Sessão de 25 min"));
        assert!(html.contains("2 de 6") && html.contains("12:40 restantes"));
        assert!(html.contains("Tente lembrar e toque para ver a resposta"));
        assert!(html.contains("<code>--cacert</code>"));
        assert!(html.contains("action=\"/pt-BR/reviews/c1\""));
        assert!(html.contains("name=\"session\" value=\"/pt-BR/session?step=2\""));
        assert!(html.contains("value=\"1\" data-key=\"1\"") && html.contains("Errei"));
        assert!(
            html.contains("Pular →"),
            "a card waiting for a rating can be skipped"
        );
        assert!(html.contains("Não entendi, rever na aula"));
        assert!(html.contains("Perguntas") && html.contains("<b>3</b>"));
    }

    #[test]
    fn the_summary_closes_the_session() {
        let html = session_screen(
            Locale::Portuguese,
            page(Step::Summary {
                right: 5,
                answered: 6,
                cards: 3,
                lesson: Some(("NetworkPolicy".into(), "/pt-BR/lessons/e1".into())),
                today: "/pt-BR".into(),
                more: "/pt-BR?minutes=10".into(),
            }),
        )
        .to_html();
        assert!(html.contains("Sessão concluída"));
        assert!(html.contains("5 de 6") && html.contains("respostas certas"));
        assert!(html.contains("Voltar ao início") && html.contains("Mais 10 minutos"));
        assert!(
            !html.contains("session-nav"),
            "no step navigation after the end"
        );
        assert_eq!(clock(760), "12:40");
    }
}
