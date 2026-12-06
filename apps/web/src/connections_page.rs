//! Connections graph (ADR 0029): the learner's lessons, notes, highlights,
//! missed questions and drawings drawn as one graph of related subjects, with
//! the selected item's links, mentions, related subjects and suggestions.
//!
//! The server lays the graph out, so the page needs no script: every point
//! is a link that selects it, the filters are a GET form and "Connect" posts
//! a form with a session-bound key.

use crate::Locale;
use learning_domain::connections::{Graph, Kind, Relation, layout, parse_item_id};
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};

pub const VIEWS: [&str; 3] = ["all", "neighbors", "two"];
pub const KINDS: [&str; 5] = ["lesson", "note", "highlight", "question", "drawing"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphNode {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    /// Colour of the item's track: 1 to 6, 0 for an item without a track.
    pub tone: u8,
    pub label: bool,
    pub focus: bool,
    pub dim: bool,
    /// Selects the item on this page.
    pub href: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphEdge {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub relation: String,
    /// An edge of the selected item.
    pub active: bool,
    pub bridge: bool,
    pub dim: bool,
}

/// Another item in the selected item's panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Neighbor {
    pub title: String,
    pub kind: String,
    pub tone: u8,
    pub other_track: bool,
    pub href: String,
    /// The item's id, for "Connect".
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Focus {
    pub id: String,
    pub kind: String,
    pub tone: u8,
    pub track: Option<String>,
    pub title: String,
    pub excerpt: String,
    pub open: String,
    /// "Create flashcards" for a lesson.
    pub cards: Option<String>,
    /// The typed links of a lesson note, on the knowledge map.
    pub note_links: Option<String>,
    pub links: Vec<Neighbor>,
    pub mentions: Vec<Neighbor>,
    pub related: Vec<Neighbor>,
    pub suggestions: Vec<Neighbor>,
    /// Connections the learner made, which they can remove.
    pub own: Vec<Neighbor>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectionsGraph {
    pub width: f64,
    pub height: f64,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub focus: Option<Focus>,
    pub view: String,
    /// Each kind, how many items it has and whether it is shown.
    pub kinds: Vec<(String, usize, bool)>,
    /// Track names with their colour.
    pub tracks: Vec<(String, u8)>,
    pub bridges: bool,
    pub query: String,
    pub items: usize,
    pub links: usize,
    pub bridge_count: usize,
    pub csrf: String,
    /// The search found nothing.
    pub not_found: bool,
}

/// How the page opens an item, besides the item itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub open: String,
    pub cards: Option<String>,
    pub note_links: Option<String>,
    /// A lesson of an active track the learner has not studied or annotated:
    /// it feeds suggestions and is drawn only when selected.
    pub background: bool,
}

/// What the learner asked to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub focus: Option<String>,
    pub view: Option<String>,
    pub query: String,
    /// The kinds to show; `None` shows them all.
    pub kinds: Option<Vec<String>>,
    pub bridges: bool,
}

const WIDTH: f64 = 880.0;
const HEIGHT: f64 = 660.0;
const MARGIN: f64 = 48.0;
const SUGGESTIONS: usize = 4;

fn tone_of(tracks: &[String], track: Option<&str>) -> u8 {
    track
        .and_then(|track| tracks.iter().position(|t| t == track))
        .map_or(0, |position| (position % 6) as u8 + 1)
}

/// Plain prose of a Markdown text for the selected item's panel.
pub fn excerpt(body: &str) -> String {
    let prose: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("```") && !line.starts_with('|'))
        .map(|line| line.trim_start_matches(['#', '>', '-', '*', ' ']))
        .collect();
    let flat = prose.join(" ").replace(['`', '*'], "");
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 240 {
        flat
    } else {
        format!("{}…", flat.chars().take(240).collect::<String>().trim_end())
    }
}

/// The page for a request: the selected item (asked for, or the best search
/// match), the items drawn in the view with their layout, and the selected
/// item's links, mentions, related subjects and suggestions. `entries` follow
/// the graph's items; `own` are the connections the learner made.
pub fn present(
    locale: Locale,
    full: &Graph,
    entries: &[Entry],
    programs: &HashMap<String, String>,
    own: &[(String, String)],
    request: Request,
    csrf: String,
) -> ConnectionsGraph {
    // Colours follow the tracks' weight in the learner's items: the track
    // with the most drawn items takes the accent.
    let mut weight: HashMap<&str, usize> = HashMap::new();
    for (item, entry) in full.items.iter().zip(entries) {
        if let Some(track) = item.track.as_deref().filter(|_| !entry.background) {
            *weight.entry(track).or_default() += 1;
        }
    }
    let mut tracks: Vec<String> = programs.keys().cloned().collect();
    tracks.sort_by(|a, b| {
        weight
            .get(b.as_str())
            .unwrap_or(&0)
            .cmp(weight.get(a.as_str()).unwrap_or(&0))
            .then(a.cmp(b))
    });

    // The selected item: the requested one, or the best search match.
    let query_text: String = request.query.trim().chars().take(120).collect();
    let mut not_found = false;
    let mut focus = request
        .focus
        .as_deref()
        .filter(|id| parse_item_id(id).is_some())
        .and_then(|id| full.find(id));
    if !query_text.is_empty() {
        let needle = query_text.to_lowercase();
        let found = full
            .items
            .iter()
            .enumerate()
            .filter(|(i, item)| {
                item.title.to_lowercase().contains(&needle)
                    && (!entries[*i].background || item.title.to_lowercase() == needle)
            })
            .max_by_key(|(i, _)| (full.degree(*i), std::cmp::Reverse(*i)))
            .map(|(i, _)| i);
        not_found = found.is_none();
        focus = found.or(focus);
    }

    // Items drawn: everything but background lessons, plus the selection.
    let drawn: Vec<usize> = (0..full.items.len())
        .filter(|&i| !entries[i].background || Some(i) == focus)
        .collect();
    let visible = full.subgraph(&drawn);
    let focus_visible = focus.and_then(|f| drawn.iter().position(|&i| i == f));
    let view = request
        .view
        .as_deref()
        .filter(|view| VIEWS.contains(view) && focus_visible.is_some())
        .unwrap_or("all")
        .to_owned();
    let shown_kinds: HashSet<&str> = match &request.kinds {
        None => KINDS.into_iter().collect(),
        Some(kinds) => kinds
            .iter()
            .map(String::as_str)
            .filter(|k| KINDS.contains(k))
            .collect(),
    };
    let near = focus_visible.map(|f| {
        visible.within(
            f,
            match view.as_str() {
                "neighbors" => 1,
                "two" => 2,
                _ => 1,
            },
        )
    });
    let keep: Vec<usize> = (0..visible.items.len())
        .filter(|&i| {
            Some(i) == focus_visible
                || (shown_kinds.contains(visible.items[i].kind.as_str())
                    && (view == "all" || near.as_ref().is_some_and(|near| near.contains(&i))))
        })
        .collect();
    let drawn_graph = visible.subgraph(&keep);
    let positions = layout(&drawn_graph, WIDTH, HEIGHT, MARGIN);
    let center = focus_visible.and_then(|f| keep.iter().position(|&i| i == f));
    let close = center.map(|c| drawn_graph.within(c, 1)).unwrap_or_default();
    let base = format!("/{}/notebook/graph", locale.code());
    let select = |id: &str| {
        let mut href = format!("{base}?focus={id}");
        if view != "all" {
            href.push_str(&format!("&view={view}"));
        }
        href
    };
    let nodes: Vec<GraphNode> = drawn_graph
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let degree = drawn_graph.degree(i);
            let radius = match item.kind {
                Kind::Lesson => 6.0 + (degree.min(10) as f64) * 0.9,
                Kind::Note => 6.0 + (degree.min(6) as f64) * 0.5,
                _ => 5.5,
            };
            GraphNode {
                id: item.id.clone(),
                kind: item.kind.as_str().to_owned(),
                title: item.title.clone(),
                x: (positions[i].0 * 10.0).round() / 10.0,
                y: (positions[i].1 * 10.0).round() / 10.0,
                radius,
                tone: tone_of(&tracks, item.track.as_deref()),
                label: Some(i) == center
                    || close.contains(&i)
                    || degree >= 4
                    || view != "all"
                    || drawn_graph.items.len() <= 12,
                focus: Some(i) == center,
                dim: center.is_some() && view == "all" && !close.contains(&i),
                href: select(&item.id),
            }
        })
        .collect();
    let edges: Vec<GraphEdge> = drawn_graph
        .edges
        .iter()
        .map(|edge| {
            let active = center.is_some_and(|c| edge.from == c || edge.to == c);
            GraphEdge {
                from: (nodes[edge.from].x, nodes[edge.from].y),
                to: (nodes[edge.to].x, nodes[edge.to].y),
                relation: edge.relation.as_str().to_owned(),
                active,
                bridge: drawn_graph.is_bridge(edge),
                dim: center.is_some() && !active,
            }
        })
        .collect();
    let bridge_count = drawn_graph
        .edges
        .iter()
        .filter(|e| drawn_graph.is_bridge(e))
        .count();

    let own_pairs: HashSet<(String, String)> = own.iter().cloned().collect();
    let focus_panel = focus.map(|f| {
        let item = &full.items[f];
        let neighbor = |other: usize| {
            let o = &full.items[other];
            Neighbor {
                title: o.title.clone(),
                kind: o.kind.as_str().to_owned(),
                tone: tone_of(&tracks, o.track.as_deref()),
                other_track: item.track.is_some() && o.track.is_some() && o.track != item.track,
                href: select(&o.id),
                id: o.id.clone(),
            }
        };
        let mut links = Vec::new();
        let mut mentions = Vec::new();
        let mut related = Vec::new();
        let mut mine = Vec::new();
        for (other, relation) in full.neighbors(f) {
            let pair = {
                let (a, b) = (item.id.clone(), full.items[other].id.clone());
                if a < b { (a, b) } else { (b, a) }
            };
            match relation {
                Relation::Link if own_pairs.contains(&pair) => mine.push(neighbor(other)),
                Relation::Link | Relation::Part => links.push(neighbor(other)),
                Relation::Mention => mentions.push(neighbor(other)),
                Relation::Related => related.push(neighbor(other)),
            }
        }
        let source = &entries[f];
        Focus {
            id: item.id.clone(),
            kind: item.kind.as_str().to_owned(),
            tone: tone_of(&tracks, item.track.as_deref()),
            track: item.track.as_ref().and_then(|t| programs.get(t)).cloned(),
            title: item.title.clone(),
            excerpt: excerpt(&item.text),
            open: source.open.clone(),
            cards: source.cards.clone(),
            note_links: source.note_links.clone(),
            links,
            mentions,
            related,
            suggestions: full
                .suggestions(f, SUGGESTIONS)
                .into_iter()
                .map(|(o, _)| neighbor(o))
                .collect(),
            own: mine,
        }
    });
    let kinds = KINDS
        .iter()
        .map(|kind| {
            let count = visible
                .items
                .iter()
                .filter(|item| item.kind.as_str() == *kind)
                .count();
            ((*kind).to_owned(), count, shown_kinds.contains(kind))
        })
        .collect();
    let legend = tracks
        .iter()
        .filter(|t| {
            visible
                .items
                .iter()
                .any(|item| item.track.as_ref() == Some(t))
        })
        .map(|t| {
            (
                programs.get(t).cloned().unwrap_or_else(|| t.clone()),
                tone_of(&tracks, Some(t)),
            )
        })
        .collect();
    ConnectionsGraph {
        width: WIDTH,
        height: HEIGHT,
        items: nodes.len(),
        links: edges.len(),
        nodes,
        edges,
        focus: focus_panel,
        view,
        kinds,
        tracks: legend,
        bridges: request.bridges,
        query: query_text,
        bridge_count,
        csrf,
        not_found,
    }
}

pub fn kind_label(locale: Locale, kind: &str, plural: bool) -> &'static str {
    match (kind, plural) {
        ("lesson", false) => locale.text("Lesson", "Aula"),
        ("lesson", true) => locale.text("Lessons", "Aulas"),
        ("note", false) => locale.text("Note", "Nota"),
        ("note", true) => locale.text("Notes", "Notas"),
        ("highlight", false) => locale.text("Highlight", "Destaque"),
        ("highlight", true) => locale.text("Highlights", "Destaques"),
        ("question", false) => locale.text("Question", "Questão"),
        ("question", true) => locale.text("Questions", "Questões"),
        ("drawing", false) => locale.text("Drawing", "Desenho"),
        _ => locale.text("Drawings", "Desenhos"),
    }
}

fn shape(node: &GraphNode) -> AnyView {
    let (x, y, r) = (node.x, node.y, node.radius);
    match node.kind.as_str() {
        "question" => view! {
            <rect class="cx-mark" x=x - r y=y - r width=r * 2.0 height=r * 2.0 rx="3"></rect>
        }
        .into_any(),
        "drawing" => view! {
            <rect class="cx-mark" x=x - r y=y - r width=r * 2.0 height=r * 2.0 rx="2"
                transform=format!("rotate(45 {x} {y})")></rect>
        }
        .into_any(),
        _ => view! { <circle class="cx-mark" cx=x cy=y r=r></circle> }.into_any(),
    }
}

fn neighbor_list(locale: Locale, title: String, rows: Vec<Neighbor>) -> impl IntoView {
    (!rows.is_empty()).then(|| {
        let count = rows.len();
        view! {
            <section class="cx-list">
                <h3>{title}" · "{count}</h3>
                <ul>
                    {rows.into_iter().map(|row| view! {
                        <li><a href=row.href data-tone=row.tone>
                            <span class="cx-dot" aria-hidden="true"></span>
                            <span class="cx-list-title">{row.title}</span>
                            <small>{kind_label(locale, &row.kind, false)}
                                {row.other_track.then(|| locale.text(" · other track", " · outra trilha"))}</small>
                        </a></li>
                    }).collect_view()}
                </ul>
            </section>
        }
    })
}

fn focus_panel(locale: Locale, focus: Focus, csrf: String, action: String) -> impl IntoView {
    let Focus {
        id,
        kind,
        tone,
        track,
        title,
        excerpt,
        open,
        cards,
        note_links,
        links,
        mentions,
        related,
        suggestions,
        own,
    } = focus;
    let source = id.clone();
    let remove_action = format!("{action}/remove");
    let remove_csrf = csrf.clone();
    let remove_source = id.clone();
    view! {
        <aside class="cx-detail" aria-labelledby="cx-detail-title">
            <p class="cx-kind" data-tone=tone><span class="cx-dot" aria-hidden="true"></span>
                {kind_label(locale, &kind, false)}{track.map(|track| view! { " · "{track} })}</p>
            <h2 id="cx-detail-title">{title}</h2>
            {(!excerpt.is_empty()).then(|| view! { <p class="cx-excerpt">{excerpt}</p> })}
            <div class="cx-actions">
                <a class="button primary" href=open>{locale.text("Open", "Abrir")}</a>
                {cards.map(|href| view! { <a class="button" href=href>{locale.text("Create flashcards", "Criar flashcards")}</a> })}
                {note_links.map(|href| view! { <a class="button" href=href>{locale.text("Note links", "Links da nota")}</a> })}
            </div>
            {neighbor_list(locale, locale.text("Links in this item", "Links neste item").to_owned(), links)}
            {neighbor_list(locale, locale.text("Mentioned in", "Mencionado em").to_owned(), mentions)}
            {neighbor_list(locale, locale.text("Related subjects", "Assuntos correlatos").to_owned(), related)}
            {(!own.is_empty()).then(|| view! {
                <section class="cx-list">
                    <h3>{locale.text("Your connections", "Suas conexões")}</h3>
                    <ul>{own.into_iter().map(|row| view! {
                        <li class="cx-own">
                            <a href=row.href data-tone=row.tone><span class="cx-dot" aria-hidden="true"></span>
                                <span class="cx-list-title">{row.title.clone()}</span></a>
                            <form method="post" action=remove_action.clone()>
                                <input type="hidden" name="csrf" value=remove_csrf.clone()/>
                                <input type="hidden" name="source" value=remove_source.clone()/>
                                <input type="hidden" name="target" value=row.id/>
                                <button type="submit" class="quiet" aria-label=format!("{} {}", locale.text("Remove connection to", "Remover conexão com"), row.title)>
                                    {locale.text("Remove", "Remover")}</button>
                            </form>
                        </li>
                    }).collect_view()}</ul>
                </section>
            })}
            {(!suggestions.is_empty()).then(|| view! {
                <section class="cx-suggestions">
                    <h3>{locale.text("Suggested connections", "Conexões sugeridas")}</h3>
                    <p>{locale.text(
                        "Subjects whose texts share their key words with this one, other tracks first.",
                        "Assuntos cujos textos compartilham palavras-chave com este, outras trilhas primeiro.")}</p>
                    <ul>{suggestions.into_iter().map(|row| view! {
                        <li>
                            <a href=row.href data-tone=row.tone><span class="cx-dot" aria-hidden="true"></span>
                                <span class="cx-list-title">{row.title.clone()}</span>
                                <small>{kind_label(locale, &row.kind, false)}
                                    {row.other_track.then(|| locale.text(" · other track", " · outra trilha"))}</small></a>
                            <form method="post" action=action.clone()>
                                <input type="hidden" name="csrf" value=csrf.clone()/>
                                <input type="hidden" name="source" value=source.clone()/>
                                <input type="hidden" name="target" value=row.id/>
                                <button type="submit" class="primary" aria-label=format!("{} {}", locale.text("Connect to", "Conectar a"), row.title)>
                                    {locale.text("Connect", "Conectar")}</button>
                            </form>
                        </li>
                    }).collect_view()}</ul>
                </section>
            })}
        </aside>
    }
}

#[component]
pub fn ConnectionsScreen(locale: Locale, graph: ConnectionsGraph) -> impl IntoView {
    let ConnectionsGraph {
        width,
        height,
        nodes,
        edges,
        focus,
        view: current_view,
        kinds,
        tracks,
        bridges,
        query,
        items,
        links,
        bridge_count,
        csrf,
        not_found,
    } = graph;
    let base = format!("/{}/notebook/graph", locale.code());
    let action = format!("{base}/connections");
    let focus_id = focus.as_ref().map(|focus| focus.id.clone());
    let views = VIEWS
        .iter()
        .map(|value| {
            let label = match *value {
                "all" => locale.text("All", "Tudo"),
                "neighbors" => locale.text("Neighbors", "Vizinhos"),
                _ => locale.text("2 levels", "2 níveis"),
            };
            view! {
                <button type="submit" name="view" value=*value class="chip"
                    aria-pressed=if current_view == *value { "true" } else { "false" }>{label}</button>
            }
        })
        .collect_view();
    let view_help = match current_view.as_str() {
        "neighbors" => locale.text(
            "The selected item and what touches it.",
            "O item escolhido e o que encosta nele.",
        ),
        "two" => locale.text(
            "Up to two steps from the selected item.",
            "Até dois passos do item escolhido.",
        ),
        _ => locale.text(
            "All your knowledge. Bigger points are the most connected.",
            "Todo o seu conhecimento. Os pontos maiores são os mais conectados.",
        ),
    };
    let kind_boxes = kinds
        .into_iter()
        .map(|(kind, count, shown)| {
            view! {
                <label class="cx-kind-filter" data-kind=kind.clone()>
                    <input type="checkbox" name="show" value=kind.clone() checked=shown/>
                    <span class="cx-swatch" aria-hidden="true"></span>
                    <span>{kind_label(locale, &kind, true)}</span>
                    <small>{count}</small>
                </label>
            }
        })
        .collect_view();
    let legend = tracks
        .into_iter()
        .map(|(name, tone)| view! { <li data-tone=tone><span class="cx-dot" aria-hidden="true"></span>{name}</li> })
        .collect_view();
    let lines = edges
        .into_iter()
        .map(|edge| {
            view! {
                <line x1=edge.from.0 y1=edge.from.1 x2=edge.to.0 y2=edge.to.1 data-relation=edge.relation
                    data-active=edge.active.then_some("true") data-bridge=edge.bridge.then_some("true")
                    data-dim=edge.dim.then_some("true")></line>
            }
        })
        .collect_view();
    let points = nodes
        .into_iter()
        .map(|node| {
            let label = node.label.then(|| {
                view! {
                    <text x=node.x y=node.y + node.radius + 14.0 text-anchor="middle">{node.title.chars().take(28).collect::<String>()}</text>
                }
            });
            let name = format!("{}: {}", kind_label(locale, &node.kind, false), node.title);
            view! {
                <a href=node.href.clone() class="cx-node" data-kind=node.kind.clone() data-tone=node.tone
                    data-focus=node.focus.then_some("true") data-dim=node.dim.then_some("true")
                    aria-label=name aria-current=node.focus.then_some("true")>
                    {shape(&node)}
                    {label}
                </a>
            }
        })
        .collect_view();
    view! {
        <div class="page cx-page" data-bridges=bridges.then_some("true")>
            <h1 class="visually-hidden">{locale.text("Connections graph", "Grafo de conexões")}</h1>
            <form class="cx-filters" method="get" action=base.clone() aria-label=locale.text("Graph filters", "Filtros do grafo")>
                {focus_id.clone().map(|id| view! { <input type="hidden" name="focus" value=id/> })}
                <input type="hidden" name="filtered" value="1"/>
                <div class="cx-search">
                    <label class="visually-hidden" for="cx-q">{locale.text("Search a subject or note", "Buscar assunto ou nota")}</label>
                    <input type="search" id="cx-q" name="q" value=query
                        placeholder=locale.text("Subject or note", "Assunto ou nota")/>
                    <button type="submit">{locale.text("Search", "Buscar")}</button>
                </div>
                {not_found.then(|| view! { <p class="cx-empty" role="status">{locale.text("Nothing found.", "Nada encontrado.")}</p> })}
                <fieldset>
                    <legend>{locale.text("View", "Visão")}</legend>
                    <div class="cx-views">{views}</div>
                    <p class="cx-help">{view_help}</p>
                </fieldset>
                <fieldset>
                    <legend>{locale.text("Show", "Mostrar")}</legend>
                    {kind_boxes}
                </fieldset>
                <fieldset>
                    <legend>{locale.text("Colours by track", "Cores por trilha")}</legend>
                    <ul class="cx-legend">
                        {legend}
                        <li data-tone="0"><span class="cx-dot" aria-hidden="true"></span>{locale.text("Cross-track notes", "Notas transversais")}</li>
                    </ul>
                </fieldset>
                <label class="cx-bridges card">
                    <input type="checkbox" name="bridges" value="1" checked=bridges/>
                    <span><b>{locale.text("Highlight bridges between tracks", "Destacar pontes entre trilhas")}</b>
                        {locale.text(
                            "Shows where a subject helps you understand another, such as RBAC and IAM.",
                            "Mostra onde um assunto ajuda a entender outro, como RBAC e IAM.")}</span>
                </label>
                <button type="submit" class="primary">{locale.text("Apply", "Aplicar")}</button>
            </form>
            <section class="cx-canvas" aria-label=locale.text("Connections graph", "Grafo de conexões")>
                <svg viewBox=format!("0 0 {width} {height}") role="group"
                    aria-label=locale.text("Your items and their connections", "Seus itens e suas conexões")>
                    <g class="cx-edges" aria-hidden="true">{lines}</g>
                    <g class="cx-nodes">{points}</g>
                </svg>
                <p class="cx-footer">
                    <span>{format!("{items} {} · {links} {} · {bridge_count} {}",
                        locale.text("items", "itens"), locale.text("connections", "conexões"),
                        locale.text("bridges between tracks", "pontes entre trilhas"))}</span>
                    <span>{locale.text(
                        "Select a point to see its connections. Use “Neighbors” to focus on it.",
                        "Clique num ponto para ver as conexões. Use “Vizinhos” para focar só nele.")}</span>
                </p>
            </section>
            {match focus {
                Some(focus) => focus_panel(locale, focus, csrf, action).into_any(),
                None => view! {
                    <aside class="cx-detail cx-detail-empty">
                        <h2>{locale.text("Select a point", "Escolha um ponto")}</h2>
                        <p>{if items == 0 { locale.text(
                            "Study a lesson, write a note or highlight a passage, and it appears here connected to what it relates to.",
                            "Estude uma aula, escreva uma nota ou destaque um trecho, e ele aparece aqui ligado ao que se relaciona.")
                        } else { locale.text(
                            "Its links, mentions, related subjects and suggested connections appear here.",
                            "Os links, menções, assuntos correlatos e conexões sugeridas aparecem aqui.")
                        }}</p>
                    </aside>
                }.into_any(),
            }}
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn graph() -> ConnectionsGraph {
        let node = |id: &str, kind: &str, title: &str, x: f64, focus: bool| GraphNode {
            id: id.into(),
            kind: kind.into(),
            title: title.into(),
            x,
            y: 100.0,
            radius: 8.0,
            tone: 1,
            label: true,
            focus,
            dim: false,
            href: format!("/pt-BR/notebook/graph?focus={id}"),
        };
        ConnectionsGraph {
            width: 880.0,
            height: 640.0,
            nodes: vec![
                node("l:cka/np", "lesson", "NetworkPolicy", 100.0, true),
                node("q:1", "question", "<script>x</script>", 200.0, false),
            ],
            edges: vec![GraphEdge {
                from: (100.0, 100.0),
                to: (200.0, 100.0),
                relation: "part".into(),
                active: true,
                bridge: false,
                dim: false,
            }],
            focus: Some(Focus {
                id: "l:cka/np".into(),
                kind: "lesson".into(),
                tone: 1,
                track: Some("Kubernetes CKA".into()),
                title: "NetworkPolicy".into(),
                excerpt: "Isola o tráfego.".into(),
                open: "/pt-BR/lessons/e1".into(),
                cards: Some("/pt-BR/lessons/e1/cards/new".into()),
                suggestions: vec![Neighbor {
                    title: "Security Groups".into(),
                    kind: "lesson".into(),
                    tone: 2,
                    other_track: true,
                    href: "/pt-BR/notebook/graph?focus=l:aws/sg".into(),
                    id: "l:aws/sg".into(),
                }],
                ..Focus::default()
            }),
            view: "all".into(),
            kinds: vec![("lesson".into(), 1, true), ("question".into(), 1, false)],
            tracks: vec![("Kubernetes CKA".into(), 1)],
            bridges: false,
            query: String::new(),
            items: 2,
            links: 1,
            bridge_count: 0,
            csrf: "key".into(),
            not_found: false,
        }
    }

    #[test]
    fn points_select_items_and_the_panel_offers_connections() {
        let html = view! { <ConnectionsScreen locale=Locale::Portuguese graph=graph()/> }.to_html();
        assert!(
            html.contains("href=\"/pt-BR/notebook/graph?focus=l:cka/np\""),
            "{html}"
        );
        assert!(html.contains("aria-label=\"Aula: NetworkPolicy\""));
        assert!(html.contains("aria-current=\"true\""));
        assert!(
            html.contains("&lt;script&gt;x&lt;/script&gt;"),
            "titles are escaped"
        );
        assert!(!html.contains("<script>x"));
        assert!(html.contains("action=\"/pt-BR/notebook/graph/connections\""));
        assert!(html.contains("name=\"target\" value=\"l:aws/sg\""));
        assert!(html.contains("aria-label=\"Conectar a Security Groups\""));
        assert!(html.contains("Outra trilha") || html.contains("outra trilha"));
        assert!(html.contains("2 itens · 1 conexões · 0 pontes entre trilhas"));
        assert!(html.contains("name=\"show\" value=\"question\""));
        assert!(
            html.contains("value=\"all\" aria-pressed=\"true\" class=\"chip\""),
            "{html}"
        );
        assert!(html.contains("Criar flashcards"));
    }

    #[test]
    fn an_empty_graph_explains_how_it_fills() {
        let empty = ConnectionsGraph {
            width: 880.0,
            height: 640.0,
            view: "all".into(),
            ..ConnectionsGraph::default()
        };
        let html = view! { <ConnectionsScreen locale=Locale::English graph=empty/> }.to_html();
        assert!(html.contains("Study a lesson, write a note"));
        assert!(html.contains("0 items · 0 connections"));
    }
}
