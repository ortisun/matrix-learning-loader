//! Tracks (ADR 0035): courses grouped under one goal, in study order. The
//! groups come from `learning_domain::course`; the courses, their lessons and
//! the learner's progress come from the catalog. This module also keeps the
//! exam line and the types of the learner's course goals (ADR 0020).

use crate::{
    Locale,
    courses_page::{Course, countdown, lesson_count, matrix},
};
use learning_domain::{authoring::ExamFacts, course::TRACKS};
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

impl PersonalTrack {
    pub fn card_label(&self, locale: Locale) -> &'static str {
        if self.cards == 1 {
            locale.text("card", "cartão")
        } else {
            locale.text("cards", "cartões")
        }
    }
}

pub fn tracks_screen(locale: Locale, courses: Vec<Course>) -> AnyView {
    let code = locale.code();
    let groups: Vec<_> = TRACKS
        .iter()
        .filter_map(|track| {
            let listed: Vec<_> = track
                .courses
                .iter()
                .filter_map(|key| courses.iter().find(|course| course.key == *key))
                .collect();
            (listed.len() > 1).then_some((track, listed))
        })
        .collect();
    let index = groups
        .iter()
        .map(|(track, listed)| {
            view! {
                <li><a href=format!("#{}", track.key)>{locale.text(track.title_en, track.title_pt)}</a>
                    <span>{format!("{} {}", listed.len(), locale.text("courses", "cursos"))}</span></li>
            }
        })
        .collect_view();
    let empty = groups.is_empty();
    let sections = groups
        .into_iter()
        .map(|(track, listed)| {
            let lessons: usize = listed.iter().map(|course| course.lessons().count()).sum();
            let done: usize = listed.iter().map(|course| course.completed()).sum();
            // The course to work on now: the first in order with lessons left.
            let current = listed
                .iter()
                .position(|course| course.next().is_some())
                .filter(|_| done > 0 || listed.iter().any(|course| course.taking()));
            let rows = listed
                .iter()
                .enumerate()
                .map(|(index, course)| {
                    let when = countdown(locale, course);
                    view! {
                        <li data-here=(current == Some(index)).then_some("true")>
                            <div class="course-name">
                                <h3><a href=course.href(locale)>{course.title.clone()}</a></h3>
                                <p>{lesson_count(locale, course)}
                                    {when.map(|when| view! { <span class="course-when">{when}</span> })}</p>
                            </div>
                            {matrix(course)}
                        </li>
                    }
                })
                .collect_view();
            view! {
                <section class="track" id=track.key aria-labelledby=format!("{}-title", track.key)>
                    <header>
                        <h2 id=format!("{}-title", track.key)>{locale.text(track.title_en, track.title_pt)}</h2>
                        <p>{locale.text(track.goal_en, track.goal_pt)}</p>
                        <p class="track-total">{if done == 0 {
                            format!("{lessons} {}", locale.text("lessons", "aulas"))
                        } else {
                            format!("{done} {} {lessons} {}", locale.text("of", "de"), locale.text("lessons completed", "aulas concluídas"))
                        }}</p>
                    </header>
                    <ol class="track-courses">{rows}</ol>
                </section>
            }
        })
        .collect_view();
    view! {
        <div class="page tracks">
            <header class="page-title">
                <h1>{locale.text("Tracks", "Trilhas")}</h1>
                <p>{locale.text(
                    "A track groups courses that lead to the same goal, in the order that makes each one easier. A course counts in every track it belongs to.",
                    "Uma trilha agrupa cursos que levam ao mesmo objetivo, na ordem que facilita cada um. Um curso conta em todas as trilhas de que faz parte.")}</p>
            </header>
            {if empty {
                view! { <p class="empty">{locale.text(
                    "No track has two published courses yet.",
                    "Nenhuma trilha tem dois cursos publicados ainda.")}" "
                    <a href=format!("/{code}/courses")>{locale.text("See the courses", "Ver os cursos")}</a></p> }.into_any()
            } else {
                view! {
                    <div class="tracks-body">
                        <nav class="tracks-index" aria-label=locale.text("Tracks", "Trilhas")><ul>{index}</ul></nav>
                        <div>{sections}</div>
                    </div>
                }.into_any()
            }}
        </div>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::courses_page::tests::cka;

    #[test]
    fn a_track_lists_its_published_courses_in_study_order() {
        let mut kcna = cka();
        kcna.key = "kcna".into();
        kcna.title = "KCNA".into();
        kcna.enrolment = None;
        for lesson in kcna
            .modules
            .iter_mut()
            .flat_map(|module| &mut module.lessons)
        {
            lesson.completed = true;
        }
        let html = tracks_screen(Locale::Portuguese, vec![cka(), kcna]).to_html();
        assert!(!html.contains("<script") && !html.contains("<form"));
        let track = &html[html.find("id=\"kubestronaut\"").unwrap()..];
        assert!(
            track.find("KCNA").unwrap() < track.find("Certified Kubernetes Administrator").unwrap()
        );
        assert!(track.contains("4 de 6 aulas concluídas"));
        assert!(track.contains("prova em 23 dias"));
        assert!(
            !html.contains("CNPI"),
            "a track without its courses is not offered"
        );
        // The finished course is behind; the marked one is where to continue.
        let here = html.find("data-here=\"true\"").unwrap();
        assert!(
            html[here..]
                .find("Certified Kubernetes Administrator")
                .unwrap()
                < 400
        );
        assert!(
            tracks_screen(Locale::English, vec![cka()])
                .to_html()
                .contains("No track has two published courses yet.")
        );
    }

    #[test]
    fn exam_lines_read_the_facts_of_the_inventory() {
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
        assert_eq!(exam_summary(Locale::English, &ExamFacts::default()), None);
    }
}
