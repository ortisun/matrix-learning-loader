use super::Locale;
use crate::catalog_admin::ProgramRow;
use leptos::prelude::*;

const EXAMPLE_DOCUMENT: &str = r#"{
  "id": "defensive-artifact-check",
  "version": 1,
  "objective": "REPLACE_WITH_SELECTED_OBJECTIVE",
  "title": "Verify a defensive artifact",
  "instructions": "Restore the approved plain-text artifact.",
  "source": "https://example.invalid/defensive-reference",
  "files": [{"name": "approved.txt", "text": "approved\n"}],
  "reference_from": "approved.txt",
  "reference_file": "reference.sha256",
  "criteria": [{"path": "result.txt", "kind": "matching_bytes", "points": 100}]
}"#;

#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub program: String,
    pub program_name: String,
    pub curriculum: String,
    pub objective: String,
    pub code: String,
    pub revision: i64,
    pub title: String,
    pub ttl_seconds: i32,
    pub approved: bool,
    pub terminal_enabled: bool,
}

#[derive(Clone)]
pub struct Material {
    pub row: Row,
    pub document: String,
    pub digest: String,
    pub rationale: Option<String>,
    pub qualification: QualificationState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QualificationState {
    Pending,
    Running,
    Retrying,
    Failed,
    Cancelled,
    Passed,
    LegacyHold,
    Withdrawn,
}

#[derive(Clone)]
pub struct Draft {
    pub curriculum: String,
    pub objective: String,
    pub ttl_seconds: String,
    pub document: String,
    pub request: String,
    pub csrf: String,
    pub query: String,
}

#[derive(Clone)]
pub enum Notice {
    Created,
    Approved,
    Invalid,
    Conflict,
    IndependentReview,
    QualificationRequired,
}

#[derive(Clone)]
pub enum Screen {
    AuthorIndex {
        program: ProgramRow,
        curricula: Vec<String>,
        rows: Vec<Row>,
    },
    Create {
        program: ProgramRow,
        draft: Draft,
        objectives: Vec<(String, String)>,
        notice: Option<Notice>,
        /// A configured laboratory drafting model offers the generation path.
        generation: bool,
    },
    AuthorDetail {
        program: ProgramRow,
        material: Material,
        notice: Option<Notice>,
    },
    ReviewQueue {
        rows: Vec<Row>,
    },
    ReviewDetail {
        material: Material,
        csrf: String,
        notice: Option<Notice>,
    },
}

impl Screen {
    pub fn path(&self) -> String {
        match self {
            Self::AuthorIndex { program, .. } => author_base(program),
            Self::Create { program, draft, .. } => {
                format!("{}/new{}", author_base(program), draft.query)
            }
            Self::AuthorDetail {
                program, material, ..
            } => format!("{}/{}", author_base(program), material.row.id),
            Self::ReviewQueue { .. } => "/review/scenarios".to_owned(),
            Self::ReviewDetail { material, .. } => {
                format!("/review/scenarios/{}", material.row.id)
            }
        }
    }
}

fn author_base(program: &ProgramRow) -> String {
    format!("/admin/programs/{}/scenarios", program.public_id)
}

fn localized_author_base(locale: Locale, program: &ProgramRow) -> String {
    format!("/{}{}", locale.code(), author_base(program))
}

fn localized_review_base(locale: Locale) -> String {
    format!("/{}/review/scenarios", locale.code())
}

fn ttl_label(locale: Locale, seconds: i32) -> String {
    if seconds > 0 && seconds % 60 == 0 {
        let minutes = seconds / 60;
        format!(
            "{minutes} {}",
            if minutes == 1 {
                locale.text("minute", "minuto")
            } else {
                locale.text("minutes", "minutos")
            }
        )
    } else {
        format!("{seconds} {}", locale.text("seconds", "segundos"))
    }
}

fn approval_label(locale: Locale, approved: bool) -> &'static str {
    if approved {
        locale.text("Approved", "Aprovado")
    } else {
        locale.text("Draft", "Rascunho")
    }
}

fn notice_view(locale: Locale, notice: Option<Notice>) -> Option<AnyView> {
    notice.map(|notice| {
        let (class, role, title, message) = match notice {
            Notice::Created => (
                "scenario-notice success",
                "status",
                locale.text("Scenario saved.", "Cenário salvo."),
                locale.text(
                    "This revision is queued for its execution test.",
                    "Esta revisão entrou na fila do teste de execução.",
                ),
            ),
            Notice::Approved => (
                "scenario-notice success",
                "status",
                locale.text("Scenario approved.", "Cenário aprovado."),
                locale.text(
                    "The review applies to this exact document digest.",
                    "A revisão se aplica exatamente a este resumo criptográfico do documento.",
                ),
            ),
            Notice::Invalid => (
                "scenario-notice error",
                "alert",
                locale.text("Check the scenario draft.", "Revise o rascunho do cenário."),
                locale.text(
                    "Complete every required field and provide a supported passive JSON recipe.",
                    "Preencha todos os campos obrigatórios e forneça uma receita JSON passiva compatível.",
                ),
            ),
            Notice::Conflict => (
                "scenario-notice error",
                "alert",
                locale.text("The scenario changed.", "O cenário foi alterado."),
                locale.text(
                    "Reload the current material before submitting it again.",
                    "Recarregue o material atual antes de enviá-lo novamente.",
                ),
            ),
            Notice::IndependentReview => (
                "scenario-notice warning",
                "alert",
                locale.text(
                    "Independent review required.",
                    "Revisão independente obrigatória.",
                ),
                locale.text(
                    "Authors cannot approve their own scenario drafts. Ask another reviewer to inspect this material.",
                    "Autores não podem aprovar os próprios rascunhos de cenário. Peça a outro revisor que examine este material.",
                ),
            ),
            Notice::QualificationRequired => (
                "scenario-notice warning",
                "alert",
                locale.text("Execution test required.", "Teste de execução obrigatório."),
                locale.text(
                    "Approval opens after the worker records a passing test for this revision.",
                    "A aprovação será liberada quando o executor registrar um teste bem-sucedido desta revisão.",
                ),
            ),
        };

        view! {
            <div class=class role=role>
                <strong>{title}</strong>
                <p>{message}</p>
            </div>
        }
        .into_any()
    })
}

fn lifecycle_strip(
    locale: Locale,
    row: &Row,
    qualification: QualificationState,
    previously_reviewed: bool,
) -> AnyView {
    let (approval_state, approval_label) = match (row.approved, qualification) {
        (true, _) => ("approved", locale.text("Approved", "Aprovado")),
        (_, QualificationState::Withdrawn) => ("withdrawn", locale.text("Withdrawn", "Retirado")),
        _ if previously_reviewed => ("pending", locale.text("On hold", "Em espera")),
        _ => ("draft", locale.text("Draft", "Rascunho")),
    };
    let (runtime_state, runtime_label) = match qualification {
        QualificationState::Running => ("running", locale.text("Running", "Em execução")),
        QualificationState::Retrying => ("retrying", locale.text("Retry queued", "Nova tentativa")),
        QualificationState::Failed => ("failed", locale.text("Failed", "Falhou")),
        QualificationState::Cancelled => ("cancelled", locale.text("Cancelled", "Cancelado")),
        QualificationState::Passed => ("passed", locale.text("Passed", "Validado")),
        QualificationState::Withdrawn => ("withdrawn", locale.text("Closed", "Encerrado")),
        QualificationState::LegacyHold => ("pending", locale.text("Pending", "Pendente")),
        QualificationState::Pending => ("pending", locale.text("Queued", "Na fila")),
    };
    let terminal_state = if row.terminal_enabled {
        "enabled"
    } else {
        "disabled"
    };

    view! {
        <dl class="scenario-lifecycle" aria-label=locale.text("Scenario states", "Estados do cenário")>
            <div>
                <dt>{locale.text("Execution test", "Teste de execução")}</dt>
                <dd id="scenario-qualification-state" class="scenario-state" data-state=runtime_state>{runtime_label}</dd>
            </div>
            <div>
                <dt>{locale.text("Editorial approval", "Aprovação editorial")}</dt>
                <dd class="scenario-state" data-state=approval_state>{approval_label}</dd>
            </div>
            <div>
                <dt>{locale.text("Operator terminal", "Terminal do operador")}</dt>
                <dd class="scenario-state" data-state=terminal_state>
                    {if row.terminal_enabled {
                        locale.text("Enabled", "Habilitado")
                    } else {
                        locale.text("Disabled", "Desabilitado")
                    }}
                </dd>
            </div>
        </dl>
    }
    .into_any()
}

fn qualification_progress(
    locale: Locale,
    state: QualificationState,
) -> (&'static str, &'static str) {
    match state {
        QualificationState::Running => (
            locale.text("Execution test in progress", "Teste de execução em andamento"),
            locale.text(
                "The worker is testing this exact revision in Docker.",
                "O executor está testando esta revisão no Docker.",
            ),
        ),
        QualificationState::Retrying => (
            locale.text("Another test is scheduled", "Nova tentativa agendada"),
            locale.text(
                "The worker will retry this revision. Learner access remains unavailable.",
                "O executor tentará novamente. O acesso dos alunos permanece indisponível.",
            ),
        ),
        QualificationState::Failed => (
            locale.text("Execution test failed", "Teste de execução falhou"),
            locale.text(
                "The automatic attempts ended without a passing result.",
                "As tentativas automáticas terminaram sem um resultado válido.",
            ),
        ),
        QualificationState::Cancelled => (
            locale.text("Execution test cancelled", "Teste de execução cancelado"),
            locale.text(
                "This revision is closed for execution testing.",
                "O teste de execução desta revisão foi encerrado.",
            ),
        ),
        QualificationState::LegacyHold => (
            locale.text("Awaiting execution test", "Aguardando teste de execução"),
            locale.text(
                "The previous editorial approval remains on record. Learner access resumes after a passing test.",
                "A decisão editorial anterior foi preservada. O acesso dos alunos volta após um teste bem-sucedido.",
            ),
        ),
        _ => (
            locale.text("Awaiting execution test", "Aguardando teste de execução"),
            locale.text(
                "Approval opens once the worker validates this exact revision.",
                "A aprovação será liberada quando o executor validar esta revisão.",
            ),
        ),
    }
}

fn row_metadata(locale: Locale, row: &Row) -> AnyView {
    view! {
        <dl class="scenario-meta">
            <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{row.curriculum.clone()}</dd></div>
            <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{row.objective.clone()}</dd></div>
            <div><dt>{locale.text("Scenario code", "Código do cenário")}</dt><dd><code>{row.code.clone()}</code></dd></div>
            <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{row.revision}</dd></div>
            <div><dt>{locale.text("Session limit", "Limite da sessão")}</dt><dd>{ttl_label(locale, row.ttl_seconds)}</dd></div>
        </dl>
    }
    .into_any()
}

fn author_index_screen(
    locale: Locale,
    program: ProgramRow,
    curricula: Vec<String>,
    rows: Vec<Row>,
) -> AnyView {
    let base = localized_author_base(locale, &program);
    let create_action = format!("{base}/new");
    let count = rows.len();

    view! {
        <article id="scenario-studio" class="scenario-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/admin/programs/{}", locale.code(), program.public_id)>
                    {program.name.clone()}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Lab scenarios", "Cenários de laboratório")}</span>
            </nav>

            <header class="scenario-heading">
                <div>
                    <p class="scenario-eyebrow">{locale.text("Scenario studio", "Estúdio de cenários")}</p>
                    <h1>{locale.text("Lab scenarios", "Cenários de laboratório")}</h1>
                </div>
                <p>{locale.text(
                    "Draft passive lab recipes, submit exact revisions for review, and inspect terminal readiness separately.",
                    "Elabore receitas passivas de laboratório, envie revisões exatas para análise e acompanhe separadamente a prontidão do terminal.",
                )}</p>
            </header>

            <section class="scenario-launch" aria-labelledby="scenario-launch-title">
                <div>
                    <p class="scenario-step">{locale.text("Create a draft", "Criar um rascunho")}</p>
                    <h2 id="scenario-launch-title">{program.name.clone()}</h2>
                    <p>{locale.text(
                        "Choose the curriculum first; the next screen will list its objectives.",
                        "Escolha primeiro o currículo; a próxima tela mostrará seus objetivos.",
                    )}</p>
                </div>
                {if curricula.is_empty() {
                    view! {
                        <p class="scenario-empty compact" role="status">{locale.text(
                            "Create a curriculum before drafting a scenario.",
                            "Crie um currículo antes de elaborar um cenário.",
                        )}</p>
                    }.into_any()
                } else {
                    view! {
                        <form class="scenario-launch-form" method="get" action=create_action>
                            <div class="scenario-field">
                                <label for="scenario-index-curriculum">{locale.text("Curriculum", "Currículo")}</label>
                                <select id="scenario-index-curriculum" name="curriculum" required>
                                    {curricula.into_iter().map(|curriculum| view! {
                                        <option value=curriculum.clone()>{curriculum.clone()}</option>
                                    }).collect_view()}
                                </select>
                            </div>
                            <button class="scenario-primary" type="submit">
                                {locale.text("Draft scenario", "Elaborar cenário")}
                            </button>
                        </form>
                    }.into_any()
                }}
            </section>

            <section class="scenario-register" aria-labelledby="scenario-register-title">
                <div class="scenario-section-heading">
                    <div>
                        <p class="scenario-step">{locale.text("Revision register", "Registro de revisões")}</p>
                        <h2 id="scenario-register-title">{locale.text("Saved scenarios", "Cenários salvos")}</h2>
                    </div>
                    <span>{count}</span>
                </div>
                {if rows.is_empty() {
                    view! {
                        <div class="scenario-empty" role="status">
                            <strong>{locale.text("No scenario drafts yet", "Ainda não há rascunhos de cenário")}</strong>
                            <p>{locale.text(
                                "Saved revisions will appear here without exposing their private JSON recipe.",
                                "As revisões salvas aparecerão aqui sem expor sua receita JSON privada.",
                            )}</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <ol class="scenario-register-list">
                            {rows.into_iter().map(|row| {
                                let href = format!("{base}/{}", row.id);
                                view! {
                                    <li>
                                        <div class="scenario-register-title">
                                            <div>
                                                <p>{row.code.clone()}</p>
                                                <h3><a href=href>{row.title.clone()}</a></h3>
                                            </div>
                                            <span class="scenario-state" data-state=if row.approved { "approved" } else { "draft" }>
                                                {approval_label(locale, row.approved)}
                                            </span>
                                        </div>
                                        {row_metadata(locale, &row)}
                                    </li>
                                }
                            }).collect_view()}
                        </ol>
                    }.into_any()
                }}
            </section>
        </article>
    }
    .into_any()
}

fn create_screen(
    locale: Locale,
    program: ProgramRow,
    draft: Draft,
    objectives: Vec<(String, String)>,
    notice: Option<Notice>,
    generation: bool,
) -> AnyView {
    let action = format!("{}/new", localized_author_base(locale, &program));
    let generate = format!(
        "{}/generate{}",
        localized_author_base(locale, &program),
        draft.query
    );
    let invalid = matches!(notice.as_ref(), Some(Notice::Invalid | Notice::Conflict));
    let notice = notice_view(locale, notice);
    let Draft {
        curriculum,
        objective,
        ttl_seconds,
        document,
        request,
        csrf,
        query: _,
    } = draft;
    let has_objectives = !objectives.is_empty();

    view! {
        <article id="scenario-draft" class="scenario-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=localized_author_base(locale, &program)>{locale.text("Lab scenarios", "Cenários de laboratório")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("New draft", "Novo rascunho")}</span>
            </nav>

            <header class="scenario-heading compact">
                <div>
                    <p class="scenario-eyebrow">{program.name}</p>
                    <h1>{locale.text("Draft a lab scenario", "Elaborar cenário de laboratório")}</h1>
                </div>
                <p>{locale.text(
                    "Describe existing defensive lab behavior as data. Approval and terminal enablement happen later.",
                    "Descreva como dados um comportamento defensivo de laboratório já compatível. A aprovação e a habilitação do terminal acontecem depois.",
                )}</p>
            </header>

            {notice}

            {generation.then(|| view! {
                <p class="scenario-generation-link">
                    <a href=generate>{locale.text(
                        "Generate a draft from an approved lesson with the configured model",
                        "Gerar um rascunho a partir de uma aula aprovada com o modelo configurado",
                    )}</a>
                </p>
            })}

            <form class="scenario-compose" method="post" action=action>
                <input type="hidden" name="request" value=request/>
                <input type="hidden" name="csrf" value=csrf/>

                <section class="scenario-settings" aria-labelledby="scenario-settings-title">
                    <div class="scenario-section-heading">
                        <div>
                            <h2 id="scenario-settings-title">{locale.text("Curriculum binding", "Vínculo curricular")}</h2>
                        </div>
                    </div>
                    <div class="scenario-settings-grid">
                        <div class="scenario-field">
                            <label for="scenario-curriculum">{locale.text("Curriculum", "Currículo")}</label>
                            <input id="scenario-curriculum" name="curriculum" value=curriculum required readonly/>
                        </div>
                        <div class="scenario-field">
                            <label for="scenario-objective">{locale.text("Objective", "Objetivo")}</label>
                            <select id="scenario-objective" name="objective" required
                                aria-invalid=invalid.then_some("true") disabled=!has_objectives>
                                <option value="" selected=objective.is_empty() disabled>
                                    {locale.text("Select an objective", "Selecione um objetivo")}
                                </option>
                                {objectives.into_iter().map(|(id, label)| {
                                    let selected = objective == id;
                                    let text = format!("{id} — {label}");
                                    view! { <option value=id selected=selected>{text}</option> }
                                }).collect_view()}
                            </select>
                            {(!has_objectives).then(|| view! {
                                <small class="scenario-field-error">{locale.text(
                                    "This curriculum has no objectives available.",
                                    "Este currículo não possui objetivos disponíveis.",
                                )}</small>
                            })}
                        </div>
                        <div class="scenario-field narrow">
                            <label for="scenario-ttl">{locale.text("Session limit in seconds", "Limite da sessão em segundos")}</label>
                            <input id="scenario-ttl" name="ttl_seconds" type="number" min="5" max="7200" step="1"
                                inputmode="numeric" value=ttl_seconds required aria-invalid=invalid.then_some("true")/>
                            <small>{locale.text(
                                "Use 5–7,200 seconds. The operator still controls terminal availability.",
                                "Use de 5 a 7.200 segundos. O operador ainda controla a disponibilidade do terminal.",
                            )}</small>
                        </div>
                    </div>
                </section>

                <section class="scenario-document" aria-labelledby="scenario-document-title">
                    <div class="scenario-section-heading">
                        <div>
                            <h2 id="scenario-document-title">{locale.text("Scenario JSON", "JSON do cenário")}</h2>
                        </div>
                    </div>
                    <div class="scenario-recipe-guide">
                        <p>{locale.text(
                            "Use the existing supported JSON recipe. This editor records data only; it does not add new runnable code capabilities.",
                            "Use a receita JSON já compatível. Este editor registra apenas dados; ele não adiciona novos recursos de código executável.",
                        )}</p>
                        <dl>
                            <div><dt><code>"title"</code></dt><dd>{locale.text("A concise learner-facing name.", "Um nome conciso exibido ao estudante.")}</dd></div>
                            <div><dt><code>"instructions"</code></dt><dd>{locale.text("The defensive task and expected outcome.", "A tarefa defensiva e o resultado esperado.")}</dd></div>
                            <div><dt><code>"objective"</code></dt><dd>{locale.text("Must exactly match the selected objective identifier.", "Deve corresponder exatamente ao identificador do objetivo selecionado.")}</dd></div>
                            <div><dt><code>"files"</code></dt><dd>{locale.text("Neutral, data-only fixture files.", "Arquivos iniciais neutros e compostos apenas por dados.")}</dd></div>
                            <div><dt><code>"criteria"</code></dt><dd>{locale.text("Supported checks that verify observable results.", "Verificações compatíveis que confirmam resultados observáveis.")}</dd></div>
                        </dl>
                    </div>
                    <details class="scenario-example">
                        <summary>{locale.text("Example document", "Exemplo de documento")}</summary>
                        <p>{locale.text(
                            "Replace the uppercase objective placeholder with the selected objective identifier.",
                            "Substitua o marcador de objetivo em maiúsculas pelo identificador do objetivo selecionado.",
                        )}</p>
                        <pre><code>{EXAMPLE_DOCUMENT}</code></pre>
                    </details>
                    <div class="scenario-field scenario-json-field">
                        <label for="scenario-document-input">{locale.text("Editable JSON recipe", "Receita JSON editável")}</label>
                        <textarea id="scenario-document-input" name="document" rows="22" required
                            spellcheck="false" aria-invalid=invalid.then_some("true")
                            aria-describedby="scenario-json-hint">{crate::textarea_text(&document)}</textarea>
                        <small id="scenario-json-hint">{locale.text(
                            "The exact saved document is private to authors and reviewers.",
                            "O documento exato salvo é privado para autores e revisores.",
                        )}</small>
                    </div>
                </section>

                <div class="scenario-submit">
                    <p>{locale.text(
                        "Saving creates a fixed revision for independent review. It does not approve the scenario or enable a terminal.",
                        "Salvar cria uma revisão fixa para análise independente. Isso não aprova o cenário nem habilita um terminal.",
                    )}</p>
                    <button class="scenario-primary" type="submit" disabled=!has_objectives>
                        {locale.text("Save scenario draft", "Salvar rascunho do cenário")}
                    </button>
                </div>
            </form>
        </article>
    }
    .into_any()
}

fn readable_document(document: String) -> String {
    serde_json::from_str::<serde_json::Value>(&document)
        .and_then(|value| serde_json::to_string_pretty(&value))
        .unwrap_or(document)
}

fn author_detail_screen(
    locale: Locale,
    program: ProgramRow,
    material: Material,
    notice: Option<Notice>,
) -> AnyView {
    let Material {
        row,
        document,
        digest,
        rationale,
        qualification,
    } = material;
    let previously_reviewed = rationale.is_some();
    let notice = notice_view(locale, notice);

    view! {
        <article id="scenario-detail" class="scenario-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=localized_author_base(locale, &program)>{locale.text("Lab scenarios", "Cenários de laboratório")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{row.code.clone()}</span>
            </nav>
            <header class="scenario-heading scenario-detail-heading">
                <div>
                    <p class="scenario-eyebrow">{program.name}</p>
                    <h1>{row.title.clone()}</h1>
                </div>
                <p>{locale.text(
                    "Inspect the exact immutable revision and its separate publication controls.",
                    "Examine a revisão imutável exata e seus controles de publicação separados.",
                )}</p>
            </header>

            {notice}
            {lifecycle_strip(locale, &row, qualification, previously_reviewed)}

            <div class="scenario-detail-grid">
                <section class="scenario-material" aria-labelledby="scenario-material-title">
                    <div class="scenario-section-heading">
                        <div>
                            <p class="scenario-step">{locale.text("Private author material", "Material privado do autor")}</p>
                            <h2 id="scenario-material-title">{locale.text("Saved JSON recipe", "Receita JSON salva")}</h2>
                        </div>
                    </div>
                    <pre class="scenario-json"><code>{readable_document(document)}</code></pre>
                </section>

                <aside class="scenario-facts" aria-labelledby="scenario-facts-title">
                    <h2 id="scenario-facts-title">{locale.text("Revision facts", "Dados da revisão")}</h2>
                    {row_metadata(locale, &row)}
                    <dl class="scenario-digest">
                        <div><dt>{locale.text("Document digest", "Resumo criptográfico do documento")}</dt><dd><code>{digest}</code></dd></div>
                    </dl>
                    {rationale.map(|rationale| view! {
                        <div class="scenario-rationale">
                            <h3>{if row.approved {
                                locale.text("Approval rationale", "Justificativa da aprovação")
                            } else {
                                locale.text("Previous approval rationale", "Justificativa da aprovação anterior")
                            }}</h3>
                            <p>{rationale}</p>
                        </div>
                    })}
                </aside>
            </div>
        </article>
    }
    .into_any()
}

fn review_queue_screen(locale: Locale, rows: Vec<Row>) -> AnyView {
    let count = rows.len();
    let base = localized_review_base(locale);

    view! {
        <article id="scenario-review-queue" class="scenario-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/review", locale.code())>{locale.text("Editorial review", "Revisão editorial")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Lab scenarios", "Cenários de laboratório")}</span>
            </nav>
            <header class="scenario-heading">
                <div>
                    <p class="scenario-eyebrow">{locale.text("Independent review", "Revisão independente")}</p>
                    <h1>{locale.text("Scenario review", "Revisão de cenários")}</h1>
                </div>
                <p>{locale.text(
                    "Inspect the private recipe and approve only the exact digest you reviewed.",
                    "Examine a receita privada e aprove somente o resumo criptográfico exato que você revisou.",
                )}</p>
            </header>

            <section class="scenario-register review" aria-labelledby="scenario-review-register-title">
                <div class="scenario-section-heading">
                    <div>
                        <p class="scenario-step">{locale.text("Review queue", "Fila de revisão")}</p>
                        <h2 id="scenario-review-register-title">{locale.text("Awaiting approval", "Aguardando aprovação")}</h2>
                    </div>
                    <span>{count}</span>
                </div>
                {if rows.is_empty() {
                    view! {
                        <div class="scenario-empty" role="status">
                            <strong>{locale.text("Review queue clear", "Fila de revisão vazia")}</strong>
                            <p>{locale.text(
                                "No scenario drafts are waiting for independent approval.",
                                "Nenhum rascunho de cenário aguarda aprovação independente.",
                            )}</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <ol class="scenario-register-list">
                            {rows.into_iter().map(|row| {
                                let href = format!("{base}/{}", row.id);
                                view! {
                                    <li>
                                        <div class="scenario-register-title">
                                            <div>
                                                <p>{row.program_name.clone()}</p>
                                                <h3><a href=href>{row.title.clone()}</a></h3>
                                            </div>
                                            <span class="scenario-state" data-state="draft">{locale.text("Awaiting review", "Aguardando revisão")}</span>
                                        </div>
                                        {row_metadata(locale, &row)}
                                    </li>
                                }
                            }).collect_view()}
                        </ol>
                    }.into_any()
                }}
            </section>
        </article>
    }
    .into_any()
}

fn review_detail_screen(
    locale: Locale,
    material: Material,
    csrf: String,
    notice: Option<Notice>,
) -> AnyView {
    let Material {
        row,
        document,
        digest,
        rationale,
        qualification,
    } = material;
    let previously_reviewed = rationale.is_some();
    let action = format!("{}/{}", localized_review_base(locale), row.id);
    let approved = row.approved;
    let independent_review = matches!(notice.as_ref(), Some(Notice::IndependentReview));
    let invalid = matches!(notice.as_ref(), Some(Notice::Invalid | Notice::Conflict));
    let notice = notice_view(locale, notice);

    view! {
        <article id="scenario-review-detail" class="scenario-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=localized_review_base(locale)>{locale.text("Scenario review", "Revisão de cenários")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{row.code.clone()}</span>
            </nav>
            <header class="scenario-heading scenario-detail-heading">
                <div>
                    <p class="scenario-eyebrow">{row.program_name.clone()}</p>
                    <h1>{row.title.clone()}</h1>
                </div>
                <p>{locale.text(
                    "Compare the full private recipe with its learning scope before recording a decision.",
                    "Compare a receita privada completa com seu escopo de aprendizagem antes de registrar uma decisão.",
                )}</p>
            </header>

            {notice}
            {lifecycle_strip(locale, &row, qualification, previously_reviewed)}

            <div class="scenario-review-grid">
                <section class="scenario-material" aria-labelledby="scenario-review-material-title">
                    <div class="scenario-section-heading">
                        <div>
                            <p class="scenario-step">{locale.text("Exact review material", "Material exato para revisão")}</p>
                            <h2 id="scenario-review-material-title">{locale.text("Private JSON recipe", "Receita JSON privada")}</h2>
                        </div>
                    </div>
                    {row_metadata(locale, &row)}
                    <pre class="scenario-json"><code>{readable_document(document)}</code></pre>
                </section>

                <aside class="scenario-decision" aria-labelledby="scenario-decision-title">
                    <p class="scenario-step">{locale.text("Editorial gate", "Controle editorial")}</p>
                    <h2 id="scenario-decision-title">{locale.text("Approval decision", "Decisão de aprovação")}</h2>
                    <dl class="scenario-digest">
                        <div><dt>{locale.text("Document digest", "Resumo criptográfico do documento")}</dt><dd><code>{digest.clone()}</code></dd></div>
                    </dl>

                    {if approved {
                        view! {
                            <div class="scenario-rationale approved" role="status">
                                <h3>{locale.text("Approved", "Aprovado")}</h3>
                                <p>{rationale.unwrap_or_else(|| locale.text(
                                    "This exact revision passed independent review.",
                                    "Esta revisão exata foi aprovada em revisão independente.",
                                ).to_owned())}</p>
                            </div>
                        }.into_any()
                    } else if qualification == QualificationState::Withdrawn {
                        view! {
                            <div class="scenario-rationale withdrawn" role="status">
                                <h3>{locale.text("Scenario withdrawn", "Cenário retirado")}</h3>
                                <p>{locale.text(
                                    "This revision stays withdrawn when the original approval is submitted again.",
                                    "A revisão continua retirada se a aprovação original for reenviada.",
                                )}</p>
                                <p>{rationale.unwrap_or_default()}</p>
                            </div>
                        }.into_any()
                    } else if qualification != QualificationState::Passed {
                        let (title, message) = qualification_progress(locale, qualification);
                        view! {
                            <div class="scenario-rationale" role="status">
                                <h3>{title}</h3>
                                <p>{message}</p>
                                {rationale.map(|text| view! {
                                    <p><strong>{locale.text("Previous approval", "Aprovação anterior")}</strong> " " {text}</p>
                                })}
                            </div>
                        }.into_any()
                    } else if independent_review {
                        view! {
                            <p class="scenario-review-lock">{locale.text(
                                "Approval is locked for the author of this draft.",
                                "A aprovação está bloqueada para o autor deste rascunho.",
                            )}</p>
                        }.into_any()
                    } else {
                        view! {
                            <form id="scenario-review-approval" class="scenario-review-form" method="post" action=action>
                                <input type="hidden" name="digest" value=digest/>
                                <input type="hidden" name="csrf" value=csrf/>
                                <div class="scenario-field">
                                    <label for="scenario-review-rationale">{locale.text("Review rationale", "Justificativa da revisão")}</label>
                                    <textarea id="scenario-review-rationale" name="rationale" rows="7" required maxlength="2000"
                                        aria-invalid=invalid.then_some("true")>{crate::textarea_text(rationale.as_deref().unwrap_or_default())}</textarea>
                                    <small>{locale.text(
                                        "Explain why this exact defensive, data-only recipe is safe and ready for learners.",
                                        "Explique por que esta receita defensiva exata, composta apenas por dados, é segura e está pronta para os estudantes.",
                                    )}</small>
                                </div>
                                <button class="scenario-primary" type="submit">
                                    {locale.text("Approve exact revision", "Aprovar revisão exata")}
                                </button>
                            </form>
                        }.into_any()
                    }}
                </aside>
            </div>
        </article>
    }
    .into_any()
}

#[component]
pub fn ScenarioStudioScreen(locale: Locale, screen: Screen) -> AnyView {
    match screen {
        Screen::AuthorIndex {
            program,
            curricula,
            rows,
        } => author_index_screen(locale, program, curricula, rows),
        Screen::Create {
            program,
            draft,
            objectives,
            notice,
            generation,
        } => create_screen(locale, program, draft, objectives, notice, generation),
        Screen::AuthorDetail {
            program,
            material,
            notice,
        } => author_detail_screen(locale, program, material, notice),
        Screen::ReviewQueue { rows } => review_queue_screen(locale, rows),
        Screen::ReviewDetail {
            material,
            csrf,
            notice,
        } => review_detail_screen(locale, material, csrf, notice),
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn program() -> ProgramRow {
        ProgramRow {
            program_id: "network-defense".into(),
            name: "Network defense".into(),
            listed: true,
            public_id: "program-public".into(),
        }
    }

    fn row() -> Row {
        Row {
            id: "scenario-public".into(),
            program: "program-public".into(),
            program_name: "Network defense".into(),
            curriculum: "2027".into(),
            objective: "inspect-firewall".into(),
            code: "firewall-audit".into(),
            revision: 2,
            title: "Audit a defensive firewall policy".into(),
            ttl_seconds: 900,
            approved: false,
            terminal_enabled: false,
        }
    }

    fn material() -> Material {
        Material {
            row: row(),
            document: r#"{"title":"Audit <script>alert(1)</script>"}"#.into(),
            digest: "sha256-reviewed-document".into(),
            rationale: None,
            qualification: QualificationState::Passed,
        }
    }

    #[test]
    fn paths_are_locale_free_and_preserve_create_query() {
        let create = Screen::Create {
            program: program(),
            draft: Draft {
                curriculum: "2027".into(),
                objective: String::new(),
                ttl_seconds: "900".into(),
                document: String::new(),
                request: "request".into(),
                csrf: "csrf".into(),
                query: "?curriculum=2027".into(),
            },
            objectives: Vec::new(),
            notice: None,
            generation: false,
        };
        assert_eq!(
            create.path(),
            "/admin/programs/program-public/scenarios/new?curriculum=2027"
        );

        let review = Screen::ReviewDetail {
            material: material(),
            csrf: "csrf".into(),
            notice: None,
        };
        assert_eq!(review.path(), "/review/scenarios/scenario-public");
    }

    #[test]
    fn review_detail_posts_exact_digest_and_escapes_private_json() {
        let screen = Screen::ReviewDetail {
            material: material(),
            csrf: "csrf-token".into(),
            notice: None,
        };

        let html = view! {
            <ScenarioStudioScreen locale=Locale::English screen=screen/>
        }
        .to_html();
        for expected in [
            "id=\"scenario-review-detail\"",
            "id=\"scenario-review-approval\"",
            "action=\"/en-US/review/scenarios/scenario-public\"",
            "name=\"digest\" value=\"sha256-reviewed-document\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "name=\"rationale\"",
            "{\n  \"title\": ",
            "&lt;script&gt;alert(1)&lt;/script&gt;",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(!html.contains("<script>alert(1)</script>"));
    }

    #[test]
    fn review_waits_for_runtime_qualification() {
        let mut pending = material();
        pending.qualification = QualificationState::Pending;
        let screen = Screen::ReviewDetail {
            material: pending,
            csrf: "csrf-token".into(),
            notice: None,
        };
        let html = view! { <ScenarioStudioScreen locale=Locale::English screen=screen/> }.to_html();
        assert!(html.contains("Awaiting execution test"));
        assert!(html.contains("data-state=\"pending\""));
        assert!(html.contains("Queued"));
        assert!(!html.contains("id=\"scenario-review-approval\""));

        for (state, expected) in [
            (QualificationState::Running, "Execution test in progress"),
            (QualificationState::Retrying, "Another test is scheduled"),
            (QualificationState::Failed, "Execution test failed"),
            (QualificationState::Cancelled, "Execution test cancelled"),
        ] {
            let mut revision = material();
            revision.qualification = state;
            let screen = Screen::ReviewDetail {
                material: revision,
                csrf: "csrf-token".into(),
                notice: None,
            };
            let html =
                view! { <ScenarioStudioScreen locale=Locale::English screen=screen/> }.to_html();
            assert!(html.contains(expected));
            assert!(!html.contains("id=\"scenario-review-approval\""));
        }

        let mut held = material();
        held.qualification = QualificationState::LegacyHold;
        held.rationale = Some("Saved before runtime qualification.".into());
        let screen = Screen::ReviewDetail {
            material: held,
            csrf: "csrf-token".into(),
            notice: None,
        };
        let html = view! { <ScenarioStudioScreen locale=Locale::English screen=screen/> }.to_html();
        assert!(html.contains("On hold"));
        assert!(html.contains("Saved before runtime qualification."));
        assert!(!html.contains("Scenario withdrawn"));
        assert!(!html.contains("id=\"scenario-review-approval\""));
    }

    #[test]
    fn retired_approval_keeps_rationale_without_replaying_form() {
        let mut retired = material();
        retired.qualification = QualificationState::Withdrawn;
        retired.rationale = Some("Approved after checking the artifact policy.".into());
        let screen = Screen::ReviewDetail {
            material: retired,
            csrf: "csrf-token".into(),
            notice: None,
        };

        let html = view! {
            <ScenarioStudioScreen locale=Locale::English screen=screen/>
        }
        .to_html();
        assert!(
            html.contains("Scenario withdrawn"),
            "missing retired state: {html}"
        );
        assert!(
            html.contains("Approved after checking the artifact policy."),
            "missing retained rationale: {html}"
        );
        assert!(
            !html.contains("id=\"scenario-review-approval\""),
            "retired decision was replayable: {html}"
        );
    }
}
