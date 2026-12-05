//! Notebook (ADR 0015): the learner's documents in one list, and standalone
//! Markdown notes created and edited with native forms. Reads and writes run
//! under the learner's row-level security scope.

use super::{locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::{
    chart::ChartKind,
    notebook::{
        display_title, export_file_name, exported_note, imported_note, parse_tags, parse_title,
    },
};
use learning_web::{
    Locale, Page,
    notebook_page::{KINDS, NoteEditor, NotebookIndex, NotebookItem},
};
use serde::Deserialize;
use sqlx::{PgPool, Row};
use subtle::ConstantTimeEq;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/notebook", get(index).post(create))
        .route("/{locale}/notebook/new", get(new))
        .route("/{locale}/notebook/import", axum::routing::post(import))
        .route("/{locale}/notebook/{id}", get(edit).post(save))
        .route("/{locale}/notebook/{id}/export", get(export))
        .layer(DefaultBodyLimit::max(80 * 1024))
}

fn unavailable(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

/// The form key of a new or existing note; the review page's Feynman form
/// creates notes through the same route.
pub(super) fn note_key(token: &str, id: &str) -> String {
    key(token, id)
}

fn key(token: &str, id: &str) -> String {
    notebook::form_key(token, &format!("notebook/{id}"))
}

fn checked(token: &str, id: &str, csrf: &str) -> Result<()> {
    if bool::from(key(token, id).as_bytes().ct_eq(csrf.as_bytes())) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

#[derive(Deserialize)]
pub(super) struct Filters {
    kind: Option<String>,
    q: Option<String>,
    tag: Option<String>,
}

/// `%`, `_` and `\` match literally in the search.
fn like_pattern(query: &str) -> String {
    let escaped = query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// The first words of a note as prose: markup signs, fence lines, chart
/// data and table rules are left out, and table rows read as their cells.
fn excerpt(body: &str) -> String {
    let mut chart = None;
    let mut words = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if let Some(info) = line.strip_prefix("```") {
            chart = match chart {
                Some(_) => None,
                None => Some(info.trim() == "chart"),
            };
            continue;
        }
        if chart == Some(true) {
            continue;
        }
        if line.starts_with('|') {
            words.extend(
                line.split('|').map(str::trim).filter(|cell| {
                    !cell.is_empty() && !cell.chars().all(|c| matches!(c, '-' | ':'))
                }),
            );
            continue;
        }
        let line = line.trim_start_matches(['#', '>', '-', '*']).trim();
        if !line.is_empty() {
            words.push(line);
        }
    }
    let text = words.join(" ");
    if text.chars().count() > 200 {
        format!("{}…", text.chars().take(200).collect::<String>().trim_end())
    } else {
        text
    }
}

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(filters): Query<Filters>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let kind = filters.kind.filter(|kind| KINDS.contains(&kind.as_str()));
    let query: String = filters
        .q
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect();
    let tag = filters
        .tag
        .and_then(|tag| parse_tags(&tag))
        .and_then(|tags| tags.into_iter().next());
    let mut tx = notebook::scoped(&pool, token).await?;
    let rows = sqlx::query(
        "WITH docs AS (
            SELECT CASE WHEN n.edition_id IS NULL THEN 'note' ELSE 'lesson-note' END AS kind,
                   n.note_id::text AS id, n.title, n.body, n.tags, n.edition_id::text AS edition,
                   e.title AS lesson, n.updated_at
            FROM workspace.note n LEFT JOIN content.approved_edition e ON e.edition_id=n.edition_id
            UNION ALL
            (SELECT DISTINCT ON (d.edition_id, d.provider) d.provider, NULL, NULL, '', '{}'::text[],
                   d.edition_id::text, e.title, d.saved_at
             FROM workspace.diagram_revision d LEFT JOIN content.approved_edition e ON e.edition_id=d.edition_id
             ORDER BY d.edition_id, d.provider, d.revision DESC)
            UNION ALL
            SELECT provider, drawing_id::text, title, '', '{}'::text[], NULL, NULL, updated_at
            FROM workspace.drawing
        )
        SELECT kind, id, title, body, tags, edition, lesson,
               to_char(updated_at AT TIME ZONE 'UTC','YYYY-MM-DD') AS updated_on
        FROM docs
        WHERE ($1::text IS NULL OR kind=$1)
          AND ($2::text IS NULL OR coalesce(title,'')||' '||body||' '||coalesce(lesson,'') ILIKE $2)
          AND ($3::text IS NULL OR $3=ANY(tags))
        ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(&kind)
    .bind((!query.is_empty()).then(|| like_pattern(&query)))
    .bind(&tag)
    .fetch_all(&mut *tx)
    .await
    .map_err(unavailable)?;
    let tags: Vec<(String, i64)> = sqlx::query_as(
        "SELECT tag, count(*) FROM workspace.note, unnest(tags) AS tag
         GROUP BY tag ORDER BY count(*) DESC, tag LIMIT 30",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    let items = rows
        .into_iter()
        .map(|row| {
            let kind: String = row.get("kind");
            let edition: Option<String> = row.get("edition");
            let lesson: Option<String> = row.get("lesson");
            let body: String = row.get("body");
            let id: Option<String> = row.get("id");
            let href = match (kind.as_str(), &edition, &id) {
                ("note", _, Some(id)) => format!("/{code}/notebook/{id}"),
                ("lesson-note", Some(edition), _) => format!("/{code}/lessons/{edition}/note"),
                (provider, Some(edition), _) => {
                    format!("/{code}/lessons/{edition}/diagrams/{provider}")
                }
                // A notebook drawing (ADR 0028) has no lesson.
                (_, None, Some(id)) => format!("/{code}/notebook/drawings/{id}"),
                _ => format!("/{code}/notebook"),
            };
            // An untitled notebook drawing has no title to fall back on; the
            // page names it by its kind.
            let title = display_title(
                row.get::<Option<String>, _>("title").as_deref(),
                lesson.as_deref(),
                &body,
            );
            NotebookItem {
                title,
                excerpt: excerpt(&body),
                tags: row.get("tags"),
                href,
                lesson: lesson.filter(|_| kind != "note"),
                updated_on: row.get("updated_on"),
                kind,
            }
        })
        .collect();
    Ok(notebook::private(render(
        lang,
        Page::Notebook(Box::new(NotebookIndex {
            items,
            kind,
            query,
            tag,
            tags,
            import_csrf: notebook::form_key(token, "notebook/import"),
        })),
    )))
}

fn editor_page(lang: Locale, editor: NoteEditor, status: StatusCode) -> Response {
    notebook::private((status, render(lang, Page::NoteEditor(Box::new(editor)))).into_response())
}

async fn new(Path(code): Path<String>, headers: HeaderMap) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = Uuid::new_v4().to_string();
    Ok(editor_page(
        lang,
        NoteEditor {
            csrf: key(token, &id),
            id,
            ..Default::default()
        },
        StatusCode::OK,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NoteForm {
    id: String,
    revision: i32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    tags: String,
    body: String,
    csrf: String,
}

struct Valid {
    title: Option<String>,
    tags: Vec<String>,
    body: String,
}

fn validate(form: &NoteForm) -> Option<Valid> {
    let valid = !form.body.trim().is_empty()
        && form.body.chars().count() <= 65536
        && !form.body.contains('\0');
    valid.then_some(())?;
    Some(Valid {
        title: parse_title(&form.title)?,
        tags: parse_tags(&form.tags)?,
        body: form.body.clone(),
    })
}

fn rejected(form: NoteForm, conflict: bool, revision: i32) -> NoteEditor {
    NoteEditor {
        id: form.id,
        title: form.title,
        body: form.body,
        tags: form.tags,
        revision,
        csrf: form.csrf,
        conflict,
        invalid: !conflict,
        import_failed: false,
    }
}

async fn create(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<NoteForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = Uuid::parse_str(&form.id)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?
        .to_string();
    checked(token, &id, &form.csrf)?;
    let Some(valid) = validate(&form) else {
        return Ok(editor_page(
            lang,
            rejected(form, false, 0),
            StatusCode::UNPROCESSABLE_ENTITY,
        ));
    };
    let mut tx = notebook::scoped(&pool, token).await?;
    let inserted = sqlx::query(
        "INSERT INTO workspace.note(note_id,tenant_id,author_id,title,body,tags)
         VALUES($1::uuid,current_setting('learning.tenant')::uuid,current_setting('learning.user')::uuid,$2,$3,$4)
         ON CONFLICT DO NOTHING",
    )
    .bind(&id)
    .bind(&valid.title)
    .bind(&valid.body)
    .bind(&valid.tags)
    .execute(&mut *tx)
    .await
    .map_err(unavailable)?
    .rows_affected();
    if inserted == 0 {
        // A replay of the same form is accepted; anything else conflicts.
        let same: Option<bool> = sqlx::query_scalar(
            "SELECT title IS NOT DISTINCT FROM $2 AND body=$3 AND tags=$4 AND edition_id IS NULL
             FROM workspace.note WHERE note_id=$1::uuid",
        )
        .bind(&id)
        .bind(&valid.title)
        .bind(&valid.body)
        .bind(&valid.tags)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?;
        if same != Some(true) {
            return Err(StatusCode::CONFLICT);
        }
    }
    tx.commit().await.map_err(unavailable)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/notebook/{id}")).into_response(),
    ))
}

/// Opens an imported Markdown, text or CSV file as a new note for the
/// learner to review; nothing is saved until the editor's form is posted.
async fn import(
    Path(code): Path<String>,
    headers: HeaderMap,
    mut form: Multipart,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let (mut csrf, mut chart, mut file) = (None, ChartKind::Bar, None);
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?
    {
        match field.name().unwrap_or_default() {
            "csrf" => {
                csrf = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
                )
            }
            "chart" => {
                chart = match field
                    .text()
                    .await
                    .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?
                    .as_str()
                {
                    "bar" => ChartKind::Bar,
                    "line" => ChartKind::Line,
                    "pie" => ChartKind::Pie,
                    _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
                }
            }
            "file" => {
                let name = field.file_name().unwrap_or_default().to_owned();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
                file = Some((name, bytes));
            }
            _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        }
    }
    let expected = notebook::form_key(token, "notebook/import");
    if !bool::from(
        expected
            .as_bytes()
            .ct_eq(csrf.unwrap_or_default().as_bytes()),
    ) {
        return Err(StatusCode::FORBIDDEN);
    }
    let (name, bytes) = file.ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let id = Uuid::new_v4().to_string();
    let mut editor = NoteEditor {
        csrf: key(token, &id),
        id,
        ..Default::default()
    };
    match imported_note(&name, &bytes, chart) {
        Ok((title, body)) => {
            editor.title = title;
            editor.body = body;
            Ok(editor_page(lang, editor, StatusCode::OK))
        }
        Err(_) => {
            editor.import_failed = true;
            Ok(editor_page(lang, editor, StatusCode::UNPROCESSABLE_ENTITY))
        }
    }
}

/// A standalone note as a Markdown file.
async fn export(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = Uuid::parse_str(&id)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    let mut tx = notebook::scoped(&pool, token).await?;
    let row = sqlx::query(
        "SELECT title, body FROM workspace.note WHERE note_id=$1::uuid AND edition_id IS NULL",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(unavailable)?
    .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(unavailable)?;
    let title: Option<String> = row.get("title");
    let body: String = row.get("body");
    let file = export_file_name(&display_title(title.as_deref(), None, &body));
    Ok(notebook::private(
        (
            [
                (
                    axum::http::header::CONTENT_TYPE,
                    "text/markdown; charset=utf-8".to_owned(),
                ),
                (
                    axum::http::header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{file}\""),
                ),
            ],
            exported_note(title.as_deref(), &body),
        )
            .into_response(),
    ))
}

async fn edit(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = Uuid::parse_str(&id)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    let mut tx = notebook::scoped(&pool, token).await?;
    let row = sqlx::query(
        "SELECT title, body, tags, revision, edition_id::text AS edition FROM workspace.note WHERE note_id=$1::uuid",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(unavailable)?
    .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(unavailable)?;
    if let Some(edition) = row.get::<Option<String>, _>("edition") {
        return Ok(Redirect::to(&format!("/{code}/lessons/{edition}/note")).into_response());
    }
    Ok(editor_page(
        lang,
        NoteEditor {
            csrf: key(token, &id),
            id,
            title: row.get::<Option<String>, _>("title").unwrap_or_default(),
            body: row.get("body"),
            tags: row.get::<Vec<String>, _>("tags").join(" "),
            revision: row.get("revision"),
            conflict: false,
            invalid: false,
            import_failed: false,
        },
        StatusCode::OK,
    ))
}

async fn save(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<NoteForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = Uuid::parse_str(&id)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    if form.id != id {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    checked(token, &id, &form.csrf)?;
    let Some(valid) = validate(&form) else {
        let revision = form.revision;
        return Ok(editor_page(
            lang,
            rejected(form, false, revision),
            StatusCode::UNPROCESSABLE_ENTITY,
        ));
    };
    let mut tx = notebook::scoped(&pool, token).await?;
    let changed = sqlx::query(
        "UPDATE workspace.note SET title=$2, body=$3, tags=$4
         WHERE note_id=$1::uuid AND edition_id IS NULL AND revision=$5",
    )
    .bind(&id)
    .bind(&valid.title)
    .bind(&valid.body)
    .bind(&valid.tags)
    .bind(form.revision)
    .execute(&mut *tx)
    .await
    .map_err(unavailable)?
    .rows_affected();
    if changed == 0 {
        let current: Option<(i32, bool)> = sqlx::query_as(
            "SELECT revision, title IS NOT DISTINCT FROM $2 AND body=$3 AND tags=$4
             FROM workspace.note WHERE note_id=$1::uuid AND edition_id IS NULL",
        )
        .bind(&id)
        .bind(&valid.title)
        .bind(&valid.body)
        .bind(&valid.tags)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?;
        match current {
            None => return Err(StatusCode::NOT_FOUND),
            Some((_, true)) => {}
            Some((revision, false)) => {
                return Ok(editor_page(
                    lang,
                    rejected(form, true, revision),
                    StatusCode::CONFLICT,
                ));
            }
        }
    }
    tx.commit().await.map_err(unavailable)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/notebook/{id}")).into_response(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_patterns_match_literally() {
        assert_eq!(like_pattern("50%_a\\b"), "%50\\%\\_a\\\\b%");
        assert_eq!(excerpt("# Title\n\n- item\n> quote"), "Title item quote");
        assert_eq!(
            excerpt(
                "Weights\n\n```chart\npie\nA, 1\n```\n\n| Domain | Weight |\n| --- | :-: |\n| Net | 20 |\n\n```bash\nkubectl get pods\n```"
            ),
            "Weights Domain Weight Net 20 kubectl get pods"
        );
    }
}
