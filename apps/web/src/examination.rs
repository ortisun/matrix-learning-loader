use super::Locale;
use learning_domain::assessment::SingleChoiceOption;
use learning_domain::examination::ObjectiveQualification;
pub use learning_domain::examination::{AccessProfile, ExamItemResult, ExamResult};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
pub struct Blueprint {
    pub id: String,
    pub title: String,
    pub program: String,
    pub duration_seconds: i32,
    pub item_count: i64,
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

pub use crate::practical_examination::ExamOutcome;

#[derive(Clone, Serialize, Deserialize)]
pub struct ExamIndex {
    pub blueprints: Vec<Blueprint>,
    pub practical_blueprints: Vec<crate::practical_examination::PracticalBlueprint>,
    /// The program the page is filtered to.
    #[serde(default)]
    pub program: Option<String>,
    /// Names of the programs the learner follows as tracks, offered first.
    #[serde(default)]
    pub tracked: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Question {
    pub ordinal: i32,
    pub stem: String,
    pub options: Vec<SingleChoiceOption>,
    pub selected: Option<String>,
    pub flagged: bool,
    pub revision: i32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct QuestionLink {
    pub ordinal: i32,
    pub answered: bool,
    pub flagged: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SessionView {
    pub id: String,
    pub title: String,
    pub state: String,
    pub access_profile: AccessProfile,
    pub remaining_seconds: i32,
    pub nav: Vec<QuestionLink>,
    pub question: Option<Question>,
    pub answer_csrf: String,
    pub submit_csrf: String,
    pub notice: Option<ExamNotice>,
    pub result: Option<ExamResult>,
    pub qualification: Option<ObjectiveQualification>,
    pub completion_source: Option<CompletionSource>,
    pub mistake_csrf: BTreeMap<i32, String>,
}

#[derive(Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompletionSource {
    Manual,
    Deadline,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum ExamNotice {
    Saved,
    Stale,
    Invalid,
    Expired,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum AccessNotice {
    Restricted,
    Busy,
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
fn Countdown(locale: Locale, initial_seconds: i32, running: bool) -> AnyView {
    let initial_seconds = initial_seconds.max(0);
    let _ = running;
    let label = locale.text("Advisory time remaining", "Tempo restante indicativo");
    view! {
        <div class="exam-timer" data-expired=(initial_seconds == 0).to_string()>
            <span>{label}</span>
            <time id="exam-countdown" datetime=format!("PT{initial_seconds}S")
                data-seconds=initial_seconds data-label=label
                aria-label=format!("{label}: {}", format_duration(initial_seconds))>
                {format_duration(initial_seconds)}
            </time>
            <small>{locale.text(
                "The server determines the official deadline.",
                "O servidor determina o prazo.",
            )}</small>
        </div>
    }
    .into_any()
}

/// One exam card, theory or practical, as the Simulados page shows it.
struct Card {
    practical: bool,
    id: String,
    title: String,
    program: String,
    duration_seconds: i32,
    items: Option<i64>,
    strict: bool,
    attempt: Option<String>,
    csrf: String,
    passing: Option<u8>,
    outcome: Option<ExamOutcome>,
    previous: Vec<(String, ExamOutcome)>,
    retake_csrf: Option<String>,
}

impl Card {
    fn href(&self, locale: Locale) -> Option<String> {
        Some(self.attempt_href(locale, self.attempt.as_ref()?))
    }

    fn attempt_href(&self, locale: Locale, attempt: &str) -> String {
        if self.practical {
            format!("/{}/exams/practical/{attempt}", locale.code())
        } else {
            format!("/{}/exams/{attempt}?question=1", locale.code())
        }
    }

    fn active(&self) -> bool {
        self.attempt.is_some() && !self.outcome.as_ref().is_some_and(ExamOutcome::closed)
    }
}

fn exam_minutes(seconds: i32) -> String {
    let minutes = (seconds.max(0) + 59) / 60;
    if minutes >= 120 && minutes % 60 == 0 {
        format!("{} h", minutes / 60)
    } else {
        format!("{minutes} min")
    }
}

/// `YYYY-MM-DD` as the locale writes a date.
fn exam_date(locale: Locale, date: &str) -> String {
    let date = date.split_once(' ').map_or(date, |(day, _)| day);
    match (locale, date.split('-').collect::<Vec<_>>().as_slice()) {
        (Locale::Portuguese, [year, month, day]) => format!("{day}/{month}/{year}"),
        _ => date.to_owned(),
    }
}

fn exam_start_form(locale: Locale, card: &Card, previous: Option<&str>, csrf: &str) -> AnyView {
    let code = locale.code();
    let action = if card.practical {
        format!("/{code}/exams/practical/start")
    } else {
        format!("/{code}/exams/start")
    };
    let label = match (card.practical, previous.is_some()) {
        (true, true) => locale.text("Retake practical exam", "Refazer prova prática"),
        (true, false) => locale.text("Start practical exam", "Iniciar prova prática"),
        (false, true) => locale.text("Retake exam", "Refazer simulado"),
        (false, false) => locale.text("Start exam", "Iniciar simulado"),
    };
    view! {
        <form class="exam-start-form" method="post" action=action>
            <input type="hidden" name="blueprint" value=card.id.clone()/>
            {previous.map(|id| view! { <input type="hidden" name="previous" value=id.to_owned()/> })}
            <input type="hidden" name="csrf" value=csrf.to_owned()/>
            <button class="exam-primary" type="submit">{label}</button>
        </form>
    }.into_any()
}

fn exam_card(locale: Locale, card: Card) -> AnyView {
    let done = card.outcome.as_ref().is_some_and(ExamOutcome::done);
    let active = card.active();
    let best = card
        .outcome
        .as_ref()
        .filter(|_| done)
        .and_then(ExamOutcome::percent);
    let passed = best
        .zip(card.passing)
        .map(|(best, passing)| best >= passing);
    let tag = if active {
        locale.text("In progress", "Em andamento")
    } else if card.attempt.is_some() && !done {
        locale.text("Ended without a score", "Encerrado sem nota")
    } else if done {
        locale.text("Finished", "Concluído")
    } else if card.strict {
        locale.text("Closed book", "Sem consulta")
    } else {
        locale.text("Not started", "Não iniciado")
    };
    let format = match (card.practical, card.strict) {
        (true, _) => locale.text(
            "Browser terminal · graded automatically by criterion",
            "Terminal no navegador · correção automática por critério",
        ),
        (false, true) => locale.text(
            "Single choice · closed book, everything else locked",
            "Escolha única · sem consulta, o resto bloqueado",
        ),
        (false, false) => locale.text(
            "Single choice · advisory timer, feedback per question",
            "Escolha única · cronômetro indicativo, comentário por questão",
        ),
    };
    let href = card.href(locale);
    let action = match (&href, done, active) {
        (Some(href), true, _) => view! {
            <a class="exam-primary-link" href=href.clone()>{locale.text("Review result", "Ver correção")}</a>
        }
        .into_any(),
        (Some(href), false, false) => view! {
            <a class="exam-primary-link" href=href.clone()>{locale.text("View attempt", "Ver tentativa")}</a>
        }.into_any(),
        (Some(href), false, true) => view! {
            <a class="exam-primary-link" href=href.clone()>{if card.practical {
                locale.text("Resume practical exam", "Retomar prova prática")
            } else {
                locale.text("Resume exam", "Retomar simulado")
            }}</a>
        }
        .into_any(),
        (None, ..) => exam_start_form(locale, &card, None, &card.csrf),
    };
    let retake = card
        .attempt
        .as_deref()
        .zip(card.retake_csrf.as_deref())
        .filter(|_| !card.strict && card.outcome.as_ref().is_some_and(ExamOutcome::closed))
        .map(|(previous, csrf)| exam_start_form(locale, &card, Some(previous), csrf));
    let score_label = if active {
        locale.text("Awaiting score", "Aguardando nota")
    } else if done {
        locale.text("Your score", "Sua nota")
    } else if card.attempt.is_some() {
        locale.text("No score recorded", "Nenhuma nota registrada")
    } else {
        locale.text("No attempt yet", "Sem tentativa ainda")
    };
    view! {
        <li class="exam-card" data-active=active.then_some("true")>
            <div class="exam-card-top">
                <span class="exam-badge">{card.program}</span>
                <span class="exam-tag">{tag}</span>
            </div>
            <h3>{card.title}</h3>
            <p class="exam-format">{format}</p>
            <dl class="exam-facts">
                {card.items.map(|items| view! {
                    <div><dt>{locale.text("Questions", "Questões")}</dt><dd>{items}</dd></div>
                })}
                <div><dt>{locale.text("Duration", "Duração")}</dt><dd>{exam_minutes(card.duration_seconds)}</dd></div>
                {card.passing.map(|passing| view! {
                    <div><dt>{locale.text("Passing", "Aprovação")}</dt><dd>{format!("{passing}%")}</dd></div>
                })}
            </dl>
            <div class="exam-best" data-passed=passed.map(|passed| passed.to_string())>
                <div class="meter-label">
                    <span>{score_label}</span>
                    <strong>{best.map_or_else(|| "—".to_owned(), |best| format!("{best}%"))}</strong>
                </div>
                <span class="exam-meter" aria-hidden="true">
                    <span style=format!("width:{}%", best.unwrap_or(0))></span>
                    {card.passing.map(|passing| view! { <i style=format!("left:{passing}%")></i> })}
                </span>
            </div>
            {card.strict.then(|| if card.practical {
                view! { <crate::practical_examination::ClosedBookPolicy locale/> }.into_any()
            } else {
                view! {
                    <div class="exam-policy">
                        <strong>{locale.text("Strict mode", "Modo estrito")}</strong>
                        <p>{locale.text(
                            "Lessons, notes, search and other activities are locked until you submit or time runs out.",
                            "Aulas, notas, busca e outras atividades ficam bloqueadas até a entrega ou o fim do prazo.",
                        )}</p>
                    </div>
                }.into_any()
            })}
            {action}
            {retake}
        </li>
    }
    .into_any()
}

/// One finished exam in the history table.
struct HistoryRow {
    /// UTC completion timestamp for ordering across blueprints.
    date: String,
    title: String,
    program: String,
    percent: Option<u8>,
    passing: Option<u8>,
    minutes: Option<i64>,
    href: String,
}

/// The address of the page filtered to a program.
fn exam_filter(locale: Locale, program: Option<&str>) -> String {
    match program {
        Some(program) => format!("/{}/exams?program={program}", locale.code()),
        None => format!("/{}/exams", locale.code()),
    }
}

#[component]
pub fn ExamIndexScreen(locale: Locale, index: ExamIndex) -> AnyView {
    let ExamIndex {
        blueprints,
        practical_blueprints,
        program,
        tracked,
    } = index;
    let mut programs: Vec<(String, String)> = Vec::new();
    for (key, name) in blueprints
        .iter()
        .map(|blueprint| (&blueprint.program_key, &blueprint.program))
        .chain(
            practical_blueprints
                .iter()
                .map(|blueprint| (&blueprint.program_key, &blueprint.program)),
        )
    {
        if !key.is_empty() && !programs.iter().any(|(known, _)| known == key) {
            programs.push((key.clone(), name.clone()));
        }
    }
    programs.sort_by(|a, b| a.1.cmp(&b.1));
    let program = program.filter(|key| programs.iter().any(|(known, _)| known == key));
    let keep = |key: &str| program.as_deref().is_none_or(|program| program == key);
    let theory: Vec<Card> = blueprints
        .into_iter()
        .filter(|blueprint| keep(&blueprint.program_key))
        .map(|blueprint| Card {
            practical: false,
            strict: blueprint.access_profile == AccessProfile::StrictClosedBook,
            id: blueprint.id,
            title: blueprint.title,
            program: blueprint.program,
            duration_seconds: blueprint.duration_seconds,
            items: Some(blueprint.item_count),
            attempt: blueprint.attempt_id,
            csrf: blueprint.csrf,
            passing: blueprint.passing,
            outcome: blueprint.outcome,
            previous: blueprint.previous,
            retake_csrf: blueprint.retake_csrf,
        })
        .collect();
    let practical: Vec<Card> = practical_blueprints
        .into_iter()
        .filter(|blueprint| keep(&blueprint.program_key))
        .map(|blueprint| Card {
            practical: true,
            strict: blueprint.access_profile == AccessProfile::StrictClosedBook,
            id: blueprint.id,
            title: blueprint.title,
            program: blueprint.program,
            duration_seconds: blueprint.duration_seconds,
            items: None,
            attempt: blueprint.attempt_id,
            csrf: blueprint.csrf,
            passing: blueprint.passing,
            outcome: blueprint.outcome,
            previous: blueprint.previous,
            retake_csrf: blueprint.retake_csrf,
        })
        .collect();
    let active: Vec<(String, String)> = practical
        .iter()
        .chain(&theory)
        .filter(|card| card.active())
        .filter_map(|card| Some((card.title.clone(), card.href(locale)?)))
        .collect();
    let mut history: Vec<HistoryRow> = practical
        .iter()
        .chain(&theory)
        .flat_map(|card| {
            card.attempt
                .iter()
                .zip(card.outcome.iter())
                .chain(card.previous.iter().map(|(id, outcome)| (id, outcome)))
                .filter(|(_, outcome)| outcome.done())
                .map(move |(attempt, outcome)| HistoryRow {
                    date: outcome.finished.clone().unwrap_or_default(),
                    title: card.title.clone(),
                    program: card.program.clone(),
                    percent: outcome.percent(),
                    passing: card.passing,
                    minutes: outcome.minutes,
                    href: card.attempt_href(locale, attempt),
                })
        })
        .collect();
    history.sort_by(|a, b| b.date.cmp(&a.date));
    let chip = |key: Option<String>, name: String| {
        let current = key == program;
        view! {
            <a class="chip" href=exam_filter(locale, key.as_deref()) aria-current=current.then_some("true")>{name}</a>
        }
    };
    // The learner's own programs (and the one chosen) stay in view; the
    // rest wait behind "More programs".
    let (shown, more): (Vec<_>, Vec<_>) = programs.into_iter().partition(|(key, name)| {
        tracked.contains(name) || program.as_deref() == Some(key.as_str())
    });
    let filters = std::iter::once(chip(None, locale.text("All", "Todos").to_owned()))
        .chain(shown.into_iter().map(|(key, name)| chip(Some(key), name)))
        .collect_view();
    let more = (!more.is_empty()).then(|| {
        view! {
            <details class="exam-more">
                <summary>{locale.text("More programs", "Mais programas")}</summary>
                <div>{more.into_iter().map(|(key, name)| chip(Some(key), name)).collect_view()}</div>
            </details>
        }
    });
    let practical_empty = practical.is_empty();
    let theory_empty = theory.is_empty();
    let history_empty = history.is_empty();
    view! {
        <article class="exam-sheet exam-index-page page">
            <header class="exam-heading page-heading">
                <h1>{locale.text("Mock exams", "Simulados e exames")}</h1>
                <p>{locale.text(
                    "Practical exams in a real environment graded automatically, and timed theory exams of certifications and public-service exams.",
                    "Provas práticas em ambiente real com correção automática, e simulados teóricos cronometrados de certificações e concursos.",
                )}</p>
            </header>
            {(!active.is_empty()).then(|| view! {
                <section class="exam-active" aria-label=locale.text("Active session", "Sessão ativa")>
                    {active.into_iter().map(|(title, href)| view! {
                        <div>
                            <p><span>{locale.text("Active session", "Sessão ativa")}</span><strong>{title}</strong></p>
                            <a class="button primary" href=href>{locale.text("Back to the exam", "Voltar à prova")}</a>
                        </div>
                    }).collect_view()}
                </section>
            })}
            <nav class="exam-sections" aria-label=locale.text("Kind of exam", "Tipo de avaliação")>
                <a href="#practical-blueprints">{locale.text("Practical", "Práticos")}</a>
                <a href="#available-exams">{locale.text("Theory", "Objetivos e teóricos")}</a>
                <a href="#exam-history">{locale.text("History", "Histórico")}</a>
            </nav>
            <div class="exam-filters" role="group" aria-label=locale.text("Program", "Programa")>{filters}{more}</div>
            <div class="exam-layout">
                <div class="exam-main">
                    <section id="practical-blueprints" class="exam-index practical-blueprints"
                        aria-labelledby="practical-blueprints-title">
                        <div class="exam-section-head">
                            <h2 id="practical-blueprints-title">{locale.text("Practical exams", "Provas práticas")}</h2>
                            <p>{locale.text(
                                "Time starts when your start request enters the queue, including environment preparation.",
                                "O tempo começa quando a solicitação entra na fila, incluindo a preparação do ambiente.",
                            )}</p>
                        </div>
                        {if practical_empty {
                            view! { <p class="exam-empty" role="status">{locale.text(
                                "No practical exam is available in this language.",
                                "Nenhuma prova prática está disponível neste idioma.",
                            )}</p> }.into_any()
                        } else {
                            view! { <ul class="exam-cards">{practical.into_iter().map(|card| exam_card(locale, card)).collect_view()}</ul> }.into_any()
                        }}
                    </section>
                    <section id="available-exams" class="exam-index" aria-labelledby="available-exams-title">
                        <div class="exam-section-head">
                            <h2 id="available-exams-title">{locale.text("Theory exams", "Simulados objetivos e teóricos")}</h2>
                        </div>
                        {if theory_empty {
                            view! { <p class="exam-empty" role="status">{locale.text(
                                "No practice exam is available in this language.",
                                "Nenhum simulado está disponível neste idioma.",
                            )}</p> }.into_any()
                        } else {
                            view! { <ul class="exam-cards">{theory.into_iter().map(|card| exam_card(locale, card)).collect_view()}</ul> }.into_any()
                        }}
                    </section>
                    <section id="exam-history" class="exam-history" aria-labelledby="exam-history-title">
                        <h2 id="exam-history-title">{locale.text("History", "Histórico")}</h2>
                        {if history_empty {
                            view! { <p class="exam-empty">{locale.text(
                                "Finished exams appear here with their score.",
                                "Os simulados concluídos aparecem aqui com a nota.",
                            )}</p> }.into_any()
                        } else {
                            view! {
                                <div class="table-scroll"><table>
                                    <thead><tr>
                                        <th scope="col">{locale.text("Date", "Data")}</th>
                                        <th scope="col">{locale.text("Exam", "Simulado")}</th>
                                        <th scope="col">{locale.text("Score", "Nota")}</th>
                                        <th scope="col">{locale.text("Time", "Tempo")}</th>
                                        <th scope="col">{locale.text("Result", "Resultado")}</th>
                                        <th scope="col"><span class="visually-hidden">{locale.text("Actions", "Ações")}</span></th>
                                    </tr></thead>
                                    <tbody>{history.into_iter().map(|HistoryRow { date, title, program, percent, passing, minutes, href }| {
                                        let result = match (percent, passing) {
                                            (Some(percent), Some(passing)) if percent >= passing => locale.text("Passed", "Aprovado").to_owned(),
                                            (Some(_), Some(passing)) => match locale {
                                                Locale::English => format!("Below {passing}%"),
                                                Locale::Portuguese => format!("Abaixo de {passing}%"),
                                            },
                                            _ => "—".to_owned(),
                                        };
                                        view! {
                                            <tr>
                                                <td>{exam_date(locale, &date)}</td>
                                                <th scope="row">{title}<small>{program}</small></th>
                                                <td>{percent.map_or_else(|| "—".to_owned(), |percent| format!("{percent}%"))}</td>
                                                <td>{minutes.map_or_else(|| "—".to_owned(), |minutes| format!("{minutes} min"))}</td>
                                                <td data-passed=percent.zip(passing).map(|(percent, passing)| (percent >= passing).to_string())>{result}</td>
                                                <td><a href=href>{locale.text("Review result", "Ver correção")}</a></td>
                                            </tr>
                                        }
                                    }).collect_view()}</tbody>
                                </table></div>
                            }.into_any()
                        }}
                    </section>
                </div>
                <aside class="exam-aside card" aria-labelledby="exam-how-title">
                    <h2 id="exam-how-title">{locale.text("How the practical exam works", "Como funciona o exame prático")}</h2>
                    <ol>
                        <li>{locale.text(
                            "We prepare an isolated environment: a container, or Kubernetes clusters in kind for cluster tasks.",
                            "Preparamos um ambiente isolado: um contêiner, ou clusters Kubernetes no kind para tarefas de cluster.",
                        )}</li>
                        <li>{locale.text(
                            "You solve each task in the browser terminal, with only the documentation the exam allows.",
                            "Você resolve cada tarefa no terminal do navegador, só com a documentação que a prova permite.",
                        )}</li>
                        <li>{locale.text(
                            "Scripts check the final state and give partial credit per criterion.",
                            "Scripts verificam o estado final e dão nota parcial por critério.",
                        )}</li>
                        <li>{locale.text(
                            "The result shows each criterion and turns what you missed into review cards.",
                            "O resultado mostra cada critério e transforma o que você errou em cartões de revisão.",
                        )}</li>
                    </ol>
                </aside>
            </div>
        </article>
    }
    .into_any()
}

#[component]
pub fn ExamAccessScreen(locale: Locale, reason: AccessNotice, attempt: Option<String>) -> AnyView {
    let (title, explanation) = match reason {
        AccessNotice::Restricted => (
            locale.text("Unavailable during this exam", "Indisponível durante esta prova"),
            locale.text(
                "An active strict exam limits access to other areas. Access resumes after submission or when the time ends.",
                "Uma prova em modo estrito limita o acesso a outras áreas. O acesso volta após a entrega ou o fim do prazo.",
            ),
        ),
        AccessNotice::Busy => (
            locale.text("Another activity is still running", "Outra atividade está em andamento"),
            locale.text(
                "Wait for pending activity or lab cleanup to finish, then try again. The exam timer has not started.",
                "Aguarde a conclusão da atividade ou da limpeza do laboratório e tente de novo. O cronômetro ainda não começou.",
            ),
        ),
    };
    let destination = match attempt {
        Some(id) => Some((
            format!("/{}/exams/{id}", locale.code()),
            locale.text("Return to exam", "Voltar à prova"),
        )),
        None if matches!(reason, AccessNotice::Busy) => Some((
            format!("/{}/exams", locale.code()),
            locale.text("Back to exams", "Voltar aos simulados"),
        )),
        None => None,
    };
    view! {
        <article class="exam-sheet exam-access">
            <header class="exam-heading"><h1>{title}</h1><p>{explanation}</p></header>
            {destination.map(|(href, label)| view! { <a class="exam-primary-link" href=href>{label}</a> })}
        </article>
    }
    .into_any()
}

fn notice_view(locale: Locale, notice: Option<ExamNotice>) -> Option<AnyView> {
    notice.map(|notice| {
        let (class, role, message) = match notice {
            ExamNotice::Saved => (
                "form-notice success",
                "status",
                locale.text("Answer saved.", "Resposta salva."),
            ),
            ExamNotice::Stale => (
                "form-notice error",
                "alert",
                locale.text(
                    "This question changed after the page loaded. Review it and save again.",
                    "Esta questão mudou depois que a página foi carregada. Revise-a e salve novamente.",
                ),
            ),
            ExamNotice::Invalid => (
                "form-notice error",
                "alert",
                locale.text(
                    "The answer could not be saved. Check the selection and try again.",
                    "Não foi possível salvar a resposta. Revise a seleção e tente novamente.",
                ),
            ),
            ExamNotice::Expired => (
                "form-notice error",
                "alert",
                locale.text(
                    "The official deadline has passed. Saved answers can be scored automatically, or you can finalize now.",
                    "O prazo oficial terminou. As respostas salvas podem ser pontuadas automaticamente, ou você pode finalizar agora.",
                ),
            ),
        };
        view! { <p class=class role=role>{message}</p> }.into_any()
    })
}

fn navigator_view(
    locale: Locale,
    id: &str,
    links: Vec<QuestionLink>,
    current_ordinal: Option<i32>,
) -> AnyView {
    let id = id.to_owned();
    view! {
        <nav class="exam-navigator" aria-label=locale.text("Question navigator", "Navegação de questões")>
            <ol>{links.into_iter().map(|link| {
                let class = match (link.answered, link.flagged) {
                    (true, true) => "answered flagged",
                    (true, false) => "answered",
                    (false, true) => "flagged",
                    (false, false) => "",
                };
                let label_base = format!("{} {}", locale.text("Question", "Questão"), link.ordinal);
                let label_answered = locale.text(", answered", ", respondida");
                let label_flagged = locale.text(", flagged", ", marcada");
                view! { <li><a class=class data-exam-question-link
                    aria-current=(current_ordinal == Some(link.ordinal)).then_some("step")
                    data-label-base=label_base.clone()
                    data-label-answered=label_answered
                    data-label-flagged=label_flagged
                    href=format!(
                    "/{}/exams/{id}?question={}", locale.code(), link.ordinal
                ) aria-label=format!(
                    "{label_base}{}{}",
                    if link.answered { label_answered } else { "" },
                    if link.flagged { label_flagged } else { "" },
                )>{link.ordinal}</a></li> }
            }).collect_view()}</ol>
            <div class="exam-nav-legend">
                <span class="answered">{locale.text("Answered", "Respondida")}</span>
                <span class="flagged">{locale.text("Flagged", "Marcada")}</span>
            </div>
        </nav>
    }
    .into_any()
}

fn question_view(
    locale: Locale,
    id: &str,
    question: Option<Question>,
    csrf: String,
    active: bool,
) -> AnyView {
    let Some(question) = question else {
        return view! { <p class="exam-empty">{locale.text(
            "This exam has no question at the requested position.",
            "Este simulado não tem uma questão na posição solicitada.",
        )}</p> }
        .into_any();
    };
    let action = format!("/{}/exams/{id}/answer", locale.code());
    let selected = question.selected.clone();
    let stem_before = crate::lesson_text::stem_before(&question.stem, locale);
    let choices = view! {
        {stem_before}
        <fieldset class="exam-choices" disabled=!active>
            <legend>{crate::lesson_text::stem_legend(&question.stem, locale)}</legend>
            {question.options.into_iter().map(|option| {
                let input_id = format!("exam-choice-{}-{}", question.ordinal, option.id);
                let checked = selected.as_deref() == Some(option.id.as_str());
                view! { <div>
                    <input id=input_id.clone() type="radio" name="choice" value=option.id checked=checked/>
                    <label for=input_id>{crate::lesson_text::rich_text(&option.text)}</label>
                </div> }
            }).collect_view()}
            <div class="exam-clear-choice">
                <input id="exam-choice-none" type="radio" name="choice" value="" checked=selected.is_none()/>
                <label for="exam-choice-none">{locale.text("Clear answer", "Limpar resposta")}</label>
            </div>
        </fieldset>
    }
    .into_any();

    view! {
        <section class="exam-question" aria-labelledby="exam-question-number">
            <p id="exam-question-number" class="exam-question-number">{format!(
                "{} {}", locale.text("Question", "Questão"), question.ordinal
            )}</p>
            {if active {
                view! { <form class="exam-answer-form" method="post" action=action data-exam-autosave>
                    <input type="hidden" name="ordinal" value=question.ordinal/>
                    <input type="hidden" name="revision" value=question.revision/>
                    <input type="hidden" name="csrf" value=csrf/>
                    {choices}
                    <label class="exam-flag">
                        <input type="checkbox" name="flagged" value="true" checked=question.flagged/>
                        <span>{locale.text("Flag for review", "Marcar para revisão")}</span>
                    </label>
                    <div class="exam-answer-actions">
                        <button class="exam-primary" type="submit">{locale.text("Save answer", "Salvar resposta")}</button>
                        <button class="exam-autosave-action" type="button" data-exam-autosave-retry hidden>
                            {locale.text("Retry autosave", "Tentar salvar novamente")}
                        </button>
                        <button class="exam-autosave-action" type="button" data-exam-autosave-reload hidden>
                            {locale.text("Reload question", "Recarregar questão")}
                        </button>
                    </div>
                    <p class="exam-autosave-status" role="status" aria-live="polite" aria-atomic="true" hidden
                        data-exam-autosave-status data-state="idle"
                        data-saving=locale.text("Saving answer…", "Salvando resposta…")
                        data-saved=locale.text("Answer saved automatically.", "Resposta salva automaticamente.")
                        data-retry=locale.text(
                            "Automatic save failed. Your answer is still here.",
                            "Não foi possível salvar automaticamente. Sua resposta continua aqui.",
                        )
                        data-conflict=locale.text(
                            "This question changed elsewhere. Reload to review the latest answer.",
                            "Esta questão foi alterada em outro lugar. Recarregue para revisar a resposta mais recente.",
                        )
                        data-closed=locale.text(
                            "This attempt is closed. Reload to view the saved answers.",
                            "A tentativa foi encerrada. Recarregue para consultar as respostas salvas.",
                        )></p>
                </form> }.into_any()
            } else {
                view! { <div class="exam-readonly">{choices}<p>{locale.text(
                    "The deadline is closed; this saved selection is read-only.",
                    "O prazo terminou; esta seleção salva é somente leitura.",
                )}</p></div> }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn result_view(
    locale: Locale,
    id: &str,
    result: Option<ExamResult>,
    qualification: Option<ObjectiveQualification>,
    completion_source: Option<CompletionSource>,
    mut mistake_csrf: BTreeMap<i32, String>,
) -> AnyView {
    let Some(result) = result else {
        return view! { <p class="exam-empty">{locale.text(
            "The submitted result is not available.",
            "O resultado enviado não está disponível.",
        )}</p> }
        .into_any();
    };
    let completion = completion_source.map(|source| {
        let (code, message) = match source {
            CompletionSource::Manual => (
                "manual",
                locale.text("Finalized by you.", "Finalizado por você."),
            ),
            CompletionSource::Deadline => (
                "deadline",
                locale.text(
                    "Scored automatically after the deadline.",
                    "Pontuado automaticamente após o prazo.",
                ),
            ),
        };
        view! { <p class="exam-completion-source" data-completion-source=code>{message}</p> }
    });
    let id = id.to_owned();
    let summary = score_summary(locale, &result, qualification);
    let objective_scale = qualification.is_some();
    view! {
        <section class="exam-result" aria-labelledby="exam-result-title">
            <div class="exam-score-summary">
                {summary}
                {completion}
            </div>
            <h2 id="exam-result-title">{locale.text("Answer review", "Revisão das respostas")}</h2>
            <ol>{result.items.into_iter().map(|item| {
                let capture_csrf = (item.earned == 0 && item.selected.is_some())
                    .then(|| mistake_csrf.remove(&item.ordinal))
                    .flatten();
                let capture_action = format!(
                    "/{}/mistakes/exam/{}/{}",
                    locale.code(), id, item.ordinal
                );
                let outcome = if objective_scale {
                    let label = match (item.earned, item.selected.is_some()) {
                        (1, _) => locale.text("Correct", "Correta"),
                        (_, true) => locale.text("Incorrect", "Incorreta"),
                        (_, false) => locale.text("Unanswered", "Em branco"),
                    };
                    label.to_owned()
                } else {
                    format!("{}: {}", locale.text("Points", "Pontos"), item.earned)
                };
                view! { <li>
                    <div class="exam-result-heading">
                        <h3>{format!("{} {}", locale.text("Question", "Questão"), item.ordinal)}</h3>
                        <strong>{outcome}</strong>
                    </div>
                    {if crate::lesson_text::stem_has_blocks(&item.stem) {
                        crate::lesson_text::stem_blocks(&item.stem, locale)
                    } else {
                        view! { <p class="exam-result-stem">{crate::lesson_text::rich_text(&item.stem)}</p> }.into_any()
                    }}
                    <dl>
                        <div><dt>{locale.text("Your answer", "Sua resposta")}</dt><dd>{item.selected.unwrap_or_else(|| locale.text("No answer", "Sem resposta").to_owned())}</dd></div>
                        <div><dt>{locale.text("Correct answer", "Resposta correta")}</dt><dd>{item.correct}</dd></div>
                    </dl>
                    {item.feedback.map(|feedback| view! { <p class="exam-feedback">{crate::lesson_text::rich_text(&feedback)}</p> })}
                    {capture_csrf.map(|csrf| view! {
                        <form class="mistake-capture" method="post" action=capture_action>
                            <input type="hidden" name="csrf" value=csrf/>
                            <button type="submit">{locale.text(
                                "Save to error notebook",
                                "Salvar no caderno de erros",
                            )}</button>
                        </form>
                    })}
                </li> }
            }).collect_view()}</ol>
        </section>
    }
    .into_any()
}

fn score_summary(
    locale: Locale,
    result: &ExamResult,
    qualification: Option<ObjectiveQualification>,
) -> AnyView {
    let correct = result.score;
    let maximum = result.maximum;
    let Some(qualification) = qualification else {
        return view! {
            <div><p>{locale.text("Final score", "Pontuação final")}</p>
                <strong>{correct}<span>{format!("/{maximum}")}</span></strong></div>
        }
        .into_any();
    };

    let points = objective_points(locale, qualification.points_hundredths);
    let minimum = objective_points(locale, qualification.minimum_hundredths);
    let correct_summary = match locale {
        Locale::English => format!("{correct} correct out of {maximum}"),
        Locale::Portuguese => format!("{correct} de {maximum} acertos"),
    };
    let outcome = if qualification.qualifies {
        locale.text(
            "Objective minimum reached",
            "Mínimo da etapa objetiva atingido",
        )
    } else {
        locale.text(
            "Below the objective minimum",
            "Abaixo do mínimo da etapa objetiva",
        )
    };
    let rule = match locale {
        Locale::English => format!("Minimum for this rehearsal is {minimum} out of 100."),
        Locale::Portuguese => format!("O mínimo neste simulado é {minimum} de 100."),
    };
    view! {
        <div>
            <p>{locale.text("Objective score", "Pontuação objetiva")}</p>
            <strong>{points}<span>"/100"</span></strong>
            <p class="exam-raw-credit">{correct_summary}</p>
        </div>
        <aside class="exam-qualification" data-objective-qualified=qualification.qualifies.to_string()>
            <h2>{outcome}</h2>
            <p>{rule}</p>
        </aside>
    }.into_any()
}

fn objective_points(locale: Locale, hundredths: u16) -> String {
    let integer = hundredths / 100;
    let fraction = hundredths % 100;
    if fraction == 0 {
        integer.to_string()
    } else {
        let separator = locale.text(".", ",");
        format!("{integer}{separator}{fraction:02}")
    }
}

#[component]
pub fn ExamSessionScreen(locale: Locale, session: SessionView) -> AnyView {
    let SessionView {
        id,
        title,
        state,
        access_profile,
        remaining_seconds,
        nav,
        question,
        answer_csrf,
        submit_csrf,
        notice,
        result,
        qualification,
        completion_source,
        mistake_csrf,
    } = session;
    let active = state == "active";
    let submitted = state == "submitted";
    let expired = state == "expired";
    let current_ordinal = question.as_ref().map(|question| question.ordinal);
    let navigator = (!submitted).then(|| navigator_view(locale, &id, nav, current_ordinal));
    let content = if submitted {
        result_view(
            locale,
            &id,
            result,
            qualification,
            completion_source,
            mistake_csrf,
        )
    } else {
        question_view(locale, &id, question, answer_csrf, active)
    };
    let submit_action = format!("/{}/exams/{id}/submit", locale.code());

    view! {
        <article class="exam-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/exams", locale.code())>{locale.text("Practice exams", "Simulados")}</a>
                <span aria-hidden="true">"/"</span><span>{title.clone()}</span>
            </nav>
            <header class="exam-session-heading">
                <div><p class="exam-eyebrow">{match access_profile {
                    AccessProfile::TimedPractice => locale.text("Timed practice", "Prática cronometrada"),
                    AccessProfile::StrictClosedBook => locale.text("Strict mode", "Modo estrito"),
                }}</p><h1>{title}</h1></div>
                {(!submitted).then(|| view! {
                    <Countdown locale initial_seconds=remaining_seconds running=active/>
                })}
            </header>
            {notice_view(locale, notice)}
            {navigator}
            <div class="exam-session-layout" class:submitted=submitted>
                {content}
                {(!submitted).then(|| view! {
                    <aside class="exam-submit-panel">
                        <h2>{if expired { locale.text("Waiting for automatic scoring", "Aguardando pontuação automática") }
                            else { locale.text("Finish when ready", "Finalize quando estiver pronto") }}</h2>
                        <p role=expired.then_some("status") data-exam-finish-hint=active.then_some("")
                            data-autosave-hint=active.then_some(locale.text(
                                "Answer changes save automatically. Scoring uses the answers accepted before the deadline.",
                                "Alterações são salvas automaticamente. A correção usa as respostas aceitas antes do prazo.",
                            ))>{if expired {
                            locale.text(
                                "The deadline has passed. Saved answers are waiting for automatic scoring. You can also finalize them now.",
                                "O prazo terminou. As respostas salvas aguardam pontuação automática. Você também pode finalizá-las agora.",
                            )
                        } else {
                            locale.text(
                                "Save your answer before moving to another question or finishing the exam.",
                                "Salve a resposta antes de mudar de questão ou finalizar o simulado.",
                            )
                        }}</p>
                        {expired.then(|| view! {
                            <a href=format!("/{}/exams/{id}", locale.code())>
                                {locale.text("Check for result", "Verificar resultado")}
                            </a>
                        })}
                        <form method="post" action=submit_action data-exam-finish-form>
                            <input type="hidden" name="csrf" value=submit_csrf/>
                            <button class="exam-primary" type="submit">{locale.text("Finish exam", "Finalizar simulado")}</button>
                        </form>
                    </aside>
                })}
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn question() -> Question {
        Question {
            ordinal: 2,
            stem: "Which statement is exact?".into(),
            options: vec![
                SingleChoiceOption {
                    id: "a".into(),
                    text: "First".into(),
                },
                SingleChoiceOption {
                    id: "b".into(),
                    text: "Second".into(),
                },
            ],
            selected: Some("b".into()),
            flagged: true,
            revision: 4,
        }
    }

    #[test]
    fn index_offers_native_start_and_stable_resume_routes() {
        let html = view! { <ExamIndexScreen locale=Locale::Portuguese index=ExamIndex { blueprints: vec![
            Blueprint { id: "new".into(), title: "Novo".into(), program: "CKS".into(), duration_seconds: 3600,
                item_count: 20, access_profile: AccessProfile::StrictClosedBook, attempt_id: None, csrf: "csrf-token".into(),
                program_key: "cks".into(), passing: Some(67), previous: vec![], retake_csrf: None, outcome: None },
            Blueprint { id: "resume".into(), title: "Em andamento".into(), program: "CKS".into(), duration_seconds: 1800,
                item_count: 10, access_profile: AccessProfile::TimedPractice, attempt_id: Some("attempt-uuid".into()), csrf: "unused".into(),
                program_key: "cks".into(), passing: Some(67),
                previous: vec![("older".into(),ExamOutcome { state: "submitted".into(), score: Some(9.0), maximum: Some(10.0), ..ExamOutcome::default() })], retake_csrf: None, outcome: Some(ExamOutcome { state: "active".into(), ..ExamOutcome::default() }) },
            Blueprint { id: "done".into(), title: "Revisão".into(), program: "CKA".into(), duration_seconds: 1800,
                item_count: 10, access_profile: AccessProfile::TimedPractice, attempt_id: Some("done-attempt".into()), csrf: "unused".into(),
                program_key: "cka".into(), passing: Some(66),
                previous: vec![], retake_csrf: Some("retake-csrf".into()), outcome: Some(ExamOutcome { state: "submitted".into(), score: Some(7.0), maximum: Some(10.0),
                    finished: Some("2026-11-29".into()), minutes: Some(38) }) },
        ], practical_blueprints: vec![crate::practical_examination::PracticalBlueprint {
            id: "practical-new".into(), title: "Resposta a incidentes".into(), program: "CKS".into(),
            duration_seconds: 2700, access_profile: AccessProfile::StrictClosedBook,
            attempt_id: None, csrf: "practical-csrf".into(),
            program_key: "cks".into(), passing: Some(67), previous: vec![], retake_csrf: None, outcome: None,
        }, crate::practical_examination::PracticalBlueprint {
            id: "practical-resume".into(), title: "Recuperação".into(), program: "CKS".into(),
            duration_seconds: 1800, access_profile: AccessProfile::TimedPractice,
            attempt_id: Some("practical-attempt".into()), csrf: "unused".into(),
            program_key: "cks".into(), passing: Some(67),
            previous: vec![], retake_csrf: None, outcome: Some(ExamOutcome { state: "ready".into(), ..ExamOutcome::default() }),
        }], program: None, tracked: vec!["CKS".into()] }/> }.to_html();
        assert!(html.contains("action=\"/pt-BR/exams/start\""));
        assert!(html.contains("name=\"blueprint\" value=\"new\""));
        assert!(html.contains("name=\"csrf\" value=\"csrf-token\""));
        assert!(html.contains("href=\"/pt-BR/exams/attempt-uuid?question=1\""));
        assert!(html.contains("Iniciar simulado"));
        assert_eq!(html.matches("Refazer simulado").count(), 1);
        assert!(html.contains("name=\"previous\" value=\"done-attempt\""));
        assert!(html.contains("Retomar simulado"));
        assert_eq!(html.matches("Modo estrito").count(), 2);
        assert_eq!(html.matches("Sem consulta").count(), 2);
        assert!(html.contains("Somente esta prova e o terminal dela ficam disponíveis"));
        assert!(html.contains("id=\"practical-blueprints\""));
        assert!(html.contains("action=\"/pt-BR/exams/practical/start\""));
        assert!(html.contains("name=\"blueprint\" value=\"practical-new\""));
        assert!(html.contains("name=\"csrf\" value=\"practical-csrf\""));
        assert!(html.contains("href=\"/pt-BR/exams/practical/practical-attempt\""));
        assert!(html.contains("Iniciar prova prática"));
        assert!(html.contains("Retomar prova prática"));
        assert!(html.contains("/pt-BR/exams/older?question=1") && html.contains("<td>90%</td>"));
        assert!(html.contains("name=\"csrf\" value=\"retake-csrf\""));
        assert_eq!(html.matches("Voltar à prova").count(), 2);
        assert!(html.contains("<td>29/11/2026</td>") && html.contains("<td>70%</td>"));
        assert!(html.contains("Aprovado") && html.contains("38 min"));
        assert!(html.contains("href=\"/pt-BR/exams/done-attempt?question=1\">Ver correção"));
        assert!(html.contains("href=\"/pt-BR/exams?program=cka\""));
        let more = html
            .find("Mais programas")
            .expect("untracked programs wait behind a disclosure");
        assert!(
            html.find("program=cks").unwrap() < more && html.find("program=cka").unwrap() > more
        );
        let filtered = view! { <ExamIndexScreen locale=Locale::Portuguese index=ExamIndex {
            blueprints: vec![Blueprint { id: "done".into(), title: "Revisão".into(), program: "CKA".into(),
                duration_seconds: 1800, item_count: 10, access_profile: AccessProfile::TimedPractice,
                attempt_id: None, csrf: "c".into(), program_key: "cka".into(), passing: None, previous: vec![], retake_csrf: None, outcome: None }],
            practical_blueprints: vec![], program: Some("cks".into()), tracked: vec![] }/> }.to_html();
        assert!(
            filtered.contains("Revisão"),
            "an unknown program filter shows everything"
        );
    }

    #[test]
    fn active_session_posts_selection_flag_and_revision_with_server_timer_seed() {
        let html = view! { <ExamSessionScreen locale=Locale::English session=SessionView {
            id: "attempt-uuid".into(), title: "CKS practice".into(), state: "active".into(), remaining_seconds: 125,
            access_profile: AccessProfile::TimedPractice,
            nav: vec![QuestionLink { ordinal: 2, answered: true, flagged: true }], question: Some(question()),
            answer_csrf: "answer-csrf".into(), submit_csrf: "submit-csrf".into(), notice: Some(ExamNotice::Saved), result: None,
            qualification: None, completion_source: None,
            mistake_csrf: BTreeMap::new(),
        }/> }.to_html();
        assert!(html.contains("02:05"));
        assert!(html.contains("id=\"exam-countdown\""));
        assert!(html.contains("datetime=\"PT125S\""));
        assert!(html.contains("data-seconds=\"125\""));
        assert!(html.contains("data-label=\"Advisory time remaining\""));
        assert!(html.contains("action=\"/en-US/exams/attempt-uuid/answer\""));
        for expected in [
            "name=\"ordinal\" value=\"2\"",
            "name=\"revision\" value=\"4\"",
            "name=\"choice\" value=\"b\" checked",
            "name=\"flagged\" value=\"true\" checked",
            "name=\"csrf\" value=\"answer-csrf\"",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(html.contains("action=\"/en-US/exams/attempt-uuid/submit\""));
        for expected in [
            "data-exam-question-link",
            "aria-current=\"step\"",
            "data-label-base=\"Question 2\"",
            "data-label-answered=\", answered\"",
            "data-label-flagged=\", flagged\"",
            "aria-label=\"Question 2, answered, flagged\"",
            "data-exam-finish-form",
            "data-saving=\"Saving answer…\"",
            "data-saved=\"Answer saved automatically.\"",
            "data-retry=\"Automatic save failed. Your answer is still here.\"",
            "data-conflict=\"This question changed elsewhere. Reload to review the latest answer.\"",
            "data-closed=\"This attempt is closed. Reload to view the saved answers.\"",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(html.contains("data-exam-finish-hint"));
        assert!(html.contains("data-autosave-hint=\"Answer changes save automatically."));
        assert!(
            html.contains(
                "Save your answer before moving to another question or finishing the exam."
            )
        );
    }

    #[test]
    fn active_answer_form_exposes_localized_autosave_states_and_native_fallback() {
        let html = view! { <ExamSessionScreen locale=Locale::Portuguese session=SessionView {
            id: "attempt-uuid".into(), title: "Simulado".into(), state: "active".into(), remaining_seconds: 125,
            access_profile: AccessProfile::TimedPractice,
            nav: vec![], question: Some(question()), answer_csrf: "answer-csrf".into(), submit_csrf: "submit-csrf".into(),
            notice: None, result: None, qualification: None, completion_source: None,
            mistake_csrf: BTreeMap::new(),
        }/> }.to_html();

        for expected in [
            "class=\"exam-answer-form\"",
            "action=\"/pt-BR/exams/attempt-uuid/answer\"",
            "data-exam-autosave",
            "data-exam-autosave-status",
            "role=\"status\"",
            "aria-live=\"polite\"",
            "aria-atomic=\"true\"",
            "data-state=\"idle\"",
            "data-saving=\"Salvando resposta…\"",
            "data-saved=\"Resposta salva automaticamente.\"",
            "data-retry=\"Não foi possível salvar automaticamente. Sua resposta continua aqui.\"",
            "data-conflict=\"Esta questão foi alterada em outro lugar. Recarregue para revisar a resposta mais recente.\"",
            "data-closed=\"A tentativa foi encerrada. Recarregue para consultar as respostas salvas.\"",
            "data-exam-autosave-retry",
            "Tentar salvar novamente",
            "data-exam-autosave-reload",
            "Recarregar questão",
            ">Salvar resposta</button>",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(
            html.matches(" hidden").count() >= 3,
            "autosave enhancements must start hidden: {html}"
        );
    }

    #[test]
    fn expired_session_allows_only_finalization_of_saved_answers() {
        let html = view! { <ExamSessionScreen locale=Locale::Portuguese session=SessionView {
            id: "attempt-uuid".into(), title: "Simulado".into(), state: "expired".into(), remaining_seconds: 0,
            access_profile: AccessProfile::StrictClosedBook,
            nav: vec![], question: Some(question()), answer_csrf: "answer-csrf".into(), submit_csrf: "submit-csrf".into(),
            notice: Some(ExamNotice::Expired), result: None, qualification: None, completion_source: None,
            mistake_csrf: BTreeMap::new(),
        }/> }.to_html();
        assert!(!html.contains("/answer\""));
        assert!(html.contains("action=\"/pt-BR/exams/attempt-uuid/submit\""));
        assert!(html.contains("Finalizar simulado"));
        assert!(html.contains("somente leitura"));
        assert!(html.contains("Aguardando pontuação automática"));
        assert!(html.contains("respostas salvas aguardam pontuação automática"));
        assert!(html.contains("href=\"/pt-BR/exams/attempt-uuid\""));
        assert!(html.contains("Verificar resultado"));
        assert!(!html.contains("data-exam-autosave"));
    }

    #[test]
    fn submitted_result_escapes_human_readable_answers_and_feedback() {
        let html = view! { <ExamSessionScreen locale=Locale::English session=SessionView {
            id: "attempt-uuid".into(), title: "Result".into(), state: "submitted".into(), remaining_seconds: 0,
            access_profile: AccessProfile::TimedPractice,
            nav: vec![], question: None, answer_csrf: String::new(), submit_csrf: String::new(), notice: None,
            qualification: None, completion_source: Some(CompletionSource::Deadline),
            mistake_csrf: BTreeMap::new(),
            result: Some(ExamResult { score: 1, maximum: 2, items: vec![ExamItemResult { ordinal: 1,
                stem: "Choose <exact>".into(), selected: Some("<selected>".into()), correct: "Correct & safe".into(),
                earned: 1, feedback: Some("Review <feedback>".into()) }] }),
        }/> }.to_html();
        assert!(html.contains("Choose &lt;exact&gt;"));
        assert!(html.contains("&lt;selected&gt;"));
        assert!(html.contains("Correct &amp; safe"));
        assert!(html.contains("Review &lt;feedback&gt;"));
        assert!(html.contains("data-completion-source=\"deadline\""));
        assert!(html.contains("Scored automatically after the deadline."));
        assert!(!html.contains("exam-qualification"));
        assert!(!html.contains("exam-countdown"));
        assert!(!html.contains("/answer\""));
        assert!(!html.contains("/submit\""));
        assert!(!html.contains("data-exam-autosave"));
    }

    #[test]
    fn incorrect_answer_with_server_token_offers_native_notebook_capture() {
        let html = view! { <ExamSessionScreen locale=Locale::Portuguese session=SessionView {
            id: "attempt-uuid".into(), title: "Resultado".into(), state: "submitted".into(), remaining_seconds: 0,
            access_profile: AccessProfile::TimedPractice,
            nav: vec![], question: None, answer_csrf: String::new(), submit_csrf: String::new(), notice: None,
            qualification: Some(ObjectiveQualification {
                points_hundredths: 0, minimum_hundredths: 5000, qualifies: false,
            }),
            completion_source: Some(CompletionSource::Manual),
            result: Some(ExamResult { score: 0, maximum: 1, items: vec![ExamItemResult { ordinal: 2,
                stem: "Escolha a opção exata".into(), selected: Some("Incorreta".into()), correct: "Correta".into(),
                earned: 0, feedback: Some("Revise o conceito.".into()) }] }),
            mistake_csrf: BTreeMap::from([(2, "mistake-csrf".into())]),
        }/> }.to_html();
        assert!(html.contains("action=\"/pt-BR/mistakes/exam/attempt-uuid/2\""));
        assert!(html.contains("name=\"csrf\" value=\"mistake-csrf\""));
        assert!(html.contains("Salvar no caderno de erros"));
        assert!(html.contains("data-objective-qualified=\"false\""));
        assert!(html.contains("Abaixo do mínimo da etapa objetiva"));
        assert!(html.contains("<strong>Incorreta</strong>"));
    }
}
