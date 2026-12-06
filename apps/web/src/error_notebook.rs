use super::Locale;
use learning_domain::practical::PracticalAssessment;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct MistakeIndex {
    pub entries: Vec<MistakeSummary>,
    pub next: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MistakeSummary {
    pub id: String,
    pub source_kind: String,
    pub question: String,
    pub category: String,
    pub saved_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MistakeDetail {
    pub id: String,
    pub source_kind: String,
    pub source_attempt: String,
    pub source_ordinal: i32,
    pub source_locale: String,
    pub question: String,
    pub selected_answer: String,
    pub correct_answer: String,
    pub feedback: String,
    #[serde(default)]
    pub practical: Option<PracticalAssessment>,
    pub source_urls: Vec<String>,
    pub program_id: String,
    pub curriculum_version: String,
    pub objective_id: String,
    pub item_id: String,
    pub item_revision: i32,
    pub category: String,
    pub note: String,
    pub revision: i32,
    pub saved_at: String,
    pub evidence_at: String,
    pub csrf: String,
    pub notice: Option<MistakeNotice>,
    pub draft: Option<MistakeDraft>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MistakeDraft {
    pub category: String,
    pub note: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MistakeCardDraft {
    pub entry_id: String,
    pub card_id: String,
    pub title: String,
    pub question: String,
    pub answer: String,
    pub csrf: String,
    pub target: i16,
    pub invalid: bool,
    pub practical: bool,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum MistakeNotice {
    Saved,
    Stale,
    Invalid,
}

const CATEGORIES: [(&str, &str, &str); 6] = [
    ("unclassified", "Not classified", "Não classificado"),
    ("concept", "Concept", "Conceito"),
    ("interpretation", "Interpretation", "Interpretação"),
    ("procedure", "Procedure", "Procedimento"),
    ("attention", "Attention", "Atenção"),
    ("other", "Other", "Outro"),
];

fn category_label(locale: Locale, category: &str) -> String {
    CATEGORIES
        .iter()
        .find(|(value, _, _)| *value == category)
        .map(|(_, english, portuguese)| locale.text(english, portuguese).to_owned())
        .unwrap_or_else(|| locale.text("Not classified", "Não classificado").to_owned())
}

fn source_label(locale: Locale, source_kind: &str) -> &'static str {
    match source_kind {
        "practice" => locale.text("Practice question", "Questão de prática"),
        "exam" => locale.text("Practice exam", "Simulado"),
        "lab" => locale.text("Laboratory", "Laboratório"),
        "notebook" => locale.text("Question notebook", "Caderno de questões"),
        _ => locale.text("Learning activity", "Atividade de aprendizagem"),
    }
}

fn notice_view(locale: Locale, notice: Option<MistakeNotice>) -> Option<AnyView> {
    notice.map(|notice| {
        let (class, role, title, message) = match notice {
            MistakeNotice::Saved => (
                "mistake-notice success",
                "status",
                locale.text("Note saved", "Anotação salva"),
                locale.text(
                    "Your classification and note are up to date.",
                    "A classificação e a anotação estão atualizadas.",
                ),
            ),
            MistakeNotice::Stale => (
                "mistake-notice error",
                "alert",
                locale.text(
                    "The note changed in another session.",
                    "A anotação mudou em outra sessão.",
                ),
                locale.text(
                    "The latest saved version is shown below. Your draft remains in the form so you can compare it and save again.",
                    "A versão salva mais recente aparece abaixo. Seu rascunho permanece no formulário para você comparar e salvar novamente.",
                ),
            ),
            MistakeNotice::Invalid => (
                "mistake-notice error",
                "alert",
                locale.text("Review the note", "Revise a anotação"),
                locale.text(
                    "Choose a valid classification and keep the note within 4,000 characters.",
                    "Escolha uma classificação válida e mantenha a anotação em até 4.000 caracteres.",
                ),
            ),
        };
        view! {
            <section class=class role=role>
                <h2>{title}</h2>
                <p>{message}</p>
            </section>
        }
        .into_any()
    })
}

#[component]
pub fn MistakeIndexScreen(locale: Locale, index: MistakeIndex) -> AnyView {
    view! {
        <article class="mistake-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}", locale.code())>{locale.text("Catalog", "Catálogo")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Error notebook", "Caderno de erros")}</span>
            </nav>
            <header class="mistake-heading">
                <h1>{locale.text("Error notebook", "Caderno de erros")}</h1>
                <p>{locale.text(
                    "Reopen your saved answers to review the feedback and your notes.",
                    "Reabra as respostas que você salvou para consultar o feedback e suas anotações.",
                )}</p>
            </header>
            <section class="mistake-index" aria-labelledby="mistake-entries-title">
                <h2 id="mistake-entries-title">{locale.text("Saved mistakes", "Erros salvos")}</h2>
                {if index.entries.is_empty() {
                    view! { <p class="mistake-empty" role="status">{locale.text(
                        "Your notebook is empty. Save an incorrect reviewed answer to add the evidence here.",
                        "Seu caderno está vazio. Salve uma resposta incorreta revisada para adicionar a evidência aqui.",
                    )}</p> }.into_any()
                } else {
                    view! { <ol class="mistake-list">{index.entries.into_iter().map(|entry| {
                        let href = format!("/{}/mistakes/{}", locale.code(), entry.id);
                        let source = source_label(locale, &entry.source_kind);
                        let category = category_label(locale, &entry.category);
                        view! { <li>
                            <div class="mistake-entry-copy">
                                <span>{source}</span>
                                <h3><a href=href>{entry.question}</a></h3>
                            </div>
                            <dl>
                                <div><dt>{locale.text("Classification", "Classificação")}</dt><dd>{category}</dd></div>
                                <div><dt>{locale.text("Saved", "Salvo")}</dt>
                                    <dd><time datetime=entry.saved_at.clone()>{entry.saved_at.clone()}</time></dd></div>
                            </dl>
                        </li> }
                    }).collect_view()}</ol> }.into_any()
                }}
                {index.next.map(|next| view! {
                    <a class="mistake-next" href=format!("/{}/mistakes?before={next}", locale.code())>
                        {locale.text("Older entries", "Entradas anteriores")}
                    </a>
                })}
            </section>
        </article>
    }
    .into_any()
}

#[component]
pub fn MistakeDetailScreen(locale: Locale, detail: MistakeDetail) -> AnyView {
    let source_href = match detail.source_kind.as_str() {
        "practice" => format!(
            "/{}/assessments/{}",
            detail.source_locale, detail.source_attempt
        ),
        "exam" => format!("/{}/exams/{}", locale.code(), detail.source_attempt),
        "lab" => format!("/{}/labs/{}", locale.code(), detail.source_attempt),
        "notebook" => format!(
            "/{}/questions/{}?item={}",
            locale.code(),
            detail.source_attempt,
            detail.source_ordinal
        ),
        _ => format!("/{}/mistakes", locale.code()),
    };
    let is_practical = detail.practical.is_some();
    let source_name = source_label(locale, &detail.source_kind);
    let stored_category = category_label(locale, &detail.category);
    let MistakeDraft {
        category: draft_category,
        note: draft_note,
    } = detail.draft.unwrap_or_else(|| MistakeDraft {
        category: detail.category.clone(),
        note: detail.note.clone(),
    });
    let draft_note = super::textarea_text(&draft_note);
    let invalid = matches!(detail.notice, Some(MistakeNotice::Invalid));
    let stale = matches!(detail.notice, Some(MistakeNotice::Stale));
    let safe_sources = detail
        .source_urls
        .into_iter()
        .filter(|url| url.starts_with("https://"))
        .collect::<Vec<_>>();
    let action = format!("/{}/mistakes/{}", locale.code(), detail.id);
    let index_href = format!("/{}/mistakes", locale.code());
    let card_href = format!("/{}/mistakes/{}/cards/new", locale.code(), detail.id);

    let assessment = match detail.practical {
        Some(practical) => {
            let unmet_count = practical.unmet.len();
            view! { <>
                <section class="mistake-practical-summary" aria-labelledby="mistake-practical-score-title">
                    <div>
                        <h3 id="mistake-practical-score-title">{locale.text("Practical score", "Pontuação prática")}</h3>
                        <p class="mistake-practical-score"><strong>{practical.score}</strong><span>{format!("/{}", practical.maximum)}</span></p>
                    </div>
                    <p>{if locale == Locale::Portuguese {
                        format!("{unmet_count} de {} critérios precisam de revisão", practical.criteria_total)
                    } else {
                        format!("{unmet_count} of {} criteria need review", practical.criteria_total)
                    }}</p>
                </section>
                <section class="mistake-unmet-criteria" aria-labelledby="mistake-unmet-title">
                    <h3 id="mistake-unmet-title">{locale.text("Unmet criteria", "Critérios não atendidos")}</h3>
                    <ol>{practical.unmet.into_iter().map(|criterion| view! {
                        <li data-criterion-ordinal=criterion.ordinal>
                            <div>
                                <span>{format!("{} {}", locale.text("Criterion", "Critério"), criterion.ordinal)}</span>
                                <code>{criterion.path}</code>
                            </div>
                            <strong>{format!("{}/{} {}", criterion.earned, criterion.possible,
                                locale.text("points", "pontos"))}</strong>
                        </li>
                    }).collect_view()}</ol>
                </section>
            </> }.into_any()
        }
        None => view! { <>
            <div class="mistake-answer-grid">
                <section>
                    <h3>{locale.text("Your answer", "Sua resposta")}</h3>
                    <p>{detail.selected_answer}</p>
                </section>
                <section class="correct">
                    <h3>{locale.text("Correct answer", "Resposta correta")}</h3>
                    <p>{detail.correct_answer}</p>
                </section>
            </div>
            {(!detail.feedback.is_empty()).then(|| view! {
                <section class="mistake-feedback">
                    <h3>{locale.text("Feedback", "Feedback")}</h3>
                    <p>{crate::lesson_text::rich_text(&detail.feedback)}</p>
                </section>
            })}
        </> }
        .into_any(),
    };

    let evidence = view! {
        <section class="mistake-evidence" aria-labelledby="mistake-evidence-title">
            <p class="mistake-source-kind">{source_name}</p>
            <h2 id="mistake-evidence-title">{detail.question}</h2>
            {assessment}
            {(!safe_sources.is_empty()).then(|| view! {
                <section class="mistake-sources">
                    <h3>{locale.text("References", "Referências")}</h3>
                    <ul>{safe_sources.into_iter().map(|url| {
                        let href = url.clone();
                        view! { <li><a href=href rel="noreferrer">{url}</a></li> }
                    }).collect_view()}</ul>
                </section>
            })}
            <dl class="mistake-provenance">
                <div><dt>{locale.text("Program", "Programa")}</dt><dd>{detail.program_id}</dd></div>
                <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{detail.curriculum_version}</dd></div>
                {(!detail.objective_id.is_empty()).then(|| view! {
                    <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{detail.objective_id}</dd></div>
                })}
                {if is_practical {
                    view! { <>
                        <div><dt>{locale.text("Scenario", "Cenário")}</dt><dd>{detail.item_id}</dd></div>
                        <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{detail.item_revision}</dd></div>
                    </> }.into_any()
                } else {
                    view! { <>
                        <div><dt>{locale.text("Item", "Item")}</dt><dd>{format!("{} · r{}", detail.item_id, detail.item_revision)}</dd></div>
                        <div><dt>{locale.text("Source question", "Questão de origem")}</dt><dd>{detail.source_ordinal}</dd></div>
                    </> }.into_any()
                }}
                <div><dt>{locale.text("Attempt date", "Data da tentativa")}</dt>
                    <dd><time datetime=detail.evidence_at.clone()>{detail.evidence_at.clone()}</time></dd></div>
                <div><dt>{locale.text("Saved to notebook", "Registrado no caderno")}</dt>
                    <dd><time datetime=detail.saved_at.clone()>{detail.saved_at.clone()}</time></dd></div>
            </dl>
            <div class="mistake-evidence-actions">
                <a class="mistake-source-link" href=source_href>{locale.text("Return to source", "Voltar à origem")}</a>
                <a class="mistake-card-link" href=card_href>{locale.text(
                    "Create review flashcard",
                    "Criar cartão de revisão",
                )}</a>
            </div>
        </section>
    }.into_any();

    let editor = view! {
        <aside class="mistake-editor" aria-labelledby="mistake-editor-title">
            <h2 id="mistake-editor-title">{locale.text("Review note", "Revisar anotação")}</h2>
            {stale.then(|| view! { <section class="mistake-current-note" aria-labelledby="mistake-current-title">
                <h3 id="mistake-current-title">{locale.text("Saved note", "Anotação salva")}</h3>
                <p class="mistake-current-category">{stored_category}</p>
                <p>{if detail.note.is_empty() {
                    locale.text("No saved note yet.", "Ainda não há anotação salva.")
                } else {
                    &detail.note
                }}</p>
            </section> })}
            <form class="mistake-form" method="post" action=action>
                <input type="hidden" name="revision" value=detail.revision/>
                <input type="hidden" name="csrf" value=detail.csrf/>
                <div class="mistake-field">
                    <label for="mistake-category">{locale.text("Classification", "Classificação")}</label>
                    <select id="mistake-category" name="category" aria-invalid=invalid.then_some("true")>
                        {CATEGORIES.into_iter().map(|(value, english, portuguese)| view! {
                            <option value=value selected=draft_category == value>{locale.text(english, portuguese)}</option>
                        }).collect_view()}
                    </select>
                </div>
                <div class="mistake-field">
                    <label for="mistake-note">{locale.text("Notes", "Anotações")}</label>
                    <textarea id="mistake-note" name="note" rows="10" maxlength="4000"
                        aria-describedby="mistake-note-hint" aria-invalid=invalid.then_some("true")>{draft_note}</textarea>
                    <small id="mistake-note-hint">{locale.text(
                        "Up to 4,000 characters. Record what you will check or do differently next time.",
                        "Até 4.000 caracteres. Registre o que você verificará ou fará diferente na próxima vez.",
                    )}</small>
                </div>
                <button class="mistake-primary" type="submit">{locale.text("Save note", "Salvar anotação")}</button>
            </form>
        </aside>
    }.into_any();

    view! {
        <article class="mistake-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=index_href>{locale.text("Error notebook", "Caderno de erros")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Review mistake", "Revisar erro")}</span>
            </nav>
            <header class="mistake-heading compact">
                <h1>{locale.text("Review mistake", "Revisar erro")}</h1>
            </header>
            {notice_view(locale, detail.notice)}
            <div class="mistake-detail-layout">{evidence}{editor}</div>
        </article>
    }
    .into_any()
}

#[component]
pub fn MistakeCardScreen(locale: Locale, draft: MistakeCardDraft) -> AnyView {
    let MistakeCardDraft {
        entry_id,
        card_id,
        title,
        question,
        answer,
        csrf,
        target,
        invalid,
        practical,
    } = draft;
    let question = super::textarea_text(&question);
    let answer = super::textarea_text(&answer);
    let action = format!("/{}/mistakes/{entry_id}/cards/new", locale.code());
    let detail_href = format!("/{}/mistakes/{entry_id}", locale.code());

    let context = if practical {
        view! {
            <aside class="mistake-card-context practical" aria-labelledby="mistake-card-context-title">
                <p>{locale.text("Laboratory evidence", "Evidência do laboratório")}</p>
                <h2 id="mistake-card-context-title">{title}</h2>
                <h3>{locale.text("Write from the evidence", "Escreva a partir da evidência")}</h3>
                <p>{locale.text(
                    "Compose a question about what to check, then describe the expected result in your answer.",
                    "Formule uma pergunta sobre o que verificar e descreva o resultado esperado na resposta.",
                )}</p>
            </aside>
        }
        .into_any()
    } else {
        view! {
            <aside class="mistake-card-context" aria-labelledby="mistake-card-context-title">
                <p>{locale.text("Notebook evidence", "Evidência do caderno")}</p>
                <h2 id="mistake-card-context-title">{title}</h2>
                <p>{locale.text(
                    "The draft is based on the reviewed answer and feedback. Refine it into one focused recall prompt.",
                    "O rascunho usa a resposta revisada e o feedback. Ajuste-o para criar uma pergunta de recuperação objetiva.",
                )}</p>
            </aside>
        }
        .into_any()
    };

    view! {
        <article class="mistake-sheet mistake-card-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/mistakes", locale.code())>{locale.text("Error notebook", "Caderno de erros")}</a>
                <span aria-hidden="true">"/"</span>
                <a href=detail_href.clone()>{locale.text("Review mistake", "Revisar erro")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Create review flashcard", "Criar cartão de revisão")}</span>
            </nav>
            <header class="mistake-heading compact">
                <h1>{locale.text("Create review flashcard", "Criar cartão de revisão")}</h1>
                <p>{locale.text(
                    "Turn this evidence into one focused prompt for your review queue.",
                    "Transforme esta evidência em uma pergunta objetiva para sua fila de revisões.",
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
            <div class="mistake-card-layout">
                {context}
                <section class="mistake-card-editor" aria-labelledby="mistake-card-form-title">
                    <h2 id="mistake-card-form-title">{locale.text("Flashcard", "Cartão de revisão")}</h2>
                    <form class="mistake-card-form" method="post" action=action>
                        <input type="hidden" name="id" value=card_id/>
                        <input type="hidden" name="csrf" value=csrf/>
                        <div class="mistake-field">
                            <label for="mistake-card-question">{locale.text("Question", "Pergunta")}</label>
                            <textarea id="mistake-card-question" name="question" rows="5"
                                maxlength="8000" required aria-invalid=invalid.then_some("true")>{question}</textarea>
                            <small>{locale.text(
                                "Write one precise retrieval prompt.",
                                "Escreva uma pergunta de recuperação precisa.",
                            )}</small>
                        </div>
                        <div class="mistake-field">
                            <label for="mistake-card-answer">{locale.text("Answer", "Resposta")}</label>
                            <textarea id="mistake-card-answer" name="answer" rows="8"
                                maxlength="32000" required aria-invalid=invalid.then_some("true")>{answer}</textarea>
                            <small>{locale.text(
                                "State the expected answer and the evidence that supports it.",
                                "Registre a resposta esperada e a evidência que a sustenta.",
                            )}</small>
                        </div>
                        <div class="mistake-field retention">
                            <label for="mistake-card-target">{locale.text(
                                "Desired retention (%)",
                                "Retenção desejada (%)",
                            )}</label>
                            <input id="mistake-card-target" type="number" name="target"
                                min="70" max="99" value=target required
                                aria-invalid=invalid.then_some("true")/>
                        </div>
                        <button class="mistake-primary" type="submit">{locale.text(
                            "Add to reviews",
                            "Adicionar às revisões",
                        )}</button>
                    </form>
                    <a class="mistake-card-back" href=detail_href>{locale.text(
                        "Back to notebook evidence",
                        "Voltar à evidência do caderno",
                    )}</a>
                </section>
            </div>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn detail() -> MistakeDetail {
        MistakeDetail {
            id: "mistake-uuid".into(),
            source_kind: "practice".into(),
            source_attempt: "attempt-uuid".into(),
            source_ordinal: 1,
            source_locale: "pt-BR".into(),
            question: "Which digest is trusted?".into(),
            selected_answer: "The downloaded digest".into(),
            correct_answer: "The publisher digest".into(),
            feedback: "Compare against an independently trusted value.".into(),
            practical: None,
            source_urls: vec![
                "https://kubernetes.io/docs/".into(),
                "javascript:alert(1)".into(),
            ],
            program_id: "cks".into(),
            curriculum_version: "2026".into(),
            objective_id: "setup-5".into(),
            item_id: "binary-integrity".into(),
            item_revision: 2,
            category: "concept".into(),
            note: "Current stored note".into(),
            revision: 4,
            saved_at: "2026-11-30T12:00:00Z".into(),
            evidence_at: "2026-11-30T11:00:00Z".into(),
            csrf: "csrf-token".into(),
            notice: Some(MistakeNotice::Stale),
            draft: Some(MistakeDraft {
                category: "procedure".into(),
                note: "Unsaved draft note".into(),
            }),
        }
    }

    #[test]
    fn index_links_entries_and_uuid_cursor_without_script() {
        let html = view! { <MistakeIndexScreen locale=Locale::English index=MistakeIndex {
            entries: vec![MistakeSummary { id: "mistake-uuid".into(), source_kind: "exam".into(),
                question: "Review <this>".into(), category: "attention".into(),
                saved_at: "2026-11-30T12:00:00Z".into() }],
            next: Some("before-uuid".into()),
        }/> }
        .to_html();
        assert!(html.contains("href=\"/en-US/mistakes/mistake-uuid\""));
        assert!(html.contains("href=\"/en-US/mistakes?before=before-uuid\""));
        assert!(html.contains("Review &lt;this&gt;"));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn stale_detail_keeps_latest_note_separate_from_preserved_draft() {
        let html =
            view! { <MistakeDetailScreen locale=Locale::Portuguese detail=detail()/> }.to_html();
        for expected in [
            "A anotação mudou em outra sessão.",
            "Current stored note",
            "Unsaved draft note",
            "name=\"category\"",
            "value=\"procedure\" selected",
            "name=\"revision\" value=\"4\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "action=\"/pt-BR/mistakes/mistake-uuid\"",
            "href=\"/pt-BR/assessments/attempt-uuid\"",
            "href=\"/pt-BR/mistakes/mistake-uuid/cards/new\"",
            "Criar cartão de revisão",
            "https://kubernetes.io/docs/",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("javascript:alert"));
        assert!(html.contains("Salvar anotação"));
    }

    #[test]
    fn practical_detail_shows_snapshot_without_question_answer_inference() {
        let mut practical = detail();
        practical.source_kind = "lab".into();
        practical.source_attempt = "lab-attempt".into();
        practical.question = "Integridade de binários".into();
        practical.item_id = "binary-integrity".into();
        practical.item_revision = 3;
        practical.practical = Some(PracticalAssessment {
            score: 70,
            maximum: 100,
            criteria_total: 2,
            unmet: vec![learning_domain::practical::UnmetCriterion {
                ordinal: 2,
                path: "checksum".into(),
                earned: 0,
                possible: 30,
            }],
        });

        let html = view! {
            <MistakeDetailScreen locale=Locale::Portuguese detail=practical/>
        }
        .to_html();
        for expected in [
            "Laboratório",
            "Pontuação prática",
            "mistake-practical-score",
            "70</strong><span>/100",
            "Critérios não atendidos",
            "data-criterion-ordinal=\"2\"",
            "checksum",
            "0/30 pontos",
            "Cenário",
            "Revisão",
            "href=\"/pt-BR/labs/lab-attempt\"",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("Sua resposta"));
        assert!(!html.contains("Resposta correta"));
        assert!(!html.contains("Questão de origem"));
    }

    #[test]
    fn review_card_posts_native_form_and_previews_theoretical_source() {
        let html = view! { <MistakeCardScreen locale=Locale::Portuguese draft=MistakeCardDraft {
            entry_id: "mistake-uuid".into(), card_id: "card-uuid".into(),
            title: "Qual <resumo> é confiável?".into(), question: "Compare & verifique".into(),
            answer: "Use o valor <oficial> e o feedback.".into(), csrf: "card-csrf".into(),
            target: 90, invalid: false, practical: false,
        }/> }
        .to_html();

        for expected in [
            "action=\"/pt-BR/mistakes/mistake-uuid/cards/new\"",
            "name=\"id\" value=\"card-uuid\"",
            "name=\"csrf\" value=\"card-csrf\"",
            "name=\"question\"",
            "name=\"answer\"",
            "name=\"target\"",
            "min=\"70\"",
            "max=\"99\"",
            "value=\"90\"",
            "Pergunta",
            "Resposta",
            "Retenção desejada (%)",
            "Adicionar às revisões",
            "Qual &lt;resumo&gt; é confiável?",
            "Compare &amp; verifique",
            "Use o valor &lt;oficial&gt; e o feedback.",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("role=\"alert\""));
    }

    #[test]
    fn invalid_practical_card_preserves_draft_and_compose_cue() {
        let html = view! { <MistakeCardScreen locale=Locale::English draft=MistakeCardDraft {
            entry_id: "mistake-uuid".into(), card_id: "card-uuid".into(),
            title: "Binary integrity laboratory".into(), question: "What should I check?".into(),
            answer: String::new(), csrf: "card-csrf".into(), target: 88,
            invalid: true, practical: true,
        }/> }
        .to_html();

        for expected in [
            "role=\"alert\"",
            "Write from the evidence",
            "what to check",
            "expected result",
            "What should I check?",
            "value=\"88\"",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("Suggested answer"));
    }

    #[test]
    fn review_card_keeps_closing_textarea_markup_inert() {
        let html = view! { <MistakeCardScreen locale=Locale::English draft=MistakeCardDraft {
            entry_id: "mistake-uuid".into(), card_id: "card-uuid".into(),
            title: "Reviewed question".into(), question: "Question".into(),
            answer: "</textarea><script>alert(1)</script>".into(), csrf: "card-csrf".into(),
            target: 90, invalid: true, practical: false,
        }/> }
        .to_html();

        assert!(!html.contains("</textarea><script>"));
        assert!(!html.contains("<script>"));
    }
}
