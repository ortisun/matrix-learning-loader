//! Today (the design's "Hoje"): how much time the learner has now, their
//! energy and focus, the session built from that (reviews, a lesson, a lab,
//! practice) with a swap for each block, and three cards: what is fading
//! from memory, the tracks and the next exams. Links only, no script: every
//! choice is a query parameter of the home address.

use crate::{Link, Locale};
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
pub struct TrackProgress {
    pub title: String,
    pub href: String,
    pub percent: u8,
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
    pub tracks: Vec<TrackProgress>,
    pub exams: Vec<UpcomingExam>,
    /// Every listed program, to start a new one.
    pub programs: Vec<Link>,
    pub can_manage: bool,
    pub can_review: bool,
}

const LENGTHS: [(u16, &str, &str, &str); 4] = [
    (10, "10 min", "just the essentials", "só o essencial"),
    (25, "25 min", "a pomodoro", "um pomodoro"),
    (45, "45 min", "lesson + practice", "aula + prática"),
    (90, "1h30", "deep session", "sessão profunda"),
];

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

fn session(locale: Locale, page: &TodayPage) -> AnyView {
    let total: u16 = page.blocks.iter().map(|block| block.minutes).sum();
    let alternative = page.timed_mock.clone().map(|exam| {
        let guidance = if page.blocks.iter().any(|block| block.kind == "review") {
            locale.text("After reviewing your cards, you can use the rest of your session for a timed mock exam.",
                "Depois de revisar os cartões, você pode usar o restante da sessão para um simulado cronometrado.")
        } else {
            locale.text("You can use this time for a timed mock exam.",
                "Você pode usar este tempo para um simulado cronometrado.")
        };
        view! {
            <div class="today-why">
                <p>{guidance}</p>
                <a class="button" href=exam.href>{format!("{} · {} · {}", locale.text("Timed mock exam", "Simulado cronometrado"),
                    duration(exam.minutes),exam.title)}</a>
            </div>
        }
    });
    if page.blocks.is_empty() {
        if alternative.is_some() {
            return view! {
                <section class="today-session card" id="today-session" aria-labelledby="today-session-title">
                    <h2 id="today-session-title">{locale.text("Timed practice","Prática com tempo marcado")}</h2>
                    {alternative}
                </section>
            }.into_any();
        }
        return view! {
            <section class="today-session card" id="today-session" aria-labelledby="today-session-title">
                <h2 id="today-session-title">{locale.text("Nothing to study yet", "Ainda não há o que estudar")}</h2>
                <p class="today-lead">{locale.text(
                    "Add a track to get lessons, reviews and practice planned for your time.",
                    "Adicione uma trilha para receber aulas, revisões e prática planejadas para o seu tempo.")}</p>
                <a class="button primary large" href=format!("/{}/tracks", locale.code())>
                    {locale.text("Choose a track", "Escolher uma trilha")}</a>
            </section>
        }
        .into_any();
    }
    let bar = page
        .blocks
        .iter()
        .map(|block| {
            view! { <span data-kind=block.kind.clone() style=format!("flex-grow:{}", block.minutes)></span> }
        })
        .collect_view();
    let rows = page
        .blocks
        .iter()
        .map(|block| {
            view! {
                <li class="today-block" data-kind=block.kind.clone()>
                    <div class="today-block-time">
                        <b>{duration(block.minutes)}</b>
                        <span><i aria-hidden="true"></i>{kind_label(locale, &block.kind)}</span>
                    </div>
                    <div class="today-block-body">
                        <a href=block.href.clone()>{block.title.clone()}</a>
                        <p>{block.reason.clone()}</p>
                    </div>
                    <a class="button today-swap" href=block.swap.clone()
                        aria-label=format!("{}: {}", locale.text("Swap", "Trocar"), block.title)>
                        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7h11l-3-3M17 17H6l3 3"></path></svg>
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
        <section class="today-session card" id="today-session" aria-labelledby="today-session-title">
            <h2 id="today-session-title">{format!("{} {}", locale.text("Your session of", "Sua sessão de"), duration(total))}</h2>
            <p class="today-lead">{locale.text(
                "Built from what is about to fade from your memory, your recent mistakes and your exam dates. Swap anything you like.",
                "Montamos com o que está para vencer na sua memória, seus erros recentes e a data das provas. Troque o que quiser.")}</p>
            <a class="button primary large today-start" href=start>
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7z"></path></svg>
                {locale.text("Start session", "Começar sessão")}</a>
            <div class="today-bar" aria-hidden="true">{bar}</div>
            <ol class="today-blocks">{rows}</ol>
            {alternative}
            <p class="today-why"><strong>{locale.text("Why this order:", "Por que esta ordem:")}</strong>" "
                {locale.text(
                    "retrieving from memory first, new content in the middle and practice last, while the lesson is still fresh.",
                    "recuperar da memória primeiro, conteúdo novo no meio e prática por último, quando a aula ainda está fresca.")}</p>
        </section>
    }
    .into_any()
}

fn fading_card(locale: Locale, fading: &[Fading]) -> AnyView {
    let forgetting = fading.iter().filter(|topic| topic.forgetting).count();
    let cooling = fading.len() - forgetting;
    let summary = if fading.is_empty() {
        locale
            .text(
                "Nothing is fading from your memory today.",
                "Nada está sendo esquecido hoje.",
            )
            .to_owned()
    } else {
        format!(
            "{forgetting} {} {cooling} {}",
            locale.text(
                "lessons are being forgotten and",
                "aulas estão sendo esquecidas e"
            ),
            locale.text(
                "are cooling. A few minutes of review fix them.",
                "estão esfriando. Alguns minutos de revisão resolvem."
            )
        )
    };
    let rows = fading
        .iter()
        .map(|topic| {
            let state = if topic.forgetting { "forgetting" } else { "cooling" };
            view! {
                <li data-state=state>
                    <i aria-hidden="true"></i>
                    <a href=topic.href.clone()>{topic.title.clone()}</a>
                    <span>{if topic.forgetting { locale.text("forgetting", "esquecendo") } else { locale.text("cooling", "esfriando") }}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="today-card card" aria-labelledby="today-map-title">
            <div class="today-card-head">
                <h2 id="today-map-title">{locale.text("Your memory today", "Seu mapa hoje")}</h2>
                <a href=format!("/{}/reviews", locale.code())>{locale.text("Review", "Revisar")}</a>
            </div>
            <p>{summary}</p>
            <ul class="today-fading">{rows}</ul>
        </section>
    }
    .into_any()
}

fn tracks_card(locale: Locale, tracks: &[TrackProgress]) -> AnyView {
    let rows = tracks
        .iter()
        .map(|track| {
            view! {
                <li>
                    <a href=track.href.clone()>{track.title.clone()}</a>
                    <span class="meter" aria-hidden="true"><span style=format!("width:{}%", track.percent)></span></span>
                    <b>{format!("{}%", track.percent)}</b>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="today-card card" aria-labelledby="today-tracks-title">
            <div class="today-card-head">
                <h2 id="today-tracks-title">{locale.text("Your tracks", "Suas trilhas")}</h2>
                <a href=format!("/{}/tracks", locale.code())>{locale.text("See all", "Ver todas")}</a>
            </div>
            {if tracks.is_empty() {
                view! { <p>{locale.text("No track yet.", "Nenhuma trilha ainda.")}</p> }.into_any()
            } else {
                view! { <ul class="today-tracks">{rows}</ul> }.into_any()
            }}
        </section>
    }
    .into_any()
}

fn exams_card(locale: Locale, exams: &[UpcomingExam]) -> AnyView {
    let rows = exams
        .iter()
        .map(|exam| {
            let detail = match exam.readiness {
                Some(percent) => format!("{} {percent}% {}", locale.text("You are", "Você está"), locale.text("ready.", "pronto.")),
                None => locale.text("Readiness appears after enough practice.", "A prontidão aparece depois de prática suficiente.").to_owned(),
            };
            view! {
                <li>
                    <span class="today-days"><b>{exam.days_left}</b><small>{if exam.days_left == 1 { locale.text("day", "dia") } else { locale.text("days", "dias") }}</small></span>
                    <span><a href=exam.href.clone()>{exam.title.clone()}</a><small>{detail}</small></span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="today-card card" aria-labelledby="today-exams-title">
            <div class="today-card-head">
                <h2 id="today-exams-title">{locale.text("Next exams", "Próximas provas")}</h2>
                <a href=format!("/{}/dashboard", locale.code())>{locale.text("Your progress", "Seu progresso")}</a>
            </div>
            {if exams.is_empty() {
                view! { <p>{locale.text("Set an exam date on a track to count down to it.",
                    "Defina a data da prova numa trilha para acompanhar a contagem.")}</p> }.into_any()
            } else {
                view! { <ul class="today-exams">{rows}</ul> }.into_any()
            }}
        </section>
    }
    .into_any()
}

pub fn today_screen(locale: Locale, page: TodayPage) -> AnyView {
    let focus = page.focus.as_deref();
    let lengths = LENGTHS
        .iter()
        .map(|&(minutes, label, english, portuguese)| {
            let current = page.minutes == minutes;
            view! {
                <li><a class="today-length" href=address(locale, minutes, &page.energy, focus, &[])
                    aria-current=current.then_some("true")>
                    <b>{label}</b><span>{locale.text(english, portuguese)}</span>
                </a></li>
            }
        })
        .collect_view();
    let energies = ENERGIES
        .iter()
        .map(|&(key, english, portuguese)| {
            view! {
                <a class="chip" href=address(locale, page.minutes, key, focus, &[])
                    aria-current=(page.energy == key).then_some("true")>{locale.text(english, portuguese)}</a>
            }
        })
        .collect_view();
    let focuses = std::iter::once((None, locale.text("All", "Tudo").to_owned()))
        .chain(page.focuses.iter().map(|choice| (Some(choice.key.clone()), choice.label.clone())))
        .map(|(key, label)| {
            let current = key.as_deref() == focus;
            view! {
                <a class="chip" href=address(locale, page.minutes, &page.energy, key.as_deref(), &[])
                    aria-current=current.then_some("true")>{label}</a>
            }
        })
        .collect_view();
    let date = page
        .today
        .map(|days| crate::home_page::long_date(locale, days));
    view! {
        <div class="page today">
            <header class="today-head">
                {date.map(|date| view! { <p class="today-date">{date}</p> })}
                <h1>{locale.text("How much time do you have now?", "Quanto tempo você tem agora?")}</h1>
            </header>
            <nav aria-label=locale.text("Session length", "Duração da sessão")>
                <ul class="today-lengths">{lengths}</ul>
            </nav>
            <div class="today-filters">
                <div role="group" aria-label=locale.text("Energy", "Energia")>
                    <span>{locale.text("Energy", "Energia")}</span>{energies}
                </div>
                {(!page.focuses.is_empty()).then(|| view! {
                    <div role="group" aria-label=locale.text("Focus", "Foco")>
                        <span>{locale.text("Focus", "Foco")}</span>{focuses}
                    </div>
                })}
            </div>
            {session(locale, &page)}
            <div class="today-cards">
                {fading_card(locale, &page.fading)}
                {tracks_card(locale, &page.tracks)}
                {exams_card(locale, &page.exams)}
            </div>
            <section class="today-programs" aria-labelledby="today-programs-title">
                <div class="today-card-head">
                    <h2 id="today-programs-title">{locale.text("Programs", "Programas")}</h2>
                    {page.can_manage.then(|| view! {
                        <a href=format!("/{}/admin/programs", locale.code())>{locale.text("Manage programs", "Gerenciar programas")}</a>
                    })}
                    {page.can_review.then(|| view! {
                        <a href=format!("/{}/review", locale.code())>{locale.text("Editorial review", "Revisão editorial")}</a>
                    })}
                </div>
                <ul>{page.programs.iter().map(|program| view! {
                    <li><a href=format!("/{}/programs/{}", locale.code(), program.id)>{program.title.clone()}</a></li>
                }).collect_view()}</ul>
            </section>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> TodayPage {
        TodayPage {
            today: Some(20_793),
            minutes: 25,
            energy: "normal".into(),
            focus: None,
            focuses: vec![Choice {
                key: "cka".into(),
                label: "CKA".into(),
            }],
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
            tracks: vec![TrackProgress {
                title: "CKA".into(),
                href: "/pt-BR/lessons/e1".into(),
                percent: 40,
            }],
            exams: vec![UpcomingExam {
                title: "CKA".into(),
                days_left: 23,
                readiness: Some(78),
                href: "/pt-BR/tracks".into(),
            }],
            programs: vec![Link {
                id: "p1".into(),
                title: "CKS".into(),
            }],
            can_manage: false,
            can_review: true,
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
        assert!(html.contains("Quanto tempo você tem agora?"));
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
        assert!(html.contains("style=\"flex-grow:10;\""));
        assert!(html.contains("Continue 3.4 NetworkPolicy"));
        assert!(html.contains("skip=lesson:e1"));
        assert!(html.contains("Por que esta ordem:"));
        assert!(html.contains("esquecendo") && html.contains("CoreDNS"));
        assert!(html.contains(">40%<"));
        assert!(html.contains("<b>23</b>") && html.contains("Você está 78% pronto."));
        assert!(html.contains("href=\"/pt-BR/programs/p1\""));
        assert!(html.contains("Revisão editorial") && !html.contains("Gerenciar programas"));
    }

    #[test]
    fn an_empty_session_points_to_the_tracks() {
        let html = today_screen(
            Locale::English,
            TodayPage {
                blocks: vec![],
                ..page()
            },
        )
        .to_html();
        assert!(html.contains("Nothing to study yet"));
        assert!(html.contains("href=\"/en-US/tracks\""));
        assert_eq!(duration(60), "1 h");
        assert_eq!(duration(90), "1h30");
        assert_eq!(duration(95), "1h35");
    }
}
