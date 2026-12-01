use super::Locale;
use leptos::prelude::*;

#[derive(Clone)]
pub struct GeneratedDiagram {
    pub evidence_id: String,
    pub receipt_id: String,
    pub ordinal: u8,
    pub source_id: String,
    pub source_locale: String,
    pub source_title: String,
    pub source_revision: i32,
    pub claim: String,
    pub quote: String,
    pub request_id: String,
    pub csrf: String,
    pub excalidraw: bool,
    pub drawio: bool,
    pub conflict: Option<String>,
}

pub fn path(locale: Locale, evidence: &str, receipt: &str, ordinal: u8) -> String {
    format!(
        "/{}/library/evidence/{evidence}/generations/{receipt}/diagrams/{ordinal}",
        locale.code()
    )
}

#[component]
pub fn GeneratedDiagramScreen(locale: Locale, draft: GeneratedDiagram) -> impl IntoView {
    let GeneratedDiagram {
        evidence_id,
        receipt_id,
        ordinal,
        source_id,
        source_locale,
        source_title,
        source_revision,
        claim,
        quote,
        request_id,
        csrf,
        excalidraw,
        drawio,
        conflict,
    } = draft;
    let action = path(locale, &evidence_id, &receipt_id, ordinal);
    let receipt_href = format!(
        "/{}/library/evidence/{evidence_id}/generations/{receipt_id}",
        locale.code()
    );
    let lesson_href = format!("/{source_locale}/lessons/{source_id}");
    let conflict = match conflict.as_deref() {
        Some("excalidraw") => Some(("Excalidraw", format!("{lesson_href}/diagrams/excalidraw"))),
        Some("drawio") => Some(("Draw.io", format!("{lesson_href}/diagrams/drawio"))),
        _ => None,
    };

    view! {
        <article class="generated-diagram-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=receipt_href.clone()>
                    {locale.text("Generated draft", "Rascunho gerado")}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Create evidence map", "Criar mapa de evidências")}</span>
            </nav>
            <header class="generated-diagram-heading">
                <h1>{locale.text("Create evidence map", "Criar mapa de evidências")}</h1>
                <p>{locale.text(
                    "Turn a draft claim and its verified excerpt into an editable diagram.",
                    "Transforme uma afirmação do rascunho e seu trecho verificado em um diagrama editável.",
                )}</p>
            </header>
            {conflict.map(|(provider, href)| view! {
                <section class="generated-diagram-conflict" role="alert"
                    aria-labelledby="generated-diagram-conflict-title">
                    <h2 id="generated-diagram-conflict-title">
                        {locale.text("Diagram already exists", "O diagrama já existe")}
                    </h2>
                    <p>
                        {locale.text(
                            "This source already has a personal diagram in this format. Open ",
                            "Esta fonte já tem um diagrama pessoal neste formato. Abra ",
                        )}
                        <a href=href>{provider}</a>
                        {locale.text(
                            " without replacing it, or choose another available format.",
                            " sem substituí-lo ou escolha outro formato disponível.",
                        )}
                    </p>
                </section>
            })}
            <div class="generated-diagram-layout">
                <section class="generated-diagram-preview"
                    aria-labelledby="generated-diagram-preview-title">
                    <header>
                        <h2 id="generated-diagram-preview-title">
                            {locale.text("Preview", "Prévia")}
                        </h2>
                    </header>
                    <div class="generated-diagram-flow">
                        <article class="generated-diagram-node claim-node">
                            <p>{locale.text("Draft claim", "Afirmação do rascunho")}</p>
                            <h3>{claim}</h3>
                        </article>
                        <p class="generated-diagram-connector">
                            <span>{locale.text("cites", "cita")}</span>
                        </p>
                        <article class="generated-diagram-node excerpt-node">
                            <p>{locale.text("Verified excerpt", "Trecho verificado")}</p>
                            <blockquote cite=lesson_href.clone()><p>{quote}</p></blockquote>
                            <footer>
                                <a href=lesson_href>{source_title}</a>
                                <span>{format!(
                                    "{} {source_revision}",
                                    locale.text("Revision", "Revisão"),
                                )}</span>
                            </footer>
                        </article>
                    </div>
                </section>
                <aside class="generated-diagram-create"
                    aria-labelledby="generated-diagram-create-title">
                    <h2 id="generated-diagram-create-title">
                        {locale.text("Choose an editor", "Escolha um editor")}
                    </h2>
                    {if excalidraw || drawio {
                        view! {
                            <form class="generated-diagram-form" method="post" action=action>
                                <input type="hidden" name="request_id" value=request_id/>
                                <input type="hidden" name="csrf" value=csrf/>
                                <div class="generated-diagram-provider-actions">
                                    {excalidraw.then(|| view! {
                                        <button type="submit" name="provider" value="excalidraw">
                                            {locale.text("Open in Excalidraw", "Abrir no Excalidraw")}
                                        </button>
                                    })}
                                    {drawio.then(|| view! {
                                        <button type="submit" name="provider" value="drawio">
                                            {locale.text("Open in Draw.io", "Abrir no Draw.io")}
                                        </button>
                                    })}
                                </div>
                            </form>
                        }.into_any()
                    } else {
                        view! {
                            <p class="generated-diagram-unavailable" role="status">
                                {locale.text(
                                    "No diagram editor is configured right now.",
                                    "Nenhum editor de diagramas está configurado no momento.",
                                )}
                            </p>
                        }.into_any()
                    }}
                    <p class="generated-diagram-safety-note">{locale.text(
                        "The map uses an empty drawing slot and stays in your lesson workspace if the draft is deleted.",
                        "O mapa ocupa um espaço vazio e permanece nos diagramas da aula se o rascunho for excluído.",
                    )}</p>
                    <a class="generated-diagram-back" href=receipt_href>
                        {locale.text("Back to generated draft", "Voltar ao rascunho gerado")}
                    </a>
                </aside>
            </div>
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn diagram() -> GeneratedDiagram {
        GeneratedDiagram {
            evidence_id: "evidence-uuid".into(),
            receipt_id: "receipt-uuid".into(),
            ordinal: 2,
            source_id: "lesson-uuid".into(),
            source_locale: "en-US".into(),
            source_title: "Verify <publisher> digests".into(),
            source_revision: 4,
            claim: "Trust the publisher's <digest>.".into(),
            quote: "Compare against the publisher's & signed value.".into(),
            request_id: "request-uuid".into(),
            csrf: "csrf-token".into(),
            excalidraw: true,
            drawio: true,
            conflict: None,
        }
    }

    #[test]
    fn path_uses_active_ui_locale_and_one_based_ordinal() {
        assert_eq!(
            path(Locale::Portuguese, "evidence", "receipt", 1),
            "/pt-BR/library/evidence/evidence/generations/receipt/diagrams/1"
        );
    }

    #[test]
    fn portuguese_screen_posts_native_provider_buttons_and_keeps_source_locale() {
        let html = view! {
            <GeneratedDiagramScreen locale=Locale::Portuguese draft=diagram()/>
        }
        .to_html();

        for expected in [
            "action=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/diagrams/2\"",
            "href=\"/en-US/lessons/lesson-uuid\"",
            "name=\"request_id\" value=\"request-uuid\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "name=\"provider\" value=\"excalidraw\"",
            "name=\"provider\" value=\"drawio\"",
            "Abrir no Excalidraw",
            "Abrir no Draw.io",
            "Afirmação do rascunho",
            "cita",
            "Trecho verificado",
            "Revisão 4",
            "ocupa um espaço vazio",
            "permanece nos diagramas da aula se o rascunho for excluído",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("role=\"alert\""));
    }

    #[test]
    fn conflict_links_only_a_trusted_provider_without_hiding_other_formats() {
        let mut draft = diagram();
        draft.conflict = Some("drawio".into());
        let html = view! {
            <GeneratedDiagramScreen locale=Locale::English draft=draft/>
        }
        .to_html();

        for expected in [
            "role=\"alert\"",
            "href=\"/en-US/lessons/lesson-uuid/diagrams/drawio\"",
            ">Draw.io</a>",
            "Open in Excalidraw",
            "Open in Draw.io",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn unavailable_screen_is_meaningful_and_generated_copy_remains_inert() {
        let mut draft = diagram();
        draft.excalidraw = false;
        draft.drawio = false;
        draft.claim = "</h3><script>alert(1)</script>".into();
        draft.conflict = Some("<script>".into());
        let html = view! {
            <GeneratedDiagramScreen locale=Locale::English draft=draft/>
        }
        .to_html();

        assert!(html.contains("No diagram editor is configured right now."));
        assert!(html.contains("&lt;/h3&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("name=\"provider\""));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("<script>"));
    }
}
