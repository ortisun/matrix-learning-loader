use super::Locale;
use crate::{authoring::ObjectiveChoice, catalog_admin::ProgramRow, editorial::EditorialError};
use learning_domain::{assessment::SingleChoiceOption, authoring::is_https_reference};
use leptos::prelude::*;
use serde::Deserialize;

#[derive(Clone)]
pub struct QuestionRow {
    pub item_uuid: String,
    pub curriculum: String,
    pub objective: String,
    pub item_id: String,
    pub revision: i32,
    pub language: String,
    pub stem: String,
    pub approved: bool,
}

#[derive(Clone, Deserialize)]
pub struct QuestionMaterial {
    pub stem: String,
    pub options: Vec<SingleChoiceOption>,
    pub references: Vec<String>,
    pub correct_option_id: String,
    pub correct_feedback: String,
    pub incorrect_feedback: String,
}

#[derive(Clone)]
pub struct Bank {
    pub program: ProgramRow,
    pub curricula: Vec<(String, String)>,
    pub questions: Vec<QuestionRow>,
}

#[derive(Clone)]
pub struct QuestionInput {
    pub objective: String,
    pub item_id: String,
    pub revision: i32,
    pub language: String,
    pub stem: String,
    pub options: Vec<SingleChoiceOption>,
    pub correct_index: String,
    pub correct_feedback: String,
    pub incorrect_feedback: String,
    pub references: String,
}

#[derive(Clone)]
pub struct QuestionForm {
    pub program: ProgramRow,
    pub curriculum: String,
    pub language_query: String,
    pub objectives: Vec<ObjectiveChoice>,
    pub draft: QuestionInput,
    pub csrf: String,
    pub error: Option<QuestionError>,
}

#[derive(Clone)]
pub enum QuestionError {
    Invalid,
    Conflict,
}

#[derive(Clone)]
pub struct ReviewEntry {
    pub program_uuid: String,
    pub program_name: String,
    pub question: QuestionRow,
}

/// A program with drafts waiting for review.
#[derive(Clone)]
pub struct ReviewProgram {
    pub uuid: String,
    pub name: String,
    pub waiting: i64,
}

/// One page of 50 waiting drafts.
#[derive(Clone)]
pub struct ReviewQueue {
    pub entries: Vec<ReviewEntry>,
    pub programs: Vec<ReviewProgram>,
    /// The program the queue is narrowed to, if any.
    pub program: Option<String>,
    pub page: u32,
    /// Drafts that match the filter, across all pages.
    pub matching: i64,
}

/// Drafts per page of the review queue, as in `assessment.reviewer_question_page`.
const QUEUE_PAGE: i64 = 50;

fn queue_path(locale: Locale, program: Option<&str>, page: u32) -> String {
    let mut query = Vec::new();
    if let Some(program) = program {
        query.push(format!("program={program}"));
    }
    if page > 1 {
        query.push(format!("page={page}"));
    }
    let base = format!("/{}/review/questions", locale.code());
    if query.is_empty() {
        base
    } else {
        format!("{base}?{}", query.join("&"))
    }
}

#[derive(Clone)]
pub struct ReviewDecision {
    pub digest: String,
    pub csrf: String,
    pub rationale: String,
    pub approval: Option<String>,
    pub own_draft: bool,
    pub error: Option<EditorialError>,
}

#[derive(Clone)]
pub struct QuestionDetail {
    pub program_uuid: String,
    pub program_name: String,
    pub question: QuestionRow,
    pub material: QuestionMaterial,
    pub new_revision_href: Option<String>,
    pub review: Option<ReviewDecision>,
    pub saved: bool,
}

fn bank_path(locale: Locale, program_uuid: &str) -> String {
    format!("/{}/admin/programs/{program_uuid}/questions", locale.code())
}

fn review_path(locale: Locale, program_uuid: &str, item_uuid: &str) -> String {
    format!(
        "/{}/review/programs/{program_uuid}/questions/{item_uuid}",
        locale.code()
    )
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

fn six_options(mut options: Vec<SingleChoiceOption>) -> Vec<SingleChoiceOption> {
    options.truncate(6);
    while options.len() < 6 {
        options.push(SingleChoiceOption {
            id: format!("option-{}", options.len() + 1),
            text: String::new(),
        });
    }
    options
}

#[component]
pub fn BankScreen(locale: Locale, bank: Bank) -> AnyView {
    let Bank {
        program,
        curricula,
        questions,
    } = bank;
    let base = bank_path(locale, &program.public_id);

    view! {
        <article class="question-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/admin/programs/{}", locale.code(), program.public_id)>{program.name.clone()}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Question bank", "Banco de questões")}</span>
            </nav>
            <header class="question-heading">
                <p class="question-eyebrow">{locale.text("Assessment authoring", "Autoria de avaliações")}</p>
                <h1>{locale.text("Question bank", "Banco de questões")}</h1>
                <p>{program.name}</p>
            </header>

            <div class="question-bank-layout">
                <section class="question-curricula" aria-labelledby="question-curricula-title">
                    <h2 id="question-curricula-title">{locale.text("Create by curriculum", "Criar por currículo")}</h2>
                    {if curricula.is_empty() {
                        view! { <p class="question-empty">{locale.text(
                            "Create a curriculum before drafting questions.",
                            "Crie um currículo antes de elaborar questões.",
                        )}</p> }.into_any()
                    } else {
                        view! { <ul>{curricula.into_iter().map(|(version, href)| view! {
                            <li><span>{version}</span><a href=href>{locale.text("New question", "Nova questão")}</a></li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>

                <section class="question-register" aria-labelledby="question-register-title">
                    <h2 id="question-register-title">{locale.text("Saved questions", "Questões salvas")}</h2>
                    {if questions.is_empty() {
                        view! { <p class="question-empty" role="status">{locale.text(
                            "No question drafts have been saved.",
                            "Nenhum rascunho de questão foi salvo.",
                        )}</p> }.into_any()
                    } else {
                        view! { <ul>{questions.into_iter().map(|question| {
                            let href = format!("{base}/{}", question.item_uuid);
                            view! { <li>
                                <div class="question-row-title">
                                    <a href=href>{question.stem}</a>
                                    <span class="publication-status" data-listed=question.approved.to_string()>
                                        {if question.approved {
                                            locale.text("Approved", "Aprovada")
                                        } else {
                                            locale.text("Draft", "Rascunho")
                                        }}
                                    </span>
                                </div>
                                <dl class="question-metadata">
                                    <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{question.curriculum}</dd></div>
                                    <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{question.objective}</dd></div>
                                    <div><dt>{locale.text("Question ID", "Identificador da questão")}</dt><dd>{question.item_id}</dd></div>
                                    <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{question.language}</dd></div>
                                    <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{question.revision}</dd></div>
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
pub fn QuestionFormScreen(locale: Locale, form: QuestionForm) -> AnyView {
    let QuestionForm {
        program,
        curriculum,
        language_query: _,
        objectives,
        draft,
        csrf,
        error,
    } = form;
    let action = format!("{}/new", bank_path(locale, &program.public_id));
    let QuestionInput {
        objective,
        item_id,
        revision,
        language,
        stem,
        options,
        correct_index,
        correct_feedback,
        incorrect_feedback,
        references,
    } = draft;
    let english = language == "en-US";
    let portuguese = language == "pt-BR";
    let invalid = matches!(error.as_ref(), Some(QuestionError::Invalid));
    let error_message = error.as_ref().map(|error| match error {
        QuestionError::Invalid => locale.text(
            "Check the question, at least two answer options, the answer key, feedback, and HTTPS references.",
            "Revise a questão, pelo menos duas opções de resposta, o gabarito, o feedback e as referências HTTPS.",
        ),
        QuestionError::Conflict => locale.text(
            "This question revision already exists. Return to the bank and start the next revision.",
            "Esta revisão da questão já existe. Volte ao banco e inicie a próxima revisão.",
        ),
    });
    let groups = grouped_objectives(objectives);
    let metadata_fields = view! {
        <div class="question-form-grid">
            <div class="question-field span-two">
                <label for="question-objective">{locale.text("Objective", "Objetivo")}</label>
                <select id="question-objective" name="objective" required
                    aria-invalid=invalid.then_some("true")
                    aria-describedby=invalid.then_some("question-form-error")>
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
            <div class="question-field">
                <label for="question-id">{locale.text("Question ID", "Identificador da questão")}</label>
                <input id="question-id" name="item_id" value=item_id required maxlength="128"
                    aria-invalid=error.is_some().then_some("true")
                    aria-describedby=error.is_some().then_some("question-form-error")/>
            </div>
            <div class="question-field">
                <label for="question-language">{locale.text("Language", "Idioma")}</label>
                <select id="question-language" name="language" required>
                    <option value="en-US" selected=english>"English (en-US)"</option>
                    <option value="pt-BR" selected=portuguese>"Português (pt-BR)"</option>
                </select>
            </div>
            <div class="question-field span-two">
                <label for="question-stem">{locale.text("Question", "Questão")}</label>
                <textarea id="question-stem" name="stem" required rows="5" maxlength="16384">
                    {crate::textarea_text(&stem)}
                </textarea>
            </div>
        </div>
    }
    .into_any();
    let option_fields = view! {
        <fieldset class="question-options">
            <legend>{locale.text("Ordered answer options", "Opções de resposta em ordem")}</legend>
            <ol>{six_options(options).into_iter().enumerate().map(|(index, option)| {
                let input_id = format!("question-option-{index}");
                let required = index < 2;
                view! { <li>
                    <input type="hidden" name=format!("option_id_{index}") value=option.id/>
                    <div class="question-field">
                        <label for=input_id.clone()>{format!("{} {}{}",
                            locale.text("Option", "Opção"), index + 1,
                            if required { "" } else { locale.text(" (optional)", " (opcional)") },
                        )}</label>
                        <input id=input_id name=format!("option_{index}") value=option.text required=required maxlength="8192"/>
                    </div>
                </li> }
            }).collect_view()}</ol>
        </fieldset>
    }
    .into_any();
    let feedback_fields = view! {
        <div class="question-form-grid">
            <div class="question-field">
                <label for="correct-index">{locale.text("Correct option", "Opção correta")}</label>
                <select id="correct-index" name="correct_index" required>
                    <option value="" selected=correct_index.is_empty() disabled=true>
                        {locale.text("Choose the correct option", "Escolha a opção correta")}
                    </option>
                    {(0..6).map(|index| {
                        let value = index.to_string();
                        let selected = value == correct_index;
                        view! { <option value=value selected=selected>
                            {format!("{} {}", locale.text("Option", "Opção"), index + 1)}
                        </option> }
                    }).collect_view()}
                </select>
            </div>
            <div class="question-field span-two">
                <label for="correct-feedback">{locale.text("Correct-answer feedback", "Feedback da resposta correta")}</label>
                <textarea id="correct-feedback" name="correct_feedback" required rows="4" maxlength="16384">
                    {crate::textarea_text(&correct_feedback)}
                </textarea>
            </div>
            <div class="question-field span-two">
                <label for="incorrect-feedback">{locale.text("Incorrect-answer feedback", "Feedback da resposta incorreta")}</label>
                <textarea id="incorrect-feedback" name="incorrect_feedback" required rows="4" maxlength="16384">
                    {crate::textarea_text(&incorrect_feedback)}
                </textarea>
            </div>
            <div class="question-field span-two">
                <label for="question-references">{locale.text("References", "Referências")}</label>
                <textarea id="question-references" name="references" required rows="5">
                    {crate::textarea_text(&references)}
                </textarea>
                <small>{locale.text(
                    "One HTTPS URL per line, up to 32 references.",
                    "Uma URL HTTPS por linha, com até 32 referências.",
                )}</small>
            </div>
        </div>
    }
    .into_any();

    view! {
        <article class="question-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=bank_path(locale, &program.public_id)>{locale.text("Question bank", "Banco de questões")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("New question", "Nova questão")}</span>
            </nav>
            <header class="question-heading compact">
                <p class="question-eyebrow">{program.name.clone()}</p>
                <h1>{locale.text("New question", "Nova questão")}</h1>
                <p>{format!("{}: {curriculum}", locale.text("Curriculum", "Currículo"))}</p>
            </header>
            <section class="question-form-panel" aria-labelledby="question-form-title">
                <h2 id="question-form-title">{locale.text("Question draft", "Rascunho da questão")}</h2>
                {error_message.map(|message| view! {
                    <p id="question-form-error" class="form-notice error" role="alert">{message}</p>
                })}
                <form class="question-form" method="post" action=action>
                    <input type="hidden" name="curriculum" value=curriculum/>
                    <input type="hidden" name="revision" value=revision/>
                    <input type="hidden" name="csrf" value=csrf/>
                    {metadata_fields}
                    {option_fields}
                    {feedback_fields}
                    <button class="question-primary" type="submit">{locale.text("Save draft", "Salvar rascunho")}</button>
                </form>
            </section>
        </article>
    }
    .into_any()
}

fn queue_filters(locale: Locale, queue: &ReviewQueue) -> AnyView {
    if queue.programs.len() < 2 && queue.program.is_none() {
        return ().into_any();
    }
    let total: i64 = queue.programs.iter().map(|program| program.waiting).sum();
    view! {
        <nav class="question-queue-programs" aria-label=locale.text("Programs", "Programas")>
            <ul>
                <li><a href=queue_path(locale, None, 1) aria-current=queue.program.is_none().then_some("page")>
                    {locale.text("All programs", "Todos os programas")}<small>{total}</small></a></li>
                {queue.programs.iter().map(|program| {
                    let current = queue.program.as_deref() == Some(program.uuid.as_str());
                    view! { <li><a href=queue_path(locale, Some(&program.uuid), 1) aria-current=current.then_some("page")>
                        {program.name.clone()}<small>{program.waiting}</small></a></li> }
                }).collect_view()}
            </ul>
        </nav>
    }
    .into_any()
}

fn queue_pages(locale: Locale, queue: &ReviewQueue) -> AnyView {
    let pages = ((queue.matching + QUEUE_PAGE - 1) / QUEUE_PAGE).max(1) as u32;
    if pages <= 1 && queue.page <= 1 {
        return ().into_any();
    }
    let program = queue.program.as_deref();
    view! {
        <nav class="question-queue-pages" aria-label=locale.text("Pages", "Páginas")>
            {(queue.page > 1).then(|| view! {
                <a rel="prev" href=queue_path(locale, program, queue.page - 1)>{locale.text("Previous", "Anterior")}</a>
            })}
            <span>{format!("{} {} {} {pages} · {} {}", locale.text("Page", "Página"), queue.page, locale.text("of", "de"),
                queue.matching, locale.text("questions", "questões"))}</span>
            {(queue.page < pages).then(|| view! {
                <a rel="next" href=queue_path(locale, program, queue.page + 1)>{locale.text("Next", "Próxima")}</a>
            })}
        </nav>
    }
    .into_any()
}

#[component]
pub fn QuestionReviewQueueScreen(locale: Locale, queue: ReviewQueue) -> AnyView {
    let filters = queue_filters(locale, &queue);
    let pages = queue_pages(locale, &queue);
    view! {
        <article class="question-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}/review", locale.code())>{locale.text("Editorial review", "Revisão editorial")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Question review", "Revisão de questões")}</span>
            </nav>
            <header class="question-heading">
                <p class="question-eyebrow">{locale.text("Independent review", "Revisão independente")}</p>
                <h1>{locale.text("Question review", "Revisão de questões")}</h1>
                <p>{locale.text(
                    "Inspect the complete private answer material before approving a question.",
                    "Examine todo o material privado da resposta antes de aprovar uma questão.",
                )}</p>
            </header>
            <section class="question-review-queue" aria-labelledby="question-review-list-title">
                <h2 id="question-review-list-title">{locale.text("Awaiting review", "Aguardando revisão")}</h2>
                {filters}
                {if queue.entries.is_empty() {
                    view! { <p class="question-empty" role="status">{locale.text(
                        "No questions are awaiting review.",
                        "Nenhuma questão está aguardando revisão.",
                    )}</p> }.into_any()
                } else {
                    view! { <ul>{queue.entries.into_iter().map(|entry| {
                        let href = review_path(locale, &entry.program_uuid, &entry.question.item_uuid);
                        view! { <li>
                            <span>{entry.program_name}</span>
                            <h3><a href=href>{entry.question.stem}</a></h3>
                            <dl class="question-metadata">
                                <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{entry.question.objective}</dd></div>
                                <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{entry.question.language}</dd></div>
                                <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{entry.question.revision}</dd></div>
                            </dl>
                        </li> }
                    }).collect_view()}</ul> }.into_any()
                }}
                {pages}
            </section>
        </article>
    }
    .into_any()
}

#[component]
pub fn QuestionDetailScreen(locale: Locale, detail: QuestionDetail) -> AnyView {
    let QuestionDetail {
        program_uuid,
        program_name,
        question,
        material,
        new_revision_href,
        review,
        saved,
    } = detail;
    let reviewing = review.is_some();
    let back = if reviewing {
        format!("/{}/review/questions", locale.code())
    } else {
        bank_path(locale, &program_uuid)
    };
    let review_action = review_path(locale, &program_uuid, &question.item_uuid);
    let QuestionMaterial {
        stem,
        options,
        references,
        correct_option_id,
        correct_feedback,
        incorrect_feedback,
    } = material;
    let safe_references = references
        .into_iter()
        .filter(|reference| is_https_reference(reference))
        .collect::<Vec<_>>();
    let answer_material = view! {
        <section class="question-private-preview" aria-labelledby="private-question-title">
            <p class="question-private-label">{locale.text("Private answer material", "Material privado da resposta")}</p>
            <h2 id="private-question-title">{stem}</h2>
            <ol class="question-answer-list">{options.into_iter().map(|option| {
                let correct = option.id == correct_option_id;
                view! { <li data-correct=correct.to_string()>
                    <span>{option.text}</span>
                    {correct.then(|| view! { <strong>{locale.text("Correct answer", "Resposta correta")}</strong> })}
                </li> }
            }).collect_view()}</ol>
            <div class="question-feedback-grid">
                <section>
                    <h3>{locale.text("Correct-answer feedback", "Feedback da resposta correta")}</h3>
                    <p>{correct_feedback}</p>
                </section>
                <section>
                    <h3>{locale.text("Incorrect-answer feedback", "Feedback da resposta incorreta")}</h3>
                    <p>{incorrect_feedback}</p>
                </section>
            </div>
            <div class="question-references">
                <h3>{locale.text("References", "Referências")}</h3>
                <ul>{safe_references.into_iter().map(|reference| {
                    let href = reference.clone();
                    view! { <li><a href=href rel="noreferrer">{reference}</a></li> }
                }).collect_view()}</ul>
            </div>
        </section>
    }
    .into_any();
    let decision = review.map(|decision| {
        let ReviewDecision {
            digest,
            csrf,
            rationale,
            approval,
            own_draft,
            error,
        } = decision;
        let approved = approval.is_some();
        let can_approve = !approved && !own_draft;
        let error_message = error.as_ref().map(|error| match error {
            EditorialError::Invalid => locale.text(
                "Enter a rationale before approving this question.",
                "Informe uma justificativa antes de aprovar esta questão.",
            ),
            EditorialError::Conflict => locale.text(
                "Another reviewer already decided this question.",
                "Outro revisor já decidiu sobre esta questão.",
            ),
            EditorialError::Stale => locale.text(
                "The question no longer matches the material inspected. Reload it before reviewing.",
                "A questão não corresponde mais ao material examinado. Recarregue-a antes de revisar.",
            ),
            EditorialError::SelfReview => locale.text(
                "Authors cannot approve their own question drafts.",
                "Autores não podem aprovar os próprios rascunhos de questão.",
            ),
            EditorialError::NeedsApproval => locale.text(
                "This question is not eligible for approval.",
                "Esta questão não está qualificada para aprovação.",
            ),
        });
        view! {
            <aside class="question-decision" aria-labelledby="question-decision-title">
                <h2 id="question-decision-title">{locale.text("Review decision", "Decisão da revisão")}</h2>
                {approval.map(|approval_rationale| view! {
                    <div class="question-approved" role="status">
                        <strong>{locale.text("Approved", "Aprovada")}</strong>
                        <p>{approval_rationale}</p>
                    </div>
                })}
                {(own_draft && !approved).then(|| view! {
                    <p class="question-restriction">{locale.text(
                        "You authored this draft. Another editor must approve it.",
                        "Você criou este rascunho. Outra pessoa deve aprová-lo.",
                    )}</p>
                })}
                {error_message.map(|message| view! {
                    <p id="question-review-error" class="form-notice error" role="alert">{message}</p>
                })}
                {can_approve.then(|| view! {
                    <form class="question-review-form" method="post" action=review_action>
                        <input type="hidden" name="digest" value=digest/>
                        <input type="hidden" name="csrf" value=csrf/>
                        <div class="question-field">
                            <label for="question-rationale">{locale.text("Rationale", "Justificativa")}</label>
                            <textarea id="question-rationale" name="rationale" required rows="6" maxlength="8192"
                                aria-invalid=error.is_some().then_some("true")
                                aria-describedby=error.is_some().then_some("question-review-error")>
                                {crate::textarea_text(&rationale)}
                            </textarea>
                        </div>
                        <button class="question-primary" type="submit">{locale.text("Approve question", "Aprovar questão")}</button>
                    </form>
                })}
            </aside>
        }
        .into_any()
    });

    view! {
        <article class="question-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=back>{if reviewing {
                    locale.text("Question review", "Revisão de questões")
                } else {
                    locale.text("Question bank", "Banco de questões")
                }}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Question preview", "Prévia da questão")}</span>
            </nav>
            <header class="question-heading compact">
                <p class="question-eyebrow">{program_name}</p>
                <h1>{locale.text("Question preview", "Prévia da questão")}</h1>
                <dl class="question-metadata heading-meta">
                    <div><dt>{locale.text("Curriculum", "Currículo")}</dt><dd>{question.curriculum}</dd></div>
                    <div><dt>{locale.text("Objective", "Objetivo")}</dt><dd>{question.objective}</dd></div>
                    <div><dt>{locale.text("Question ID", "Identificador da questão")}</dt><dd>{question.item_id}</dd></div>
                    <div><dt>{locale.text("Language", "Idioma")}</dt><dd>{question.language}</dd></div>
                    <div><dt>{locale.text("Revision", "Revisão")}</dt><dd>{question.revision}</dd></div>
                </dl>
            </header>
            {saved.then(|| view! {
                <p class="form-notice success" role="status"><strong>{if reviewing {
                    locale.text("Question approved.", "Questão aprovada.")
                } else {
                    locale.text("Question saved.", "Questão salva.")
                }}</strong></p>
            })}
            <div class="question-detail-layout" class:with-decision=reviewing>
                {answer_material}
                {decision}
            </div>
            {(!reviewing).then(|| new_revision_href.map(|href| view! {
                <div class="question-revision-action">
                    <a class="authoring-primary-link" href=href>{locale.text("Create next revision", "Criar próxima revisão")}</a>
                </div>
            }))}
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

    fn question() -> QuestionRow {
        QuestionRow {
            item_uuid: "item-uuid".into(),
            curriculum: "2026.1".into(),
            objective: "setup-5".into(),
            item_id: "digest-check".into(),
            revision: 2,
            language: "pt-BR".into(),
            stem: "Qual opção é correta?".into(),
            approved: false,
        }
    }

    #[test]
    fn form_posts_six_stable_ordered_slots_and_complete_contract() {
        let html = view! { <QuestionFormScreen locale=Locale::Portuguese form=QuestionForm {
            program: program(), curriculum: "2026.1".into(), language_query: "?curriculum=2026.1".into(),
            objectives: vec![ObjectiveChoice { domain: "Setup".into(), objective: "setup-5".into(), competency: "Integrity".into() }],
            draft: QuestionInput { objective: "setup-5".into(), item_id: "digest-check".into(), revision: 2,
                language: "pt-BR".into(), stem: "Qual opção?".into(),
                options: vec![SingleChoiceOption { id: "a".into(), text: "Primeira".into() }, SingleChoiceOption { id: "b".into(), text: "Segunda".into() }],
                correct_index: "1".into(), correct_feedback: "Correta.".into(), incorrect_feedback: "Revise.".into(),
                references: "https://kubernetes.io/docs/".into() }, csrf: "csrf-token".into(), error: None,
        }/> }.to_html();
        assert!(html.contains("action=\"/pt-BR/admin/programs/program-uuid/questions/new\""));
        for index in 0..6 {
            assert!(html.contains(&format!("name=\"option_id_{index}\"")));
            assert!(html.contains(&format!("name=\"option_{index}\"")));
        }
        for field in [
            "curriculum",
            "objective",
            "item_id",
            "revision",
            "language",
            "stem",
            "correct_index",
            "correct_feedback",
            "incorrect_feedback",
            "references",
            "csrf",
        ] {
            assert!(
                html.contains(&format!("name=\"{field}\"")),
                "missing {field}"
            );
        }
        assert!(html.matches(" required").count() >= 8);
        assert!(html.contains("Salvar rascunho"));
    }

    #[test]
    fn private_detail_escapes_material_and_filters_references() {
        let html = view! { <QuestionDetailScreen locale=Locale::English detail=QuestionDetail {
            program_uuid: "program-uuid".into(), program_name: "Security course".into(), question: question(),
            material: QuestionMaterial { stem: "Choose <exact>.".into(),
                options: vec![SingleChoiceOption { id: "a".into(), text: "<first>".into() }, SingleChoiceOption { id: "b".into(), text: "second".into() }],
                references: vec!["https://kubernetes.io/docs/".into(), "https://name@example.com/private".into()],
                correct_option_id: "b".into(), correct_feedback: "Correct <feedback>.".into(),
                incorrect_feedback: "Try again.".into() }, new_revision_href: None, review: None, saved: false,
        }/> }.to_html();
        assert!(html.contains("Choose &lt;exact&gt;."));
        assert!(html.contains("&lt;first&gt;"));
        assert!(html.contains("Correct &lt;feedback&gt;."));
        assert!(html.contains("rel=\"noreferrer\""));
        assert!(!html.contains("name@example.com"));
    }

    #[test]
    fn independent_review_posts_digest_rationale_and_csrf() {
        let html = view! { <QuestionDetailScreen locale=Locale::Portuguese detail=QuestionDetail {
            program_uuid: "program-uuid".into(), program_name: "Security course".into(), question: question(),
            material: QuestionMaterial { stem: "Pergunta".into(), options: vec![
                SingleChoiceOption { id: "a".into(), text: "A".into() }, SingleChoiceOption { id: "b".into(), text: "B".into() }],
                references: vec!["https://kubernetes.io/docs/".into()], correct_option_id: "a".into(),
                correct_feedback: "Certo".into(), incorrect_feedback: "Errado".into() },
            new_revision_href: None, review: Some(ReviewDecision { digest: "exact-digest".into(), csrf: "csrf-token".into(),
                rationale: "".into(), approval: None, own_draft: false, error: None }), saved: false,
        }/> }.to_html();
        assert!(
            html.contains("action=\"/pt-BR/review/programs/program-uuid/questions/item-uuid\"")
        );
        assert!(html.contains("name=\"digest\" value=\"exact-digest\""));
        assert!(html.contains("name=\"csrf\" value=\"csrf-token\""));
        assert!(html.contains("name=\"rationale\""));
        assert!(html.contains("Aprovar questão"));
    }

    #[test]
    fn the_review_queue_filters_by_program_and_pages() {
        let queue = ReviewQueue {
            entries: vec![],
            programs: vec![
                ReviewProgram {
                    uuid: "p1".into(),
                    name: "CKS".into(),
                    waiting: 120,
                },
                ReviewProgram {
                    uuid: "p2".into(),
                    name: "AWS".into(),
                    waiting: 3,
                },
            ],
            program: Some("p1".into()),
            page: 2,
            matching: 120,
        };
        let html = view! { <QuestionReviewQueueScreen locale=Locale::Portuguese queue/> }.to_html();
        assert!(html.contains("Todos os programas<small>123</small>"));
        assert!(html.contains("href=\"/pt-BR/review/questions?program=p1\" aria-current=\"page\""));
        assert!(html.contains("Página 2 de 3 · 120 questões"));
        assert!(html.contains("rel=\"prev\" href=\"/pt-BR/review/questions?program=p1\""));
        assert!(
            html.contains("rel=\"next\" href=\"/pt-BR/review/questions?program=p1&amp;page=3\"")
        );
    }
}
