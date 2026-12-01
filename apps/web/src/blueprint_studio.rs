use super::Locale;
use crate::catalog_admin::ProgramRow;
use leptos::prelude::*;
use std::collections::HashMap;

#[derive(Clone)]
pub struct Item {
    pub id: String,
    pub objective: String,
    pub code: String,
    pub revision: i32,
    pub stem: String,
}

#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub curriculum: String,
    pub language: String,
    pub title: String,
    pub duration_seconds: i32,
    pub access_profile: String,
    pub objective_minimum_bps: Option<i16>,
    pub available: bool,
    pub ever_released: bool,
    pub visibility_version: i64,
    pub item_count: i64,
}

#[derive(Clone)]
pub struct Draft {
    pub curriculum: String,
    pub language: String,
    pub title: String,
    pub duration_seconds: String,
    pub access_profile: String,
    pub objective_minimum: String,
    pub positions: HashMap<String, String>,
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
        options: Vec<Item>,
        notice: Option<Notice>,
    },
    Detail {
        program: ProgramRow,
        row: Row,
        items: Vec<Item>,
        request: String,
        csrf: String,
        notice: Option<Notice>,
    },
}

impl Screen {
    pub fn path(&self) -> String {
        match self {
            Self::Index { program, .. } => blueprint_base(program),
            Self::Create { program, draft, .. } => {
                format!("{}/new{}", blueprint_base(program), draft.query)
            }
            Self::Detail { program, row, .. } => {
                format!("{}/{}", blueprint_base(program), row.id)
            }
        }
    }
}

fn blueprint_base(program: &ProgramRow) -> String {
    format!("/admin/programs/{}/exams", program.public_id)
}

fn localized_base(locale: Locale, program: &ProgramRow) -> String {
    format!("/{}{}", locale.code(), blueprint_base(program))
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

fn objective_minimum_label(locale: Locale, basis_points: Option<i16>) -> String {
    basis_points.map_or_else(
        || locale.text("Not set", "Não definido").to_owned(),
        |value| {
            let absolute = i32::from(value).abs();
            let sign = if value < 0 { "-" } else { "" };
            let separator = match locale {
                Locale::English => ".",
                Locale::Portuguese => ",",
            };
            format!("{sign}{}{separator}{:02}%", absolute / 100, absolute % 100,)
        },
    )
}

fn access_profile_label(locale: Locale, profile: &str) -> &str {
    match profile {
        "timed-practice/1" => locale.text("Timed practice", "Prática cronometrada"),
        "strict-theory-closed-book/1" => {
            locale.text("Strict closed book", "Teoria estrita sem consulta")
        }
        value => value,
    }
}

fn notice_view(locale: Locale, notice: Option<Notice>) -> Option<AnyView> {
    notice.map(|notice| {
        let (class, role, heading, message) = match notice {
            Notice::Created => (
                "blueprint-notice success",
                "status",
                locale.text("Blueprint created.", "Modelo de prova criado."),
                locale.text(
                    "The ordered revisions are now fixed. Review availability before releasing it.",
                    "As revisões ordenadas agora estão fixas. Revise a disponibilidade antes da liberação.",
                ),
            ),
            Notice::Changed => (
                "blueprint-notice success",
                "status",
                locale.text("Availability updated.", "Disponibilidade atualizada."),
                locale.text(
                    "The new visibility version is recorded for this blueprint.",
                    "A nova versão de visibilidade foi registrada para este modelo.",
                ),
            ),
            Notice::Invalid => (
                "blueprint-notice error",
                "alert",
                locale.text("Check the highlighted fields.", "Revise os campos destacados."),
                locale.text(
                    "Keep positions unique and between 1 and 50, then complete every required field.",
                    "Use posições únicas entre 1 e 50 e preencha todos os campos obrigatórios.",
                ),
            ),
            Notice::Conflict => (
                "blueprint-notice error",
                "alert",
                locale.text("The blueprint changed.", "O modelo de prova foi alterado."),
                locale.text(
                    "Reload the current record before submitting another change.",
                    "Recarregue o registro atual antes de enviar outra alteração.",
                ),
            ),
            Notice::NeedsApproval => (
                "blueprint-notice warning",
                "alert",
                locale.text("Approval is still required.", "A aprovação ainda é necessária."),
                locale.text(
                    "Only approved question revisions can be released in an available blueprint.",
                    "Somente revisões de questões aprovadas podem ser liberadas em um modelo disponível.",
                ),
            ),
            Notice::ProgramUnlisted => (
                "blueprint-notice warning",
                "alert",
                locale.text("The program is not listed.", "O programa não está listado."),
                locale.text(
                    "List the program in the catalog before making this blueprint available.",
                    "Liste o programa no catálogo antes de disponibilizar este modelo.",
                ),
            ),
        };

        view! {
            <div id="blueprint-notice" class=class role=role>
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
    let blueprint_count = rows.len();

    view! {
        <article id="blueprint-studio" class="blueprint-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/admin/programs/{}", locale.code(), program.public_id)>
                    {program.name.clone()}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Exam blueprints", "Modelos de prova")}</span>
            </nav>

            <header class="blueprint-heading">
                <div>
                    <p class="blueprint-eyebrow">{locale.text("Examination studio", "Estúdio de avaliações")}</p>
                    <h1>{locale.text("Exam blueprints", "Modelos de prova")}</h1>
                </div>
                <p>{locale.text(
                    "Compose a fixed sequence of approved question revisions, then control when learners can use it.",
                    "Componha uma sequência fixa de revisões de questões aprovadas e controle quando os estudantes poderão usá-la.",
                )}</p>
            </header>

            <section class="blueprint-launch" aria-labelledby="blueprint-launch-title">
                <div>
                    <p class="blueprint-step">{locale.text("Start a blueprint", "Iniciar um modelo")}</p>
                    <h2 id="blueprint-launch-title">{program.name.clone()}</h2>
                    <p>{locale.text(
                        "Choose the curriculum and edition language before arranging the questions.",
                        "Escolha o currículo e o idioma da edição antes de organizar as questões.",
                    )}</p>
                </div>
                {if has_curricula {
                    view! {
                        <form class="blueprint-launch-form" method="get" action=create_action>
                            <div class="blueprint-field">
                                <label for="blueprint-index-curriculum">{locale.text("Curriculum", "Currículo")}</label>
                                <select id="blueprint-index-curriculum" name="curriculum" required>
                                    {curricula.into_iter().map(|curriculum| view! {
                                        <option value=curriculum.clone()>{curriculum.clone()}</option>
                                    }).collect_view()}
                                </select>
                            </div>
                            <div class="blueprint-field">
                                <label for="blueprint-index-language">{locale.text("Language", "Idioma")}</label>
                                <select id="blueprint-index-language" name="language" required>
                                    <option value="pt-BR" selected=locale == Locale::Portuguese>"Português (pt-BR)"</option>
                                    <option value="en-US" selected=locale == Locale::English>"English (en-US)"</option>
                                </select>
                            </div>
                            <button class="blueprint-primary" type="submit">
                                {locale.text("Arrange questions", "Organizar questões")}
                            </button>
                        </form>
                    }.into_any()
                } else {
                    view! {
                        <p class="blueprint-empty compact" role="status">{locale.text(
                            "Create a curriculum before drafting an exam blueprint.",
                            "Crie um currículo antes de elaborar um modelo de prova.",
                        )}</p>
                    }.into_any()
                }}
            </section>

            <section class="blueprint-register" aria-labelledby="blueprint-register-title">
                <div class="blueprint-section-heading">
                    <div>
                        <p class="blueprint-step">{locale.text("Lifecycle register", "Registro do ciclo de vida")}</p>
                        <h2 id="blueprint-register-title">{locale.text("Saved blueprints", "Modelos salvos")}</h2>
                    </div>
                    <span>{blueprint_count}</span>
                </div>

                {if rows.is_empty() {
                    view! {
                        <div class="blueprint-empty" role="status">
                            <strong>{locale.text("No blueprints yet", "Ainda não há modelos")}</strong>
                            <p>{locale.text(
                                "The first fixed exam sequence will appear here after it is saved.",
                                "A primeira sequência fixa de prova aparecerá aqui depois de salva.",
                            )}</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <ol class="blueprint-register-list">
                            {rows.into_iter().map(|row| {
                                let href = format!("{base}/{}", row.id);
                                let status = if row.available {
                                    locale.text("Available", "Disponível")
                                } else if row.ever_released {
                                    locale.text("Unavailable", "Indisponível")
                                } else {
                                    locale.text("Draft", "Rascunho")
                                };
                                let lifecycle = if row.available {
                                    "available"
                                } else if row.ever_released {
                                    "withdrawn"
                                } else {
                                    "draft"
                                };
                                view! {
                                    <li>
                                        <div class="blueprint-register-copy">
                                            <div class="blueprint-register-title">
                                                <a href=href>{row.title}</a>
                                                <span class="blueprint-status" data-state=lifecycle>{status}</span>
                                            </div>
                                            <dl class="blueprint-meta">
                                                <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{row.curriculum}</dd></div>
                                                <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{row.language}</dd></div>
                                                <div><dt>{locale.text("Questions", "Questões")}</dt><dd>{row.item_count}</dd></div>
                                                <div><dt>{locale.text("Duration", "Duração")}</dt><dd>{duration_label(locale, row.duration_seconds)}</dd></div>
                                                <div><dt>{locale.text("Access", "Acesso")}</dt><dd>{access_profile_label(locale, &row.access_profile).to_owned()}</dd></div>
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
    options: Vec<Item>,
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
        objective_minimum,
        positions,
        request,
        csrf,
        query: _,
    } = draft;
    let option_count = options.len();

    view! {
        <article id="blueprint-draft" class="blueprint-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base.clone()>{locale.text("Exam blueprints", "Modelos de prova")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("New blueprint", "Novo modelo")}</span>
            </nav>

            <header class="blueprint-heading compact">
                <h1>{locale.text("Compose an exam", "Montar simulado")}</h1>
                <p>{locale.text(
                    "Each position uses the selected revision of an approved question.",
                    "Cada posição usa a revisão selecionada de uma questão aprovada.",
                )}</p>
            </header>

            {notice}

            <form class="blueprint-compose" method="post" action=action>
                <input type="hidden" name="request" value=request/>
                <input type="hidden" name="csrf" value=csrf/>

                <section class="blueprint-settings" aria-labelledby="blueprint-settings-title">
                    <div class="blueprint-section-heading">
                        <h2 id="blueprint-settings-title">{locale.text("Exam settings", "Configuração do simulado")}</h2>
                    </div>
                    <div class="blueprint-settings-grid">
                        <div class="blueprint-field span-two">
                            <label for="blueprint-title">{locale.text("Blueprint title", "Título do modelo")}</label>
                            <input id="blueprint-title" name="title" value=title required maxlength="512"
                                autocomplete="off" aria-invalid=invalid.then_some("true") autofocus=invalid/>
                        </div>
                        <div class="blueprint-field">
                            <label for="blueprint-curriculum">{locale.text("Curriculum", "Currículo")}</label>
                            <input id="blueprint-curriculum" name="curriculum" value=curriculum required readonly/>
                        </div>
                        <div class="blueprint-field">
                            <label for="blueprint-language">{locale.text("Language", "Idioma")}</label>
                            <input type="hidden" name="language" value=language.clone()/>
                            <input id="blueprint-language" value=if language == "pt-BR" {
                                "Português (pt-BR)"
                            } else {
                                "English (en-US)"
                            } readonly/>
                        </div>
                        <div class="blueprint-field">
                            <label for="blueprint-duration">{locale.text("Duration in seconds", "Duração em segundos")}</label>
                            <input id="blueprint-duration" name="duration_seconds" type="number" min="1" max="14400" step="1"
                                value=duration_seconds required aria-invalid=invalid.then_some("true")/>
                        </div>
                        <div class="blueprint-field">
                            <label for="blueprint-access">{locale.text("Access profile", "Perfil de acesso")}</label>
                            <select id="blueprint-access" name="access_profile" required aria-invalid=invalid.then_some("true")>
                                <option value="timed-practice/1" selected=access_profile == "timed-practice/1">
                                    {locale.text("Timed practice", "Prática cronometrada")}
                                </option>
                                <option value="strict-theory-closed-book/1" selected=access_profile == "strict-theory-closed-book/1">
                                    {locale.text("Strict theory · closed book", "Teoria estrita · sem consulta")}
                                </option>
                            </select>
                        </div>
                        <div class="blueprint-field span-two blueprint-threshold-field">
                            <label for="blueprint-objective-minimum">{locale.text(
                                "Minimum exam score (%)",
                                "Nota mínima da prova (%)",
                            )}</label>
                            <input id="blueprint-objective-minimum" name="objective_minimum" type="number"
                                min="0.01" max="100" step="0.01" inputmode="decimal" value=objective_minimum
                                aria-invalid=invalid.then_some("true") aria-describedby="blueprint-threshold-hint"/>
                            <small id="blueprint-threshold-hint">{locale.text(
                                "Enter a value from 0.01 to 100 or leave blank to omit the cutoff.",
                                "Informe um valor de 0,01 a 100 ou deixe em branco para omitir a nota de corte.",
                            )}</small>
                        </div>
                    </div>
                </section>

                <section class="blueprint-order" aria-labelledby="blueprint-order-title">
                    <div class="blueprint-section-heading">
                        <h2 id="blueprint-order-title">{locale.text("Question order", "Ordem das questões")}</h2>
                    </div>
                    <p class="blueprint-order-guide">{locale.text(
                        "Number included questions consecutively, starting at 1, with up to 50 questions. Leave positions blank for questions you want to exclude.",
                        "Numere as questões incluídas em sequência, a partir de 1, com até 50 questões. Deixe em branco a posição das questões que deseja excluir.",
                    )}</p>

                    {if options.is_empty() {
                        view! {
                            <div class="blueprint-empty" role="status">
                                <strong>{locale.text("No approved questions", "Nenhuma questão aprovada")}</strong>
                                <p>{locale.text(
                                    "Approve question revisions in this curriculum and language before creating a blueprint.",
                                    "Aprove revisões de questões neste currículo e idioma antes de criar um modelo.",
                                )}</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <ol class="blueprint-item-list">
                                {options.into_iter().map(|item| {
                                    let input_id = format!("blueprint-position-{}", item.id);
                                    let field_name = format!("p.{}", item.id);
                                    let position = positions.get(&item.id).cloned().unwrap_or_default();
                                    view! {
                                        <li>
                                            <div class="blueprint-position">
                                                <label for=input_id.clone()>{locale.text("Position", "Posição")}</label>
                                                <input id=input_id name=field_name type="number" min="1" max="50" step="1"
                                                    inputmode="numeric" value=position aria-invalid=invalid.then_some("true")/>
                                            </div>
                                            <div class="blueprint-item-copy">
                                                <div class="blueprint-item-identity">
                                                    <code>{item.code}</code>
                                                    <span>{format!("{} {}", locale.text("revision", "revisão"), item.revision)}</span>
                                                </div>
                                                <p>{item.stem}</p>
                                                <small>{item.objective}</small>
                                            </div>
                                        </li>
                                    }
                                }).collect_view()}
                            </ol>
                        }.into_any()
                    }}
                </section>

                <footer class="blueprint-submit">
                    <p>{locale.text(
                        "The selected revisions and order are fixed when you create the blueprint. Publish it from the detail page when ready.",
                        "As revisões selecionadas e a ordem ficam fixas ao criar o modelo. Publique-o na página de detalhes.",
                    )}</p>
                    <button class="blueprint-primary" type="submit" disabled=option_count == 0>
                        {locale.text("Create blueprint", "Criar modelo")}
                    </button>
                </footer>
            </form>
        </article>
    }
    .into_any()
}

fn detail_specification(locale: Locale, row: &Row) -> AnyView {
    let curriculum = row.curriculum.clone();
    let language = row.language.clone();
    let duration = duration_label(locale, row.duration_seconds);
    let access_profile = access_profile_label(locale, &row.access_profile).to_owned();
    let objective_minimum = objective_minimum_label(locale, row.objective_minimum_bps);
    let item_count = row.item_count;

    view! {
        <section class="blueprint-specification" aria-labelledby="blueprint-specification-title">
            <div class="blueprint-section-heading">
                <h2 id="blueprint-specification-title">{locale.text("Exam settings", "Configuração do simulado")}</h2>
            </div>
            <dl class="blueprint-detail-meta">
                <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{curriculum}</dd></div>
                <div><dt>{locale.text("Edition language", "Idioma da edição")}</dt><dd>{language}</dd></div>
                <div><dt>{locale.text("Duration", "Duração")}</dt><dd>{duration}</dd></div>
                <div><dt>{locale.text("Access profile", "Perfil de acesso")}</dt><dd>{access_profile}</dd></div>
                <div><dt>{locale.text("Minimum exam score", "Nota mínima da prova")}</dt><dd>{objective_minimum}</dd></div>
                <div><dt>{locale.text("Pinned questions", "Questões fixadas")}</dt><dd>{item_count}</dd></div>
            </dl>
        </section>
    }
    .into_any()
}

fn detail_recipe(locale: Locale, items: Vec<Item>) -> AnyView {
    let item_count = items.len();

    view! {
        <section class="blueprint-pinned" aria-labelledby="blueprint-pinned-title">
            <div class="blueprint-section-heading">
                <div>
                    <p class="blueprint-step">{locale.text("Delivery order", "Ordem de aplicação")}</p>
                    <h2 id="blueprint-pinned-title">{locale.text("Pinned revisions", "Revisões fixadas")}</h2>
                </div>
                <span>{item_count}</span>
            </div>
            <p class="blueprint-order-guide">{locale.text(
                "Learners receive this exact order and these exact revisions on every new attempt.",
                "Os estudantes recebem esta ordem e estas revisões exatas em cada nova tentativa.",
            )}</p>
            <ol class="blueprint-pinned-list">
                {items.into_iter().enumerate().map(|(index, item)| view! {
                    <li>
                        <span class="blueprint-pinned-number">{format!("{:02}", index + 1)}</span>
                        <div>
                            <p>{item.stem}</p>
                            <dl>
                                <div><dt>{locale.text("Question", "Questão")}</dt><dd><code>{item.code}</code></dd></div>
                                <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{item.revision}</dd></div>
                                <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{item.objective}</dd></div>
                                <div><dt>{locale.text("Pinned ID", "ID fixado")}</dt><dd><code>{item.id}</code></dd></div>
                            </dl>
                        </div>
                    </li>
                }).collect_view()}
            </ol>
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
    let release_blocked = next_available && !program_listed;
    let availability_copy = if row.available {
        locale.text(
            "Learners can start new attempts with this blueprint.",
            "Os estudantes podem iniciar novas tentativas com este modelo.",
        )
    } else if row.ever_released {
        locale.text(
            "New attempts are paused. Existing attempt snapshots remain unchanged.",
            "Novas tentativas estão pausadas. Tentativas existentes permanecem inalteradas.",
        )
    } else {
        locale.text(
            "This blueprint has never been released to learners.",
            "Este modelo nunca foi liberado para os estudantes.",
        )
    };
    let action_label = if row.available {
        locale.text("Make unavailable", "Tornar indisponível")
    } else if row.ever_released {
        locale.text("Make available again", "Disponibilizar novamente")
    } else {
        locale.text("Release blueprint", "Liberar modelo")
    };
    let visibility_version = row.visibility_version;
    let previously_released = if row.ever_released {
        locale.text("Yes", "Sim")
    } else {
        locale.text("No", "Não")
    };

    view! {
        <aside class="blueprint-lifecycle" aria-labelledby="blueprint-lifecycle-title">
            <p class="blueprint-step">{locale.text("Visibility control", "Controle de visibilidade")}</p>
            <h2 id="blueprint-lifecycle-title">{locale.text("Availability", "Disponibilidade")}</h2>
            <p>{availability_copy}</p>

            <form id="blueprint-availability" class="blueprint-availability" method="post" action=action>
                <input type="hidden" name="request" value=request/>
                <input type="hidden" name="csrf" value=csrf/>
                <input type="hidden" name="version" value=visibility_version/>
                <input type="hidden" name="available" value=next_available.to_string()/>
                <div class="blueprint-field">
                    <label for="blueprint-rationale">{locale.text("Change rationale", "Justificativa da alteração")}</label>
                    <textarea id="blueprint-rationale" name="rationale" rows="5" required maxlength="1000"
                        aria-invalid=invalid.then_some("true") aria-describedby="blueprint-rationale-hint"></textarea>
                    <small id="blueprint-rationale-hint">{locale.text(
                        "Recorded with this visibility version for the authoring audit trail.",
                        "Registrada com esta versão de visibilidade para a trilha de auditoria da autoria.",
                    )}</small>
                </div>
                {release_blocked.then(|| view! {
                    <p class="blueprint-inline-warning">{locale.text(
                        "Catalog listing is required before release.",
                        "É necessário listar o programa no catálogo antes da liberação.",
                    )}</p>
                })}
                <button class="blueprint-primary" type="submit" disabled=release_blocked>{action_label}</button>
            </form>
            <dl class="blueprint-lifecycle-facts">
                <div>
                    <dt>{locale.text("Visibility version", "Versão de visibilidade")}</dt>
                    <dd>{visibility_version}</dd>
                </div>
                <div>
                    <dt>{locale.text("Previously released", "Liberado anteriormente")}</dt>
                    <dd>{previously_released}</dd>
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
    items: Vec<Item>,
    request: String,
    csrf: String,
    notice: Option<Notice>,
) -> AnyView {
    let base = localized_base(locale, &program);
    let action = format!("{base}/{}/availability", row.id);
    let invalid = matches!(notice.as_ref(), Some(Notice::Invalid | Notice::Conflict));
    let notice = notice_view(locale, notice);
    let status = if row.available {
        locale.text("Available", "Disponível")
    } else if row.ever_released {
        locale.text("Unavailable", "Indisponível")
    } else {
        locale.text("Draft", "Rascunho")
    };
    let lifecycle = if row.available {
        "available"
    } else if row.ever_released {
        "withdrawn"
    } else {
        "draft"
    };
    let title = row.title.clone();
    let specification = detail_specification(locale, &row);
    let recipe = detail_recipe(locale, items);
    let availability =
        availability_panel(locale, program.listed, &row, action, request, csrf, invalid);

    view! {
        <article id="blueprint-detail" class="blueprint-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base>{locale.text("Exam blueprints", "Modelos de prova")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{title.clone()}</span>
            </nav>

            <header class="blueprint-heading blueprint-detail-heading">
                <h1>{title}</h1>
                <span class="blueprint-status large" data-state=lifecycle>{status}</span>
            </header>

            {notice}

            <div class="blueprint-detail-grid">
                <div class="blueprint-detail-main">
                    {specification}
                    {recipe}
                </div>
                {availability}
            </div>
        </article>
    }
    .into_any()
}

#[component]
pub fn BlueprintStudioScreen(locale: Locale, screen: Screen) -> AnyView {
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
            items,
            request,
            csrf,
            notice,
        } => detail_screen(locale, program, row, items, request, csrf, notice),
    }
}
