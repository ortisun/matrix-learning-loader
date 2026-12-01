use super::Locale;
use crate::catalog_admin::ProgramRow;
use leptos::prelude::*;

#[derive(Clone)]
pub struct Candidate {
    pub edition_id: String,
    pub edition_title: String,
    pub edition_revision: i32,
    pub objective_id: String,
    pub scenario_id: String,
    pub scenario_title: String,
    pub scenario_fingerprint: String,
    pub ttl_seconds: i32,
}

#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub curriculum: String,
    pub language: String,
    pub title: String,
    pub duration_seconds: i32,
    pub edition_id: String,
    pub edition_title: String,
    pub edition_revision: i32,
    pub objective_id: String,
    pub scenario_id: String,
    pub scenario_title: String,
    pub scenario_fingerprint: String,
    pub available: bool,
    pub ever_released: bool,
    pub visibility_version: i64,
    pub eligible: bool,
    pub last_rationale: Option<String>,
    pub access_profile: String,
}

#[derive(Clone)]
pub struct Draft {
    pub curriculum: String,
    pub language: String,
    pub title: String,
    pub duration_seconds: String,
    pub access_profile: String,
    pub task: String,
    pub request: String,
    pub csrf: String,
    pub query: String,
}

#[derive(Clone)]
pub enum Notice {
    Created,
    Changed,
    Invalid,
    Conflict,
    NeedsApproval,
    ProgramUnlisted,
}

#[derive(Clone)]
pub enum Screen {
    Index {
        program: ProgramRow,
        curricula: Vec<String>,
        rows: Vec<Row>,
    },
    Create {
        program: ProgramRow,
        draft: Draft,
        options: Vec<Candidate>,
        notice: Option<Notice>,
    },
    Detail {
        program: ProgramRow,
        row: Row,
        request: String,
        csrf: String,
        notice: Option<Notice>,
    },
}

impl Screen {
    pub fn path(&self) -> String {
        match self {
            Self::Index { program, .. } => practical_base(program),
            Self::Create { program, draft, .. } => {
                format!("{}/new{}", practical_base(program), draft.query)
            }
            Self::Detail { program, row, .. } => {
                format!("{}/{}", practical_base(program), row.id)
            }
        }
    }
}

fn practical_base(program: &ProgramRow) -> String {
    format!("/admin/programs/{}/practical-exams", program.public_id)
}

fn localized_base(locale: Locale, program: &ProgramRow) -> String {
    format!("/{}{}", locale.code(), practical_base(program))
}

pub const TIMED_PROFILE: &str = "timed-practice/1";
pub const CLOSED_BOOK_PROFILE: &str = "strict-practical-closed-book/1";

fn access_profile_label(locale: Locale, profile: &str) -> String {
    match profile {
        TIMED_PROFILE => locale
            .text("Timed practice", "Prática cronometrada")
            .to_owned(),
        CLOSED_BOOK_PROFILE => locale
            .text(
                "Strict practical · closed book",
                "Prática estrita · sem consulta",
            )
            .to_owned(),
        value => value.to_owned(),
    }
}

fn duration_label(locale: Locale, seconds: i32) -> String {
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

fn lifecycle(locale: Locale, row: &Row) -> (&'static str, &'static str) {
    if row.available {
        (locale.text("Published", "Publicado"), "available")
    } else if row.ever_released {
        (locale.text("Unavailable", "Indisponível"), "withdrawn")
    } else {
        (locale.text("Draft", "Rascunho"), "draft")
    }
}

fn notice_view(locale: Locale, notice: Option<Notice>) -> Option<AnyView> {
    notice.map(|notice| {
        let (class, role, heading, message) = match notice {
            Notice::Created => (
                "blueprint-notice success",
                "status",
                locale.text("Practical exam created.", "Simulado prático criado."),
                locale.text(
                    "The exact lesson revision and scenario are fixed. Review availability before releasing it.",
                    "A revisão exata da aula e o cenário estão fixados. Revise a disponibilidade antes da liberação.",
                ),
            ),
            Notice::Changed => (
                "blueprint-notice success",
                "status",
                locale.text("Availability updated.", "Disponibilidade atualizada."),
                locale.text(
                    "The new visibility version and rationale were recorded.",
                    "A nova versão de visibilidade e a justificativa foram registradas.",
                ),
            ),
            Notice::Invalid => (
                "blueprint-notice error",
                "alert",
                locale.text("Check the highlighted fields.", "Revise os campos destacados."),
                locale.text(
                    "Complete every required field and select one eligible task.",
                    "Preencha todos os campos obrigatórios e selecione uma tarefa elegível.",
                ),
            ),
            Notice::Conflict => (
                "blueprint-notice error",
                "alert",
                locale.text("The practical exam changed.", "O simulado prático foi alterado."),
                locale.text(
                    "Reload the current record before submitting another change.",
                    "Recarregue o registro atual antes de enviar outra alteração.",
                ),
            ),
            Notice::NeedsApproval => (
                "blueprint-notice warning",
                "alert",
                locale.text("The source is not eligible.", "A origem não está elegível."),
                locale.text(
                    "Release requires an approved exact lesson revision and scenario.",
                    "A liberação exige uma revisão exata de aula e um cenário aprovados.",
                ),
            ),
            Notice::ProgramUnlisted => (
                "blueprint-notice warning",
                "alert",
                locale.text("The program is not listed.", "O programa não está listado."),
                locale.text(
                    "List the program in the catalog before releasing this practical exam.",
                    "Liste o programa no catálogo antes de liberar este simulado prático.",
                ),
            ),
        };

        view! {
            <div id="practical-blueprint-notice" class=class role=role>
                <strong>{heading}</strong>
                <p>{message}</p>
            </div>
        }
        .into_any()
    })
}

fn index_screen(
    locale: Locale,
    program: ProgramRow,
    curricula: Vec<String>,
    rows: Vec<Row>,
) -> AnyView {
    let base = localized_base(locale, &program);
    let create_action = format!("{base}/new");
    let has_curricula = !curricula.is_empty();

    view! {
        <article id="practical-blueprint-studio" class="blueprint-sheet practical-blueprint-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/admin/programs/{}", locale.code(), program.public_id)>
                    {program.name.clone()}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Practical exams", "Simulados práticos")}</span>
            </nav>

            <header class="blueprint-heading">
                <div>
                    <p class="blueprint-eyebrow">{locale.text("Practical examination studio", "Estúdio de avaliações práticas")}</p>
                    <h1>{locale.text("Practical exams", "Simulados práticos")}</h1>
                </div>
                <p>{locale.text(
                    "Pin one approved lesson revision and scenario, then control when learners can start the task.",
                    "Fixe uma revisão aprovada de aula e um cenário, depois controle quando os estudantes podem iniciar a tarefa.",
                )}</p>
            </header>

            <section class="blueprint-launch" aria-labelledby="practical-blueprint-launch-title">
                <div>
                    <p class="blueprint-step">{locale.text("Choose the source", "Escolha a origem")}</p>
                    <h2 id="practical-blueprint-launch-title">{program.name.clone()}</h2>
                    <p>{locale.text(
                        "Set the curriculum and edition language to see eligible lesson scenarios.",
                        "Defina o currículo e o idioma da edição para ver os cenários de aula elegíveis.",
                    )}</p>
                </div>
                {if has_curricula {
                    view! {
                        <form class="blueprint-launch-form" method="get" action=create_action>
                            <div class="blueprint-field">
                                <label for="practical-index-curriculum">{locale.text("Curriculum", "Currículo")}</label>
                                <select id="practical-index-curriculum" name="curriculum" required>
                                    {curricula.into_iter().map(|curriculum| view! {
                                        <option value=curriculum.clone()>{curriculum.clone()}</option>
                                    }).collect_view()}
                                </select>
                            </div>
                            <div class="blueprint-field">
                                <label for="practical-index-language">{locale.text("Language", "Idioma")}</label>
                                <select id="practical-index-language" name="language" required>
                                    <option value="pt-BR" selected=locale == Locale::Portuguese>"Português (pt-BR)"</option>
                                    <option value="en-US" selected=locale == Locale::English>"English (en-US)"</option>
                                </select>
                            </div>
                            <button class="blueprint-primary" type="submit">
                                {locale.text("Choose a task", "Escolher tarefa")}
                            </button>
                        </form>
                    }.into_any()
                } else {
                    view! {
                        <p class="blueprint-empty compact" role="status">{locale.text(
                            "Create a curriculum before drafting a practical exam.",
                            "Crie um currículo antes de elaborar um simulado prático.",
                        )}</p>
                    }.into_any()
                }}
            </section>

            <section class="blueprint-register" aria-labelledby="practical-blueprint-register-title">
                <div class="blueprint-section-heading">
                    <div>
                        <p class="blueprint-step">{locale.text("Lifecycle register", "Registro do ciclo de vida")}</p>
                        <h2 id="practical-blueprint-register-title">{locale.text("Saved practical exams", "Simulados práticos salvos")}</h2>
                    </div>
                </div>

                {if rows.is_empty() {
                    view! {
                        <div class="blueprint-empty" role="status">
                            <strong>{locale.text("No practical exams yet", "Ainda não há simulados práticos")}</strong>
                            <p>{locale.text(
                                "The first pinned practical task will appear here after it is saved.",
                                "A primeira tarefa prática fixada aparecerá aqui depois de salva.",
                            )}</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <ol class="blueprint-register-list">
                            {rows.into_iter().map(|row| {
                                let href = format!("{base}/{}", row.id);
                                let (status, state) = lifecycle(locale, &row);
                                let eligibility = if row.eligible {
                                    locale.text("Source eligible", "Origem elegível")
                                } else {
                                    locale.text("Source no longer eligible", "Origem não está mais elegível")
                                };
                                view! {
                                    <li>
                                        <div class="blueprint-register-copy">
                                            <div class="blueprint-register-title">
                                                <a href=href>{row.title}</a>
                                                <span class="blueprint-status" data-state=state>{status}</span>
                                            </div>
                                            <dl class="blueprint-meta practical-blueprint-meta">
                                                <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{row.curriculum}</dd></div>
                                                <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{row.language}</dd></div>
                                                <div><dt>{locale.text("Pinned lesson", "Aula fixada")}</dt><dd>{format!("{} · {} {}", row.edition_title, locale.text("revision", "revisão"), row.edition_revision)}</dd></div>
                                                <div><dt>{locale.text("Scenario", "Cenário")}</dt><dd>{row.scenario_title}</dd></div>
                                                <div><dt>{locale.text("Duration", "Duração")}</dt><dd>{duration_label(locale, row.duration_seconds)}</dd></div>
                                                <div><dt>{locale.text("Access", "Acesso")}</dt><dd>{access_profile_label(locale, &row.access_profile)}</dd></div>
                                                <div><dt>{locale.text("Eligibility", "Elegibilidade")}</dt><dd>{eligibility}</dd></div>
                                            </dl>
                                        </div>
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
    options: Vec<Candidate>,
    notice: Option<Notice>,
) -> AnyView {
    let base = localized_base(locale, &program);
    let action = format!("{base}/new");
    let invalid = matches!(notice.as_ref(), Some(Notice::Invalid | Notice::Conflict));
    let notice = notice_view(locale, notice);
    let Draft {
        curriculum,
        language,
        title,
        duration_seconds,
        access_profile,
        task,
        request,
        csrf,
        query: _,
    } = draft;
    let has_options = !options.is_empty();

    view! {
        <article id="practical-blueprint-draft" class="blueprint-sheet practical-blueprint-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base.clone()>{locale.text("Practical exams", "Simulados práticos")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("New practical exam", "Novo simulado prático")}</span>
            </nav>

            <header class="blueprint-heading compact">
                <h1>{locale.text("Compose a practical exam", "Montar simulado prático")}</h1>
                <p>{locale.text(
                    "Choose one exact lesson revision and scenario. That source remains pinned for every learner attempt.",
                    "Escolha uma revisão exata de aula e um cenário. Essa origem permanece fixada em cada tentativa.",
                )}</p>
            </header>

            {notice}

            <form class="blueprint-compose" method="post" action=action>
                <input type="hidden" name="request" value=request/>
                <input type="hidden" name="csrf" value=csrf/>

                <section class="blueprint-settings" aria-labelledby="practical-settings-title">
                    <div class="blueprint-section-heading">
                        <h2 id="practical-settings-title">{locale.text("Exam settings", "Configuração do simulado")}</h2>
                    </div>
                    <div class="blueprint-settings-grid">
                        <div class="blueprint-field span-two">
                            <label for="practical-title">{locale.text("Practical exam title", "Título do simulado prático")}</label>
                            <input id="practical-title" name="title" value=title required maxlength="512"
                                autocomplete="off" aria-invalid=invalid.then_some("true") autofocus=invalid/>
                        </div>
                        <div class="blueprint-field">
                            <label for="practical-curriculum">{locale.text("Curriculum", "Currículo")}</label>
                            <input id="practical-curriculum" name="curriculum" value=curriculum required readonly/>
                        </div>
                        <div class="blueprint-field">
                            <label for="practical-language">{locale.text("Language", "Idioma")}</label>
                            <input id="practical-language" name="language" value=language required readonly/>
                        </div>
                        <div class="blueprint-field">
                            <label for="practical-duration">{locale.text("Exam duration in seconds", "Duração do simulado em segundos")}</label>
                            <input id="practical-duration" name="duration_seconds" type="number" min="5" max="7200" step="1"
                                value=duration_seconds required aria-invalid=invalid.then_some("true")/>
                        </div>
                        <div class="blueprint-field">
                            <label for="practical-access">{locale.text("Access profile", "Perfil de acesso")}</label>
                            <select id="practical-access" name="access_profile" required
                                aria-describedby="practical-access-help" aria-invalid=invalid.then_some("true")>
                                <option value=TIMED_PROFILE selected=access_profile == TIMED_PROFILE>
                                    {access_profile_label(locale, TIMED_PROFILE)}
                                </option>
                                <option value=CLOSED_BOOK_PROFILE selected=access_profile == CLOSED_BOOK_PROFILE>
                                    {access_profile_label(locale, CLOSED_BOOK_PROFILE)}
                                </option>
                            </select>
                            <small id="practical-access-help">{locale.text(
                                "Closed book keeps only the exam and its terminal available until submission or the deadline.",
                                "Sem consulta mantém disponíveis só a prova e o terminal dela até a entrega ou o prazo.",
                            )}</small>
                        </div>
                    </div>
                </section>

                <section class="blueprint-order practical-task-picker" aria-labelledby="practical-task-title">
                    <div class="blueprint-section-heading">
                        <h2 id="practical-task-title">{locale.text("Pinned task", "Tarefa fixada")}</h2>
                    </div>
                    <p class="blueprint-order-guide">{locale.text(
                        "The source scope above comes from the previous step. Return to the register to choose another curriculum or language.",
                        "O escopo de origem acima vem da etapa anterior. Volte ao registro para escolher outro currículo ou idioma.",
                    )}</p>

                    {if options.is_empty() {
                        view! {
                            <div class="blueprint-empty" role="status">
                                <strong>{locale.text("No eligible practical tasks", "Nenhuma tarefa prática elegível")}</strong>
                                <p>{locale.text(
                                    "Approve a lesson revision with a current scenario in this curriculum and language before creating a practical exam.",
                                    "Aprove uma revisão de aula com um cenário vigente neste currículo e idioma antes de criar um simulado prático.",
                                )}</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <fieldset class="practical-choice-tray" aria-invalid=invalid.then_some("true")>
                                <legend class="sr-only">{locale.text("Choose one practical task", "Escolha uma tarefa prática")}</legend>
                                {options.into_iter().map(|candidate| {
                                    let value = format!(
                                        "{}/{}/{}",
                                        candidate.edition_id,
                                        candidate.scenario_id,
                                        candidate.scenario_fingerprint,
                                    );
                                    let input_id = format!(
                                        "practical-task-{}-{}",
                                        candidate.edition_id,
                                        candidate.scenario_id,
                                    );
                                    let selected = task == value;
                                    view! {
                                        <div class="practical-choice">
                                            <input id=input_id.clone() type="radio" name="task" value=value required checked=selected/>
                                            <label for=input_id>
                                                <strong>{candidate.scenario_title}</strong>
                                                <span class="practical-choice-source">{format!(
                                                    "{} · {} {}",
                                                    candidate.edition_title,
                                                    locale.text("revision", "revisão"),
                                                    candidate.edition_revision,
                                                )}</span>
                                                <span>{format!("{}: {}", locale.text("Objective", "Objetivo"), candidate.objective_id)}</span>
                                                <span>{format!("{}: {}", locale.text("Candidate limit", "Limite do candidato"), duration_label(locale, candidate.ttl_seconds))}</span>
                                            </label>
                                        </div>
                                    }
                                }).collect_view()}
                            </fieldset>
                        }.into_any()
                    }}
                </section>

                <footer class="blueprint-submit">
                    <p>{locale.text(
                        "Creating the exam fixes this exact source. Availability is managed separately after creation.",
                        "Criar o simulado fixa esta origem exata. A disponibilidade é gerenciada separadamente depois da criação.",
                    )}</p>
                    <button class="blueprint-primary" type="submit" disabled=!has_options>
                        {locale.text("Create practical exam", "Criar simulado prático")}
                    </button>
                </footer>
            </form>
        </article>
    }
    .into_any()
}

fn source_panel(locale: Locale, row: &Row) -> AnyView {
    let eligibility_state = if row.eligible {
        "eligible"
    } else {
        "ineligible"
    };
    let eligibility = if row.eligible {
        locale.text("Eligible for release", "Elegível para liberação")
    } else {
        locale.text(
            "No longer eligible for release",
            "Não está mais elegível para liberação",
        )
    };

    view! {
        <section class="blueprint-specification" aria-labelledby="practical-source-title">
            <div class="blueprint-section-heading">
                <div>
                    <p class="blueprint-step">{locale.text("Immutable source", "Origem imutável")}</p>
                    <h2 id="practical-source-title">{locale.text("Pinned lesson and scenario", "Aula e cenário fixados")}</h2>
                </div>
                <span class="practical-eligibility" data-state=eligibility_state>{eligibility}</span>
            </div>
            <dl class="blueprint-detail-meta practical-source-meta">
                <div><dt>{locale.text("Lesson", "Aula")}</dt><dd>{row.edition_title.clone()}</dd></div>
                <div><dt>{locale.text("Exact revision", "Revisão exata")}</dt><dd>{row.edition_revision}</dd></div>
                <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd><code>{row.objective_id.clone()}</code></dd></div>
                <div><dt>{locale.text("Scenario", "Cenário")}</dt><dd>{row.scenario_title.clone()}</dd></div>
                <div><dt>{locale.text("Lesson edition ID", "ID da edição da aula")}</dt><dd><code>{row.edition_id.clone()}</code></dd></div>
                <div><dt>{locale.text("Scenario ID", "ID do cenário")}</dt><dd><code>{row.scenario_id.clone()}</code></dd></div>
            </dl>
        </section>
    }
    .into_any()
}

fn settings_panel(locale: Locale, row: &Row) -> AnyView {
    view! {
        <section class="blueprint-specification" aria-labelledby="practical-detail-settings-title">
            <div class="blueprint-section-heading">
                <h2 id="practical-detail-settings-title">{locale.text("Exam settings", "Configuração do simulado")}</h2>
            </div>
            <dl class="blueprint-detail-meta">
                <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{row.curriculum.clone()}</dd></div>
                <div><dt>{locale.text("Edition language", "Idioma da edição")}</dt><dd>{row.language.clone()}</dd></div>
                <div><dt>{locale.text("Duration", "Duração")}</dt><dd>{duration_label(locale, row.duration_seconds)}</dd></div>
                <div><dt>{locale.text("Access profile", "Perfil de acesso")}</dt><dd>{access_profile_label(locale, &row.access_profile)}</dd></div>
            </dl>
        </section>
    }
    .into_any()
}

fn availability_panel(
    locale: Locale,
    program_listed: bool,
    row: &Row,
    action: String,
    request: String,
    csrf: String,
    invalid: bool,
) -> AnyView {
    let next_available = !row.available;
    let release_blocked = next_available && (!program_listed || !row.eligible);
    let action_label = if row.available {
        locale.text("Withdraw practical exam", "Retirar simulado")
    } else if row.ever_released {
        locale.text("Make available again", "Disponibilizar novamente")
    } else {
        locale.text("Publish practical exam", "Publicar simulado")
    };
    let availability_copy = if row.available && (!program_listed || !row.eligible) {
        locale.text(
            "New attempts are paused until the course is listed and the source is eligible.",
            "Novas tentativas estão bloqueadas até que o curso esteja listado e a origem esteja elegível.",
        )
    } else if row.available {
        locale.text(
            "Learners can start new attempts.",
            "Os estudantes podem iniciar novas tentativas.",
        )
    } else if row.ever_released {
        locale.text(
            "New attempts are paused. Existing attempt snapshots remain unchanged.",
            "Novas tentativas estão pausadas. Tentativas existentes permanecem inalteradas.",
        )
    } else {
        locale.text(
            "This practical exam has never been released to learners.",
            "Este simulado prático nunca foi liberado para os estudantes.",
        )
    };
    let blocker = if next_available && !program_listed {
        Some(locale.text(
            "Catalog listing is required before release.",
            "É necessário listar o programa no catálogo antes da liberação.",
        ))
    } else if next_available && !row.eligible {
        Some(locale.text(
            "The pinned source must become eligible before release.",
            "A origem fixada precisa se tornar elegível antes da liberação.",
        ))
    } else {
        None
    };
    let previous_rationale = row.last_rationale.as_deref().unwrap_or(locale.text(
        "No reason recorded for this version.",
        "Sem justificativa registrada para esta versão.",
    ));

    view! {
        <aside class="blueprint-lifecycle" aria-labelledby="practical-lifecycle-title">
            <h2 id="practical-lifecycle-title">{locale.text("Availability", "Disponibilidade")}</h2>
            <p>{availability_copy}</p>

            <form id="practical-blueprint-availability" class="blueprint-availability" method="post" action=action>
                <input type="hidden" name="request" value=request/>
                <input type="hidden" name="csrf" value=csrf/>
                <input type="hidden" name="version" value=row.visibility_version/>
                <input type="hidden" name="available" value=next_available.to_string()/>
                <div class="blueprint-field">
                    <label for="practical-rationale">{locale.text("Change rationale", "Justificativa da alteração")}</label>
                    <textarea id="practical-rationale" name="rationale" rows="5" required maxlength="2000"
                        aria-invalid=invalid.then_some("true") aria-describedby="practical-rationale-hint"></textarea>
                    <small id="practical-rationale-hint">{locale.text(
                        "Recorded with this visibility version for the authoring audit trail.",
                        "Registrada com esta versão de visibilidade para a trilha de auditoria da autoria.",
                    )}</small>
                </div>
                {blocker.map(|message| view! {
                    <p class="blueprint-inline-warning">{message}</p>
                })}
                <button class="blueprint-primary" type="submit" disabled=release_blocked>{action_label}</button>
            </form>

            <dl class="blueprint-lifecycle-facts practical-lifecycle-facts">
                <div>
                    <dt>{locale.text("Visibility version", "Versão de visibilidade")}</dt>
                    <dd>{row.visibility_version}</dd>
                </div>
                <div class="practical-last-rationale">
                    <dt>{locale.text("Last availability reason", "Última justificativa de disponibilidade")}</dt>
                    <dd>{previous_rationale.to_owned()}</dd>
                </div>
            </dl>
        </aside>
    }
    .into_any()
}

fn detail_screen(
    locale: Locale,
    program: ProgramRow,
    row: Row,
    request: String,
    csrf: String,
    notice: Option<Notice>,
) -> AnyView {
    let base = localized_base(locale, &program);
    let action = format!("{base}/{}/availability", row.id);
    let invalid = matches!(notice.as_ref(), Some(Notice::Invalid | Notice::Conflict));
    let notice = notice_view(locale, notice);
    let (status, state) = lifecycle(locale, &row);
    let title = row.title.clone();
    let source = source_panel(locale, &row);
    let settings = settings_panel(locale, &row);
    let availability =
        availability_panel(locale, program.listed, &row, action, request, csrf, invalid);

    view! {
        <article id="practical-blueprint-detail" class="blueprint-sheet practical-blueprint-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base>{locale.text("Practical exams", "Simulados práticos")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{title.clone()}</span>
            </nav>

            <header class="blueprint-heading blueprint-detail-heading">
                <h1>{title}</h1>
                <span class="blueprint-status large" data-state=state>{status}</span>
            </header>

            {notice}

            <div class="blueprint-detail-grid">
                <div class="blueprint-detail-main">
                    {source}
                    {settings}
                </div>
                {availability}
            </div>
        </article>
    }
    .into_any()
}

#[component]
pub fn PracticalBlueprintStudioScreen(locale: Locale, screen: Screen) -> AnyView {
    match screen {
        Screen::Index {
            program,
            curricula,
            rows,
        } => index_screen(locale, program, curricula, rows),
        Screen::Create {
            program,
            draft,
            options,
            notice,
        } => create_screen(locale, program, draft, options, notice),
        Screen::Detail {
            program,
            row,
            request,
            csrf,
            notice,
        } => detail_screen(locale, program, row, request, csrf, notice),
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn program() -> ProgramRow {
        ProgramRow {
            program_id: "networking".into(),
            name: "Networking".into(),
            listed: true,
            public_id: "program-public".into(),
        }
    }

    fn row() -> Row {
        Row {
            id: "practical-public".into(),
            curriculum: "2027".into(),
            language: "en-US".into(),
            title: "Repair the routing table".into(),
            duration_seconds: 1800,
            edition_id: "edition-public".into(),
            edition_title: "Static routing".into(),
            edition_revision: 4,
            objective_id: "route-repair".into(),
            scenario_id: "broken-route".into(),
            scenario_title: "Restore reachability".into(),
            scenario_fingerprint: "sha256-source".into(),
            available: true,
            ever_released: true,
            visibility_version: 7,
            eligible: false,
            last_rationale: Some("Released for the final review.".into()),
            access_profile: CLOSED_BOOK_PROFILE.into(),
        }
    }

    #[test]
    fn paths_are_locale_free_and_keep_the_create_query() {
        let create = Screen::Create {
            program: program(),
            draft: Draft {
                curriculum: "2027".into(),
                language: "en-US".into(),
                title: String::new(),
                duration_seconds: "1800".into(),
                access_profile: TIMED_PROFILE.into(),
                task: String::new(),
                request: "request".into(),
                csrf: "csrf".into(),
                query: "?curriculum=2027&language=en-US".into(),
            },
            options: Vec::new(),
            notice: None,
        };
        assert_eq!(
            create.path(),
            "/admin/programs/program-public/practical-exams/new?curriculum=2027&language=en-US"
        );

        let detail = Screen::Detail {
            program: program(),
            row: row(),
            request: "request".into(),
            csrf: "csrf".into(),
            notice: None,
        };
        assert_eq!(
            detail.path(),
            "/admin/programs/program-public/practical-exams/practical-public"
        );
    }

    #[test]
    fn create_form_posts_exact_task_source_and_keeps_scope_readonly() {
        let screen = Screen::Create {
            program: program(),
            draft: Draft {
                curriculum: "2027".into(),
                language: "en-US".into(),
                title: "Routing practical".into(),
                duration_seconds: "1800".into(),
                access_profile: CLOSED_BOOK_PROFILE.into(),
                task: "edition-public/broken-route/sha256-source".into(),
                request: "request-token".into(),
                csrf: "csrf-token".into(),
                query: "?curriculum=2027&language=en-US".into(),
            },
            options: vec![Candidate {
                edition_id: "edition-public".into(),
                edition_title: "Static routing".into(),
                edition_revision: 4,
                objective_id: "route-repair".into(),
                scenario_id: "broken-route".into(),
                scenario_title: "Restore reachability".into(),
                scenario_fingerprint: "sha256-source".into(),
                ttl_seconds: 900,
            }],
            notice: None,
        };

        let html = view! {
            <PracticalBlueprintStudioScreen locale=Locale::English screen=screen/>
        }
        .to_html();
        for expected in [
            "id=\"practical-blueprint-draft\"",
            "method=\"post\"",
            "action=\"/en-US/admin/programs/program-public/practical-exams/new\"",
            "name=\"curriculum\" value=\"2027\" required readonly",
            "name=\"language\" value=\"en-US\" required readonly",
            "name=\"task\" value=\"edition-public/broken-route/sha256-source\"",
            "Static routing · revision 4",
            "Restore reachability",
            "Objective: route-repair",
            "Candidate limit: 15 minutes",
            "name=\"access_profile\" required",
            "<option value=\"strict-practical-closed-book/1\" selected",
            "Closed book keeps only the exam and its terminal available",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn available_exam_can_be_withdrawn_after_source_becomes_ineligible() {
        let screen = Screen::Detail {
            program: program(),
            row: row(),
            request: "request-token".into(),
            csrf: "csrf-token".into(),
            notice: None,
        };

        let html = view! {
            <PracticalBlueprintStudioScreen locale=Locale::English screen=screen/>
        }
        .to_html();
        for expected in [
            "id=\"practical-blueprint-detail\"",
            "id=\"practical-blueprint-availability\"",
            "name=\"available\" value=\"false\"",
            "No longer eligible for release",
            "Released for the final review.",
            "New attempts are paused until the course is listed and the source is eligible.",
            "Withdraw practical exam",
            "Strict practical · closed book",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
        assert!(
            !html.contains("type=\"submit\" disabled"),
            "withdrawal was disabled: {html}"
        );
    }
}
