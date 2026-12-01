use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    personal_graph::{GraphLink, GraphNote, GraphNotice, PersonalGraph, VisibleGraphLink},
};
use serde::Deserialize;
use sqlx::PgPool;
use url::form_urlencoded::Serializer;

type Result<T> = std::result::Result<T, StatusCode>;
const PAGE_SIZE: i32 = 24;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/knowledge-map", get(index))
        .route("/{locale}/knowledge-map/{note}", get(focus))
        .route("/{locale}/knowledge-map/{note}/links", post(link))
        .route(
            "/{locale}/knowledge-map/{note}/links/{link}/remove",
            post(remove),
        )
        .layer(DefaultBodyLimit::max(4096))
        .layer(axum::middleware::map_response(|response: Response| async {
            let mut response = notebook::private(response);
            response.headers_mut().insert(
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            );
            response
        }))
}

fn token(headers: &HeaderMap) -> Result<&str> {
    session_token(headers).ok_or(StatusCode::UNAUTHORIZED)
}

#[derive(Deserialize)]
struct MapQuery {
    q: Option<String>,
    after: Option<String>,
    edge_after: Option<String>,
    change: Option<String>,
}

impl MapQuery {
    fn validate(&mut self) -> Result<()> {
        let q = self.q.take().unwrap_or_default().trim().to_owned();
        if q.chars().count() > 100 || q.contains('\0') {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        self.q = (!q.is_empty()).then_some(q);
        self.after = self
            .after
            .as_deref()
            .map(editorial::canonical_id)
            .transpose()?;
        self.edge_after = self
            .edge_after
            .as_deref()
            .map(editorial::canonical_id)
            .transpose()?;
        Ok(())
    }
}

fn map_path(lang: Locale, note: Option<&str>) -> String {
    let path = format!("/{}/knowledge-map", lang.code());
    match note {
        Some(note) => format!("{path}/{note}"),
        None => path,
    }
}

fn page_href(
    path: &str,
    query: Option<&str>,
    after: Option<&str>,
    edge_after: Option<&str>,
) -> String {
    let mut params = Serializer::new(String::new());
    for (key, value) in [("q", query), ("after", after), ("edge_after", edge_after)] {
        if let Some(value) = value {
            params.append_pair(key, value);
        }
    }
    let params = params.finish();
    if params.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{params}")
    }
}

fn link_scope(note: &str) -> String {
    format!("knowledge-map/{note}/links")
}

fn remove_scope(note: &str, link: &str) -> String {
    format!("knowledge-map/{note}/links/{link}/remove")
}

fn rejected(status: &str) -> StatusCode {
    match status {
        "unauthenticated" => StatusCode::UNAUTHORIZED,
        "restricted" => StatusCode::LOCKED,
        "not_found" => StatusCode::NOT_FOUND,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}

#[derive(Deserialize)]
struct Read<T> {
    status: String,
    #[serde(flatten)]
    payload: Option<T>,
}

fn read<T: serde::de::DeserializeOwned>(json: &str) -> Result<T> {
    let response: Read<T> =
        serde_json::from_str(json).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if response.status == "found" {
        response.payload.ok_or(StatusCode::SERVICE_UNAVAILABLE)
    } else {
        Err(rejected(&response.status))
    }
}

#[derive(Deserialize)]
struct Directory {
    notes: Vec<GraphNote>,
    next: Option<String>,
}

#[derive(Deserialize)]
struct Neighborhood {
    focus: GraphNote,
    links: Vec<GraphLink>,
    next: Option<String>,
}

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<MapQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    open(&pool, locale(&code)?, token(&headers)?, None, query).await
}

async fn focus(
    State(pool): State<PgPool>,
    Path((code, note)): Path<(String, String)>,
    Query(query): Query<MapQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let note = editorial::canonical_id(&note)?;
    open(&pool, locale(&code)?, token(&headers)?, Some(&note), query).await
}

async fn open(
    pool: &PgPool,
    lang: Locale,
    token: &str,
    note: Option<&str>,
    mut query: MapQuery,
) -> Result<Response> {
    query.validate()?;
    let path = map_path(lang, note);
    let (focus, links, next_links_href, csrf) = if let Some(note) = note {
        let result: String = sqlx::query_scalar(
            "SELECT workspace.read_personal_note_graph($1,$2::text::uuid,$3::text::uuid,$4)::text",
        )
        .bind(token)
        .bind(note)
        .bind(&query.edge_after)
        .bind(PAGE_SIZE)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
        let graph: Neighborhood = read(&result)?;
        let links = graph
            .links
            .into_iter()
            .map(|link| VisibleGraphLink {
                remove_csrf: notebook::form_key(token, &remove_scope(note, &link.id)),
                link,
            })
            .collect();
        let next = graph.next.as_deref().map(|cursor| {
            page_href(
                &path,
                query.q.as_deref(),
                query.after.as_deref(),
                Some(cursor),
            )
        });
        (
            Some(graph.focus),
            links,
            next,
            Some(notebook::form_key(token, &link_scope(note))),
        )
    } else {
        (None, Vec::new(), None, None)
    };
    let result: String = sqlx::query_scalar(
        "SELECT workspace.list_personal_notes($1,$2,$3::text::uuid,$4::text::uuid,$5)::text",
    )
    .bind(token)
    .bind(query.q.as_deref().unwrap_or_default())
    .bind(&query.after)
    .bind(note)
    .bind(PAGE_SIZE)
    .fetch_one(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    let directory: Directory = read(&result)?;
    let next_notes_href = directory.next.as_deref().map(|cursor| {
        page_href(
            &path,
            query.q.as_deref(),
            Some(cursor),
            query.edge_after.as_deref(),
        )
    });
    let notice = match query.change.as_deref() {
        Some("linked") if focus.is_some() => Some(GraphNotice::Linked),
        Some("removed") if focus.is_some() => Some(GraphNotice::Removed),
        _ => None,
    };
    Ok(render(
        lang,
        Page::PersonalGraph(Box::new(PersonalGraph {
            focus,
            notes: directory.notes,
            links,
            query: query.q.unwrap_or_default(),
            next_notes_href,
            next_links_href,
            csrf,
            notice,
        })),
    ))
}

#[derive(Deserialize)]
struct NewLink {
    target: String,
    kind: String,
    csrf: String,
}

async fn link(
    State(pool): State<PgPool>,
    Path((code, note)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<NewLink>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let note = editorial::canonical_id(&note)?;
    authoring::validate_form_key(&form.csrf, &notebook::form_key(token, &link_scope(&note)))?;
    let target = editorial::canonical_id(&form.target)?;
    if form.kind.contains('\0') {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let status: String = sqlx::query_scalar(
        "SELECT workspace.create_personal_note_link($1,$2::text::uuid,$3::text::uuid,$4)",
    )
    .bind(token)
    .bind(&note)
    .bind(target)
    .bind(form.kind)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => Ok(redirect(lang, &note, "linked")),
        _ => Err(rejected(&status)),
    }
}

#[derive(Deserialize)]
struct RemoveLink {
    csrf: String,
}

async fn remove(
    State(pool): State<PgPool>,
    Path((code, note, link)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(form): Form<RemoveLink>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let note = editorial::canonical_id(&note)?;
    let link = editorial::canonical_id(&link)?;
    authoring::validate_form_key(
        &form.csrf,
        &notebook::form_key(token, &remove_scope(&note, &link)),
    )?;
    let status: String = sqlx::query_scalar(
        "SELECT workspace.delete_personal_note_link($1,$2::text::uuid,$3::text::uuid)",
    )
    .bind(token)
    .bind(&note)
    .bind(link)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "removed" => Ok(redirect(lang, &note, "removed")),
        _ => Err(rejected(&status)),
    }
}

fn redirect(lang: Locale, note: &str, change: &str) -> Response {
    Redirect::to(&format!("{}?change={change}", map_path(lang, Some(note)))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_keeps_other_cursor_and_encodes_filter_on_local_map_path() {
        assert_eq!(
            page_href(
                "/pt-BR/knowledge-map/note",
                Some("Café +&/"),
                Some("a"),
                Some("b")
            ),
            "/pt-BR/knowledge-map/note?q=Caf%C3%A9+%2B%26%2F&after=a&edge_after=b"
        );
    }

    #[test]
    fn database_read_status_without_payload_survives_deserialization() {
        assert_eq!(
            read::<Directory>(r#"{"status":"restricted"}"#).err(),
            Some(StatusCode::LOCKED)
        );
        assert_eq!(
            read::<Neighborhood>(r#"{"status":"not_found"}"#).err(),
            Some(StatusCode::NOT_FOUND)
        );
        let directory: Directory = read(r#"{"status":"found","notes":[],"next":null}"#).unwrap();
        assert!(directory.notes.is_empty());
    }
}
