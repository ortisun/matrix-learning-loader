use super::{authoring, catalog_admin, editorial, library_generation, locale, notebook};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::authoring::LessonDraft;
use learning_web::{
    Locale, Page,
    generated_lesson::{
        GeneratedLesson, GeneratedLessonError, GeneratedLessonProvenance, GeneratedLessonSource,
    },
};
use serde::Deserialize;
use sqlx::PgPool;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) const ROUTE: &str =
    "/{locale}/library/evidence/{evidence}/generations/{receipt}/lesson-drafts/{ordinal}";

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            ROUTE,
            get(open)
                .post(save)
                .layer(DefaultBodyLimit::max(192 * 1024)),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

struct DraftRoute {
    language: Locale,
    evidence: String,
    receipt: String,
    ordinal: u8,
}

impl DraftRoute {
    fn parse((language, evidence, receipt, ordinal): (String, String, String, u8)) -> Result<Self> {
        if !(1..=2).contains(&ordinal) {
            return Err(StatusCode::NOT_FOUND);
        }
        Ok(Self {
            language: locale(&language)?,
            evidence: editorial::canonical_id(&evidence)?,
            receipt: editorial::canonical_id(&receipt)?,
            ordinal,
        })
    }

    fn form_key(&self, token: &str, request: &str, proof: &str) -> String {
        authoring::form_key(
            token,
            "generated-lesson",
            self.language.code(),
            &format!(
                "{}/{}/{}/{request}/{proof}",
                self.evidence, self.receipt, self.ordinal
            ),
        )
    }

    fn unavailable(self, status: StatusCode) -> Result<Response> {
        library_generation::inaccessible(self.language, self.evidence, status)
    }

    fn page(
        self,
        source: GeneratedLessonSource,
        form: DraftForm,
        error: Option<GeneratedLessonError>,
    ) -> Response {
        super::render(
            self.language,
            Page::GeneratedLesson(Box::new(GeneratedLesson {
                evidence_id: self.evidence,
                receipt_id: self.receipt,
                ordinal: self.ordinal,
                source,
                request_id: form.request_id,
                csrf: form.csrf,
                lesson_id: form.lesson_id,
                title: form.title,
                body: form.body,
                confirmed: form.confirmed.as_deref() == Some("on"),
                error,
            })),
        )
    }
}

#[derive(Deserialize)]
struct SourceRead {
    status: String,
    source: Option<GeneratedLessonSource>,
}

fn source_error(status: &str) -> StatusCode {
    match status {
        "forbidden" => StatusCode::FORBIDDEN,
        "conflict" => StatusCode::CONFLICT,
        status => super::retrieval_evidence::evidence_error(status),
    }
}

async fn read_source(
    pool: &PgPool,
    token: &str,
    route: &DraftRoute,
) -> Result<GeneratedLessonSource> {
    let raw: String =
        sqlx::query_scalar("SELECT content.generated_lesson_source($1,$2::uuid,$3::uuid,$4)::text")
            .bind(token)
            .bind(&route.evidence)
            .bind(&route.receipt)
            .bind(i16::from(route.ordinal))
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let projection: SourceRead =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if projection.status != "found" {
        return Err(source_error(&projection.status));
    }
    let source = projection.source.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    if Locale::parse(&source.locale).is_none()
        || source.revision < 1
        || editorial::canonical_id(&source.source_id).as_deref() != Ok(source.source_id.as_str())
        || editorial::canonical_id(&source.program_id).as_deref() != Ok(source.program_id.as_str())
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(source)
}

pub(super) async fn load_provenance(
    pool: &PgPool,
    token: &str,
    program: &str,
    edition: &str,
) -> Result<Option<GeneratedLessonProvenance>> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT content.lesson_generation_provenance($1,$2::uuid,$3::uuid)::text",
    )
    .bind(token)
    .bind(program)
    .bind(edition)
    .fetch_one(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    raw.map(|value| serde_json::from_str(&value).map_err(|_| StatusCode::SERVICE_UNAVAILABLE))
        .transpose()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftForm {
    request_id: String,
    csrf: String,
    lesson_id: String,
    title: String,
    body: String,
    confirmed: Option<String>,
}

impl DraftForm {
    fn lesson(&mut self, source: &GeneratedLessonSource) -> Option<LessonDraft> {
        let mut has_nul = false;
        for value in [&mut self.lesson_id, &mut self.title, &mut self.body] {
            has_nul |= value.contains('\0');
            value.retain(|character| character != '\0');
        }
        let lesson = LessonDraft {
            program: source.program_id.clone(),
            curriculum_version: source.curriculum.clone(),
            objective: source.objective.clone(),
            lesson: self.lesson_id.trim().to_owned(),
            revision: 1,
            locale: source.locale.clone(),
            title: self.title.trim().to_owned(),
            body: self.body.replace("\r\n", "\n"),
            sources: source.source_urls.clone(),
        };
        (self.confirmed.as_deref() == Some("on") && !has_nul && authoring::valid_lesson(&lesson))
            .then_some(lesson)
    }
}

async fn open(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
) -> Result<Response> {
    let route = DraftRoute::parse(path)?;
    let token = super::session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let source = match read_source(&pool, token, &route).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let request_id: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let proof = serde_json::to_string(&source).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let form = DraftForm {
        csrf: route.form_key(token, &request_id, &proof),
        request_id,
        lesson_id: String::new(),
        title: source.title.chars().take(200).collect(),
        body: source.text.clone(),
        confirmed: None,
    };
    Ok(route.page(source, form, None))
}

async fn save(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
    Form(mut form): Form<DraftForm>,
) -> Result<Response> {
    let route = DraftRoute::parse(path)?;
    let token = super::retrieval_evidence::same_origin_token(&headers)?;
    let request_id = editorial::canonical_id(&form.request_id)?;
    let source = match read_source(&pool, token, &route).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let proof = serde_json::to_string(&source).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    authoring::validate_form_key(&form.csrf, &route.form_key(token, &request_id, &proof))?;

    let Some(lesson) = form.lesson(&source) else {
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            route.page(source, form, Some(GeneratedLessonError::Invalid)),
        )
            .into_response());
    };
    let (status, edition): (String, Option<String>) = sqlx::query_as(
        "SELECT status,edition_id::text FROM content.create_generated_lesson(
            $1,$2::uuid,$3::uuid,$4,$5::uuid,$6::jsonb,$7,$8,$9)",
    )
    .bind(token)
    .bind(&route.evidence)
    .bind(&route.receipt)
    .bind(i16::from(route.ordinal))
    .bind(&request_id)
    .bind(&proof)
    .bind(&lesson.lesson)
    .bind(&lesson.title)
    .bind(&lesson.body)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            let edition = edition.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            Ok(Redirect::to(&format!(
                "/{}/admin/programs/{}/lessons/{edition}?saved=true",
                route.language.code(),
                source.program_id
            ))
            .into_response())
        }
        "conflict" => Ok((
            StatusCode::CONFLICT,
            route.page(source, form, Some(GeneratedLessonError::Conflict)),
        )
            .into_response()),
        "invalid" => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            route.page(source, form, Some(GeneratedLessonError::Invalid)),
        )
            .into_response()),
        status => route.unavailable(source_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::{from_value, json};

    #[test]
    fn draft_confirmation_cannot_supply_publication_scope_or_provenance() {
        let mut payload = json!({
            "request_id": "request",
            "csrf": "seal",
            "lesson_id": "practice",
            "title": "Practice with a source",
            "body": "The author revised the manuscript.",
            "confirmed": "on",
        });
        assert!(from_value::<DraftForm>(payload.clone()).is_ok());
        for field in ["objective", "source_id", "approval", "revision"] {
            payload[field] = json!("untrusted");
            assert!(from_value::<DraftForm>(payload.clone()).is_err(), "{field}");
            payload.as_object_mut().unwrap().remove(field);
        }
    }

    #[test]
    fn preview_confirmation_is_bound_to_exact_receipt_and_source() {
        let route = DraftRoute {
            language: Locale::English,
            evidence: "evidence".into(),
            receipt: "receipt".into(),
            ordinal: 1,
        };
        let seal = route.form_key("session", "request", "pinned source");
        assert_ne!(
            seal,
            route.form_key("session", "request", "different source")
        );
        assert_ne!(
            seal,
            route.form_key("session", "different request", "pinned source")
        );
        let other_claim = DraftRoute {
            ordinal: 2,
            ..route
        };
        assert_ne!(
            seal,
            other_claim.form_key("session", "request", "pinned source")
        );
    }
}
