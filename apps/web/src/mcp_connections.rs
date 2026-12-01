use super::Locale;
use leptos::prelude::*;

#[derive(Clone)]
pub struct Program {
    pub id: String,
    pub name: String,
}

#[derive(Clone)]
pub struct Grant {
    pub id: String,
    pub program: String,
    pub language: String,
    pub expires_at: String,
    pub active: bool,
    pub revoked: bool,
    pub revoke_csrf: String,
}

/// Shown once, in the response to the confirmed request only.
#[derive(Clone)]
pub struct Issued {
    pub grant_id: String,
    pub token: String,
    pub expires_at: String,
}

#[derive(Clone, Copy)]
pub enum Notice {
    Invalid,
    Revoked,
    NotFound,
}

#[derive(Clone)]
pub struct ConnectionsPage {
    pub programs: Vec<Program>,
    pub grants: Vec<Grant>,
    pub create_csrf: String,
    pub issued: Option<Issued>,
    pub notice: Option<Notice>,
}

fn notice_view(locale: Locale, notice: Option<Notice>) -> Option<AnyView> {
    notice.map(|notice| {
        let (class, role, text) = match notice {
            Notice::Invalid => (
                "form-notice error",
                "alert",
                locale.text(
                    "Choose a program and language and confirm the access.",
                    "Escolha um programa e um idioma e confirme o acesso.",
                ),
            ),
            Notice::Revoked => (
                "form-notice success",
                "status",
                locale.text("Access revoked.", "Acesso revogado."),
            ),
            Notice::NotFound => (
                "form-notice error",
                "alert",
                locale.text(
                    "That access no longer exists.",
                    "Esse acesso não existe mais.",
                ),
            ),
        };
        view! { <div class=class role=role>{text}</div> }.into_any()
    })
}

#[component]
pub fn ConnectionsScreen(locale: Locale, page: ConnectionsPage) -> AnyView {
    let ConnectionsPage {
        programs,
        grants,
        create_csrf,
        issued,
        notice,
    } = page;
    let action = format!("/{}/connections/mcp", locale.code());
    let has_programs = !programs.is_empty();
    view! {
        <article id="mcp-connections" class="exam-sheet">
            <header class="exam-heading">
                <h1>{locale.text("Assistant access to lessons", "Acesso de assistentes às aulas")}</h1>
                <p>{locale.text(
                    "Give a local MCP assistant read access to the approved lessons of one program in one language for up to 15 minutes. Notes, results and exams are never shared.",
                    "Conceda a um assistente MCP local leitura das aulas aprovadas de um programa em um idioma por até 15 minutos. Notas, resultados e provas nunca são compartilhados.",
                )}</p>
            </header>
            {notice_view(locale, notice)}
            {issued.map(|issued| view! {
                <section id="mcp-issued" class="form-notice success" role="status">
                    <h2>{locale.text("Copy this access token now", "Copie este token de acesso agora")}</h2>
                    <p>{locale.text(
                        "It is shown only once. Set it as MATRIX_MCP_GRANT_TOKEN for the local MCP server.",
                        "Ele é exibido uma única vez. Defina-o como MATRIX_MCP_GRANT_TOKEN no servidor MCP local.",
                    )}</p>
                    <code id="mcp-token">{issued.token}</code>
                    <p>{format!("{} {}", locale.text("Valid until", "Válido até"), issued.expires_at)}</p>
                    <p><small>{format!("{} {}", locale.text("Access ID", "ID do acesso"), issued.grant_id)}</small></p>
                </section>
            })}
            <form id="mcp-grant" method="post" action=action.clone()>
                <input type="hidden" name="csrf" value=create_csrf/>
                <label for="mcp-program">{locale.text("Program", "Programa")}</label>
                <select id="mcp-program" name="program" required disabled=!has_programs>
                    <option value="" selected disabled>{locale.text("Select a program", "Selecione um programa")}</option>
                    {programs.into_iter().map(|program| view! {
                        <option value=program.id>{program.name}</option>
                    }).collect_view()}
                </select>
                <label for="mcp-language">{locale.text("Lesson language", "Idioma das aulas")}</label>
                <select id="mcp-language" name="language" required>
                    <option value="pt-BR" selected=matches!(locale, Locale::Portuguese)>"Português (Brasil)"</option>
                    <option value="en-US" selected=matches!(locale, Locale::English)>"English (US)"</option>
                </select>
                <label>
                    <input type="checkbox" name="confirm" value="true" required/>
                    {locale.text(
                        "I allow the local assistant to read these approved lessons.",
                        "Autorizo o assistente local a ler estas aulas aprovadas.",
                    )}
                </label>
                <button class="exam-primary" type="submit" disabled=!has_programs>
                    {locale.text("Create access token", "Criar token de acesso")}
                </button>
            </form>
            <section aria-labelledby="mcp-grants-title">
                <h2 id="mcp-grants-title">{locale.text("Recent access", "Acessos recentes")}</h2>
                {if grants.is_empty() {
                    view! { <p class="exam-empty">{locale.text(
                        "No access was granted in the last 7 days.",
                        "Nenhum acesso foi concedido nos últimos 7 dias.",
                    )}</p> }.into_any()
                } else {
                    view! { <ul id="mcp-grant-list">{grants.into_iter().map(|grant| {
                        let state = if grant.active {
                            locale.text("Active", "Ativo")
                        } else if grant.revoked {
                            locale.text("Revoked", "Revogado")
                        } else {
                            locale.text("Expired", "Expirado")
                        };
                        let revoke = format!("{action}/{}/revoke", grant.id);
                        view! { <li data-grant=grant.id.clone() data-active=grant.active.to_string()>
                            <strong>{grant.program}</strong>
                            {format!(" · {} · {} · {} {}", grant.language, state,
                                locale.text("until", "até"), grant.expires_at)}
                            {grant.active.then(|| view! {
                                <form method="post" action=revoke>
                                    <input type="hidden" name="csrf" value=grant.revoke_csrf/>
                                    <button type="submit">{locale.text("Revoke", "Revogar")}</button>
                                </form>
                            })}
                        </li> }
                    }).collect_view()}</ul> }.into_any()
                }}
            </section>
        </article>
    }
    .into_any()
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn page() -> ConnectionsPage {
        ConnectionsPage {
            programs: vec![Program {
                id: "program-uuid".into(),
                name: "CKS".into(),
            }],
            grants: vec![
                Grant {
                    id: "active-grant".into(),
                    program: "CKS".into(),
                    language: "pt-BR".into(),
                    expires_at: "2026-12-01 10:15 UTC".into(),
                    active: true,
                    revoked: false,
                    revoke_csrf: "revoke-seal".into(),
                },
                Grant {
                    id: "old-grant".into(),
                    program: "CKS".into(),
                    language: "en-US".into(),
                    expires_at: "2026-11-30 09:00 UTC".into(),
                    active: false,
                    revoked: true,
                    revoke_csrf: "unused".into(),
                },
            ],
            create_csrf: "create-seal".into(),
            issued: None,
            notice: None,
        }
    }

    #[test]
    fn grant_form_requires_explicit_confirmation_and_only_active_access_can_be_revoked() {
        let html = view! { <ConnectionsScreen locale=Locale::Portuguese page=page()/> }.to_html();
        assert!(html.contains("action=\"/pt-BR/connections/mcp\""));
        assert!(html.contains("name=\"confirm\" value=\"true\" required"));
        assert!(html.contains("<option value=\"program-uuid\">CKS</option>"));
        assert!(html.contains("action=\"/pt-BR/connections/mcp/active-grant/revoke\""));
        assert!(!html.contains("old-grant/revoke"));
        assert!(html.contains("Revogado"));
        assert!(!html.contains("mcp-token"));
    }

    #[test]
    fn issued_token_appears_only_in_the_confirmation_response() {
        let mut issued = page();
        issued.issued = Some(Issued {
            grant_id: "new-grant".into(),
            token: "a".repeat(64),
            expires_at: "2026-12-01 10:15 UTC".into(),
        });
        let html = view! { <ConnectionsScreen locale=Locale::English page=issued/> }.to_html();
        assert!(html.contains(&"a".repeat(64)));
        assert!(html.contains("shown only once"));
    }
}
