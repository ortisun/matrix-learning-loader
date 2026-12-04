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
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TracksPage {
    pub tracks: Vec<Track>,
    pub programs: Vec<ProgramChoice>,
    /// A fresh id for the create form, so a repeated submission is harmless.
    #[serde(default)]
    pub request: String,
    #[serde(default)]
    pub csrf: String,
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

fn track_card(locale: Locale, track: Track) -> AnyView {
    let code = locale.code();
    let percent = (track.lessons > 0).then(|| 100 * track.completed / track.lessons);
    let summary = exam_summary(locale, &track.exam);
    let when = countdown(locale, &track);
    let concurso = track.kind == "concurso";
    let kind = if concurso {
        locale.text("Public-service exam", "Concurso")
    } else {
        locale.text("Certification", "Certificação")
    };
    view! {
        <li class="track-card" data-focus=track.focus.to_string()>
            <header>
                <p class="track-kind">{format!("{kind} · {when}")}</p>
                <h2>{track.title.clone()}<small>{format!(" {}", track.version)}</small></h2>
                {track.focus.then(|| view! {
                    <span class="track-focus">{locale.text("Study plan focus", "Foco do plano de estudos")}</span>
                })}
            </header>
            <dl class="track-facts">
                <div><dt>{locale.text("Readiness", "Prontidão")}</dt>
                    <dd>{track.readiness.map_or("—".to_owned(), |value| format!("{value}%"))}</dd></div>
                <div><dt>{locale.text("Lessons completed", "Aulas concluídas")}</dt>
                    <dd>{format!("{} / {}", track.completed, track.lessons)}</dd></div>
                {track.weekly_hours.map(|hours| view! {
                    <div><dt>{locale.text("Weekly hours", "Horas por semana")}</dt><dd>{hours}</dd></div>
                })}
            </dl>
            {percent.map(|percent| view! {
                <span class="track-bar" aria-hidden="true"><span style=format!("width:{percent}%")></span></span>
            })}
            {summary.map(|summary| view! { <p class="track-exam">{summary}</p> })}
            <div class="track-actions">
                {track.next.map(|next| view! {
                    <a class="track-next" href=format!("/{code}/lessons/{}", next.edition)>
                        {locale.text("Next:", "Próximo:")}" "{next.title}
                    </a>
                })}
                {concurso.then(|| view! {
                    <a class="track-questions" href=format!("/{code}/questions?program={}:{}", track.program, track.version)>
                        {locale.text("Question bank", "Caderno de questões")}
                    </a>
                })}
                {(!track.focus).then(|| view! {
                    <a href=format!("/{code}/study-plan")>{locale.text("Make it the plan's focus", "Usar como foco do plano")}</a>
                })}
                <form method="post" action=format!("/{code}/tracks/{}/archive", track.track)>
                    <input type="hidden" name="csrf" value=track.archive_csrf/>
                    <button type="submit" class="track-archive">{locale.text("Archive", "Arquivar")}</button>
                </form>
            </div>
        </li>
    }
    .into_any()
}

pub fn tracks_screen(locale: Locale, page: TracksPage) -> AnyView {
    let code = locale.code();
    let TracksPage {
        tracks,
        programs,
        request,
        csrf,
    } = page;
    let empty = tracks.is_empty();
    view! {
        <article class="tracks">
            <header class="tracks-heading">
                <h1>{locale.text("Tracks", "Trilhas")}</h1>
                <p>{locale.text(
                    "Each goal with its exam, readiness and next step.",
                    "Cada objetivo com a sua prova, a prontidão e o próximo passo.")}</p>
            </header>
            {if empty {
                view! { <p class="tracks-empty">{locale.text(
                    "No tracks yet. Add the certification you are preparing for.",
                    "Nenhuma trilha ainda. Adicione a certificação que você está preparando.")}</p> }.into_any()
            } else {
                view! { <ul class="track-list">{tracks.into_iter().map(|track| track_card(locale, track)).collect_view()}</ul> }.into_any()
            }}
            <section class="track-new" aria-labelledby="track-new-title">
                <h2 id="track-new-title">{locale.text("Add or update a track", "Criar ou atualizar uma trilha")}</h2>
                <form method="post" action=format!("/{code}/tracks")>
                    <input type="hidden" name="csrf" value=csrf/>
                    <input type="hidden" name="request" value=request/>
                    <label for="track-program">{locale.text("Certification", "Certificação")}</label>
                    <select id="track-program" name="program" required>
                        {programs.into_iter().map(|choice| view! {
                            <option value=format!("{}:{}", choice.program, choice.version)>
                                {format!("{} — {}", choice.title, choice.version)}
                            </option>
                        }).collect_view()}
                    </select>
                    <label for="track-date">{locale.text("Exam date", "Data da prova")}</label>
                    <input id="track-date" type="date" name="exam_date"/>
                    <label for="track-hours">{locale.text("Hours per week", "Horas por semana")}</label>
                    <input id="track-hours" type="number" name="weekly_hours" min="1" max="80"/>
                    <button type="submit">{locale.text("Save track", "Salvar trilha")}</button>
                </form>
            </section>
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
                programs: vec![ProgramChoice {
                    program: "p1".into(),
                    title: "CKA".into(),
                    version: "1.37".into(),
                }],
                request: "r1".into(),
                csrf: "c1".into(),
            },
        )
        .to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("Certificação · em 23 dias"));
        assert!(html.contains("Prova prática · 2 h · aprovação 66%"));
        assert!(html.contains(">78%<") && html.contains("1 / 4"));
        assert!(html.contains("Foco do plano de estudos"));
        assert!(!html.contains("Usar como foco do plano"));
        assert!(html.contains("href=\"/pt-BR/lessons/e2\"") && html.contains("Rolling updates"));
        assert!(html.contains("action=\"/pt-BR/tracks/t1/archive\""));
        assert!(html.contains("value=\"p1:1.37\""));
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
        assert!(html.contains("Concurso · em 23 dias"));
        assert!(html.contains("href=\"/pt-BR/questions?program=p1:1.37\""));
        let mut undated = track(false);
        undated.exam_date = None;
        undated.days_left = None;
        assert_eq!(countdown(Locale::English, &undated), "no date");
    }
}
