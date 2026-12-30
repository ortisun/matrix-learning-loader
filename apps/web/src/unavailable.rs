use leptos::prelude::*;

use crate::Locale;

/// What the reader sees at an address that did not open.
#[component]
pub fn UnavailableScreen(locale: Locale, address: String, missing: bool) -> AnyView {
    let (title, explanation, destination, action) = if missing {
        (
            locale.text("Page not found", "Página não encontrada"),
            locale.text(
                "This address does not exist, or your account cannot open it.",
                "Este endereço não existe ou a sua conta não pode abri-lo.",
            ),
            String::new(),
            locale.text("Go to Today", "Ir para Hoje"),
        )
    } else {
        (
            locale.text("This page did not open", "Esta página não abriu"),
            locale.text(
                "The server or the database took too long to answer. Try again in a few seconds.",
                "O servidor ou o banco de dados demorou demais para responder. Tente de novo em alguns segundos.",
            ),
            address,
            locale.text("Open the page again", "Abrir a página de novo"),
        )
    };
    view! {
        <article class="exam-sheet exam-access">
            <header class="exam-heading"><h1>{title}</h1><p>{explanation}</p></header>
            <a class="exam-primary-link" href=format!("/{}{destination}", locale.code())>{action}</a>
        </article>
    }
    .into_any()
}
