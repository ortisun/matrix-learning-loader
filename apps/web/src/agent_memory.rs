use super::Locale;
use leptos::prelude::*;

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct Source {
    pub text: String,
    pub quote: String,
    pub title: String,
    pub source_id: String,
    pub revision: i32,
    pub locale: String,
    pub content_hash: String,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct Entry {
    pub id: String,
    pub evidence_id: String,
    pub receipt_id: String,
    pub ordinal: u8,
    pub created_at: String,
    pub expires_at: String,
    pub source: Source,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct Unavailable {
    pub id: String,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Clone)]
pub struct MemoryRow {
    pub entry: Entry,
    pub csrf: String,
}

#[derive(Clone)]
pub struct UnavailableRow {
    pub entry: Unavailable,
    pub csrf: String,
}

#[derive(Clone)]
pub enum MemoryPage {
    Index {
        entries: Vec<MemoryRow>,
        unavailable: Vec<UnavailableRow>,
    },
    Save {
        evidence_id: String,
        receipt_id: String,
        ordinal: u8,
        source: Box<Source>,
        request_id: String,
        csrf: String,
        days: u16,
        error: Option<MemoryError>,
    },
}

#[derive(Clone)]
pub enum MemoryError {
    Invalid,
    Conflict,
    Quota,
}

impl MemoryPage {
    pub fn suffix(&self) -> String {
        match self {
            Self::Index { .. } => "/library/memory".to_owned(),
            Self::Save {
                evidence_id,
                receipt_id,
                ordinal,
                ..
            } => {
                format!("/library/evidence/{evidence_id}/generations/{receipt_id}/memory/{ordinal}")
            }
        }
    }
}

pub fn save_path(locale: Locale, evidence: &str, receipt: &str, ordinal: u8) -> String {
    format!(
        "/{}/library/evidence/{evidence}/generations/{receipt}/memory/{ordinal}",
        locale.code()
    )
}

#[component]
pub fn AgentMemoryScreen(locale: Locale, page: MemoryPage) -> impl IntoView {
    match page {
        MemoryPage::Index {
            entries,
            unavailable,
        } => index_screen(locale, entries, unavailable),
        MemoryPage::Save {
            evidence_id,
            receipt_id,
            ordinal,
            source,
            request_id,
            csrf,
            days,
            error,
        } => save_screen(
            locale,
            &evidence_id,
            &receipt_id,
            ordinal,
            *source,
            request_id,
            csrf,
            days,
            error,
        ),
    }
}

fn index_screen(
    locale: Locale,
    entries: Vec<MemoryRow>,
    unavailable: Vec<UnavailableRow>,
) -> AnyView {
    let export_href = format!("/{}/library/memory/export", locale.code());
    let empty = entries.is_empty() && unavailable.is_empty();
    view! {
        <article class="library-sheet memory-sheet">
            <header class="library-heading memory-heading">
                <p class="memory-kicker">{locale.text("Learner controlled", "Sob controle do estudante")}</p>
                <h1>{locale.text("Agent memory", "Memória do agente")}</h1>
                <p>{locale.text(
                    "Keep a small, temporary collection of cited claims for later drafting. Nothing here is sent to a model automatically.",
                    "Mantenha uma coleção pequena e temporária de afirmações citadas para rascunhos futuros. Nada daqui é enviado automaticamente a um modelo.",
                )}</p>
            </header>
            <div class="memory-toolbar">
                <p>{locale.text(
                    "You choose what is saved, when it is used, and when it is removed.",
                    "Você escolhe o que é salvo, quando é usado e quando é removido.",
                )}</p>
                <a class="memory-export" href=export_href download>
                    {locale.text("Export as JSON", "Exportar como JSON")}
                </a>
                <a class="memory-export" href=format!("/{}/connections/mcp", locale.code())>
                    {locale.text("Assistant access to lessons", "Acesso de assistentes às aulas")}
                </a>
            </div>
            {if empty {
                view! {
                    <section class="memory-empty" aria-labelledby="memory-empty-title">
                        <h2 id="memory-empty-title">{locale.text("No saved memories", "Nenhuma memória salva")}</h2>
                        <p>{locale.text(
                            "Open a completed Library draft and choose “Remember this claim” to add one.",
                            "Abra um rascunho concluído na Biblioteca e escolha “Guardar na memória” para adicionar uma.",
                        )}</p>
                    </section>
                }.into_any()
            } else {
                view! {
                    <ol class="memory-list">
                        {entries.into_iter().map(|row| memory_row(locale, row)).collect_view()}
                    </ol>
                    {unavailable_section(locale, unavailable)}
                }.into_any()
            }}
        </article>
    }
    .into_any()
}

fn memory_row(locale: Locale, row: MemoryRow) -> impl IntoView {
    let entry = row.entry;
    let source_href = format!(
        "/{}/lessons/{}",
        entry.source.locale, entry.source.source_id
    );
    let focus_href = format!(
        "/{}/library/evidence/{}/generate?memory={}",
        entry.source.locale, entry.evidence_id, entry.id
    );
    let forget_action = forget_path(locale, &entry.id);
    view! {
        <li>
            <article class="memory-entry">
                <header>
                    <p class="memory-entry-label">{locale.text("Remembered claim", "Afirmação guardada")}</p>
                    <p class="memory-claim">{entry.source.text}</p>
                </header>
                <blockquote>
                    <p>{entry.source.quote}</p>
                    <footer>
                        <span>{format!("{} · {} {}", entry.source.title, locale.text("revision", "revisão"), entry.source.revision)}</span>
                        <a href=source_href>{locale.text("Open source lesson", "Abrir aula de origem")}</a>
                    </footer>
                </blockquote>
                <Retention locale created_at=entry.created_at expires_at=entry.expires_at/>
                <div class="memory-actions">
                    <a class="memory-focus" href=focus_href>
                        {locale.text("Use in a new draft", "Usar em novo rascunho")}
                    </a>
                    <ForgetForm locale action=forget_action csrf=row.csrf/>
                </div>
                <p class="memory-edit-note">{locale.text(
                    "The lesson title suggests an editable question. You decide whether to submit it to the model.",
                    "O título da aula sugere uma pergunta editável. Você decide se quer enviá-la ao modelo.",
                )}</p>
            </article>
        </li>
    }
}

fn unavailable_section(locale: Locale, unavailable: Vec<UnavailableRow>) -> AnyView {
    if unavailable.is_empty() {
        return view! { <span></span> }.into_any();
    }
    view! {
        <section class="memory-unavailable" aria-labelledby="memory-unavailable-title">
            <h2 id="memory-unavailable-title">{locale.text("Source changed", "Fonte alterada")}</h2>
            <p>{locale.text(
                "These memories refer to source material that changed. Their claim and quotation are hidden, but you can remove the records now.",
                "Estas memórias se referem a materiais de origem que mudaram. A afirmação e a transcrição ficam ocultas, mas você pode remover os registros agora.",
            )}</p>
            <ul>
                {unavailable.into_iter().map(|row| {
                    let entry = row.entry;
                    view! {
                        <li>
                            <div>
                                <code>{entry.id.clone()}</code>
                                <Retention locale created_at=entry.created_at expires_at=entry.expires_at/>
                            </div>
                            <ForgetForm locale action=forget_path(locale, &entry.id) csrf=row.csrf/>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }.into_any()
}

#[component]
fn Retention(locale: Locale, created_at: String, expires_at: String) -> impl IntoView {
    let created_date = memory_date(locale, &created_at);
    let expires_date = memory_date(locale, &expires_at);
    view! {
        <dl class="memory-retention">
            <div>
                <dt>{locale.text("Saved", "Salva em")}</dt>
                <dd><time datetime=created_at.clone() title=created_at>{created_date}</time></dd>
            </div>
            <div>
                <dt>{locale.text("Automatically removed", "Remoção automática")}</dt>
                <dd><time datetime=expires_at.clone() title=expires_at>{expires_date}</time></dd>
            </div>
        </dl>
    }
}

fn memory_date(locale: Locale, timestamp: &str) -> String {
    let Some((date, _)) = timestamp.split_once('T') else {
        return timestamp.to_owned();
    };
    let mut parts = date.split('-');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(year), Some(month), Some(day), None) => match locale {
            Locale::English => format!("{month}/{day}/{year}"),
            Locale::Portuguese => format!("{day}/{month}/{year}"),
        },
        _ => timestamp.to_owned(),
    }
}

#[component]
fn ForgetForm(locale: Locale, action: String, csrf: String) -> impl IntoView {
    view! {
        <form method="post" action=action>
            <input type="hidden" name="csrf" value=csrf/>
            <button type="submit">{locale.text("Forget this memory", "Remover da memória")}</button>
        </form>
    }
}

fn forget_path(locale: Locale, id: &str) -> String {
    format!("/{}/library/memory/{id}/forget", locale.code())
}

#[allow(clippy::too_many_arguments)]
fn save_screen(
    locale: Locale,
    evidence_id: &str,
    receipt_id: &str,
    ordinal: u8,
    source: Source,
    request_id: String,
    csrf: String,
    days: u16,
    error: Option<MemoryError>,
) -> AnyView {
    let action = save_path(locale, evidence_id, receipt_id, ordinal);
    let receipt_href = format!(
        "/{}/library/evidence/{evidence_id}/generations/{receipt_id}",
        locale.code()
    );
    let memory_href = format!("/{}/library/memory", locale.code());
    let invalid = matches!(error, Some(MemoryError::Invalid));
    let source_view = save_source(locale, source);
    let panel = save_panel(locale, action, memory_href, request_id, csrf, days, invalid);
    view! {
        <article class="library-sheet memory-sheet">
            <header class="library-heading memory-heading compact">
                <a class="generation-back" href=receipt_href>{locale.text("Back to draft", "Voltar ao rascunho")}</a>
                <p class="memory-kicker">{locale.text("Cited episodic memory", "Memória episódica citada")}</p>
                <h1>{locale.text("Remember this claim", "Guardar na memória")}</h1>
                <p>{locale.text(
                    "Save this exact claim and its verified quotation for a limited period you choose.",
                    "Salve esta afirmação exata e sua transcrição verificada pelo período limitado que você escolher.",
                )}</p>
            </header>
            {error.as_ref().and_then(|error| memory_error(locale, error))}
            <div class="memory-save-layout">
                {source_view}
                {panel}
            </div>
        </article>
    }
    .into_any()
}

fn save_source(locale: Locale, source: Source) -> AnyView {
    let source_href = format!("/{}/lessons/{}", source.locale, source.source_id);
    view! {
        <section class="memory-source" aria-labelledby="memory-source-title">
            <h2 id="memory-source-title">{locale.text("What will be saved", "O que será salvo")}</h2>
            <p class="memory-claim">{source.text}</p>
            <blockquote>
                <p>{source.quote}</p>
                <footer>
                    <span>{format!("{} · {} {}", source.title, locale.text("revision", "revisão"), source.revision)}</span>
                    <a href=source_href>{locale.text("Open source lesson", "Abrir aula de origem")}</a>
                </footer>
            </blockquote>
        </section>
    }.into_any()
}

#[allow(clippy::too_many_arguments)]
fn save_panel(
    locale: Locale,
    action: String,
    memory_href: String,
    request_id: String,
    csrf: String,
    days: u16,
    invalid: bool,
) -> AnyView {
    view! {
        <section class="memory-save-panel" aria-labelledby="memory-save-title">
            <h2 id="memory-save-title">{locale.text("Retention and consent", "Retenção e consentimento")}</h2>
            <form method="post" action=action class="memory-form">
                <input type="hidden" name="request_id" value=request_id/>
                <input type="hidden" name="csrf" value=csrf/>
                <div class="memory-field">
                    <label for="memory-days">{locale.text("Keep for", "Manter por")}</label>
                    <select id="memory-days" name="days" required aria-invalid=invalid.then_some("true")>
                        <option value="7" selected=days == 7>{locale.text("7 days", "7 dias")}</option>
                        <option value="30" selected=days == 30>{locale.text("30 days", "30 dias")}</option>
                        <option value="90" selected=days == 90>{locale.text("90 days", "90 dias")}</option>
                    </select>
                </div>
                <div class="memory-consent">
                    <input id="memory-consent" type="checkbox" name="consent" value="yes" required aria-invalid=invalid.then_some("true")/>
                    <div>
                        <label for="memory-consent">{locale.text(
                            "I choose to store this cited claim in my agent memory.",
                            "Escolho armazenar esta afirmação citada na memória do meu agente.",
                        )}</label>
                        <p>{locale.text(
                            "Keep the claim, quote and source revision privately until expiry. You can export or remove the entry sooner. Deleting the original evidence also removes its attached memories. A model request requires separate consent.",
                            "Guarde a afirmação, a transcrição e a revisão da fonte de forma privada até o prazo escolhido. Você pode exportar ou remover o registro antes. Excluir a evidência original também remove as memórias vinculadas. Uma solicitação ao modelo exige consentimento separado.",
                        )}</p>
                    </div>
                </div>
                {invalid.then(|| view! {
                    <p class="memory-field-error" role="alert">{locale.text(
                        "Choose a retention period and confirm your consent.",
                        "Escolha um período de retenção e confirme seu consentimento.",
                    )}</p>
                })}
                <button type="submit">{locale.text("Save to agent memory", "Guardar na memória do agente")}</button>
            </form>
            <a class="memory-manage-link" href=memory_href>{locale.text("Manage agent memory", "Gerenciar memória do agente")}</a>
        </section>
    }.into_any()
}

fn memory_error(locale: Locale, error: &MemoryError) -> Option<AnyView> {
    let message = match error {
        MemoryError::Invalid => return None,
        MemoryError::Conflict => locale.text(
            "This save request was already used with different details. Return to the draft and try again.",
            "Esta solicitação já foi usada com dados diferentes. Volte ao rascunho e tente novamente.",
        ),
        MemoryError::Quota => locale.text(
            "Agent memory is full. Forget an existing memory before saving another.",
            "A memória do agente está cheia. Esqueça uma memória existente antes de salvar outra.",
        ),
    };
    Some(view! { <p class="memory-notice" role="alert">{message}</p> }.into_any())
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn source() -> Source {
        Source {
            text: "A cited <claim>".into(),
            quote: "A verified & bounded quotation".into(),
            title: "Source lesson".into(),
            source_id: "lesson-one".into(),
            revision: 4,
            locale: "en-US".into(),
            content_hash: "sha256:abc".into(),
        }
    }

    #[test]
    fn index_exposes_native_focus_export_and_forget_controls() {
        let html = index_screen(
            Locale::English,
            vec![MemoryRow {
                entry: Entry {
                    id: "memory-one".into(),
                    evidence_id: "evidence-one".into(),
                    receipt_id: "receipt-one".into(),
                    ordinal: 1,
                    created_at: "2026-11-30T12:00:00Z".into(),
                    expires_at: "2026-12-30T12:00:00Z".into(),
                    source: source(),
                },
                csrf: "forget-token".into(),
            }],
            vec![],
        )
        .to_html();

        for expected in [
            "href=\"/en-US/library/memory/export\"",
            "href=\"/en-US/library/evidence/evidence-one/generate?memory=memory-one\"",
            "action=\"/en-US/library/memory/memory-one/forget\"",
            "name=\"csrf\" value=\"forget-token\"",
            "href=\"/en-US/lessons/lesson-one\"",
            "Nothing here is sent to a model automatically.",
            "datetime=\"2026-11-30T12:00:00Z\"",
            "11/30/2026",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(html.contains("A cited &lt;claim&gt;"));
        assert!(html.contains("A verified &amp; bounded quotation"));
        assert!(!html.contains("content_hash"));
        assert_eq!(
            memory_date(Locale::Portuguese, "2026-11-30T12:00:00Z"),
            "30/11/2026"
        );
    }

    #[test]
    fn unavailable_memory_hides_source_copy_but_can_be_forgotten() {
        let html = index_screen(
            Locale::English,
            vec![],
            vec![UnavailableRow {
                entry: Unavailable {
                    id: "memory-stale".into(),
                    created_at: "2026-11-01T12:00:00Z".into(),
                    expires_at: "2026-12-01T12:00:00Z".into(),
                },
                csrf: "stale-token".into(),
            }],
        )
        .to_html();
        assert!(html.contains("Source changed"));
        assert!(html.contains("memory-stale"));
        assert!(html.contains("action=\"/en-US/library/memory/memory-stale/forget\""));
        assert!(!html.contains("Remembered claim"));
        assert!(!html.contains("<blockquote"));
    }

    #[test]
    fn save_form_requires_explicit_consent_and_offers_bounded_retention() {
        let html = save_screen(
            Locale::English,
            "evidence-one",
            "receipt-one",
            2,
            source(),
            "request-one".into(),
            "csrf-token".into(),
            30,
            None,
        )
        .to_html();

        for expected in [
            "action=\"/en-US/library/evidence/evidence-one/generations/receipt-one/memory/2\"",
            "name=\"request_id\" value=\"request-one\"",
            "name=\"consent\" value=\"yes\" required",
            "value=\"7\"",
            "value=\"30\" selected",
            "value=\"90\"",
            "Save to agent memory",
            "Deleting the original evidence also removes its attached memories.",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn language_suffix_preserves_the_memory_destination() {
        assert_eq!(
            MemoryPage::Index {
                entries: vec![],
                unavailable: vec![]
            }
            .suffix(),
            "/library/memory"
        );
        assert_eq!(
            MemoryPage::Save {
                evidence_id: "evidence-one".into(),
                receipt_id: "receipt-one".into(),
                ordinal: 3,
                source: Box::new(source()),
                request_id: String::new(),
                csrf: String::new(),
                days: 7,
                error: None,
            }
            .suffix(),
            "/library/evidence/evidence-one/generations/receipt-one/memory/3"
        );
    }
}
