//! Today (the design's "Hoje"): gathers the learner's real work as session
//! candidates (cards due, the lesson in progress, each track's next lesson,
//! questions of their topics, recent mistakes, the laboratory of the topic),
//! lets `learning_domain::session_plan` fit them into the chosen time, and
//! adds what is fading from memory, the tracks and the next exams.

use super::{home, memory, notebook, tracks};
use learning_domain::session_plan::{
    self, CARD_SECONDS, Candidate, Energy, Kind, QUESTION_SECONDS, Size,
};
use learning_web::{
    Locale,
    today_page::{self, Block, Choice, Fading, TimedMock, TodayPage, TrackProgress, UpcomingExam},
};
use serde::Deserialize;
use sqlx::{PgPool, Row};
use std::collections::HashMap;

/// The choices in the address: `minutes`, `energy`, `focus` and the swapped
/// candidates in `skip`.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Query {
    minutes: Option<u16>,
    energy: Option<String>,
    focus: Option<String>,
    skip: Option<String>,
}

/// What a candidate shows once it is placed.
struct Shown {
    title: String,
    reason: String,
    href: String,
}

/// One curriculum's first daily activity and shortest available theory exam.
struct SessionPriority {
    program: String,
    edition: Option<String>,
    title: Option<String>,
    reason: Option<String>,
    retry: Option<String>,
    program_key: String,
    exam_title: Option<String>,
    exam_seconds: Option<i32>,
}

/// The longest stretch of a laboratory the plan books.
const LAB_MINUTES: u16 = 30;

/// Text a block shows for the units that fit, such as "5 cards due".
fn counted(locale: Locale, kind: &str, units: u32, label: &str) -> String {
    match (kind, locale) {
        ("review", Locale::English) => format!(
            "{units} {} due today",
            if units == 1 { "card" } else { "cards" }
        ),
        ("review", Locale::Portuguese) => format!(
            "{units} {} para revisar hoje",
            if units == 1 { "cartão" } else { "cartões" }
        ),
        ("mistakes", Locale::English) => format!(
            "Redo {units} {} from your error notebook",
            if units == 1 { "mistake" } else { "mistakes" }
        ),
        ("mistakes", Locale::Portuguese) => format!(
            "Refazer {units} {} do caderno de erros",
            if units == 1 { "erro" } else { "erros" }
        ),
        (_, Locale::English) => format!(
            "{units} {} · {label}",
            if units == 1 { "question" } else { "questions" }
        ),
        (_, Locale::Portuguese) => format!(
            "{units} {} · {label}",
            if units == 1 { "questão" } else { "questões" }
        ),
    }
}

pub(super) async fn load(
    pool: &PgPool,
    token: &str,
    locale: Locale,
    query: Query,
) -> Option<TodayPage> {
    let code = locale.code();
    let text = |english: &str, portuguese: &str| match locale {
        Locale::English => english.to_owned(),
        Locale::Portuguese => portuguese.to_owned(),
    };
    let minutes = query
        .minutes
        .filter(|minutes| session_plan::LENGTHS.contains(minutes))
        .unwrap_or(25);
    let energy = query
        .energy
        .as_deref()
        .and_then(Energy::parse)
        .unwrap_or(Energy::Normal);
    let skipped: Vec<String> = query
        .skip
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter(|id| !id.is_empty() && id.len() <= 80)
        .take(20)
        .map(str::to_owned)
        .collect();

    let home = home::load(pool, token, locale).await?;
    let tracks = tracks::listing(pool, token, locale)
        .await
        .map(|(tracks, _)| tracks)
        .unwrap_or_default();
    let focus = query.focus.filter(|focus| {
        tracks.iter().any(|track| &track.program == focus)
            || home.tracks.iter().any(|track| &track.program == focus)
    });
    let mut tx = notebook::scoped(pool, token).await.ok()?;

    // Include programs from recorded study time and the daily plan as well as explicit tracks.
    let mut ordered: Vec<_> = tracks.iter().collect();
    ordered.sort_by_key(|track| (!track.focus, track.days_left.unwrap_or(i64::MAX)));
    let mut scopes = Vec::new();
    for (program, version) in ordered
        .iter()
        .map(|t| (&t.program, &t.version))
        .chain(home.tracks.iter().map(|t| (&t.program, &t.version)))
    {
        if focus.as_ref().is_none_or(|key| key == program) && !scopes.contains(&(program, version))
        {
            scopes.push((program, version));
        }
    }
    let (programs, versions): (Vec<_>, Vec<_>) = scopes.into_iter().unzip();
    let priorities = sqlx::query(
        "SELECT program_uuid::text,edition_id::text,title,reason,retry_scenario::text,
                program_key,exam_title,exam_seconds
           FROM study_planner.session_priorities($1,$2,$3::text[]::uuid[],$4)
          ORDER BY array_position($3::text[],program_uuid::text)",
    )
    .bind(token)
    .bind(code)
    .bind(&programs)
    .bind(&versions)
    .try_map(|row| {
        Ok(SessionPriority {
            program: row.try_get("program_uuid")?,
            edition: row.try_get("edition_id")?,
            title: row.try_get("title")?,
            reason: row.try_get("reason")?,
            retry: row.try_get("retry_scenario")?,
            program_key: row.try_get("program_key")?,
            exam_title: row.try_get("exam_title")?,
            exam_seconds: row.try_get("exam_seconds")?,
        })
    })
    .fetch_all(&mut *tx)
    .await
    .ok()?;
    let mut reasons = HashMap::new();
    let mut retries = HashMap::new();
    let mut lessons: Vec<(String, String, Option<String>, bool)> = Vec::new();
    for SessionPriority {
        program,
        edition,
        title,
        reason,
        retry,
        ..
    } in &priorities
    {
        let (Some(edition), Some(title), Some(reason)) = (edition, title, reason) else {
            continue;
        };
        if reasons.contains_key(edition) {
            continue;
        }
        let explanation = match reason.as_str() {
            "practice" => text(
                "You missed a question on this topic. Review the lesson and try again.",
                "Você errou uma questão deste tema. Revise a aula e tente de novo.",
            ),
            "lab" => text(
                "Your last lab on this task earned partial or no credit. Review the steps before retrying.",
                "Você perdeu pontos nesta tarefa de laboratório. Revise os passos antes de tentar de novo.",
            ),
            "prerequisite" => text(
                "Study this prerequisite before moving on to the next topic.",
                "Estude este pré-requisito antes de avançar para o próximo tema.",
            ),
            _ => continue,
        };
        if let Some(scenario) = retry {
            retries.insert(edition.clone(), scenario.clone());
        }
        reasons.insert(edition.clone(), explanation);
        lessons.push((edition.clone(), title.clone(), Some(program.clone()), false));
    }
    if let Some(resume) = &home.resume
        && !reasons.contains_key(&resume.edition)
    {
        let track = home
            .tracks
            .iter()
            .find(|track| {
                track
                    .last
                    .as_ref()
                    .is_some_and(|last| last.edition == resume.edition)
            })
            .map(|track| track.program.clone());
        if focus.is_none() || track == focus {
            lessons.push((resume.edition.clone(), resume.title.clone(), track, true));
        }
    }
    for track in &ordered {
        if focus.as_ref().is_none_or(|key| key == &track.program)
            && let Some(next) = &track.next
            && !lessons.iter().any(|(edition, ..)| edition == &next.edition)
        {
            lessons.push((
                next.edition.clone(),
                next.title.clone(),
                Some(track.program.clone()),
                false,
            ));
        }
    }
    let editions: Vec<String> = lessons
        .iter()
        .map(|(edition, ..)| edition.clone())
        .collect();
    // Words of each lesson and the questions of its objective.
    let facts: Vec<(String, i32, i64)> = sqlx::query_as(
        "SELECT e.edition_id::text,
                coalesce(array_length(regexp_split_to_array(btrim(e.body),'\\s+'),1),0),
                (SELECT count(*) FROM assessment.approved_prompt p
                  WHERE (p.program_id,p.curriculum_version,p.objective_id,p.locale)
                       =(e.program_id,e.curriculum_version,e.objective_id,e.locale))
           FROM content.approved_edition e WHERE e.edition_id::text = ANY($1)",
    )
    .bind(&editions)
    .fetch_all(&mut *tx)
    .await
    .ok()?;
    let facts: HashMap<String, (usize, u32)> = facts
        .into_iter()
        .map(|(edition, words, questions)| {
            (
                edition,
                (
                    usize::try_from(words).unwrap_or(0),
                    u32::try_from(
                        questions.min(i64::from(super::assessment::LESSON_QUESTION_LIMIT)),
                    )
                    .unwrap_or(0),
                ),
            )
        })
        .collect();
    let retry_ids: Vec<_> = retries.values().collect();
    let labs: Vec<(String, String, String, i32)> = sqlx::query_as(
        "SELECT DISTINCT ON (edition_id) edition_id::text,id::text,title,ttl_seconds
           FROM simulation.lesson_lab WHERE edition_id::text=ANY($1)
          ORDER BY edition_id,(id::text=ANY($2)) DESC,title,id",
    )
    .bind(&editions)
    .bind(&retry_ids)
    .fetch_all(&mut *tx)
    .await
    .ok()?;
    // Lessons whose cards are overdue (forgetting) or due within two days
    // (cooling), by their latest review.
    let fading: Vec<(String, String, bool)> = sqlx::query_as(
        "WITH latest AS (
           SELECT DISTINCT ON (r.card_id) r.card_id,r.due_at FROM memory.review r
            ORDER BY r.card_id,r.sequence DESC)
         SELECT c.edition_id::text,e.title,min(l.due_at)<now()
           FROM memory.card c JOIN latest l ON l.card_id=c.id
           JOIN content.approved_edition e ON e.edition_id=c.edition_id
           JOIN catalog.public_program p ON p.program_id=e.program_id
          WHERE ($1::text IS NULL OR p.public_id::text=$1) AND l.due_at<now()+interval '2 days'
          GROUP BY c.edition_id,e.title ORDER BY min(l.due_at) LIMIT 3",
    )
    .bind(focus.as_deref())
    .fetch_all(&mut *tx)
    .await
    .unwrap_or_default();
    let due = match focus.as_deref() {
        Some(program) => memory::due_assignments(&mut tx, Some(program), true, 60)
            .await
            .ok()?
            .len() as u32,
        None => u32::try_from(home.cards.due).unwrap_or(0),
    };
    tx.commit().await.ok()?;

    let mut candidates = Vec::new();
    let mut shown: HashMap<String, (String, Shown)> = HashMap::new();
    if due > 0 {
        candidates.push(Candidate {
            id: "review".into(),
            kind: Kind::Review,
            size: Size::Units {
                count: due,
                seconds: CARD_SECONDS,
            },
            track: None,
        });
        let reason = match fading.as_slice() {
            [] => text(
                "Reviewing before a card is due keeps the memory firm.",
                "Revisar antes de vencer mantém a memória firme.",
            ),
            [one] => format!(
                "{} {}",
                one.1,
                text("is fading from your memory.", "está saindo da sua memória.")
            ),
            [one, two, ..] => format!(
                "{} {} {} {}",
                one.1,
                text("and", "e"),
                two.1,
                text(
                    "are fading from your memory.",
                    "estão saindo da sua memória."
                )
            ),
        };
        shown.insert(
            "review".into(),
            (
                "review".into(),
                Shown {
                    title: String::new(),
                    reason,
                    href: format!("/{code}/reviews"),
                },
            ),
        );
    }
    let days_of = |track: &Option<String>| {
        track
            .as_ref()
            .and_then(|program| tracks.iter().find(|t| &t.program == program))
            .and_then(|t| t.days_left)
            .filter(|days| *days >= 0)
    };
    for (edition, title, track, in_progress) in &lessons {
        let (words, questions) = facts.get(edition).copied().unwrap_or((0, 0));
        let reading = u16::try_from(learning_web::reading_minutes(words)).unwrap_or(u16::MAX);
        let studied = home
            .resume
            .as_ref()
            .filter(|resume| &resume.edition == edition)
            .map(|resume| u16::try_from(resume.seconds / 60).unwrap_or(0))
            .unwrap_or(0);
        let left = reading.saturating_sub(studied).max(5);
        let id = format!("lesson:{edition}");
        candidates.push(Candidate {
            id: id.clone(),
            kind: Kind::Lesson,
            size: Size::Fixed {
                minutes: left,
                min: 5,
            },
            track: track.clone(),
        });
        let mut reason = if let Some(reason) = reasons.get(edition) {
            reason.clone()
        } else if *in_progress {
            format!(
                "{} {left} min.",
                text(
                    "You stopped here; about",
                    "Você parou aqui; faltam cerca de"
                )
            )
        } else {
            text("The next lesson of the track.", "A próxima aula da trilha.")
        };
        if let Some(days) = days_of(track) {
            reason.push_str(&format!(
                " {} {days} {}.",
                text("Exam in", "Prova em"),
                text("days", "dias")
            ));
        }
        let title = if *in_progress {
            format!(
                "{} · {title}",
                text("Continue the lesson", "Continuar a aula")
            )
        } else {
            title.clone()
        };
        shown.insert(
            id,
            (
                "lesson".into(),
                Shown {
                    title,
                    reason,
                    href: format!("/{code}/lessons/{edition}"),
                },
            ),
        );
        if questions > 0 {
            let id = format!("practice:{edition}");
            candidates.push(Candidate {
                id: id.clone(),
                kind: Kind::Practice,
                size: Size::Units {
                    count: questions,
                    seconds: QUESTION_SECONDS,
                },
                track: track.clone(),
            });
            let reason = reasons.get(edition).cloned().unwrap_or_else(|| {
                text(
                    "Questions on the topic you are studying, with the key after each one.",
                    "Questões do tema que você está estudando, com gabarito depois de cada uma.",
                )
            });
            shown.insert(
                id,
                (
                    "practice".into(),
                    Shown {
                        title: title_of(edition, &lessons),
                        reason,
                        href: format!("/{code}/lessons/{edition}#lesson-questions"),
                    },
                ),
            );
        }
    }
    // The retry scenario must still be approved for this objective.
    lessons.sort_by_key(|(edition, ..)| !retries.contains_key(edition));
    for (edition, _, track, _) in &lessons {
        let Some((_, scenario, title, ttl)) = labs.iter().find(|lab| &lab.0 == edition) else {
            continue;
        };
        let length = u16::try_from(ttl.div_euclid(60) + i32::from(ttl.rem_euclid(60) != 0))
            .unwrap_or(LAB_MINUTES)
            .clamp(1, LAB_MINUTES);
        let id = format!("lab:{scenario}@{edition}");
        candidates.push(Candidate {
            id: id.clone(),
            kind: Kind::Lab,
            size: Size::Fixed {
                minutes: length,
                min: length,
            },
            track: track.clone(),
        });
        shown.insert(
            id,
            (
                "lab".into(),
                Shown {
                    title: format!("Lab: {title}"),
                    reason: if retries.get(edition) == Some(scenario) {
                        text(
                            "Retry the lab where you lost points and check the new score.",
                            "Refaça o laboratório em que perdeu pontos e confira a nova nota.",
                        )
                    } else {
                        text(
                            "The laboratory of the lesson's topic, graded automatically.",
                            "O laboratório do tema da aula, com correção automática.",
                        )
                    },
                    href: format!("/{code}/lessons/{edition}/labs#lab-{scenario}"),
                },
            ),
        );
    }
    let mistakes = u32::try_from(home.mistakes.len()).unwrap_or(0);
    if mistakes > 0 && focus.is_none() {
        candidates.push(Candidate {
            id: "mistakes".into(),
            kind: Kind::Practice,
            size: Size::Units {
                count: mistakes,
                seconds: QUESTION_SECONDS,
            },
            track: None,
        });
        shown.insert(
            "mistakes".into(),
            (
                "mistakes".into(),
                Shown {
                    title: String::new(),
                    reason: text(
                        "Recent mistakes are what pays most to redo.",
                        "Erros recentes são o que mais rende refazer.",
                    ),
                    href: format!("/{code}/mistakes"),
                },
            ),
        );
    }

    let planned = session_plan::plan(minutes, energy, focus.as_deref(), &candidates, &skipped);
    let timed_mock = priorities.iter().find_map(|suggestion| {
        let seconds = u32::try_from(suggestion.exam_seconds?).ok()?;
        let key = &suggestion.program_key;
        let duration = session_plan::timed_alternative(minutes, energy, &planned, seconds)?;
        Some(TimedMock {
            title: suggestion.exam_title.clone()?,
            minutes: duration,
            href: format!("/{code}/exams?program={key}#available-exams"),
        })
    });
    // The guided session runs this plan, frozen in its address.
    let start = (!planned.is_empty()).then(|| {
        let mut url = url::form_urlencoded::Serializer::new(String::new());
        url.append_pair("plan", &session_plan::encode(&planned));
        url.append_pair("minutes", &minutes.to_string());
        url.append_pair("energy", energy.as_str());
        if let Some(focus) = &focus {
            url.append_pair("focus", focus);
        }
        format!("/{code}/session?{}", url.finish())
    });
    let blocks = planned
        .into_iter()
        .filter_map(|block| {
            let (
                kind,
                Shown {
                    title,
                    reason,
                    href,
                },
            ) = shown.remove(&block.id)?;
            let title = match (kind.as_str(), block.units) {
                ("review" | "mistakes", Some(units)) => counted(locale, &kind, units, ""),
                ("practice", Some(units)) => counted(locale, "practice", units, &title),
                _ => title,
            };
            let mut swapped = skipped.clone();
            swapped.push(block.id.clone());
            Some(Block {
                kind: match block.kind {
                    Kind::Review => "review",
                    Kind::Lesson => "lesson",
                    Kind::Lab => "lab",
                    Kind::Practice => "practice",
                }
                .into(),
                minutes: block.minutes,
                title,
                reason,
                href,
                swap: today_page::address(
                    locale,
                    minutes,
                    energy.as_str(),
                    focus.as_deref(),
                    &swapped,
                ),
            })
        })
        .collect();

    let mut progress: Vec<TrackProgress> = tracks
        .iter()
        .map(|track| TrackProgress {
            title: track.title.clone(),
            href: track.next.as_ref().map_or_else(
                || format!("/{code}/tracks"),
                |next| format!("/{code}/lessons/{}", next.edition),
            ),
            percent: track.readiness.unwrap_or_else(|| {
                u8::try_from(
                    (100 * track.completed)
                        .checked_div(track.lessons)
                        .unwrap_or(0),
                )
                .unwrap_or(100)
            }),
        })
        .collect();
    // Programs studied without a track of their own still show their progress.
    let mut focuses: Vec<Choice> = tracks
        .iter()
        .map(|track| Choice {
            key: track.program.clone(),
            label: track.title.clone(),
        })
        .collect();
    for studied in &home.tracks {
        if tracks.iter().any(|track| track.program == studied.program) {
            continue;
        }
        progress.push(TrackProgress {
            title: studied.name.clone(),
            href: studied.last.as_ref().map_or_else(
                || format!("/{code}/programs/{}", studied.program),
                |last| format!("/{code}/lessons/{}", last.edition),
            ),
            percent: u8::try_from(
                (100 * studied.completed)
                    .checked_div(studied.lessons)
                    .unwrap_or(0),
            )
            .unwrap_or(100),
        });
        focuses.push(Choice {
            key: studied.program.clone(),
            label: studied.name.clone(),
        });
    }
    let mut exams: Vec<UpcomingExam> = tracks
        .iter()
        .filter_map(|track| {
            let days = track.days_left.filter(|days| *days >= 0)?;
            Some(UpcomingExam {
                title: track.title.clone(),
                days_left: days,
                readiness: track.readiness,
                href: format!("/{code}/tracks"),
            })
        })
        .collect();
    exams.sort_by_key(|exam| exam.days_left);
    Some(TodayPage {
        today: learning_web::home_page::parse_date(&home.today),
        minutes,
        energy: energy.as_str().into(),
        focus,
        focuses,
        blocks,
        skipped,
        start,
        timed_mock,
        fading: fading
            .into_iter()
            .map(|(edition, title, forgetting)| Fading {
                title,
                href: format!("/{code}/lessons/{edition}"),
                forgetting,
            })
            .collect(),
        tracks: progress,
        exams,
        programs: Vec::new(),
        can_manage: false,
        can_review: false,
    })
}

/// A lesson's title among the candidates.
fn title_of(edition: &str, lessons: &[(String, String, Option<String>, bool)]) -> String {
    lessons
        .iter()
        .find(|(id, ..)| id == edition)
        .map(|(_, title, ..)| title.clone())
        .unwrap_or_default()
}
