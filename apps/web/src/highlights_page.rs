//! Learner highlights: the lesson-page tools, the "Highlights and notes" page
//! with its resurfacing card, and the Markdown export.

use crate::Locale;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// Why a passage matters. Each category has one colour in the interface.
pub const CATEGORIES: [&str; 4] = ["concept", "command", "trap", "doubt"];
pub const ORDERS: [&str; 3] = ["recent", "lesson", "category"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Highlight {
    pub id: String,
    pub quote: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,
    pub category: String,
    #[serde(default = "default_style")]
    pub style: String,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub position: Option<i32>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub age_days: i32,
    #[serde(default)]
    pub review_count: i32,
    #[serde(default)]
    pub edition: String,
    #[serde(default)]
    pub lesson_title: String,
    #[serde(default)]
    pub program: Option<String>,
    /// The flashcard made from this highlight, when there is one.
    #[serde(default)]
    pub card: Option<LinkedCard>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LinkedCard {
    pub id: String,
    /// Due for review now.
    pub due: bool,
    #[serde(default)]
    pub due_on: Option<String>,
    #[serde(default)]
    pub reviews: i64,
}

/// "Flashcard · due now" / "Flashcard · next review 2026-12-09".
pub fn card_status(locale: Locale, card: &LinkedCard) -> String {
    if card.due {
        format!(
            "{} · {}",
            locale.text("Flashcard", "Flashcard"),
            locale.text("due now", "vence agora")
        )
    } else {
        match &card.due_on {
            Some(date) => format!(
                "{} · {} {date}",
                locale.text("Flashcard", "Flashcard"),
                locale.text("next review", "próxima revisão")
            ),
            None => locale.text("Flashcard", "Flashcard").to_owned(),
        }
    }
}

fn default_style() -> String {
    "highlight".to_owned()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgramCount {
    pub id: String,
    pub name: String,
    pub count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HighlightFilter {
    pub categories: Vec<String>,
    pub program: Option<String>,
    pub search: String,
    pub with_note: bool,
    pub order: String,
}

impl HighlightFilter {
    pub fn is_narrowed(&self) -> bool {
        !self.categories.is_empty()
            || self.program.is_some()
            || !self.search.is_empty()
            || self.with_note
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HighlightLibrary {
    pub highlights: Vec<Highlight>,
    pub total: i64,
    pub lessons: i64,
    pub due: i64,
    /// Count per category under the other filters, in `CATEGORIES` order.
    pub counts: Vec<i64>,
    pub programs: Vec<ProgramCount>,
    pub filter: HighlightFilter,
    /// The highlight that has waited longest for review, if any is due.
    pub resurface: Option<Highlight>,
    pub csrf: String,
}

pub fn category_label(locale: Locale, category: &str) -> &'static str {
    match category {
        "command" => locale.text("Command and syntax", "Comando e sintaxe"),
        "trap" => locale.text("Exam trap", "Armadilha de exame"),
        "doubt" => locale.text("Doubt", "Dúvida"),
        _ => locale.text("Key concept", "Conceito-chave"),
    }
}

fn underlined(locale: Locale) -> &'static str {
    locale.text("underlined", "sublinhado")
}

/// "Key concept · underlined" style label for one highlight.
pub fn kind_label(locale: Locale, highlight: &Highlight) -> String {
    let label = category_label(locale, &highlight.category);
    if highlight.style == "underline" {
        format!("{label} · {}", underlined(locale))
    } else {
        label.to_owned()
    }
}

#[cfg(feature = "ssr")]
fn age_label(locale: Locale, days: i32) -> String {
    match (days, locale) {
        (..=0, _) => locale.text("today", "hoje").to_owned(),
        (1, _) => locale.text("yesterday", "ontem").to_owned(),
        (n, Locale::English) => format!("{n} days ago"),
        (n, Locale::Portuguese) => format!("há {n} dias"),
    }
}

/// The highlights panel of the lesson's "Notes" column, plus the hidden
/// toolbar and editor that `highlight_marks` drives. The labels live here so
/// the browser module stays language-free. The count is shown in the tab.
pub fn lesson_tools(locale: Locale, edition: String, csrf: String) -> (AnyView, AnyView) {
    let swatches = |kind: &'static str| {
        CATEGORIES
            .into_iter()
            .map(|category| {
                let name = category_label(locale, category);
                view! {
                    <button type="button" class="hl-swatch-button" data-category=category data-kind=kind
                        aria-label=name title=name aria-pressed="false"><span aria-hidden="true"></span></button>
                }
            })
            .collect_view()
    };
    let rail = view! {
        <div class="lesson-highlights" id="lesson-highlights"
            data-edition=edition.clone() data-csrf=csrf
            data-label-concept=category_label(locale, "concept")
            data-label-command=category_label(locale, "command")
            data-label-trap=category_label(locale, "trap")
            data-label-doubt=category_label(locale, "doubt")
            data-label-underlined=underlined(locale)
            data-label-saved=locale.text("Highlight saved.", "Destaque salvo.")
            data-label-updated=locale.text("Highlight updated.", "Destaque atualizado.")
            data-label-removed=locale.text("Highlight removed.", "Destaque removido.")
            data-label-copied=locale.text("Passage copied.", "Trecho copiado.")
            data-label-failed=locale.text("Could not save the highlight. Try again.", "Não foi possível salvar o destaque. Tente novamente.")
            data-label-orphan=locale.text("Not found in this revision", "Não encontrado nesta revisão")
            data-label-card-due=locale.text("Flashcard · due now", "Flashcard · vence agora")
            data-label-card-next=locale.text("Flashcard · next review", "Flashcard · próxima revisão")>
            <ul class="hl-legend">{CATEGORIES.into_iter().map(|category| view! {
                <li data-category=category><span aria-hidden="true"></span>{category_label(locale, category)}</li>
            }).collect_view()}</ul>
            <p class="hl-empty">{locale.text(
                "Select a passage to highlight, underline, annotate or turn it into a flashcard.",
                "Selecione um trecho para destacar, sublinhar, anotar ou criar um cartão.")}</p>
            <ol class="hl-list"></ol>
        </div>
    }
    .into_any();
    let overlays = view! {
        <div id="hl-toolbar" class="hl-toolbar" role="toolbar"
            aria-label=locale.text("Highlight selection", "Destacar seleção") hidden>
            {swatches("create")}
            <span class="hl-divider" aria-hidden="true"></span>
            <button type="button" class="hl-tool" data-action="underline">{locale.text("Underline", "Sublinhar")}</button>
            <button type="button" class="hl-tool" data-action="note">{locale.text("Note", "Nota")}</button>
            <button type="button" class="hl-tool" data-action="card">{locale.text("Flashcard", "Flashcard")}</button>
            <button type="button" class="hl-tool hl-icon" data-action="copy" aria-label=locale.text("Copy", "Copiar")
                title=locale.text("Copy", "Copiar")>
                <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"></rect>
                    <path d="M5 15V6a2 2 0 0 1 2-2h9"></path></svg>
            </button>
        </div>
        <div id="hl-editor" class="hl-editor" role="dialog" aria-labelledby="hl-editor-title" hidden>
            <p id="hl-editor-title" class="hl-editor-title">{locale.text("Highlight", "Destaque")}</p>
            <blockquote data-part="quote"></blockquote>
            <div class="hl-editor-colors" role="group" aria-label=locale.text("Meaning", "Significado")>
                {swatches("edit")}
            </div>
            <div class="hl-editor-style" role="group" aria-label=locale.text("Style", "Estilo")>
                <button type="button" data-style="highlight" aria-pressed="true">{locale.text("Highlight", "Destaque")}</button>
                <button type="button" data-style="underline" aria-pressed="false">{locale.text("Underline", "Sublinhado")}</button>
            </div>
            <label for="hl-note">{locale.text("Note", "Nota")}</label>
            <textarea id="hl-note" maxlength="4000" rows="4"
                placeholder=locale.text("Explain it in your own words.", "Escreva com suas palavras.")></textarea>
            <div class="hl-editor-actions">
                <button type="button" data-action="save">{locale.text("Save", "Salvar")}</button>
                <a data-part="card" href="#">{locale.text("Create flashcard", "Criar flashcard")}</a>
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
fn location(highlight: &Highlight) -> Option<String> {
    highlight.position.map(|position| format!("{position}%"))
}

/// Groups highlights of the same lesson, keeping the order of first appearance.
#[cfg(feature = "ssr")]
fn by_lesson(highlights: Vec<Highlight>) -> Vec<Vec<Highlight>> {
    let mut groups: Vec<Vec<Highlight>> = Vec::new();
    for highlight in highlights {
        match groups
            .iter_mut()
            .find(|items| items[0].edition == highlight.edition)
        {
            Some(items) => items.push(highlight),
            None => groups.push(vec![highlight]),
        }
    }
    groups
}

#[cfg(feature = "ssr")]
fn category_options(locale: Locale, selected: &str) -> impl IntoView + use<> {
    CATEGORIES
        .into_iter()
        .map(|category| {
            let chosen = selected == category;
            view! { <option value=category selected=chosen>{category_label(locale, category)}</option> }
        })
        .collect_view()
}

#[cfg(feature = "ssr")]
fn entry(locale: Locale, base: &str, csrf: &str, highlight: Highlight) -> impl IntoView + use<> {
    let action = format!("{base}/{}", highlight.id);
    let open = lesson_link(locale, &highlight);
    let card = card_link(locale, &highlight);
    let id = highlight.id.clone();
    let edit_label = if highlight.note.is_some() {
        locale.text("Edit note", "Editar nota")
    } else {
        locale.text("Add note", "Adicionar nota")
    };
    let meta = [
        Some(kind_label(locale, &highlight)),
        location(&highlight),
        Some(age_label(locale, highlight.age_days)),
    ];
    view! {
        <li class="hl-card" data-category=highlight.category.clone() data-style=highlight.style.clone()
            id=format!("highlight-{id}")>
            <p class="hl-card-kind">{meta.into_iter().flatten().map(|part| view! { <span>{part}</span> }).collect_view()}</p>
            <blockquote>{highlight.quote.clone()}</blockquote>
            {highlight.note.clone().map(|note| view! { <p class="hl-card-note">{note}</p> })}
            <p class="hl-card-actions">
                <a href=open>{locale.text("Go to passage", "Ir para o trecho")}</a>
                {match &highlight.card {
                    Some(linked) => view! {
                        <a class="hl-card-linked" class:due=linked.due href=format!("/{}/reviews", locale.code())>
                            {card_status(locale, linked)}</a>
                    }.into_any(),
                    None => view! { <a href=card>{locale.text("Turn into flashcard", "Virar flashcard")}</a> }.into_any(),
                }}
            </p>
            <details class="hl-card-edit">
                <summary>{edit_label}</summary>
                <form method="post" action=action.clone()>
                    <input type="hidden" name="csrf" value=csrf.to_owned()/>
                    <input type="hidden" name="action" value="update"/>
                    <label for=format!("note-{id}")>{locale.text("Note", "Nota")}</label>
                    <textarea id=format!("note-{id}") name="note" maxlength="4000" rows="3">
                        {crate::textarea_text(highlight.note.as_deref().unwrap_or_default())}
                    </textarea>
                    <div class="hl-card-fields">
                        <label>{locale.text("Meaning", "Significado")}
                            <select name="category">{category_options(locale, &highlight.category)}</select>
                        </label>
                        <label>{locale.text("Style", "Estilo")}
                            <select name="style">
                                <option value="highlight" selected=highlight.style != "underline">
                                    {locale.text("Highlight", "Destaque")}</option>
                                <option value="underline" selected=highlight.style == "underline">
                                    {locale.text("Underline", "Sublinhado")}</option>
                            </select>
                        </label>
                    </div>
                    <button>{locale.text("Save", "Salvar")}</button>
                </form>
                <form method="post" action=action>
                    <input type="hidden" name="csrf" value=csrf.to_owned()/>
                    <input type="hidden" name="action" value="remove"/>
                    <button class="hl-danger">{locale.text("Delete highlight", "Excluir destaque")}</button>
                </form>
            </details>
        </li>
    }
}

#[cfg(feature = "ssr")]
#[component]
pub fn HighlightLibraryScreen(locale: Locale, library: HighlightLibrary) -> impl IntoView {
    let base = format!("/{}/highlights", locale.code());
    let HighlightLibrary {
        highlights,
        total,
        lessons,
        due,
        counts,
        programs,
        filter,
        resurface,
        csrf,
    } = library;
    let narrowed = filter.is_narrowed();
    let shown = highlights.len();
    let summary = match locale {
        Locale::English => format!(
            "{total} {} in {lessons} {}. Everything you marked, in the context where you marked it.",
            if total == 1 {
                "highlight"
            } else {
                "highlights"
            },
            if lessons == 1 { "lesson" } else { "lessons" }
        ),
        Locale::Portuguese => format!(
            "{total} {} em {lessons} {}. Tudo o que você marcou, no contexto em que marcou.",
            if total == 1 {
                "anotação"
            } else {
                "anotações"
            },
            if lessons == 1 { "aula" } else { "aulas" }
        ),
    };
    let checkboxes = CATEGORIES
        .into_iter()
        .zip(counts.into_iter().chain(std::iter::repeat(0)))
        .map(|(category, count)| {
            let checked = filter.categories.iter().any(|chosen| chosen == category);
            view! {
                <label class="hl-check" data-category=category>
                    <input type="checkbox" name="category" value=category checked=checked/>
                    <span class="hl-dot" aria-hidden="true"></span>
                    <span>{category_label(locale, category)}</span>
                    <small>{count}</small>
                </label>
            }
        })
        .collect_view();
    let program_choices = {
        let selected = filter.program.clone();
        let all = view! {
            <label class="hl-check"><input type="radio" name="program" value="" checked=selected.is_none()/>
                <span>{locale.text("All tracks", "Todas as trilhas")}</span></label>
        };
        let each = programs
            .into_iter()
            .map(|program| {
                let checked = selected.as_deref() == Some(program.id.as_str());
                view! {
                    <label class="hl-check"><input type="radio" name="program" value=program.id checked=checked/>
                        <span>{program.name}</span><small>{program.count}</small></label>
                }
            })
            .collect_view();
        view! { {all}{each} }
    };
    let orders = ORDERS
        .into_iter()
        .map(|order| {
            let label = match order {
                "lesson" => locale.text("Lesson order", "Ordem da aula"),
                "category" => locale.text("By meaning", "Por significado"),
                _ => locale.text("Most recent", "Mais recentes"),
            };
            view! { <option value=order selected=filter.order == order>{label}</option> }
        })
        .collect_view();
    let remember = resurface.map(|highlight| {
        let eyebrow = match locale {
            Locale::English => format!("Remember · highlighted {}", age_label(locale, highlight.age_days)),
            Locale::Portuguese => format!("Relembre · destacado {}", age_label(locale, highlight.age_days)),
        };
        let open = lesson_link(locale, &highlight);
        let card = card_link(locale, &highlight);
        view! {
            <section class="hl-remember" data-category=highlight.category.clone() aria-labelledby="hl-remember-title">
                <p class="hl-eyebrow" id="hl-remember-title">{eyebrow}</p>
                <p class="hl-remember-source">{highlight.lesson_title.clone()}</p>
                <blockquote>{highlight.quote.clone()}</blockquote>
                {highlight.note.clone().map(|note| view! { <p class="hl-card-note">{note}</p> })}
                <div class="hl-remember-actions">
                    <form method="post" action=format!("{base}/{}", highlight.id)>
                        <input type="hidden" name="csrf" value=csrf.clone()/>
                        <input type="hidden" name="action" value="review"/>
                        <button class="hl-primary">{locale.text("I still remember", "Ainda lembro")}</button>
                    </form>
                    <a href=open>{locale.text("Reread the passage", "Rever o trecho")}</a>
                    <a href=card>{locale.text("Turn into flashcard", "Virar flashcard")}</a>
                </div>
                <p class="hl-remember-due">{format!("{}: {due}", locale.text("Due to resurface", "Para relembrar"))}</p>
            </section>
        }
    });
    let groups = by_lesson(highlights)
        .into_iter()
        .map(|items| {
            let first = items[0].clone();
            let count = match (locale, items.len()) {
                (Locale::English, 1) => "1 highlight".to_owned(),
                (Locale::English, n) => format!("{n} highlights"),
                (Locale::Portuguese, 1) => "1 anotação".to_owned(),
                (Locale::Portuguese, n) => format!("{n} anotações"),
            };
            let entries = items
                .into_iter()
                .map(|highlight| entry(locale, &base, &csrf, highlight))
                .collect_view();
            view! {
                <section class="hl-group">
                    <header class="hl-group-head">
                        <div>
                            {first.program.clone().map(|program| view! { <p class="hl-eyebrow">{program}</p> })}
                            <h2>{first.lesson_title.clone()}</h2>
                        </div>
                        <p>{count}" · "<a href=format!("/{}/lessons/{}", locale.code(), first.edition)>
                            {locale.text("Open lesson", "Abrir aula")}</a></p>
                    </header>
                    <ol>{entries}</ol>
                </section>
            }
        })
        .collect_view();
    view! {
        <div class="hl-library">
            <form class="hl-filters" method="get" action=base.clone()
                aria-label=locale.text("Filter highlights", "Filtrar destaques")>
                <fieldset>
                    <legend>{locale.text("Meanings", "Cores e significado")}</legend>
                    {checkboxes}
                </fieldset>
                <fieldset>
                    <legend>{locale.text("Show", "Exibir")}</legend>
                    <label class="hl-check"><input type="checkbox" name="note" value="1" checked=filter.with_note/>
                        <span>{locale.text("Only with a personal note", "Só com nota pessoal")}</span></label>
                </fieldset>
                <fieldset>
                    <legend>{locale.text("By track", "Por trilha")}</legend>
                    {program_choices}
                </fieldset>
                <input type="hidden" name="q" value=filter.search.clone()/>
                <input type="hidden" name="order" value=filter.order.clone()/>
                <button>{locale.text("Apply filters", "Aplicar filtros")}</button>
                {narrowed.then(|| view! { <a href=base.clone()>{locale.text("Clear filters", "Limpar filtros")}</a> })}
                <fieldset class="hl-export">
                    <legend>{locale.text("Export", "Exportar")}</legend>
                    <a href=format!("{base}/export.md")>"Markdown"</a>
                </fieldset>
            </form>
            <div class="hl-library-main">
                <header class="hl-library-head">
                    <h1>{locale.text("Highlights and notes", "Destaques e notas")}</h1>
                    <p>{summary}</p>
                    <form class="hl-search" method="get" action=base.clone() role="search">
                        {filter.categories.iter().map(|category| view! {
                            <input type="hidden" name="category" value=category.clone()/>
                        }).collect_view()}
                        {filter.program.clone().map(|program| view! { <input type="hidden" name="program" value=program/> })}
                        {filter.with_note.then(|| view! { <input type="hidden" name="note" value="1"/> })}
                        <label for="hl-search">{locale.text("Search highlights", "Buscar nos destaques")}</label>
                        <input id="hl-search" type="search" name="q" value=filter.search.clone() maxlength="200"/>
                        <label for="hl-order">{locale.text("Sort", "Ordenar")}</label>
                        <select id="hl-order" name="order">{orders}</select>
                        <button>{locale.text("Search", "Buscar")}</button>
                    </form>
                </header>
                {remember}
                {if shown == 0 {
                    view! { <p class="hl-library-empty">{if narrowed {
                        locale.text("No highlights match these filters.", "Nenhuma anotação com esses filtros.")
                    } else {
                        locale.text(
                            "No highlights yet. Select a passage in any lesson to highlight it.",
                            "Nenhum destaque ainda. Selecione um trecho em qualquer aula para destacá-lo.")
                    }}</p> }.into_any()
                } else {
                    groups.into_any()
                }}
            </div>
        </div>
    }
}

/// Markdown export grouped by lesson, like an e-reader notebook.
#[cfg(feature = "ssr")]
pub fn export_markdown(locale: Locale, highlights: Vec<Highlight>) -> String {
    let mut out = format!(
        "# {}\n",
        locale.text("Highlights and notes", "Destaques e notas")
    );
    for items in by_lesson(highlights) {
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
                kind_label(locale, highlight),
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
            category: "command".into(),
            style: "highlight".into(),
            position: Some(12),
            note: note.map(Into::into),
            created_at: "2026-12-01".into(),
            age_days: 18,
            edition: edition.into(),
            lesson_title: format!("Lesson {edition}"),
            program: Some("CKA".into()),
            ..Highlight::default()
        }
    }

    #[test]
    fn library_groups_by_lesson_with_filters_counts_and_forms() {
        let library = HighlightLibrary {
            highlights: vec![
                sample("h1", "e1", Some("Remember the SAN")),
                sample("h2", "e2", None),
                sample("h3", "e1", None),
            ],
            total: 3,
            lessons: 2,
            due: 2,
            counts: vec![0, 3, 0, 0],
            programs: vec![ProgramCount {
                id: "p1".into(),
                name: "CKA".into(),
                count: 3,
            }],
            filter: HighlightFilter {
                categories: vec!["command".into()],
                order: "recent".into(),
                ..Default::default()
            },
            resurface: Some(sample("h2", "e2", None)),
            csrf: "seal".into(),
        };
        let html = view! { <HighlightLibraryScreen locale=Locale::Portuguese library/> }.to_html();
        assert_eq!(html.matches("class=\"hl-group\"").count(), 2);
        assert!(html.contains("3 anotações em 2 aulas"));
        assert!(html.contains("href=\"/pt-BR/lessons/e1#hl-h1\""));
        assert!(html.contains("href=\"/pt-BR/lessons/e1/cards/new?highlight=h1\""));
        assert!(html.contains("Remember the SAN"));
        assert!(html.contains("action=\"/pt-BR/highlights/h3\""));
        assert!(html.contains("Relembre · destacado há 18 dias"));
        assert!(html.contains("Ainda lembro"));
        assert!(html.contains("Comando e sintaxe"));
        assert!(html.contains("value=\"seal\""));
        assert!(html.contains("Limpar filtros"));
    }

    #[test]
    fn library_without_highlights_explains_how_to_start() {
        let html = view! { <HighlightLibraryScreen locale=Locale::English library=HighlightLibrary::default()/> }
            .to_html();
        assert!(html.contains("No highlights yet."));
        assert!(!html.contains("hl-remember"));
    }

    #[test]
    fn labels_name_meaning_style_and_age() {
        let mut highlight = sample("h1", "e1", None);
        highlight.style = "underline".into();
        assert_eq!(
            kind_label(Locale::Portuguese, &highlight),
            "Comando e sintaxe · sublinhado"
        );
        assert_eq!(age_label(Locale::English, 0), "today");
        assert_eq!(age_label(Locale::Portuguese, 1), "ontem");
        assert_eq!(age_label(Locale::English, 5), "5 days ago");
    }

    #[test]
    fn markdown_export_quotes_every_line() {
        let mut first = sample("h1", "e1", Some("why"));
        first.quote = "line one\nline two".into();
        let markdown = export_markdown(Locale::English, vec![first, sample("h2", "e2", None)]);
        assert!(markdown.starts_with("# Highlights and notes\n"));
        assert!(
            markdown.contains("## Lesson e1\n\n*CKA*\n\n> line one\n> line two\n\nNote: why\n")
        );
        assert!(markdown.contains("## Lesson e2"));
        assert!(markdown.contains("— Command and syntax · 2026-12-01"));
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
