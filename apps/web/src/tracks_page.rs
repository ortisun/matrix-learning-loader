//! The learner's tracks (ADR 0020): each goal with its exam, readiness,
//! lessons and next step, and a form to add or update a certification track.
//! Server-rendered forms only.

use crate::Locale;
use learning_domain::authoring::ExamFacts;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NextLesson {
    pub edition: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub track: String,
    pub kind: String,
    pub program: String,
    pub title: String,
    pub version: String,
    pub exam_date: Option<String>,
    pub days_left: Option<i64>,
    pub weekly_hours: Option<i64>,
    #[serde(default)]
    pub exam: ExamFacts,
    pub focus: bool,
    pub lessons: i64,
    pub completed: i64,
    pub next: Option<NextLesson>,
    /// Readiness index in percent, when the program has a readiness profile.
    #[serde(default)]
    pub readiness: Option<u8>,
    #[serde(default)]
    pub archive_csrf: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgramChoice {
    pub program: String,
    pub title: String,
    pub version: String,
    /// `certification` or `concurso`: the kind of track it would start.
    #[serde(default)]
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PersonalTrack {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub sources: i64,
    pub cards: i64,
    pub due: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TracksPage {
    #[serde(default)]
    pub personal: Vec<PersonalTrack>,
    #[serde(default)]
    pub topic_csrf: String,
    pub tracks: Vec<Track>,
    pub programs: Vec<ProgramChoice>,
    /// A fresh id for the create form, so a repeated submission is harmless.
    #[serde(default)]
    pub request: String,
    #[serde(default)]
    pub csrf: String,
    /// The kind of goal the create form shows: `certification`, `concurso`,
    /// `language` or `any`.
    #[serde(default)]
    pub kind: String,
}

/// The kinds of goal the create form offers, with what each one does.
const KINDS: [(&str, &str, &str, &str, &str); 4] = [
    (
        "certification",
        "Technical certification",
        "Certificação técnica",
        "Kubernetes, AWS, Linux. Mock exams and graded labs.",
        "Kubernetes, AWS, Linux. Simulados e labs com correção.",
    ),
    (
        "concurso",
        "Public-service exam",
        "Concurso público",
        "From the published syllabus: subjects, board and schedule.",
        "A partir do edital publicado: disciplinas, banca e cronograma.",
    ),
    (
        "language",
        "Language",
        "Idioma",
        "Conversation, speaking and vocabulary with an AI partner.",
        "Conversação, fala e vocabulário com um parceiro de IA.",
    ),
    (
        "any",
        "Any subject",
        "Qualquer assunto",
        "Study your documents with questions and flashcards.",
        "Estude seus documentos com perguntas e cartões.",
    ),
];

/// The create form's kind, `certification` unless another known kind.
pub fn form_kind(kind: Option<&str>) -> &'static str {
    KINDS
        .iter()
        .map(|kind| kind.0)
        .find(|known| Some(*known) == kind)
        .unwrap_or("certification")
}

/// "Practical exam · 2 h · pass at 66%" from the exam facts.
pub fn exam_summary(locale: Locale, exam: &ExamFacts) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(board) = exam.board.as_deref() {
        parts.push(format!("{} {board}", locale.text("Board", "Banca")));
    }
    match exam.format.as_deref() {
        Some("true-false") => parts.push(
            locale
                .text("True or false items", "Itens certo ou errado")
                .to_owned(),
        ),
        Some("performance-based") => {
            parts.push(locale.text("Practical exam", "Prova prática").to_owned())
        }
        Some("multiple-choice") => parts.push(
            locale
                .text("Multiple choice", "Múltipla escolha")
                .to_owned(),
        ),
        _ => {}
    }
    if let Some(questions) = exam.scored_questions {
        parts.push(format!(
            "{questions} {}",
            locale.text("questions", "questões")
        ));
    }
    if let Some(minutes) = exam.duration_minutes {
        parts.push(if minutes % 60 == 0 {
            format!("{} h", minutes / 60)
        } else {
            format!("{minutes} min")
        });
    }
    match (
        exam.passing_percent,
        exam.passing_scaled_score,
        exam.scaled_score_maximum,
    ) {
        (Some(percent), _, _) => parts.push(format!(
            "{} {percent}%",
            locale.text("pass at", "aprovação")
        )),
        (None, Some(score), Some(maximum)) => parts.push(format!(
            "{score} / {maximum} {}",
            locale.text("to pass", "para passar")
        )),
        _ => {}
    }
    match exam.wrong_answer_penalty_percent {
        Some(100) => parts.push(
            locale
                .text(
                    "a wrong answer cancels a right one",
                    "um erro anula um acerto",
                )
                .to_owned(),
        ),
        Some(penalty) if penalty > 0 => parts.push(format!(
            "{} {penalty}%",
            locale.text("a wrong answer costs", "cada erro desconta")
        )),
        _ => {}
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn countdown(locale: Locale, track: &Track) -> String {
    match (track.exam_date.as_deref(), track.days_left) {
        (Some(_), Some(0)) => locale.text("exam today", "prova hoje").to_owned(),
        (Some(_), Some(1)) => locale.text("in 1 day", "em 1 dia").to_owned(),
        (Some(_), Some(days)) if days > 1 => format!(
            "{} {days} {}",
            locale.text("in", "em"),
            locale.text("days", "dias")
        ),
        (Some(date), _) => format!("{} {date}", locale.text("exam was on", "prova em")),
        _ => locale.text("no date", "sem data").to_owned(),
    }
}

/// "CERTIFICAÇÃO · PROVA PRÁTICA" or "CONCURSO · CEBRASPE": the kind of goal
/// and how it is examined.
fn kind_line(locale: Locale, track: &Track) -> String {
    let concurso = track.kind == "concurso";
    let kind = if concurso {
        locale.text("Public-service exam", "Concurso")
    } else {
        locale.text("Certification", "Certificação")
    };
    let detail = match (
        concurso,
        track.exam.board.as_deref(),
        track.exam.format.as_deref(),
    ) {
        (true, Some(board), _) => Some(board.to_owned()),
        (_, _, Some("performance-based")) => {
            Some(locale.text("Practical exam", "Prova prática").to_owned())
        }
        (_, _, Some("multiple-choice")) => Some(
            locale
                .text("Multiple choice", "Múltipla escolha")
                .to_owned(),
        ),
        (_, _, Some("true-false")) => {
            Some(locale.text("True or false", "Certo ou errado").to_owned())
        }
        _ => None,
    };
    detail.map_or_else(|| kind.to_owned(), |detail| format!("{kind} · {detail}"))
}

fn track_card(locale: Locale, track: Track) -> AnyView {
    let code = locale.code();
    let concurso = track.kind == "concurso";
    let completion = (track.lessons > 0).then(|| 100 * track.completed / track.lessons);
    let metric = match (track.readiness, completion) {
        (Some(readiness), _) => Some((
            locale.text("Readiness", "Prontidão"),
            i64::from(readiness),
            "accent",
        )),
        (None, Some(percent)) => Some((
            locale.text("Lessons completed", "Aulas concluídas"),
            percent,
            "teal",
        )),
        _ => None,
    };
    let summary = exam_summary(locale, &track.exam);
    let kind = kind_line(locale, &track);
    let when = countdown(locale, &track);
    let progress = format!(
        "{} {} / {}{}",
        locale.text("Lessons completed", "Aulas concluídas"),
        track.completed,
        track.lessons,
        track
            .weekly_hours
            .map(|hours| format!(" · {hours} {}", locale.text("h a week", "h por semana")))
            .unwrap_or_default()
    );
    // The title opens the lesson the learner is on: the first one not yet
    // completed, or the program outline once every lesson is done.
    let current = track.next.as_ref().map_or_else(
        || format!("/{code}/programs/{}", track.program),
        |next| format!("/{code}/lessons/{}", next.edition),
    );
    let next = if concurso {
        Some((
            format!(
                "/{code}/questions?program={}:{}",
                track.program, track.version
            ),
            locale
                .text("Question bank", "Caderno de questões")
                .to_owned(),
        ))
    } else {
        track
            .next
            .clone()
            .map(|next| (format!("/{code}/lessons/{}", next.edition), next.title))
    };
    view! {
        <li class="track-card card" data-kind=track.kind.clone() data-focus=track.focus.to_string()>
            <div class="track-top">
                <p class="eyebrow track-kind">{kind}</p>
                <span class="track-when">{when}</span>
            </div>
            <h3 class="track-title"><a href=current>{track.title.clone()}</a><small>{format!(" {}", track.version)}</small></h3>
            {metric.map(|(label, value, tone)| view! {
                <div class="track-metric">
                    <div class="meter-label"><span>{label}</span><strong>{format!("{value}%")}</strong></div>
                    <span class="meter" data-tone=tone aria-hidden="true"><span style=format!("width:{value}%")></span></span>
                </div>
            })}
            <div class="track-facts">
                {summary.map(|summary| view! { <p class="track-exam">{summary}</p> })}
                <p class="track-progress">{progress}</p>
            </div>
            {next.map(|(href, title)| view! {
                <a class="track-next" href=href>
                    <span>{format!("{} {title}", locale.text("Next:", "Próximo:"))}</span>
                    <span aria-hidden="true">"→"</span>
                </a>
            })}
            <div class="track-secondary">
                {if track.focus {
                    view! { <span class="pill" data-tone="accent">{locale.text("Study plan focus", "Foco do plano de estudos")}</span> }.into_any()
                } else {
                    view! { <a href=format!("/{code}/study-plan")>{locale.text("Make it the plan's focus", "Usar como foco do plano")}</a> }.into_any()
                }}
                <form method="post" action=format!("/{code}/tracks/{}/archive", track.track)>
                    <input type="hidden" name="csrf" value=track.archive_csrf/>
                    <button type="submit" class="quiet track-archive">{locale.text("Archive", "Arquivar")}</button>
                </form>
            </div>
        </li>
    }
    .into_any()
}

fn kind_picker(locale: Locale, current: &str) -> AnyView {
    let code = locale.code();
    KINDS
        .iter()
        .map(|&(key, english, portuguese, about_en, about_pt)| {
            view! {
                <li><a class="track-kind-choice" href=format!("/{code}/tracks?kind={key}#track-new")
                    aria-current=(key == current).then_some("true")>
                    <b>{locale.text(english, portuguese)}</b>
                    <span>{locale.text(about_en, about_pt)}</span>
                </a></li>
            }
        })
        .collect_view()
        .into_any()
}

/// The form of a kind that becomes a track: its programs, exam date and
/// weekly hours.
fn program_form(
    locale: Locale,
    kind: &str,
    programs: Vec<ProgramChoice>,
    request: String,
    csrf: String,
) -> AnyView {
    let code = locale.code();
    let concurso = kind == "concurso";
    let choices: Vec<ProgramChoice> = programs
        .into_iter()
        .filter(|choice| (choice.kind == "concurso") == concurso)
        .collect();
    if choices.is_empty() {
        return view! { <p class="muted">{locale.text(
        "No program of this kind is in the catalog yet.",
        "Ainda não há programa deste tipo no catálogo.")}</p> }
        .into_any();
    }
    let (label, note, action) = if concurso {
        (
            locale.text("Public-service exam", "Concurso"),
            locale.text(
                "Questions follow the exam board of the published syllabus, with true-or-false items and their penalty when the notice sets one.",
                "As questões seguem a banca do edital publicado, com itens certo ou errado e a penalidade quando o edital a prevê.",
            ),
            locale.text("Create public-service exam track", "Criar trilha de concurso"),
        )
    } else {
        (
            locale.text("Certification", "Certificação"),
            locale.text(
                "Lessons follow the domains and weights of the official exam guide. Practice in graded Kubernetes and Linux labs.",
                "As aulas seguem os domínios e pesos do guia oficial do exame. Pratique em laboratórios de Kubernetes e Linux com correção automática.",
            ),
            locale.text("Create certification track", "Criar trilha de certificação"),
        )
    };
    view! {
        <form method="post" action=format!("/{code}/tracks")>
            <input type="hidden" name="csrf" value=csrf/>
            <input type="hidden" name="request" value=request/>
            <div class="field track-program">
                <label for="track-program">{label}</label>
                <select id="track-program" name="program" required>
                    {choices.into_iter().map(|choice| view! {
                        <option value=format!("{}:{}", choice.program, choice.version)>
                            {format!("{} — {}", choice.title, choice.version)}
                        </option>
                    }).collect_view()}
                </select>
            </div>
            <div class="field">
                <label for="track-date">{locale.text("Exam date", "Data da prova")}</label>
                <input id="track-date" type="date" name="exam_date"/>
            </div>
            <div class="field">
                <label for="track-hours">{locale.text("Hours per week", "Horas por semana")}</label>
                <input id="track-hours" type="number" name="weekly_hours" min="1" max="80"/>
            </div>
            <button type="submit" class="primary">{action}</button>
            <p class="track-note">{note}" "{locale.text(
                "Saving the same goal again updates its track.",
                "Salvar o mesmo objetivo de novo atualiza a trilha.")}</p>
        </form>
    }
    .into_any()
}

fn personal_form(locale: Locale, request: String, csrf: String) -> AnyView {
    let code = locale.code();
    view! {
        <form method="post" action=format!("/{code}/topics")>
            <input type="hidden" name="csrf" value=csrf/>
            <input type="hidden" name="request" value=request/>
            <div class="field track-program">
                <label for="topic-title">{locale.text("Subject","Assunto")}</label>
                <input id="topic-title" name="title" maxlength="120" required placeholder=locale.text("e.g. Marine ecology","Ex. Ecologia marinha")/>
            </div>
            <div class="field track-program">
                <label for="topic-goal">{locale.text("What would you like to learn?","O que você quer aprender?")}</label>
                <input id="topic-goal" name="goal" maxlength="512" required placeholder=locale.text("Explain how coral reefs form","Explicar como se formam os recifes de coral")/>
            </div>
            <button class="primary" type="submit">{locale.text("Create personal track","Criar trilha pessoal")}</button>
            <p class="track-note">{locale.text("Your track is private. Add files or notes after creating it.","Sua trilha é privada. Depois de criá-la, adicione arquivos ou notas.")}" "
                <a href=format!("/{code}/library")>{locale.text("Open the library","Abrir a biblioteca")}</a></p>
        </form>
    }.into_any()
}

impl PersonalTrack {
    pub fn card_label(&self, locale: Locale) -> &'static str {
        if self.cards == 1 {
            locale.text("card", "cartão")
        } else {
            locale.text("cards", "cartões")
        }
    }
}

fn personal_list(locale: Locale, tracks: Vec<PersonalTrack>) -> AnyView {
    let code = locale.code();
    if tracks.is_empty() {
        return ().into_any();
    }
    view! {
        <section class="tracks-active">
            <h2>{locale.text("Personal tracks","Trilhas pessoais")}</h2>
            <ul class="track-list">{tracks.into_iter().map(|t| {
                let counts=format!("{} {} · {} {} · {} {}",t.sources,if t.sources==1 {locale.text("source","fonte")}else{locale.text("sources","fontes")},t.cards,t.card_label(locale),t.due,locale.text("due","para revisar"));
                view! {
                    <li class="card topic-summary">
                        <h3 class="track-title"><a href=format!("/{code}/topics/{}",t.id)>{t.title}</a></h3>
                        <p>{t.goal}</p>
                        <p class="muted">{counts}</p>
                    </li>
                }
            }).collect_view()}</ul>
        </section>
    }.into_any()
}

fn language(locale: Locale) -> AnyView {
    let code = locale.code();
    let (text, links) =
        (
            locale.text(
                "Language practice happens in its own area: role-play conversations answered by voice or typing, with corrections and useful words, and speaking exercises with diction feedback. Level-based language tracks are not available yet.",
                "A prática de idiomas acontece na sua própria área: conversas de role-play respondidas por voz ou texto, com correções e palavras úteis, e exercícios de fala com retorno de dicção. Trilhas de idioma por nível ainda não estão disponíveis.",
            ),
            vec![
                (format!("/{code}/conversation"), locale.text("Open Languages", "Abrir Idiomas")),
                (format!("/{code}/speaking"), locale.text("Speaking and diction", "Oratória e dicção")),
            ],
        );
    view! {
        <div class="track-elsewhere">
            <p>{text}</p>
            <div class="track-elsewhere-links">
                {links.into_iter().enumerate().map(|(index, (href, label))| view! {
                    <a class=if index == 0 { "button primary" } else { "button" } href=href>{label}</a>
                }).collect_view()}
            </div>
        </div>
    }
    .into_any()
}

/// How each kind of goal is taught, assessed and remembered here.
fn methods(locale: Locale) -> AnyView {
    // Each row: kind, content, assessment and memory, in English and Portuguese.
    let rows: [[(&str, &str); 4]; 4] = [
        [
            ("Technical certification", "Certificação técnica"),
            (
                "Lessons by domain of the official guide, with interactive simulations and diagrams",
                "Aulas por domínio do guia oficial, com simulações interativas e diagramas",
            ),
            (
                "Timed mock exams, strict simulations and Kubernetes labs graded automatically",
                "Simulados cronometrados, provas estritas e labs Kubernetes com correção automática",
            ),
            (
                "Cards of commands, objects and limits, scheduled by FSRS",
                "Cartões de comandos, objetos e limites, agendados pelo FSRS",
            ),
        ],
        [
            ("Public-service exam", "Concurso público"),
            (
                "Syllabus topics and lessons by subject",
                "Tópicos do edital e aulas por disciplina",
            ),
            (
                "Questions by board, body and year; true or false with penalty; graded essays",
                "Questões por banca, órgão e ano; certo ou errado com penalidade; discursivas corrigidas",
            ),
            (
                "Review of wrong items from the error notebook",
                "Revisão dos itens errados do caderno de erros",
            ),
        ],
        [
            ("Language", "Idioma"),
            (
                "Role-play conversations by scenario",
                "Conversas de role-play por cenário",
            ),
            (
                "Corrections of each turn and speaking feedback",
                "Correção de cada fala e retorno de oratória",
            ),
            (
                "Useful words of each conversation",
                "Palavras úteis de cada conversa",
            ),
        ],
        [
            ("Any subject", "Qualquer assunto"),
            (
                "Questions answered with cited excerpts",
                "Perguntas respondidas com trechos citados",
            ),
            (
                "Questions you write in the notebook",
                "Questões que você escreve no caderno",
            ),
            ("Spaced review by topic", "Revisão espaçada por assunto"),
        ],
    ];
    view! {
        <section class="track-methods" aria-labelledby="track-methods-title">
            <h2 id="track-methods-title">{locale.text("How each kind of track works", "Como cada tipo de trilha funciona")}</h2>
            <div class="table-scroll">
                <table>
                    <thead><tr>
                        <th scope="col">{locale.text("Kind", "Tipo")}</th>
                        <th scope="col">{locale.text("Content", "Conteúdo")}</th>
                        <th scope="col">{locale.text("Assessment", "Avaliação")}</th>
                        <th scope="col">{locale.text("Memory", "Memória")}</th>
                    </tr></thead>
                    <tbody>
                        {rows.into_iter().map(|[kind, content, test, memory]| view! {
                            <tr>
                                <th scope="row">{locale.text(kind.0, kind.1)}</th>
                                <td>{locale.text(content.0, content.1)}</td>
                                <td>{locale.text(test.0, test.1)}</td>
                                <td>{locale.text(memory.0, memory.1)}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </section>
    }
    .into_any()
}

/// Every listed program, certifications first, each opening its outline.
fn catalog(locale: Locale, programs: &[ProgramChoice]) -> Option<AnyView> {
    let code = locale.code();
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<&ProgramChoice> = programs
        .iter()
        .filter(|choice| seen.insert(choice.program.clone()))
        .collect();
    if unique.is_empty() {
        return None;
    }
    let group = |concurso: bool, title: &'static str| {
        let links: Vec<_> = unique
            .iter()
            .filter(|choice| (choice.kind == "concurso") == concurso)
            .map(|choice| {
                view! { <li><a href=format!("/{code}/programs/{}", choice.program)>{choice.title.clone()}</a></li> }
            })
            .collect();
        (!links.is_empty()).then(|| {
            view! {
                <div class="track-catalog-group">
                    <h3>{title}</h3>
                    <ul>{links}</ul>
                </div>
            }
        })
    };
    Some(view! {
        <section class="track-catalog" aria-labelledby="track-catalog-title">
            <h2 id="track-catalog-title">{locale.text("Explore the catalog", "Explorar o catálogo")}</h2>
            {group(false, locale.text("Certifications", "Certificações"))}
            {group(true, locale.text("Public-service exams", "Concursos"))}
        </section>
    }
    .into_any())
}

pub fn tracks_screen(locale: Locale, page: TracksPage) -> AnyView {
    let TracksPage {
        tracks,
        personal,
        topic_csrf,
        programs,
        request,
        csrf,
        kind,
    } = page;
    let kind = form_kind(Some(&kind));
    let empty = tracks.is_empty() && personal.is_empty();
    let personal = personal_list(locale, personal);
    let explore = catalog(locale, &programs);
    let form = if matches!(kind, "certification" | "concurso") {
        program_form(locale, kind, programs, request, csrf)
    } else if kind == "any" {
        personal_form(locale, request, topic_csrf)
    } else {
        language(locale)
    };
    view! {
        <article class="tracks page">
            <header class="page-heading tracks-heading">
                <div>
                    <h1>{locale.text("Tracks", "Trilhas")}</h1>
                    <p>{locale.text(
                        "Prepare for an exam or build a personal track with your own documents.",
                        "Prepare-se para uma prova ou crie uma trilha pessoal com seus documentos.")}</p>
                </div>
                <a class="button primary" href="#track-new">{locale.text("New track", "Nova trilha")}</a>
            </header>
            {personal}
            {if empty {
                view! { <p class="tracks-empty muted">{locale.text(
                    "No tracks yet. Choose a goal below.",
                    "Nenhuma trilha ainda. Escolha um objetivo abaixo.")}</p> }.into_any()
            } else if tracks.is_empty() { ().into_any() } else {
                view! {
                    <section class="tracks-active" aria-labelledby="tracks-active-title">
                        <h2 id="tracks-active-title">{locale.text("In progress", "Em andamento")}</h2>
                        <ul class="track-list">{tracks.into_iter().map(|track| track_card(locale, track)).collect_view()}</ul>
                    </section>
                }.into_any()
            }}
            <section id="track-new" class="track-new card" aria-labelledby="track-new-title">
                <div>
                    <h2 id="track-new-title">{locale.text("Create a track", "Criar uma trilha")}</h2>
                    <p class="muted">{locale.text(
                        "Choose the kind of goal. The track brings the lessons, the kind of mock exam and the review decks of its program.",
                        "Escolha o tipo de objetivo. A trilha traz as aulas, o tipo de simulado e os baralhos de revisão do seu programa.")}</p>
                </div>
                <nav aria-label=locale.text("Kind of track", "Tipo de trilha")>
                    <ul class="track-kinds">{kind_picker(locale, kind)}</ul>
                </nav>
                {form}
            </section>
            {methods(locale)}
            {explore}
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn track(focus: bool) -> Track {
        Track {
            track: "t1".into(),
            kind: "certification".into(),
            program: "p1".into(),
            title: "Certified Kubernetes Administrator".into(),
            version: "1.37".into(),
            exam_date: Some("2026-12-26".into()),
            days_left: Some(23),
            weekly_hours: Some(8),
            exam: ExamFacts {
                format: Some("performance-based".into()),
                duration_minutes: Some(120),
                passing_percent: Some(66),
                ..ExamFacts::default()
            },
            focus,
            lessons: 4,
            completed: 1,
            next: Some(NextLesson {
                edition: "e2".into(),
                title: "Rolling updates".into(),
            }),
            readiness: Some(78),
            archive_csrf: "key".into(),
        }
    }

    #[test]
    fn tracks_show_exam_progress_and_next_step() {
        let html = tracks_screen(
            Locale::Portuguese,
            TracksPage {
                tracks: vec![track(true)],
                programs: vec![
                    ProgramChoice {
                        program: "p1".into(),
                        title: "CKA".into(),
                        version: "1.37".into(),
                        kind: "certification".into(),
                    },
                    ProgramChoice {
                        program: "p2".into(),
                        title: "Analista de TI".into(),
                        version: "2026.1".into(),
                        kind: "concurso".into(),
                    },
                ],
                request: "r1".into(),
                csrf: "c1".into(),
                kind: String::new(),
                ..TracksPage::default()
            },
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("Certificação · Prova prática") && html.contains("em 23 dias"));
        assert!(html.contains("Prova prática · 2 h · aprovação 66%"));
        assert!(html.contains(">78%<") && html.contains("Aulas concluídas 1 / 4 · 8 h por semana"));
        assert!(html.contains("Foco do plano de estudos"));
        assert!(!html.contains("Usar como foco do plano"));
        assert!(html.contains("href=\"/pt-BR/lessons/e2\"") && html.contains("Rolling updates"));
        assert!(html.contains(
            "<h3 class=\"track-title\"><a href=\"/pt-BR/lessons/e2\">Certified Kubernetes Administrator</a>"
        ));
        assert!(html.contains("action=\"/pt-BR/tracks/t1/archive\""));
        assert!(html.contains("value=\"p1:1.37\""));
        assert!(
            !html.contains("value=\"p2:2026.1\""),
            "certifications only by default"
        );
        assert!(html.contains("Criar trilha de certificação"));
        assert!(html.contains("href=\"/pt-BR/tracks?kind=concurso#track-new\""));
        assert!(html.contains("Como cada tipo de trilha funciona"));
        assert!(
            html.contains("href=\"/pt-BR/programs/p2\""),
            "the catalog lists every program"
        );
    }

    #[test]
    fn each_kind_shows_its_own_form_or_where_it_happens() {
        let page = |kind: &str| TracksPage {
            programs: vec![ProgramChoice {
                program: "p2".into(),
                title: "Analista de TI".into(),
                version: "2026.1".into(),
                kind: "concurso".into(),
            }],
            kind: kind.into(),
            ..TracksPage::default()
        };
        let html = tracks_screen(Locale::Portuguese, page("concurso")).to_html();
        assert!(html.contains("value=\"p2:2026.1\"") && html.contains("Criar trilha de concurso"));
        assert!(
            html.contains("href=\"/pt-BR/tracks?kind=concurso#track-new\" aria-current=\"true\"")
        );
        let html = tracks_screen(Locale::Portuguese, page("certification")).to_html();
        assert!(html.contains("Ainda não há programa deste tipo no catálogo."));
        let html = tracks_screen(Locale::English, page("language")).to_html();
        assert!(html.contains("href=\"/en-US/conversation\"") && !html.contains("<select"));
        let html = tracks_screen(Locale::English, page("any")).to_html();
        assert!(html.contains("href=\"/en-US/library\""));
        assert!(html.contains("action=\"/en-US/topics\""));
        assert_eq!(form_kind(Some("unknown")), "certification");
    }

    #[test]
    fn exam_summaries_cover_scaled_scores_and_missing_dates() {
        let scaled = ExamFacts {
            format: Some("multiple-choice".into()),
            scored_questions: Some(65),
            duration_minutes: Some(130),
            passing_scaled_score: Some(720),
            scaled_score_maximum: Some(1000),
            ..ExamFacts::default()
        };
        assert_eq!(
            exam_summary(Locale::English, &scaled).unwrap(),
            "Multiple choice · 65 questions · 130 min · 720 / 1000 to pass"
        );
        assert_eq!(exam_summary(Locale::English, &ExamFacts::default()), None);
        let cebraspe = ExamFacts {
            board: Some("Cebraspe".into()),
            format: Some("true-false".into()),
            wrong_answer_penalty_percent: Some(100),
            ..ExamFacts::default()
        };
        assert_eq!(
            exam_summary(Locale::Portuguese, &cebraspe).unwrap(),
            "Banca Cebraspe · Itens certo ou errado · um erro anula um acerto"
        );
        let mut concurso = track(false);
        concurso.kind = "concurso".into();
        concurso.exam = cebraspe;
        let html = track_card(Locale::Portuguese, concurso).to_html();
        assert!(
            html.contains("Concurso · Cebraspe") && html.contains("Próximo: Caderno de questões")
        );
        assert!(html.contains("href=\"/pt-BR/questions?program=p1:1.37\""));
        let mut finished = track(false);
        finished.next = None;
        let html = track_card(Locale::Portuguese, finished).to_html();
        assert!(
            html.contains("<a href=\"/pt-BR/programs/p1\">Certified Kubernetes Administrator</a>")
        );
        let mut undated = track(false);
        undated.exam_date = None;
        undated.days_left = None;
        assert_eq!(countdown(Locale::English, &undated), "no date");
    }
}
