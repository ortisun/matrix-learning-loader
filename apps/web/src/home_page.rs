//! Learner home ("Painel"): readiness, study time, streak, flashcards, tracks,
//! exam scores, domain progress, what to review and where to resume. Every
//! figure comes from `workspace.home_dashboard` or the readiness evaluation;
//! a part without evidence says so instead of showing an estimate.

use crate::{Link, Locale};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyDay {
    pub date: String,
    pub seconds: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub today: i64,
    pub last_30: i64,
    pub previous_30: i64,
    pub streak: i64,
    pub best_streak: i64,
    pub active_days: i64,
    #[serde(default)]
    pub days: Vec<StudyDay>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cards {
    pub due: i64,
    pub total: i64,
    pub reviews_30: i64,
    pub again_30: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonRef {
    pub edition: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub program: String,
    pub name: String,
    pub version: String,
    pub focus: bool,
    pub lessons: i64,
    pub started: i64,
    /// Lessons the learner marked as completed (filled in by the server).
    #[serde(default)]
    pub completed: i64,
    #[serde(default)]
    pub last: Option<LessonRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Domain {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub weight: Option<f64>,
    pub lessons: i64,
    pub started: i64,
    #[serde(default)]
    pub earned: Option<f64>,
    #[serde(default)]
    pub possible: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExamScore {
    pub title: String,
    pub submitted_at: String,
    pub score: f64,
    pub maximum: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Resume {
    pub edition: String,
    pub title: String,
    pub program_name: String,
    #[serde(default)]
    pub seconds: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ActiveLab {
    pub id: String,
    pub title: String,
    pub state: String,
    pub expires_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mistake {
    pub id: String,
    pub question: String,
    #[serde(default)]
    pub category: Option<String>,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default)]
    pub target_date: Option<String>,
    pub daily_minutes: i64,
}

/// Readiness of the focus program, from the readiness evaluation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadinessSummary {
    pub title: String,
    /// 0–100, absent until coverage and every signal reach their minimum.
    pub percent: Option<u8>,
    pub assessed: u32,
    pub total: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct HomeDashboard {
    pub today: String,
    pub study: Study,
    pub cards: Cards,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub domains: Vec<Domain>,
    #[serde(default)]
    pub exams: Vec<ExamScore>,
    #[serde(default)]
    pub resume: Option<Resume>,
    #[serde(default)]
    pub lab: Option<ActiveLab>,
    #[serde(default)]
    pub mistakes: Vec<Mistake>,
    #[serde(default)]
    pub plan: Option<Plan>,
    #[serde(skip_deserializing, default)]
    pub readiness: Option<ReadinessSummary>,
    #[serde(skip_deserializing, default)]
    pub programs: Vec<Link>,
    #[serde(skip_deserializing, default)]
    pub can_manage: bool,
    #[serde(skip_deserializing, default)]
    pub can_review: bool,
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn parse_date(value: &str) -> Option<i64> {
    let mut parts = value.get(..10)?.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    Some(days_from_civil(year, month, day))
}

/// Monday is 0.
fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

const WEEKDAYS: [(&str, &str); 7] = [
    ("Monday", "segunda"),
    ("Tuesday", "terça"),
    ("Wednesday", "quarta"),
    ("Thursday", "quinta"),
    ("Friday", "sexta"),
    ("Saturday", "sábado"),
    ("Sunday", "domingo"),
];
const MONTHS: [(&str, &str); 12] = [
    ("January", "janeiro"),
    ("February", "fevereiro"),
    ("March", "março"),
    ("April", "abril"),
    ("May", "maio"),
    ("June", "junho"),
    ("July", "julho"),
    ("August", "agosto"),
    ("September", "setembro"),
    ("October", "outubro"),
    ("November", "novembro"),
    ("December", "dezembro"),
];

/// "Wednesday, December 2" / "quarta, 2 de dezembro".
pub fn long_date(locale: Locale, days: i64) -> String {
    let (_, month, day) = civil_from_days(days);
    let (english_day, portuguese_day) = WEEKDAYS[weekday(days) as usize];
    let (english_month, portuguese_month) = MONTHS[(month - 1) as usize];
    match locale {
        Locale::English => format!("{english_day}, {english_month} {day}"),
        Locale::Portuguese => format!("{portuguese_day}, {day} de {portuguese_month}"),
    }
}

/// "41h 20m", "35m".
pub fn hours(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    if minutes < 60 {
        format!("{minutes}m")
    } else {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    }
}

/// Percentage change between two periods, absent when the earlier one is empty.
pub fn change(current: i64, previous: i64) -> Option<i64> {
    (previous > 0).then(|| ((current - previous) * 100 + previous / 2).div_euclid(previous))
}

fn ratio(part: f64, whole: f64) -> Option<u8> {
    (whole > 0.0).then(|| ((part / whole) * 100.0).round().clamp(0.0, 100.0) as u8)
}

/// Heat level 0–4 for active seconds on one day.
pub fn level(seconds: i64) -> u8 {
    match seconds {
        ..=59 => 0,
        60..=899 => 1,
        900..=1799 => 2,
        1800..=3599 => 3,
        _ => 4,
    }
}

fn tone(percent: u8) -> &'static str {
    match percent {
        70.. => "good",
        60..=69 => "fair",
        _ => "low",
    }
}

fn domain_label(domain: &Domain) -> String {
    match domain
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
    {
        Some(title) => title.to_owned(),
        None => {
            let words = domain.id.replace(['-', '_'], " ");
            let mut characters = words.chars();
            characters
                .next()
                .map(|first| first.to_uppercase().chain(characters).collect())
                .unwrap_or_default()
        }
    }
}

const ICON_ARROW: &str = "M5 12h14M13 6l6 6-6 6";
const ICON_UP: &str = "M4 16l6-6 4 4 6-6M14 8h6v6";

fn kpi(label: String, value: String, detail: AnyView) -> AnyView {
    view! {
        <div class="home-kpi">
            <span class="home-kpi-label">{label}</span>
            <span class="home-kpi-value">{value}</span>
            {detail}
        </div>
    }
    .into_any()
}

fn header(locale: Locale, home: &HomeDashboard, today: Option<i64>) -> AnyView {
    let focus = home.tracks.iter().find(|track| track.focus);
    let headline = match (&home.readiness, focus) {
        (Some(ReadinessSummary { percent: Some(percent), .. }), Some(track)) => view! {
            {format!("{} ", locale.text("Hello. Your", "Olá. Seu"))}
            <a class="home-track-link" href=track_href(locale, track)>{track.name.clone()}</a>
            {format!(" {} ", locale.text("is", "está"))}
            <span class="home-accent">{format!("{percent}% {}", locale.text("ready", "pronto"))}</span>"."
        }
        .into_any(),
        (_, Some(track)) => view! {
            {format!("{} ", locale.text("Hello. Let's keep going with", "Olá. Vamos seguir com"))}
            <a class="home-accent" href=track_href(locale, track)>{track.name.clone()}</a>"."
        }
        .into_any(),
        _ => locale.text("Hello. Pick a track to begin.", "Olá. Escolha uma trilha para começar.").into_any(),
    };
    let target = home
        .plan
        .as_ref()
        .and_then(|plan| plan.target_date.as_deref())
        .and_then(parse_date)
        .zip(today)
        .map(|(target, today)| target - today);
    let goal = home
        .plan
        .as_ref()
        .map(|plan| plan.daily_minutes)
        .filter(|minutes| *minutes > 0);
    let mut notes = Vec::new();
    if let Some(days) = target {
        notes.push(match days {
            ..=-1 => locale
                .text("Your target date has passed.", "A data-alvo já passou.")
                .to_owned(),
            0 => locale
                .text("Your target date is today.", "Sua data-alvo é hoje.")
                .to_owned(),
            1 => locale
                .text(
                    "1 day to your target date.",
                    "Falta 1 dia para a data-alvo.",
                )
                .to_owned(),
            days => format!(
                "{} {days} {}",
                locale.text("", "Faltam"),
                locale.text("days to your target date.", "dias para a data-alvo.")
            )
            .trim()
            .to_owned(),
        });
    }
    if let Some(goal) = goal {
        notes.push(format!(
            "{} {} {} {goal} min.",
            locale.text("Today:", "Hoje:"),
            hours(home.study.today),
            locale.text("of", "de")
        ));
    }
    let resume = home
        .resume
        .as_ref()
        .map(|resume| resume.edition.clone())
        .or_else(|| focus.and_then(|track| track.last.as_ref().map(|last| last.edition.clone())));
    let action = match (resume, focus) {
        (Some(edition), _) => Some((
            format!("/{}/lessons/{edition}", locale.code()),
            locale.text("Continue lesson", "Continuar aula"),
        )),
        (None, Some(track)) => Some((
            format!("/{}/programs/{}", locale.code(), track.program),
            locale.text("Open track", "Abrir trilha"),
        )),
        (None, None) => None,
    };
    view! {
        <header class="home-head">
            <div>
                {today.map(|today| view! { <p class="home-date">{long_date(locale, today)}</p> })}
                <h1>{headline}</h1>
                {(!notes.is_empty()).then(|| view! { <p class="home-lead">{notes.join(" ")}</p> })}
            </div>
            {action.map(|(href, label)| view! {
                <a class="home-primary" href=href>{label}
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d=ICON_ARROW></path></svg></a>
            })}
        </header>
    }
    .into_any()
}

fn indicators(locale: Locale, home: &HomeDashboard) -> AnyView {
    let readiness = match &home.readiness {
        Some(summary) => {
            let value = summary.percent.map_or_else(|| "—".to_owned(), |percent| format!("{percent}%"));
            let filled = summary.percent.map_or(0, |percent| (usize::from(percent) * 24 + 50) / 100);
            let detail = view! {
                <div class="home-segments" aria-hidden="true">
                    {(0..24).map(|index| view! { <span class:on=index < filled></span> }).collect_view()}
                </div>
                <span class="home-kpi-note">{match summary.percent {
                    Some(_) => format!("{} {} {} {}", summary.assessed, locale.text("of", "de"), summary.total,
                        locale.text("objectives with evidence", "objetivos com evidência")),
                    None => format!("{} · {} {} {}", locale.text("Not enough evidence yet", "Evidência ainda insuficiente"),
                        summary.assessed, locale.text("of", "de"), summary.total),
                }}</span>
            }
            .into_any();
            kpi(format!("{} {}", locale.text("Readiness ·", "Prontidão ·"), summary.title), value, detail)
        }
        None => kpi(
            locale.text("Readiness", "Prontidão").to_owned(),
            "—".to_owned(),
            view! { <a class="home-kpi-note" href=format!("/{}/readiness", locale.code())>
                {locale.text("No readiness profile for this track yet", "Ainda sem perfil de prontidão para esta trilha")}</a> }
            .into_any(),
        ),
    };
    let study = &home.study;
    let delta = change(study.last_30, study.previous_30);
    let hours_detail = match delta {
        Some(delta) => {
            let rising = delta >= 0;
            view! {
            <span class="home-kpi-note" class:up=rising>
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d=ICON_UP></path></svg>
                {format!("{}{delta}% {}", if delta >= 0 { "+" } else { "" },
                    locale.text("vs the previous 30 days", "sobre os 30 dias anteriores"))}
            </span>
            }
            .into_any()
        }
        None => view! { <span class="home-kpi-note">{locale.text("Active time measured on lessons", "Tempo ativo medido nas aulas")}</span> }.into_any(),
    };
    let goal = home
        .plan
        .as_ref()
        .map(|plan| plan.daily_minutes)
        .filter(|minutes| *minutes > 0);
    let streak_note = match goal {
        Some(goal) => format!(
            "{} {} {} · {} {goal} min",
            locale.text("Best:", "Recorde:"),
            study.best_streak,
            locale.text("days", "dias"),
            locale.text("daily goal", "meta diária")
        ),
        None => format!(
            "{} {} {}",
            locale.text("Best:", "Recorde:"),
            study.best_streak,
            locale.text("days", "dias")
        ),
    };
    let day_word = |count: i64| {
        if count == 1 {
            locale.text("day", "dia")
        } else {
            locale.text("days", "dias")
        }
    };
    let cards = &home.cards;
    let retention = ratio(
        (cards.reviews_30 - cards.again_30) as f64,
        cards.reviews_30 as f64,
    );
    let cards_note = if cards.total == 0 {
        locale
            .text("No flashcards yet", "Nenhum cartão ainda")
            .to_owned()
    } else {
        format!(
            "{} {} · ~{} min",
            cards.due,
            locale.text("due now", "vencem agora"),
            cards.due * 2
        )
    };
    view! {
        <section class="home-kpis" aria-label=locale.text("Key indicators", "Indicadores principais")>
            {readiness}
            {kpi(locale.text("Study time · 30 days", "Horas de estudo · 30 dias").to_owned(), hours(study.last_30), hours_detail)}
            {kpi(locale.text("Study streak", "Sequência de estudo").to_owned(),
                format!("{} {}", study.streak, day_word(study.streak)),
                view! { <span class="home-kpi-note">{streak_note}</span> }.into_any())}
            {kpi(locale.text("Flashcard retention", "Retenção nos flashcards").to_owned(),
                retention.map_or_else(|| "—".to_owned(), |value| format!("{value}%")),
                view! { <a class="home-kpi-note" href=format!("/{}/reviews", locale.code())>{cards_note}</a> }.into_any())}
        </section>
    }
    .into_any()
}

/// Where a track's name leads: the lesson the learner is on in that track, or
/// the program outline before the first lesson.
fn track_href(locale: Locale, track: &Track) -> String {
    match &track.last {
        Some(last) => format!("/{}/lessons/{}", locale.code(), last.edition),
        None => format!("/{}/programs/{}", locale.code(), track.program),
    }
}

fn tracks(locale: Locale, home: &HomeDashboard) -> AnyView {
    let cards = home
        .tracks
        .iter()
        .map(|track| {
            let percent = ratio(track.completed as f64, track.lessons as f64).unwrap_or(0);
            let href = track_href(locale, track);
            view! {
                <a class="home-track" class:focus=track.focus href=href>
                    <span class="home-track-kind">
                        <span>{format!("{} {}", locale.text("Curriculum", "Currículo"), track.version)}</span>
                        {track.focus.then(|| view! { <span class="home-track-badge">{locale.text("current focus", "foco atual")}</span> })}
                    </span>
                    <span class="home-track-name">{track.name.clone()}</span>
                    <span class="home-progress">
                        <span class="home-bar" aria-hidden="true"><span style=format!("width:{percent}%")></span></span>
                        {format!("{} {} {} {} · {} {}", track.completed, locale.text("of", "de"), track.lessons,
                            locale.text("completed", "concluídas"), track.started, locale.text("started", "iniciadas"))}
                    </span>
                    <span class="home-track-next">{match &track.last {
                        Some(last) => last.title.clone(),
                        None => locale.text("Not started yet", "Ainda não iniciada").to_owned(),
                    }}</span>
                </a>
            }
            .into_any()
        })
        .collect_view();
    view! {
        <section class="home-section" aria-labelledby="home-tracks">
            <div class="home-section-head">
                <h2 id="home-tracks">{locale.text("Your tracks", "Suas trilhas")}</h2>
                <a href=format!("/{}/study-plan", locale.code())>{locale.text("Study plan", "Plano de estudos")}</a>
            </div>
            {if home.tracks.is_empty() {
                view! { <p class="home-empty">{locale.text(
                    "Open a lesson from a program below or choose a program in your study plan. Tracks appear here once you study.",
                    "Abra uma aula de um programa abaixo ou escolha um programa no plano de estudos. As trilhas aparecem aqui quando você estuda.")}</p> }.into_any()
            } else {
                view! { <div class="home-tracks">{cards}</div> }.into_any()
            }}
        </section>
    }
    .into_any()
}

/// Score per submitted exam as a line, oldest first.
fn exam_chart(locale: Locale, exams: &[ExamScore]) -> AnyView {
    let points: Vec<(f64, f64)> = exams
        .iter()
        .enumerate()
        .filter(|(_, exam)| exam.maximum > 0.0)
        .map(|(index, exam)| {
            (
                index as f64,
                (exam.score / exam.maximum * 100.0).clamp(0.0, 100.0),
            )
        })
        .collect();
    if points.is_empty() {
        return view! { <p class="home-empty">{locale.text(
        "Submit a mock exam to see your scores here.",
        "Conclua um simulado para ver suas notas aqui.")}</p> }
        .into_any();
    }
    let (width, height, left, top, bottom) = (560.0, 200.0, 36.0, 12.0, 28.0);
    let span = (points.len().max(2) - 1) as f64;
    let x = |index: f64| {
        left + (width - left - 12.0) * if points.len() == 1 { 0.5 } else { index / span }
    };
    let y = |value: f64| top + (height - top - bottom) * (1.0 - value / 100.0);
    let path = points
        .iter()
        .map(|(index, value)| format!("{:.1},{:.1}", x(*index), y(*value)))
        .collect::<Vec<_>>()
        .join(" ");
    let description = exams
        .iter()
        .map(|exam| format!("{}: {}/{}", exam.title, exam.score, exam.maximum))
        .collect::<Vec<_>>()
        .join("; ");
    view! {
        <svg class="home-chart" viewBox=format!("0 0 {width} {height}") role="img"
            aria-label=format!("{} {description}", locale.text("Exam scores:", "Notas dos simulados:"))>
            {[0.0, 50.0, 100.0].into_iter().map(|value| view! {
                <g>
                    <line x1=left x2=width - 12.0 y1=y(value) y2=y(value) class="home-chart-grid"></line>
                    <text x=left - 8.0 y=y(value) + 4.0 text-anchor="end" class="home-chart-axis">{format!("{value:.0}%")}</text>
                </g>
            }).collect_view()}
            <polyline points=path class="home-chart-line"></polyline>
            {points.iter().map(|(index, value)| view! {
                <circle cx=x(*index) cy=y(*value) r="4" class="home-chart-dot"></circle>
            }).collect_view()}
            {points.iter().map(|(index, _)| view! {
                <text x=x(*index) y=height - 8.0 text-anchor="middle" class="home-chart-axis">{format!("#{}", *index as usize + 1)}</text>
            }).collect_view()}
        </svg>
    }
    .into_any()
}

fn milestone(locale: Locale, home: &HomeDashboard, today: Option<i64>) -> AnyView {
    let focus = home.tracks.iter().find(|track| track.focus);
    let target = home
        .plan
        .as_ref()
        .and_then(|plan| plan.target_date.clone())
        .filter(|date| parse_date(date).is_some());
    let in_days = target
        .as_deref()
        .and_then(parse_date)
        .zip(today)
        .map(|(target, today)| target - today);
    let meters = [
        focus.map(|track| {
            (
                locale.text("Lessons completed", "Aulas concluídas"),
                track.completed,
                track.lessons,
            )
        }),
        (home.cards.total > 0).then(|| {
            (
                locale.text("Flashcards up to date", "Cartões em dia"),
                home.cards.total - home.cards.due,
                home.cards.total,
            )
        }),
    ];
    let exams = home.exams.len();
    view! {
        <section class="home-panel home-milestone" aria-labelledby="home-milestone">
            <p class="home-eyebrow">{locale.text("Next milestone", "Próximo marco")}</p>
            <h2 id="home-milestone">{match focus {
                Some(track) => track.name.clone(),
                None => locale.text("Your target", "Sua meta").to_owned(),
            }}</h2>
            <p class="home-muted">{match (target, in_days) {
                (Some(date), Some(days)) if days >= 0 => format!("{date} · {} {days} {}", locale.text("in", "em"), locale.text("days", "dias")),
                (Some(date), _) => date,
                _ => locale.text("Set a target date in your study plan.", "Defina uma data-alvo no plano de estudos.").to_owned(),
            }}</p>
            <ul class="home-meters">
                {meters.into_iter().flatten().map(|(label, done, total)| {
                    let percent = ratio(done as f64, total as f64).unwrap_or(0);
                    view! {
                        <li>
                            <span class="home-meter-head"><span>{label}</span>
                                <span class="home-mono">{format!("{done} / {total}")}</span></span>
                            <span class="home-bar" aria-hidden="true"><span style=format!("width:{percent}%")></span></span>
                        </li>
                    }
                }).collect_view()}
                <li>
                    <span class="home-meter-head"><span>{locale.text("Mock exams submitted", "Simulados concluídos")}</span>
                        <span class="home-mono">{exams}</span></span>
                </li>
            </ul>
            <a class="home-secondary" href=format!("/{}/exams", locale.code())>{locale.text("Open mock exams", "Abrir simulados")}</a>
        </section>
    }
    .into_any()
}

fn domains(locale: Locale, home: &HomeDashboard) -> AnyView {
    let focus = home.tracks.iter().find(|track| track.focus);
    let rows = home
        .domains
        .iter()
        .map(|domain| {
            let practice = domain.earned.zip(domain.possible).and_then(|(earned, possible)| ratio(earned, possible));
            let coverage = ratio(domain.started as f64, domain.lessons as f64).unwrap_or(0);
            let (value, label, class) = match practice {
                Some(percent) => (percent, format!("{percent}%"), tone(percent)),
                None => (coverage, format!("{}/{}", domain.started, domain.lessons), "coverage"),
            };
            view! {
                <li class=format!("home-domain {class}")>
                    <span class="home-domain-name">
                        <span>{domain_label(domain)}</span>
                        {domain.weight.map(|weight| view! { <span class="home-weight">{format!("{} {weight:.0}%", locale.text("weight", "peso"))}</span> })}
                    </span>
                    <span class="home-domain-value">{label}</span>
                    <span class="home-bar" aria-hidden="true"><span style=format!("width:{value}%")></span></span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="home-panel home-domains" aria-labelledby="home-domains">
            <div class="home-section-head">
                <h2 id="home-domains">{match focus {
                    Some(track) => format!("{} · {}", locale.text("Progress by domain", "Progresso por domínio"), track.name),
                    None => locale.text("Progress by domain", "Progresso por domínio").to_owned(),
                }}</h2>
                <a href=format!("/{}/dashboard", locale.code())>{locale.text("See statistics", "Ver estatísticas")}</a>
            </div>
            {if home.domains.is_empty() {
                view! { <p class="home-empty">{locale.text("Study a lesson to see your progress per curriculum domain.",
                    "Estude uma aula para ver seu progresso por domínio do currículo.")}</p> }.into_any()
            } else {
                view! {
                    <ul class="home-domain-list">{rows}</ul>
                    <p class="home-legend">
                        <span class="good">{locale.text("practice 70% or more", "prática 70% ou mais")}</span>
                        <span class="fair">"60–69%"</span>
                        <span class="low">{locale.text("below 60%", "abaixo de 60%")}</span>
                        <span class="coverage">{locale.text("no practice yet: lessons started", "sem prática: aulas iniciadas")}</span>
                    </p>
                }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn review_now(locale: Locale, home: &HomeDashboard) -> AnyView {
    let mut items: Vec<AnyView> = home
        .mistakes
        .iter()
        .map(|mistake| {
            let kind = match mistake.kind.as_str() {
                "exam" => locale.text("Mock exam mistake", "Erro em simulado"),
                "practical" | "lab" => locale.text("Lab mistake", "Erro em laboratório"),
                _ => locale.text("Practice mistake", "Erro na prática"),
            };
            view! {
                <li>
                    <span><b>{mistake.question.clone()}</b>
                        <small>{match &mistake.category { Some(category) => format!("{kind} · {category}"), None => kind.to_owned() }}</small></span>
                    <a href=format!("/{}/mistakes/{}", locale.code(), mistake.id)>{locale.text("Review", "Rever")}</a>
                </li>
            }
            .into_any()
        })
        .collect();
    if home.cards.due > 0 {
        items.insert(0, view! {
            <li>
                <span><b>{format!("{} {}", home.cards.due, locale.text("flashcards due", "cartões vencidos"))}</b>
                    <small>{format!("~{} min", home.cards.due * 2)}</small></span>
                <a href=format!("/{}/reviews", locale.code())>{locale.text("Review cards", "Revisar cartões")}</a>
            </li>
        }.into_any());
    }
    view! {
        <section class="home-panel home-review" aria-labelledby="home-review">
            <h2 id="home-review">{locale.text("Review now", "Revisar agora")}</h2>
            {if items.is_empty() {
                view! { <p class="home-empty">{locale.text("Nothing pending. Mistakes and due cards appear here.",
                    "Nada pendente. Erros e cartões vencidos aparecem aqui.")}</p> }.into_any()
            } else {
                view! { <ul class="home-list">{items}</ul> }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn activity(locale: Locale, home: &HomeDashboard, today: Option<i64>) -> AnyView {
    const WEEKS: i64 = 22;
    let Some(today) = today else {
        return ().into_any();
    };
    let by_day: std::collections::HashMap<i64, i64> = home
        .study
        .days
        .iter()
        .filter_map(|day| Some((parse_date(&day.date)?, day.seconds)))
        .collect();
    let first = today - weekday(today) - (WEEKS - 1) * 7;
    let weeks = (0..WEEKS)
        .map(|week| {
            let days = (0..7)
                .map(|offset| {
                    let day = first + week * 7 + offset;
                    let level = if day > today { None } else { Some(level(*by_day.get(&day).unwrap_or(&0))) };
                    view! { <span class=match level { Some(level) => format!("h{level}"), None => "future".to_owned() }></span> }
                })
                .collect_view();
            view! { <div>{days}</div> }
        })
        .collect_view();
    let months = (0..WEEKS)
        .map(|week| {
            let (_, month, day) = civil_from_days(first + week * 7);
            let label = (day <= 7).then(|| {
                let (english, portuguese) = MONTHS[(month - 1) as usize];
                locale
                    .text(english, portuguese)
                    .chars()
                    .take(3)
                    .collect::<String>()
            });
            view! { <span>{label}</span> }
        })
        .collect_view();
    let total = home.study.days.iter().map(|day| day.seconds).sum::<i64>();
    let average = (home.study.active_days > 0).then(|| total / home.study.active_days);
    view! {
        <section class="home-panel home-activity" aria-labelledby="home-activity">
            <div class="home-section-head">
                <h2 id="home-activity">{locale.text("Study activity", "Atividade de estudo")}</h2>
                <span class="home-muted">{format!("{} {}{}", home.study.active_days,
                    locale.text("active days in 22 weeks", "dias ativos em 22 semanas"),
                    average.map(|average| format!(" · {} {}", locale.text("average", "média de"), hours(average))).unwrap_or_default())}</span>
            </div>
            <div class="home-heat">
                <div class="home-heat-days" aria-hidden="true">
                    <span>{locale.text("Mon", "seg")}</span><span></span><span>{locale.text("Wed", "qua")}</span><span></span>
                    <span>{locale.text("Fri", "sex")}</span><span></span><span>{locale.text("Sun", "dom")}</span>
                </div>
                <div class="home-heat-main">
                    <div class="home-heat-months" aria-hidden="true">{months}</div>
                    <div class="home-heat-grid" role="img" aria-label=format!("{} {} {}", locale.text("Heat map of 22 weeks:", "Mapa de calor de 22 semanas:"),
                        home.study.active_days, locale.text("active days", "dias ativos"))>{weeks}</div>
                </div>
            </div>
            <p class="home-heat-scale" aria-hidden="true">{locale.text("less", "menos")}
                <span class="h0"></span><span class="h1"></span><span class="h2"></span><span class="h3"></span><span class="h4"></span>
                {locale.text("more", "mais")}</p>
        </section>
    }
    .into_any()
}

fn resume(locale: Locale, home: &HomeDashboard) -> AnyView {
    let mut items: Vec<AnyView> = Vec::new();
    if let Some(lesson) = &home.resume {
        items.push(view! {
            <a class="home-resume" href=format!("/{}/lessons/{}", locale.code(), lesson.edition)>
                <span class="home-eyebrow">{format!("{} · {}", locale.text("Lesson", "Aula"), lesson.program_name)}</span>
                <b>{lesson.title.clone()}</b>
                <span class="home-muted">{format!("{} {}", crate::lesson_page::study_duration(lesson.seconds),
                    locale.text("studied", "estudados"))}</span>
            </a>
        }.into_any());
    }
    if let Some(lab) = &home.lab {
        items.push(view! {
            <a class="home-resume" href=format!("/{}/labs/{}", locale.code(), lab.id)>
                <span class="home-eyebrow">{locale.text("Laboratory · active", "Laboratório · ativo")}</span>
                <b>{lab.title.clone()}</b>
                <span class="home-muted">{format!("{} {}", locale.text("Expires", "Expira em"), lab.expires_at.get(..16).unwrap_or(&lab.expires_at).replace('T', " "))}</span>
            </a>
        }.into_any());
    }
    items.push(view! {
        <a class="home-resume" href=format!("/{}/study-plan", locale.code())>
            <span class="home-eyebrow">{locale.text("Study plan", "Plano de estudos")}</span>
            <b>{locale.text("Today's recommended activity", "Atividade recomendada para hoje")}</b>
        </a>
    }.into_any());
    view! {
        <section class="home-panel home-continue" aria-labelledby="home-continue">
            <h2 id="home-continue">{locale.text("Pick up where you left off", "Continue de onde parou")}</h2>
            {items}
        </section>
    }
    .into_any()
}

#[component]
pub fn HomeScreen(locale: Locale, home: HomeDashboard) -> impl IntoView {
    let today = parse_date(&home.today);
    let manage = home.can_manage.then(|| view! {
        <a href=format!("/{}/admin/programs", locale.code())>{locale.text("Manage programs", "Gerenciar programas")}</a>
    });
    let review = home.can_review.then(|| view! {
        <a href=format!("/{}/review", locale.code())>{locale.text("Editorial review", "Revisão editorial")}</a>
    });
    view! {
        <div class="home">
            {header(locale, &home, today)}
            {indicators(locale, &home)}
            {tracks(locale, &home)}
            <div class="home-row">
                <section class="home-panel home-exams" aria-labelledby="home-exams">
                    <div class="home-section-head">
                        <h2 id="home-exams">{locale.text("Mock exam scores", "Evolução nos simulados")}</h2>
                        <span class="home-muted">{locale.text("Score per submitted exam", "Nota por simulado concluído")}</span>
                    </div>
                    {exam_chart(locale, &home.exams)}
                </section>
                {milestone(locale, &home, today)}
            </div>
            <div class="home-row">
                {domains(locale, &home)}
                {review_now(locale, &home)}
            </div>
            <div class="home-row">
                {activity(locale, &home, today)}
                {resume(locale, &home)}
            </div>
            <section class="home-section" aria-labelledby="home-programs">
                <div class="home-section-head">
                    <h2 id="home-programs">{locale.text("Programs", "Programas")}</h2>
                    {manage}
                    {review}
                </div>
                <ul class="home-programs">{home.programs.iter().map(|program| view! {
                    <li><a href=format!("/{}/programs/{}", locale.code(), program.id)>{program.title.clone()}</a></li>
                }).collect_view()}</ul>
            </section>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_helpers_round_trip() {
        let day = days_from_civil(2026, 12, 2);
        assert_eq!(civil_from_days(day), (2026, 12, 2));
        assert_eq!(parse_date("2026-12-02"), Some(day));
        assert_eq!(weekday(day), 2, "2 December 2026 is a Wednesday");
        assert_eq!(long_date(Locale::Portuguese, day), "quarta, 2 de dezembro");
        assert_eq!(long_date(Locale::English, day), "Wednesday, December 2");
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }

    #[test]
    fn figures_are_compact_and_honest() {
        assert_eq!(hours(0), "0m");
        assert_eq!(hours(35 * 60), "35m");
        assert_eq!(hours(41 * 3600 + 20 * 60), "41h 20m");
        assert_eq!(change(118, 100), Some(18));
        assert_eq!(change(50, 0), None);
        assert_eq!(change(80, 100), Some(-20));
        assert_eq!(
            [level(0), level(60), level(900), level(1800), level(3600)],
            [0, 1, 2, 3, 4]
        );
        assert_eq!(ratio(1.0, 0.0), None);
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn home_renders_evidence_and_empty_states() {
        let home = HomeDashboard {
            today: "2026-12-02".into(),
            study: Study {
                today: 1200,
                last_30: 7200,
                previous_30: 3600,
                streak: 3,
                best_streak: 5,
                active_days: 4,
                days: vec![StudyDay {
                    date: "2026-12-01".into(),
                    seconds: 2000,
                }],
            },
            cards: Cards {
                due: 4,
                total: 10,
                reviews_30: 20,
                again_30: 2,
            },
            tracks: vec![Track {
                program: "p-1".into(),
                name: "CKS".into(),
                version: "1.37".into(),
                focus: true,
                lessons: 10,
                started: 3,
                completed: 2,
                last: Some(LessonRef {
                    edition: "e-1".into(),
                    title: "NetworkPolicy".into(),
                }),
            }],
            domains: vec![Domain {
                id: "setup".into(),
                title: Some("Cluster Setup".into()),
                weight: Some(15.0),
                lessons: 5,
                started: 2,
                earned: Some(3.0),
                possible: Some(4.0),
            }],
            exams: vec![ExamScore {
                title: "A".into(),
                submitted_at: "2026-11-30".into(),
                score: 7.0,
                maximum: 10.0,
            }],
            plan: Some(Plan {
                target_date: Some("2026-12-25".into()),
                daily_minutes: 45,
            }),
            readiness: Some(ReadinessSummary {
                title: "CKS 1.37".into(),
                percent: None,
                assessed: 3,
                total: 26,
            }),
            programs: vec![Link {
                id: "p-1".into(),
                title: "CKS".into(),
            }],
            can_review: true,
            ..Default::default()
        };
        let html = view! { <HomeScreen locale=Locale::Portuguese home/> }.to_html();
        assert!(html.contains("quarta, 2 de dezembro"));
        assert!(html.contains("Faltam 23 dias para a data-alvo."));
        assert!(html.contains("href=\"/pt-BR/lessons/e-1\""));
        assert!(html.contains("Evidência ainda insuficiente · 3 de 26"));
        assert!(html.contains("+100% sobre os 30 dias anteriores"));
        assert!(html.contains("3 dias"));
        assert!(html.contains("90%"), "retention is 1 - again/reviews");
        assert!(html.contains("4 vencem agora · ~8 min"));
        assert!(html.contains("2 de 10 concluídas · 3 iniciadas"));
        assert!(html.contains("peso 15%"));
        assert!(html.contains("75%"));
        assert!(html.contains("class=\"home-chart\""));
        assert!(html.contains("Revisão editorial"));
        assert!(html.contains("<a href=\"/pt-BR/lessons/e-1\" class=\"home-accent\">CKS</a>"));
        assert!(!html.contains("Gerenciar programas"));

        let empty = view! { <HomeScreen locale=Locale::English home=HomeDashboard { today: "2026-12-02".into(), ..Default::default() }/> }.to_html();
        assert!(empty.contains("Pick a track to begin."));
        assert!(empty.contains("Submit a mock exam to see your scores here."));
        assert!(empty.contains("No readiness profile"));
    }
}
