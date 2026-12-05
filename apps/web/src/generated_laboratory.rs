use super::Locale;
use crate::catalog_admin::ProgramRow;
use leptos::prelude::*;

#[derive(Clone)]
pub struct Source {
    pub edition_id: String,
    pub title: String,
    pub revision: i32,
    pub objective_id: String,
    pub language: String,
}

#[derive(Clone)]
pub enum Notice {
    Invalid,
    ConsentRequired,
    Busy,
    Conflict,
    Unavailable,
}

/// Learner-facing parts of a completed draft. Grading fields stay in the
/// document text, which the manager reviews before saving.
#[derive(Clone)]
pub struct Proposal {
    pub title: String,
    pub instructions: String,
    pub candidates: Vec<String>,
    pub reference: String,
}

#[derive(Clone)]
pub struct Save {
    pub curriculum: String,
    pub objective: String,
    pub document: String,
    pub request: String,
    pub csrf: String,
}

// `Page` boxes the screen, and it lives only for one render.
#[allow(clippy::large_enum_variant)]
#[derive(Clone)]
pub enum Screen {
    Request {
        program: ProgramRow,
        curriculum: String,
        /// Provider and pinned model that will receive the lesson, for example
        /// `OpenAI · gpt-5.5-2026-04-23`.
        provider_label: String,
        sources: Vec<Source>,
        request: String,
        csrf: String,
        notice: Option<Notice>,
    },
    Receipt {
        program: ProgramRow,
        curriculum: String,
        request: String,
        state: String,
        failure: Option<String>,
        edition_title: String,
        proposal: Option<Proposal>,
        save: Option<Save>,
    },
}

fn base(program: &ProgramRow) -> String {
    format!("/admin/programs/{}/scenarios", program.public_id)
}

fn query(curriculum: &str) -> String {
    format!("?curriculum={}", url_component(curriculum))
}

fn url_component(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

impl Screen {
    pub fn path(&self) -> String {
        match self {
            Self::Request {
                program,
                curriculum,
                ..
            } => {
                format!("{}/generate{}", base(program), query(curriculum))
            }
            Self::Receipt {
                program,
                curriculum,
                request,
                ..
            } => {
                format!("{}/generate/{request}{}", base(program), query(curriculum))
            }
        }
    }
}

fn notice_view(locale: Locale, notice: Option<Notice>) -> Option<AnyView> {
    notice.map(|notice| {
        let message = match notice {
            Notice::Invalid => locale.text(
                "Select one approved lesson.",
                "Selecione uma aula aprovada.",
            ),
            Notice::ConsentRequired => locale.text(
                "Confirm that the lesson may be sent to the configured model.",
                "Confirme que a aula pode ser enviada ao modelo configurado.",
            ),
            Notice::Busy => locale.text(
                "Another draft request is still pending. Open it or wait for it to expire.",
                "Outra solicitação de rascunho ainda está pendente. Abra-a ou aguarde o prazo expirar.",
            ),
            Notice::Conflict => locale.text(
                "This request was already used with different input. Start a new request.",
                "Esta solicitação já foi usada com outros dados. Inicie uma nova solicitação.",
            ),
            Notice::Unavailable => locale.text(
                "The approved local model is not available.",
                "O modelo local aprovado não está disponível.",
            ),
        };
        view! { <div class="form-notice error" role="alert">{message}</div> }.into_any()
    })
}

#[allow(clippy::too_many_arguments)]
fn request_screen(
    locale: Locale,
    program: ProgramRow,
    curriculum: String,
    provider_label: String,
    sources: Vec<Source>,
    request: String,
    csrf: String,
    notice: Option<Notice>,
) -> AnyView {
    let studio = format!("/{}{}", locale.code(), base(&program));
    let action = format!("{studio}/generate{}", query(&curriculum));
    let has_sources = !sources.is_empty();
    let notice = notice_view(locale, notice);
    view! {
        <article id="scenario-generation" class="scenario-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=studio>{locale.text("Lab scenarios", "Cenários de laboratório")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Generate a draft", "Gerar rascunho")}</span>
            </nav>
            <header class="scenario-heading compact">
                <div>
                    <p class="scenario-eyebrow">{program.name}</p>
                    <h1>{locale.text("Generate a lab draft", "Gerar rascunho de laboratório")}</h1>
                </div>
                <p>{locale.text(
                    "The configured model proposes candidate files and a short context. The platform sets the grading rules, and the draft still needs a passing runtime test and independent review.",
                    "O modelo configurado propõe arquivos candidatos e um contexto curto. A plataforma define as regras de correção, e o rascunho ainda precisa passar no teste de execução e na revisão independente.",
                )}</p>
            </header>
            {notice}
            <form class="scenario-compose" method="post" action=action>
                <input type="hidden" name="request" value=request/>
                <input type="hidden" name="csrf" value=csrf/>
                <input type="hidden" name="curriculum" value=curriculum.clone()/>
                <div class="scenario-field">
                    <label for="generation-source">{locale.text("Approved lesson", "Aula aprovada")}</label>
                    <select id="generation-source" name="edition" required disabled=!has_sources>
                        <option value="" selected disabled>{locale.text("Select a lesson", "Selecione uma aula")}</option>
                        {sources.into_iter().map(|source| {
                            let label = format!("{} · {} · {} {} · {}", source.objective_id, source.title,
                                locale.text("revision", "revisão"), source.revision, source.language);
                            view! { <option value=source.edition_id>{label}</option> }
                        }).collect_view()}
                    </select>
                    {(!has_sources).then(|| view! {
                        <small class="scenario-field-error">{locale.text(
                            "This curriculum has no approved lesson with an HTTPS reference.",
                            "Este currículo não tem aula aprovada com referência HTTPS.",
                        )}</small>
                    })}
                </div>
                <label class="scenario-consent">
                    <input type="checkbox" name="consent" value="true" required/>
                    <span>{format!("{} {provider_label}.", locale.text(
                        "Send this approved lesson to",
                        "Enviar esta aula aprovada para",
                    ))}</span>
                </label>
                <button class="exam-primary" type="submit" disabled=!has_sources>
                    {locale.text("Request draft", "Solicitar rascunho")}
                </button>
            </form>
        </article>
    }
    .into_any()
}

#[allow(clippy::too_many_arguments)]
fn receipt_screen(
    locale: Locale,
    program: ProgramRow,
    curriculum: String,
    request: String,
    state: String,
    failure: Option<String>,
    edition_title: String,
    proposal: Option<Proposal>,
    save: Option<Save>,
) -> AnyView {
    let studio = format!("/{}{}", locale.code(), base(&program));
    let receipt = format!("{studio}/generate/{request}{}", query(&curriculum));
    let (label, detail) = match (state.as_str(), failure.as_deref()) {
        ("queued" | "leased", _) => (
            locale.text("Waiting for the local model", "Aguardando o modelo local"),
            locale.text(
                "Refresh to check the request.",
                "Atualize para consultar a solicitação.",
            ),
        ),
        ("completed", _) => (
            locale.text("Draft ready for review", "Rascunho pronto para revisão"),
            locale.text(
                "Review the composed document. Saving it queues the runtime test.",
                "Revise o documento composto. Ao salvar, o teste de execução entra na fila.",
            ),
        ),
        (_, Some("invalid_output")) => (
            locale.text(
                "The model output was rejected",
                "A saída do modelo foi rejeitada",
            ),
            locale.text(
                "It did not satisfy the draft contract. Nothing was saved.",
                "Ela não atendeu ao contrato do rascunho. Nada foi salvo.",
            ),
        ),
        (_, Some("expired")) => (
            locale.text("The request expired", "A solicitação expirou"),
            locale.text("Start a new request.", "Inicie uma nova solicitação."),
        ),
        _ => (
            locale.text("The draft is unavailable", "O rascunho está indisponível"),
            locale.text(
                "The model, lesson or your authoring role changed. Start a new request.",
                "O modelo, a aula ou sua função de autoria mudou. Inicie uma nova solicitação.",
            ),
        ),
    };
    let pending = matches!(state.as_str(), "queued" | "leased");
    view! {
        <article id="scenario-generation-receipt" class="scenario-sheet" data-generation-state=state.clone()>
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=studio.clone()>{locale.text("Lab scenarios", "Cenários de laboratório")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Generated draft", "Rascunho gerado")}</span>
            </nav>
            <header class="scenario-heading compact">
                <div>
                    <p class="scenario-eyebrow">{edition_title}</p>
                    <h1>{label}</h1>
                </div>
                <p role="status">{detail}</p>
            </header>
            {pending.then(|| view! {
                <form method="get" action=receipt.clone()>
                    <input type="hidden" name="curriculum" value=curriculum.clone()/>
                    <button type="submit">{locale.text("Refresh status", "Atualizar estado")}</button>
                </form>
            })}
            {proposal.map(|proposal| view! {
                <section class="scenario-generated" aria-labelledby="generated-title">
                    <h2 id="generated-title">{proposal.title}</h2>
                    <p class="scenario-generated-instructions">{proposal.instructions}</p>
                    <h3>{locale.text("Candidate files", "Arquivos candidatos")}</h3>
                    <ul class="scenario-generated-files">{proposal.candidates.into_iter().map(|name| {
                        let approved = name == proposal.reference;
                        view! { <li data-approved=approved.to_string()><code>{name}</code>
                            {approved.then(|| view! { <span>{locale.text(" · approved digest", " · digest aprovado")}</span> })}
                        </li> }
                    }).collect_view()}</ul>
                </section>
            })}
            {save.map(|save| view! {
                <form id="scenario-generation-save" class="scenario-compose" method="post" action=format!("{studio}/new")>
                    <input type="hidden" name="request" value=save.request/>
                    <input type="hidden" name="csrf" value=save.csrf/>
                    <input type="hidden" name="curriculum" value=save.curriculum/>
                    <input type="hidden" name="objective" value=save.objective/>
                    <div class="scenario-field">
                        <label for="generation-ttl">{locale.text("Time limit in seconds", "Limite de tempo em segundos")}</label>
                        <input id="generation-ttl" name="ttl_seconds" type="number" min="5" max="7200" value="120" required/>
                    </div>
                    <div class="scenario-field">
                        <label for="generation-document">{locale.text("Scenario document", "Documento do cenário")}</label>
                        <textarea id="generation-document" name="document" rows="16" required spellcheck="false">{crate::textarea_text(&save.document)}</textarea>
                    </div>
                    <button class="exam-primary" type="submit">{locale.text(
                        "Save as scenario draft",
                        "Salvar como rascunho de cenário",
                    )}</button>
                </form>
            })}
        </article>
    }
    .into_any()
}

#[component]
pub fn GeneratedLaboratoryScreen(locale: Locale, screen: Screen) -> AnyView {
    match screen {
        Screen::Request {
            program,
            curriculum,
            provider_label,
            sources,
            request,
            csrf,
            notice,
        } => request_screen(
            locale,
            program,
            curriculum,
            provider_label,
            sources,
            request,
            csrf,
            notice,
        ),
        Screen::Receipt {
            program,
            curriculum,
            request,
            state,
            failure,
            edition_title,
            proposal,
            save,
        } => receipt_screen(
            locale,
            program,
            curriculum,
            request,
            state,
            failure,
            edition_title,
            proposal,
            save,
        ),
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn program() -> ProgramRow {
        ProgramRow {
            program_id: "cks".into(),
            name: "CKS".into(),
            listed: true,
            public_id: "program-public".into(),
        }
    }

    #[test]
    fn request_form_requires_a_source_and_explicit_consent() {
        let screen = Screen::Request {
            program: program(),
            curriculum: "1.37".into(),
            provider_label: "OpenAI · gpt-5.5-2026-04-23".into(),
            sources: vec![Source {
                edition_id: "edition".into(),
                title: "Verify releases".into(),
                revision: 2,
                objective_id: "supply-chain-1".into(),
                language: "pt-BR".into(),
            }],
            request: "request".into(),
            csrf: "seal".into(),
            notice: Some(Notice::ConsentRequired),
        };
        assert_eq!(
            screen.path(),
            "/admin/programs/program-public/scenarios/generate?curriculum=1.37"
        );
        let html = view! { <GeneratedLaboratoryScreen locale=Locale::Portuguese screen=screen/> }
            .to_html();
        assert!(html.contains(
            "action=\"/pt-BR/admin/programs/program-public/scenarios/generate?curriculum=1.37\""
        ));
        assert!(html.contains("name=\"consent\" value=\"true\" required"));
        assert!(html.contains("<option value=\"edition\">supply-chain-1 · Verify releases · revisão 2 · pt-BR</option>"));
        assert!(html.contains("Confirme que a aula pode ser enviada"));
        assert!(html.contains("Enviar esta aula aprovada para OpenAI · gpt-5.5-2026-04-23."));
    }

    #[test]
    fn completed_receipt_posts_the_document_to_the_existing_studio_save() {
        let screen = Screen::Receipt {
            program: program(),
            curriculum: "1.37".into(),
            request: "request-uuid".into(),
            state: "completed".into(),
            failure: None,
            edition_title: "Verify releases".into(),
            proposal: Some(Proposal {
                title: "Pick the approved bundle".into(),
                instructions: "Context.".into(),
                candidates: vec!["a.yaml".into(), "b.yaml".into()],
                reference: "b.yaml".into(),
            }),
            save: Some(Save {
                curriculum: "1.37".into(),
                objective: "supply-chain-1".into(),
                document: "{\"id\":\"generated-x\"}".into(),
                request: "request-uuid".into(),
                csrf: "studio-seal".into(),
            }),
        };
        let html =
            view! { <GeneratedLaboratoryScreen locale=Locale::English screen=screen/> }.to_html();
        assert!(html.contains("data-generation-state=\"completed\""));
        assert!(html.contains("action=\"/en-US/admin/programs/program-public/scenarios/new\""));
        assert!(html.contains("name=\"request\" value=\"request-uuid\""));
        assert!(html.contains("name=\"objective\" value=\"supply-chain-1\""));
        assert!(html.contains("<li data-approved=\"true\"><code>b.yaml</code>"));
        assert!(html.contains("Save as scenario draft"));
    }

    #[test]
    fn failed_receipt_offers_no_save() {
        let screen = Screen::Receipt {
            program: program(),
            curriculum: "1.37".into(),
            request: "request-uuid".into(),
            state: "failed".into(),
            failure: Some("invalid_output".into()),
            edition_title: "Verify releases".into(),
            proposal: None,
            save: None,
        };
        let html = view! { <GeneratedLaboratoryScreen locale=Locale::Portuguese screen=screen/> }
            .to_html();
        assert!(html.contains("A saída do modelo foi rejeitada"));
        assert!(!html.contains("scenario-generation-save"));
    }
}
