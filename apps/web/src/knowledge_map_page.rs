//! Knowledge map (the design's "Mapa do conhecimento"): the topics of one
//! track grouped by exam domain, each a ring with the learner's mastery and a
//! halo with how well its cards are remembered on the chosen day (today, in
//! seven days or on the exam date). The suggested path is highlighted, and
//! the selected topic's panel says what to do now.
//!
//! Links only, no script: the track, the day and the topic are query
//! parameters of the map address, so every state can be bookmarked.

use crate::Locale;
use learning_domain::knowledge_map::{Horizon, MASTERED, Memory};
use leptos::prelude::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapTrack {
    /// The program's public id, the `track` parameter.
    pub key: String,
    pub title: String,
}

/// One topic (curriculum objective) as the map shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapTopic {
    pub id: String,
    pub label: String,
    /// Mastery in percent, when the topic has questions.
    pub mastery: Option<u8>,
    /// Predicted recall of the topic's reviewed cards on the chosen day.
    pub recall: Option<f32>,
    pub started: bool,
    /// Cards of the topic, and those due by the chosen day.
    pub cards: u32,
    pub due: u32,
    /// Days until the topic's next card is due, from today.
    pub review_in: Option<i64>,
    pub lessons: u32,
    pub completed: u32,
    /// The lesson to study next (the first one not completed), its title and
    /// reading minutes.
    pub lesson: Option<(String, String, usize)>,
    pub questions: u32,
    /// The topic has a graded laboratory.
    pub lab: bool,
    /// The review queue of the topic's domain.
    pub review: String,
    pub requires: Vec<String>,
}

impl MapTopic {
    fn memory(&self) -> Memory {
        Memory::of(self.recall)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapDomain {
    pub title: String,
    pub topics: Vec<MapTopic>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KnowledgeMapPage {
    pub tracks: Vec<MapTrack>,
    /// The track shown, its key and title.
    pub track: MapTrack,
    pub horizon: Horizon,
    pub days_to_exam: Option<i64>,
    pub domains: Vec<MapDomain>,
    /// Prerequisite edges, required topic first.
    pub edges: Vec<(String, String)>,
    /// The track has an approved prerequisite graph.
    pub graph: bool,
    pub path: Vec<String>,
    pub selected: Option<String>,
    /// The key of the "explain another way" forms, when the explainer is
    /// configured (ADR 0033).
    pub explain: Option<String>,
}

/// The map address for a track, a day and a selected topic. Track keys are
/// UUIDs and topic ids are curriculum slugs, so neither needs escaping; the
/// server rejects any other character.
pub fn address(locale: Locale, track: &str, horizon: Horizon, topic: Option<&str>) -> String {
    let mut out = format!("/{}/map?track={track}", locale.code());
    if horizon != Horizon::Today {
        out.push_str("&horizon=");
        out.push_str(horizon.as_str());
    }
    if let Some(topic) = topic {
        out.push_str("&topic=");
        out.push_str(topic);
    }
    out
}

/// Width of one topic cell, its height and the height of a zone's title.
const CELL_W: u32 = 112;
const CELL_H: u32 = 124;
const ZONE_HEAD: u32 = 30;
const ZONE_GAP: u32 = 28;
const PER_ROW: usize = 3;
const ZONES_PER_ROW: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    /// Top-left corner of each domain's zone.
    pub zones: Vec<Point>,
    /// Centre of each topic's ring, domain by domain.
    pub nodes: Vec<Vec<Point>>,
}

/// Places the domains as zones, three to a row, and each domain's topics in
/// rows of three inside its zone. `sizes` is the topic count of each domain.
pub fn layout(sizes: &[usize]) -> Layout {
    let zone_w = CELL_W * PER_ROW as u32;
    let mut out = Layout::default();
    let mut top = 0;
    for row in sizes.chunks(ZONES_PER_ROW).enumerate() {
        let (index, row) = row;
        let mut tallest = 0;
        for (column, &count) in row.iter().enumerate() {
            let left = column as u32 * (zone_w + ZONE_GAP);
            out.zones.push(Point { x: left, y: top });
            let rows = count.div_ceil(PER_ROW) as u32;
            out.nodes.push(
                (0..count)
                    .map(|position| Point {
                        x: left + (position % PER_ROW) as u32 * CELL_W + CELL_W / 2,
                        y: top + ZONE_HEAD + (position / PER_ROW) as u32 * CELL_H + 36,
                    })
                    .collect(),
            );
            tallest = tallest.max(ZONE_HEAD + rows * CELL_H);
            out.width = out.width.max(left + zone_w);
        }
        top += tallest
            + if index + 1 < sizes.len().div_ceil(ZONES_PER_ROW) {
                ZONE_GAP
            } else {
                0
            };
    }
    out.height = top;
    out
}

fn horizon_label(locale: Locale, horizon: Horizon) -> &'static str {
    match horizon {
        Horizon::Today => locale.text("Today", "Hoje"),
        Horizon::Week => locale.text("In 7 days", "Em 7 dias"),
        Horizon::Exam => locale.text("On exam day", "No dia da prova"),
    }
}

/// The chosen day inside a sentence: "today", "in 7 days".
fn horizon_phrase(locale: Locale, horizon: Horizon) -> &'static str {
    match horizon {
        Horizon::Today => locale.text("today", "hoje"),
        Horizon::Week => locale.text("in 7 days", "em 7 dias"),
        Horizon::Exam => locale.text("on exam day", "no dia da prova"),
    }
}

fn memory_label(locale: Locale, memory: Memory) -> &'static str {
    match memory {
        Memory::Firm => locale.text("firm", "firme"),
        Memory::Cooling => locale.text("cooling", "esfriando"),
        Memory::Fading => locale.text("fading", "esquecendo"),
        Memory::Unknown => locale.text("no reviews yet", "sem revisões"),
    }
}

fn percent(value: f32) -> u32 {
    (value * 100.0).round().clamp(0.0, 100.0) as u32
}

/// One sentence about the whole track on the chosen day.
pub fn summary(locale: Locale, page: &KnowledgeMapPage) -> String {
    let topics = page.domains.iter().flat_map(|domain| &domain.topics);
    let (mut fading, mut cooling, mut tracked) = (0, 0, 0);
    for topic in topics {
        match topic.memory() {
            Memory::Fading => fading += 1,
            Memory::Cooling => cooling += 1,
            Memory::Firm => {}
            Memory::Unknown => continue,
        }
        tracked += 1;
    }
    if tracked == 0 {
        return locale
            .text(
                "No card of this track has been reviewed yet. Review a lesson's cards to see your memory here.",
                "Nenhum cartão desta trilha foi revisado ainda. Revise os cartões de uma aula para ver sua memória aqui.",
            )
            .to_owned();
    }
    if fading + cooling == 0 {
        return match locale {
            Locale::English => format!(
                "Every reviewed topic stays at or above 90% recall {}.",
                horizon_phrase(locale, page.horizon)
            ),
            Locale::Portuguese => format!(
                "Todos os tópicos revisados ficam com 90% ou mais de memória {}.",
                horizon_phrase(locale, page.horizon)
            ),
        };
    }
    match (page.horizon, locale) {
        (Horizon::Today, Locale::English) => format!(
            "{fading} {} fading and {cooling} cooling today. Choose a topic to act on it.",
            if fading == 1 { "topic" } else { "topics" }
        ),
        (Horizon::Today, Locale::Portuguese) => format!(
            "{fading} {} e {cooling} esfriando hoje. Escolha um tópico para agir.",
            if fading == 1 {
                "tópico esquecendo"
            } else {
                "tópicos esquecendo"
            }
        ),
        (horizon, Locale::English) => format!(
            "Without reviewing, {} {} will be below 90% recall {}.",
            fading + cooling,
            if fading + cooling == 1 {
                "topic"
            } else {
                "topics"
            },
            horizon_phrase(locale, horizon)
        ),
        (horizon, Locale::Portuguese) => format!(
            "Sem revisar, {} {} abaixo de 90% de memória {}.",
            fading + cooling,
            if fading + cooling == 1 {
                "tópico estará"
            } else {
                "tópicos estarão"
            },
            horizon_phrase(locale, horizon)
        ),
    }
}

/// What the panel says about the selected topic's memory.
fn forecast(locale: Locale, page: &KnowledgeMapPage, topic: &MapTopic, ready: bool) -> String {
    let when = horizon_phrase(locale, page.horizon);
    if !topic.started {
        return match (ready && page.graph, locale) {
            (true, _) => locale
                .text(
                    "Not studied yet. Its prerequisites are good enough to start.",
                    "Ainda não estudado. Os pré-requisitos já estão bons o bastante para começar.",
                )
                .to_owned(),
            (false, _) => locale
                .text("Not studied yet.", "Ainda não estudado.")
                .to_owned(),
        };
    }
    match topic.memory() {
        Memory::Unknown => locale
            .text(
                "No card of this topic has been reviewed yet, so there is no memory to forecast.",
                "Nenhum cartão deste tópico foi revisado ainda, então não há memória para prever.",
            )
            .to_owned(),
        Memory::Firm => match (topic.review_in, locale) {
            (Some(days), Locale::English) if days > 0 => format!(
                "Firm memory {when}. The next review is due in {days} {}.",
                if days == 1 { "day" } else { "days" }
            ),
            (Some(days), Locale::Portuguese) if days > 0 => format!(
                "Memória firme {when}. A próxima revisão vence daqui a {days} {}.",
                if days == 1 { "dia" } else { "dias" }
            ),
            (_, Locale::English) => format!("Firm memory {when}."),
            (_, Locale::Portuguese) => format!("Memória firme {when}."),
        },
        Memory::Cooling | Memory::Fading => {
            let minutes =
                (topic.due.max(1) * learning_domain::session_plan::CARD_SECONDS).div_ceil(60);
            match (page.horizon, locale) {
                (Horizon::Today, Locale::English) => format!(
                    "Your memory of this topic is already below 90%. A {minutes}-minute review now saves relearning it later."
                ),
                (Horizon::Today, Locale::Portuguese) => format!(
                    "Sua memória deste tópico já está abaixo de 90%. Uma revisão de {minutes} minutos agora evita reaprender depois."
                ),
                (_, Locale::English) => format!(
                    "Your memory of this topic will be below 90% {when}. A {minutes}-minute review now saves relearning it later."
                ),
                (_, Locale::Portuguese) => format!(
                    "Sua memória deste tópico estará abaixo de 90% {when}. Uma revisão de {minutes} minutos agora evita reaprender depois."
                ),
            }
        }
    }
}

struct Action {
    label: String,
    detail: String,
    time: String,
    href: String,
    primary: bool,
}

fn actions(locale: Locale, page: &KnowledgeMapPage, topic: &MapTopic) -> Vec<Action> {
    let code = locale.code();
    let mastered = topic.mastery.is_some_and(|mastery| mastery >= MASTERED);
    let memory = topic.memory();
    let mut out = Vec::new();
    if !mastered && let Some((edition, title, minutes)) = &topic.lesson {
        out.push(Action {
            label: if topic.started {
                locale.text("Reinforce the lesson", "Reforçar a aula")
            } else {
                locale.text("Learn", "Aprender")
            }
            .to_owned(),
            detail: title.clone(),
            time: format!("{minutes} min"),
            href: format!("/{code}/lessons/{edition}"),
            primary: true,
        });
    }
    if topic.cards > 0 {
        let detail = match (topic.due, locale) {
            (0, _) => locale
                .text(
                    "nothing due; optional review",
                    "nada vencido; revisão opcional",
                )
                .to_owned(),
            (due, Locale::English) => format!(
                "{due} {} due {}",
                if due == 1 { "card" } else { "cards" },
                horizon_phrase(locale, page.horizon)
            ),
            (due, Locale::Portuguese) => format!(
                "{due} {} {}",
                if due == 1 {
                    "cartão vence"
                } else {
                    "cartões vencem"
                },
                horizon_phrase(locale, page.horizon)
            ),
        };
        let minutes = (topic.due.max(1) * learning_domain::session_plan::CARD_SECONDS).div_ceil(60);
        out.push(Action {
            label: locale.text("Review", "Revisar").to_owned(),
            detail,
            time: format!("{minutes} min"),
            href: topic.review.clone(),
            primary: out.is_empty() && memory.needs_review(),
        });
    }
    if let Some((edition, ..)) = &topic.lesson {
        if topic.lab {
            out.push(Action {
                label: locale.text("Practise", "Praticar").to_owned(),
                detail: locale
                    .text(
                        "cluster lab, graded automatically",
                        "lab em cluster com correção automática",
                    )
                    .to_owned(),
                time: "15 min".into(),
                href: format!("/{code}/lessons/{edition}#lesson-next"),
                primary: false,
            });
        } else if topic.questions > 0 {
            out.push(Action {
                label: locale.text("Practise", "Praticar").to_owned(),
                detail: match locale {
                    Locale::English => format!("{} questions of this topic", topic.questions),
                    Locale::Portuguese => format!("{} questões deste tópico", topic.questions),
                },
                time: "10 min".into(),
                href: format!("/{code}/lessons/{edition}#lesson-questions"),
                primary: false,
            });
        }
    }
    if !out.iter().any(|action| action.primary)
        && let Some(first) = out.first_mut()
    {
        first.primary = true;
    }
    out
}

fn topic_aria(locale: Locale, topic: &MapTopic, step: Option<usize>) -> String {
    let mastery = topic.mastery.filter(|_| topic.started).map_or_else(
        || locale.text("not started", "não iniciado").to_owned(),
        |mastery| format!("{mastery}%"),
    );
    let mut text = match locale {
        Locale::English => format!(
            "{}, mastery {mastery}, memory {}",
            topic.label,
            memory_label(locale, topic.memory())
        ),
        Locale::Portuguese => format!(
            "{}, domínio {mastery}, memória {}",
            topic.label,
            memory_label(locale, topic.memory())
        ),
    };
    if let Some(step) = step {
        text.push_str(&match locale {
            Locale::English => format!(", step {} of the suggested path", step + 1),
            Locale::Portuguese => format!(", passo {} do caminho sugerido", step + 1),
        });
    }
    text
}

fn band(mastery: u8) -> &'static str {
    if mastery >= MASTERED {
        "high"
    } else if mastery >= 50 {
        "mid"
    } else {
        "low"
    }
}

pub fn knowledge_map_screen(locale: Locale, page: KnowledgeMapPage) -> AnyView {
    let key = page.track.key.clone();
    let tracks = page
        .tracks
        .iter()
        .map(|track| {
            let current = track.key == key;
            view! {
                <a href=address(locale, &track.key, page.horizon, None)
                    aria-current=current.then_some("page")>{track.title.clone()}</a>
            }
        })
        .collect_view();
    let horizons = Horizon::ALL
        .into_iter()
        .filter(|horizon| horizon.days(page.days_to_exam).is_some())
        .map(|horizon| {
            let current = horizon == page.horizon;
            view! {
                <a href=address(locale, &key, horizon, page.selected.as_deref())
                    aria-current=current.then_some("true")>{horizon_label(locale, horizon)}</a>
            }
        })
        .collect_view();

    let sizes: Vec<usize> = page
        .domains
        .iter()
        .map(|domain| domain.topics.len())
        .collect();
    let placed = layout(&sizes);
    let mut centres = std::collections::HashMap::new();
    for (domain, points) in page.domains.iter().zip(&placed.nodes) {
        for (topic, point) in domain.topics.iter().zip(points) {
            centres.insert(topic.id.as_str(), *point);
        }
    }
    let on_path = |a: &str, b: &str| {
        page.path
            .windows(2)
            .any(|pair| (pair[0] == a && pair[1] == b) || (pair[0] == b && pair[1] == a))
    };
    let mut lines: Vec<(Point, Point, bool)> = page
        .edges
        .iter()
        .filter_map(|(from, to)| {
            Some((
                *centres.get(from.as_str())?,
                *centres.get(to.as_str())?,
                on_path(from, to),
            ))
        })
        .collect();
    for pair in page.path.windows(2) {
        let drawn = page.edges.iter().any(|(from, to)| {
            (from == &pair[0] && to == &pair[1]) || (from == &pair[1] && to == &pair[0])
        });
        if !drawn
            && let (Some(a), Some(b)) =
                (centres.get(pair[0].as_str()), centres.get(pair[1].as_str()))
        {
            lines.push((*a, *b, true));
        }
    }
    let lines = lines
        .into_iter()
        .map(|(a, b, path)| {
            view! {
                <line x1=a.x.to_string() y1=a.y.to_string() x2=b.x.to_string() y2=b.y.to_string()
                    data-path=path.then_some("true")></line>
            }
        })
        .collect_view();
    let zones = page
        .domains
        .iter()
        .zip(&placed.zones)
        .map(|(domain, corner)| {
            view! {
                <span class="map-zone" style=format!("left:{}px;top:{}px", corner.x, corner.y)>
                    {domain.title.clone()}
                </span>
            }
        })
        .collect_view();
    let selected = page.selected.as_deref();
    let nodes = page
        .domains
        .iter()
        .zip(&placed.nodes)
        .flat_map(|(domain, points)| domain.topics.iter().zip(points.iter().copied()))
        .map(|(topic, point)| {
            let step = page.path.iter().position(|id| id == &topic.id);
            let current = selected == Some(topic.id.as_str());
            let mastery = topic.mastery.filter(|_| topic.started);
            let ring = mastery.map_or_else(String::new, |mastery| format!("--mastery:{mastery}%"));
            let shown = mastery.map_or_else(
                || locale.text("new", "novo").to_owned(),
                |mastery| format!("{mastery}%"),
            );
            view! {
                <a class="map-node" href=address(locale, &key, page.horizon, Some(&topic.id))
                    style=format!("left:{}px;top:{}px", point.x, point.y)
                    aria-label=topic_aria(locale, topic, step)
                    aria-current=current.then_some("true")
                    data-memory=topic.memory().as_str()
                    data-band=mastery.map(band)
                    data-path=step.is_some().then_some("true")>
                    <span class="map-ring" style=ring><b>{shown}</b><i aria-hidden="true"></i></span>
                    <span class="map-label">{topic.label.clone()}</span>
                </a>
            }
        })
        .collect_view();

    let all: Vec<(&MapDomain, &MapTopic)> = page
        .domains
        .iter()
        .flat_map(|domain| domain.topics.iter().map(move |topic| (domain, topic)))
        .collect();
    let panel = selected
        .and_then(|id| all.iter().find(|(_, topic)| topic.id == id))
        .map(|(domain, topic)| {
            let requires: Vec<&MapTopic> = topic
                .requires
                .iter()
                .filter_map(|id| all.iter().find(|(_, other)| &other.id == id).map(|(_, other)| *other))
                .collect();
            let ready = requires
                .iter()
                .all(|other| other.mastery.is_some_and(|mastery| mastery >= MASTERED));
            let memory = topic.memory();
            let mastery = if topic.started {
                topic.mastery.map_or_else(|| "—".to_owned(), |mastery| format!("{mastery}%"))
            } else {
                locale.text("New", "Novo").to_owned()
            };
            let recall = topic.recall.map_or_else(|| "—".to_owned(), |recall| format!("{}%", percent(recall)));
            let lessons = (topic.lessons > 0).then(|| match locale {
                Locale::English => format!("{} of {} lessons completed", topic.completed, topic.lessons),
                Locale::Portuguese => format!("{} de {} aulas concluídas", topic.completed, topic.lessons),
            });
            let prerequisites = page.graph.then(|| {
                let chips = requires
                    .iter()
                    .map(|other| {
                        let strong = other.mastery.is_some_and(|mastery| mastery >= MASTERED);
                        let label = match other.mastery.filter(|_| other.started) {
                            Some(mastery) => format!("{} · {mastery}%", other.label),
                            None => other.label.clone(),
                        };
                        view! {
                            <li><a href=address(locale, &key, page.horizon, Some(&other.id))
                                data-ready=strong.then_some("true")>{label}</a></li>
                        }
                    })
                    .collect_view();
                view! {
                    <div class="map-panel-block">
                        <h3>{locale.text("Depends on", "Depende de")}</h3>
                        {if requires.is_empty() {
                            view! { <p>{locale.text("Nothing. It is a good starting point.", "Nada. É um bom ponto de partida.")}</p> }.into_any()
                        } else {
                            view! { <ul class="map-requires">{chips}</ul> }.into_any()
                        }}
                    </div>
                }
            });
            let actions = actions(locale, &page, topic);
            let empty = actions.is_empty();
            let actions = actions
                .into_iter()
                .map(|action| {
                    view! {
                        <li><a class="map-action" href=action.href data-primary=action.primary.then_some("true")>
                            <span><b>{action.label}</b><small>{action.detail}</small></span>
                            <em>{action.time}</em>
                        </a></li>
                    }
                })
                .collect_view();
            view! {
                <aside class="map-panel" aria-labelledby="map-topic">
                    <p class="map-panel-domain">{domain.title.clone()}</p>
                    <h2 id="map-topic">{topic.label.clone()}</h2>
                    <dl class="map-stats">
                        <div><dt>{locale.text("Mastery", "Domínio")}</dt><dd>{mastery}</dd></div>
                        <div data-memory=memory.as_str()>
                            <dt>{locale.text("Memory", "Memória")}" "{horizon_phrase(locale, page.horizon)}</dt>
                            <dd>{recall}</dd>
                        </div>
                    </dl>
                    <p class="map-forecast">{forecast(locale, &page, topic, ready)}</p>
                    {lessons.map(|lessons| view! { <p class="map-lessons">{lessons}</p> })}
                    {prerequisites}
                    {page.explain.as_ref().zip(topic.lesson.as_ref()).map(|(csrf, (edition, ..))| view! {
                        <div class="map-panel-block">
                            <h3>{locale.text("Explain another way", "Explicar de outro jeito")}</h3>
                            <div class="map-explain">{crate::explanation_page::style_forms(locale, edition, csrf, None)}</div>
                        </div>
                    })}
                    <div class="map-panel-block">
                        <h3>{locale.text("What to do now", "O que fazer agora")}</h3>
                        {if empty {
                            view! { <p>{locale.text(
                                "This topic has no lesson, card or question in this language yet.",
                                "Este tópico ainda não tem aula, cartão nem questão neste idioma.",
                            )}</p> }.into_any()
                        } else {
                            view! { <ul class="map-actions">{actions}</ul> }.into_any()
                        }}
                    </div>
                </aside>
            }
        });

    let summary = summary(locale, &page);
    let size = format!("width:{}px;height:{}px", placed.width, placed.height);
    let svg_size = size.clone();
    let view_box = format!("0 0 {} {}", placed.width, placed.height);
    view! {
        <div class="page knowledge-map">
            {(page.tracks.len() > 1).then(|| view! {
                <nav class="map-tracks" aria-label=locale.text("Track", "Trilha")>
                    <span>{locale.text("Track", "Trilha")}</span>{tracks}
                </nav>
            })}
            <div class="map-body">
                <section class="map-main" aria-labelledby="map-title">
                    <header class="map-head">
                        <div>
                            <h1 id="map-title">{locale.text("Knowledge map", "Mapa do conhecimento")}" · "{page.track.title.clone()}</h1>
                            <p>{summary}</p>
                        </div>
                        <nav class="map-horizons" aria-label=locale.text("Memory forecast", "Previsão da memória")>
                            <span>{locale.text("See memory", "Ver memória")}</span>
                            <div>{horizons}</div>
                        </nav>
                    </header>
                    <div class="map-canvas">
                        <div class="map-plane" style=size>
                            <svg class="map-edges" aria-hidden="true" viewBox=view_box style=svg_size>{lines}</svg>
                            {zones}
                            {nodes}
                        </div>
                    </div>
                    <ul class="map-legend">
                        <li><i class="legend-mastery" aria-hidden="true"></i>{locale.text("Topic mastery", "Domínio do tópico")}</li>
                        <li><i class="legend-firm" aria-hidden="true"></i>{locale.text("Firm memory", "Memória firme")}</li>
                        <li><i class="legend-cooling" aria-hidden="true"></i>{locale.text("Cooling", "Esfriando")}</li>
                        <li><i class="legend-fading" aria-hidden="true"></i>{locale.text("Fading", "Esquecendo")}</li>
                        <li><i class="legend-path" aria-hidden="true"></i>{locale.text("Suggested path", "Caminho sugerido")}</li>
                    </ul>
                </section>
                {panel}
            </div>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_fill_rows_of_three_zones() {
        let placed = layout(&[8, 6, 3, 5, 5]);
        assert_eq!(placed.zones.len(), 5);
        assert_eq!(
            placed.zones[3],
            Point {
                x: 0,
                y: ZONE_HEAD + 3 * CELL_H + ZONE_GAP
            }
        );
        assert_eq!(placed.nodes[0].len(), 8);
        assert_eq!(
            placed.nodes[0][3].y,
            placed.nodes[0][0].y + CELL_H,
            "fourth topic wraps"
        );
        assert_eq!(placed.width, 3 * 3 * CELL_W + 2 * ZONE_GAP);
        assert_eq!(placed.height, placed.zones[3].y + ZONE_HEAD + 2 * CELL_H);
    }

    #[test]
    fn the_address_keeps_only_what_differs_from_the_default() {
        assert_eq!(
            address(Locale::Portuguese, "p1", Horizon::Today, None),
            "/pt-BR/map?track=p1"
        );
        assert_eq!(
            address(Locale::English, "p1", Horizon::Exam, Some("networking-2")),
            "/en-US/map?track=p1&horizon=exam&topic=networking-2"
        );
    }

    fn topic(id: &str, mastery: Option<u8>, recall: Option<f32>) -> MapTopic {
        MapTopic {
            id: id.into(),
            label: id.into(),
            mastery,
            recall,
            started: true,
            cards: 4,
            due: 2,
            review_in: Some(3),
            lessons: 2,
            completed: 1,
            lesson: Some(("e1".into(), "Lesson".into(), 9)),
            questions: 12,
            lab: true,
            review: "/pt-BR/reviews?deck=p1%3Anetworking".into(),
            requires: Vec::new(),
        }
    }

    fn page(horizon: Horizon, topics: Vec<MapTopic>) -> KnowledgeMapPage {
        KnowledgeMapPage {
            tracks: vec![MapTrack {
                key: "p1".into(),
                title: "CKA".into(),
            }],
            track: MapTrack {
                key: "p1".into(),
                title: "CKA".into(),
            },
            horizon,
            days_to_exam: Some(23),
            domains: vec![MapDomain {
                title: "Redes".into(),
                topics,
            }],
            edges: Vec::new(),
            graph: false,
            path: vec!["netpol".into()],
            selected: Some("netpol".into()),
            explain: Some("explain-key".into()),
        }
    }

    #[test]
    fn the_summary_counts_topics_below_firm_memory() {
        let topics = vec![
            topic("netpol", Some(62), Some(0.7)),
            topic("svc", Some(88), Some(0.85)),
            topic("pods", Some(95), Some(0.95)),
        ];
        assert_eq!(
            summary(Locale::Portuguese, &page(Horizon::Today, topics.clone())),
            "1 tópico esquecendo e 1 esfriando hoje. Escolha um tópico para agir."
        );
        assert_eq!(
            summary(Locale::English, &page(Horizon::Week, topics)),
            "Without reviewing, 2 topics will be below 90% recall in 7 days."
        );
        assert!(
            summary(
                Locale::English,
                &page(Horizon::Today, vec![topic("x", None, None)])
            )
            .starts_with("No card of this track")
        );
        assert_eq!(
            summary(
                Locale::English,
                &page(Horizon::Exam, vec![topic("x", Some(90), Some(0.95))])
            ),
            "Every reviewed topic stays at or above 90% recall on exam day."
        );
    }

    #[test]
    fn a_weak_topic_offers_its_lesson_first_and_a_lab_to_practise() {
        let page = page(Horizon::Today, vec![topic("netpol", Some(62), Some(0.7))]);
        let html = knowledge_map_screen(Locale::Portuguese, page).to_html();
        assert!(html.contains("Mapa do conhecimento"), "{html}");
        assert!(html.contains("Reforçar a aula"));
        assert!(
            html.contains("href=\"/pt-BR/lessons/e1\" data-primary=\"true\""),
            "{html}"
        );
        assert!(html.contains("2 cartões vencem hoje"));
        assert!(html.contains("lab em cluster com correção automática"));
        assert!(html.contains("já está abaixo de 90%"));
        assert!(html.contains("data-memory=\"fading\""));
        assert!(html.contains("passo 1 do caminho sugerido"));
        assert!(html.contains("1 de 2 aulas concluídas"));
        assert!(
            !html.contains("Depende de"),
            "no prerequisite graph, no section"
        );
        assert!(
            html.contains("Explicar de outro jeito")
                && html.contains("action=\"/pt-BR/explanations\"")
        );
        assert!(
            html.contains("name=\"edition\" value=\"e1\"") && html.contains("Com exemplo prático")
        );
    }

    #[test]
    fn the_exam_horizon_is_offered_only_with_an_exam_date() {
        let mut without = page(Horizon::Today, vec![topic("netpol", Some(80), Some(0.95))]);
        without.days_to_exam = None;
        let html = knowledge_map_screen(Locale::English, without).to_html();
        assert!(!html.contains("On exam day"));
        assert!(html.contains("Firm memory today. The next review is due in 3 days."));
        let with = page(Horizon::Exam, vec![topic("netpol", Some(80), Some(0.95))]);
        let html = knowledge_map_screen(Locale::English, with).to_html();
        assert!(html.contains("On exam day"));
    }
}
