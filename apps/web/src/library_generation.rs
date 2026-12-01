use super::{Locale, textarea_text};
use leptos::prelude::*;

use super::agent_memory::Source;

#[derive(Clone)]
pub struct GenerationView {
    pub evidence_id: String,
    pub screen: GenerationScreen,
}

#[derive(Clone)]
pub enum GenerationScreen {
    Compose {
        form: Option<GenerationForm>,
        recent: Vec<GenerationSummary>,
        problem: Option<GenerationProblem>,
    },
    Receipt(GenerationReceipt),
    Unavailable(GenerationUnavailable),
}

#[derive(Clone)]
pub struct GenerationForm {
    pub request_id: String,
    pub csrf: String,
    pub question: String,
    pub memory: Option<Source>,
}

#[derive(Clone)]
pub enum GenerationProblem {
    InvalidQuestion,
    ConsentRequired,
    AlreadyQueued,
    RequestConflict,
    Unavailable,
    NoPublicSources,
}

#[derive(Clone)]
pub struct GenerationSummary {
    pub id: String,
    pub state: GenerationPhase,
    pub created_at: String,
}

#[derive(Clone, Copy)]
pub enum GenerationPhase {
    Queued,
    Running,
    Completed,
    Failed,
}

#[derive(Clone)]
pub struct GenerationReceipt {
    pub id: String,
    pub model_id: String,
    pub can_create_lesson: bool,
    pub state: GenerationState,
}

#[derive(Clone)]
pub enum GenerationState {
    Queued,
    Running,
    Failed(GenerationFailure),
    InsufficientEvidence,
    Answered(Vec<GenerationClaim>),
}

#[derive(Clone, Copy)]
pub enum GenerationFailure {
    ProviderUnavailable,
    InvalidOutput,
    Expired,
    Unavailable,
}

#[derive(Clone)]
pub struct GenerationClaim {
    pub text: String,
    pub citation: String,
    pub quote: String,
    pub source_id: String,
    pub revision: i32,
}

#[derive(Clone, Copy)]
pub enum GenerationUnavailable {
    Stale,
    Gone,
}

#[component]
pub fn LibraryGenerationScreen(locale: Locale, generation: GenerationView) -> impl IntoView {
    let GenerationView {
        evidence_id,
        screen,
    } = generation;
    let saved_href = format!("/{}/library/evidence/{evidence_id}", locale.code());
    let compose_href = format!("/{}/library/evidence/{evidence_id}/generate", locale.code());

    match screen {
        GenerationScreen::Compose {
            form,
            recent,
            problem,
        } => compose_screen(locale, &evidence_id, &saved_href, form, recent, problem),
        GenerationScreen::Receipt(receipt) => {
            receipt_screen(locale, &evidence_id, &saved_href, &compose_href, receipt)
        }
        GenerationScreen::Unavailable(unavailable) => unavailable_screen(locale, unavailable),
    }
}

fn compose_screen(
    locale: Locale,
    evidence_id: &str,
    saved_href: &str,
    form: Option<GenerationForm>,
    recent: Vec<GenerationSummary>,
    problem: Option<GenerationProblem>,
) -> AnyView {
    let action = format!("/{}/library/evidence/{evidence_id}/generate", locale.code());
    let invalid_question = matches!(problem, Some(GenerationProblem::InvalidQuestion));
    let consent_required = matches!(problem, Some(GenerationProblem::ConsentRequired));
    let form = if matches!(problem, Some(GenerationProblem::NoPublicSources)) {
        None
    } else {
        form
    };

    view! {
        <article class="library-sheet generation-sheet">
            <header class="library-heading generation-heading">
                <a class="generation-back" href=saved_href.to_owned()>
                    {locale.text("Saved sources", "Fontes salvas")}
                </a>
                <h1>{locale.text("Draft from sources", "Rascunho com fontes")}</h1>
                <p>{locale.text(
                    "Ask a local model for a short draft grounded in the public lessons saved with this source set.",
                    "Peça a um modelo local um rascunho curto baseado nas aulas públicas salvas neste conjunto de fontes.",
                )}</p>
                <a class="generation-memory-link" href=format!("/{}/library/memory", locale.code())>
                    {locale.text("Agent memory", "Memória do agente")}
                </a>
            </header>
            {problem.as_ref().and_then(|problem| general_problem(locale, problem))}
            <div class="generation-compose-layout">
                {match form {
                    Some(form) => generation_form(
                        locale,
                        &action,
                        form,
                        invalid_question,
                        consent_required,
                    ),
                    None => disabled_panel(locale, problem.as_ref()),
                }}
                <GenerationHistory locale evidence_id=evidence_id.to_owned() recent/>
            </div>
        </article>
    }
    .into_any()
}

fn generation_form(
    locale: Locale,
    action: &str,
    form: GenerationForm,
    invalid_question: bool,
    consent_required: bool,
) -> AnyView {
    let question = textarea_text(&form.question);
    let memory = form.memory;
    view! {
        <section class="generation-compose" aria-labelledby="generation-form-title">
            <h2 id="generation-form-title">
                {locale.text("Request a grounded draft", "Solicitar rascunho fundamentado")}
            </h2>
            <form method="post" action=action.to_owned() class="generation-form">
                <input type="hidden" name="csrf" value=form.csrf/>
                <input type="hidden" name="request_id" value=form.request_id/>
                {memory.map(|source| focused_memory(locale, source))}
                <div class="generation-field">
                    <label for="generation-question">
                        {locale.text(
                            "Question for the local model",
                            "Pergunta para o modelo local",
                        )}
                    </label>
                    <textarea
                        id="generation-question"
                        name="question"
                        required
                        maxlength="1024"
                        rows="5"
                        aria-invalid=invalid_question.then_some("true")
                        aria-describedby=if invalid_question {
                            "generation-question-help generation-question-error"
                        } else {
                            "generation-question-help"
                        }
                    >{question}</textarea>
                    <small id="generation-question-help">{locale.text(
                        "Use one focused question of up to 512 characters.",
                        "Use uma pergunta específica de até 512 caracteres.",
                    )}</small>
                    {invalid_question.then(|| view! {
                        <p id="generation-question-error" class="generation-field-error" role="alert">
                            {locale.text(
                                "Enter a question between 1 and 512 characters.",
                                "Digite uma pergunta entre 1 e 512 caracteres.",
                            )}
                        </p>
                    })}
                </div>
                <div class="generation-consent">
                    <input
                        id="generation-consent"
                        type="checkbox"
                        name="consent"
                        value="yes"
                        required
                        aria-invalid=consent_required.then_some("true")
                        aria-describedby=if consent_required {
                            "generation-consent-detail generation-consent-error"
                        } else {
                            "generation-consent-detail"
                        }
                    />
                    <div>
                        <label for="generation-consent">{locale.text(
                            "I consent to this local generation request.",
                            "Autorizo esta solicitação de geração local.",
                        )}</label>
                        <p id="generation-consent-detail">{locale.text(
                            "Only this question and excerpts from public lessons are sent to the local model. Authorization for a queued or running request lasts no more than ten minutes. The question is cleared when the request finishes or expiry maintenance runs. A finished draft and its verified citations remain with this evidence set until the set is deleted.",
                            "Somente esta pergunta e trechos de aulas públicas são enviados ao modelo local. A autorização de uma solicitação na fila ou em execução dura no máximo dez minutos. A pergunta é apagada quando a solicitação termina ou quando a manutenção de expiração é executada. O rascunho concluído e suas citações verificadas permanecem com este conjunto de evidências até que ele seja excluído.",
                        )}</p>
                        {consent_required.then(|| view! {
                            <p id="generation-consent-error" class="generation-field-error" role="alert">
                                {locale.text(
                                    "Confirm consent before requesting a draft.",
                                    "Confirme a autorização antes de solicitar o rascunho.",
                                )}
                            </p>
                        })}
                    </div>
                </div>
                <p class="generation-verification-note">{locale.text(
                    "Citations and quotations are checked against the saved sources. Always verify each claim with its linked lesson.",
                    "As citações e transcrições são verificadas nas fontes salvas. Sempre confira cada afirmação na aula vinculada.",
                )}</p>
                <button type="submit">
                    {locale.text("Request draft", "Solicitar rascunho")}
                </button>
            </form>
        </section>
    }
    .into_any()
}

fn focused_memory(locale: Locale, source: Source) -> AnyView {
    let source_href = format!("/{}/lessons/{}", source.locale, source.source_id);
    view! {
        <aside class="generation-memory-cue" aria-labelledby="generation-memory-title">
            <p class="generation-memory-label">
                {locale.text("Focused agent memory", "Memória do agente selecionada")}
            </p>
            <h3 id="generation-memory-title">{source.text}</h3>
            <blockquote><p>{source.quote}</p></blockquote>
            <div>
                <span>{format!(
                    "{} · {} {}",
                    source.title,
                    locale.text("revision", "revisão"),
                    source.revision,
                )}</span>
                <a href=source_href>
                    {locale.text("Open source lesson", "Abrir aula de origem")}
                </a>
            </div>
            <p class="generation-memory-edit">{locale.text(
                "This memory only prefills the editable question below. Nothing is sent to the local model until you consent and submit this form.",
                "Esta memória apenas preenche a pergunta editável abaixo. Nada é enviado ao modelo local até que você autorize e envie este formulário.",
            )}</p>
        </aside>
    }
    .into_any()
}

fn disabled_panel(locale: Locale, problem: Option<&GenerationProblem>) -> AnyView {
    let (title, message) = if matches!(problem, Some(GenerationProblem::NoPublicSources)) {
        (
            locale.text("No public lessons saved", "Nenhuma aula pública salva"),
            locale.text(
                "Local drafting uses public lesson excerpts only. This source set has no eligible public lesson, but earlier requests remain available in the history.",
                "A geração local usa somente trechos de aulas públicas. Este conjunto não tem uma aula pública elegível, mas solicitações anteriores continuam disponíveis no histórico.",
            ),
        )
    } else {
        (
            locale.text("Drafting unavailable", "Geração indisponível"),
            locale.text(
                "Local drafting is not configured right now. Saved results remain available in the history.",
                "A geração local não está configurada no momento. Os resultados salvos continuam disponíveis no histórico.",
            ),
        )
    };
    view! {
        <section class="generation-compose generation-disabled" aria-labelledby="generation-form-title">
            <h2 id="generation-form-title">{title}</h2>
            <p>{message}</p>
        </section>
    }
    .into_any()
}

fn general_problem(locale: Locale, problem: &GenerationProblem) -> Option<AnyView> {
    let message = match problem {
        GenerationProblem::InvalidQuestion
        | GenerationProblem::ConsentRequired
        | GenerationProblem::NoPublicSources => return None,
        GenerationProblem::AlreadyQueued => locale.text(
            "You already have a draft queued or running. Wait for that request to finish before trying again.",
            "Você já tem um rascunho na fila ou em execução. Aguarde essa solicitação terminar antes de tentar novamente.",
        ),
        GenerationProblem::RequestConflict => locale.text(
            "This request was already used with different details. Reload the form before trying again.",
            "Esta solicitação já foi usada com dados diferentes. Recarregue o formulário antes de tentar novamente.",
        ),
        GenerationProblem::Unavailable => locale.text(
            "Local drafting is temporarily unavailable.",
            "A geração local está temporariamente indisponível.",
        ),
    };
    Some(view! { <p class="generation-notice error" role="alert">{message}</p> }.into_any())
}

#[component]
fn GenerationHistory(
    locale: Locale,
    evidence_id: String,
    recent: Vec<GenerationSummary>,
) -> impl IntoView {
    view! {
        <section class="generation-history" aria-labelledby="generation-history-title">
            <h2 id="generation-history-title">
                {locale.text("Recent drafts", "Rascunhos recentes")}
            </h2>
            {if recent.is_empty() {
                view! { <p class="generation-history-empty">{locale.text(
                    "No draft requests for this source set yet.",
                    "Ainda não há solicitações de rascunho para este conjunto de fontes.",
                )}</p> }.into_any()
            } else {
                view! {
                    <ol>
                        {recent.into_iter().map(|summary| {
                            let href = format!(
                                "/{}/library/evidence/{evidence_id}/generations/{}",
                                locale.code(), summary.id
                            );
                            let display_time = display_datetime(locale, &summary.created_at);
                            view! {
                                <li>
                                    <a href=href>
                                        <span class=format!("generation-phase {}", phase_class(summary.state))>
                                            {phase_label(locale, summary.state)}
                                        </span>
                                        <time datetime=summary.created_at>{display_time}</time>
                                    </a>
                                </li>
                            }
                        }).collect_view()}
                    </ol>
                }.into_any()
            }}
        </section>
    }
}

fn receipt_screen(
    locale: Locale,
    evidence_id: &str,
    saved_href: &str,
    compose_href: &str,
    receipt: GenerationReceipt,
) -> AnyView {
    let can_create_lesson = receipt.can_create_lesson;
    let receipt_href = format!(
        "/{}/library/evidence/{evidence_id}/generations/{}",
        locale.code(),
        receipt.id
    );
    let phase = receipt_phase(&receipt.state);
    view! {
        <article class="library-sheet generation-sheet">
            <header class="library-heading generation-heading">
                <a class="generation-back" href=saved_href.to_owned()>
                    {locale.text("Saved sources", "Fontes salvas")}
                </a>
                <h1>{locale.text("Draft status", "Estado do rascunho")}</h1>
                <div class="generation-receipt-meta">
                    <span class=format!("generation-phase {}", phase_class(phase))>
                        {phase_label(locale, phase)}
                    </span>
                    <span>{format!("{}: {}", locale.text("Model", "Modelo"), receipt.model_id)}</span>
                </div>
            </header>
            <nav class="generation-nav" aria-label=locale.text("Draft navigation", "Navegação do rascunho")>
                <a href=compose_href.to_owned()>
                    {locale.text("Compose and history", "Solicitação e histórico")}
                </a>
                <a href=format!("/{}/library/memory", locale.code())>
                    {locale.text("Agent memory", "Memória do agente")}
                </a>
            </nav>
            {match receipt.state {
                GenerationState::Queued => pending_receipt(
                    locale,
                    &receipt_href,
                    locale.text(
                        "This request is waiting for the local model.",
                        "Esta solicitação está aguardando o modelo local.",
                    ),
                ),
                GenerationState::Running => pending_receipt(
                    locale,
                    &receipt_href,
                    locale.text(
                        "The local model is preparing a draft from the saved public sources.",
                        "O modelo local está preparando um rascunho com as fontes públicas salvas.",
                    ),
                ),
                GenerationState::Failed(failure) => failure_receipt(locale, failure),
                GenerationState::InsufficientEvidence => view! {
                    <section class="generation-outcome generation-abstained" aria-labelledby="generation-outcome-title">
                        <h2 id="generation-outcome-title">
                            {locale.text("Insufficient evidence", "Evidências insuficientes")}
                        </h2>
                        <p>{locale.text(
                            "The local model did not produce a supported draft from these sources. No generated claims are shown.",
                            "O modelo local não produziu um rascunho sustentado por estas fontes. Nenhuma afirmação gerada é exibida.",
                        )}</p>
                    </section>
                }.into_any(),
                GenerationState::Answered(claims) => {
                    answered_receipt(
                        locale,
                        evidence_id,
                        &receipt.id,
                        can_create_lesson,
                        claims,
                    )
                }
            }}
        </article>
    }
    .into_any()
}

fn pending_receipt(locale: Locale, receipt_href: &str, message: &'static str) -> AnyView {
    view! {
        <section class="generation-outcome generation-pending" aria-labelledby="generation-outcome-title">
            <h2 id="generation-outcome-title">
                {locale.text("Draft in progress", "Rascunho em andamento")}
            </h2>
            <p role="status">{message}</p>
            <a class="generation-refresh" href=receipt_href.to_owned()>
                {locale.text("Refresh status", "Atualizar estado")}
            </a>
        </section>
    }
    .into_any()
}

fn failure_receipt(locale: Locale, failure: GenerationFailure) -> AnyView {
    let message = match failure {
        GenerationFailure::ProviderUnavailable => locale.text(
            "The local model could not be reached. No draft was saved.",
            "Não foi possível acessar o modelo local. Nenhum rascunho foi salvo.",
        ),
        GenerationFailure::InvalidOutput => locale.text(
            "The model returned content that could not be verified, so it is not shown.",
            "O modelo retornou conteúdo que não pôde ser verificado e, por isso, não é exibido.",
        ),
        GenerationFailure::Expired => locale.text(
            "The request expired before a verified draft was completed.",
            "A solicitação expirou antes da conclusão de um rascunho verificado.",
        ),
        GenerationFailure::Unavailable => locale.text(
            "The model or saved sources became unavailable before completion.",
            "O modelo ou as fontes salvas ficaram indisponíveis antes da conclusão.",
        ),
    };
    view! {
        <section class="generation-outcome generation-failed" aria-labelledby="generation-outcome-title">
            <h2 id="generation-outcome-title">
                {locale.text("Draft unavailable", "Rascunho indisponível")}
            </h2>
            <p>{message}</p>
        </section>
    }
    .into_any()
}

fn answered_receipt(
    locale: Locale,
    evidence_id: &str,
    receipt_id: &str,
    can_create_lesson: bool,
    claims: Vec<GenerationClaim>,
) -> AnyView {
    view! {
        <section class="generation-outcome generation-answered" aria-labelledby="generation-outcome-title">
            <header>
                <h2 id="generation-outcome-title">
                    {locale.text("Generated draft", "Rascunho gerado")}
                </h2>
                <p>{locale.text(
                    "Each quotation was verified against its saved lesson. Check every generated claim in the linked source.",
                    "Cada transcrição foi verificada na aula salva. Confira cada afirmação gerada na fonte vinculada.",
                )}</p>
            </header>
            <ol class="generation-claims">
                {claims.into_iter().enumerate().map(|(index, claim)| {
                    let source_lesson_href =
                        format!("/{}/lessons/{}", locale.code(), claim.source_id);
                    let flashcard_href = format!(
                        "/{}/library/evidence/{evidence_id}/generations/{receipt_id}/cards/{}",
                        locale.code(), index + 1,
                    );
                    let diagram_href = super::generated_diagram::path(
                        locale,
                        evidence_id,
                        receipt_id,
                        (index + 1) as u8,
                    );
                    let lesson_draft_href = super::generated_lesson::path(
                        locale,
                        evidence_id,
                        receipt_id,
                        (index + 1) as u8,
                    );
                    let memory_href = super::agent_memory::save_path(
                        locale,
                        evidence_id,
                        receipt_id,
                        (index + 1) as u8,
                    );
                    view! {
                        <li>
                            <article class="generation-claim">
                                <p class="generation-claim-text">{claim.text}</p>
                                <blockquote>
                                    <p>{claim.quote}</p>
                                    <footer>
                                        <span>{format!(
                                            "{} · {} {}",
                                            claim.citation,
                                            locale.text("revision", "revisão"),
                                            claim.revision,
                                        )}</span>
                                        <a href=source_lesson_href>
                                            {locale.text("Open source lesson", "Abrir aula de origem")}
                                        </a>
                                    </footer>
                                </blockquote>
                                <div class="generation-claim-actions">
                                    <a class="generation-card-link" href=flashcard_href>
                                        {locale.text(
                                            "Create flashcard",
                                            "Criar cartão de revisão",
                                        )}
                                    </a>
                                    <a class="generation-diagram-link" href=diagram_href>
                                        {locale.text(
                                            "Create evidence map",
                                            "Criar mapa de evidências",
                                        )}
                                    </a>
                                    <a class="generation-memory-action" href=memory_href>
                                        {locale.text(
                                            "Remember this claim",
                                            "Guardar na memória",
                                        )}
                                    </a>
                                    {can_create_lesson.then(|| view! {
                                        <a class="generation-lesson-link" href=lesson_draft_href>
                                            {locale.text(
                                                "Create lesson draft",
                                                "Criar rascunho de aula",
                                            )}
                                        </a>
                                    })}
                                </div>
                            </article>
                        </li>
                    }
                }).collect_view()}
            </ol>
        </section>
    }
    .into_any()
}

fn unavailable_screen(locale: Locale, unavailable: GenerationUnavailable) -> AnyView {
    let (title, message) = match unavailable {
        GenerationUnavailable::Stale => (
            locale.text("Sources changed", "As fontes mudaram"),
            locale.text(
                "This saved source set is no longer current, so a draft cannot be shown or requested from it.",
                "Este conjunto de fontes salvas não está mais atualizado; por isso, não é possível exibir nem solicitar um rascunho com ele.",
            ),
        ),
        GenerationUnavailable::Gone => (
            locale.text("Source set removed", "Conjunto de fontes removido"),
            locale.text(
                "This saved source set is no longer available.",
                "Este conjunto de fontes salvas não está mais disponível.",
            ),
        ),
    };
    view! {
        <article class="library-sheet generation-sheet">
            <header class="library-heading generation-heading">
                <h1>{locale.text("Draft from sources", "Rascunho com fontes")}</h1>
            </header>
            <section class="generation-outcome generation-unavailable" aria-labelledby="generation-outcome-title">
                <h2 id="generation-outcome-title">{title}</h2>
                <p>{message}</p>
                <a href=format!("/{}/library", locale.code())>
                    {locale.text("Back to Knowledge library", "Voltar à Biblioteca de conhecimento")}
                </a>
            </section>
        </article>
    }
    .into_any()
}

fn phase_label(locale: Locale, phase: GenerationPhase) -> &'static str {
    match phase {
        GenerationPhase::Queued => locale.text("Queued", "Na fila"),
        GenerationPhase::Running => locale.text("Running", "Em execução"),
        GenerationPhase::Completed => locale.text("Completed", "Concluído"),
        GenerationPhase::Failed => locale.text("Failed", "Falhou"),
    }
}

fn phase_class(phase: GenerationPhase) -> &'static str {
    match phase {
        GenerationPhase::Queued => "queued",
        GenerationPhase::Running => "running",
        GenerationPhase::Completed => "completed",
        GenerationPhase::Failed => "failed",
    }
}

fn receipt_phase(state: &GenerationState) -> GenerationPhase {
    match state {
        GenerationState::Queued => GenerationPhase::Queued,
        GenerationState::Running => GenerationPhase::Running,
        GenerationState::Failed(_) => GenerationPhase::Failed,
        GenerationState::InsufficientEvidence | GenerationState::Answered(_) => {
            GenerationPhase::Completed
        }
    }
}

fn display_datetime(locale: Locale, value: &str) -> String {
    let Some((date, time_with_offset)) = value.split_once('T') else {
        return value.to_owned();
    };
    let mut date_parts = date.split('-');
    let (Some(year), Some(month), Some(day), None) = (
        date_parts.next(),
        date_parts.next(),
        date_parts.next(),
        date_parts.next(),
    ) else {
        return value.to_owned();
    };
    let Ok(month_number) = month.parse::<usize>() else {
        return value.to_owned();
    };
    let Some(time) = time_with_offset.get(..5) else {
        return value.to_owned();
    };
    if time.as_bytes().get(2) != Some(&b':') || !(1..=12).contains(&month_number) {
        return value.to_owned();
    }
    let zone = if time_with_offset.ends_with('Z') {
        "UTC"
    } else {
        let Some(position) = time_with_offset
            .char_indices()
            .skip(5)
            .find_map(|(position, character)| matches!(character, '+' | '-').then_some(position))
        else {
            return value.to_owned();
        };
        &time_with_offset[position..]
    };
    const ENGLISH_MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const PORTUGUESE_MONTHS: [&str; 12] = [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ];
    match locale {
        Locale::English => format!(
            "{} {}, {} · {time} {zone}",
            ENGLISH_MONTHS[month_number - 1],
            day.trim_start_matches('0'),
            year,
        ),
        Locale::Portuguese => format!(
            "{} {} {} · {time} {zone}",
            day.trim_start_matches('0'),
            PORTUGUESE_MONTHS[month_number - 1],
            year,
        ),
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn answered_receipt_links_each_claim_to_one_based_visual_workflows() {
        let html = receipt_screen(
            Locale::Portuguese,
            "evidence-uuid",
            "/pt-BR/library/evidence/evidence-uuid",
            "/pt-BR/library/evidence/evidence-uuid/generate",
            GenerationReceipt {
                id: "receipt-uuid".into(),
                model_id: "local-model".into(),
                can_create_lesson: true,
                state: GenerationState::Answered(vec![
                    GenerationClaim {
                        text: "Primeira afirmação".into(),
                        citation: "S1".into(),
                        quote: "Primeiro trecho".into(),
                        source_id: "lesson-one".into(),
                        revision: 1,
                    },
                    GenerationClaim {
                        text: "Segunda afirmação".into(),
                        citation: "S2".into(),
                        quote: "Segundo trecho".into(),
                        source_id: "lesson-two".into(),
                        revision: 2,
                    },
                ]),
            },
        )
        .to_html();

        for expected in [
            "href=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/cards/1\"",
            "href=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/cards/2\"",
            "href=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/diagrams/1\"",
            "href=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/diagrams/2\"",
            "href=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/lesson-drafts/1\"",
            "href=\"/pt-BR/library/evidence/evidence-uuid/generations/receipt-uuid/lesson-drafts/2\"",
            "Criar cartão de revisão",
            "Criar mapa de evidências",
            "Criar rascunho de aula",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn answered_receipt_omits_lesson_action_when_authoring_is_unavailable() {
        let html = receipt_screen(
            Locale::English,
            "evidence-uuid",
            "/en-US/library/evidence/evidence-uuid",
            "/en-US/library/evidence/evidence-uuid/generate",
            GenerationReceipt {
                id: "receipt-uuid".into(),
                model_id: "local-model".into(),
                can_create_lesson: false,
                state: GenerationState::Answered(vec![GenerationClaim {
                    text: "A supported claim".into(),
                    citation: "S1".into(),
                    quote: "A verified excerpt".into(),
                    source_id: "lesson-one".into(),
                    revision: 1,
                }]),
            },
        )
        .to_html();

        assert!(!html.contains("generation-lesson-link"));
        assert!(!html.contains("Create lesson draft"));
    }
}
