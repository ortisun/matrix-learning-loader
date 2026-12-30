//! A private track. Only the returned excerpts, never the source bodies, reach the page.
use crate::{Locale, tracks_page::PersonalTrack};
use leptos::prelude::*;

#[derive(Clone)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub edition: Option<String>,
    pub language: Option<String>,
    pub revision: i32,
}

#[derive(Clone)]
pub struct Quote {
    pub source: Document,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub request: String,
    pub csrf: String,
}

#[derive(Clone)]
pub struct TopicPage {
    pub track: PersonalTrack,
    pub sources: Vec<Document>,
    pub available: Vec<Document>,
    pub question: Option<String>,
    pub selected_source: Option<String>,
    pub quotes: Vec<Quote>,
    pub ask_csrf: String,
    pub archive_csrf: String,
    pub attach_csrf: String,
    pub import_id: String,
    pub import_csrf: String,
    pub notice: Option<&'static str>,
}

fn link(code: &str, note: &Document) -> String {
    match &note.edition {
        Some(id) => format!(
            "/{}/lessons/{id}/note",
            note.language.as_deref().unwrap_or(code)
        ),
        None => format!("/{code}/notebook/{}", note.id),
    }
}

fn evidence(locale: Locale, base: &str, question: &str, quotes: Vec<Quote>) -> AnyView {
    if quotes.is_empty() {
        return view! {<p role="status">{locale.text("No matching passage. Try a term from your sources or add a document.","Nenhum trecho encontrado. Tente um termo das fontes ou adicione um documento.")}</p>}.into_any();
    }
    view!{
        <section aria-labelledby="passages" class="topic-stack">
            <h2 id="passages">{locale.text("In your sources","Nas suas fontes")}</h2>
            {quotes.into_iter().map(|q|{
                let citation=format!("{} · v{} · {} {}–{}",q.source.title,q.source.revision,locale.text("characters","caracteres"),q.start+1,q.end);
                view! {
                    <article class="card topic-stack">
                        <blockquote>{q.text}</blockquote>
                        <a href=link(locale.code(),&q.source)>{citation}</a>
                        <form class="topic-stack" action=format!("{base}/cards") method="post">
                            <input type="hidden" name="csrf" value=q.csrf/>
                            <input type="hidden" name="request" value=q.request/>
                            <input type="hidden" name="note" value=q.source.id/>
                            <input type="hidden" name="revision" value=q.source.revision/>
                            <input type="hidden" name="start" value=q.start/>
                            <input type="hidden" name="end" value=q.end/>
                            <label class="field">{locale.text("Card question","Pergunta do cartão")}
                                <input name="question" value=question.to_string() required maxlength="512"/>
                            </label>
                            <button>{locale.text("Save passage as answer","Salvar trecho como resposta")}</button>
                        </form>
                    </article>
                }
            }).collect_view()}
        </section>
    }.into_any()
}

fn source_picker(locale: Locale, sources: &[Document], selected: Option<&str>) -> Option<AnyView> {
    (sources.len() > 1).then(|| view! {
        <label class="field" for="topic-source">{locale.text("Search in", "Pesquisar em")}
            <select id="topic-source" name="source">
                <option value="" selected=selected.is_none()>{locale.text("All sources","Todas as fontes")}</option>
                {sources.iter().map(|note| view! {
                    <option value=note.id.clone() selected=selected.is_some_and(|id| id == note.id)>
                        {format!("{} · v{}",note.title,note.revision)}
                    </option>
                }).collect_view()}
            </select>
        </label>
    }.into_any())
}

pub fn screen(locale: Locale, page: TopicPage) -> AnyView {
    let TopicPage {
        track,
        sources,
        available,
        question,
        selected_source,
        quotes,
        ask_csrf,
        archive_csrf,
        attach_csrf,
        import_id,
        import_csrf,
        notice,
    } = page;
    let code = locale.code();
    let base = format!("/{code}/topics/{}", track.id);
    let count = format!(
        "{} {} · {} {}",
        track.cards,
        track.card_label(locale),
        track.due,
        locale.text("due", "para revisar")
    );
    let next = if track.sources == 0 {
        locale.text(
            "Add your first source to begin.",
            "Adicione a primeira fonte para começar.",
        )
    } else if track.due > 0 {
        locale.text("Review the cards due today.", "Revise os cartões de hoje.")
    } else if track.cards > 0 {
        locale.text(
            "Reviews complete. Explore another question.",
            "Revisões em dia. Explore outra pergunta.",
        )
    } else {
        locale.text(
            "Ask a question and save a passage as a flashcard.",
            "Faça uma pergunta e salve um trecho como cartão.",
        )
    };
    let feedback=match notice{
        Some("invalid")=>Some(locale.text("Could not read the file. Check its format, text and size. PDFs require pdftotext on the server.","Não foi possível ler o arquivo. Confira o formato, o texto e o tamanho. PDFs exigem pdftotext no servidor.")),
        Some("changed")=>Some(locale.text("The note changed. Ask again to review the new text.","A nota mudou. Pergunte novamente para conferir o novo texto.")),
        Some("saved")=>Some(locale.text("Card saved to this course.","Cartão salvo neste curso.")),
        _=>None,
    };
    let answer = question
        .as_ref()
        .map(|q| evidence(locale, &base, q, quotes));
    view! {
        <article class="page topic-stack topic">
            <header class="page-heading">
                <div>
                    <a href=format!("/{code}/courses#own-course")>{locale.text("Your own courses","Seus cursos próprios")}</a>
                    <h1>{track.title}</h1><p>{track.goal}</p>
                </div>
            </header>
            {feedback.map(|text|view!{<p class="topic-notice" role="status">{text}</p>})}
            <div class="topic-layout">
                <div class="topic-stack">
                    <section class="card topic-stack">
                        <h2>{locale.text("Next step","Próximo passo")}</h2>
                        <p>{next}</p>
                        <div class="topic-actions">
                            <span class="muted">{count}</span>
                            {(track.cards>0).then(||view!{
                                <a class="button primary" href=format!("/{code}/reviews?deck=topic:{}",track.id)>{locale.text("Review cards","Revisar cartões")}</a>
                            })}
                        </div>
                    </section>
                    {(!sources.is_empty()).then(||view!{
                        <form action=format!("{base}/ask") method="post" class="card topic-stack">
                            <input type="hidden" name="csrf" value=ask_csrf/>
                            <h2>{locale.text("Ask your sources","Pergunte às suas fontes")}</h2>
                            <p class="muted">{locale.text("Search up to three matching passages in the current notes.","Busque até três trechos com os termos da pergunta nas notas atuais.")}</p>
                            {source_picker(locale, &sources, selected_source.as_deref())}
                            <label class="field" for="topic-question">{locale.text("Question","Pergunta")}
                                <input id="topic-question" name="question" value=question.unwrap_or_default() maxlength="512" required/>
                            </label>
                            <button class="primary">{locale.text("Find answer","Buscar resposta")}</button>
                        </form>
                    })}
                    {answer}
                </div>
                <aside class="card topic-stack">
                    <h2>{format!("{} ({})",locale.text("Sources","Fontes"),track.sources)}</h2>
                    {sources.into_iter().map(|n|view!{
                        <a href=link(code,&n)>{format!("{} · v{}",n.title,n.revision)}</a>
                    }).collect_view()}
                    {(track.sources<20).then(||view!{
                        <form class="topic-stack" action=format!("{base}/import") method="post" enctype="multipart/form-data">
                            <input type="hidden" name="csrf" value=import_csrf/>
                            <input type="hidden" name="request" value=import_id/>
                            <label for="topic-file">{locale.text("Import to notebook","Importar para o caderno")}</label>
                            <input type="file" id="topic-file" name="file" accept=".txt,.md,.markdown,.csv,.pdf" required/>
                            <small class="muted">{locale.text("TXT, Markdown, chart CSV or text PDF (up to 2 MiB). Up to 64 KiB of text per note.","TXT, Markdown, CSV de gráfico ou PDF com texto (até 2 MiB). Até 64 KiB de texto por nota.")}</small>
                            <button>{locale.text("Import source","Importar fonte")}</button>
                        </form>
                        {(!available.is_empty()).then(||view!{
                            <form class="topic-stack" method="post" action=format!("{base}/attach")>
                                <input type="hidden" name="csrf" value=attach_csrf/>
                                <label for="topic-note">{locale.text("From your notebook","Do seu caderno")}</label>
                                <select name="note" id="topic-note" required>
                                    {available.into_iter().map(|n|view!{<option value=n.id>{n.title}</option>}).collect_view()}
                                </select>
                                <button>{locale.text("Link note","Vincular nota")}</button>
                            </form>
                        })}
                    })}
                    <a href=format!("/{code}/notebook/new")>{locale.text("Write a note","Escrever uma nota")}</a>
                </aside>
            </div>
            <details>
                <summary>{locale.text("Manage course","Gerenciar curso")}</summary>
                <form method="post" action=format!("{base}/archive") class="topic-stack">
                    <p>{locale.text("Hide this course from the list. Notes and reviews will stay available.","Oculte o curso da lista. As notas e revisões continuarão disponíveis.")}</p>
                    <input type="hidden" name="csrf" value=archive_csrf/>
                    <button>{locale.text("Archive course","Arquivar curso")}</button>
                </form>
            </details>
        </article>
    }.into_any()
}
