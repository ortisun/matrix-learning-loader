use super::{authoring, catalog_admin, editorial, library_generation, locale, memory, notebook};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use learning_domain::citation_flashcard::suggest_cloze;
use learning_web::{Locale, Page, generated_flashcard::GeneratedFlashcard};
use serde::Deserialize;
use sqlx::PgPool;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) const ROUTE: &str =
    "/{locale}/library/evidence/{evidence}/generations/{receipt}/cards/{ordinal}";

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            ROUTE,
            get(open)
                .post(save)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

struct CardRoute {
    locale: Locale,
    evidence: String,
    receipt: String,
    ordinal: u8,
}

impl CardRoute {
    fn parse((code, evidence, receipt, ordinal): (String, String, String, u8)) -> Result<Self> {
        if !(1..=2).contains(&ordinal) {
            return Err(StatusCode::NOT_FOUND);
        }
        Ok(Self {
            locale: locale(&code)?,
            evidence: editorial::canonical_id(&evidence)?,
            receipt: editorial::canonical_id(&receipt)?,
            ordinal,
        })
    }

    fn form_key(&self, token: &str, card: &str) -> String {
        authoring::form_key(
            token,
            "library-flashcard",
            self.locale.code(),
            &format!("{}/{}/{}/{card}", self.evidence, self.receipt, self.ordinal),
        )
    }

    fn unavailable(self, status: StatusCode) -> Result<Response> {
        library_generation::inaccessible(self.locale, self.evidence, status)
    }

    fn render(self, source: Source, form: CardForm, invalid: bool) -> Result<Response> {
        let source_locale = Locale::parse(&source.locale).ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
        let source_id = editorial::canonical_id(&source.source_id)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(super::render(
            self.locale,
            Page::GeneratedFlashcard(Box::new(GeneratedFlashcard {
                evidence_id: self.evidence,
                receipt_id: self.receipt,
                ordinal: self.ordinal,
                source_id,
                source_locale: source_locale.code().to_owned(),
                source_title: source.title,
                source_revision: source.revision,
                quote: source.quote,
                card_id: form.id,
                csrf: form.csrf,
                question: form.question,
                answer: form.answer,
                target: form.target,
                invalid,
            })),
        ))
    }
}

#[derive(Deserialize)]
struct Source {
    quote: String,
    title: String,
    source_id: String,
    locale: String,
    revision: i32,
}

#[derive(Deserialize)]
struct SourceRead {
    status: String,
    source: Option<Source>,
}

async fn read_source(pool: &PgPool, token: &str, route: &CardRoute) -> Result<Source> {
    let payload: String =
        sqlx::query_scalar("SELECT memory.generation_card_source($1,$2::uuid,$3::uuid,$4)::text")
            .bind(token)
            .bind(&route.evidence)
            .bind(&route.receipt)
            .bind(i16::from(route.ordinal))
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let projection: SourceRead =
        serde_json::from_str(&payload).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if projection.status != "found" {
        return Err(super::retrieval_evidence::evidence_error(
            &projection.status,
        ));
    }
    projection.source.ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardForm {
    id: String,
    question: String,
    answer: String,
    target: i16,
    csrf: String,
}

async fn open(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
) -> Result<Response> {
    let route = CardRoute::parse(path)?;
    let token = memory::token(&headers)?;
    let source = match read_source(&pool, token, &route).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let id: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let (question, answer) = suggest_cloze(&source.quote).map_or_else(
        || (String::new(), source.quote.clone()),
        |draft| (draft.question, draft.answer),
    );
    let form = CardForm {
        csrf: route.form_key(token, &id),
        id,
        question,
        answer,
        target: 90,
    };
    route.render(source, form, false)
}

async fn save(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
    Form(mut form): Form<CardForm>,
) -> Result<Response> {
    let route = CardRoute::parse(path)?;
    let token = memory::token(&headers)?;
    form.id = editorial::canonical_id(&form.id)?;
    authoring::validate_form_key(&form.csrf, &route.form_key(token, &form.id))?;
    let status = if memory::valid_card(&form.question, &form.answer, form.target) {
        sqlx::query_scalar::<_, String>(
            "SELECT memory.create_generation_card($1,$2::uuid,$3::uuid,$4,$5::uuid,$6,$7,$8)",
        )
        .bind(token)
        .bind(&route.evidence)
        .bind(&route.receipt)
        .bind(i16::from(route.ordinal))
        .bind(&form.id)
        .bind(&form.question)
        .bind(&form.answer)
        .bind(form.target)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    match status.as_str() {
        "created" | "replayed" => Ok(memory::queue_redirect(route.locale.code())),
        "invalid" => match read_source(&pool, token, &route).await {
            Ok(source) => Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                route.render(source, form, true)?,
            )
                .into_response()),
            Err(status) => route.unavailable(status),
        },
        "conflict" => Err(StatusCode::CONFLICT),
        status => route.unavailable(super::retrieval_evidence::evidence_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_seal_binds_session_and_every_source_component() {
        let mut route = CardRoute {
            locale: Locale::English,
            evidence: "evidence".into(),
            receipt: "receipt".into(),
            ordinal: 1,
        };
        let original = route.form_key("session", "card");
        assert_ne!(original, route.form_key("other session", "card"));
        assert_ne!(original, route.form_key("session", "other card"));
        route.ordinal = 2;
        assert_ne!(original, route.form_key("session", "card"));
        route.ordinal = 1;
        route.receipt.push('2');
        assert_ne!(original, route.form_key("session", "card"));
        route.receipt.pop();
        route.evidence.push('2');
        assert_ne!(original, route.form_key("session", "card"));
        route.evidence.pop();
        route.locale = Locale::parse("pt-BR").unwrap();
        assert_ne!(original, route.form_key("session", "card"));
    }
}
