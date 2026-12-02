use super::Locale;
use learning_domain::authoring::is_https_reference;
use leptos::prelude::*;

#[derive(Clone)]
pub struct ReviewItem {
    pub program_id: String,
    pub program_name: String,
    pub edition_id: String,
    pub curriculum_version: String,
    pub lesson_id: String,
    pub revision: i32,
    pub language: String,
    pub title: String,
}

#[derive(Clone)]
pub struct ReviewQueue {
    pub items: Vec<ReviewItem>,
}

#[derive(Clone)]
pub struct Review {
    pub item: ReviewItem,
    pub objective: String,
    pub body: String,
    pub sources: Vec<String>,
    pub digest: String,
    pub approval: Option<String>,
    pub own_draft: bool,
    pub csrf: String,
    pub rationale: String,
    pub error: Option<EditorialError>,
    pub saved: bool,
    pub provenance: Option<super::generated_lesson::GeneratedLessonProvenance>,
}

#[derive(Clone)]
pub struct Listing {
    pub program_id: String,
    pub program_name: String,
    pub listed: bool,
    pub version: i64,
    pub approved_editions: i64,
    pub request_id: String,
    pub csrf: String,
    pub rationale: String,
    pub error: Option<EditorialError>,
    pub saved: bool,
}

#[derive(Clone)]
pub enum EditorialError {
    Invalid,
    Conflict,
    Stale,
    NeedsApproval,
    SelfReview,
}

fn queue_path(locale: Locale) -> String {
    format!("/{}/review", locale.code())
}

fn review_path(locale: Locale, item: &ReviewItem) -> String {
    format!(
        "/{}/review/programs/{}/lessons/{}",
        locale.code(),
        item.program_id,
        item.edition_id
    )
}

#[component]
pub fn ReviewQueueScreen(locale: Locale, queue: ReviewQueue) -> AnyView {
    view! {
        <article class="editorial-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}", locale.code())>{locale.text("Catalog", "Catálogo")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Editorial review", "Revisão editorial")}</span>
            </nav>
            <header class="editorial-heading">
                <p class="editorial-eyebrow">{locale.text("Independent review", "Revisão independente")}</p>
                <h1>{locale.text("Editorial review", "Revisão editorial")}</h1>
                <p>{locale.text(
                    "Inspect each saved edition and its official references before approving it.",
                    "Examine cada edição salva e suas referências oficiais antes de aprová-la.",
                )}</p>
            </header>

            <section class="editorial-queue" aria-labelledby="review-queue-title">
                <nav aria-label=locale.text("Editorial sections", "Seções editoriais")>
                    <a href=format!("/{}/review/questions", locale.code())>{locale.text("Review questions", "Revisar questões")}</a>
                    <a href=format!("/{}/review/scenarios", locale.code())>{locale.text("Review scenarios", "Revisar cenários")}</a>
                </nav>
                <h2 id="review-queue-title">{locale.text("Awaiting review", "Aguardando revisão")}</h2>
                {if queue.items.is_empty() {
                    view! { <p class="editorial-empty" role="status">{locale.text(
                        "No lesson editions are awaiting review.",
                        "Nenhuma edição de aula está aguardando revisão.",
                    )}</p> }.into_any()
                } else {
                    view! { <ul>{queue.items.into_iter().map(|item| {
                        let href = review_path(locale, &item);
                        view! { <li>
                            <div class="editorial-item-title">
                                <div>
                                    <span>{item.program_name}</span>
                                    <h3><a href=href>{item.title}</a></h3>
                                </div>
                                <span class="editorial-language">{item.language}</span>
                            </div>
                            <dl class="editorial-metadata">
                                <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{item.curriculum_version}</dd></div>
                                <div><dt>{locale.text("Lesson ID", "Identificador da aula")}</dt><dd>{item.lesson_id}</dd></div>
                                <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{item.revision}</dd></div>
                            </dl>
                        </li> }
                    }).collect_view()}</ul> }.into_any()
                }}
            </section>
        </article>
    }
    .into_any()
}

#[component]
pub fn ReviewScreen(locale: Locale, review: Review) -> AnyView {
    let Review {
        item,
        objective,
        body,
        sources,
        digest,
        approval,
        own_draft,
        csrf,
        rationale,
        error,
        saved,
        provenance,
    } = review;
    let action = review_path(locale, &item);
    let approved = approval.is_some();
    let can_approve = !approved && !own_draft;
    let safe_sources = sources
        .into_iter()
        .filter(|source| is_https_reference(source))
        .collect::<Vec<_>>();
    let error_message = error.as_ref().map(|error| match error {
        EditorialError::Invalid => locale.text(
            "Enter a review rationale before approving this edition.",
            "Informe uma justificativa antes de aprovar esta edição.",
        ),
        EditorialError::Conflict => locale.text(
            "This edition was reviewed by someone else. Reload the review queue.",
            "Esta edição foi revisada por outra pessoa. Recarregue a fila de revisão.",
        ),
        EditorialError::Stale => locale.text(
            "The edition no longer matches the material inspected. Reload it before reviewing.",
            "A edição não corresponde mais ao material examinado. Recarregue-a antes de revisar.",
        ),
        EditorialError::SelfReview => locale.text(
            "Authors cannot approve their own lesson drafts.",
            "Autores não podem aprovar os próprios rascunhos de aula.",
        ),
        EditorialError::NeedsApproval => locale.text(
            "This edition is not eligible for approval.",
            "Esta edição não está qualificada para aprovação.",
        ),
    });
    let material = view! {
        <section class="editorial-material" aria-labelledby="review-content-title">
            <h2 id="review-content-title">{locale.text("Lesson content", "Conteúdo da aula")}</h2>
            <div class="editorial-copy lesson-copy">
                {super::lesson_text::render_lesson_text(&body, locale, &item.edition_id)}
            </div>
            <div class="editorial-references">
                <h3>{locale.text("References", "Referências")}</h3>
                <ul>{safe_sources.into_iter().map(|source| {
                    let href = source.clone();
                    view! { <li><a href=href rel="noreferrer">{source}</a></li> }
                }).collect_view()}</ul>
            </div>
            {provenance.map(|provenance| {
                super::generated_lesson::provenance_panel(
                    locale,
                    provenance,
                    "editorial-generation-origin-title",
                )
            })}
        </section>
    }
    .into_any();
    let decision = view! {
        <aside class="editorial-decision" aria-labelledby="review-decision-title">
            <h2 id="review-decision-title">{locale.text("Review decision", "Decisão da revisão")}</h2>
            {approval.map(|rationale| view! {
                <p class="editorial-state approved" role="status">
                    <strong>{locale.text("Approved", "Aprovada")}</strong>
                    <span>{locale.text("Review rationale", "Justificativa da revisão")}</span>
                    <p>{rationale}</p>
                </p>
            })}
            {(own_draft && !approved).then(|| view! {
                <p class="editorial-restriction">
                    <strong>{locale.text("Independent reviewer required", "Revisor independente necessário")}</strong>
                    <span>{locale.text(
                        "You authored this draft, so another editor must approve it.",
                        "Você criou este rascunho; outra pessoa deve aprová-lo.",
                    )}</span>
                </p>
            })}
            {saved.then(|| view! {
                <p class="form-notice success" role="status">
                    <strong>{locale.text("Review approved.", "Revisão aprovada.")}</strong>
                </p>
            })}
            {error_message.map(|message| view! {
                <p id="editorial-error" class="form-notice error" role="alert">{message}</p>
            })}
            {can_approve.then(|| view! {
                <form class="editorial-form" method="post" action=action>
                    <input type="hidden" name="digest" value=digest/>
                    <input type="hidden" name="csrf" value=csrf/>
                    <div class="editorial-field">
                        <label for="review-rationale">{locale.text("Rationale", "Justificativa")}</label>
                        <textarea id="review-rationale" name="rationale" required rows="6" maxlength="2000"
                            aria-invalid=error.is_some().then_some("true")
                            aria-describedby=error.is_some().then_some("editorial-error")>
                            {crate::textarea_text(&rationale)}
                        </textarea>
                        <small>{locale.text(
                            "Record why this exact edition is ready for learners.",
                            "Registre por que esta edição exata está pronta para os estudantes.",
                        )}</small>
                    </div>
                    <button class="editorial-primary" type="submit">
                        {locale.text("Approve review", "Aprovar revisão")}
                    </button>
                </form>
            })}
        </aside>
    }
    .into_any();

    view! {
        <article class="editorial-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=queue_path(locale)>{locale.text("Editorial review", "Revisão editorial")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{item.title.clone()}</span>
            </nav>
            <header class="editorial-heading compact">
                <p class="editorial-eyebrow">{item.program_name}</p>
                <h1>{item.title}</h1>
                <dl class="editorial-metadata heading-meta">
                    <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{item.curriculum_version}</dd></div>
                    <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{objective}</dd></div>
                    <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{item.language}</dd></div>
                    <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{item.revision}</dd></div>
                </dl>
            </header>
            <div class="editorial-review-layout">
                {material}
                {decision}
            </div>
        </article>
    }
    .into_any()
}

#[component]
pub fn ListingScreen(locale: Locale, listing: Listing) -> AnyView {
    let Listing {
        program_id,
        program_name,
        listed,
        version,
        approved_editions,
        request_id,
        csrf,
        rationale,
        error,
        saved,
    } = listing;
    let action = format!("/{}/admin/programs/{program_id}/listing", locale.code());
    let desired = (!listed).to_string();
    let error_message = error.as_ref().map(|error| match error {
        EditorialError::Invalid => locale.text(
            "Enter a rationale for this catalog visibility change.",
            "Informe uma justificativa para esta alteração de visibilidade no catálogo.",
        ),
        EditorialError::Conflict | EditorialError::Stale => locale.text(
            "Catalog visibility changed since this page loaded. Reload before trying again.",
            "A visibilidade no catálogo mudou desde que esta página foi carregada. Recarregue antes de tentar novamente.",
        ),
        EditorialError::NeedsApproval => locale.text(
            "Approve at least one lesson edition before publishing this program.",
            "Aprove pelo menos uma edição de aula antes de publicar este programa.",
        ),
        EditorialError::SelfReview => locale.text(
            "This account cannot change catalog visibility.",
            "Esta conta não pode alterar a visibilidade no catálogo.",
        ),
    });

    view! {
        <article class="editorial-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/admin/programs", locale.code())>{locale.text("Programs", "Programas")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{program_name.clone()}</span>
            </nav>
            <header class="editorial-heading compact">
                <p class="editorial-eyebrow">{locale.text("Catalog visibility", "Visibilidade no catálogo")}</p>
                <h1>{program_name}</h1>
                <p>{locale.text(
                    "Publishing controls whether learners can discover this program and its approved editions.",
                    "A publicação controla se os estudantes podem encontrar este programa e suas edições aprovadas.",
                )}</p>
            </header>

            <div class="editorial-listing-layout">
                <section class="editorial-visibility" aria-labelledby="visibility-title">
                    <h2 id="visibility-title">{locale.text("Current visibility", "Visibilidade atual")}</h2>
                    <p class="editorial-state" data-listed=listed.to_string()>
                        <strong>{if listed {
                            locale.text("Published in the catalog", "Publicado no catálogo")
                        } else {
                            locale.text("Not published", "Não publicado")
                        }}</strong>
                        <span>{if listed {
                            locale.text(
                                "Learners can discover the program and its approved editions.",
                                "Os estudantes podem encontrar o programa e suas edições aprovadas.",
                            )
                        } else {
                            locale.text(
                                "The program and its editions are hidden from learner discovery.",
                                "O programa e suas edições estão ocultos da busca dos estudantes.",
                            )
                        }}</span>
                    </p>
                    <div class="editorial-availability">
                        <strong>{approved_editions}</strong>
                        <span>{if approved_editions == 1 {
                            locale.text("approved lesson edition", "edição de aula aprovada")
                        } else {
                            locale.text("approved lesson editions", "edições de aula aprovadas")
                        }}</span>
                    </div>
                    {(!listed && approved_editions == 0).then(|| view! {
                        <p>{locale.text(
                            "Approve at least one lesson edition before publishing.",
                            "Aprove ao menos uma edição de aula antes de publicar.",
                        )}</p>
                    })}
                </section>

                <section class="editorial-listing-form" aria-labelledby="listing-decision-title">
                    <h2 id="listing-decision-title">{locale.text("Change visibility", "Alterar visibilidade")}</h2>
                    {saved.then(|| view! {
                        <p class="form-notice success" role="status">
                            <strong>{locale.text("Catalog visibility confirmed.", "Visibilidade no catálogo confirmada.")}</strong>
                        </p>
                    })}
                    {error_message.map(|message| view! {
                        <p id="editorial-error" class="form-notice error" role="alert">{message}</p>
                    })}
                    <form class="editorial-form" method="post" action=action>
                        <input type="hidden" name="version" value=version/>
                        <input type="hidden" name="request_id" value=request_id/>
                        <input type="hidden" name="listed" value=desired/>
                        <input type="hidden" name="csrf" value=csrf/>
                        <div class="editorial-field">
                            <label for="listing-rationale">{locale.text("Rationale", "Justificativa")}</label>
                            <textarea id="listing-rationale" name="rationale" required rows="6" maxlength="2000"
                                aria-invalid=error.is_some().then_some("true")
                                aria-describedby=error.is_some().then_some("editorial-error")>
                                {crate::textarea_text(&rationale)}
                            </textarea>
                            <small>{locale.text(
                                "Record why this visibility change is appropriate now.",
                                "Registre por que esta alteração de visibilidade é adequada neste momento.",
                            )}</small>
                        </div>
                        <button class="editorial-primary" type="submit">
                            {if listed {
                                locale.text("Withdraw from catalog", "Retirar do catálogo")
                            } else {
                                locale.text("Publish in catalog", "Publicar no catálogo")
                            }}
                        </button>
                    </form>
                </section>
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn item() -> ReviewItem {
        ReviewItem {
            program_id: "security-course".into(),
            program_name: "Security course".into(),
            edition_id: "edition-uuid".into(),
            curriculum_version: "2026.1".into(),
            lesson_id: "binary-integrity".into(),
            revision: 2,
            language: "pt-BR".into(),
            title: "Integridade de binários".into(),
        }
    }

    fn review() -> Review {
        Review {
            item: item(),
            objective: "setup-5".into(),
            body: "Texto <seguro>.".into(),
            sources: vec![
                "https://kubernetes.io/docs/".into(),
                "https://name@example.com/private".into(),
            ],
            digest: "exact-digest".into(),
            approval: None,
            own_draft: false,
            csrf: "csrf-token".into(),
            rationale: "Evidence checked".into(),
            error: None,
            saved: false,
            provenance: Some(super::super::generated_lesson::GeneratedLessonProvenance {
                text: "Generated <claim>".into(),
                quote: "Verified & excerpt".into(),
                title: "Source edition".into(),
                source_id: "source-edition".into(),
                locale: "en-US".into(),
                content_hash: "source-proof".into(),
                model_id: "local-model".into(),
                model_digest: "model-proof".into(),
                receipt_id: "private-receipt".into(),
                revision: 3,
                ordinal: 2,
            }),
        }
    }

    #[test]
    fn review_posts_exact_edition_tokens_and_only_safe_references() {
        let html = view! { <ReviewScreen locale=Locale::Portuguese review=review()/> }.to_html();
        assert!(
            html.contains("action=\"/pt-BR/review/programs/security-course/lessons/edition-uuid\"")
        );
        assert!(html.contains("name=\"digest\" value=\"exact-digest\""));
        assert!(html.contains("name=\"csrf\" value=\"csrf-token\""));
        assert!(html.contains("name=\"rationale\""));
        assert!(html.contains("Aprovar revisão"));
        assert!(html.contains("rel=\"noreferrer\""));
        assert!(html.contains("Texto &lt;seguro&gt;."));
        assert!(!html.contains("name@example.com"));
        assert!(html.contains("Origem do rascunho gerado"));
        assert!(html.contains("Generated &lt;claim&gt;"));
        assert!(html.contains("Verified &amp; excerpt"));
        assert!(html.contains("href=\"/en-US/lessons/source-edition\""));
        assert!(html.contains("local-model"));
        assert!(!html.contains("private-receipt"));
    }

    #[test]
    fn own_draft_cannot_render_an_approval_form() {
        let mut review = review();
        review.own_draft = true;
        let html = view! { <ReviewScreen locale=Locale::English review/> }.to_html();
        assert!(html.contains("another editor must approve it"));
        assert!(!html.contains("name=\"digest\""));
        assert!(!html.contains("Approve review"));
    }

    #[test]
    fn listing_posts_opposite_visibility_with_concurrency_tokens() {
        let html = view! { <ListingScreen locale=Locale::Portuguese listing=Listing {
            program_id: "security-course".into(), program_name: "Security course".into(), listed: false,
            version: 7, approved_editions: 3, request_id: "request-uuid".into(), csrf: "csrf-token".into(),
            rationale: String::new(), error: None, saved: false,
        }/> }.to_html();
        for expected in [
            "name=\"version\" value=\"7\"",
            "name=\"request_id\" value=\"request-uuid\"",
            "name=\"listed\" value=\"true\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "Publicar no catálogo",
            "3",
            "edições de aula aprovadas",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }
}
