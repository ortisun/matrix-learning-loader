use super::Locale;
use leptos::prelude::*;
#[derive(Clone)]
pub struct ProgramRow {
    pub program_id: String,
    pub name: String,
    pub listed: bool,
    pub public_id: String,
}

#[derive(Clone)]
pub enum ProgramError {
    Invalid,
    Conflict,
}

#[derive(Clone)]
pub struct Index {
    pub programs: Vec<ProgramRow>,
    pub next_after: Option<String>,
    pub csrf: String,
    pub program_id: String,
    pub name: String,
    pub error: Option<ProgramError>,
    pub saved: bool,
}

#[component]
pub fn Programs(locale: Locale, index: Index) -> impl IntoView {
    let Index {
        programs,
        next_after,
        csrf,
        program_id,
        name,
        error,
        saved,
    } = index;
    let target = format!("/{}/admin/programs", locale.code());
    let id_invalid = error.is_some();
    let name_invalid = matches!(error.as_ref(), Some(ProgramError::Invalid));
    let error_message = error.as_ref().map(|error| match error {
        ProgramError::Invalid => locale.text(
            "Check the highlighted fields and try again.",
            "Revise os campos destacados e tente novamente.",
        ),
        ProgramError::Conflict => locale.text(
            "A program with this ID already exists. Choose another ID.",
            "Já existe um programa com este identificador. Escolha outro.",
        ),
    });

    view! {
        <article class="admin-sheet">
            <nav class="lab-path" aria-label=locale.text("Breadcrumb", "Caminho de navegação")>
                <a href=format!("/{}", locale.code())>{locale.text("Catalog", "Catálogo")}</a>
                <span aria-hidden="true">"/"</span>
                <span>{locale.text("Programs", "Programas")}</span>
            </nav>

            <header class="admin-heading">
                <p class="admin-eyebrow">{locale.text("Catalog administration", "Administração do catálogo")}</p>
                <h1>{locale.text("Programs", "Programas")}</h1>
                <p>{locale.text(
                    "Register courses as drafts, then keep track of what is visible in the catalog.",
                    "Cadastre cursos como rascunhos e acompanhe o que está visível no catálogo.",
                )}</p>
            </header>

            <div class="admin-layout">
                <section class="admin-form-panel" aria-labelledby="new-program-title">
                    <h2 id="new-program-title">{locale.text("Register a course", "Cadastrar um curso")}</h2>
                    <p class="admin-intro">{locale.text(
                        "The course stays private until it is published.",
                        "O curso permanece privado até ser publicado.",
                    )}</p>

                    {saved.then(|| view! {
                        <p class="form-notice success" role="status">
                            <strong>{locale.text("Program registered.", "Programa registrado.")}</strong>
                        </p>
                    })}
                    {error_message.map(|message| view! {
                        <p id="program-form-error" class="form-notice error" role="alert">
                            <strong>{locale.text("Could not create the draft.", "Não foi possível criar o rascunho.")}</strong>
                            " " {message}
                        </p>
                    })}

                    <form class="admin-form" method="post" action=target.clone()>
                        <input type="hidden" name="csrf" value=csrf/>

                        <div class="form-field">
                            <label for="program-name">{locale.text("Course name", "Nome do curso")}</label>
                            <input
                                id="program-name"
                                name="name"
                                type="text"
                                value=name
                                required
                                maxlength="120"
                                aria-describedby=name_invalid.then_some("program-form-error")
                                aria-invalid=name_invalid.then_some("true")
                                autocomplete="off"
                            />
                        </div>

                        <div class="form-field">
                            <label for="program-id">{locale.text("Program ID", "Identificador do programa")}</label>
                            <input
                                id="program-id"
                                name="program_id"
                                type="text"
                                value=program_id
                                required
                                minlength="3"
                                maxlength="64"
                                pattern="[a-z0-9]+(-[a-z0-9]+)*"
                                title=locale.text(
                                    "Use 3–64 lowercase ASCII letters or numbers, with single hyphens between groups.",
                                    "Use de 3 a 64 letras ASCII minúsculas ou números, com hífens simples entre os grupos.",
                                )
                                aria-describedby=if id_invalid { "program-id-hint program-form-error" } else { "program-id-hint" }
                                aria-invalid=id_invalid.then_some("true")
                                autofocus=id_invalid
                                autocomplete="off"
                                spellcheck="false"
                            />
                            <small id="program-id-hint">{locale.text(
                                "3–64 lowercase ASCII letters or numbers, with single separating hyphens.",
                                "De 3 a 64 letras ASCII minúsculas ou números, com hífens simples de separação.",
                            )}</small>
                        </div>

                        <button type="submit">{locale.text("Create draft", "Criar rascunho")}</button>
                    </form>
                </section>

                <section class="admin-register" aria-labelledby="program-register-title">
                    <h2 id="program-register-title">{locale.text("Existing programs", "Programas existentes")}</h2>

                    {if programs.is_empty() {
                        view! {
                            <div class="admin-empty" role="status">
                                <p>{locale.text("No programs on this page", "Nenhum programa nesta página")}</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="admin-table-wrap">
                                <table class="program-table">
                                    <caption>{locale.text(
                                        "Program names, identifiers, and publication status",
                                        "Nomes, identificadores e status de publicação dos programas",
                                    )}</caption>
                                    <thead><tr role="row">
                                        <th scope="col">{locale.text("Course", "Curso")}</th>
                                        <th scope="col">{locale.text("Program ID", "Identificador do programa")}</th>
                                        <th scope="col">{locale.text("Status", "Status")}</th>
                                    </tr></thead>
                                    <tbody>{programs.into_iter().map(|program| {
                                        let href = format!(
                                            "/{}/programs/{}",
                                            locale.code(),
                                            program.public_id,
                                        );
                                        let studio_href = format!("/{}/admin/programs/{}", locale.code(), program.public_id);
                                        view! { <tr role="row">
                                            <th scope="row">
                                                <a href=studio_href>{program.name}</a>
                                                {program.listed.then(|| view! {
                                                    <br/><a href=href>{locale.text("Open in catalog", "Abrir no catálogo")}</a>
                                                })}
                                            </th>
                                            <td><code>{program.program_id}</code></td>
                                            <td>
                                                <span class="publication-status" data-listed=program.listed.to_string()>
                                                    {if program.listed {
                                                        locale.text("Published", "Publicado")
                                                    } else {
                                                        locale.text("Draft", "Rascunho")
                                                    }}
                                                </span>
                                            </td>
                                        </tr> }
                                    }).collect_view()}</tbody>
                                </table>
                            </div>
                        }.into_any()
                    }}

                    <nav class="admin-pagination" aria-label=locale.text("Program pages", "Páginas de programas")>
                        <a href=target>{locale.text("First page", "Primeira página")}</a>
                        {next_after.map(|after| view! {
                            <a class="next-page" href=format!("?after={after}")>
                                {locale.text("Next page", "Próxima página")}
                                <span aria-hidden="true">" →"</span>
                            </a>
                        })}
                    </nav>
                </section>
            </div>
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn index() -> Index {
        Index {
            programs: vec![
                ProgramRow {
                    program_id: "draft-course".into(),
                    name: "Draft course".into(),
                    listed: false,
                    public_id: "draft-public-id".into(),
                },
                ProgramRow {
                    program_id: "published-course".into(),
                    name: "Published course".into(),
                    listed: true,
                    public_id: "published-public-id".into(),
                },
            ],
            next_after: Some("legacy+id%2F%26".into()),
            csrf: "csrf-token".into(),
            program_id: "preserved-id".into(),
            name: "Preserved name".into(),
            error: Some(ProgramError::Conflict),
            saved: false,
        }
    }

    #[test]
    fn form_posts_named_fields_and_preserves_invalid_values() {
        let html = view! { <Programs locale=Locale::English index=index()/> }.to_html();
        for expected in [
            "method=\"post\"",
            "action=\"/en-US/admin/programs\"",
            "name=\"csrf\" value=\"csrf-token\"",
            "name=\"program_id\"",
            "value=\"preserved-id\"",
            "name=\"name\"",
            "value=\"Preserved name\"",
            "role=\"alert\"",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }
    }

    #[test]
    fn only_published_programs_link_to_the_public_catalog() {
        let html = view! { <Programs locale=Locale::English index=index()/> }.to_html();
        assert!(html.contains("href=\"/en-US/programs/published-public-id\""));
        assert!(!html.contains("href=\"/en-US/programs/draft-public-id\""));
        assert!(html.contains("Published"));
        assert!(html.contains("Draft"));
    }

    #[test]
    fn server_encoded_cursor_is_not_encoded_again() {
        let html = view! { <Programs locale=Locale::Portuguese index=index()/> }.to_html();
        assert!(html.contains("href=\"?after=legacy+id%2F%26\""));
        assert!(!html.contains("%252F"));
    }
}
