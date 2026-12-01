//! Local development sign-in. Enabled only with `MATRIX_DEV_LOGIN=1` on a
//! loopback listener. It calls `dev.issue_session`, which exists only in a
//! database prepared by `infrastructure/dev/up.sh`, never through migrations.

use axum::{
    Form, Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sqlx::PgPool;
use std::net::SocketAddr;

pub(super) fn enabled(listen_address: &str) -> bool {
    std::env::var("MATRIX_DEV_LOGIN").as_deref() == Ok("1")
        && listen_address
            .parse::<SocketAddr>()
            .is_ok_and(|address| address.ip().is_loopback())
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/dev/login", get(page).post(sign_in))
        .route("/dev/logout", post(sign_out))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn page(State(pool): State<PgPool>) -> Response {
    let Ok(personas) =
        sqlx::query_as::<_, (String, String)>("SELECT name,label FROM dev.personas()")
            .fetch_all(&pool)
            .await
    else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Run infrastructure/dev/up.sh to prepare the dev database.",
        )
            .into_response();
    };
    let buttons: String = personas
        .iter()
        .map(|(name, label)| {
            format!(
                r#"<li><form method="post" action="/dev/login"><input type="hidden" name="persona" value="{}"><button type="submit">{}</button></form></li>"#,
                escape(name),
                escape(label)
            )
        })
        .collect();
    let body = format!(
        r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Entrar (desenvolvimento)</title><link rel="stylesheet" href="/style.css"></head><body><main class="exam-sheet"><h1>Entrar no ambiente local</h1><p>Somente para desenvolvimento. Escolha uma persona.</p><ul class="dev-personas">{buttons}</ul><form method="post" action="/dev/logout"><button type="submit">Sair</button></form></main></body></html>"#
    );
    private(Html(body).into_response())
}

#[derive(Deserialize)]
struct Choice {
    persona: String,
}

async fn sign_in(State(pool): State<PgPool>, Form(choice): Form<Choice>) -> Response {
    let token: Option<String> = match sqlx::query_scalar("SELECT dev.issue_session($1)")
        .bind(&choice.persona)
        .fetch_one(&pool)
        .await
    {
        Ok(token) => token,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let Some(token) = token else {
        return StatusCode::NOT_FOUND.into_response();
    };
    with_cookie(
        Redirect::to("/pt-BR").into_response(),
        &format!("__Host-matrix={token}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=43200"),
    )
}

async fn sign_out() -> Response {
    with_cookie(
        Redirect::to("/dev/login").into_response(),
        "__Host-matrix=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0",
    )
}

fn with_cookie(mut response: Response, cookie: &str) -> Response {
    if let Ok(value) = HeaderValue::from_str(cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    private(response)
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_explicit_flag_and_loopback_listener() {
        // SAFETY: tests in this module run single-threaded for this variable.
        unsafe { std::env::remove_var("MATRIX_DEV_LOGIN") };
        assert!(!enabled("127.0.0.1:3001"));
        unsafe { std::env::set_var("MATRIX_DEV_LOGIN", "1") };
        assert!(enabled("127.0.0.1:3001"));
        assert!(enabled("[::1]:3001"));
        assert!(!enabled("0.0.0.0:3001"));
        assert!(!enabled("192.168.1.5:3001"));
        assert!(!enabled("not-an-address"));
        unsafe { std::env::remove_var("MATRIX_DEV_LOGIN") };
    }

    #[test]
    fn escapes_persona_labels() {
        assert_eq!(
            escape(r#"<a href="x">&"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;"
        );
    }
}
