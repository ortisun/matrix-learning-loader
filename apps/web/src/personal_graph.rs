use super::Locale;
use leptos::prelude::*;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct GraphNote {
    pub id: String,
    pub title: String,
    pub edition_id: String,
    pub locale: String,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    RelatedTo,
    Explains,
    ContrastsWith,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Outgoing,
    Incoming,
}

#[derive(Clone, Deserialize)]
pub struct GraphLink {
    pub id: String,
    pub kind: LinkKind,
    pub direction: Direction,
    pub note: GraphNote,
}

#[derive(Clone)]
pub struct VisibleGraphLink {
    pub link: GraphLink,
    pub remove_csrf: String,
}

#[derive(Clone)]
pub struct PersonalGraph {
    pub focus: Option<GraphNote>,
    pub notes: Vec<GraphNote>,
    pub links: Vec<VisibleGraphLink>,
    pub query: String,
    pub next_notes_href: Option<String>,
    pub next_links_href: Option<String>,
    pub csrf: Option<String>,
    pub notice: Option<GraphNotice>,
}

#[derive(Clone, Copy)]
pub enum GraphNotice {
    Linked,
    Removed,
}

fn note_href(locale: Locale, note_id: &str) -> String {
    format!("/{}/knowledge-map/{note_id}", locale.code())
}

fn lesson_note_href(note: &GraphNote) -> String {
    format!("/{}/lessons/{}/note", note.locale, note.edition_id)
}

fn note_language(code: &str) -> &str {
    match code {
        "en-US" => "English",
        "pt-BR" => "Português",
        _ => code,
    }
}

fn direction_label(locale: Locale, direction: Direction) -> &'static str {
    match direction {
        Direction::Outgoing => locale.text("Outgoing relation", "Relação de saída"),
        Direction::Incoming => locale.text("Incoming relation", "Relação de entrada"),
    }
}

fn relation_label(locale: Locale, kind: LinkKind, direction: Direction) -> &'static str {
    match (kind, direction) {
        (LinkKind::RelatedTo, _) => locale.text("Related to", "Relacionado a"),
        (LinkKind::Explains, Direction::Outgoing) => locale.text("Explains", "Explica"),
        (LinkKind::Explains, Direction::Incoming) => locale.text("Explained by", "Explicado por"),
        (LinkKind::ContrastsWith, _) => locale.text("Contrasts with", "Contrasta com"),
    }
}

fn notice_view(locale: Locale, notice: Option<GraphNotice>) -> Option<AnyView> {
    notice.map(|notice| {
        let title = match notice {
            GraphNotice::Linked => locale.text("Link added", "Ligação adicionada"),
            GraphNotice::Removed => locale.text("Link removed", "Ligação removida"),
        };
        view! {
            <div class="graph-notice" role="status">
                <strong>{title}</strong>
            </div>
        }
        .into_any()
    })
}

fn note_results(locale: Locale, notes: Vec<GraphNote>, next_href: Option<String>) -> AnyView {
    if notes.is_empty() {
        return view! {
            <div class="graph-empty" role="status">
                <strong>{locale.text("No notes found", "Nenhuma nota encontrada")}</strong>
                <p>{locale.text(
                    "Try another search, or save a note from a lesson first.",
                    "Tente outra busca ou salve primeiro uma nota de uma aula.",
                )}</p>
            </div>
        }
        .into_any();
    }

    view! {
        <>
            <ol class="graph-note-list">
                {notes.into_iter().map(|note| {
                    let href = note_href(locale, &note.id);
                    let language = note_language(&note.locale).to_owned();
                    view! {
                        <li>
                            <div>
                                <span>{language}</span>
                                <h3>{note.title}</h3>
                            </div>
                            <a href=href>{locale.text("Map this note", "Mapear esta nota")}</a>
                        </li>
                    }
                }).collect_view()}
            </ol>
            {next_href.map(|href| view! {
                <a class="graph-next" href=href>{locale.text("More notes", "Mais notas")}</a>
            })}
        </>
    }
    .into_any()
}

fn graph_link_item(locale: Locale, focus_id: &str, visible: VisibleGraphLink) -> impl IntoView {
    let GraphLink {
        id,
        kind,
        direction,
        note,
    } = visible.link;
    let neighbor_href = note_href(locale, &note.id);
    let remove_action = format!(
        "/{}/knowledge-map/{focus_id}/links/{id}/remove",
        locale.code()
    );
    let language = note_language(&note.locale).to_owned();
    let remove_label = if locale == Locale::Portuguese {
        format!("Remover ligação com {} ({language})", note.title)
    } else {
        format!("Remove link with {} ({language})", note.title)
    };

    view! {
        <li data-direction=match direction {
            Direction::Outgoing => "outgoing",
            Direction::Incoming => "incoming",
        }>
            <div class="graph-neighbor-heading">
                <div>
                    <span class="graph-relation-kind">{relation_label(locale, kind, direction)}</span>
                    <a href=neighbor_href>{note.title}</a>
                </div>
                <span class="graph-direction">{direction_label(locale, direction)}<br/>{language}</span>
            </div>
            <form class="graph-remove-form" method="post" action=remove_action>
                <input type="hidden" name="csrf" value=visible.remove_csrf/>
                <button type="submit" aria-label=remove_label>
                    {locale.text("Remove link", "Remover ligação")}
                </button>
            </form>
        </li>
    }
}

#[component]
pub fn GraphScreen(locale: Locale, graph: PersonalGraph) -> AnyView {
    let PersonalGraph {
        focus,
        notes,
        links,
        query,
        next_notes_href,
        next_links_href,
        csrf,
        notice,
    } = graph;
    let index_href = format!("/{}/knowledge-map", locale.code());
    let has_focus = focus.is_some();
    let search_action = focus
        .as_ref()
        .map(|note| note_href(locale, &note.id))
        .unwrap_or_else(|| index_href.clone());

    let content = if let Some(focus) = focus {
        let focus_id = focus.id.clone();
        let focus_lesson_href = lesson_note_href(&focus);
        let candidates = notes
            .iter()
            .filter(|note| note.id != focus.id)
            .cloned()
            .collect::<Vec<_>>();
        let can_link = !candidates.is_empty() && csrf.is_some();
        let link_action =
            can_link.then(|| format!("/{}/knowledge-map/{}/links", locale.code(), focus.id));
        let (outgoing, incoming): (Vec<_>, Vec<_>) = links
            .into_iter()
            .partition(|visible| visible.link.direction == Direction::Outgoing);
        let link_count = outgoing.len() + incoming.len();
        let link_label = if link_count == 1 {
            locale.text("link", "ligação")
        } else {
            locale.text("links", "ligações")
        };
        let focus_label = format!(
            "{} · {}",
            locale.text("Focused note", "Nota em foco"),
            note_language(&focus.locale)
        );

        view! {
            <div class="graph-focus-layout">
                <section class="graph-map" aria-labelledby="graph-map-title">
                    <div class="graph-section-heading">
                        <h2 id="graph-map-title">{locale.text("Connections", "Conexões")}</h2>
                        <span>{format!("{link_count} {link_label}")}</span>
                    </div>
                    <nav class="graph-constellation" aria-label=locale.text(
                        "Connected notes",
                        "Notas conectadas",
                    )>
                        <div class="graph-hub">
                            <span>{focus_label}</span>
                            <strong>{focus.title.clone()}</strong>
                            <a href=focus_lesson_href>
                                {locale.text("Open note", "Abrir nota")}
                            </a>
                        </div>
                        {if link_count == 0 {
                            view! {
                                <div class="graph-empty graph-empty-links" role="status">
                                    <strong>{locale.text("No connections yet", "Ainda sem conexões")}</strong>
                                    <p>{locale.text(
                                        "Choose another note to start this part of your map.",
                                        "Escolha outra nota para iniciar esta parte do seu mapa.",
                                    )}</p>
                                </div>
                            }
                            .into_any()
                        } else {
                            view! {
                                <div class="graph-spoke-groups">
                                    {(!outgoing.is_empty()).then(|| view! {
                                        <section class="graph-direction-group" aria-labelledby="graph-outgoing-title">
                                            <h3 id="graph-outgoing-title">{locale.text(
                                                "From this note",
                                                "A partir desta nota",
                                            )}</h3>
                                            <ul class="graph-spokes">
                                                {outgoing.into_iter().map(|visible| {
                                                    graph_link_item(locale, &focus_id, visible)
                                                }).collect_view()}
                                            </ul>
                                        </section>
                                    })}
                                    {(!incoming.is_empty()).then(|| view! {
                                        <section class="graph-direction-group incoming" aria-labelledby="graph-incoming-title">
                                            <h3 id="graph-incoming-title">{locale.text(
                                                "Toward this note",
                                                "Em direção a esta nota",
                                            )}</h3>
                                            <ul class="graph-spokes">
                                                {incoming.into_iter().map(|visible| {
                                                    graph_link_item(locale, &focus_id, visible)
                                                }).collect_view()}
                                            </ul>
                                        </section>
                                    })}
                                </div>
                            }
                            .into_any()
                        }}
                    </nav>
                    {next_links_href.map(|href| view! {
                        <a class="graph-next" href=href>{locale.text(
                            "More connections",
                            "Mais conexões",
                        )}</a>
                    })}
                </section>

                <aside class="graph-link-panel" aria-labelledby="graph-add-title">
                    <h2 id="graph-add-title">{locale.text("Add link", "Adicionar ligação")}</h2>
                    <p>{locale.text(
                        "Describe how this note connects to another saved note.",
                        "Descreva como esta nota se conecta a outra nota salva.",
                    )}</p>
                    <form class="graph-link-form" method="post" action=link_action>
                        {csrf.map(|token| view! { <input type="hidden" name="csrf" value=token/> })}
                        <div class="graph-field">
                            <label for="graph-target">{locale.text("Connect to", "Conectar a")}</label>
                            <select id="graph-target" name="target" required disabled=!can_link>
                                {if candidates.is_empty() {
                                    view! { <option value="">{locale.text(
                                        "No other notes available",
                                        "Nenhuma outra nota disponível",
                                    )}</option> }.into_any()
                                } else {
                                    view! { <>
                                        <option value="" selected disabled>{locale.text(
                                            "Choose a note",
                                            "Escolha uma nota",
                                        )}</option>
                                        {candidates.into_iter().map(|note| {
                                            let label = format!("{} · {}", note.title, note_language(&note.locale));
                                            view! { <option value=note.id>{label}</option> }
                                        }).collect_view()}
                                    </> }.into_any()
                                }}
                            </select>
                        </div>
                        <div class="graph-field">
                            <label for="graph-kind">{locale.text("Relationship", "Relação")}</label>
                            <select id="graph-kind" name="kind" required disabled=!can_link>
                                <option value="related_to">{locale.text("Related to", "Relacionado a")}</option>
                                <option value="explains">{locale.text("Explains", "Explica")}</option>
                                <option value="contrasts_with">{locale.text("Contrasts with", "Contrasta com")}</option>
                            </select>
                        </div>
                        <button type="submit" disabled=!can_link>
                            {locale.text("Add link", "Adicionar ligação")}
                        </button>
                    </form>
                    {(!can_link).then(|| view! {
                        <p class="graph-form-help">{locale.text(
                            "Save another note before adding a link.",
                            "Salve outra nota antes de adicionar uma ligação.",
                        )}</p>
                    })}
                </aside>
            </div>

            <section class="graph-notes" aria-labelledby="graph-notes-title">
                <div class="graph-section-heading">
                    <h2 id="graph-notes-title">{locale.text("Choose another focus", "Escolha outro foco")}</h2>
                </div>
                {note_results(locale, notes, next_notes_href)}
            </section>
        }
        .into_any()
    } else {
        view! {
            <section class="graph-notes graph-notes-index" aria-labelledby="graph-notes-title">
                <div class="graph-section-heading">
                    <h2 id="graph-notes-title">{locale.text("Choose a note to map", "Escolha uma nota para mapear")}</h2>
                </div>
                {note_results(locale, notes, next_notes_href)}
            </section>
        }
        .into_any()
    };

    view! {
        <article class="personal-graph-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}", locale.code())>{locale.text("Catalog", "Catálogo")}</a>
                <span aria-hidden="true">"/"</span>
                <a href=index_href.clone() aria-current=(!has_focus).then_some("page")>
                    {locale.text("Knowledge map", "Mapa de conhecimento")}
                </a>
            </nav>
            <header class="graph-heading">
                <h1>{locale.text("Knowledge map", "Mapa de conhecimento")}</h1>
                <p>{locale.text(
                    "Connect your notes to make explanations, contrasts, and related ideas easier to revisit.",
                    "Conecte suas notas para reencontrar com facilidade explicações, contrastes e ideias relacionadas.",
                )}</p>
            </header>
            {notice_view(locale, notice)}
            <form class="graph-search" method="get" action=search_action role="search">
                <label for="graph-query">{locale.text("Search your notes", "Buscar nas suas notas")}</label>
                <div>
                    <input
                        id="graph-query"
                        type="search"
                        name="q"
                        value=query
                        placeholder=locale.text("Note title", "Título da nota")
                    />
                    <button type="submit">{locale.text("Search", "Buscar")}</button>
                </div>
            </form>
            {content}
        </article>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, title: &str) -> GraphNote {
        GraphNote {
            id: id.into(),
            title: title.into(),
            edition_id: format!("edition-{id}"),
            locale: "en-US".into(),
        }
    }

    #[test]
    fn focused_map_posts_native_link_and_remove_forms() {
        let focus = note("focus", "Routing notes");
        let html = view! {
            <GraphScreen locale=Locale::English graph=PersonalGraph {
                focus: Some(focus),
                notes: vec![note("neighbor", "Addressing notes")],
                links: vec![VisibleGraphLink {
                    link: GraphLink {
                        id: "link-1".into(),
                        kind: LinkKind::Explains,
                        direction: Direction::Outgoing,
                        note: note("neighbor", "Addressing notes"),
                    },
                    remove_csrf: "remove-token".into(),
                }],
                query: String::new(),
                next_notes_href: None,
                next_links_href: None,
                csrf: Some("add-token".into()),
                notice: None,
            }/>
        }
        .to_html();

        assert!(html.contains("action=\"/en-US/knowledge-map/focus/links\""));
        assert!(html.contains("name=\"kind\""));
        assert!(html.contains("value=\"contrasts_with\""));
        assert!(html.contains("action=\"/en-US/knowledge-map/focus/links/link-1/remove\""));
        assert!(html.contains("name=\"csrf\" value=\"remove-token\""));
        assert!(html.contains("Outgoing relation"));
    }

    #[test]
    fn empty_candidate_form_has_no_action() {
        let html = view! {
            <GraphScreen locale=Locale::Portuguese graph=PersonalGraph {
                focus: Some(note("focus", "Minha nota")),
                notes: vec![],
                links: vec![],
                query: String::new(),
                next_notes_href: None,
                next_links_href: None,
                csrf: Some("add-token".into()),
                notice: None,
            }/>
        }
        .to_html();

        let form_start = html.find("class=\"graph-link-form\"").expect("link form");
        let form_end = html[form_start..].find('>').expect("form end") + form_start;
        assert!(!html[form_start..form_end].contains("action="));
        assert!(html.contains("Adicionar ligação"));
        assert!(html.contains("disabled"));
    }
}
