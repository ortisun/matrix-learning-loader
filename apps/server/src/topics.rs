//! Private tracks join notebook documents and the ordinary spaced review queue.
use super::{
    catalog_admin::database_error as db, editorial::canonical_id, locale, memory, notebook, render,
};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::{
    chart::ChartKind,
    notebook::{IMPORT_LIMIT, display_title, imported_note, parse_title},
    retrieval::{self, Draft, Source, Span},
};
use learning_web::{
    Locale, Page,
    topic_page::{Document, Quote, TopicPage},
    tracks_page::PersonalTrack,
};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;
type Tx = Transaction<'static, Postgres>;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const FILE_LIMIT: usize = 2 * 1024 * 1024;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/topics", post(create))
        .route("/{locale}/topics/{id}", get(open))
        .route("/{locale}/topics/{id}/archive", post(archive))
        .route("/{locale}/topics/{id}/attach", post(attach))
        .route(
            "/{locale}/topics/{id}/import",
            post(import).layer(DefaultBodyLimit::max(FILE_LIMIT + 8192)),
        )
        .route("/{locale}/topics/{id}/ask", post(ask))
        .route("/{locale}/topics/{id}/cards", post(card))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

async fn tracks(tx: &mut Tx, id: Option<&str>) -> Result<Vec<PersonalTrack>> {
    let rows = sqlx::query(
        "SELECT t.topic_id::text,t.title,t.goal,
            (SELECT count(*) FROM workspace.topic_source s WHERE s.topic_id=t.topic_id) AS sources,
            count(c.id) AS cards,count(c.id) FILTER (WHERE schedule.due_at<=now()) AS due
         FROM workspace.personal_topic t
         LEFT JOIN memory.card c ON c.topic_id=t.topic_id
         LEFT JOIN memory.schedule schedule ON schedule.id=c.id
         WHERE t.archived_at IS NULL AND ($1::uuid IS NULL OR t.topic_id=$1::uuid)
         GROUP BY t.topic_id ORDER BY t.created_at DESC,t.topic_id",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| PersonalTrack {
            id: r.get("topic_id"),
            title: r.get("title"),
            goal: r.get("goal"),
            sources: r.get("sources"),
            cards: r.get("cards"),
            due: r.get("due"),
        })
        .collect())
}

pub(super) async fn listing(pool: &PgPool, token: &str) -> Result<Vec<PersonalTrack>> {
    tracks(&mut notebook::scoped(pool, token).await?, None).await
}

fn back(lang: Locale, id: &str) -> Response {
    Redirect::to(&format!("/{}/topics/{id}", lang.code())).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTopic {
    csrf: String,
    request: String,
    title: String,
    goal: String,
}

async fn create(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(f): Form<NewTopic>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = memory::token(&headers)?;
    let id = canonical_id(&f.request)?;
    memory::check(token, &format!("topic/{id}"), &f.csrf)?;
    let (title, goal) = (f.title.trim(), f.goal.trim());
    if !(1..=120).contains(&title.chars().count()) || title.contains('\0') {
        return Err(INVALID);
    }
    retrieval::validate_question(goal).map_err(|_| INVALID)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let result=sqlx::query("INSERT INTO workspace.personal_topic(topic_id,title,goal) VALUES ($1::uuid,$2,$3) ON CONFLICT DO NOTHING")
        .bind(&id).bind(title).bind(goal).execute(&mut *tx).await.map_err(db)?;
    if result.rows_affected() == 0
        && !tracks(&mut tx, Some(&id))
            .await?
            .iter()
            .any(|t| t.title == title && t.goal == goal)
    {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(db)?;
    Ok(back(lang, &id))
}

#[derive(Deserialize)]
struct Action {
    csrf: String,
}

async fn archive(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(f): Form<Action>,
) -> Result<Response> {
    locale(&code)?;
    let token = memory::token(&headers)?;
    let id = canonical_id(&id)?;
    memory::check(token, &format!("topic/{id}/archive"), &f.csrf)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    sqlx::query("UPDATE workspace.personal_topic SET archived_at=now() WHERE topic_id=$1::uuid AND archived_at IS NULL")
        .bind(id).execute(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(Redirect::to(&format!("/{code}/courses#own-course")).into_response())
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    show(
        &pool,
        memory::token(&headers)?,
        locale(&code)?,
        &canonical_id(&id)?,
        None,
        None,
    )
    .await
}

#[derive(Deserialize)]
struct Question {
    csrf: String,
    question: String,
    source: Option<String>,
}

struct Search {
    question: String,
    source: Option<String>,
}

async fn ask(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(f): Form<Question>,
) -> Result<Response> {
    let token = memory::token(&headers)?;
    let id = canonical_id(&id)?;
    memory::check(token, &format!("topic/{id}/ask"), &f.csrf)?;
    retrieval::validate_question(&f.question).map_err(|_| INVALID)?;
    show(
        &pool,
        token,
        locale(&code)?,
        &id,
        Some(Search {
            question: f.question.trim().to_owned(),
            source: f
                .source
                .as_deref()
                .filter(|id| !id.is_empty())
                .map(canonical_id)
                .transpose()?,
        }),
        None,
    )
    .await
}

async fn show(
    pool: &PgPool,
    token: &str,
    lang: Locale,
    id: &str,
    search: Option<Search>,
    notice: Option<&'static str>,
) -> Result<Response> {
    let mut tx = notebook::scoped(pool, token).await?;
    let track = tracks(&mut tx, Some(id))
        .await?
        .pop()
        .ok_or(StatusCode::NOT_FOUND)?;
    let selected = search.as_ref().and_then(|query| query.source.as_deref());
    let rows=sqlx::query(
        "WITH notes AS (
            SELECT n.*,s.topic_id IS NOT NULL AS linked
            FROM workspace.note n LEFT JOIN workspace.topic_source s ON s.note_id=n.note_id AND s.topic_id=$1::uuid
            ORDER BY linked DESC,n.updated_at DESC,n.note_id LIMIT 220
         )
         SELECT n.note_id::text,n.edition_id::text,n.title,n.revision,e.title AS lesson,e.locale AS language,n.linked,
                left(n.body,160) AS body,
                CASE WHEN n.linked AND $2 AND ($3::uuid IS NULL OR n.note_id=$3::uuid) THEN n.body END AS excerpt
         FROM notes n LEFT JOIN content.approved_edition e ON e.edition_id=n.edition_id
         ORDER BY n.linked DESC,n.updated_at DESC,n.note_id")
        .bind(id).bind(search.is_some()).bind(selected).fetch_all(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    let mut available = Vec::new();
    let mut sources = Vec::new();
    let mut refs = Vec::new();
    for row in &rows {
        let body: &str = row.get("body");
        let note = Document {
            id: row.get("note_id"),
            title: display_title(row.get("title"), row.get("lesson"), body),
            edition: row.get("edition_id"),
            language: row.get("language"),
            revision: row.get("revision"),
        };
        if row.get("linked") {
            sources.push(note);
            if let Some(excerpt) = row.get::<Option<&str>, _>("excerpt") {
                refs.push(Source {
                    citation: row.get("note_id"),
                    excerpt,
                });
            }
        } else {
            available.push(note);
        }
    }
    let mut quotes = Vec::new();
    if let Some(query) = &search {
        // A stale or unlinked note must never broaden a search to other sources.
        if selected.is_some() && refs.is_empty() {
            return Err(StatusCode::NOT_FOUND);
        }
        let draft = retrieval::select_passages(&query.question, &refs).map_err(|_| INVALID)?;
        for passage in retrieval::validate_passages(&draft, &refs).map_err(|_| INVALID)? {
            let source = sources
                .iter()
                .find(|n| n.id == passage.citation)
                .ok_or(INVALID)?
                .clone();
            let request = Uuid::new_v4().to_string();
            let csrf = notebook::form_key(
                token,
                &card_scope(
                    id,
                    &request,
                    &source.id,
                    source.revision,
                    passage.start,
                    passage.end,
                ),
            );
            quotes.push(Quote {
                source,
                start: passage.start,
                end: passage.end,
                text: passage.text.to_owned(),
                request,
                csrf,
            });
        }
    }
    let import_id = Uuid::new_v4().to_string();
    Ok(render(
        lang,
        Page::Topic(Box::new(TopicPage {
            track,
            sources,
            available,
            selected_source: selected.map(str::to_owned),
            question: search.map(|query| query.question),
            quotes,
            notice,
            ask_csrf: notebook::form_key(token, &format!("topic/{id}/ask")),
            archive_csrf: notebook::form_key(token, &format!("topic/{id}/archive")),
            attach_csrf: notebook::form_key(token, &format!("topic/{id}/attach")),
            import_csrf: notebook::form_key(token, &format!("topic/{id}/import/{import_id}")),
            import_id,
        })),
    ))
}

// Serialize additions and archiving, even across concurrent requests by this learner.
async fn lock_track(tx: &mut Tx, id: &str) -> Result<()> {
    sqlx::query("SELECT 1 FROM workspace.personal_topic WHERE topic_id=$1::uuid AND archived_at IS NULL FOR UPDATE")
        .bind(id).fetch_optional(&mut **tx).await.map_err(db)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(())
}

async fn link(mut tx: Tx, id: &str, note: &str, lang: Locale) -> Result<Response> {
    lock_track(&mut tx, id).await?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM workspace.topic_source WHERE topic_id=$1::uuid AND note_id<>$2::uuid",
    )
    .bind(id)
    .bind(note)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if count >= 20 {
        return Err(StatusCode::CONFLICT);
    }
    sqlx::query("SELECT 1 FROM workspace.note WHERE note_id=$1::uuid")
        .bind(note)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(StatusCode::NOT_FOUND)?;
    sqlx::query("INSERT INTO workspace.topic_source(topic_id,note_id) VALUES ($1::uuid,$2::uuid) ON CONFLICT DO NOTHING")
        .bind(id).bind(note).execute(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(back(lang, id))
}

#[derive(Deserialize)]
struct Attach {
    csrf: String,
    note: String,
}

async fn attach(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(f): Form<Attach>,
) -> Result<Response> {
    let token = memory::token(&headers)?;
    let id = canonical_id(&id)?;
    memory::check(token, &format!("topic/{id}/attach"), &f.csrf)?;
    link(
        notebook::scoped(&pool, token).await?,
        &id,
        &canonical_id(&f.note)?,
        locale(&code)?,
    )
    .await
}

async fn import(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    mut fields: Multipart,
) -> Result<Response> {
    let token = memory::token(&headers)?;
    let lang = locale(&code)?;
    let id = canonical_id(&id)?;
    let (mut csrf, mut request, mut file) = (None, None, None);
    while let Some(field) = fields.next_field().await.map_err(|_| INVALID)? {
        match field.name() {
            Some("csrf") if csrf.is_none() => csrf = Some(field.text().await.map_err(|_| INVALID)?),
            Some("request") if request.is_none() => {
                request = Some(field.text().await.map_err(|_| INVALID)?)
            }
            Some("file") if file.is_none() => {
                file = Some((
                    field.file_name().ok_or(INVALID)?.to_owned(),
                    field
                        .bytes()
                        .await
                        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?,
                ))
            }
            _ => return Err(INVALID),
        }
    }
    let note = canonical_id(&request.ok_or(INVALID)?)?;
    memory::check(
        token,
        &format!("topic/{id}/import/{note}"),
        &csrf.ok_or(INVALID)?,
    )?;
    let (name, bytes) = file.ok_or(INVALID)?;
    let Some((title, body)) = read_document(&name, &bytes).await else {
        let mut response = show(&pool, token, lang, &id, None, Some("invalid")).await?;
        *response.status_mut() = INVALID;
        return Ok(response);
    };
    let title = parse_title(&title).ok_or(INVALID)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let result=sqlx::query("INSERT INTO workspace.note(note_id,tenant_id,author_id,title,body)
        VALUES ($1::uuid,current_setting('learning.tenant')::uuid,current_setting('learning.user')::uuid,$2,$3) ON CONFLICT DO NOTHING")
        .bind(&note).bind(&title).bind(&body).execute(&mut *tx).await.map_err(db)?;
    if result.rows_affected() == 0 {
        let same:bool=sqlx::query_scalar("SELECT EXISTS(SELECT FROM workspace.note WHERE note_id=$1::uuid AND body=$2 AND title IS NOT DISTINCT FROM $3)")
            .bind(&note).bind(&body).bind(title).fetch_one(&mut *tx).await.map_err(db)?;
        if !same {
            return Err(StatusCode::CONFLICT);
        }
    }
    link(tx, &id, &note, lang).await
}

async fn read_document(name: &str, bytes: &[u8]) -> Option<(String, String)> {
    let (stem, ext) = name.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case("pdf") {
        return imported_note(name, bytes, ChartKind::Bar).ok();
    }
    if bytes.len() > FILE_LIMIT || !bytes.starts_with(b"%PDF-") {
        return None;
    }
    let text = extract_pdf(bytes).await?;
    imported_note(&format!("{stem}.txt"), &text, ChartKind::Bar).ok()
}

// Feed only the uploaded bytes through standard input. Never persist the binary,
// pass a user path to the reader, or inherit database credentials.
async fn extract_pdf(bytes: &[u8]) -> Option<Vec<u8>> {
    use std::{process::Stdio, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        process::Command,
        sync::Semaphore,
    };
    static READERS: Semaphore = Semaphore::const_new(2);
    let _slot = READERS.try_acquire().ok()?;
    let mut child = Command::new("pdftotext")
        .args(["-enc", "UTF-8", "-nopgbrk", "-", "-"])
        .env_clear()
        .env("PATH", std::env::var_os("PATH")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    let mut output = child.stdout.take()?.take(IMPORT_LIMIT as u64 + 1);
    let mut buffer = Vec::new();
    tokio::time::timeout(Duration::from_secs(4), async {
        let write = async move { input.write_all(bytes).await };
        let read = async {
            output.read_to_end(&mut buffer).await?;
            if buffer.len() > IMPORT_LIMIT {
                return Err(std::io::Error::other("PDF text limit"));
            }
            Ok(())
        };
        tokio::try_join!(write, read).ok()?;
        child.wait().await.ok()?.success().then_some(buffer)
    })
    .await
    .ok()?
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Card {
    csrf: String,
    request: String,
    note: String,
    revision: i32,
    start: usize,
    end: usize,
    question: String,
}

fn card_scope(
    topic: &str,
    request: &str,
    note: &str,
    revision: i32,
    start: usize,
    end: usize,
) -> String {
    format!("topic/{topic}/card/{request}/{note}/{revision}/{start}/{end}")
}

async fn card(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(f): Form<Card>,
) -> Result<Response> {
    let token = memory::token(&headers)?;
    let lang = locale(&code)?;
    let id = canonical_id(&id)?;
    let request = canonical_id(&f.request)?;
    let note = canonical_id(&f.note)?;
    memory::check(
        token,
        &card_scope(&id, &request, &note, f.revision, f.start, f.end),
        &f.csrf,
    )?;
    retrieval::validate_question(&f.question).map_err(|_| INVALID)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    lock_track(&mut tx, &id).await?;
    let body: Option<String> = sqlx::query_scalar(
        "SELECT n.body FROM workspace.note n JOIN workspace.topic_source s USING(note_id)
         WHERE s.topic_id=$1::uuid AND n.note_id=$2::uuid AND n.revision=$3 FOR SHARE OF n",
    )
    .bind(&id)
    .bind(&note)
    .bind(f.revision)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some(body) = body else {
        tx.rollback().await.map_err(db)?;
        let mut response = show(&pool, token, lang, &id, None, Some("changed")).await?;
        *response.status_mut() = StatusCode::CONFLICT;
        return Ok(response);
    };
    let draft = Draft::Passages(vec![Span {
        citation: note.clone(),
        start: f.start,
        end: f.end,
    }]);
    let answer = retrieval::validate_passages(
        &draft,
        &[Source {
            citation: &note,
            excerpt: &body,
        }],
    )
    .map_err(|_| INVALID)?[0]
        .text;
    let result=sqlx::query("INSERT INTO memory.card (id,topic_id,note_id,note_revision,passage_start,question,answer,target)
         VALUES ($1::uuid,$2::uuid,$3::uuid,$4,$5,$6,$7,0.90) ON CONFLICT DO NOTHING")
        .bind(&request).bind(&id).bind(&note).bind(f.revision).bind(f.start as i32).bind(f.question.trim()).bind(answer)
        .execute(&mut *tx).await.map_err(db)?;
    if result.rows_affected() == 0 {
        let same:bool=sqlx::query_scalar("SELECT EXISTS(SELECT FROM memory.card WHERE id=$1::uuid AND topic_id=$2::uuid AND question=$3 AND answer=$4)")
            .bind(request).bind(&id).bind(f.question.trim()).bind(answer).fetch_one(&mut *tx).await.map_err(db)?;
        if !same {
            return Err(StatusCode::CONFLICT);
        }
    }
    tx.commit().await.map_err(db)?;
    show(&pool, token, lang, &id, None, Some("saved")).await
}
