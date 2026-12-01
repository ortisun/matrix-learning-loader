use super::{Locale, textarea_text};
use learning_domain::authoring::is_https_reference;
use leptos::prelude::*;

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct GeneratedLessonSource {
    pub text: String,
    pub quote: String,
    pub title: String,
    pub source_id: String,
    pub locale: String,
    pub content_hash: String,
    pub model_id: String,
    pub model_digest: String,
    pub program_id: String,
    pub program_name: String,
    pub curriculum: String,
    pub objective: String,
    pub revision: i32,
    pub source_urls: Vec<String>,
}

#[derive(Clone, serde::Deserialize)]
pub struct GeneratedLessonProvenance {
    pub text: String,
    pub quote: String,
    pub title: String,
    pub source_id: String,
    pub locale: String,
    pub content_hash: String,
    pub model_id: String,
    pub model_digest: String,
    pub receipt_id: String,
    pub revision: i32,
    pub ordinal: u8,
}

#[derive(Clone)]
pub struct GeneratedLesson {
    pub evidence_id: String,
    pub receipt_id: String,
    pub ordinal: u8,
    pub source: GeneratedLessonSource,
    pub request_id: String,
    pub csrf: String,
    pub lesson_id: String,
    pub title: String,
    pub body: String,
    pub confirmed: bool,
    pub error: Option<GeneratedLessonError>,
}

#[derive(Clone)]
pub enum GeneratedLessonError {
    Invalid,
    Conflict,
}

pub fn path(locale: Locale, evidence: &str, receipt: &str, ordinal: u8) -> String {
    format!(
        "/{}/library/evidence/{evidence}/generations/{receipt}/lesson-drafts/{ordinal}",
        locale.code()
    )
}

#[component]
pub fn GeneratedLessonScreen(locale: Locale, draft: GeneratedLesson) -> impl IntoView {
    let GeneratedLesson {
        evidence_id,
        receipt_id,
        ordinal,
        source,
        request_id,
        csrf,
        lesson_id,
        title,
        body,
        confirmed,
        error,
    } = draft;
    let action = path(locale, &evidence_id, &receipt_id, ordinal);
    let receipt_href = format!(
        "/{}/library/evidence/{evidence_id}/generations/{receipt_id}",
        locale.code()
    );
    let source_href = format!("/{}/lessons/{}", source.locale, source.source_id);
    let safe_references = source
        .source_urls
        .iter()
        .filter(|reference| is_https_reference(reference))
        .cloned()
        .collect::<Vec<_>>();
    let invalid = matches!(error, Some(GeneratedLessonError::Invalid));
    let error_message = error.as_ref().map(|error| match error {
        GeneratedLessonError::Invalid => locale.text(
            "Complete the lesson slug, title and body, then confirm that you reviewed the generated material.",
            "Preencha o identificador, o título e o conteúdo da aula e confirme que você revisou o material gerado.",
        ),
        GeneratedLessonError::Conflict => locale.text(
            "This lesson slug or request was already used. Choose another slug or return to the generated draft.",
            "Este identificador ou esta solicitação já foi usado. Escolha outro identificador ou volte ao rascunho gerado.",
        ),
    });
    let body = textarea_text(&body);

    view! {
        <article class="generated-lesson-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=receipt_href.clone()>
                    {locale.text("Generated draft", "Rascunho gerado")}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Create lesson draft", "Criar rascunho de aula")}</span>
            </nav>

            <header class="generated-lesson-heading">
                <h1>{locale.text("Create lesson draft", "Criar rascunho de aula")}</h1>
                <p>{locale.text(
                    "Use a generated claim and its verified excerpt to start a lesson for editorial review.",
                    "Use uma afirmação gerada e seu trecho verificado para preparar uma aula para revisão editorial.",
                )}</p>
            </header>

            {error_message.map(|message| view! {
                <p id="generated-lesson-error" class="generated-lesson-notice error" role="alert">
                    {message}
                </p>
            })}

            <div class="generated-lesson-layout">
                <aside class="generated-lesson-source" aria-labelledby="generated-lesson-source-title">
                    <p class="generated-lesson-kicker">
                        {locale.text("Verified origin", "Origem verificada")}
                    </p>
                    <h2 id="generated-lesson-source-title">{source.title}</h2>
                    <dl class="generated-lesson-metadata">
                        <div>
                            <dt>{locale.text("Program", "Programa")}</dt>
                            <dd>{source.program_name}</dd>
                        </div>
                        <div>
                            <dt>{locale.text("Curriculum", "Currículo")}</dt>
                            <dd>{source.curriculum}</dd>
                        </div>
                        <div>
                            <dt>{locale.text("Objective", "Objetivo")}</dt>
                            <dd>{source.objective}</dd>
                        </div>
                        <div>
                            <dt>{locale.text("Language", "Idioma")}</dt>
                            <dd>{source.locale.clone()}</dd>
                        </div>
                    </dl>

                    <section class="generated-lesson-evidence" aria-labelledby="generated-lesson-claim-title">
                        <h3 id="generated-lesson-claim-title">
                            {locale.text("Original generated claim", "Afirmação gerada original")}
                        </h3>
                        <p>{source.text}</p>
                        <h3>{locale.text("Verified excerpt", "Trecho verificado")}</h3>
                        <blockquote cite=source_href.clone()><p>{source.quote}</p></blockquote>
                    </section>

                    <section class="generated-lesson-references" aria-labelledby="generated-lesson-references-title">
                        <h3 id="generated-lesson-references-title">
                            {locale.text("Source references", "Referências da fonte")}
                        </h3>
                        <ul>
                            <li>
                                <a href=source_href rel="noreferrer">
                                    {format!(
                                        "{} · {} {}",
                                        locale.text("Source edition", "Edição de origem"),
                                        locale.text("revision", "revisão"),
                                        source.revision,
                                    )}
                                </a>
                            </li>
                            {safe_references.into_iter().map(|reference| {
                                let href = reference.clone();
                                view! { <li><a href=href rel="noreferrer">{reference}</a></li> }
                            }).collect_view()}
                        </ul>
                    </section>
                </aside>

                <section class="generated-lesson-editor" aria-labelledby="generated-lesson-form-title">
                    <h2 id="generated-lesson-form-title">
                        {locale.text("Lesson draft", "Rascunho da aula")}
                    </h2>
                    <p>{locale.text(
                        "Review and edit every field. The verified origin remains attached to the saved edition.",
                        "Revise e edite todos os campos. A origem verificada permanecerá vinculada à edição salva.",
                    )}</p>
                    <form class="generated-lesson-form" method="post" action=action>
                        <input type="hidden" name="request_id" value=request_id/>
                        <input type="hidden" name="csrf" value=csrf/>

                        <div class="generated-lesson-field">
                            <label for="generated-lesson-id">
                                {locale.text("Lesson slug", "Identificador da aula")}
                            </label>
                            <input id="generated-lesson-id" type="text" name="lesson_id"
                                value=lesson_id required maxlength="96" autocomplete="off"
                                aria-invalid=invalid.then_some("true")
                                aria-describedby="generated-lesson-id-help"/>
                            <small id="generated-lesson-id-help">{locale.text(
                                "Use a stable identifier for this lesson in the program.",
                                "Use um identificador estável para esta aula no programa.",
                            )}</small>
                        </div>

                        <div class="generated-lesson-field">
                            <label for="generated-lesson-title">{locale.text("Title", "Título")}</label>
                            <input id="generated-lesson-title" type="text" name="title"
                                value=title required maxlength="200"
                                aria-invalid=invalid.then_some("true")/>
                        </div>

                        <div class="generated-lesson-field">
                            <label for="generated-lesson-body">{locale.text("Content", "Conteúdo")}</label>
                            <textarea id="generated-lesson-body" name="body" required rows="18"
                                maxlength="61440" aria-invalid=invalid.then_some("true")>{body}</textarea>
                            <small>{locale.text(
                                "Edit the draft so it is accurate, complete and suitable for learners.",
                                "Edite o rascunho para que seja correto, completo e adequado aos estudantes.",
                            )}</small>
                        </div>

                        <div class="generated-lesson-sharing" id="generated-lesson-sharing-notice">
                            <strong>{locale.text(
                                "Shared with an independent reviewer",
                                "Compartilhado com um revisor independente",
                            )}</strong>
                            <p>{locale.text(
                                "The manuscript, generated claim and verified excerpt become part of the editorial record. They remain in Content Studio after you delete the private draft.",
                                "O manuscrito, a afirmação gerada e o trecho verificado farão parte do registro editorial. Eles permanecem no Studio se você excluir o rascunho privado.",
                            )}</p>
                        </div>

                        <div class="generated-lesson-confirmation">
                            <input id="generated-lesson-confirmed" type="checkbox" name="confirmed"
                                value="on" required checked=confirmed
                                aria-invalid=invalid.then_some("true")
                                aria-describedby="generated-lesson-sharing-notice"/>
                            <label for="generated-lesson-confirmed">{locale.text(
                                "I reviewed and edited this lesson, and confirmed that the verified excerpt supports it.",
                                "Revisei e editei esta aula e confirmei que o trecho verificado a fundamenta.",
                            )}</label>
                        </div>

                        <button type="submit">
                            {locale.text("Save draft for review", "Salvar rascunho para revisão")}
                        </button>
                    </form>
                    <a class="generated-lesson-back" href=receipt_href>
                        {locale.text("Back to generated draft", "Voltar ao rascunho gerado")}
                    </a>
                </section>
            </div>
        </article>
    }
}

pub fn provenance_panel(
    locale: Locale,
    provenance: GeneratedLessonProvenance,
    heading_id: &'static str,
) -> AnyView {
    let source_href = format!("/{}/lessons/{}", provenance.locale, provenance.source_id);
    view! {
        <section class="generated-lesson-provenance" aria-labelledby=heading_id>
            <header>
                <h2 id=heading_id>{locale.text(
                    "Generation provenance",
                    "Origem do rascunho gerado",
                )}</h2>
            </header>
            <div class="generated-lesson-provenance-grid">
                <div>
                    <h3>{locale.text("Original generated claim", "Afirmação gerada original")}</h3>
                    <p class="generated-lesson-provenance-claim">{provenance.text}</p>
                </div>
                <div>
                    <h3>{locale.text("Verified excerpt", "Trecho verificado")}</h3>
                    <blockquote cite=source_href.clone()><p>{provenance.quote}</p></blockquote>
                    <a class="generated-lesson-provenance-source" href=source_href rel="noreferrer">
                        {format!(
                            "{} · {} {}",
                            provenance.title,
                            locale.text("revision", "revisão"),
                            provenance.revision,
                        )}
                    </a>
                </div>
            </div>
            <dl class="generated-lesson-proof">
                <div>
                    <dt>{locale.text("Model identifier", "Identificador do modelo")}</dt>
                    <dd><code>{provenance.model_id}</code></dd>
                </div>
                <div>
                    <dt>{locale.text("Model hash", "Hash do modelo")}</dt>
                    <dd><code>{provenance.model_digest}</code></dd>
                </div>
                <div>
                    <dt>{locale.text("Source hash", "Hash da fonte")}</dt>
                    <dd><code>{provenance.content_hash}</code></dd>
                </div>
                <div>
                    <dt>{locale.text("Claim", "Afirmação")}</dt>
                    <dd>{provenance.ordinal}</dd>
                </div>
            </dl>
        </section>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn lesson(error: Option<GeneratedLessonError>) -> GeneratedLesson {
        GeneratedLesson {
            evidence_id: "evidence-uuid".into(),
            receipt_id: "receipt-uuid".into(),
            ordinal: 2,
            source: GeneratedLessonSource {
                text: "Trust the publisher's <digest>.".into(),
                quote: "Compare against the publisher's & signed value.".into(),
                title: "Verify <publisher> digests".into(),
                source_id: "lesson-uuid".into(),
                locale: "en-US".into(),
                content_hash: "source-sha256".into(),
                model_id: "local-model".into(),
                model_digest: "model-sha256".into(),
                program_id: "program-uuid".into(),
                program_name: "Security course".into(),
                curriculum: "2026.1".into(),
                objective: "Verify binary integrity".into(),
                revision: 4,
                source_urls: vec![
                    "https://publisher.example/reference".into(),
                    "javascript:alert(1)".into(),
                ],
            },
            request_id: "request-uuid".into(),
            csrf: "csrf-token".into(),
            lesson_id: "verify-digests".into(),
            title: "Verify publisher digests".into(),
            body: "Compare <carefully>.".into(),
            confirmed: true,
            error,
        }
    }

    #[test]
    fn path_uses_active_ui_locale_and_one_based_ordinal() {
        assert_eq!(
            path(Locale::Portuguese, "evidence", "receipt", 1),
            "/pt-BR/library/evidence/evidence/generations/receipt/lesson-drafts/1"
        );
    }

    #[test]
    fn portuguese_screen_posts_only_editable_native_fields_and_fixed_tokens() {
        let html = view! {
            <GeneratedLessonScreen locale=Locale::Portuguese draft=lesson(None)/>
        }
        .to_html();

        for expected in [
            "action=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/lesson-drafts/2\"",
            "href=\"/en-US/lessons/lesson-uuid\"",
            "name=\"request_id\" value=\"request-uuid\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "name=\"lesson_id\"",
            "name=\"title\"",
            "name=\"body\"",
            "name=\"confirmed\"",
            "value=\"on\"",
            "checked",
            "Salvar rascunho para revisão",
            "Security course",
            "Verify binary integrity",
            "https://publisher.example/reference",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        for source_field in ["source_id", "source_locale", "source_revision", "quote"] {
            assert!(
                !html.contains(&format!("name=\"{source_field}\"")),
                "posted source field {source_field} in {html}"
            );
        }
        assert!(!html.contains("javascript:alert"));
    }

    #[test]
    fn invalid_screen_preserves_values_and_keeps_closing_markup_inert() {
        let mut draft = lesson(Some(GeneratedLessonError::Invalid));
        draft.body = "</textarea><script>alert(1)</script>".into();
        let html = view! {
            <GeneratedLessonScreen locale=Locale::English draft=draft/>
        }
        .to_html();

        assert!(html.contains("role=\"alert\""));
        assert!(html.contains("&lt;/textarea&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("</textarea><script>"));
        assert!(!html.contains("<script>"));
    }
}
