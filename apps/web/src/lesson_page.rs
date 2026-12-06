//! Learner lesson page: course outline, reading column with its header, and
//! the "Notes" column with highlights, the personal note and drawings.
//!
//! The document order is reading column, notes, outline; the grid places the
//! outline on the left so keyboard users reach the lesson first.

use crate::{Link, Locale, lesson_text};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// Active study time for the signed-in learner, in seconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyTime {
    pub lesson_seconds: i64,
    pub topic_seconds: i64,
    pub today_seconds: i64,
    pub csrf: String,
}

/// Compact duration such as `45 s`, `12 min` or `1 h 05 min`.
pub fn study_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min", seconds / 60)
    } else {
        format!("{} h {:02} min", seconds / 3600, (seconds % 3600) / 60)
    }
}

fn source_label(url: &str) -> (String, String) {
    let rest = url.trim_start_matches("https://");
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.").to_owned();
    let path = path.trim_end_matches('/');
    let tail = path.rsplit('/').find(|part| !part.is_empty()).unwrap_or("");
    let readable = tail
        .trim_end_matches(".html")
        .trim_end_matches(".pdf")
        .replace(['-', '_'], " ")
        .replace("%20", " ");
    let readable = match readable.strip_prefix("rfc") {
        Some(number) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => {
            format!("RFC {number}")
        }
        _ => readable,
    };
    (
        host,
        if readable.is_empty() {
            url.to_owned()
        } else {
            readable
        },
    )
}

/// Course outline from `workspace.lesson_outline`: modules are curriculum
/// domains, lessons are published lessons in the page's language.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    pub program: String,
    pub program_name: String,
    pub version: String,
    /// Lesson identity of the page, shared by its revisions.
    pub lesson: String,
    #[serde(default)]
    pub modules: Vec<OutlineModule>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OutlineModule {
    pub id: String,
    pub position: i32,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default)]
    pub lessons: Vec<OutlineLesson>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OutlineLesson {
    pub edition: String,
    pub lesson: String,
    pub title: String,
    /// Active study seconds recorded by the learner on this lesson.
    #[serde(default)]
    pub seconds: i64,
    /// The learner marked the lesson as completed (ADR 0013).
    #[serde(default)]
    pub completed: bool,
}

/// A lesson counts as started after one minute of active study.
pub const STARTED_SECONDS: i64 = 60;

/// Where the page sits in the outline: module and lesson numbers from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub module: usize,
    pub lesson: usize,
    pub lessons: usize,
}

impl Outline {
    pub fn place(&self) -> Option<Place> {
        self.modules.iter().enumerate().find_map(|(module, entry)| {
            let lesson = entry
                .lessons
                .iter()
                .position(|item| item.lesson == self.lesson)?;
            Some(Place {
                module: module + 1,
                lesson: lesson + 1,
                lessons: entry.lessons.len(),
            })
        })
    }

    /// Lessons in course order with their "module.lesson" numbers.
    fn numbered(&self) -> Vec<(String, &OutlineLesson)> {
        self.modules
            .iter()
            .enumerate()
            .flat_map(|(module, entry)| {
                entry
                    .lessons
                    .iter()
                    .enumerate()
                    .map(move |(lesson, item)| (format!("{}.{}", module + 1, lesson + 1), item))
            })
            .collect()
    }

    /// Previous and next lessons around the page, in course order.
    #[allow(clippy::type_complexity)]
    pub fn neighbours(
        &self,
    ) -> (
        Option<(String, OutlineLesson)>,
        Option<(String, OutlineLesson)>,
    ) {
        let numbered = self.numbered();
        let Some(index) = numbered
            .iter()
            .position(|(_, item)| item.lesson == self.lesson)
        else {
            return (None, None);
        };
        let pick = |at: Option<usize>| {
            at.and_then(|at| numbered.get(at))
                .map(|(number, item)| (number.clone(), (*item).clone()))
        };
        (pick(index.checked_sub(1)), pick(Some(index + 1)))
    }

    /// Completed and total lessons.
    pub fn completed(&self) -> (usize, usize) {
        let lessons = self.modules.iter().flat_map(|module| &module.lessons);
        let total = lessons.clone().count();
        (lessons.filter(|item| item.completed).count(), total)
    }

    pub fn started(&self) -> (usize, usize) {
        let lessons = self.modules.iter().flat_map(|module| &module.lessons);
        let total = lessons.clone().count();
        let started = lessons
            .filter(|item| item.seconds >= STARTED_SECONDS)
            .count();
        (started, total)
    }
}

/// Display name of a module: the inventory title, or one derived from its id.
pub fn module_label(module: &OutlineModule) -> String {
    if let Some(title) = module
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
    {
        return title.to_owned();
    }
    let words = module.id.replace(['-', '_'], " ");
    let mut characters = words.trim().chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => module.id.clone(),
    }
}

/// The learner's personal note on the lesson, shortened for the panel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub excerpt: String,
    pub revision: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DrawingSummary {
    /// `excalidraw`, `drawio` or `bpmn`.
    pub provider: String,
    pub revision: i32,
    /// UTC date of the latest save, `YYYY-MM-DD`.
    pub saved_on: String,
}

/// Everything the page shows around the lesson text. Every part is optional:
/// a failed read leaves the lesson readable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonContext {
    #[serde(default)]
    pub outline: Option<Outline>,
    #[serde(default)]
    pub note: Option<NoteSummary>,
    #[serde(default)]
    pub drawings: Vec<DrawingSummary>,
    #[serde(default)]
    pub labs: i64,
    #[serde(default)]
    pub questions: i64,
    /// The completion form; absent without a session.
    #[serde(default)]
    pub completion: Option<Completion>,
    /// Approved practice questions answered inside the lesson.
    #[serde(default)]
    pub quiz: Vec<LessonQuestion>,
    /// Highlights of this lesson without a flashcard yet.
    #[serde(default)]
    pub pending_cards: usize,
    /// Curated decks for the lesson's objective (ADR 0016).
    #[serde(default)]
    pub decks: Vec<LessonDeck>,
    #[serde(default)]
    pub deck_key: String,
    /// The laboratories of this lesson's topic, ready to launch from the page.
    #[serde(default)]
    pub topic_labs: Vec<TopicLab>,
}

/// One laboratory of the lesson's objective with the key of its launch form,
/// the same form the lesson's lab list posts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TopicLab {
    pub scenario: String,
    pub request: String,
    pub csrf: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonDeck {
    pub deck: String,
    pub title: String,
    pub revision: i32,
    pub cards: i64,
    /// Cards of this deck already in the learner's reviews.
    pub added: i64,
}

fn decks_view(locale: Locale, base: &str, decks: Vec<LessonDeck>, key: String) -> AnyView {
    view! {
        <section class="lesson-decks" id="lesson-decks" aria-labelledby="lesson-decks-title">
            <h2 id="lesson-decks-title">{locale.text("Flashcard decks", "Baralhos de flashcards")}</h2>
            <ul>{decks.into_iter().map(|deck| {
                let missing = (deck.cards - deck.added).max(0);
                let status = if missing == 0 {
                    view! { <span class="lesson-deck-done">{locale.text("In your reviews", "Nas suas revisões")}</span> }.into_any()
                } else {
                    view! {
                        <form method="post" action=format!("{base}/decks/{}", deck.deck)>
                            <input type="hidden" name="csrf" value=key.clone()/>
                            <button type="submit">{if deck.added == 0 {
                                locale.text("Add to my reviews", "Adicionar às revisões").to_owned()
                            } else {
                                format!("{} ({missing})", locale.text("Add new cards", "Adicionar cartões novos"))
                            }}</button>
                        </form>
                    }.into_any()
                };
                view! {
                    <li>
                        <span><b>{deck.title}</b><small>{format!("{} {}", deck.cards, locale.text("cards", "cartões"))}</small></span>
                        {status}
                    </li>
                }
            }).collect_view()}</ul>
        </section>
    }
    .into_any()
}

/// One single-choice question in the lesson, with the learner's latest result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LessonQuestion {
    pub item: String,
    pub revision: i32,
    pub prompt: learning_domain::assessment::SingleChoicePrompt,
    /// A fresh attempt id for the next answer.
    pub request: String,
    pub csrf: String,
    #[serde(default)]
    pub result: Option<learning_domain::assessment::SingleChoiceResult>,
}

fn quiz_view(locale: Locale, base: &str, quiz: Vec<LessonQuestion>) -> AnyView {
    use learning_domain::assessment::SingleChoiceOutcome;
    let total = quiz.len();
    let questions = quiz
        .into_iter()
        .enumerate()
        .map(|(index, question)| {
            let number = index + 1;
            let legend = format!("{} {number} {} {total}", locale.text("Question", "Questão"), locale.text("of", "de"));
            let outcome = question.result.as_ref().map(|result| {
                let correct = result.feedback.outcome == SingleChoiceOutcome::Correct;
                view! {
                    <div class="lesson-question-result" class:correct=correct role="status">
                        <strong>{if correct { locale.text("Correct.", "Correto.") } else { locale.text("Not yet.", "Ainda não.") }}</strong>
                        " "{crate::lesson_text::rich_text(&result.feedback.message)}
                    </div>
                }
            });
            let selected = question.result.as_ref().map(|result| result.selected_option_id.clone());
            let right = question.result.as_ref().map(|result| result.correct_option_id.clone());
            let answered = question.result.is_some();
            let options = question
                .prompt
                .options
                .iter()
                .enumerate()
                .map(|(position, option)| {
                    let id = format!("q{number}-{position}");
                    let letter = char::from(b'A' + (position % 26) as u8).to_string();
                    let state = if right.as_deref() == Some(option.id.as_str()) {
                        "right"
                    } else if selected.as_deref() == Some(option.id.as_str()) {
                        "wrong"
                    } else {
                        ""
                    };
                    view! {
                        <li data-state=state>
                            <input type="radio" id=id.clone() name="choice_id" value=option.id.clone() required/>
                            <label for=id><span aria-hidden="true">{letter}</span>{crate::lesson_text::rich_text(&option.text)}</label>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <form class="lesson-question" method="post" action=format!("{base}/questions")>
                    <fieldset>
                        <legend><span>{legend}</span>{crate::lesson_text::rich_text(&question.prompt.stem)}</legend>
                        <ul>{options}</ul>
                    </fieldset>
                    <input type="hidden" name="item" value=question.item/>
                    <input type="hidden" name="revision" value=question.revision.to_string()/>
                    <input type="hidden" name="request" value=question.request/>
                    <input type="hidden" name="csrf" value=question.csrf/>
                    {outcome}
                    <button type="submit">{if answered { locale.text("Answer again", "Responder de novo") } else { locale.text("Answer", "Responder") }}</button>
                </form>
            }
            .into_any()
        })
        .collect_view();
    view! {
        <section class="lesson-questions" id="lesson-questions" aria-labelledby="lesson-questions-title">
            <h2 id="lesson-questions-title">{locale.text("Check what you learned", "Verifique o que aprendeu")}</h2>
            {questions}
        </section>
    }
    .into_any()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    /// UTC date of the completion, when the lesson is completed.
    pub completed_on: Option<String>,
    pub csrf: String,
}

/// Plain-text excerpt of a Markdown note: markup characters removed,
/// whitespace collapsed, at most `limit` characters.
pub fn note_excerpt(body: &str, limit: usize) -> String {
    let plain = body
        .lines()
        .map(|line| line.trim_start_matches(['#', '>', '-', '*', ' ']).trim())
        .filter(|line| !line.is_empty() && !line.starts_with("```"))
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['*', '`', '_'], "");
    let collapsed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= limit {
        collapsed
    } else {
        let cut: String = collapsed.chars().take(limit).collect();
        format!("{}…", cut.trim_end())
    }
}

fn count_label(
    locale: Locale,
    count: i64,
    one: (&'static str, &'static str),
    many: (&'static str, &'static str),
) -> String {
    let (english, portuguese) = if count == 1 { one } else { many };
    format!("{count} {}", locale.text(english, portuguese))
}

fn provider_name(provider: &str) -> &'static str {
    match provider {
        "drawio" => "Draw.io",
        "bpmn" => "BPMN",
        _ => "Excalidraw",
    }
}

const ICON_FOCUS: &str = "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5";
const ICON_CHECK: &str = "M5 12.5 10 17 19 7";
const ICON_LAB: &str = "M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-9V3";

fn outline_view(locale: Locale, outline: Outline, toc: Vec<(String, String)>) -> AnyView {
    let (started, total) = outline.started();
    let (completed, _) = outline.completed();
    let percent = (completed * 100).checked_div(total).unwrap_or(0);
    let current = outline.lesson.clone();
    let base = format!("/{}/lessons", locale.code());
    let modules = outline
        .modules
        .into_iter()
        .enumerate()
        .map(|(index, module)| {
            let number = index + 1;
            let label = module_label(&module);
            let here = module.lessons.iter().any(|item| item.lesson == current);
            let done = module.lessons.iter().filter(|item| item.completed).count();
            let size = module.lessons.len();
            let lessons = module
                .lessons
                .into_iter()
                .enumerate()
                .map(|(position, item)| {
                    let is_current = item.lesson == current;
                    let started = item.seconds >= STARTED_SECONDS;
                    let state = if is_current {
                        "current"
                    } else if item.completed {
                        "completed"
                    } else if started {
                        "started"
                    } else {
                        "new"
                    };
                    let status = if item.completed {
                        Some(locale.text("Completed", "Concluída").to_owned())
                    } else {
                        started.then(|| {
                            format!(
                                "{} · {}",
                                locale.text("Started", "Iniciada"),
                                study_duration(item.seconds)
                            )
                        })
                    };
                    let tooltip = status.clone();
                    let sections = (is_current && !toc.is_empty()).then(|| {
                        view! {
                            <ol class="outline-sections">
                                {toc.iter().enumerate().map(|(at, (id, text))| view! {
                                    <li><a href=format!("#{id}")><span>{format!("{:02}", at + 1)}</span>{text.clone()}</a></li>
                                }).collect_view()}
                            </ol>
                        }
                        .into_any()
                    });
                    view! {
                        <li data-state=state>
                            <a href=format!("{base}/{}", item.edition) aria-current=is_current.then_some("page")
                                title=tooltip>
                                <span class="outline-number">{format!("{number}.{}", position + 1)}</span>
                                <span class="outline-title">{item.title}</span>
                                {status.map(|status| view! { <span class="dashboard-sr-only">{format!(" ({status})")}</span> })}
                            </a>
                            {sections}
                        </li>
                    }
                    .into_any()
                })
                .collect_view();
            view! {
                <li class="outline-module" class:here=here>
                    <details open=here>
                        <summary>
                            <span class="outline-module-title">{format!("{number}. {label}")}</span>
                            <span class="outline-module-count">{format!("{done}/{size}")}</span>
                        </summary>
                        <ol>{lessons}</ol>
                    </details>
                </li>
            }
            .into_any()
        })
        .collect_view();
    view! {
        <nav class="lesson-outline" aria-labelledby="lesson-outline-title">
            <div class="outline-head">
                <p class="outline-eyebrow" id="lesson-outline-title">{locale.text("Course contents", "Conteúdo do curso")}</p>
                <a class="outline-program" href=format!("/{}/programs/{}", locale.code(), outline.program)>{outline.program_name}</a>
                <div class="outline-progress">
                    <span class="outline-bar" aria-hidden="true"><span style=format!("width:{percent}%")></span></span>
                    <span>{format!("{completed} {} {total} {} · {started} {}", locale.text("of", "de"),
                        locale.text("completed", "concluídas"), locale.text("started", "iniciadas"))}</span>
                </div>
            </div>
            <ol class="outline-modules">{modules}</ol>
        </nav>
    }
    .into_any()
}

fn notes_view(
    locale: Locale,
    base: &str,
    highlights: Option<AnyView>,
    bulk_cards: Option<(String, usize)>,
    note: Option<NoteSummary>,
    drawings: Vec<DrawingSummary>,
) -> AnyView {
    let bulk_cards = bulk_cards.map(|(csrf, count)| {
        view! {
            <form class="notes-bulk" method="post" action=format!("{base}/highlight-cards")>
                <input type="hidden" name="csrf" value=csrf/>
                <button type="submit">{format!("{} ({count})",
                    locale.text("Make flashcards from highlights", "Gerar flashcards dos destaques"))}</button>
            </form>
        }
    });
    let drawing_count = drawings.len();
    let note_count = usize::from(note.is_some());
    let tab = |id: &'static str, label: &'static str, count: Option<String>, selected: bool| {
        let counter = match count {
            Some(count) => view! { <span class="notes-count">{count}</span> }.into_any(),
            None => view! { <span class="notes-count" data-highlight-count=""></span> }.into_any(),
        };
        view! {
            <button type="button" role="tab" id=format!("notes-tab-{id}") aria-controls=format!("notes-{id}")
                aria-selected=if selected { "true" } else { "false" } tabindex=if selected { "0" } else { "-1" }>
                {label}" "{counter}
            </button>
        }
    };
    let count = |value: usize| {
        if value > 0 {
            value.to_string()
        } else {
            String::new()
        }
    };
    let note_panel = match note {
        Some(note) => view! {
            <article class="notes-card">
                <p>{note.excerpt}</p>
                <p class="notes-meta">
                    <a href=format!("{base}/note")>{locale.text("Open note", "Abrir nota")}</a>
                    <span>{format!("{} {}", locale.text("Revision", "Revisão"), note.revision)}</span>
                </p>
            </article>
        }
        .into_any(),
        None => view! {
            <p class="notes-empty">{locale.text(
                "Explain this lesson in your own words. Your note stays private.",
                "Explique esta aula com suas palavras. Sua nota é privada.")}</p>
            <a class="notes-action" href=format!("{base}/note")>{locale.text("Write a note", "Escrever nota")}</a>
        }
        .into_any(),
    };
    let saved: Vec<String> = drawings
        .iter()
        .map(|drawing| drawing.provider.clone())
        .collect();
    let drawing_panel = view! {
        <ul class="notes-drawings">
            {drawings.into_iter().map(|drawing| {
                let name = provider_name(&drawing.provider);
                view! {
                    <li><a href=format!("{base}/diagrams/{}", drawing.provider)>
                        <span class="notes-drawing-thumb" data-provider=drawing.provider.clone() aria-hidden="true"></span>
                        <span><b>{name}</b><small>{format!("{} {} · {}", locale.text("Revision", "Revisão"),
                            drawing.revision, drawing.saved_on)}</small></span>
                    </a></li>
                }
            }).collect_view()}
        </ul>
        <p class="notes-new">
            {["excalidraw", "drawio", "bpmn"].into_iter().filter(|provider| !saved.iter().any(|item| item == provider)).map(|provider| view! {
                <a class="notes-action" href=format!("{base}/diagrams/{provider}")>
                    {format!("+ {}", provider_name(provider))}
                </a>
            }).collect_view()}
        </p>
    };
    view! {
        <aside class="lesson-notes" aria-labelledby="lesson-notes-title" data-tabs="off">
            <div class="notes-head">
                <h2 id="lesson-notes-title">{locale.text("Notes", "Anotações")}</h2>
                <a href=format!("/{}/highlights", locale.code())>{locale.text("See all", "Ver todas")}</a>
            </div>
            <div class="notes-tabs" role="tablist" aria-label=locale.text("Kind of note", "Tipo de anotação") hidden>
                {tab("highlights", locale.text("Highlights", "Destaques"), None, true)}
                {tab("note", locale.text("Note", "Nota"), Some(count(note_count)), false)}
                {tab("drawings", locale.text("Drawings", "Desenhos"), Some(count(drawing_count)), false)}
            </div>
            <section class="notes-panel" id="notes-highlights" aria-labelledby="notes-tab-highlights">
                <h3 class="notes-panel-title">{locale.text("Highlights", "Destaques")}</h3>
                {highlights}
                {bulk_cards}
            </section>
            <section class="notes-panel" id="notes-note" aria-labelledby="notes-tab-note">
                <h3 class="notes-panel-title">{locale.text("Note", "Nota")}</h3>
                {note_panel}
            </section>
            <section class="notes-panel" id="notes-drawings" aria-labelledby="notes-tab-drawings">
                <h3 class="notes-panel-title">{locale.text("Drawings", "Desenhos")}</h3>
                {drawing_panel}
            </section>
        </aside>
    }
    .into_any()
}

#[component]
pub fn LessonScreen(
    locale: Locale,
    edition: String,
    program: Link,
    title: String,
    body: String,
    sources: Vec<String>,
    revision: i32,
    study: Option<StudyTime>,
    highlights: Option<String>,
    #[prop(optional)] context: LessonContext,
) -> AnyView {
    let mut document = lesson_text::parse(&body);
    let front = document.take_front();
    let minutes = lesson_text::reading_minutes(document.words);
    let base = format!("/{}/lessons/{edition}", locale.code());
    let assets = format!("/lesson-assets/{edition}");
    let toc = document.toc.clone();
    let LessonContext {
        outline,
        note,
        drawings,
        labs,
        questions,
        completion,
        quiz,
        pending_cards,
        decks,
        deck_key,
        topic_labs,
    } = context;
    let place = outline.as_ref().and_then(Outline::place);
    let module = outline
        .as_ref()
        .zip(place)
        .and_then(|(outline, place)| outline.modules.get(place.module - 1))
        .map(module_label);
    let (previous, next) = outline
        .as_ref()
        .map(Outline::neighbours)
        .unwrap_or_default();
    let version = outline.as_ref().map(|outline| outline.version.clone());
    let practice = [
        (
            format!("{base}/assessments"),
            locale.text("Theoretical practice", "Prática teórica"),
            "?",
        ),
        (
            format!("{base}/labs"),
            locale.text("Laboratories", "Laboratórios"),
            ">_",
        ),
        (
            format!("{base}/cards/new"),
            locale.text("Create flashcard", "Criar cartão"),
            "+",
        ),
        (
            format!("{base}/cards/visual/new"),
            locale.text("Create visual flashcard", "Criar cartão visual"),
            "◧",
        ),
        (
            format!("{base}/note"),
            locale.text("Personal note", "Nota pessoal"),
            "✎",
        ),
    ];
    let sources: Vec<_> = sources
        .into_iter()
        .filter(|url| url.starts_with("https://"))
        .collect();

    let program_href = format!("/{}/programs/{}", locale.code(), program.id);
    let topbar = view! {
        <div class="lesson-topbar">
            <nav class="lesson-trail" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=program_href>{program.title}</a>
                {module.clone().map(|module| view! { <span aria-hidden="true">"›"</span><span>{module}</span> })}
                <span aria-hidden="true">"›"</span>
                <span aria-current="page">{match place {
                    Some(place) => format!("{} {}.{}", locale.text("Lesson", "Aula"), place.module, place.lesson),
                    None => locale.text("Lesson", "Aula").to_owned(),
                }}</span>
            </nav>
            <div class="lesson-tools" role="group" aria-label=locale.text("Reading options", "Opções de leitura") hidden>
                <button type="button" data-reader="size" aria-label=locale.text("Text size", "Tamanho do texto")
                    title=locale.text("Text size", "Tamanho do texto")>"Aa"</button>
                <button type="button" data-reader="focus" aria-pressed="false"
                    aria-label=locale.text("Focus mode", "Modo foco") title=locale.text("Focus mode", "Modo foco")>
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d=ICON_FOCUS></path></svg>
                </button>
            </div>
        </div>
    }
    .into_any();

    let eyebrow = place.zip(module.clone()).map(|(place, module)| {
        format!(
            "{} {} · {} · {} {} {} {}",
            locale.text("Module", "Módulo"),
            place.module,
            module,
            locale.text("Lesson", "Aula"),
            place.lesson,
            locale.text("of", "de"),
            place.lessons
        )
    });
    let objectives = (!front.objectives.is_empty()).then(|| {
        view! {
            <section class="lesson-objectives" aria-labelledby="lesson-objectives-title">
                <h2 id="lesson-objectives-title">{lesson_text::objectives_label(locale)}</h2>
                <ul>{front.objectives.into_iter().map(|item| view! {
                    <li><svg viewBox="0 0 24 24" aria-hidden="true"><path d=ICON_CHECK></path></svg>
                        <span>{lesson_text::render_inline(item)}</span></li>
                }).collect_view()}</ul>
            </section>
        }
    });
    let hero = view! {
        <header class="lesson-hero">
            {eyebrow.map(|eyebrow| view! { <p class="lesson-eyebrow">{eyebrow}</p> })}
            <h1>{title}</h1>
            {front.lead.map(|lead| view! { <p class="lesson-lead">{lesson_text::render_inline(lead)}</p> })}
            <ul class="lesson-meta">
                <li>{format!("{minutes} {}", locale.text("min read", "min de leitura"))}</li>
                {(labs > 0).then(|| view! { <li>{count_label(locale, labs, ("lab", "lab"), ("labs", "labs"))}</li> })}
                {(questions > 0).then(|| view! { <li>{count_label(locale, questions,
                    ("question", "questão"), ("questions", "questões"))}</li> })}
                <li>{format!("{} {revision}", locale.text("Revision", "Revisão"))}</li>
                {version.map(|version| view! { <li>{format!("{} {version}", locale.text("Curriculum", "Currículo"))}</li> })}
            </ul>
            {study.map(|study| {
                let lesson_label = locale.text("on this lesson", "nesta aula");
                let topic_label = locale.text("on this topic", "neste tema");
                let today_label = locale.text("today", "hoje");
                view! {
                    <p id="study-timer" class="study-timer" data-edition=edition.clone()
                        data-csrf=study.csrf data-lesson=study.lesson_seconds.to_string()
                        data-topic=study.topic_seconds.to_string() data-today=study.today_seconds.to_string()
                        data-label-lesson=lesson_label data-label-topic=topic_label data-label-today=today_label
                        role="timer" aria-live="off">
                        <b data-part="lesson">{study_duration(study.lesson_seconds)}</b>" "{lesson_label}
                        <i aria-hidden="true">" · "</i>
                        <b data-part="topic">{study_duration(study.topic_seconds)}</b>" "{topic_label}
                        <i aria-hidden="true">" · "</i>
                        <b data-part="today">{study_duration(study.today_seconds)}</b>" "{today_label}
                    </p>
                }
            })}
            {objectives}
        </header>
    }
    .into_any();

    // Without an outline, the sections stay listed above the text.
    let contents = (outline.is_none() && toc.len() >= 2).then(|| {
        view! {
            <nav class="lesson-toc" aria-labelledby="lesson-toc-title">
                <details open>
                    <summary id="lesson-toc-title">{locale.text("On this page", "Nesta aula")}</summary>
                    <ol>{toc.iter().map(|(id, text)| view! {
                        <li><a href=format!("#{id}")>{text.clone()}</a></li>
                    }).collect_view()}</ol>
                </details>
            </nav>
        }
        .into_any()
    });
    // Right after the lesson: questions on its topic, then the laboratory of
    // the same topic, opened with one click.
    let next_step = (questions > 0 || labs > 0).then(|| {
        let question_option = (questions > 0).then(|| view! {
            <a class="lesson-next-option" href=format!("{base}/assessments")>
                <span class="lesson-next-kind">{locale.text("Questions", "Questões")}</span>
                <b>{count_label(locale, questions, ("question on this lesson", "questão desta aula"),
                    ("questions on this lesson", "questões desta aula"))}</b>
                <small>{locale.text("Answer now, with the key and the explanation after each one.",
                    "Responda agora, com gabarito e explicação depois de cada uma.")}</small>
                <span class="lesson-next-action">{locale.text("Answer the questions", "Responder as questões")}</span>
            </a>
        });
        let lab_options = if topic_labs.is_empty() {
            (labs > 0).then(|| view! {
                <a class="lesson-next-option" data-kind="lab" href=format!("{base}/labs")>
                    <span class="lesson-next-kind">{locale.text("Lab on this topic", "Lab deste tema")}</span>
                    <b>{count_label(locale, labs, ("laboratory", "laboratório"), ("laboratories", "laboratórios"))}</b>
                    <span class="lesson-next-action">{locale.text("Open the labs", "Abrir os labs")}</span>
                </a>
            }.into_any())
        } else {
            Some(topic_labs.into_iter().map(|lab| view! {
                <form class="lesson-next-option" data-kind="lab" method="post" action=format!("{base}/labs")>
                    <input type="hidden" name="scenario" value=lab.scenario/>
                    <input type="hidden" name="request" value=lab.request/>
                    <input type="hidden" name="csrf" value=lab.csrf/>
                    <span class="lesson-next-kind">{locale.text("Lab on this topic · automatic grading", "Lab deste tema · correção automática")}</span>
                    <b>{lab.title}</b>
                    <small>{locale.text("Opens an environment with only this lesson's case.",
                        "Abre um ambiente só com o caso desta aula.")}</small>
                    <button type="submit" class="lesson-next-action">
                        <svg viewBox="0 0 24 24" aria-hidden="true"><path d=ICON_LAB></path></svg>
                        {locale.text("Open the environment", "Abrir o ambiente")}</button>
                </form>
            }).collect_view().into_any())
        };
        view! {
            <section class="lesson-next" id="lesson-next" aria-labelledby="lesson-next-title">
                <p class="lesson-next-eyebrow">{locale.text("Next step", "Próximo passo")}</p>
                <h2 id="lesson-next-title">{locale.text("Practise what you just studied", "Pratique agora o que estudou")}</h2>
                <div class="lesson-next-options">{question_option}{lab_options}</div>
            </section>
        }
        .into_any()
    });
    let practice = view! {
        <section class="lesson-practice" aria-labelledby="lesson-practice-title">
            <h2 id="lesson-practice-title">{locale.text("Practice this lesson", "Pratique esta aula")}</h2>
            <ul>{practice.into_iter().map(|(href, label, glyph)| view! {
                <li><a href=href><span aria-hidden="true">{glyph}</span>{label}</a></li>
            }).collect_view()}</ul>
        </section>
    }
    .into_any();
    let reading = (!sources.is_empty()).then(|| {
        view! {
            <section class="lesson-sources" aria-labelledby="lesson-sources-title">
                <h2 id="lesson-sources-title">{locale.text("Further reading", "Leituras complementares")}</h2>
                <ol>{sources.into_iter().map(|url| {
                    let (host, label) = source_label(&url);
                    view! { <li><a class="external" href=url target="_blank" rel="noopener noreferrer">
                        <span>{label}</span><small>{host}</small>
                    </a></li> }
                }).collect_view()}</ol>
            </section>
        }
        .into_any()
    });
    let completion = completion.map(|completion| {
        let done = completion.completed_on.is_some();
        view! {
            <section class="lesson-completion" id="lesson-completion" aria-labelledby="lesson-completion-title" class:done=done>
                <div>
                    <h2 id="lesson-completion-title">{if done {
                        locale.text("Lesson completed", "Aula concluída")
                    } else {
                        locale.text("Finished this lesson?", "Terminou esta aula?")
                    }}</h2>
                    <p>{match &completion.completed_on {
                        Some(date) => format!("{} {date}.", locale.text("Marked as completed on", "Marcada como concluída em")),
                        None => locale.text(
                            "Mark it as completed to track your progress in the course. You can undo it.",
                            "Marque como concluída para acompanhar seu progresso no curso. Dá para desfazer.").to_owned(),
                    }}</p>
                </div>
                <form method="post" action=format!("{base}/completion")>
                    <input type="hidden" name="completed" value=if done { "false" } else { "true" }/>
                    <input type="hidden" name="csrf" value=completion.csrf/>
                    <button type="submit" class:secondary=done>{if done {
                        locale.text("Undo completion", "Desfazer conclusão")
                    } else {
                        locale.text("Mark as completed", "Marcar como concluída")
                    }}</button>
                </form>
            </section>
        }
        .into_any()
    });
    let quiz = (!quiz.is_empty()).then(|| quiz_view(locale, &base, quiz));
    let decks = (!decks.is_empty()).then(|| decks_view(locale, &base, decks, deck_key));
    let lesson_base = format!("/{}/lessons", locale.code());
    let neighbour = |item: Option<(String, OutlineLesson)>, rel: &'static str| {
        item.map(|(number, item)| {
            let label = if rel == "prev" {
                locale.text("← Previous", "← Anterior")
            } else {
                locale.text("Next →", "Próxima →")
            };
            view! {
                <a class=format!("lesson-{rel}") rel=rel href=format!("{lesson_base}/{}", item.edition)>
                    <span>{label}</span><b>{format!("{number} {}", item.title)}</b>
                </a>
            }
        })
    };
    let pager = (previous.is_some() || next.is_some()).then(|| {
        view! {
            <nav class="lesson-pager" aria-label=locale.text("Lessons", "Aulas")>
                {neighbour(previous, "prev")}
                {neighbour(next, "next")}
            </nav>
        }
        .into_any()
    });
    let figures = place.map_or_else(String::new, |place| {
        format!("{}.{}.", place.module, place.lesson)
    });
    let copy = lesson_text::render_blocks(
        document.blocks,
        &lesson_text::Render::new(locale, &assets, &figures),
    );
    let bulk_cards = highlights
        .clone()
        .filter(|_| pending_cards > 0)
        .map(|csrf| (csrf, pending_cards));
    let (marking, overlays) = match highlights {
        Some(csrf) => {
            let (rail, overlays) =
                crate::highlights_page::lesson_tools(locale, edition.clone(), csrf);
            (Some(rail), Some(overlays))
        }
        None => (None, None),
    };
    let notes = marking
        .is_some()
        .then(|| notes_view(locale, &base, marking, bulk_cards, note, drawings));
    let has_outline = outline.is_some();
    let has_notes = notes.is_some();
    let outline = outline.map(|outline| outline_view(locale, outline, toc));
    view! {
        <div class="reading-progress" aria-hidden="true"></div>
        <div class="lesson-layout" class:without-outline=!has_outline class:without-notes=!has_notes
            data-focus="off">
            <div class="lesson-main">
                {topbar}
                <article class="lesson-page" data-edition=edition>
                    {hero}
                    {contents}
                    <div class="lesson-copy">{copy}</div>
                    {reading}
                    {quiz}
                    {decks}
                    {completion}
                    {next_step.unwrap_or_else(|| view! { <div id="lesson-next"></div> }.into_any())}
                    {practice}
                    {pager}
                </article>
            </div>
            {notes}
            {outline}
            {overlays}
        </div>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn lesson(edition: &str, lesson: &str, title: &str, seconds: i64) -> OutlineLesson {
        OutlineLesson {
            edition: edition.into(),
            lesson: lesson.into(),
            title: title.into(),
            seconds,
            completed: lesson == "rbac",
        }
    }

    fn outline() -> Outline {
        Outline {
            program: "program-uuid".into(),
            program_name: "CKA".into(),
            version: "1.37".into(),
            lesson: "dns".into(),
            modules: vec![
                OutlineModule {
                    id: "cluster-architecture".into(),
                    position: 1,
                    title: None,
                    weight: Some(25.0),
                    lessons: vec![lesson("e-1", "rbac", "RBAC", 600)],
                },
                OutlineModule {
                    id: "services".into(),
                    position: 3,
                    title: Some("Services and networking".into()),
                    weight: Some(20.0),
                    lessons: vec![
                        lesson("e-2", "services", "Services", 30),
                        lesson("e-3", "dns", "DNS", 90),
                        lesson("e-4", "ingress", "Ingress", 0),
                    ],
                },
            ],
        }
    }

    #[test]
    fn outline_numbers_lessons_and_finds_neighbours() {
        let outline = outline();
        assert_eq!(
            outline.place(),
            Some(Place {
                module: 2,
                lesson: 2,
                lessons: 3
            })
        );
        let (previous, next) = outline.neighbours();
        assert_eq!(
            previous.map(|(number, item)| (number, item.title)),
            Some(("2.1".into(), "Services".into()))
        );
        assert_eq!(
            next.map(|(number, item)| (number, item.title)),
            Some(("2.3".into(), "Ingress".into()))
        );
        assert_eq!(outline.started(), (2, 4));
        assert_eq!(module_label(&outline.modules[0]), "Cluster architecture");
        assert_eq!(module_label(&outline.modules[1]), "Services and networking");
        let first = Outline {
            lesson: "rbac".into(),
            ..outline
        };
        assert_eq!(first.neighbours().0, None);
    }

    #[test]
    fn a_finished_lesson_opens_the_lab_of_its_topic() {
        let context = LessonContext {
            labs: 1,
            questions: 4,
            topic_labs: vec![TopicLab {
                scenario: "scenario-1".into(),
                request: "request-1".into(),
                csrf: "launch-seal".into(),
                title: "Deny egress by default but keep DNS".into(),
            }],
            ..Default::default()
        };
        let html = view! {
            <LessonScreen locale=Locale::Portuguese edition="edition-uuid".into()
                program=Link { id: "program-uuid".into(), title: "CKS".into() }
                title="NetworkPolicy".into() revision=1 study=None highlights=None context
                body="Texto.".into() sources=vec![]/>
        }
        .to_html();
        assert!(
            html.contains("Pratique agora o que estudou") && html.contains("4 questões desta aula")
        );
        assert!(html.contains("action=\"/pt-BR/lessons/edition-uuid/labs\""));
        assert!(
            html.contains("name=\"scenario\" value=\"scenario-1\"")
                && html.contains("name=\"csrf\" value=\"launch-seal\"")
        );
        assert!(
            html.contains("Deny egress by default but keep DNS")
                && html.contains("Abrir o ambiente")
        );
        assert!(
            !html.contains("Abrir os labs"),
            "a launchable lab replaces the list link"
        );
    }

    #[test]
    fn lesson_page_has_outline_header_notes_and_practice() {
        let context = LessonContext {
            outline: Some(outline()),
            note: Some(NoteSummary {
                excerpt: "My words".into(),
                revision: 3,
            }),
            drawings: vec![DrawingSummary {
                provider: "drawio".into(),
                revision: 2,
                saved_on: "2026-12-01".into(),
            }],
            labs: 2,
            questions: 6,
            completion: Some(Completion {
                completed_on: None,
                csrf: "done-seal".into(),
            }),
            quiz: vec![],
            pending_cards: 2,
            decks: vec![
                LessonDeck {
                    deck: "dns".into(),
                    title: "DNS".into(),
                    revision: 1,
                    cards: 3,
                    added: 0,
                },
                LessonDeck {
                    deck: "rbac".into(),
                    title: "RBAC".into(),
                    revision: 1,
                    cards: 2,
                    added: 2,
                },
            ],
            deck_key: "deck-seal".into(),
            topic_labs: vec![],
        };
        let html = view! {
            <LessonScreen locale=Locale::English edition="edition-uuid".into()
                program=Link { id: "program-uuid".into(), title: "CKA".into() }
                title="DNS".into() revision=2
                study=Some(StudyTime { lesson_seconds: 3900, topic_seconds: 7260, today_seconds: 45, csrf: "seal".into() })
                highlights=Some("hl-seal".into())
                context
                body="Every Service gets a name.\n\n> [!OBJECTIVES]\n> - Trace a query\n\n## First\n\nText with [docs](https://kubernetes.io/docs/).\n\n![Path](asset:dns.svg \"Query path\")\n\n## Second\n\nMore.".into()
                sources=vec!["https://www.rfc-editor.org/rfc/rfc1034".into(), "http://insecure.example".into()]/>
        }
        .to_html();
        // Header: eyebrow, lead, counts and objectives.
        assert!(html.contains("Module 2 · Services and networking · Lesson 2 of 3"));
        assert!(html.contains("class=\"lesson-lead\">Every Service gets a name."));
        assert!(html.contains("2 labs"));
        assert!(html.contains("6 questions"));
        assert!(html.contains("Curriculum 1.37"));
        assert!(html.contains("By the end you will be able to"));
        assert!(html.contains("Trace a query"));
        assert!(html.contains(">Lesson 2.2</span>"));
        // Outline: numbering, current lesson with its sections, started state.
        assert!(html.contains("2. Services and networking"));
        assert!(html.contains("href=\"/en-US/lessons/e-3\" aria-current=\"page\""));
        assert!(html.contains("href=\"#first\"><span>01</span>First"));
        assert!(html.contains("1 of 4 completed · 2 started"));
        assert!(html.contains("data-state=\"completed\""));
        assert!(html.contains("action=\"/en-US/lessons/edition-uuid/completion\""));
        assert!(html.contains("name=\"completed\" value=\"true\""));
        assert!(html.contains("Mark as completed"));
        assert!(!html.contains("class=\"lesson-toc\""));
        // Pager.
        assert!(html.contains("rel=\"prev\" href=\"/en-US/lessons/e-2\""));
        assert!(html.contains("2.3 Ingress"));
        // Text, figures, sources and practice.
        assert!(html.contains("src=\"/lesson-assets/edition-uuid/dns.svg\""));
        assert!(html.contains("target=\"_blank\" rel=\"noopener noreferrer\""));
        assert!(html.contains("rfc-editor.org"));
        assert!(!html.contains("insecure.example"));
        assert!(html.contains("href=\"/en-US/lessons/edition-uuid/labs\""));
        assert!(html.contains("Open the labs"));
        assert!(
            html.contains("Practise what you just studied")
                && html.contains("6 questions on this lesson")
        );
        assert!(html.contains("href=\"/en-US/lessons/edition-uuid/assessments\""));
        // Study timer.
        assert!(html.contains("id=\"study-timer\""));
        assert!(html.contains("data-csrf=\"seal\""));
        assert!(html.contains("1 h 05 min"));
        assert!(html.contains("2 h 01 min"));
        assert!(html.contains("45 s"));
        // Notes column: highlights, the note and drawings.
        assert!(html.contains("id=\"lesson-highlights\""));
        assert!(html.contains("data-csrf=\"hl-seal\""));
        assert!(html.contains("data-highlight-count"));
        assert!(html.contains("id=\"hl-toolbar\""));
        assert_eq!(html.matches("class=\"hl-swatch-button\"").count(), 8);
        assert!(html.contains("My words"));
        assert!(html.contains("Revision 2 · 2026-12-01"));
        assert!(html.contains("href=\"/en-US/lessons/edition-uuid/diagrams/excalidraw\""));
        assert_eq!(html.matches("role=\"tab\"").count(), 3);
        assert!(html.contains("action=\"/en-US/lessons/edition-uuid/highlight-cards\""));
        assert!(html.contains("Make flashcards from highlights (2)"));
        assert!(html.contains("action=\"/en-US/lessons/edition-uuid/decks/dns\""));
        assert!(html.contains("Add to my reviews"));
        assert!(html.contains("In your reviews"));
        assert!(html.contains("name=\"csrf\" value=\"deck-seal\""));
    }

    #[test]
    fn questions_render_as_forms_with_results() {
        use learning_domain::assessment::{
            SingleChoiceFeedback, SingleChoiceOption, SingleChoiceOutcome, SingleChoicePrompt,
            SingleChoiceResult,
        };
        let prompt = SingleChoicePrompt {
            id: "qa-1".into(),
            stem: "Which object grants permissions?".into(),
            options: vec![
                SingleChoiceOption {
                    id: "a".into(),
                    text: "Role".into(),
                },
                SingleChoiceOption {
                    id: "b".into(),
                    text: "Pod".into(),
                },
            ],
        };
        let quiz = vec![
            LessonQuestion {
                item: "qa-1".into(),
                revision: 2,
                prompt: prompt.clone(),
                request: "req-1".into(),
                csrf: "q-seal".into(),
                result: Some(SingleChoiceResult {
                    policy: "single-choice-exact/1".into(),
                    prompt_id: "qa-1".into(),
                    selected_option_id: "b".into(),
                    correct_option_id: "a".into(),
                    score: 0,
                    maximum: 1,
                    feedback: SingleChoiceFeedback {
                        outcome: SingleChoiceOutcome::Incorrect,
                        message: "A Role declares permissions.".into(),
                    },
                }),
            },
            LessonQuestion {
                item: "qa-2".into(),
                revision: 1,
                prompt,
                request: "req-2".into(),
                csrf: "q2".into(),
                result: None,
            },
        ];
        let html = quiz_view(Locale::Portuguese, "/pt-BR/lessons/e", quiz).to_html();
        assert!(html.contains("Verifique o que aprendeu"));
        assert!(html.contains("Questão 1 de 2"));
        assert!(html.contains("action=\"/pt-BR/lessons/e/questions\""));
        assert!(html.contains("name=\"request\" value=\"req-1\""));
        assert!(html.contains("name=\"csrf\" value=\"q-seal\""));
        assert!(html.contains("Ainda não."));
        assert!(html.contains("A Role declares permissions."));
        assert!(html.contains("data-state=\"right\""));
        assert!(html.contains("data-state=\"wrong\""));
        assert!(html.contains("Responder de novo"));
        assert_eq!(html.matches(">Responder<").count(), 1);
    }

    #[test]
    fn lesson_without_outline_keeps_its_contents_list() {
        let html = view! {
            <LessonScreen locale=Locale::Portuguese edition="e".into()
                program=Link { id: "p".into(), title: "CKS".into() }
                title="T".into() revision=1 study=None highlights=None
                body="## Um\n\nA.\n\n## Dois\n\nB.".into() sources=vec![]/>
        }
        .to_html();
        assert!(html.contains("class=\"lesson-toc\""));
        assert!(!html.contains("lesson-outline"));
        assert!(!html.contains("lesson-notes"));
        assert!(html.contains(">Aula</span>"));
    }

    #[test]
    fn note_excerpts_are_plain_and_short() {
        assert_eq!(
            note_excerpt("# Title\n\n- **bold** `code`\n\n```\nx\n```", 100),
            "Title bold code x"
        );
        assert_eq!(note_excerpt("abcdef", 3), "abc…");
    }

    #[test]
    fn study_durations_are_compact() {
        assert_eq!(study_duration(-5), "0 s");
        assert_eq!(study_duration(59), "59 s");
        assert_eq!(study_duration(720), "12 min");
        assert_eq!(study_duration(3900), "1 h 05 min");
    }

    #[test]
    fn source_labels_are_readable() {
        assert_eq!(
            source_label("https://www.rfc-editor.org/rfc/rfc8446"),
            ("rfc-editor.org".to_owned(), "RFC 8446".to_owned())
        );
        assert_eq!(
            source_label(
                "https://kubernetes.io/docs/concepts/services-networking/dns-pod-service/"
            ),
            ("kubernetes.io".to_owned(), "dns pod service".to_owned())
        );
    }
}
