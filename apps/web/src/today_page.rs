//! Today: one session to start, built for the time the learner has (reviews, a
//! lesson, a lab, practice) with a swap for each block; beside it what is
//! fading from memory and the coming exams, and below it the courses they are
//! taking. Links only, no script: every choice is a query parameter of the
//! home address.

use crate::{
    Locale,
    courses_page::{Course, taking_row},
};
use leptos::prelude::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub key: String,
    pub label: String,
}

/// One block of the session, ready to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    /// `review`, `lesson`, `lab` or `practice`.
    pub kind: String,
    pub minutes: u16,
    pub title: String,
    /// Why this block is here, from the learner's own data.
    pub reason: String,
    pub href: String,
    /// The same session with this block swapped for the next candidate.
    pub swap: String,
}

/// A lesson whose cards are fading: overdue (forgetting) or due soon
/// (cooling).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fading {
    pub title: String,
    pub href: String,
    pub forgetting: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpcomingExam {
    pub title: String,
    pub days_left: i64,
    pub readiness: Option<u8>,
    pub href: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimedMock {
    pub title: String,
    pub minutes: u16,
    pub href: String,
}

#[derive(Clone, Default)]
pub struct TodayPage {
    /// Days since 1970-01-01, for the date line.
    pub today: Option<i64>,
    pub minutes: u16,
    pub energy: String,
    /// The track key the session keeps to, or `None` for every track.
    pub focus: Option<String>,
    pub focuses: Vec<Choice>,
    pub blocks: Vec<Block>,
    /// Swapped-away candidates, kept in every link.
    pub skipped: Vec<String>,
    /// The guided session of these blocks.
    pub start: Option<String>,
    pub timed_mock: Option<TimedMock>,
    pub fading: Vec<Fading>,
    pub exams: Vec<UpcomingExam>,
    /// The courses the learner is taking.
    pub courses: Vec<Course>,
}

const LENGTHS: [u16; 4] = [10, 25, 45, 90];

const ENERGIES: [(&str, &str, &str); 3] = [
    ("tired", "Tired", "Cansado"),
    ("normal", "Normal", "Normal"),
    ("focused", "Focused", "Focado"),
];

/// The home address with these choices.
pub fn address(
    locale: Locale,
    minutes: u16,
    energy: &str,
    focus: Option<&str>,
    skipped: &[String],
) -> String {
    let mut query = format!("minutes={minutes}&energy={energy}");
    if let Some(focus) = focus {
        query.push_str(&format!("&focus={focus}"));
    }
    if !skipped.is_empty() {
        query.push_str(&format!("&skip={}", skipped.join(",")));
    }
    format!("/{}?{query}#today-session", locale.code())
}

fn kind_label(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "review" => locale.text("Review", "Revisão"),
        "lesson" => locale.text("Lesson", "Aula"),
        "lab" => locale.text("Lab", "Lab"),
        _ => locale.text("Practice", "Prática"),
    }
}

fn duration(minutes: u16) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours}h{minutes:02}"),
    }
}

/// The lengths a session can have, as one row of choices.
fn lengths(locale: Locale, page: &TodayPage) -> AnyView {
    let choices = LENGTHS
        .iter()
        .map(|&minutes| {
            view! {
                <li><a class="today-length" href=address(locale, minutes, &page.energy, page.focus.as_deref(), &[])
                    aria-current=(page.minutes == minutes).then_some("true")>{duration(minutes)}</a></li>
            }
        })
        .collect_view();
    view! {
        <nav aria-label=locale.text("Session length", "Duração da sessão")>
            <ul class="choices">{choices}</ul>
        </nav>
    }
    .into_any()
}

fn adjustments(locale: Locale, page: &TodayPage) -> AnyView {
    let focus = page.focus.as_deref();
    let energies = ENERGIES
        .iter()
        .map(|&(key, english, portuguese)| {
            view! {
                <li><a href=address(locale, page.minutes, key, focus, &[])
                    aria-current=(page.energy == key).then_some("true")>{locale.text(english, portuguese)}</a></li>
            }
        })
        .collect_view();
    let courses = std::iter::once((None, locale.text("All", "Todos").to_owned()))
        .chain(
            page.focuses
                .iter()
                .map(|choice| (Some(choice.key.clone()), choice.label.clone())),
        )
        .map(|(key, label)| {
            view! {
                <li><a href=address(locale, page.minutes, &page.energy, key.as_deref(), &[])
                    aria-current=(key.as_deref() == focus).then_some("true")>{label}</a></li>
            }
        })
        .collect_view();
    view! {
        <div class="today-adjust">
            <nav aria-labelledby="today-energy">
                <h3 id="today-energy">{locale.text("Energy", "Energia")}</h3>
                <ul class="choices">{energies}</ul>
            </nav>
            {(page.focuses.len() > 1).then(|| view! {
                <nav aria-labelledby="today-focus">
                    <h3 id="today-focus">{locale.text("Course", "Curso")}</h3>
                    <ul class="choices">{courses}</ul>
                </nav>
            })}
        </div>
    }
    .into_any()
}

fn session(locale: Locale, page: &TodayPage) -> AnyView {
    let total: u16 = page.blocks.iter().map(|block| block.minutes).sum();
    let alternative = page.timed_mock.clone().map(|exam| {
        let guidance = if page.blocks.iter().any(|block| block.kind == "review") {
            locale.text(
                "After reviewing your cards, you can use the rest of the time for a timed mock exam.",
                "Depois de revisar os cartões, você pode usar o resto do tempo para um simulado cronometrado.",
            )
        } else {
            locale.text(
                "You can use this time for a timed mock exam.",
                "Você pode usar este tempo para um simulado cronometrado.",
            )
        };
        view! {
            <p class="today-mock">{guidance}" "
                <a href=exam.href>{format!("{} · {} · {}", locale.text("Timed mock exam", "Simulado cronometrado"),
                    duration(exam.minutes), exam.title)}</a></p>
        }
    });
    if page.blocks.is_empty() {
        let (title, body) = if alternative.is_some() {
            (
                locale.text("Timed practice", "Prática com tempo marcado"),
                None,
            )
        } else {
            (
                locale.text("Nothing to study yet", "Ainda não há o que estudar"),
                Some(locale.text(
                    "Take a course and Today plans its lessons, reviews and practice for the time you have.",
                    "Escolha um curso e esta página monta aulas, revisões e prática para o tempo que você tiver.",
                )),
            )
        };
        return view! {
            <section class="today-session" id="today-session" aria-labelledby="today-session-title">
                <h2 id="today-session-title">{title}</h2>
                {body.map(|body| view! {
                    <p>{body}</p>
                    <a class="button primary large" href=format!("/{}/courses", locale.code())>
                        {locale.text("Choose a course", "Escolher um curso")}</a>
                })}
                {alternative}
            </section>
        }
        .into_any();
    }
    let rows = page
        .blocks
        .iter()
        .map(|block| {
            view! {
                <li class="today-block" data-kind=block.kind.clone()>
                    <span class="today-minutes">{duration(block.minutes)}</span>
                    <div class="today-block-body">
                        <h3><a href=block.href.clone()>{block.title.clone()}</a></h3>
                        <p>{format!("{}. {}", kind_label(locale, &block.kind), block.reason)}</p>
                    </div>
                    <a class="today-swap" href=block.swap.clone()
                        aria-label=format!("{}: {}", locale.text("Swap", "Trocar"), block.title)>
                        {locale.text("Swap", "Trocar")}</a>
                </li>
            }
        })
        .collect_view();
    let start = page
        .start
        .clone()
        .unwrap_or_else(|| page.blocks[0].href.clone());
    view! {
        <section class="today-session" id="today-session" aria-labelledby="today-session-title">
            <div class="today-session-head">
                <h2 id="today-session-title">{format!("{} {}", locale.text("Your session of", "Sua sessão de"), duration(total))}</h2>
                {lengths(locale, page)}
            </div>
            <ol class="today-blocks">{rows}</ol>
            <a class="button primary large today-start" href=start>{locale.text("Start session", "Começar sessão")}</a>
            {alternative}
            <details class="today-tune">
                <summary>{locale.text("Adjust the session", "Ajustar a sessão")}</summary>
                {adjustments(locale, page)}
                <p>{locale.text(
                    "Reviews come first because recalling is easier before new content arrives. Practice comes last, while the lesson is fresh.",
                    "A revisão vem primeiro porque lembrar é mais fácil antes de chegar conteúdo novo. A prática vem por último, com a aula ainda fresca.")}</p>
            </details>
        </section>
    }
    .into_any()
}

fn fading(locale: Locale, fading: &[Fading]) -> AnyView {
    let rows = fading
        .iter()
        .map(|topic| {
            let state = if topic.forgetting {
                "forgetting"
            } else {
                "cooling"
            };
            view! {
                <li data-state=state>
                    <a href=topic.href.clone()>{topic.title.clone()}</a>
                    <span>{if topic.forgetting {
                        locale.text("overdue", "atrasada")
                    } else {
                        locale.text("due soon", "vence em breve")
                    }}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="today-memory" aria-labelledby="today-map-title">
            <h2 id="today-map-title">{locale.text("Fading from memory", "Saindo da memória")}</h2>
            {if fading.is_empty() {
                view! { <p>{locale.text(
                    "No lesson has cards due. Cards you create in lessons show up here when it is time to recall them.",
                    "Nenhuma aula tem cartões vencendo. Os cartões que você cria nas aulas aparecem aqui na hora de lembrar.")}</p> }.into_any()
            } else {
                view! {
                    <ul class="today-fading">{rows}</ul>
                    <p><a href=format!("/{}/reviews", locale.code())>{locale.text("Review the cards", "Revisar os cartões")}</a></p>
                }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn exams(locale: Locale, exams: &[UpcomingExam]) -> Option<AnyView> {
    if exams.is_empty() {
        return None;
    }
    let rows = exams
        .iter()
        .map(|exam| {
            let when = match exam.days_left {
                0 => locale.text("today", "hoje").to_owned(),
                1 => locale.text("tomorrow", "amanhã").to_owned(),
                days => format!(
                    "{} {days} {}",
                    locale.text("in", "em"),
                    locale.text("days", "dias")
                ),
            };
            let when = match exam.readiness {
                Some(percent) => format!(
                    "{when}, {} {percent}%",
                    locale.text("readiness", "prontidão")
                ),
                None => when,
            };
            view! {
                <li>
                    <a href=exam.href.clone()>{exam.title.clone()}</a>
                    <span>{when}</span>
                </li>
            }
        })
        .collect_view();
    Some(
        view! {
            <section class="today-exam-dates" aria-labelledby="today-exams-title">
                <h2 id="today-exams-title">{locale.text("Coming dates", "Próximas datas")}</h2>
                <ul class="today-exams">{rows}</ul>
            </section>
        }
        .into_any(),
    )
}

pub fn today_screen(locale: Locale, page: TodayPage) -> AnyView {
    let code = locale.code();
    let date = page
        .today
        .map(|days| crate::home_page::long_date(locale, days));
    view! {
        <div class="page today">
            <header class="page-title">
                <h1>{locale.text("Today", "Hoje")}</h1>
                {date.map(|date| view! { <p>{date}</p> })}
            </header>
            <div class="today-body">
                {session(locale, &page)}
                <aside class="today-side">
                    {exams(locale, &page.exams)}
                    {fading(locale, &page.fading)}
                </aside>
            </div>
            <section class="shelf today-courses" aria-labelledby="today-courses-title">
                <h2 id="today-courses-title">{locale.text("Your courses", "Seus cursos")}</h2>
                {if page.courses.is_empty() {
                    view! { <p class="empty">{locale.text(
                        "You are not taking a course yet.",
                        "Você ainda não está fazendo nenhum curso.")}</p> }.into_any()
                } else {
                    view! { <ul class="course-index">{page.courses.iter().map(|course| taking_row(locale, course)).collect_view()}</ul> }.into_any()
                }}
                <p><a href=format!("/{code}/courses")>{locale.text("See every course", "Ver todos os cursos")}</a></p>
            </section>
        </div>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn page() -> TodayPage {
        TodayPage {
            today: Some(20_793),
            minutes: 25,
            energy: "normal".into(),
            focus: None,
            focuses: vec![
                Choice {
                    key: "cka".into(),
                    label: "CKA".into(),
                },
                Choice {
                    key: "cks".into(),
                    label: "CKS".into(),
                },
            ],
            blocks: vec![
                Block {
                    kind: "review".into(),
                    minutes: 10,
                    title: "5 cards due today".into(),
                    reason: "etcd is fading.".into(),
                    href: "/pt-BR/reviews".into(),
                    swap: address(Locale::Portuguese, 25, "normal", None, &["review".into()]),
                },
                Block {
                    kind: "lesson".into(),
                    minutes: 15,
                    title: "Continue 3.4 NetworkPolicy".into(),
                    reason: "About 15 minutes left.".into(),
                    href: "/pt-BR/lessons/e1".into(),
                    swap: address(
                        Locale::Portuguese,
                        25,
                        "normal",
                        None,
                        &["lesson:e1".into()],
                    ),
                },
            ],
            skipped: vec![],
            start: Some("/pt-BR/session?plan=r~review~10~5".into()),
            timed_mock: None,
            fading: vec![Fading {
                title: "CoreDNS".into(),
                href: "/pt-BR/lessons/e2".into(),
                forgetting: true,
            }],
            exams: vec![UpcomingExam {
                title: "CKA".into(),
                days_left: 23,
                readiness: Some(78),
                href: "/pt-BR/programs/p1".into(),
            }],
            courses: vec![crate::courses_page::tests::cka()],
        }
    }

    #[test]
    fn timed_mock_links_to_the_catalog_and_preserves_the_guided_session() {
        for (locale, label) in [
            (Locale::English, "Timed mock exam"),
            (Locale::Portuguese, "Simulado cronometrado"),
        ] {
            let mut today = page();
            assert!(
                !today_screen(locale, today.clone())
                    .to_html()
                    .contains(label)
            );
            today.timed_mock = Some(TimedMock {
                title: "NetworkPolicy".into(),
                minutes: 15,
                href: format!("/{}/exams?program=cks#available-exams", locale.code()),
            });
            let html = today_screen(locale, today).to_html();
            assert!(html.contains(label));
            assert!(html.contains("15 min · NetworkPolicy"));
            assert!(html.contains("/exams?program=cks#available-exams"));
            assert!(html.contains("/session?plan=r~review~10~5"));
        }
    }

    #[test]
    fn today_offers_lengths_energy_focus_and_a_session_with_swaps() {
        let html = today_screen(Locale::Portuguese, page()).to_html();
        assert!(!html.contains("<script"));
        assert!(html.contains("<h1>Hoje</h1>"));
        assert!(html.contains("href=\"/pt-BR?minutes=45&amp;energy=normal#today-session\""));
        assert!(
            html.contains("aria-current=\"true\" class=\"today-length\"")
                || html.contains("class=\"today-length\" aria-current=\"true\"")
        );
        assert!(html.contains("href=\"/pt-BR?minutes=25&amp;energy=focused#today-session\""));
        assert!(
            html.contains(
                "href=\"/pt-BR?minutes=25&amp;energy=normal&amp;focus=cka#today-session\""
            )
        );
        assert!(html.contains("Sua sessão de 25 min"));
        assert!(html.contains(
            "href=\"/pt-BR/session?plan=r~review~10~5\" class=\"button primary large today-start\""
        ));
        assert!(html.contains("Continue 3.4 NetworkPolicy"));
        assert!(html.contains("skip=lesson:e1"));
        assert!(html.contains("atrasada") && html.contains("CoreDNS"));
        assert!(html.contains("em 23 dias, prontidão 78%"));
        assert!(html.contains("href=\"/pt-BR/programs/p1\"") && html.contains("Continuar 1.2"));
    }

    #[test]
    fn an_empty_session_points_to_the_courses() {
        let html = today_screen(
            Locale::English,
            TodayPage {
                blocks: vec![],
                ..page()
            },
        )
        .to_html();
        assert!(html.contains("Nothing to study yet"));
        assert!(html.contains("href=\"/en-US/courses\""));
        assert_eq!(duration(60), "1 h");
        assert_eq!(duration(90), "1h30");
        assert_eq!(duration(95), "1h35");
    }
}
