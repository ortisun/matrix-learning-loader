//! Connections graph (ADR 0029): reads the learner's lessons, notes,
//! highlights, missed questions and drawings through
//! `workspace.connection_sources`, builds the graph with
//! `learning_domain::connections`, lays out the requested view and saves the
//! connections the learner makes.

use super::{locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::{
    connections::{Graph, Item, Kind, item_id, parse_item_id},
    notebook::display_title,
};
use learning_web::{
    Locale, Page,
    connections_page::{Entry, Request, present},
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashMap;
use subtle::ConstantTimeEq;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/notebook/graph", get(index))
        .route("/{locale}/notebook/graph/connections", post(connect))
        .route(
            "/{locale}/notebook/graph/connections/remove",
            post(disconnect),
        )
}

fn unavailable(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

fn key(token: &str) -> String {
    notebook::form_key(token, "connections-graph")
}

/// An item of the graph read and how the page opens it.
struct Source {
    item: Item,
    entry: Entry,
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn shortened(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        flat
    } else {
        format!(
            "{}…",
            flat.chars().take(limit).collect::<String>().trim_end()
        )
    }
}

fn lesson_key(program: &str, lesson: &str) -> String {
    item_id(Kind::Lesson, &format!("{program}/{lesson}"))
}

fn parent(value: &Value) -> Option<String> {
    let (program, lesson) = (text(value, "program"), text(value, "lesson"));
    (!program.is_empty() && !lesson.is_empty()).then(|| lesson_key(&program, &lesson))
}

fn sources(locale: Locale, data: &Value) -> Vec<Source> {
    let code = locale.code();
    let list = |key: &str| {
        data.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut found = Vec::new();
    for lesson in list("lessons") {
        let edition = text(&lesson, "edition");
        found.push(Source {
            item: Item {
                id: lesson_key(&text(&lesson, "program"), &text(&lesson, "lesson")),
                kind: Kind::Lesson,
                title: text(&lesson, "title"),
                track: Some(text(&lesson, "program")),
                parent: None,
                text: text(&lesson, "body"),
            },
            entry: Entry {
                open: format!("/{code}/lessons/{edition}"),
                cards: Some(format!("/{code}/lessons/{edition}/cards/new")),
                note_links: None,
                background: !lesson
                    .get("studied")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
        });
    }
    for note in list("notes") {
        let id = text(&note, "id");
        let edition = note
            .get("edition")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let title = note.get("title").and_then(Value::as_str);
        let lesson_title = note.get("lesson_title").and_then(Value::as_str);
        found.push(Source {
            item: Item {
                id: item_id(Kind::Note, &id),
                kind: Kind::Note,
                title: display_title(title, lesson_title, &text(&note, "body")),
                track: note
                    .get("program")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                parent: parent(&note),
                text: text(&note, "body"),
            },
            entry: Entry {
                open: match &edition {
                    Some(edition) => format!("/{code}/lessons/{edition}/note"),
                    None => format!("/{code}/notebook/{id}"),
                },
                cards: None,
                note_links: edition
                    .is_some()
                    .then(|| format!("/{code}/knowledge-map/{id}")),
                background: false,
            },
        });
    }
    for mark in list("highlights") {
        let quote = text(&mark, "quote");
        found.push(Source {
            item: Item {
                id: item_id(Kind::Highlight, &text(&mark, "id")),
                kind: Kind::Highlight,
                title: format!("“{}”", shortened(&quote, 60)),
                track: Some(text(&mark, "program")),
                parent: parent(&mark),
                text: format!("{quote} {}", text(&mark, "note")),
            },
            entry: Entry {
                open: format!(
                    "/{code}/highlights?q={}",
                    shortened(&quote, 40).replace(' ', "+")
                ),
                cards: None,
                note_links: None,
                background: false,
            },
        });
    }
    for entry in list("mistakes") {
        let id = text(&entry, "id");
        let question = text(&entry, "question");
        found.push(Source {
            item: Item {
                id: item_id(Kind::Question, &id),
                kind: Kind::Question,
                title: shortened(&question, 60),
                track: Some(text(&entry, "program")),
                parent: parent(&entry),
                text: question,
            },
            entry: Entry {
                open: format!("/{code}/mistakes/{id}"),
                cards: Some(format!("/{code}/mistakes/{id}/cards/new")),
                note_links: None,
                background: false,
            },
        });
    }
    for drawing in list("drawings") {
        let id = text(&drawing, "id");
        let title = text(&drawing, "title");
        let untitled = match (text(&drawing, "provider").as_str(), locale) {
            ("drawio", Locale::English) => "Untitled diagram",
            ("drawio", Locale::Portuguese) => "Diagrama sem título",
            ("bpmn", Locale::English) => "Untitled process",
            ("bpmn", Locale::Portuguese) => "Processo sem título",
            (_, Locale::English) => "Untitled sketch",
            (_, Locale::Portuguese) => "Esboço sem título",
        };
        found.push(Source {
            item: Item {
                id: item_id(Kind::Drawing, &id),
                kind: Kind::Drawing,
                title: if title.is_empty() {
                    untitled.to_owned()
                } else {
                    title
                },
                track: None,
                parent: None,
                text: String::new(),
            },
            entry: Entry {
                open: format!("/{code}/notebook/drawings/{id}"),
                cards: None,
                note_links: None,
                background: false,
            },
        });
    }
    found
}

fn pairs(data: &Value, key: &str) -> Vec<(String, String)> {
    data.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|pair| {
            Some((
                pair.get(0)?.as_str()?.to_owned(),
                pair.get(1)?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

pub(super) struct Filters {
    focus: Option<String>,
    view: Option<String>,
    q: Option<String>,
    bridges: Option<String>,
    show: Vec<String>,
    /// Set by the filter form, so that unchecking every kind is kept.
    filtered: Option<String>,
}

/// Repeated `show` keys arrive as pairs; serde_urlencoded reads them as a list
/// of pairs, folded here into the filters.
fn filters(pairs: Vec<(String, String)>) -> Filters {
    let mut filters = Filters {
        focus: None,
        view: None,
        q: None,
        bridges: None,
        show: Vec::new(),
        filtered: None,
    };
    for (name, value) in pairs {
        match name.as_str() {
            "focus" => filters.focus = Some(value),
            "view" => filters.view = Some(value),
            "q" => filters.q = Some(value),
            "bridges" => filters.bridges = Some(value),
            "show" => filters.show.push(value),
            "filtered" => filters.filtered = Some(value),
            _ => {}
        }
    }
    filters
}

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<Vec<(String, String)>>,
    headers: HeaderMap,
) -> Result<Response> {
    let locale = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let filters = filters(query);
    let mut tx = pool.begin().await.map_err(unavailable)?;
    let raw: String = sqlx::query_scalar("SELECT workspace.connection_sources($1,$2)::text")
        .bind(token)
        .bind(code.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    let data: Value = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match data.get("status").and_then(Value::as_str) {
        Some("ok") => {}
        Some("restricted") => return Err(StatusCode::FORBIDDEN),
        _ => return Err(StatusCode::UNAUTHORIZED),
    }
    let programs: HashMap<String, String> = data
        .get("programs")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(id, name)| (id.clone(), name.as_str().unwrap_or(id).to_owned()))
                .collect()
        })
        .unwrap_or_default();
    let note_links = pairs(&data, "note_links");
    let own = pairs(&data, "connections");
    let all_links: Vec<(String, String)> = note_links.iter().chain(&own).cloned().collect();
    let sources = sources(locale, &data);
    let full = Graph::build(sources.iter().map(|s| s.item.clone()).collect(), &all_links);
    let entries: Vec<Entry> = sources.into_iter().map(|s| s.entry).collect();
    let request = Request {
        focus: filters.focus,
        view: filters.view,
        query: filters.q.unwrap_or_default(),
        kinds: (!filters.show.is_empty() || filters.filtered.is_some()).then_some(filters.show),
        bridges: filters.bridges.as_deref() == Some("1"),
    };
    let page = present(
        locale,
        &full,
        &entries,
        &programs,
        &own,
        request,
        key(token),
    );
    Ok(notebook::private(render(
        locale,
        Page::ConnectionsGraph(Box::new(page)),
    )))
}

#[derive(Deserialize)]
pub(super) struct Connection {
    csrf: String,
    source: String,
    target: String,
}

/// The pair in id order, as stored, after checking the form key and ids.
fn checked(token: &str, form: &Connection) -> Result<(String, String)> {
    if !bool::from(key(token).as_bytes().ct_eq(form.csrf.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    if parse_item_id(&form.source).is_none()
        || parse_item_id(&form.target).is_none()
        || form.source == form.target
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(if form.source < form.target {
        (form.source.clone(), form.target.clone())
    } else {
        (form.target.clone(), form.source.clone())
    })
}

fn back(code: &str, focus: &str) -> Response {
    Redirect::to(&format!("/{code}/notebook/graph?focus={focus}")).into_response()
}

async fn connect(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<Connection>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let (source, target) = checked(token, &form)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    sqlx::query(
        "INSERT INTO workspace.connection(source,target) VALUES($1,$2) ON CONFLICT DO NOTHING",
    )
    .bind(&source)
    .bind(&target)
    .execute(&mut *tx)
    .await
    .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(back(&code, &form.source))
}

async fn disconnect(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<Connection>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let (source, target) = checked(token, &form)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    sqlx::query("DELETE FROM workspace.connection WHERE source=$1 AND target=$2")
        .bind(&source)
        .bind(&target)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(back(&code, &form.source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_show_keys_become_a_list() {
        let parsed = filters(vec![
            ("show".into(), "lesson".into()),
            ("show".into(), "note".into()),
            ("view".into(), "two".into()),
            ("focus".into(), "l:cka/np".into()),
        ]);
        assert_eq!(parsed.show, vec!["lesson", "note"]);
        assert_eq!(parsed.view.as_deref(), Some("two"));
        assert_eq!(parsed.focus.as_deref(), Some("l:cka/np"));
    }

    #[test]
    fn connections_need_the_form_key_and_two_item_ids() {
        let token = "a".repeat(64);
        let form = |source: &str, target: &str, csrf: String| Connection {
            csrf,
            source: source.into(),
            target: target.into(),
        };
        assert_eq!(
            checked(&token, &form("l:cka/np", "l:aws/sg", key(&token))).unwrap(),
            ("l:aws/sg".to_owned(), "l:cka/np".to_owned())
        );
        assert_eq!(
            checked(&token, &form("l:cka/np", "l:aws/sg", "x".into())),
            Err(StatusCode::FORBIDDEN)
        );
        assert_eq!(
            checked(&token, &form("l:cka/np", "l:cka/np", key(&token))),
            Err(StatusCode::UNPROCESSABLE_ENTITY)
        );
        assert_eq!(
            checked(&token, &form("l:cka/np", "x:1", key(&token))),
            Err(StatusCode::UNPROCESSABLE_ENTITY)
        );
    }
}
