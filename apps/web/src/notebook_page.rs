//! Notebook (ADR 0015): every personal document in one list, and the editor
//! for standalone Markdown notes. Lesson notes and drawings open on their
//! lesson pages.

use crate::Locale;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

pub const KINDS: [&str; 5] = ["note", "lesson-note", "excalidraw", "drawio", "bpmn"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NotebookItem {
    /// One of `KINDS`.
    pub kind: String,
    pub title: String,
    pub excerpt: String,
    pub tags: Vec<String>,
    pub href: String,
    pub lesson: Option<String>,
    pub updated_on: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NotebookIndex {
    pub items: Vec<NotebookItem>,
    pub kind: Option<String>,
    pub query: String,
    pub tag: Option<String>,
    pub tags: Vec<(String, i64)>,
    /// The key of the import form.
    #[serde(default)]
    pub import_csrf: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NoteEditor {
    pub id: String,
    pub title: String,
    pub body: String,
    /// Tags as the learner typed them, space separated.
    pub tags: String,
    /// 0 for a new note.
    pub revision: i32,
    pub csrf: String,
    /// Another revision was saved; the learner's text is shown to save again.
    pub conflict: bool,
    /// The form could not be saved: an empty body or invalid tags.
    pub invalid: bool,
    /// An imported file could not be read as a note.
    #[serde(default)]
    pub import_failed: bool,
}

pub fn kind_label(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "lesson-note" => locale.text("Lesson note", "Nota de aula"),
        "excalidraw" => locale.text("Sketch · Excalidraw", "Esboço · Excalidraw"),
        "drawio" => locale.text("Diagram · Draw.io", "Diagrama · Draw.io"),
        "bpmn" => locale.text("Process · BPMN", "Processo · BPMN"),
        _ => locale.text("Note", "Nota"),
    }
}

/// The filter chip of a kind: what the list holds once it is picked.
fn kind_plural(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "lesson-note" => locale.text("Lesson notes", "Notas de aula"),
        "excalidraw" => locale.text("Sketches", "Esboços"),
        "drawio" => locale.text("Diagrams", "Diagramas"),
        "bpmn" => locale.text("Processes", "Processos"),
        _ => locale.text("Notes", "Notas"),
    }
}

/// The name of a document saved without a title and without a lesson.
fn untitled(locale: Locale, kind: &str) -> &'static str {
    match kind {
        "drawio" => locale.text("Untitled diagram", "Diagrama sem título"),
        "excalidraw" => locale.text("Untitled sketch", "Esboço sem título"),
        "bpmn" => locale.text("Untitled process", "Processo sem título"),
        _ => locale.text("Untitled note", "Nota sem título"),
    }
}

/// The two-letter badge the library shows before each document.
fn kind_badge(kind: &str) -> &'static str {
    match kind {
        "lesson-note" => "AU",
        "excalidraw" => "EX",
        "drawio" => "DR",
        "bpmn" => "BP",
        _ => "MD",
    }
}

/// `2026-12-03` reads `03/12/2026` in Portuguese.
fn day(locale: Locale, iso: &str) -> String {
    match (locale, iso.split('-').collect::<Vec<_>>().as_slice()) {
        (Locale::Portuguese, [year, month, date]) => format!("{date}/{month}/{year}"),
        _ => iso.to_owned(),
    }
}

/// `application/x-www-form-urlencoded` value encoding.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                (byte as char).to_string()
            }
            b' ' => "+".to_owned(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn filter_href(locale: Locale, kind: Option<&str>, query: &str, tag: Option<&str>) -> String {
    let mut pairs = Vec::new();
    if let Some(kind) = kind {
        pairs.push(format!("kind={}", encode(kind)));
    }
    if !query.is_empty() {
        pairs.push(format!("q={}", encode(query)));
    }
    if let Some(tag) = tag {
        pairs.push(format!("tag={}", encode(tag)));
    }
    if pairs.is_empty() {
        format!("/{}/notebook", locale.code())
    } else {
        format!("/{}/notebook?{}", locale.code(), pairs.join("&"))
    }
}

#[component]
pub fn NotebookScreen(locale: Locale, index: NotebookIndex) -> impl IntoView {
    let NotebookIndex {
        items,
        kind,
        query,
        tag,
        tags,
        import_csrf,
    } = index;
    let filters = std::iter::once(None)
        .chain(KINDS.into_iter().map(Some))
        .map(|option| {
            let current = option == kind.as_deref();
            let label = option.map_or(locale.text("All", "Tudo"), |kind| kind_plural(locale, kind));
            view! {
                <li><a href=filter_href(locale, option, &query, tag.as_deref()) aria-current=current.then_some("page")
                    data-kind=option>{label}</a></li>
            }
        })
        .collect_view();
    let tag_links = tags
        .iter()
        .map(|(name, count)| {
            let current = tag.as_deref() == Some(name.as_str());
            let target = if current { None } else { Some(name.as_str()) };
            view! {
                <li><a href=filter_href(locale, kind.as_deref(), &query, target) aria-current=current.then_some("page")>
                    {format!("#{name}")}<small>{count.to_string()}</small></a></li>
            }
        })
        .collect_view();
    let count = match items.len() {
        1 => locale.text("1 document", "1 documento").to_owned(),
        n => format!("{n} {}", locale.text("documents", "documentos")),
    };
    let empty = items.is_empty();
    let list = items
        .into_iter()
        .map(|item| {
            let meta = match item.lesson {
                Some(lesson) => format!("{lesson} · {}", day(locale, &item.updated_on)),
                None => day(locale, &item.updated_on),
            };
            view! {
                <li class="notebook-item" data-kind=item.kind.clone()>
                    <a href=item.href>
                        <span class="notebook-badge" aria-hidden="true">{kind_badge(&item.kind)}</span>
                        <span class="notebook-item-text">
                            <b>{if item.title.is_empty() { untitled(locale, &item.kind).to_owned() } else { item.title }}</b>
                            {(!item.excerpt.is_empty()).then(|| view! { <span class="notebook-excerpt">{item.excerpt}</span> })}
                            <small><span class="notebook-kind">{kind_label(locale, &item.kind)}</span>{meta}</small>
                        </span>
                    </a>
                    {(!item.tags.is_empty()).then(|| view! {
                        <p class="notebook-tags">{item.tags.into_iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" ")}</p>
                    })}
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="page notebook">
            <aside class="notebook-library" aria-label=locale.text("Notebook library", "Biblioteca do caderno")>
                <div class="notebook-head">
                    <h1>{locale.text("Notebook", "Caderno")}</h1>
                    <a class="button primary notebook-new" href=format!("/{}/notebook/new", locale.code())>
                        <span aria-hidden="true">"+"</span>{locale.text("New note", "Nova nota")}</a>
                </div>
                <nav class="notebook-create" aria-label=locale.text("New drawing", "Novo desenho")>
                    <a class="button" href=format!("/{}/notebook/drawings/new/excalidraw", locale.code())
                        aria-label=locale.text("New sketch", "Novo esboço")>
                        <span class="notebook-badge" data-kind="excalidraw" aria-hidden="true">"EX"</span>
                        {locale.text("Sketch", "Esboço")}</a>
                    <a class="button" href=format!("/{}/notebook/drawings/new/drawio", locale.code())
                        aria-label=locale.text("New diagram", "Novo diagrama")>
                        <span class="notebook-badge" data-kind="drawio" aria-hidden="true">"DR"</span>
                        {locale.text("Diagram", "Diagrama")}</a>
                    <a class="button" href=format!("/{}/notebook/drawings/new/bpmn", locale.code())
                        aria-label=locale.text("New BPMN process", "Novo processo BPMN")>
                        <span class="notebook-badge" data-kind="bpmn" aria-hidden="true">"BP"</span>
                        {locale.text("BPMN process", "Processo BPMN")}</a>
                </nav>
                <form class="notebook-search" method="get" action=format!("/{}/notebook", locale.code())>
                    {kind.clone().map(|kind| view! { <input type="hidden" name="kind" value=kind/> })}
                    {tag.clone().map(|tag| view! { <input type="hidden" name="tag" value=tag/> })}
                    <label class="visually-hidden" for="notebook-q">{locale.text("Search the notebook", "Buscar no caderno")}</label>
                    <input type="search" id="notebook-q" name="q" value=query.clone() maxlength="200"
                        placeholder=locale.text("Search the notebook", "Buscar no caderno")/>
                    <button type="submit">{locale.text("Search", "Buscar")}</button>
                </form>
                <nav aria-label=locale.text("Kind", "Tipo")><ul class="notebook-filters">{filters}</ul></nav>
                {(!tags.is_empty()).then(|| view! {
                    <nav class="notebook-tag-nav" aria-labelledby="notebook-tags-title">
                        <p class="eyebrow" id="notebook-tags-title">{locale.text("Tags", "Tags")}</p>
                        <ul class="notebook-tag-list">{tag_links}</ul>
                    </nav>
                })}
                <details class="notebook-import">
                    <summary>{locale.text("Import a file", "Importar arquivo")}</summary>
                    <form method="post" enctype="multipart/form-data" action=format!("/{}/notebook/import", locale.code())>
                        <input type="hidden" name="csrf" value=import_csrf/>
                        <div class="field">
                            <label for="notebook-file">{locale.text("Markdown, text or CSV file", "Arquivo Markdown, texto ou CSV")}</label>
                            <input type="file" id="notebook-file" name="file" accept=".md,.markdown,.txt,.csv,text/markdown,text/plain,text/csv" required/>
                        </div>
                        <div class="field">
                            <label for="notebook-chart">{locale.text("A CSV becomes a chart:", "Um CSV vira um gráfico:")}</label>
                            <select id="notebook-chart" name="chart">
                                <option value="bar">{locale.text("Bars", "Barras")}</option>
                                <option value="line">{locale.text("Line", "Linhas")}</option>
                                <option value="pie">{locale.text("Pie", "Pizza")}</option>
                            </select>
                        </div>
                        <button type="submit">{locale.text("Open as a new note", "Abrir como nova nota")}</button>
                        <small>{locale.text("You review the note before saving it.", "Você revisa a nota antes de salvar.")}</small>
                    </form>
                </details>
            </aside>
            <section class="notebook-shelf" aria-labelledby="notebook-shelf-title">
                <h2 id="notebook-shelf-title">{count}</h2>
                {if empty {
                    view! { <p class="notebook-empty">{locale.text(
                        "No documents match. Write a note, or open a lesson to take notes and draw.",
                        "Nenhum documento encontrado. Escreva uma nota ou abra uma aula para anotar e desenhar.")}</p> }.into_any()
                } else {
                    view! { <ol class="notebook-list">{list}</ol> }.into_any()
                }}
            </section>
        </div>
    }
}

/// Markup the editor toolbar inserts: button label, then the text.
fn snippets(locale: Locale) -> [(&'static str, &'static str); 6] {
    [
        (
            locale.text("Section", "Seção"),
            locale.text("## Section", "## Seção"),
        ),
        (
            locale.text("List", "Lista"),
            locale.text("- item\n- item", "- item\n- item"),
        ),
        (
            locale.text("Table", "Tabela"),
            locale.text(
                "| Column | Column |\n| --- | --- |\n| value | value |",
                "| Coluna | Coluna |\n| --- | --- |\n| valor | valor |",
            ),
        ),
        (locale.text("Code", "Código"), "```bash\n\n```"),
        (
            locale.text("Callout", "Destaque"),
            locale.text("> [!TIP] Tip\n> text", "> [!TIP] Dica\n> texto"),
        ),
        (
            locale.text("Chart", "Gráfico"),
            locale.text(
                "```chart\nbar\ntitle: Title\nLabel, 10\nOther, 20\n```",
                "```chart\nbar\ntitle: Título\nRótulo, 10\nOutro, 20\n```",
            ),
        ),
    ]
}

/// Puts `snippet` over the selection `start..end`, counted in UTF-16 units as
/// the browser counts them, as a block of its own. Returns the new text and the
/// caret position right after the snippet.
pub fn insert_snippet(text: &str, start: usize, end: usize, snippet: &str) -> (String, usize) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = end.min(units.len());
    let start = start.min(end);
    let before = String::from_utf16_lossy(&units[..start]);
    let after = String::from_utf16_lossy(&units[end..]);
    // A blank line on each side keeps the snippet a block of its own.
    let lead = match before.len() - before.trim_end_matches('\n').len() {
        _ if before.is_empty() => "",
        0 => "\n\n",
        1 => "\n",
        _ => "",
    };
    let trail = match after.len() - after.trim_start_matches('\n').len() {
        _ if after.is_empty() => "",
        0 => "\n\n",
        1 => "\n",
        _ => "",
    };
    let caret = start + lead.len() + snippet.encode_utf16().count();
    (format!("{before}{lead}{snippet}{trail}{after}"), caret)
}

fn words(text: &str, locale: Locale) -> String {
    match text.split_whitespace().count() {
        1 => locale.text("1 word", "1 palavra").to_owned(),
        n => format!("{n} {}", locale.text("words", "palavras")),
    }
}

#[component]
pub fn NoteEditorScreen(locale: Locale, editor: NoteEditor) -> impl IntoView {
    let NoteEditor {
        id,
        title,
        body,
        tags,
        revision,
        csrf,
        conflict,
        invalid,
        import_failed,
    } = editor;
    let base = format!("/{}/notebook", locale.code());
    let action = if revision == 0 {
        base.clone()
    } else {
        format!("{base}/{id}")
    };
    let saved = StoredValue::new(if revision == 0 || conflict || invalid {
        None
    } else {
        Some(body.clone())
    });
    let text = RwSignal::new(body.clone());
    let area = NodeRef::<leptos::html::Textarea>::new();
    let form = NodeRef::<leptos::html::Form>::new();
    let insert = move |snippet: &'static str| {
        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
        if let Some(area) = area.get() {
            let value = area.value();
            let start = area.selection_start().ok().flatten().unwrap_or(0);
            let end = area.selection_end().ok().flatten().unwrap_or(start);
            let (next, caret) = insert_snippet(&value, start as usize, end as usize, snippet);
            area.set_value(&next);
            text.set(next);
            let _ = area.focus();
            let _ = area.set_selection_range(caret as u32, caret as u32);
        }
        #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
        let _ = (area, snippet);
    };
    let shortcut = move |event: leptos::ev::KeyboardEvent| {
        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
        if (event.ctrl_key() || event.meta_key()) && event.key().eq_ignore_ascii_case("s") {
            event.prevent_default();
            if let Some(form) = form.get() {
                let _ = form.request_submit();
            }
        }
        #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
        let _ = (event, form);
    };
    let tools = snippets(locale)
        .into_iter()
        .map(|(label, snippet)| {
            view! { <button type="button" class="quiet" on:click=move |_| insert(snippet)>{label}</button> }
        })
        .collect_view();
    let status = move || {
        let current = text.get();
        let (tone, label) = match saved.get_value() {
            None => (
                "orange",
                locale.text("Not saved yet", "Ainda não salva").to_owned(),
            ),
            Some(saved) if saved != current => (
                "orange",
                locale
                    .text("Unsaved changes", "Alterações não salvas")
                    .to_owned(),
            ),
            Some(_) => (
                "teal",
                format!(
                    "{} {revision}",
                    locale.text("Saved · revision", "Salva · revisão")
                ),
            ),
        };
        view! {
            <span class="pill" data-tone=tone>{label}</span>
            <span class="note-words">{words(&current, locale)}</span>
        }
    };
    // The note as it reads, with the lesson markup: tables, callouts, code
    // and ```chart fences. It follows the text as the learner types.
    let preview = move || {
        let body = text.get();
        if body.trim().is_empty() {
            view! { <p class="note-preview-empty">{locale.text(
            "The note appears here as you write.",
            "A nota aparece aqui enquanto você escreve.")}</p> }
            .into_any()
        } else {
            view! { <div class="lesson-copy">{crate::lesson_text::render_lesson_text(&body, locale, "")}</div> }
                .into_any()
        }
    };
    view! {
        <div class="page notebook-editor">
            <header class="note-bar">
                <nav class="note-crumbs" aria-label=locale.text("Breadcrumb", "Trilha")>
                    <a href=base.clone()>{locale.text("Notebook", "Caderno")}</a>
                    <span aria-hidden="true">"/"</span>
                    <span>{locale.text("Markdown note", "Nota em Markdown")}</span>
                </nav>
                <h1>{if revision == 0 { locale.text("New note", "Nova nota") } else { locale.text("Edit note", "Editar nota") }}</h1>
                <p class="note-status" aria-live="polite">{status}</p>
                {(revision > 0).then(|| view! {
                    <a class="button note-export" href=format!("{base}/{id}/export") download="">
                        {locale.text("Export as .md", "Exportar .md")}</a>
                })}
            </header>
            {conflict.then(|| view! { <p class="note-alert" role="alert">{locale.text(
                "Another revision was saved. Your text is below; save again to make it the next revision.",
                "Outra revisão foi salva. Seu texto está abaixo; salve de novo para torná-lo a próxima revisão.")}</p> })}
            {import_failed.then(|| view! { <p class="note-alert" role="alert">{locale.text(
                "The file could not be imported. Use a .md, .txt or .csv file up to 64 KB; a CSV needs labels and numbers.",
                "Não foi possível importar o arquivo. Use um arquivo .md, .txt ou .csv de até 64 KB; um CSV precisa de rótulos e números.")}</p> })}
            {invalid.then(|| view! { <p class="note-alert" role="alert">{locale.text(
                "Write some text and use tags with letters, digits and hyphens (at most 12).",
                "Escreva algum texto e use tags com letras, números e hífens (no máximo 12).")}</p> })}
            <div class="note-workspace">
                <form class="note-sheet card" method="post" action=action node_ref=form on:keydown=shortcut>
                    <input type="hidden" name="id" value=id/>
                    <input type="hidden" name="revision" value=revision.to_string()/>
                    <input type="hidden" name="csrf" value=csrf/>
                    <div class="field">
                        <label for="note-title">{locale.text("Title", "Título")}</label>
                        <input type="text" id="note-title" class="note-title" name="title" maxlength="160" value=title
                            placeholder=locale.text("Untitled note", "Nota sem título")/>
                    </div>
                    <div class="field">
                        <label for="note-tags">{locale.text("Tags", "Tags")}</label>
                        <input type="text" id="note-tags" name="tags" maxlength="600" value=tags
                            aria-describedby="note-tags-help"/>
                        <small id="note-tags-help">{locale.text("Separate with spaces, for example: etcd exam", "Separe por espaços, por exemplo: etcd exame")}</small>
                    </div>
                    <div class="field note-body-field">
                        <label for="note-body">{locale.text("Note (Markdown)", "Nota (Markdown)")}</label>
                        <div class="note-tools" role="toolbar" aria-label=locale.text("Insert markup", "Inserir marcação")
                            aria-controls="note-body">{tools}</div>
                        <textarea id="note-body" name="body" rows="18" required maxlength="65536" aria-describedby="note-body-help"
                            node_ref=area prop:value=move || text.get()
                            on:input=move |event| text.set(event_target_value(&event))>{crate::textarea_text(&body)}</textarea>
                        <small id="note-body-help">{locale.text(
                            "Draw a chart from a table with a ```chart fence: bar, line or pie on the first line, then one \"label, value\" per line. Ctrl+S saves.",
                            "Desenhe um gráfico a partir de uma tabela com um bloco ```chart: bar, line ou pie na primeira linha e um \"rótulo, valor\" por linha. Ctrl+S salva.")}</small>
                    </div>
                    <div class="note-actions">
                        <button type="submit" class="primary">{locale.text("Save note", "Salvar nota")}</button>
                    </div>
                </form>
                <section class="note-preview card" aria-labelledby="note-preview-title">
                    <h2 id="note-preview-title">{locale.text("Preview", "Visualização")}</h2>
                    {preview}
                </section>
            </div>
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    // The editor hydrates for its preview, toolbar and Ctrl+S, so the server
    // must be able to hand the page to the browser as JSON.
    #[test]
    fn the_editor_page_travels_to_the_browser() {
        let page = crate::Page::NoteEditor(Box::new(NoteEditor {
            id: "n1".into(),
            body: "</script><b>etcd</b>".into(),
            revision: 2,
            ..NoteEditor::default()
        }));
        let json = serde_json::to_string(&page).expect("the editor page is serializable");
        let back: crate::Page = serde_json::from_str(&json).expect("the browser reads it back");
        assert!(
            matches!(back, crate::Page::NoteEditor(editor) if editor.body == "</script><b>etcd</b>" && editor.revision == 2)
        );
    }

    #[test]
    fn index_lists_documents_with_filters_and_tags() {
        let index = NotebookIndex {
            items: vec![
                NotebookItem {
                    kind: "note".into(),
                    title: "Control plane".into(),
                    excerpt: "Only the apiserver talks to etcd".into(),
                    tags: vec!["etcd".into()],
                    href: "/pt-BR/notebook/n1".into(),
                    lesson: None,
                    updated_on: "2026-12-03".into(),
                },
                NotebookItem {
                    kind: "drawio".into(),
                    title: "DNS".into(),
                    excerpt: String::new(),
                    tags: vec![],
                    href: "/pt-BR/lessons/e1/diagrams/drawio".into(),
                    lesson: Some("DNS".into()),
                    updated_on: "2026-12-01".into(),
                },
            ],
            kind: Some("note".into()),
            query: "etcd".into(),
            tag: None,
            tags: vec![("etcd".into(), 1)],
            import_csrf: "i".into(),
        };
        let html = view! { <NotebookScreen locale=Locale::Portuguese index/> }.to_html();
        assert!(html.contains("<h1>Caderno</h1>"));
        assert!(html.contains("href=\"/pt-BR/notebook/drawings/new/excalidraw\""));
        assert!(html.contains("href=\"/pt-BR/notebook/drawings/new/drawio\""));
        assert!(html.contains("href=\"/pt-BR/notebook/drawings/new/bpmn\""));
        assert!(html.contains("aria-label=\"Novo processo BPMN\""));
        assert!(html.contains(
            "href=\"/pt-BR/notebook?kind=note&amp;q=etcd\" aria-current=\"page\" data-kind=\"note\">Notas"
        ));
        assert!(html.contains("href=\"/pt-BR/notebook?kind=note&amp;q=etcd&amp;tag=etcd\""));
        assert!(html.contains("<h2 id=\"notebook-shelf-title\">2 documentos</h2>"));
        assert!(html.contains("class=\"notebook-badge\">DR</span>"));
        assert!(html.contains("Diagrama · Draw.io</span>DNS · 01/12/2026"));
        assert!(html.contains("#etcd"));
        assert!(html.contains("name=\"q\" value=\"etcd\""));
    }

    #[test]
    fn editor_posts_new_and_existing_notes() {
        let editor = NoteEditor {
            id: "n1".into(),
            body: "Text".into(),
            csrf: "k".into(),
            ..Default::default()
        };
        let html = view! { <NoteEditorScreen locale=Locale::English editor/> }.to_html();
        assert!(html.contains("<h1>New note</h1>"));
        assert!(html.contains("action=\"/en-US/notebook\""));
        let editor = NoteEditor {
            id: "n1".into(),
            revision: 3,
            conflict: true,
            ..Default::default()
        };
        let html = view! { <NoteEditorScreen locale=Locale::English editor/> }.to_html();
        assert!(html.contains("action=\"/en-US/notebook/n1\""));
        assert!(html.contains("Another revision was saved."));
    }

    #[test]
    fn the_preview_follows_the_note_and_shows_charts() {
        let editor = NoteEditor {
            id: "n1".into(),
            title: "Pesos".into(),
            body: "Pesos do exame.\n\n```chart\npie\nTroubleshooting, 30\nArquitetura, 25\n```"
                .into(),
            tags: String::new(),
            revision: 2,
            csrf: "c".into(),
            conflict: false,
            invalid: false,
            import_failed: false,
        };
        let html =
            view! { <NoteEditorScreen locale=Locale::Portuguese editor=editor.clone()/> }.to_html();
        assert!(html.contains("Visualização") && html.contains("data-chart=\"pie\""));
        assert!(html.contains("Salva · revisão 2"));
        assert!(html.contains("Exportar .md"));
        let imported = NoteEditor {
            revision: 0,
            ..editor
        };
        let html =
            view! { <NoteEditorScreen locale=Locale::Portuguese editor=imported/> }.to_html();
        assert!(
            html.contains("data-chart=\"pie\""),
            "an imported note previews before it is saved"
        );
        assert!(html.contains("Ainda não salva") && !html.contains("Exportar .md"));
        assert!(html.contains("bloco ```chart"));
        let blank = NoteEditor {
            id: "n2".into(),
            ..Default::default()
        };
        let html = view! { <NoteEditorScreen locale=Locale::Portuguese editor=blank/> }.to_html();
        assert!(html.contains("A nota aparece aqui enquanto você escreve."));
        assert!(html.contains("0 palavras"));
    }

    #[test]
    fn a_note_body_stays_inside_its_textarea() {
        let editor = NoteEditor {
            id: "n1".into(),
            body: "a </textarea><b data-escaped>x</b> & b".into(),
            csrf: "c".into(),
            ..Default::default()
        };
        let html = view! { <NoteEditorScreen locale=Locale::English editor/> }.to_html();
        let field = &html[html.find("<textarea").unwrap()..];
        let field = &field[..field.find("</textarea>").unwrap()];
        assert!(field.contains("a &lt;/textarea&gt;&lt;b data-escaped&gt;x&lt;/b&gt; &amp; b"));
        assert_eq!(html.matches("</textarea>").count(), 1);
    }

    #[test]
    fn toolbar_markup_lands_on_lines_of_its_own() {
        assert_eq!(insert_snippet("", 0, 0, "## A"), ("## A".into(), 4));
        assert_eq!(
            insert_snippet("one two", 3, 3, "- x"),
            ("one\n\n- x\n\n two".into(), 8)
        );
        assert_eq!(
            insert_snippet("one\n\ntwo", 4, 4, "- x"),
            ("one\n\n- x\n\ntwo".into(), 8)
        );
        assert_eq!(
            insert_snippet("one\n\n\ntwo", 5, 5, "- x"),
            ("one\n\n- x\n\ntwo".into(), 8)
        );
        // The selection is replaced; offsets count UTF-16 units like the browser.
        assert_eq!(
            insert_snippet("🦀\n\nold\n\nkeep", 4, 7, "new"),
            ("🦀\n\nnew\n\nkeep".into(), 7)
        );
        assert_eq!(insert_snippet("abc", 9, 2, "x"), ("ab\n\nx\n\nc".into(), 5));
    }

    #[test]
    fn every_toolbar_snippet_renders_as_markup() {
        for (_, snippet) in snippets(Locale::Portuguese) {
            let html = view! { <div>{crate::lesson_text::render_lesson_text(snippet, Locale::Portuguese, "")}</div> }
                .to_html();
            assert!(
                !html.contains(snippet.lines().next().unwrap()) || snippet.starts_with("- "),
                "{snippet:?} renders as markup, not text: {html}"
            );
        }
    }
}
