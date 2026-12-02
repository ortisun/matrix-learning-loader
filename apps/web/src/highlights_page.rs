//! Learner highlights: the lesson-page tools, the "My highlights" library, the
//! spaced highlight review and the Markdown export.

use crate::Locale;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

pub const COLORS: [&str; 4] = ["yellow", "green", "blue", "pink"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Highlight {
    pub id: String,
    pub quote: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,
    pub color: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub review_count: i32,
    #[serde(default)]
    pub edition: String,
    #[serde(default)]
    pub lesson_title: String,
    #[serde(default)]
    pub program: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HighlightLibrary {
    pub highlights: Vec<Highlight>,
    pub total: i64,
    pub due: i64,
    pub color: Option<String>,
    pub search: String,
    pub csrf: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HighlightReview {
    pub highlight: Option<Highlight>,
    pub due: i64,
    pub csrf: String,
}

pub fn color_label(locale: Locale, color: &str) -> &'static str {
    match color {
        "green" => locale.text("Green", "Verde"),
        "blue" => locale.text("Blue", "Azul"),
        "pink" => locale.text("Pink", "Rosa"),
        _ => locale.text("Yellow", "Amarelo"),
    }
}

/// Hidden toolbar, editor and rail list that `highlight_marks` drives on the
/// lesson page. The labels live here so the browser module stays language-free.
pub fn lesson_tools(locale: Locale, edition: String, csrf: String) -> (AnyView, AnyView) {
    let swatches = |kind: &'static str| {
        COLORS
            .into_iter()
            .map(|color| {
                let label = format!(
                    "{} {}",
                    locale.text("Highlight in", "Marcar em"),
                    color_label(locale, color).to_lowercase()
                );
                view! {
                    <button type="button" class="hl-swatch-button" data-color=color data-kind=kind
                        aria-label=label.clone() title=label><span aria-hidden="true"></span></button>
                }
            })
            .collect_view()
    };
    let rail = view! {
        <section class="lesson-highlights" id="lesson-highlights" aria-labelledby="lesson-highlights-title"
            data-edition=edition.clone() data-csrf=csrf
            data-label-saved=locale.text("Highlight saved.", "Marcação salva.")
            data-label-updated=locale.text("Highlight updated.", "Marcação atualizada.")
            data-label-removed=locale.text("Highlight removed.", "Marcação removida.")
            data-label-failed=locale.text("Could not save the highlight. Try again.", "Não foi possível salvar a marcação. Tente novamente.")
            data-label-orphan=locale.text("Not found in this revision", "Não encontrada nesta revisão")>
            <h2 id="lesson-highlights-title">
                {locale.text("Your highlights", "Suas marcações")}" "<span data-part="count"></span>
            </h2>
            <p class="hl-empty">{locale.text(
                "Select any passage to highlight it and add a note.",
                "Selecione um trecho para marcá-lo e adicionar uma nota.")}</p>
            <ol class="hl-list"></ol>
            <a class="hl-all" href=format!("/{}/highlights", locale.code())>
                {locale.text("All my highlights", "Todas as minhas marcações")}
            </a>
        </section>
    }
    .into_any();
    let overlays = view! {
        <div id="hl-toolbar" class="hl-toolbar" role="toolbar"
            aria-label=locale.text("Highlight selection", "Marcar seleção") hidden>
            {swatches("create")}
            <button type="button" class="hl-note-button" data-action="note">
                {locale.text("Add note", "Anotar")}
            </button>
        </div>
        <div id="hl-editor" class="hl-editor" role="dialog" aria-labelledby="hl-editor-title" hidden>
            <p id="hl-editor-title" class="hl-editor-title">{locale.text("Highlight", "Marcação")}</p>
            <blockquote data-part="quote"></blockquote>
            <div class="hl-editor-colors" role="group" aria-label=locale.text("Colour", "Cor")>
                {swatches("edit")}
            </div>
            <label for="hl-note">{locale.text("Note", "Nota")}</label>
            <textarea id="hl-note" maxlength="4000" rows="4"
                placeholder=locale.text("Why does this passage matter?", "Por que este trecho importa?")></textarea>
            <div class="hl-editor-actions">
                <button type="button" data-action="save">{locale.text("Save", "Salvar")}</button>
                <a data-part="card" href="#">{locale.text("Create flashcard", "Criar cartão")}</a>
                <button type="button" class="hl-danger" data-action="remove">{locale.text("Delete", "Excluir")}</button>
                <button type="button" class="hl-close" data-action="close"
                    aria-label=locale.text("Close", "Fechar")>"×"</button>
            </div>
        </div>
        <p id="hl-status" class="dashboard-sr-only" role="status" aria-live="polite"></p>
    }
    .into_any();
    (rail, overlays)
}

// Text-quote anchoring, shared by the browser module and its tests.
fn common_suffix(left: &[u16], right: &[u16]) -> usize {
    left.iter()
        .rev()
        .zip(right.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

fn common_prefix(left: &[u16], right: &[u16]) -> usize {
    left.iter().zip(right).take_while(|(a, b)| a == b).count()
}

/// Start of the occurrence of `quote` whose surroundings best match the context.
pub fn locate(text: &[u16], quote: &[u16], prefix: &[u16], suffix: &[u16]) -> Option<usize> {
    if quote.is_empty() || quote.len() > text.len() {
        return None;
    }
    (0..=text.len() - quote.len())
        .filter(|&start| text[start..start + quote.len()] == *quote)
        .max_by_key(|&start| {
            let before = common_suffix(&text[..start], prefix);
            let after = common_prefix(&text[start + quote.len()..], suffix);
            // Prefer the earliest match among equals: negate the position.
            (before + after, usize::MAX - start)
        })
}

#[cfg(feature = "ssr")]
fn lesson_link(locale: Locale, highlight: &Highlight) -> String {
    format!(
        "/{}/lessons/{}#hl-{}",
        locale.code(),
        highlight.edition,
        highlight.id
    )
}

#[cfg(feature = "ssr")]
fn card_link(locale: Locale, highlight: &Highlight) -> String {
    format!(
        "/{}/lessons/{}/cards/new?highlight={}",
        locale.code(),
        highlight.edition,
        highlight.id
    )
}

#[cfg(feature = "ssr")]
fn color_options(locale: Locale, selected: Option<&str>) -> impl IntoView + use<> {
    COLORS
        .into_iter()
        .map(|color| {
            let chosen = selected == Some(color);
            view! { <option value=color selected=chosen>{color_label(locale, color)}</option> }
        })
        .collect_view()
}

/// Groups consecutive highlights of the same lesson, keeping the order given.
#[cfg(feature = "ssr")]
fn by_lesson(highlights: Vec<Highlight>) -> Vec<(String, Vec<Highlight>)> {
    let mut groups: Vec<(String, Vec<Highlight>)> = Vec::new();
    for highlight in highlights {
        match groups
            .iter_mut()
            .find(|(edition, _)| *edition == highlight.edition)
        {
            Some((_, items)) => items.push(highlight),
            None => groups.push((highlight.edition.clone(), vec![highlight])),
        }
    }
    groups
}

#[cfg(feature = "ssr")]
#[component]
pub fn HighlightLibraryScreen(locale: Locale, library: HighlightLibrary) -> impl IntoView {
    let base = format!("/{}/highlights", locale.code());
    let HighlightLibrary {
        highlights,
        total,
        due,
        color,
        search,
        csrf,
    } = library;
    let filtered = color.is_some() || !search.is_empty();
    let shown = highlights.len();
    let groups = by_lesson(highlights);
    let summary = format!(
        "{total} {} · {due} {}",
        locale.text("highlights", "marcações"),
        locale.text("due for review", "para revisar")
    );
    let cards = groups.into_iter().map(|(_, items)| {
        let first = items[0].clone();
        let entries = items.into_iter().map(|highlight| {
            let action = format!("{base}/{}", highlight.id);
            let open = lesson_link(locale, &highlight);
            let card = card_link(locale, &highlight);
            let edit_label = if highlight.note.is_some() {
                locale.text("Edit note", "Editar nota")
            } else {
                locale.text("Add note", "Adicionar nota")
            };
            view! {
                <li class="hl-card" data-color=highlight.color.clone() id=format!("highlight-{}", highlight.id)>
                    <blockquote>{highlight.quote.clone()}</blockquote>
                    {highlight.note.clone().map(|note| view! { <p class="hl-card-note">{note}</p> })}
                    <p class="hl-card-meta">
                        <span>{color_label(locale, &highlight.color)}</span>
                        <span>{highlight.created_at.clone()}</span>
                        <a href=open>{locale.text("Open in lesson", "Abrir na aula")}</a>
                        <a href=card>{locale.text("Create flashcard", "Criar cartão")}</a>
                    </p>
                    <details class="hl-card-edit">
                        <summary>{edit_label}</summary>
                        <form method="post" action=action.clone()>
                            <input type="hidden" name="csrf" value=csrf.clone()/>
                            <input type="hidden" name="action" value="update"/>
                            <label for=format!("note-{}", highlight.id)>{locale.text("Note", "Nota")}</label>
                            <textarea id=format!("note-{}", highlight.id) name="note" maxlength="4000" rows="3">
                                {highlight.note.clone().unwrap_or_default()}
                            </textarea>
                            <label for=format!("color-{}", highlight.id)>{locale.text("Colour", "Cor")}</label>
                            <select id=format!("color-{}", highlight.id) name="color">
                                {color_options(locale, Some(highlight.color.as_str()))}
                            </select>
                            <button>{locale.text("Save", "Salvar")}</button>
                        </form>
                        <form method="post" action=action>
                            <input type="hidden" name="csrf" value=csrf.clone()/>
                            <input type="hidden" name="action" value="remove"/>
                            <button class="hl-danger">{locale.text("Delete highlight", "Excluir marcação")}</button>
                        </form>
                    </details>
                </li>
            }
        }).collect_view();
        view! {
            <section class="hl-group">
                <h2><a href=format!("/{}/lessons/{}", locale.code(), first.edition)>{first.lesson_title}</a></h2>
                {first.program.map(|program| view! { <p class="hl-group-program">{program}</p> })}
                <ol>{entries}</ol>
            </section>
        }
    }).collect_view();
    view! {
        <div class="hl-library">
            <header class="hl-library-head">
                <h1>{locale.text("My highlights", "Minhas marcações")}</h1>
                <p>{summary}</p>
                <nav class="hl-library-actions" aria-label=locale.text("Highlight tools", "Ferramentas de marcação")>
                    <a class="hl-primary" href=format!("{base}/review")>
                        {format!("{} ({due})", locale.text("Review highlights", "Revisar marcações"))}
                    </a>
                    <a href=format!("{base}/export.md")>{locale.text("Export as Markdown", "Exportar em Markdown")}</a>
                </nav>
            </header>
            <form class="hl-filter" method="get" action=base.clone() role="search">
                <label for="hl-search">{locale.text("Search", "Buscar")}</label>
                <input id="hl-search" type="search" name="q" value=search maxlength="200"/>
                <label for="hl-color">{locale.text("Colour", "Cor")}</label>
                <select id="hl-color" name="color">
                    <option value="">{locale.text("All colours", "Todas as cores")}</option>
                    {color_options(locale, color.as_deref())}
                </select>
                <button>{locale.text("Filter", "Filtrar")}</button>
                {filtered.then(|| view! { <a href=base.clone()>{locale.text("Clear", "Limpar")}</a> })}
            </form>
            {if shown == 0 {
                view! { <p class="hl-library-empty">{if filtered {
                    locale.text("No highlights match these filters.", "Nenhuma marcação corresponde aos filtros.")
                } else {
                    locale.text(
                        "No highlights yet. Select a passage in any lesson to highlight it.",
                        "Nenhuma marcação ainda. Selecione um trecho em qualquer aula para marcá-lo.")
                }}</p> }.into_any()
            } else {
                cards.into_any()
            }}
        </div>
    }
}

#[cfg(feature = "ssr")]
#[component]
pub fn HighlightReviewScreen(locale: Locale, review: HighlightReview) -> impl IntoView {
    let base = format!("/{}/highlights", locale.code());
    let HighlightReview {
        highlight,
        due,
        csrf,
    } = review;
    view! {
        <div class="hl-library hl-review">
            <a href=base.clone()>{locale.text("My highlights", "Minhas marcações")}</a>
            <h1>{locale.text("Highlight review", "Revisão de marcações")}</h1>
            <p>{format!("{}: {due}", locale.text("Due now", "Para revisar agora"))}</p>
            {match highlight {
                Some(highlight) => {
                    let open = lesson_link(locale, &highlight);
                    let card = card_link(locale, &highlight);
                    view! {
                        <article class="hl-review-card" data-color=highlight.color.clone()>
                            <p class="hl-review-source">
                                {highlight.program.clone().map(|program| format!("{program} · "))}
                                {highlight.lesson_title.clone()}
                            </p>
                            <blockquote>{highlight.quote.clone()}</blockquote>
                            {highlight.note.clone().map(|note| view! { <p class="hl-card-note">{note}</p> })}
                            <p class="hl-card-meta">
                                <span>{highlight.created_at.clone()}</span>
                                <span>{format!("{} {}", locale.text("Reviewed", "Revisada"),
                                    match highlight.review_count { 1 => locale.text("once", "uma vez").to_owned(),
                                        n => format!("{n} {}", locale.text("times", "vezes")) })}</span>
                            </p>
                            <form method="post" action=format!("{base}/review/{}", highlight.id)>
                                <input type="hidden" name="csrf" value=csrf/>
                                <button class="hl-primary">{locale.text("Reviewed — next", "Revisada — próxima")}</button>
                            </form>
                            <p class="hl-review-links">
                                <a href=open>{locale.text("Read in context", "Ler no contexto")}</a>
                                <a href=card>{locale.text("Turn into flashcard", "Transformar em cartão")}</a>
                            </p>
                        </article>
                    }.into_any()
                }
                None => view! {
                    <p class="hl-library-empty">{locale.text(
                        "Nothing to review now. A reviewed highlight returns after 1, 2, 4 and up to 128 days.",
                        "Nada para revisar agora. Uma marcação revisada volta após 1, 2, 4 e até 128 dias.")}</p>
                }.into_any(),
            }}
        </div>
    }
}

/// Markdown export grouped by lesson, like an e-reader notebook.
#[cfg(feature = "ssr")]
pub fn export_markdown(locale: Locale, highlights: Vec<Highlight>) -> String {
    let mut out = format!("# {}\n", locale.text("My highlights", "Minhas marcações"));
    for (_, items) in by_lesson(highlights) {
        let first = &items[0];
        out.push_str(&format!("\n## {}\n", first.lesson_title.trim()));
        if let Some(program) = &first.program {
            out.push_str(&format!("\n*{}*\n", program.trim()));
        }
        for highlight in &items {
            out.push('\n');
            for line in highlight.quote.lines() {
                out.push_str(&format!("> {}\n", line.trim_end()));
            }
            if let Some(note) = &highlight.note {
                out.push_str(&format!(
                    "\n{}: {}\n",
                    locale.text("Note", "Nota"),
                    note.trim()
                ));
            }
            out.push_str(&format!(
                "\n— {} · {}\n",
                color_label(locale, &highlight.color),
                highlight.created_at
            ));
        }
    }
    out
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn sample(id: &str, edition: &str, note: Option<&str>) -> Highlight {
        Highlight {
            id: id.into(),
            quote: format!("Quote {id}"),
            color: "green".into(),
            note: note.map(Into::into),
            created_at: "2026-12-01".into(),
            edition: edition.into(),
            lesson_title: format!("Lesson {edition}"),
            program: Some("CKA".into()),
            ..Highlight::default()
        }
    }

    #[test]
    fn library_groups_by_lesson_with_links_and_forms() {
        let library = HighlightLibrary {
            highlights: vec![
                sample("h1", "e1", Some("Remember the SAN")),
                sample("h2", "e2", None),
                sample("h3", "e1", None),
            ],
            total: 3,
            due: 2,
            csrf: "seal".into(),
            ..HighlightLibrary::default()
        };
        let html = view! { <HighlightLibraryScreen locale=Locale::English library/> }.to_html();
        assert_eq!(html.matches("class=\"hl-group\"").count(), 2);
        assert!(html.contains("href=\"/en-US/lessons/e1#hl-h1\""));
        assert!(html.contains("href=\"/en-US/lessons/e1/cards/new?highlight=h1\""));
        assert!(html.contains("Remember the SAN"));
        assert!(html.contains("action=\"/en-US/highlights/h3\""));
        assert!(html.contains("Review highlights (2)"));
        assert!(html.contains("value=\"seal\""));
    }

    #[test]
    fn review_shows_one_highlight_or_the_schedule() {
        let html =
            view! { <HighlightReviewScreen locale=Locale::Portuguese review=HighlightReview {
            highlight: Some(sample("h9", "e9", Some("nota"))), due: 4, csrf: "seal".into() }/> }
            .to_html();
        assert!(html.contains("action=\"/pt-BR/highlights/review/h9\""));
        assert!(html.contains("Transformar em cartão"));
        let empty = view! { <HighlightReviewScreen locale=Locale::English review=HighlightReview::default()/> }
            .to_html();
        assert!(empty.contains("128 days"));
    }

    #[test]
    fn markdown_export_quotes_every_line() {
        let mut first = sample("h1", "e1", Some("why"));
        first.quote = "line one\nline two".into();
        let markdown = export_markdown(Locale::English, vec![first, sample("h2", "e2", None)]);
        assert!(markdown.starts_with("# My highlights\n"));
        assert!(
            markdown.contains("## Lesson e1\n\n*CKA*\n\n> line one\n> line two\n\nNote: why\n")
        );
        assert!(markdown.contains("## Lesson e2"));
        assert!(markdown.contains("— Green · 2026-12-01"));
    }
}

#[cfg(test)]
mod anchor_tests {
    use super::locate;

    fn units(value: &str) -> Vec<u16> {
        value.encode_utf16().collect()
    }

    #[test]
    fn context_picks_the_right_occurrence() {
        let text = units("the key signs. Later the key encrypts.");
        assert_eq!(
            locate(&text, &units("the key"), &units(""), &units(" signs")),
            Some(0)
        );
        assert_eq!(
            locate(
                &text,
                &units("the key"),
                &units("Later "),
                &units(" encrypts")
            ),
            Some(21)
        );
        assert_eq!(locate(&text, &units("absent"), &[], &[]), None);
    }

    #[test]
    fn offsets_are_utf16_units() {
        let text = units("ação 🔐 TLS");
        assert_eq!(locate(&text, &units("TLS"), &units("🔐 "), &[]), Some(8));
    }
}
