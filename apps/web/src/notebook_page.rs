//! Notebook (ADR 0015): every personal document in one list, and the editor
//! for standalone Markdown notes. Lesson notes and drawings open on their
//! lesson pages.

use crate::Locale;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

pub const KINDS: [&str; 4] = ["note", "lesson-note", "excalidraw", "drawio"];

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
        _ => locale.text("Note", "Nota"),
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
            let label = option.map_or(locale.text("All", "Todos"), |kind| kind_label(locale, kind));
            view! {
                <li><a href=filter_href(locale, option, &query, tag.as_deref()) aria-current=current.then_some("page")>{label}</a></li>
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
    let empty = items.is_empty();
    let list = items
        .into_iter()
        .map(|item| {
            view! {
                <li class="notebook-item" data-kind=item.kind.clone()>
                    <a href=item.href>
                        <span class="notebook-kind">{kind_label(locale, &item.kind)}</span>
                        <b>{item.title}</b>
                        {(!item.excerpt.is_empty()).then(|| view! { <span class="notebook-excerpt">{item.excerpt}</span> })}
                        <small>{match item.lesson {
                            Some(lesson) => format!("{lesson} · {}", item.updated_on),
                            None => item.updated_on,
                        }}</small>
                    </a>
                    {(!item.tags.is_empty()).then(|| view! {
                        <p class="notebook-tags">{item.tags.into_iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" ")}</p>
                    })}
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="notebook">
            <header class="notebook-head">
                <h1>{locale.text("Notebook", "Caderno")}</h1>
                <a class="notebook-new" href=format!("/{}/notebook/new", locale.code())>{locale.text("New note", "Nova nota")}</a>
            </header>
            <details class="notebook-import">
                <summary>{locale.text("Import a file", "Importar arquivo")}</summary>
                <form method="post" enctype="multipart/form-data" action=format!("/{}/notebook/import", locale.code())>
                    <input type="hidden" name="csrf" value=import_csrf/>
                    <label for="notebook-file">{locale.text("Markdown, text or CSV file", "Arquivo Markdown, texto ou CSV")}</label>
                    <input type="file" id="notebook-file" name="file" accept=".md,.markdown,.txt,.csv,text/markdown,text/plain,text/csv" required/>
                    <label for="notebook-chart">{locale.text("A CSV becomes a chart:", "Um CSV vira um gráfico:")}</label>
                    <select id="notebook-chart" name="chart">
                        <option value="bar">{locale.text("Bars", "Barras")}</option>
                        <option value="line">{locale.text("Line", "Linhas")}</option>
                        <option value="pie">{locale.text("Pie", "Pizza")}</option>
                    </select>
                    <button type="submit">{locale.text("Open as a new note", "Abrir como nova nota")}</button>
                    <small>{locale.text("You review the note before saving it.", "Você revisa a nota antes de salvar.")}</small>
                </form>
            </details>
            <form class="notebook-search" method="get" action=format!("/{}/notebook", locale.code())>
                {kind.clone().map(|kind| view! { <input type="hidden" name="kind" value=kind/> })}
                {tag.clone().map(|tag| view! { <input type="hidden" name="tag" value=tag/> })}
                <label for="notebook-q">{locale.text("Search the notebook", "Buscar no caderno")}</label>
                <input type="search" id="notebook-q" name="q" value=query.clone() maxlength="200"
                    placeholder=locale.text("Search notes and drawings", "Buscar em notas e desenhos")/>
                <button type="submit">{locale.text("Search", "Buscar")}</button>
            </form>
            <nav aria-label=locale.text("Kind", "Tipo")><ul class="notebook-filters">{filters}</ul></nav>
            {(!tags.is_empty()).then(|| view! {
                <nav aria-label=locale.text("Tags", "Tags")><ul class="notebook-tag-list">{tag_links}</ul></nav>
            })}
            {if empty {
                view! { <p class="notebook-empty">{locale.text(
                    "No documents match. Write a note, or open a lesson to take notes and draw.",
                    "Nenhum documento encontrado. Escreva uma nota ou abra uma aula para anotar e desenhar.")}</p> }.into_any()
            } else {
                view! { <ol class="notebook-list">{list}</ol> }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn NoteEditorScreen(locale: Locale, editor: NoteEditor) -> impl IntoView {
    let action = if editor.revision == 0 {
        format!("/{}/notebook", locale.code())
    } else {
        format!("/{}/notebook/{}", locale.code(), editor.id)
    };
    // The saved note as it reads, with the lesson markup: tables, callouts,
    // code and ```chart fences.
    let preview = (editor.revision > 0 && !editor.conflict && !editor.invalid).then(|| {
        view! {
            <section class="note-preview" aria-labelledby="note-preview-title">
                <h2 id="note-preview-title">{locale.text("Preview", "Visualização")}</h2>
                <div class="lesson-copy">{crate::lesson_text::render_lesson_text(&editor.body, locale, "")}</div>
            </section>
        }
        .into_any()
    });
    view! {
        <div class="notebook-editor">
            <a href=format!("/{}/notebook", locale.code())>{locale.text("Notebook", "Caderno")}</a>
            <h1>{if editor.revision == 0 { locale.text("New note", "Nova nota") } else { locale.text("Edit note", "Editar nota") }}</h1>
            {editor.conflict.then(|| view! { <p role="alert">{locale.text(
                "Another revision was saved. Your text is below; save again to make it the next revision.",
                "Outra revisão foi salva. Seu texto está abaixo; salve de novo para torná-lo a próxima revisão.")}</p> })}
            {editor.import_failed.then(|| view! { <p role="alert">{locale.text(
                "The file could not be imported. Use a .md, .txt or .csv file up to 64 KB; a CSV needs labels and numbers.",
                "Não foi possível importar o arquivo. Use um arquivo .md, .txt ou .csv de até 64 KB; um CSV precisa de rótulos e números.")}</p> })}
            {(editor.revision > 0).then(|| view! {
                <a class="note-export" href=format!("/{}/notebook/{}/export", locale.code(), editor.id) download="">
                    {locale.text("Export as .md", "Exportar .md")}</a>
            })}
            {editor.invalid.then(|| view! { <p role="alert">{locale.text(
                "Write some text and use tags with letters, digits and hyphens (at most 12).",
                "Escreva algum texto e use tags com letras, números e hífens (no máximo 12).")}</p> })}
            <form method="post" action=action>
                <input type="hidden" name="id" value=editor.id/>
                <input type="hidden" name="revision" value=editor.revision.to_string()/>
                <input type="hidden" name="csrf" value=editor.csrf/>
                <label for="note-title">{locale.text("Title", "Título")}</label>
                <input type="text" id="note-title" name="title" maxlength="160" value=editor.title/>
                <label for="note-tags">{locale.text("Tags", "Tags")}</label>
                <input type="text" id="note-tags" name="tags" maxlength="600" value=editor.tags
                    aria-describedby="note-tags-help"/>
                <small id="note-tags-help">{locale.text("Separate with spaces, for example: etcd exam", "Separe por espaços, por exemplo: etcd exame")}</small>
                <label for="note-body">{locale.text("Note (Markdown)", "Nota (Markdown)")}</label>
                <small id="note-body-help">{locale.text(
                    "Draw a chart from a table with a ```chart fence: bar, line or pie on the first line, then one \"label, value\" per line.",
                    "Desenhe um gráfico a partir de uma tabela com um bloco ```chart: bar, line ou pie na primeira linha e um \"rótulo, valor\" por linha.")}</small>
                <textarea id="note-body" name="body" rows="16" required maxlength="65536" aria-describedby="note-body-help">{crate::textarea_text(&editor.body)}</textarea>
                <button type="submit">{locale.text("Save note", "Salvar nota")}</button>
            </form>
            {preview}
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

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
        assert!(
            html.contains(
                "href=\"/pt-BR/notebook?kind=note&amp;q=etcd\" aria-current=\"page\">Nota"
            )
        );
        assert!(html.contains("href=\"/pt-BR/notebook?kind=note&amp;q=etcd&amp;tag=etcd\""));
        assert!(html.contains("Diagrama · Draw.io"));
        assert!(html.contains("DNS · 2026-12-01"));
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
    fn a_saved_note_previews_its_markup_with_charts() {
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
        let new = NoteEditor {
            revision: 0,
            ..editor
        };
        let html = view! { <NoteEditorScreen locale=Locale::Portuguese editor=new/> }.to_html();
        assert!(
            !html.contains("Visualização"),
            "a new note has nothing saved to preview"
        );
        assert!(html.contains("bloco ```chart"));
    }
}
