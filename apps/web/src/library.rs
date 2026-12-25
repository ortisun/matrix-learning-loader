use super::Locale;
use leptos::prelude::*;

#[derive(Clone)]
pub struct LibraryView {
    pub csrf: String,
    pub request_id: String,
    pub question: String,
    pub result: Option<LibraryResult>,
    pub invalid_question: bool,
}

#[derive(Clone)]
pub struct LibraryResult {
    pub evidence_id: String,
    pub passages: Vec<LibraryPassage>,
    pub source_preview: bool,
    pub can_generate: bool,
}

#[derive(Clone)]
pub struct LibraryPassage {
    pub citation: String,
    pub title: String,
    pub text: String,
    pub is_note: bool,
    pub href: Option<String>,
}

#[component]
pub fn LibraryScreen(locale: Locale, library: LibraryView) -> impl IntoView {
    let LibraryView {
        csrf,
        request_id,
        question,
        result,
        invalid_question,
    } = library;
    let described_by = if invalid_question {
        "library-question-help library-question-error"
    } else {
        "library-question-help"
    };

    view! {
        <article class="library-sheet">
            <header class="library-heading">
                <div>
                    <h1>{locale.text("Knowledge library", "Biblioteca de conhecimento")}</h1>
                    <p>{locale.text(
                        "Search approved lessons and your private notes for passages matching a focused question.",
                        "Busque em aulas aprovadas e em suas notas privadas trechos que correspondam a uma pergunta específica.",
                    )}</p>
                    <p>
                        <a href=format!("/{}/tracks?kind=any#track-new",locale.code())>
                            {locale.text("Study your own files", "Estudar meus arquivos")}
                        </a>" · "
                        <a class="library-memory-link" href=format!("/{}/library/memory", locale.code())>
                            {locale.text("Agent memory", "Memória do agente")}
                        </a>
                    </p>
                </div>
            </header>

            <div class="library-layout">
                <section class="library-search" aria-labelledby="library-search-title">
                    <h2 id="library-search-title">
                        {locale.text("Search your sources", "Buscar em suas fontes")}
                    </h2>
                    <p>{locale.text(
                        "Each search saves private source references so you can revisit the matching passages.",
                        "Cada busca salva referências privadas às fontes para você rever os trechos encontrados.",
                    )}</p>
                    <form method="post" action=format!("/{}/library", locale.code()) class="library-form">
                        <input type="hidden" name="csrf" value=csrf/>
                        <input type="hidden" name="request_id" value=request_id/>
                        <label for="library-question">
                            {locale.text("Search question", "Pergunta de busca")}
                        </label>
                        <input
                            id="library-question"
                            name="question"
                            type="search"
                            required
                            maxlength="1024"
                            value=question
                            aria-invalid=invalid_question.then_some("true")
                            aria-describedby=described_by
                        />
                        <small id="library-question-help">{locale.text(
                            "Use a specific question of up to 512 characters.",
                            "Use uma pergunta específica de até 512 caracteres.",
                        )}</small>
                        {invalid_question.then(|| view! {
                            <p id="library-question-error" class="library-field-error" role="alert">
                                {locale.text(
                                    "Enter a question between 1 and 512 characters.",
                                    "Digite uma pergunta entre 1 e 512 caracteres.",
                                )}
                            </p>
                        })}
                        <button type="submit">
                            {locale.text("Find passages", "Encontrar trechos")}
                        </button>
                    </form>
                </section>

                {result.map(|result| view! { <LibraryResults locale result/> })}
            </div>
        </article>
    }
}

#[component]
fn LibraryResults(locale: Locale, result: LibraryResult) -> impl IntoView {
    let LibraryResult {
        evidence_id,
        passages,
        source_preview,
        can_generate,
    } = result;
    let saved_href = format!("/{}/library/evidence/{evidence_id}", locale.code());
    let generate_href = format!("/{}/library/evidence/{evidence_id}/generate", locale.code());

    if passages.is_empty() {
        let title = if source_preview {
            locale.text("Saved sources", "Fontes salvas")
        } else {
            locale.text("Insufficient evidence", "Evidências insuficientes")
        };
        let message = if source_preview {
            locale.text(
                "No sources were saved in this set.",
                "Nenhuma fonte foi salva neste conjunto.",
            )
        } else {
            locale.text(
                "No matching passage was found in the available sources. Try a more specific question or add a relevant private note.",
                "Nenhum trecho correspondente foi encontrado nas fontes disponíveis. Tente uma pergunta mais específica ou adicione uma nota privada relevante.",
            )
        };
        return view! {
            <section class="library-results library-empty" aria-labelledby="library-results-title">
                <h2 id="library-results-title">{title}</h2>
                <p>{message}</p>
                <div class="library-result-actions">
                    {(!source_preview).then(|| view! {
                        <a class="library-saved-link" href=saved_href.clone()>
                            {locale.text("Review saved sources", "Rever fontes salvas")}
                        </a>
                    })}
                    {can_generate.then(|| view! {
                        <a class="library-generate-link" href=generate_href.clone()>
                            {locale.text("Draft with AI", "Gerar rascunho com IA")}
                        </a>
                    })}
                </div>
            </section>
        }
        .into_any();
    }

    let title = if source_preview {
        locale.text("Saved sources", "Fontes salvas")
    } else {
        locale.text("Matching passages", "Trechos correspondentes")
    };
    view! {
        <section class="library-results" aria-labelledby="library-results-title">
            <header>
                <div>
                    <h2 id="library-results-title">{title}</h2>
                    <p>{if source_preview {
                        locale.text(
                            "Sources saved with this search.",
                            "Fontes salvas com esta busca.",
                        )
                    } else {
                        locale.text(
                            "Passages are ordered by their term matches with your question.",
                            "Os trechos estão ordenados pela correspondência de termos com sua pergunta.",
                        )
                    }}</p>
                </div>
                <div class="library-result-actions">
                    {(!source_preview).then(|| view! {
                        <a class="library-saved-link" href=saved_href>
                            {locale.text("Review saved sources", "Rever fontes salvas")}
                        </a>
                    })}
                    {can_generate.then(|| view! {
                        <a class="library-generate-link" href=generate_href>
                            {locale.text("Draft with AI", "Gerar rascunho com IA")}
                        </a>
                    })}
                </div>
            </header>
            <ol class="library-source-list">
                {passages.into_iter().map(|passage| view! {
                    <li>
                        <article class="library-source">
                            <span class="library-citation">{passage.citation}</span>
                            <div>
                                <p class="library-source-kind">
                                    {if passage.is_note {
                                        locale.text("Private note", "Nota privada")
                                    } else {
                                        locale.text("Lesson", "Aula")
                                    }}
                                </p>
                                <h3>{match passage.href {
                                    Some(href) => view! { <a href=href>{passage.title}</a> }.into_any(),
                                    None => view! { <span>{passage.title}</span> }.into_any(),
                                }}</h3>
                                <p class="library-passage-text">{passage.text}</p>
                            </div>
                        </article>
                    </li>
                }).collect_view()}
            </ol>
        </section>
    }
    .into_any()
}
