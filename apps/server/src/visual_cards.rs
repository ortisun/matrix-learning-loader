use super::{editorial, locale, memory, notebook, render, session_token, visual_png};
use axum::{
    Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use learning_web::{
    Locale, Page,
    visual_recall::{VisualCardDraft, VisualCardNotice, VisualRecall},
};
use sqlx::{PgPool, Postgres, Transaction};
use std::collections::HashMap;
use tokio::sync::Semaphore;

type Result<T> = std::result::Result<T, StatusCode>;
const MAX_FORM: usize = visual_png::MAX_UPLOAD + 192 * 1024;
static UPLOADS: Semaphore = Semaphore::const_new(4);

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/{locale}/lessons/{id}/cards/visual/new",
            get(new_card)
                .post(create)
                .layer(DefaultBodyLimit::max(MAX_FORM)),
        )
        .route("/{locale}/reviews/{id}/image/{face}", get(image))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

fn scope(edition: &str, id: &str) -> String {
    format!("visual-card/{edition}/{id}")
}

fn authoring_page(
    lang: Locale,
    edition: String,
    title: String,
    id: String,
    token: &str,
    error: Option<(VisualCardDraft, VisualCardNotice, StatusCode)>,
) -> Response {
    let csrf = notebook::form_key(token, &scope(&edition, &id));
    let (draft, notice, status) = match error {
        Some((draft, notice, status)) => (Some(Box::new(draft)), Some(notice), status),
        None => (None, None, StatusCode::OK),
    };
    (
        status,
        render(
            lang,
            Page::CreateVisualCard {
                edition,
                title,
                id,
                csrf,
                draft,
                notice,
            },
        ),
    )
        .into_response()
}

async fn new_card(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = memory::token(&headers)?;
    let edition = editorial::canonical_id(&edition)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    let id = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(authoring_page(lang, edition, title, id, token, None))
}

struct Upload {
    id: String,
    csrf: String,
    draft: VisualCardDraft,
    image: Vec<u8>,
}

async fn read_form(mut form: Multipart) -> Result<Upload> {
    let invalid = StatusCode::UNPROCESSABLE_ENTITY;
    let mut parts = HashMap::new();
    while let Some(mut field) = form.next_field().await.map_err(|error| error.status())? {
        let name = field.name().ok_or(invalid)?.to_owned();
        let limit = match name.as_str() {
            "image" => visual_png::MAX_UPLOAD,
            "question" => 8_000 * 4,
            "answer" => 32_000 * 4,
            "description" => 320 * 4,
            "id" | "csrf" => 64,
            "target" | "x" | "y" | "mask_width" | "mask_height" => 16,
            _ => return Err(invalid),
        };
        if parts.contains_key(&name) {
            return Err(invalid);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(|error| error.status())? {
            if bytes.len() + chunk.len() > limit {
                return Err(StatusCode::PAYLOAD_TOO_LARGE);
            }
            bytes.extend_from_slice(&chunk);
        }
        parts.insert(name, bytes);
    }
    let image = parts.remove("image").ok_or(invalid)?;
    let mut text =
        |key: &str| String::from_utf8(parts.remove(key).ok_or(invalid)?).map_err(|_| invalid);
    Ok(Upload {
        id: text("id")?,
        csrf: text("csrf")?,
        draft: VisualCardDraft {
            question: text("question")?,
            answer: text("answer")?,
            description: text("description")?,
            target: text("target")?,
            x: text("x")?,
            y: text("y")?,
            mask_width: text("mask_width")?,
            mask_height: text("mask_height")?,
        },
        image,
    })
}

fn mask(draft: &VisualCardDraft) -> Option<visual_png::Occlusion> {
    Some(visual_png::Occlusion {
        x: draft.x.parse().ok()?,
        y: draft.y.parse().ok()?,
        width: draft.mask_width.parse().ok()?,
        height: draft.mask_height.parse().ok()?,
    })
}

async fn create(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    form: Multipart,
) -> Result<Response> {
    use VisualCardNotice::{Conflict, Invalid, InvalidImage, InvalidMask, Quota};

    let lang = locale(&code)?;
    let token = memory::token(&headers)?;
    let edition = editorial::canonical_id(&edition)?;
    let slot = UPLOADS
        .try_acquire()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let Upload {
        id,
        csrf,
        draft,
        image,
    } = read_form(form).await?;
    let id = editorial::canonical_id(&id)?;
    memory::check(token, &scope(&edition, &id), &csrf)?;

    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    tx.commit().await.map_err(db)?;

    let invalid = StatusCode::UNPROCESSABLE_ENTITY;
    let failure = |draft, notice, status| {
        Ok(authoring_page(
            lang,
            edition.clone(),
            title.clone(),
            id.clone(),
            token,
            Some((draft, notice, status)),
        ))
    };
    let description = draft.description.trim();
    let target = draft
        .target
        .parse::<i16>()
        .ok()
        .filter(|&target| memory::valid_card(&draft.question, &draft.answer, target));
    let Some(target) = target.filter(|_| {
        !description.is_empty() && !description.contains('\0') && description.chars().count() <= 320
    }) else {
        return failure(draft, Invalid, invalid);
    };
    let Some(mask) = mask(&draft) else {
        return failure(draft, InvalidMask, invalid);
    };
    let result = tokio::task::spawn_blocking(move || {
        // Hold the slot even when the request is canceled during decoding.
        let _slot = slot;
        visual_png::make_faces(&image, mask)
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let faces = match result {
        Ok(faces) => faces,
        Err(visual_png::Invalid::Image) => return failure(draft, InvalidImage, invalid),
        Err(visual_png::Invalid::Mask) => return failure(draft, InvalidMask, invalid),
    };

    let status: String = sqlx::query_scalar(
        "SELECT memory.create_visual_card(\
        $1,$2::text::uuid,$3::text::uuid,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
    )
    .bind(token)
    .bind(&edition)
    .bind(&id)
    .bind(lang.code())
    .bind(&draft.question)
    .bind(&draft.answer)
    .bind(target)
    .bind(description)
    .bind(faces.width as i32)
    .bind(faces.height as i32)
    .bind(mask.x as i32)
    .bind(mask.y as i32)
    .bind(mask.width as i32)
    .bind(mask.height as i32)
    .bind(faces.original)
    .bind(faces.masked)
    .fetch_one(&pool)
    .await
    .map_err(db)?;
    match status.as_str() {
        "created" | "replayed" => Ok(memory::queue_redirect(&code)),
        "invalid" => failure(draft, Invalid, invalid),
        "quota" => failure(draft, Quota, StatusCode::INSUFFICIENT_STORAGE),
        "conflict" => failure(draft, Conflict, StatusCode::CONFLICT),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "restricted" => Err(StatusCode::LOCKED),
        "not_found" => Err(StatusCode::NOT_FOUND),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

pub(super) async fn metadata(
    tx: &mut Transaction<'_, Postgres>,
    card_id: &str,
) -> Result<Option<VisualRecall>> {
    let dimensions: Option<(i32, i32, String)> = sqlx::query_as(
        "SELECT width,height,description FROM memory.visual_card WHERE card_id=$1::text::uuid",
    )
    .bind(card_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    Ok(dimensions.map(|(width, height, description)| VisualRecall {
        width,
        height,
        description,
    }))
}

async fn image(
    State(pool): State<PgPool>,
    Path((code, id, face)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    let answer = match face.as_str() {
        "prompt" => false,
        "answer" => true,
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let bytes: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT memory.read_visual_face($1,$2::text::uuid,$3)")
            .bind(token)
            .bind(id)
            .bind(answer)
            .fetch_one(&pool)
            .await
            .map_err(db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::HeaderName::from_static("cross-origin-resource-policy"),
                "same-origin",
            ),
        ],
        bytes.ok_or(StatusCode::NOT_FOUND)?,
    )
        .into_response())
}
