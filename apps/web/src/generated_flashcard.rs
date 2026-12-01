use super::{Locale, textarea_text};
use leptos::prelude::*;

#[derive(Clone)]
pub struct GeneratedFlashcard {
    pub evidence_id: String,
    pub receipt_id: String,
    pub ordinal: u8,
    pub source_id: String,
    pub source_locale: String,
    pub source_revision: i32,
    pub source_title: String,
    pub quote: String,
    pub card_id: String,
    pub csrf: String,
    pub question: String,
    pub answer: String,
    pub target: i16,
    pub invalid: bool,
}

pub fn path(locale: Locale, evidence: &str, receipt: &str, ordinal: u8) -> String {
    format!(
        "/{}/library/evidence/{evidence}/generations/{receipt}/cards/{ordinal}",
        locale.code()
    )
}

#[component]
pub fn GeneratedFlashcardScreen(locale: Locale, draft: GeneratedFlashcard) -> impl IntoView {
    let GeneratedFlashcard {
        evidence_id,
        receipt_id,
        ordinal,
        source_id,
        source_locale,
        source_revision,
        source_title,
        quote,
        card_id,
        csrf,
        question,
        answer,
        target,
        invalid,
    } = draft;
    let action = path(locale, &evidence_id, &receipt_id, ordinal);
    let receipt_href = format!(
        "/{}/library/evidence/{evidence_id}/generations/{receipt_id}",
        locale.code()
    );
    let lesson_href = format!("/{source_locale}/lessons/{source_id}");
    let question = textarea_text(&question);
    let answer = textarea_text(&answer);

    view! {
        <article class="mistake-sheet generated-card-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=receipt_href.clone()>
                    {locale.text("Generated draft", "Rascunho gerado")}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Create review flashcard", "Criar cartão de revisão")}</span>
            </nav>
            <header class="mistake-heading compact">
                <h1>{locale.text("Create review flashcard", "Criar cartão de revisão")}</h1>
                <p>{locale.text(
                    "Turn this verified excerpt into one focused prompt for your review queue.",
                    "Transforme este trecho verificado em uma pergunta objetiva para sua fila de revisões.",
                )}</p>
            </header>
            {invalid.then(|| view! {
                <section class="mistake-notice error" role="alert">
                    <h2>{locale.text("Review the flashcard", "Revise o cartão")}</h2>
                    <p>{locale.text(
                        "Complete both fields and choose a retention target from 70 to 99.",
                        "Preencha os dois campos e escolha uma retenção entre 70 e 99.",
                    )}</p>
                </section>
            })}
            <div class="mistake-card-layout generated-card-layout">
                <aside class="mistake-card-context generated-card-source"
                    aria-labelledby="generated-card-source-title">
                    <p>{locale.text("Verified source", "Fonte verificada")}</p>
                    <h2 id="generated-card-source-title">{source_title}</h2>
                    <p class="generated-card-source-meta">
                        <a href=lesson_href>{locale.text("Open source lesson", "Abrir aula de origem")}</a>
                        <span>{format!(
                            "{} {source_revision}",
                            locale.text("Revision", "Revisão"),
                        )}</span>
                    </p>
                    <h3>{locale.text("Verified excerpt", "Trecho verificado")}</h3>
                    <blockquote><p>{quote}</p></blockquote>
                </aside>
                <section class="mistake-card-editor" aria-labelledby="generated-card-form-title">
                    <h2 id="generated-card-form-title">
                        {locale.text("Flashcard", "Cartão de revisão")}
                    </h2>
                    <p class="generated-card-edit-note">{locale.text(
                        "Review and edit this generated draft before saving it to your review queue.",
                        "Revise e edite este rascunho gerado antes de salvá-lo na sua fila de revisões.",
                    )}</p>
                    <form class="mistake-card-form" method="post" action=action>
                        <input type="hidden" name="id" value=card_id/>
                        <input type="hidden" name="csrf" value=csrf/>
                        <div class="mistake-field">
                            <label for="generated-card-question">
                                {locale.text("Question", "Pergunta")}
                            </label>
                            <textarea id="generated-card-question" name="question" rows="5"
                                maxlength="8000" required aria-invalid=invalid.then_some("true")>{question}</textarea>
                            <small>{locale.text(
                                "Use […] to mark the missing text, or write a question.",
                                "Use […] para marcar o trecho a lembrar ou escreva uma pergunta.",
                            )}</small>
                        </div>
                        <div class="mistake-field">
                            <label for="generated-card-answer">{locale.text("Answer", "Resposta")}</label>
                            <textarea id="generated-card-answer" name="answer" rows="8"
                                maxlength="32000" required aria-invalid=invalid.then_some("true")>{answer}</textarea>
                            <small>{locale.text(
                                "Keep the answer concise and supported by the verified excerpt.",
                                "Mantenha a resposta concisa e fundamentada no trecho verificado.",
                            )}</small>
                        </div>
                        <div class="mistake-field retention">
                            <label for="generated-card-target">{locale.text(
                                "Desired retention (%)",
                                "Retenção desejada (%)",
                            )}</label>
                            <input id="generated-card-target" type="number" name="target"
                                min="70" max="99" step="1" inputmode="numeric" value=target required
                                aria-invalid=invalid.then_some("true")/>
                            <small>{locale.text(
                                "Whole number from 70 to 99.",
                                "Número inteiro de 70 a 99.",
                            )}</small>
                        </div>
                        <button class="mistake-primary" type="submit">
                            {locale.text("Save to reviews", "Salvar nas revisões")}
                        </button>
                    </form>
                    <p class="generated-card-persistence-note">{locale.text(
                        "Once saved, the card stays in your reviews even if the generated draft is later deleted.",
                        "Depois de salvo, o cartão permanece nas suas revisões mesmo que o rascunho gerado seja excluído.",
                    )}</p>
                    <a class="mistake-card-back" href=receipt_href>
                        {locale.text("Back to generated draft", "Voltar ao rascunho gerado")}
                    </a>
                </section>
            </div>
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn flashcard(invalid: bool) -> GeneratedFlashcard {
        GeneratedFlashcard {
            evidence_id: "evidence-uuid".into(),
            receipt_id: "receipt-uuid".into(),
            ordinal: 2,
            source_id: "lesson-uuid".into(),
            source_locale: "en-US".into(),
            source_revision: 4,
            source_title: "Verify <publisher> digests".into(),
            quote: "Compare against the publisher's & signed value.".into(),
            card_id: "card-uuid".into(),
            csrf: "csrf-token".into(),
            question: "Which <digest> is trusted?".into(),
            answer: "Use the publisher's & signed digest.".into(),
            target: 90,
            invalid,
        }
    }

    #[test]
    fn path_uses_active_ui_locale_and_one_based_ordinal() {
        assert_eq!(
            path(Locale::Portuguese, "evidence", "receipt", 1),
            "/pt-BR/library/evidence/evidence/generations/receipt/cards/1"
        );
    }

    #[test]
    fn portuguese_screen_posts_native_form_and_keeps_source_locale() {
        let html = view! {
            <GeneratedFlashcardScreen locale=Locale::Portuguese draft=flashcard(false)/>
        }
        .to_html();

        for expected in [
            "action=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/cards/2\"",
            "href=\"/en-US/lessons/lesson-uuid\"",
            "name=\"id\" value=\"card-uuid\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "name=\"question\"",
            "maxlength=\"8000\"",
            "name=\"answer\"",
            "maxlength=\"32000\"",
            "name=\"target\"",
            "min=\"70\"",
            "max=\"99\"",
            "value=\"90\"",
            "Pergunta",
            "Resposta",
            "Retenção desejada (%)",
            "Salvar nas revisões",
            "Revisão 4",
            "Revise e edite este rascunho gerado",
            "o cartão permanece nas suas revisões",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("role=\"alert\""));
    }

    #[test]
    fn invalid_screen_preserves_values_and_keeps_closing_markup_inert() {
        let mut draft = flashcard(true);
        draft.question = "Kept question".into();
        draft.answer = "</textarea><script>alert(1)</script>".into();
        draft.target = 88;
        let html = view! {
            <GeneratedFlashcardScreen locale=Locale::English draft=draft/>
        }
        .to_html();

        for expected in [
            "role=\"alert\"",
            "Kept question",
            "value=\"88\"",
            "&lt;/textarea&gt;&lt;script&gt;alert(1)&lt;/script&gt;",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("</textarea><script>"));
        assert!(!html.contains("<script>"));
    }
}
