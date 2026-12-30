//! Courses (ADR 0035): the catalog as a ruled index, and the home of one
//! course with its syllabus in curriculum order, the learner's exam date and
//! the practice that belongs to it. Server-rendered links and forms only.
//!
//! The lesson matrix is the product's own chart: a row per module, a cell per
//! lesson, filled when the lesson is completed.

use crate::{
    Link, Locale,
    lesson_page::{OutlineLesson, OutlineModule, module_label},
    tracks_page::{PersonalTrack, exam_summary},
};
use learning_domain::{
    authoring::ExamFacts,
    course::{self, LivePractice, SUBJECTS, Subject},
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The way back from a course's live practice.
pub fn course_trail(locale: Locale, course: Option<Link>) -> AnyView {
    let code = locale.code();
    view! {
        <nav class="trail" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
            <a href=format!("/{code}/courses")>{locale.text("Courses", "Cursos")}</a>
            {course.map(|course| view! {
                <span aria-hidden="true">"/"</span>
                <a href=format!("/{code}/programs/{}", course.id)>{course.title}</a>
            })}
        </nav>
    }
    .into_any()
}

/// The learner's own goal for a course (`workspace.learner_track`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Enrolment {
    pub track: String,
    pub exam_date: Option<String>,
    pub days_left: Option<i64>,
    pub weekly_hours: Option<i64>,
}

/// One course of `workspace.courses`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Course {
    /// Public program id, used in addresses.
    pub program: String,
    /// Catalog identifier, such as `cka`.
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub exam: ExamFacts,
    #[serde(default)]
    pub enrolment: Option<Enrolment>,
    #[serde(default)]
    pub modules: Vec<OutlineModule>,
}

impl Course {
    pub fn lessons(&self) -> impl Iterator<Item = &OutlineLesson> {
        self.modules.iter().flat_map(|module| &module.lessons)
    }

    pub fn completed(&self) -> usize {
        self.lessons().filter(|lesson| lesson.completed).count()
    }

    /// The first lesson not yet completed, with its "module.lesson" number.
    pub fn next(&self) -> Option<(String, &OutlineLesson)> {
        self.modules.iter().enumerate().find_map(|(module, entry)| {
            entry
                .lessons
                .iter()
                .enumerate()
                .find(|(_, lesson)| !lesson.completed)
                .map(|(lesson, item)| (format!("{}.{}", module + 1, lesson + 1), item))
        })
    }

    /// The learner is taking this course: enrolled, or already completing it.
    pub fn taking(&self) -> bool {
        self.enrolment.is_some() || self.completed() > 0
    }

    /// Short name for tight places: the exam code, or the title.
    pub fn short(&self) -> &str {
        self.exam
            .code
            .as_deref()
            .filter(|_| !self.key.starts_with("cnpi"))
            .unwrap_or(&self.title)
    }

    pub fn href(&self, locale: Locale) -> String {
        format!("/{}/programs/{}", locale.code(), self.program)
    }
}

/// "12 of 101 lessons", or "101 lessons" before the first one is completed.
pub fn lesson_count(locale: Locale, course: &Course) -> String {
    let total = course.lessons().count();
    let noun = if total == 1 {
        locale.text("lesson", "aula")
    } else {
        locale.text("lessons", "aulas")
    };
    match course.completed() {
        0 => format!("{total} {noun}"),
        done => format!("{done} {} {total} {noun}", locale.text("of", "de")),
    }
}

fn cells(lessons: &[OutlineLesson], next: Option<&str>) -> AnyView {
    lessons
        .iter()
        .map(|lesson| {
            let state = if next == Some(lesson.edition.as_str()) {
                "here"
            } else if lesson.completed {
                "done"
            } else {
                "open"
            };
            view! { <i data-state=state></i> }
        })
        .collect_view()
        .into_any()
}

/// The matrix of a course. The count next to it says the same in words, so
/// the drawing is hidden from assistive technology.
pub fn matrix(course: &Course) -> AnyView {
    let next = course
        .taking()
        .then(|| course.next().map(|(_, lesson)| lesson.edition.clone()))
        .flatten();
    view! {
        <span class="matrix" aria-hidden="true">
            {course.modules.iter().map(|module| view! {
                <span class="matrix-row">{cells(&module.lessons, next.as_deref())}</span>
            }).collect_view()}
        </span>
    }
    .into_any()
}

impl Course {
    /// Whether the course prepares for an exam. Without one, the learner's date
    /// is the day they want to finish by.
    pub fn has_exam(&self) -> bool {
        self.exam != ExamFacts::default()
    }
}

/// "exam in 23 days", "finish today" or nothing without a coming date.
pub fn countdown(locale: Locale, course: &Course) -> Option<String> {
    let days = course.enrolment.as_ref()?.days_left?;
    let what = if course.has_exam() {
        locale.text("exam", "prova")
    } else {
        locale.text("finish", "terminar")
    };
    match days {
        0 => Some(format!("{what} {}", locale.text("today", "hoje"))),
        1 => Some(format!("{what} {}", locale.text("tomorrow", "amanhã"))),
        days if days > 1 => Some(format!(
            "{what} {} {days} {}",
            locale.text("in", "em"),
            locale.text("days", "dias")
        )),
        _ => None,
    }
}

/// A course the learner is taking: where they stopped and the way back in.
pub fn taking_row(locale: Locale, course: &Course) -> AnyView {
    let code = locale.code();
    let step = course.next().map(|(number, lesson)| {
        view! {
            <a class="course-next" href=format!("/{code}/lessons/{}", lesson.edition)>
                <span>{format!("{} {number}", if course.completed() == 0 {
                    locale.text("Start with", "Começar pela")
                } else {
                    locale.text("Continue", "Continuar")
                })}</span>
                {lesson.title.clone()}
            </a>
        }
    });
    let done = course.next().is_none() && course.completed() > 0;
    view! {
        <li class="course-row taking">
            <div class="course-name">
                <h3><a href=course.href(locale)>{course.title.clone()}</a></h3>
                <p>{lesson_count(locale, course)}
                    {countdown(locale, course).map(|when| view! { <span class="course-when">{when}</span> })}</p>
                {step}
                {done.then(|| view! { <p>{locale.text(
                    "Every lesson is completed. Keep it fresh with reviews and mock exams.",
                    "Todas as aulas concluídas. Mantenha o conteúdo com revisões e simulados.")}</p> })}
            </div>
            {matrix(course)}
        </li>
    }
    .into_any()
}

fn index_row(locale: Locale, course: &Course) -> AnyView {
    let exam = exam_summary(locale, &course.exam);
    view! {
        <li class="course-row">
            <div class="course-name">
                <h3><a href=course.href(locale)>{course.title.clone()}</a></h3>
                {exam.map(|exam| view! { <p>{exam}</p> })}
            </div>
            <span class="course-count">{lesson_count(locale, course)}</span>
            {matrix(course)}
        </li>
    }
    .into_any()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoursesPage {
    pub courses: Vec<Course>,
    pub signed_in: bool,
    /// Subjects the learner studies from their own documents.
    pub personal: Vec<PersonalTrack>,
    /// A fresh id for the create form, so a repeated submission is harmless.
    pub request: String,
    pub topic_csrf: String,
    pub can_manage: bool,
    pub can_review: bool,
}

/// Courses of a shelf in its own order, then the ones on no shelf.
fn shelves(courses: &[Course]) -> Vec<(Option<&'static Subject>, Vec<&Course>)> {
    let mut shelves: Vec<(Option<&'static Subject>, Vec<&Course>)> = SUBJECTS
        .iter()
        .map(|subject| {
            let listed = subject
                .courses
                .iter()
                .filter_map(|key| courses.iter().find(|course| course.key == *key))
                .collect();
            (Some(subject), listed)
        })
        .collect();
    shelves.push((
        None,
        courses
            .iter()
            .filter(|course| course::subject(&course.key).is_none())
            .collect(),
    ));
    shelves.retain(|(_, courses)| !courses.is_empty());
    shelves
}

fn personal_section(locale: Locale, page: &CoursesPage) -> AnyView {
    let code = locale.code();
    let rows = page
        .personal
        .iter()
        .map(|topic| {
            let mut facts = format!(
                "{} {} · {} {}",
                topic.sources,
                if topic.sources == 1 {
                    locale.text("source", "fonte")
                } else {
                    locale.text("sources", "fontes")
                },
                topic.cards,
                topic.card_label(locale)
            );
            if topic.due > 0 {
                facts += &format!(" · {} {}", topic.due, locale.text("due", "para revisar"));
            }
            view! {
                <li class="course-row topic-summary">
                    <div class="course-name">
                        <h3><a href=format!("/{code}/topics/{}", topic.id)>{topic.title.clone()}</a></h3>
                        <p>{topic.goal.clone()}</p>
                    </div>
                    <span class="course-count">{facts}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="shelf" id="own-course" aria-labelledby="own-course-title">
            <h2 id="own-course-title">{locale.text("From your own documents", "A partir dos seus documentos")}</h2>
            {(!page.personal.is_empty()).then(|| view! { <ul class="course-index">{rows}</ul> })}
            <details class="course-create" open=page.personal.is_empty()>
                <summary>{locale.text("Create a course", "Criar um curso")}</summary>
                <form method="post" action=format!("/{code}/topics")>
                    <input type="hidden" name="csrf" value=page.topic_csrf.clone()/>
                    <input type="hidden" name="request" value=page.request.clone()/>
                    <div class="field">
                        <label for="topic-title">{locale.text("Subject", "Assunto")}</label>
                        <input id="topic-title" name="title" maxlength="120" required
                            placeholder=locale.text("e.g. Marine ecology", "Ex.: Ecologia marinha")/>
                    </div>
                    <div class="field">
                        <label for="topic-goal">{locale.text("What do you want to be able to explain?", "O que você quer conseguir explicar?")}</label>
                        <input id="topic-goal" name="goal" maxlength="512" required
                            placeholder=locale.text("How coral reefs form", "Como se formam os recifes de coral")/>
                    </div>
                    <button class="primary" type="submit">{locale.text("Create course", "Criar curso")}</button>
                    <p class="hint">{locale.text(
                        "Only you see it. After creating it, add files or notes and ask questions answered with excerpts from them.",
                        "Só você vê. Depois de criar, adicione arquivos ou notas e faça perguntas respondidas com trechos deles.")}</p>
                </form>
            </details>
        </section>
    }
    .into_any()
}

pub fn courses_screen(locale: Locale, page: CoursesPage) -> AnyView {
    let code = locale.code();
    let taking: Vec<_> = page
        .courses
        .iter()
        .filter(|course| course.taking())
        .collect();
    let shelves = shelves(&page.courses)
        .into_iter()
        .map(|(subject, courses)| {
            let key = subject.map_or("other", |subject| subject.key);
            let title = subject.map_or_else(
                || locale.text("Other courses", "Outros cursos"),
                |subject| locale.text(subject.title_en, subject.title_pt),
            );
            view! {
                <section class="shelf" aria-labelledby=format!("shelf-{key}")>
                    <h2 id=format!("shelf-{key}")>{title}</h2>
                    <ul class="course-index">{courses.into_iter().map(|course| index_row(locale, course)).collect_view()}</ul>
                </section>
            }
        })
        .collect_view();
    let empty = page.courses.is_empty();
    view! {
        <div class="page courses">
            <header class="page-title">
                <h1>{locale.text("Courses", "Cursos")}</h1>
                <p>{locale.text(
                    "Each course stands on its own: lessons, practice and progress. In the drawing, each square is a lesson and each row a module.",
                    "Cada curso é independente: aulas, prática e progresso. No desenho, cada quadrado é uma aula e cada linha, um módulo.")}</p>
                {(page.can_manage || page.can_review).then(|| view! {
                    <p class="page-links">
                        {page.can_manage.then(|| view! {
                            <a href=format!("/{code}/admin/programs")>{locale.text("Manage programs", "Gerenciar programas")}</a>
                        })}
                        {page.can_review.then(|| view! {
                            <a href=format!("/{code}/review")>{locale.text("Editorial review", "Revisão editorial")}</a>
                        })}
                    </p>
                })}
            </header>
            {(!taking.is_empty()).then(|| view! {
                <section class="shelf taking-shelf" aria-labelledby="taking-title">
                    <h2 id="taking-title">{locale.text("You are taking", "Em andamento")}</h2>
                    <ul class="course-index">{taking.into_iter().map(|course| taking_row(locale, course)).collect_view()}</ul>
                </section>
            })}
            {empty.then(|| view! { <p class="empty">{locale.text(
                "No course is published yet. A course appears here when its first lesson is approved.",
                "Nenhum curso publicado ainda. Um curso aparece aqui quando a primeira aula é aprovada.")}</p> })}
            {shelves}
            {page.signed_in.then(|| personal_section(locale, &page))}
        </div>
    }
    .into_any()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoursePage {
    pub course: Course,
    pub signed_in: bool,
    /// Readiness index in percent, when the course has a readiness profile.
    pub readiness: Option<u8>,
    pub request: String,
    pub enrol_csrf: String,
    pub leave_csrf: String,
}

fn syllabus(locale: Locale, course: &Course) -> AnyView {
    let code = locale.code();
    let next = course.next().map(|(_, lesson)| lesson.edition.clone());
    let marked = course.taking().then(|| next.clone()).flatten();
    course
        .modules
        .iter()
        .enumerate()
        .map(|(index, module)| {
            let here = next.as_ref().is_some_and(|next| {
                module.lessons.iter().any(|lesson| &lesson.edition == next)
            });
            let done = module.lessons.iter().filter(|lesson| lesson.completed).count();
            let total = module.lessons.len();
            let weight = module.weight.filter(|weight| *weight > 0.0).map(|weight| {
                format!("{weight}% {}", locale.text("of the exam", "da prova"))
            });
            let lessons = module
                .lessons
                .iter()
                .enumerate()
                .map(|(position, lesson)| {
                    let current = marked.as_ref() == Some(&lesson.edition);
                    let state = if current { "here" } else if lesson.completed { "done" } else { "open" };
                    view! {
                        <li data-state=state>
                            <a href=format!("/{code}/lessons/{}", lesson.edition)>
                                <span class="syllabus-number">{format!("{}.{}", index + 1, position + 1)}</span>
                                <span class="syllabus-title">{lesson.title.clone()}</span>
                                {current.then(|| view! { <span class="syllabus-state">{locale.text("you are here", "você está aqui")}</span> })}
                                {(lesson.completed && !current).then(|| view! { <span class="syllabus-state">{locale.text("completed", "concluída")}</span> })}
                            </a>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <li class="syllabus-module">
                    <details open=here>
                        <summary>
                            <span class="syllabus-name"><b>{format!("{}. {}", index + 1, module_label(module))}</b>
                                <small>{weight.map(|weight| format!("{weight} · ")).unwrap_or_default()}
                                    {format!("{done} {} {total} {}", locale.text("of", "de"),
                                        if total == 1 { locale.text("lesson", "aula") } else { locale.text("lessons", "aulas") })}</small></span>
                            <span class="matrix" aria-hidden="true"><span class="matrix-row">{cells(&module.lessons, marked.as_deref())}</span></span>
                        </summary>
                        <ol>{lessons}</ol>
                    </details>
                </li>
            }
        })
        .collect_view()
        .into_any()
}

fn enrolment(locale: Locale, page: &CoursePage) -> Option<AnyView> {
    let version = page.course.version.clone()?;
    if !page.signed_in {
        return None;
    }
    let code = locale.code();
    let course = &page.course;
    let current = course.enrolment.clone().unwrap_or_default();
    let enrolled = course.enrolment.is_some();
    let has_exam = course.has_exam();
    let when = countdown(locale, course);
    let form = view! {
        <form method="post" action=format!("/{code}/programs/{}/enrolment", course.program)>
            <input type="hidden" name="csrf" value=page.enrol_csrf.clone()/>
            <input type="hidden" name="request" value=page.request.clone()/>
            <input type="hidden" name="version" value=version/>
            <div class="field">
                <label for="course-date">{if has_exam {
                    locale.text("Exam date", "Data da prova")
                } else {
                    locale.text("Finish by", "Terminar até")
                }}</label>
                <input id="course-date" type="date" name="exam_date" value=current.exam_date.clone().unwrap_or_default()/>
            </div>
            <div class="field">
                <label for="course-hours">{locale.text("Hours per week", "Horas por semana")}</label>
                <input id="course-hours" type="number" name="weekly_hours" min="1" max="80"
                    value=current.weekly_hours.map(|hours| hours.to_string()).unwrap_or_default()/>
            </div>
            <button type="submit" class:primary=!enrolled>{if enrolled {
                locale.text("Save goal", "Salvar meta")
            } else {
                locale.text("Take this course", "Fazer este curso")
            }}</button>
        </form>
    };
    Some(view! {
        <section class="course-goal" aria-labelledby="course-goal-title">
            <h2 id="course-goal-title">{locale.text("Your goal", "Sua meta")}</h2>
            {when.map(|when| view! { <p class="course-when">{when}</p> })}
            {page.readiness.map(|percent| view! {
                <p><a href=format!("/{code}/readiness")>{format!("{} {percent}%", locale.text("Readiness", "Prontidão"))}</a></p>
            })}
            {(!enrolled).then(|| view! { <p class="hint">{locale.text(
                "Today plans sessions from the courses you take. Both fields are optional.",
                "Hoje monta as sessões com os cursos que você faz. Os dois campos são opcionais.")}</p> })}
            {form}
            {enrolled.then(|| view! {
                <form method="post" class="course-leave" action=format!("/{code}/programs/{}/leave", course.program)>
                    <input type="hidden" name="csrf" value=page.leave_csrf.clone()/>
                    <input type="hidden" name="track" value=current.track/>
                    <button type="submit" class="quiet">{locale.text("Stop taking this course", "Deixar de fazer este curso")}</button>
                </form>
            })}
        </section>
    }
    .into_any())
}

/// Practice and records of this course only.
fn practice_links(locale: Locale, course: &Course) -> Vec<(String, &'static str, &'static str)> {
    let code = locale.code();
    let program = &course.program;
    let version = course.version.as_deref().unwrap_or_default();
    let mut links = Vec::new();
    match course::live_practice(&course.key) {
        Some(LivePractice::Conversation { target }) => links.push((
            format!("/{code}/conversation?language={target}"),
            locale.text("Conversations", "Conversas"),
            locale.text(
                "role-play with corrections",
                "situações encenadas com correção",
            ),
        )),
        Some(LivePractice::Speaking) => links.push((
            format!("/{code}/speaking"),
            locale.text("Recorded exercises", "Exercícios gravados"),
            locale.text(
                "pace, pauses and filler words",
                "ritmo, pausas e vícios de linguagem",
            ),
        )),
        None => {
            links.push((
                format!("/{code}/questions?program={program}:{version}"),
                locale.text("Questions", "Questões"),
                locale.text("by topic, with the key", "por assunto, com gabarito"),
            ));
            links.push((
                format!("/{code}/exams?program={}", course.key),
                locale.text("Mock exams", "Simulados"),
                locale.text("timed, like the real one", "com tempo, como na prova"),
            ));
        }
    }
    links.push((
        format!("/{code}/reviews"),
        locale.text("Review cards", "Cartões de revisão"),
        locale.text("what is due today", "o que vence hoje"),
    ));
    if course.enrolment.is_some() {
        links.push((
            format!("/{code}/map?track={program}"),
            locale.text("Knowledge map", "Mapa do conhecimento"),
            locale.text("topics and what they need", "assuntos e pré-requisitos"),
        ));
    }
    links.push((
        format!("/{code}/dashboard?scope={program}:{version}"),
        locale.text("Statistics", "Estatísticas"),
        locale.text("time and accuracy", "tempo e acertos"),
    ));
    links
}

/// A course with live practice is useful before its first lesson exists.
fn without_lessons(locale: Locale, course: &Course) -> AnyView {
    if course::live_practice(&course.key).is_none() {
        return view! { <p class="empty">{locale.text(
        "No published lessons in this language yet.",
        "Ainda não há aulas publicadas neste idioma.")}</p> }
        .into_any();
    }
    let (href, label, note) = practice_links(locale, course).swap_remove(0);
    view! {
        <p class="empty">{locale.text(
            "The lessons of this course are not written yet. The practice is ready:",
            "As aulas deste curso ainda não foram escritas. A prática está pronta:")}
            " "<a href=href>{label}</a>{format!(", {note}.")}</p>
    }
    .into_any()
}

pub fn course_screen(locale: Locale, page: CoursePage) -> AnyView {
    let code = locale.code();
    let course = &page.course;
    let subject = course::subject(&course.key);
    let exam = exam_summary(locale, &course.exam);
    let total = course.lessons().count();
    let start = course.next().map(|(number, lesson)| {
        let label = if course.completed() == 0 {
            locale.text("Start lesson", "Começar a aula")
        } else {
            locale.text("Continue lesson", "Continuar a aula")
        };
        view! {
            <div class="course-start">
                <a class="button primary large" href=format!("/{code}/lessons/{}", lesson.edition)>{format!("{label} {number}")}</a>
                <span>{lesson.title.clone()}</span>
            </div>
        }
    });
    let tracks: Vec<_> = course::tracks_with(&course.key).collect();
    let goal = enrolment(locale, &page);
    view! {
        <div class="page course">
            <nav class="trail" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{code}/courses")>{locale.text("Courses", "Cursos")}</a>
                {subject.map(|subject| view! {
                    <span aria-hidden="true">"/"</span>
                    <a href=format!("/{code}/courses#shelf-{}", subject.key)>{locale.text(subject.title_en, subject.title_pt)}</a>
                })}
            </nav>
            <header class="page-title">
                <h1>{course.title.clone()}</h1>
                {exam.map(|exam| view! { <p>{exam}</p> })}
                {start}
            </header>
            <div class="course-body">
                <section class="syllabus" aria-labelledby="syllabus-title">
                    <h2 id="syllabus-title">{locale.text("Lessons", "Aulas")}
                        {(total > 0).then(|| view! { <small>{lesson_count(locale, course)}</small> })}</h2>
                    {if total == 0 {
                        without_lessons(locale, course)
                    } else {
                        view! { <ol class="syllabus-modules">{syllabus(locale, course)}</ol> }.into_any()
                    }}
                </section>
                <aside class="course-side">
                    {goal}
                    {page.signed_in.then(|| view! {
                        <nav class="course-practice" aria-labelledby="course-practice-title">
                            <h2 id="course-practice-title">{locale.text("Practice", "Praticar")}</h2>
                            <ul>{practice_links(locale, course).into_iter().map(|(href, label, note)| view! {
                                <li><a href=href><b>{label}</b><span>{note}</span></a></li>
                            }).collect_view()}</ul>
                        </nav>
                    })}
                    {(!tracks.is_empty()).then(|| view! {
                        <section class="course-tracks" aria-labelledby="course-tracks-title">
                            <h2 id="course-tracks-title">{locale.text("Part of", "Faz parte de")}</h2>
                            <ul>{tracks.iter().map(|track| view! {
                                <li><a href=format!("/{code}/tracks#{}", track.key)>{locale.text(track.title_en, track.title_pt)}</a></li>
                            }).collect_view()}</ul>
                        </section>
                    })}
                </aside>
            </div>
        </div>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
pub(crate) mod tests {
    use super::*;

    fn lesson(edition: &str, title: &str, completed: bool) -> OutlineLesson {
        OutlineLesson {
            edition: edition.into(),
            lesson: edition.into(),
            title: title.into(),
            seconds: 0,
            completed,
        }
    }

    pub(crate) fn cka() -> Course {
        Course {
            program: "p1".into(),
            key: "cka".into(),
            title: "Certified Kubernetes Administrator".into(),
            version: Some("1.37".into()),
            exam: ExamFacts {
                code: Some("CKA".into()),
                format: Some("performance-based".into()),
                duration_minutes: Some(120),
                ..ExamFacts::default()
            },
            enrolment: Some(Enrolment {
                track: "t1".into(),
                exam_date: Some("2027-01-20".into()),
                days_left: Some(23),
                weekly_hours: Some(8),
            }),
            modules: vec![
                OutlineModule {
                    id: "workloads".into(),
                    position: 1,
                    title: Some("Workloads".into()),
                    weight: Some(15.0),
                    lessons: vec![lesson("e1", "Pods", true), lesson("e2", "Rollouts", false)],
                },
                OutlineModule {
                    id: "networking".into(),
                    position: 2,
                    title: None,
                    weight: None,
                    lessons: vec![lesson("e3", "Services", false)],
                },
            ],
        }
    }

    #[test]
    fn the_syllabus_follows_the_curriculum_and_marks_the_place() {
        let page = CoursePage {
            course: cka(),
            signed_in: true,
            readiness: Some(61),
            ..CoursePage::default()
        };
        let html = course_screen(Locale::Portuguese, page).to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains(
            "href=\"/pt-BR/lessons/e2\" class=\"button primary large\">Continuar a aula 1.2"
        ));
        let order: Vec<_> = ["Pods", "Rollouts", "Services"]
            .iter()
            .map(|title| html.rfind(title).unwrap())
            .collect();
        assert!(order.is_sorted(), "{order:?}");
        assert!(html.contains("15% da prova") && html.contains("2. Networking"));
        assert_eq!(html.matches("você está aqui").count(), 1);
        assert_eq!(html.matches("<details open").count(), 1);
        assert!(html.contains("prova em 23 dias") && html.contains("Prontidão 61%"));
        assert!(html.contains("/pt-BR/questions?program=p1:1.37"));
        assert!(html.contains("/pt-BR/exams?program=cka"));
        assert!(html.contains("/pt-BR/tracks#kubestronaut"));
    }

    #[test]
    fn a_course_without_an_exam_counts_down_to_the_day_it_ends() {
        let mut course = cka();
        course.exam = ExamFacts::default();
        let page = CoursePage {
            course,
            signed_in: true,
            ..CoursePage::default()
        };
        let html = course_screen(Locale::Portuguese, page).to_html();
        assert!(html.contains("terminar em 23 dias") && html.contains("Terminar até"));
        assert!(!html.contains("prova em"));
    }

    #[test]
    fn visitors_see_the_course_without_goal_or_practice() {
        let mut course = cka();
        course.enrolment = None;
        course.modules[0].lessons[0].completed = false;
        let html = course_screen(
            Locale::English,
            CoursePage {
                course,
                ..CoursePage::default()
            },
        )
        .to_html();
        assert!(html.contains("Start lesson 1.1"));
        assert!(!html.contains("<form") && !html.contains("you are here"));
        assert!(!html.contains("/questions?"));
    }

    #[test]
    fn languages_and_speaking_are_courses_with_their_own_practice() {
        for (key, practice) in [
            ("english-for-tech", "/pt-BR/conversation?language=en-US"),
            ("public-speaking", "/pt-BR/speaking"),
        ] {
            let mut course = cka();
            course.key = key.into();
            course.exam = ExamFacts::default();
            let html = course_screen(
                Locale::Portuguese,
                CoursePage {
                    course,
                    signed_in: true,
                    ..CoursePage::default()
                },
            )
            .to_html();
            assert!(html.contains(practice), "{key}");
            assert!(!html.contains("/exams?"), "{key} has no mock exam");
            assert!(html.contains("Terminar até"));
        }
    }

    #[test]
    fn a_course_without_lessons_leads_to_its_practice() {
        let mut course = cka();
        course.key = "public-speaking".into();
        course.modules = vec![];
        let html = course_screen(
            Locale::Portuguese,
            CoursePage {
                course,
                signed_in: true,
                ..CoursePage::default()
            },
        )
        .to_html();
        let empty = html.find("ainda não foram escritas").unwrap();
        assert!(html[empty..].contains("/pt-BR/speaking"));
        assert!(!html.contains("publicadas neste idioma"));
    }

    #[test]
    fn the_index_groups_courses_and_puts_the_ones_in_progress_first() {
        let mut other = cka();
        other.key = "added-later".into();
        other.title = "Added later".into();
        other.enrolment = None;
        other.modules = vec![];
        let html = courses_screen(
            Locale::Portuguese,
            CoursesPage {
                courses: vec![other, cka()],
                signed_in: true,
                ..CoursesPage::default()
            },
        )
        .to_html();
        let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("{text}"));
        assert!(at("Em andamento") < at("Kubernetes e cloud native"));
        assert!(at("Kubernetes e cloud native") < at("Outros cursos"));
        assert!(html.contains("1 de 3 aulas"));
        assert!(html.contains("Continuar 1.2"));
        assert!(html.contains("data-state=\"here\"") && html.contains("data-state=\"done\""));
        assert!(html.contains("A partir dos seus documentos"));
        let empty = courses_screen(Locale::English, CoursesPage::default()).to_html();
        assert!(empty.contains("No course is published yet") && !empty.contains("<form"));
    }
}
