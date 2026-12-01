use super::{catalog_admin, locale, render, session_token};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use learning_domain::readiness::{ReadinessInput, evaluate};
use learning_web::{Page, readiness::Readiness};
use serde::Deserialize;
use sqlx::PgPool;

#[derive(Deserialize)]
pub(super) struct Filters {
    scope: Option<String>,
}

pub(super) async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(filters): Query<Filters>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let scope = catalog_admin::curriculum_scope(filters.scope.as_deref())?;
    let payload: Option<String> =
        sqlx::query_scalar("SELECT analytics.readiness_input($1,$2::uuid,$3)::text")
            .bind(token)
            .bind(scope.map(|(program, _)| program.to_string()))
            .bind(scope.map(|(_, version)| version))
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let input: ReadinessInput = serde_json::from_str(&payload.ok_or(StatusCode::NOT_FOUND)?)
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let selected = input
        .selected
        .map(evaluate)
        .transpose()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let query = selected.as_ref().map_or_else(String::new, |profile| {
        let target = &profile.target;
        let scope = format!("{}:{}", target.program_id, target.version);
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        serializer.append_pair("scope", &scope);
        format!("?{}", serializer.finish())
    });
    Ok(render(
        lang,
        Page::Readiness(Box::new(Readiness {
            targets: input.targets,
            selected,
            as_of: input.as_of,
            query,
        })),
    ))
}
