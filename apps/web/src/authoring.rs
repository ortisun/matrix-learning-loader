use super::Locale;
use crate::catalog_admin::ProgramRow;
use learning_domain::authoring::is_https_reference;
use leptos::prelude::*;

#[derive(Clone)]
pub struct Studio {
    pub program: ProgramRow,
    pub curricula: Vec<CurriculumRow>,
    pub lessons: Vec<LessonRow>,
}

#[derive(Clone)]
pub struct CurriculumRow {
    pub version: String,
    pub objective_count: i64,
    pub new_lesson_href: String,
}

#[derive(Clone)]
pub struct LessonRow {
    pub edition_id: String,
    pub curriculum_version: String,
    pub objective_id: String,
    pub lesson_id: String,
    pub revision: i32,
    pub language: String,
    pub title: String,
    pub approved: bool,
}

#[derive(Clone)]
pub struct CurriculumForm {
    pub program: ProgramRow,
    pub version: String,
    pub rows: Vec<ObjectiveInput>,
    pub csrf: String,
    pub error: Option<AuthoringError>,
}

#[derive(Clone, Default)]
pub struct ObjectiveInput {
    pub domain: String,
    pub objective: String,
    pub competency: String,
}

#[derive(Clone)]
pub struct LessonForm {
    pub program: ProgramRow,
    pub curriculum: String,
    pub language_query: String,
    pub options: Vec<ObjectiveChoice>,
    pub draft: LessonInput,
    pub csrf: String,
    pub error: Option<AuthoringError>,
    pub origin: Option<String>,
}

#[derive(Clone)]
pub struct ObjectiveChoice {
    pub domain: String,
    pub objective: String,
    pub competency: String,
}

#[derive(Clone)]
pub struct LessonInput {
    pub objective: String,
    pub lesson_id: String,
    pub revision: i32,
    pub language: String,
    pub title: String,
    pub body: String,
    pub sources: String,
}

#[derive(Clone)]
pub struct LessonPreview {
    pub program: ProgramRow,
    pub lesson: LessonRow,
    pub body: String,
    pub sources: Vec<String>,
    pub new_revision_href: Option<String>,
    pub saved: bool,
    pub provenance: Option<super::generated_lesson::GeneratedLessonProvenance>,
}

#[derive(Clone)]
pub enum AuthoringError {
    InvalidCurriculum,
    CurriculumConflict,
    InvalidLesson,
    LessonConflict,
    UnknownObjective,
}

fn studio_path(locale: Locale, program: &ProgramRow) -> String {
    format!("/{}/admin/programs/{}", locale.code(), program.public_id)
}

fn grouped_objectives(choices: Vec<ObjectiveChoice>) -> Vec<(String, Vec<ObjectiveChoice>)> {
    let mut groups: Vec<(String, Vec<ObjectiveChoice>)> = Vec::new();
    for choice in choices {
        if let Some((_, group)) = groups
            .iter_mut()
            .find(|(domain, _)| *domain == choice.domain)
        {
            group.push(choice);
        } else {
            groups.push((choice.domain.clone(), vec![choice]));
        }
    }
    groups
}

#[component]
pub fn StudioScreen(locale: Locale, studio: Studio) -> AnyView {
    let Studio {
        program,
        curricula,
        lessons,
    } = studio;
    let base = studio_path(locale, &program);
    let new_curriculum = format!("{base}/curricula/new");
    let listing = format!("{base}/listing");
    let questions = format!("{base}/questions");
    let exams = format!("{base}/exams");
    let practical_exams = format!("{base}/practical-exams");
    let scenarios = format!("{base}/scenarios");

    view! {
        <article class="authoring-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/admin/programs", locale.code())>
                    {locale.text("Programs", "Programas")}
                </a>
                <span aria-hidden="true">"/"</span>
                <span>{program.name.clone()}</span>
            </nav>

            <header class="authoring-heading">
                <p class="authoring-eyebrow">{locale.text("Course authoring", "Autoria do curso")}</p>
                <h1>{program.name}</h1>
                <p><span>{locale.text("Program ID", "Identificador do programa")}</span>" "<code>{program.program_id}</code></p>
            </header>

            <div class="authoring-toolbar">
                <a href=questions>{locale.text("Question bank", "Banco de questões")}</a>
                <a href=exams>{locale.text("Theoretical exams", "Simulados teóricos")}</a>
                <a href=practical_exams>{locale.text("Practical exams", "Simulados práticos")}</a>
                <a href=scenarios>{locale.text("Lab scenarios", "Cenários de laboratório")}</a>
                <a href=listing>{locale.text("Catalog visibility", "Visibilidade no catálogo")}</a>
                <a class="authoring-primary-link" href=new_curriculum>
                    {locale.text("New curriculum", "Novo currículo")}
                </a>
            </div>

            <div class="authoring-overview">
                <section class="authoring-panel" aria-labelledby="curricula-title">
                    <div class="authoring-section-heading">
                        <h2 id="curricula-title">{locale.text("Curricula", "Currículos")}</h2>
                        <span>{curricula.len()}</span>
                    </div>
                    {if curricula.is_empty() {
                        view! { <p class="authoring-empty">{locale.text(
                            "No curriculum has been registered for this program.",
                            "Nenhum currículo foi cadastrado para este programa.",
                        )}</p> }.into_any()
                    } else {
                        view! { <ul class="authoring-index-list">{curricula.into_iter().map(|row| view! {
                            <li>
                                <div>
                                    <strong>{row.version}</strong>
                                    <small>{format!(
                                        "{}: {}",
                                        locale.text("Objectives", "Objetivos"),
                                        row.objective_count,
                                    )}</small>
                                </div>
                                <a href=row.new_lesson_href>{locale.text("New lesson", "Nova aula")}</a>
                            </li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>

                <section class="authoring-panel" aria-labelledby="lessons-title">
                    <div class="authoring-section-heading">
                        <h2 id="lessons-title">{locale.text("Lesson drafts", "Rascunhos de aula")}</h2>
                        <span>{lessons.len()}</span>
                    </div>
                    {if lessons.is_empty() {
                        view! { <p class="authoring-empty">{locale.text(
                            "No lesson draft has been saved for this program.",
                            "Nenhum rascunho de aula foi salvo para este programa.",
                        )}</p> }.into_any()
                    } else {
                        view! { <ul class="authoring-lesson-list">{lessons.into_iter().map(|lesson| {
                            let preview_href = format!("{base}/lessons/{}", lesson.edition_id);
                            view! { <li>
                                <div class="authoring-lesson-title">
                                    <a href=preview_href>{lesson.title}</a>
                                    <span class="publication-status" data-listed=lesson.approved.to_string()>
                                        {if lesson.approved {
                                            locale.text("Approved", "Aprovada")
                                        } else {
                                            locale.text("Draft", "Rascunho")
                                        }}
                                    </span>
                                </div>
                                <dl class="authoring-metadata">
                                    <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{lesson.curriculum_version}</dd></div>
                                    <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{lesson.objective_id}</dd></div>
                                    <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{lesson.language}</dd></div>
                                    <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{lesson.revision}</dd></div>
                                </dl>
                            </li> }
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>
            </div>
        </article>
    }
    .into_any()
}

#[component]
pub fn CurriculumScreen(locale: Locale, form: CurriculumForm) -> AnyView {
    let CurriculumForm {
        program,
        version,
        mut rows,
        csrf,
        error,
    } = form;
    if rows.is_empty() {
        rows.push(ObjectiveInput::default());
    }
    rows.truncate(32);
    let row_count = rows.len();
    let objective_limit_reached = row_count >= 32;
    let base = studio_path(locale, &program);
    let action = format!("{base}/curricula/new");
    let version_invalid = matches!(
        error.as_ref(),
        Some(AuthoringError::InvalidCurriculum | AuthoringError::CurriculumConflict)
    );
    let rows_invalid = matches!(error.as_ref(), Some(AuthoringError::InvalidCurriculum));
    let error_message = error.as_ref().map(|error| match error {
        AuthoringError::InvalidCurriculum => locale.text(
            "Complete the version and each objective row, or leave an added row entirely blank.",
            "Preencha a versão e cada linha de objetivo, ou deixe uma linha adicionada totalmente em branco.",
        ),
        AuthoringError::CurriculumConflict => locale.text(
            "This curriculum version already exists. Choose another version.",
            "Esta versão do currículo já existe. Escolha outra versão.",
        ),
        _ => locale.text(
            "The curriculum could not be saved.",
            "Não foi possível salvar o currículo.",
        ),
    });

    view! {
        <article class="authoring-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base.clone()>{program.name.clone()}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Curriculum", "Currículo")}</span>
            </nav>
            <header class="authoring-heading compact">
                <p class="authoring-eyebrow">{locale.text("Course structure", "Estrutura do curso")}</p>
                <h1>{locale.text("Curriculum", "Currículo")}</h1>
                <p>{locale.text(
                    "Define the objective inventory used to anchor lesson drafts.",
                    "Defina o inventário de objetivos usado para vincular os rascunhos de aula.",
                )}</p>
            </header>

            <section class="authoring-form-panel" aria-labelledby="curriculum-form-title">
                <h2 id="curriculum-form-title">{program.name}</h2>
                {error_message.map(|message| view! {
                    <p id="authoring-error" class="form-notice error" role="alert">{message}</p>
                })}
                <form class="authoring-form" method="post" action=action>
                    <input type="hidden" name="csrf" value=csrf/>
                    <input type="hidden" name="rows" value=row_count/>

                    <div class="authoring-field narrow">
                        <label for="curriculum-version">{locale.text("Version", "Versão")}</label>
                        <input id="curriculum-version" name="version" value=version required maxlength="64"
                            aria-invalid=version_invalid.then_some("true")
                            aria-describedby=version_invalid.then_some("authoring-error")
                            autofocus=version_invalid/>
                    </div>

                    <div class="authoring-objectives">
                        {rows.into_iter().enumerate().map(|(index, row)| {
                            let domain_id = format!("domain-{index}");
                            let objective_id = format!("objective-{index}");
                            let competency_id = format!("competency-{index}");
                            view! {
                                <fieldset class="authoring-objective-row">
                                    <legend>{format!("{} {}", locale.text("Objective", "Objetivo"), index + 1)}</legend>
                                    <div class="authoring-field">
                                        <label for=domain_id.clone()>{locale.text("Domain", "Domínio")}</label>
                                        <input id=domain_id name=format!("domain_{index}") value=row.domain maxlength="96"
                                            aria-invalid=rows_invalid.then_some("true")/>
                                    </div>
                                    <div class="authoring-field">
                                        <label for=objective_id.clone()>{locale.text("Objective", "Objetivo")}</label>
                                        <input id=objective_id name=format!("objective_{index}") value=row.objective maxlength="96"
                                            aria-invalid=rows_invalid.then_some("true")/>
                                    </div>
                                    <div class="authoring-field competency">
                                        <label for=competency_id.clone()>{locale.text("Competency", "Competência")}</label>
                                        <input id=competency_id name=format!("competency_{index}") value=row.competency maxlength="240"
                                            aria-invalid=rows_invalid.then_some("true")/>
                                    </div>
                                </fieldset>
                            }
                        }).collect_view()}
                    </div>

                    <p class="authoring-hint">{locale.text(
                        "Complete all three fields for an objective. Entirely blank added rows are ignored.",
                        "Preencha os três campos de um objetivo. Linhas adicionadas totalmente em branco são ignoradas.",
                    )}</p>
                    <div class="authoring-actions">
                        <button type="submit" name="action" value="add" formnovalidate=true disabled=objective_limit_reached>
                            {locale.text("Add objective", "Adicionar objetivo")}
                        </button>
                        <button class="primary" type="submit" name="action" value="save">
                            {locale.text("Save curriculum", "Salvar currículo")}
                        </button>
                    </div>
                </form>
            </section>
        </article>
    }
    .into_any()
}

#[component]
pub fn LessonScreen(locale: Locale, form: LessonForm) -> AnyView {
    let LessonForm {
        program,
        curriculum,
        language_query: _,
        options,
        draft,
        csrf,
        error,
        origin,
    } = form;
    let base = studio_path(locale, &program);
    let action = format!("{base}/lessons/new");
    let objective_invalid = matches!(
        error.as_ref(),
        Some(AuthoringError::InvalidLesson | AuthoringError::UnknownObjective)
    );
    let lesson_id_invalid = matches!(
        error.as_ref(),
        Some(AuthoringError::InvalidLesson | AuthoringError::LessonConflict)
    );
    let error_message = error.as_ref().map(|error| match error {
        AuthoringError::InvalidLesson => locale.text(
            "Check the highlighted lesson fields and HTTPS references.",
            "Revise os campos destacados da aula e as referências HTTPS.",
        ),
        AuthoringError::LessonConflict => locale.text(
            "This lesson revision already exists. Return to the program and start the next revision.",
            "Esta revisão da aula já existe. Volte ao programa e inicie a próxima revisão.",
        ),
        AuthoringError::UnknownObjective => locale.text(
            "Choose an objective from this curriculum.",
            "Escolha um objetivo deste currículo.",
        ),
        _ => locale.text(
            "The lesson draft could not be saved.",
            "Não foi possível salvar o rascunho da aula.",
        ),
    });
    let groups = grouped_objectives(options);
    let LessonInput {
        objective,
        lesson_id,
        revision,
        language,
        title,
        body,
        sources,
    } = draft;
    let english = language == "en-US";
    let portuguese = language == "pt-BR";
    let fixed_identity = origin.is_some();
    let objective_field = view! {
        <div class="authoring-field span-two">
            <label for="lesson-objective">{locale.text("Objective", "Objetivo")}</label>
            <select id="lesson-objective" name="objective" required
                aria-invalid=objective_invalid.then_some("true")
                aria-describedby=objective_invalid.then_some("authoring-error")>
                <option value="" selected=objective.is_empty() disabled=true>
                    {locale.text("Choose an objective", "Escolha um objetivo")}
                </option>
                {groups.into_iter().map(|(domain, choices)| view! {
                    <optgroup label=domain>{choices.into_iter().map(|choice| {
                        let selected = choice.objective == objective;
                        let value = choice.objective.clone();
                        view! { <option value=value selected=selected>
                            {format!("{} — {}", choice.objective, choice.competency)}
                        </option> }
                    }).collect_view()}</optgroup>
                }).collect_view()}
            </select>
        </div>
    }
    .into_any();
    let identity_fields = view! {
        <div class="authoring-field">
            <label for="lesson-id">{locale.text("Lesson ID", "Identificador da aula")}</label>
            <input id="lesson-id" name="lesson_id" value=lesson_id required maxlength="96"
                readonly=fixed_identity
                aria-invalid=lesson_id_invalid.then_some("true")
                aria-describedby=lesson_id_invalid.then_some("authoring-error")
                autofocus=lesson_id_invalid/>
        </div>
        <div class="authoring-field">
            <label for="lesson-language">{locale.text("Language", "Idioma")}</label>
            <select id="lesson-language" name=(!fixed_identity).then_some("language") required disabled=fixed_identity>
                <option value="en-US" selected=english>"English (en-US)"</option>
                <option value="pt-BR" selected=portuguese>"Português (pt-BR)"</option>
            </select>
            {fixed_identity.then(|| view! { <input type="hidden" name="language" value=language/> })}
        </div>
        <div class="authoring-field span-two">
            <label for="lesson-title">{locale.text("Title", "Título")}</label>
            <input id="lesson-title" name="title" value=title required maxlength="200"/>
        </div>
    }
    .into_any();
    let content_fields = view! {
        <div class="authoring-field span-two">
            <label for="lesson-body">{locale.text("Content", "Conteúdo")}</label>
            <textarea id="lesson-body" name="body" required rows="16" maxlength="61440">
                {crate::textarea_text(&body)}
            </textarea>
            <small>{locale.text(
                "Plain text, up to 60 KiB of UTF-8. Blank lines separate paragraphs in the preview.",
                "Texto simples, com até 60 KiB em UTF-8. Linhas em branco separam os parágrafos na prévia.",
            )}</small>
        </div>
        <div class="authoring-field span-two">
            <label for="lesson-sources">{locale.text("References", "Referências")}</label>
            <textarea id="lesson-sources" name="sources" required rows="5">
                {crate::textarea_text(&sources)}
            </textarea>
            <small>{locale.text(
                "One HTTPS URL per line.",
                "Uma URL HTTPS por linha.",
            )}</small>
        </div>
    }
    .into_any();

    view! {
        <article class="authoring-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base>{program.name.clone()}</a>
                <span aria-hidden="true">"/"</span>
                <span>{if fixed_identity { locale.text("New revision", "Nova revisão") } else { locale.text("New lesson", "Nova aula") }}</span>
            </nav>
            <header class="authoring-heading compact">
                <p class="authoring-eyebrow">{locale.text("Lesson authoring", "Autoria da aula")}</p>
                <h1>{if fixed_identity { locale.text("New revision", "Nova revisão") } else { locale.text("New lesson", "Nova aula") }}</h1>
                <p>{format!("{}: {curriculum}", locale.text("Curriculum", "Currículo"))}</p>
            </header>

            <section class="authoring-form-panel wide" aria-labelledby="lesson-form-title">
                <h2 id="lesson-form-title">{program.name}</h2>
                {error_message.map(|message| view! {
                    <p id="authoring-error" class="form-notice error" role="alert">{message}</p>
                })}
                <form class="authoring-form" method="post" action=action>
                    <input type="hidden" name="csrf" value=csrf/>
                    <input type="hidden" name="curriculum" value=curriculum/>
                    <input type="hidden" name="revision" value=revision/>
                    {origin.map(|edition| view! { <input type="hidden" name="origin" value=edition/> })}

                    <div class="authoring-form-grid">
                        {objective_field}
                        {identity_fields}
                        {content_fields}
                    </div>

                    <div class="authoring-actions">
                        <button class="primary" type="submit">
                            {locale.text("Save draft", "Salvar rascunho")}
                        </button>
                    </div>
                </form>
            </section>
        </article>
    }
    .into_any()
}

#[component]
pub fn PreviewScreen(locale: Locale, preview: LessonPreview) -> AnyView {
    let LessonPreview {
        program,
        lesson,
        body,
        sources,
        new_revision_href,
        saved,
        provenance,
    } = preview;
    let base = studio_path(locale, &program);
    let safe_sources = sources
        .into_iter()
        .filter(|source| is_https_reference(source))
        .collect::<Vec<_>>();

    view! {
        <article class="authoring-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=base>{program.name}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Lesson preview", "Prévia da aula")}</span>
            </nav>
            <header class="authoring-heading compact">
                <p class="authoring-eyebrow">{locale.text("Persisted edition", "Edição salva")}</p>
                <h1>{locale.text("Lesson preview", "Prévia da aula")}</h1>
                <p>{lesson.title.clone()}</p>
            </header>

            {saved.then(|| view! {
                <p class="form-notice success" role="status">
                    <strong>{locale.text("Draft saved.", "Rascunho salvo.")}</strong>
                </p>
            })}

            <div class="authoring-preview-layout">
                <article class="authoring-preview">
                    <header>
                        <div>
                            <h2>{lesson.title}</h2>
                            <p>{format!(
                                "{} · {} {}",
                                lesson.language,
                                locale.text("revision", "revisão"),
                                lesson.revision,
                            )}</p>
                        </div>
                        <span class="publication-status" data-listed=lesson.approved.to_string()>
                            {if lesson.approved {
                                locale.text("Approved", "Aprovada")
                            } else {
                                locale.text("Draft", "Rascunho")
                            }}
                        </span>
                    </header>
                    <div class="authoring-copy lesson-copy">
                        {super::lesson_text::render_lesson_text(&body, locale, &lesson.edition_id)}
                    </div>
                    <section class="authoring-sources" aria-labelledby="preview-sources-title">
                        <h3 id="preview-sources-title">{locale.text("References", "Referências")}</h3>
                        <ul>{safe_sources.into_iter().map(|source| {
                            let href = source.clone();
                            view! { <li><a href=href rel="noreferrer">{source}</a></li> }
                        }).collect_view()}</ul>
                    </section>
                </article>

                <aside class="authoring-preview-meta" aria-labelledby="edition-details-title">
                    <h2 id="edition-details-title">{locale.text("Edition details", "Detalhes da edição")}</h2>
                    <dl class="authoring-metadata vertical">
                        <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{lesson.curriculum_version}</dd></div>
                        <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{lesson.objective_id}</dd></div>
                        <div><dt>{locale.text("Lesson ID", "Identificador da aula")}</dt><dd>{lesson.lesson_id}</dd></div>
                    </dl>
                    {new_revision_href.map(|href| view! {
                        <a class="authoring-primary-link" href=href>
                            {locale.text("Create next revision", "Criar próxima revisão")}
                        </a>
                    })}
                </aside>
            </div>
            {provenance.map(|provenance| {
                super::generated_lesson::provenance_panel(
                    locale,
                    provenance,
                    "authoring-generation-origin-title",
                )
            })}
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn program() -> ProgramRow {
        ProgramRow {
            program_id: "security-course".into(),
            name: "Security course".into(),
            listed: false,
            public_id: "program-uuid".into(),
        }
    }

    #[test]
    fn studio_links_theoretical_and_practical_exam_authoring_separately() {
        let html = view! { <StudioScreen locale=Locale::Portuguese studio=Studio {
            program: program(), curricula: Vec::new(), lessons: Vec::new(),
        }/> }
        .to_html();
        assert!(
            html.contains("href=\"/pt-BR/admin/programs/program-uuid/exams\">Simulados teóricos")
        );
        assert!(html.contains(
            "href=\"/pt-BR/admin/programs/program-uuid/practical-exams\">Simulados práticos"
        ));
    }

    #[test]
    fn empty_curriculum_form_still_posts_one_indexed_row() {
        let html = view! { <CurriculumScreen locale=Locale::Portuguese form=CurriculumForm {
            program: program(), version: String::new(), rows: Vec::new(), csrf: "csrf-token".into(), error: None,
        }/> }.to_html();
        for expected in [
            "action=\"/pt-BR/admin/programs/program-uuid/curricula/new\"",
            "name=\"rows\" value=\"1\"",
            "name=\"domain_0\"",
            "name=\"objective_0\"",
            "name=\"competency_0\"",
            "name=\"action\" value=\"add\"",
            "formnovalidate",
            "Adicionar objetivo",
            "Salvar currículo",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn lesson_form_posts_complete_draft_without_query_parameters() {
        let html = view! { <LessonScreen locale=Locale::English form=LessonForm {
            program: program(), curriculum: "2026.1".into(), language_query: "?curriculum=2026.1".into(),
            options: vec![ObjectiveChoice { domain: "Setup".into(), objective: "setup-5".into(), competency: "Binary integrity".into() }],
            draft: LessonInput { objective: "setup-5".into(), lesson_id: "binary-integrity".into(), revision: 2,
                language: "en-US".into(), title: "Verify binaries".into(), body: "Lesson body".into(),
                sources: "https://kubernetes.io/docs/".into() },
            csrf: "csrf-token".into(), error: None, origin: None,
        }/> }.to_html();
        assert!(html.contains("action=\"/en-US/admin/programs/program-uuid/lessons/new\""));
        assert!(!html.contains("lessons/new?"));
        for field in [
            "curriculum",
            "objective",
            "lesson_id",
            "revision",
            "language",
            "title",
            "body",
            "sources",
            "csrf",
        ] {
            assert!(
                html.contains(&format!("name=\"{field}\"")),
                "missing {field} in {html}"
            );
        }
        assert!(html.contains("<optgroup label=\"Setup\">"));
    }

    #[test]
    fn lesson_form_keeps_closing_textarea_markup_inert() {
        let marker = "</textarea><template data-inert-marker=\"true\">marker</template>";
        let html = view! { <LessonScreen locale=Locale::English form=LessonForm {
            program: program(), curriculum: "2026.1".into(), language_query: "?curriculum=2026.1".into(),
            options: vec![ObjectiveChoice { domain: "Setup".into(), objective: "setup-5".into(), competency: "Binary integrity".into() }],
            draft: LessonInput { objective: "setup-5".into(), lesson_id: "binary-integrity".into(), revision: 2,
                language: "en-US".into(), title: "Verify binaries".into(), body: marker.into(),
                sources: format!("https://example.invalid/reference\n{marker}") },
            csrf: "csrf-token".into(), error: None, origin: None,
        }/> }.to_html();

        assert!(html.contains(
            "&lt;/textarea&gt;&lt;template data-inert-marker=\"true\"&gt;marker&lt;/template&gt;"
        ));
        assert!(!html.contains("</textarea><template data-inert-marker"));
        assert!(!html.contains("<template data-inert-marker"));
    }

    #[test]
    fn preview_links_next_revision_and_filters_non_https_sources() {
        let html = view! { <PreviewScreen locale=Locale::Portuguese preview=LessonPreview {
            program: program(),
            lesson: LessonRow { edition_id: "edition-uuid".into(), curriculum_version: "2026.1".into(),
                objective_id: "setup-5".into(), lesson_id: "binary-integrity".into(), revision: 1,
                language: "pt-BR".into(), title: "Integridade".into(), approved: false },
            body: "Primeiro.\n\nSegundo.".into(),
            sources: vec!["https://kubernetes.io/docs/".into(), "javascript:alert(1)".into()],
            new_revision_href: Some("/pt-BR/admin/programs/program-uuid/lessons/new?curriculum=2026.1".into()), saved: true,
            provenance: Some(super::super::generated_lesson::GeneratedLessonProvenance {
                text: "Afirmação <original>".into(), quote: "Trecho & verificado".into(),
                title: "Aula de origem".into(), source_id: "source-edition".into(), locale: "en-US".into(),
                content_hash: "source-proof".into(), model_id: "local-model".into(),
                model_digest: "model-proof".into(), receipt_id: "private-receipt".into(), revision: 3, ordinal: 2,
            }),
        }/> }.to_html();
        assert!(html.contains("Prévia da aula"));
        assert!(html.contains("Rascunho salvo."));
        assert!(html.contains("https://kubernetes.io/docs/"));
        assert!(!html.contains("javascript:alert"));
        assert!(html.contains("Criar próxima revisão"));
        assert!(html.contains("Origem do rascunho gerado"));
        assert!(html.contains("Afirmação &lt;original&gt;"));
        assert!(html.contains("Trecho &amp; verificado"));
        assert!(html.contains("href=\"/en-US/lessons/source-edition\""));
        assert!(html.contains("local-model"));
        assert!(html.contains("source-proof"));
        assert!(html.contains("model-proof"));
        assert!(!html.contains("private-receipt"));
    }
}
