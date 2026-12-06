use super::{
    authoring, catalog_admin, diagrams::Provider, editorial, library_generation, locale, memory,
    notebook,
};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::citation_diagram::{EvidenceMap, Format, render};
use learning_web::{Locale, Page, generated_diagram::GeneratedDiagram};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) const ROUTE: &str =
    "/{locale}/library/evidence/{evidence}/generations/{receipt}/diagrams/{ordinal}";

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            ROUTE,
            get(open).post(save).layer(DefaultBodyLimit::max(2048)),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

struct DiagramRoute {
    language: Locale,
    evidence: String,
    receipt: String,
    ordinal: u8,
}

impl DiagramRoute {
    fn parse((code, evidence, receipt, ordinal): (String, String, String, u8)) -> Result<Self> {
        if !(1..=2).contains(&ordinal) {
            return Err(StatusCode::NOT_FOUND);
        }
        Ok(Self {
            language: locale(&code)?,
            evidence: editorial::canonical_id(&evidence)?,
            receipt: editorial::canonical_id(&receipt)?,
            ordinal,
        })
    }

    fn form_key(&self, token: &str, request: &str, proof: &str) -> String {
        authoring::form_key(
            token,
            "citation-diagram",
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
        headers: &HeaderMap,
        source: Source,
        request_id: String,
        csrf: String,
        conflict: Option<String>,
    ) -> Response {
        let excalidraw = Provider::Excalidraw.editor(headers, &source.locale).is_ok();
        let drawio = Provider::DrawIo.editor(headers, &source.locale).is_ok();
        super::render(
            self.language,
            Page::GeneratedDiagram(Box::new(GeneratedDiagram {
                evidence_id: self.evidence,
                receipt_id: self.receipt,
                ordinal: self.ordinal,
                source_id: source.source_id,
                source_locale: source.locale,
                source_title: source.title,
                source_revision: source.revision,
                claim: source.text,
                quote: source.quote,
                request_id,
                csrf,
                excalidraw,
                drawio,
                conflict,
            })),
        )
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    text: String,
    quote: String,
    title: String,
    source_id: String,
    revision: i32,
    locale: String,
    content_hash: String,
}

impl Source {
    fn proof(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
    }

    fn document(&self, lang: Locale, provider: Provider) -> Result<String> {
        let (claim_heading, quote_heading, relationship, revision) = match lang {
            Locale::English => ("Draft claim", "Verified excerpt", "cites", "Revision"),
            Locale::Portuguese => (
                "Afirmação do rascunho",
                "Trecho verificado",
                "cita",
                "Revisão",
            ),
        };
        let source = format!("{} · {revision} {}", self.title, self.revision);
        let format = match provider {
            Provider::Excalidraw => Format::Excalidraw,
            Provider::DrawIo => Format::DrawIo,
            // An evidence map is not a process: the database accepts only
            // Excalidraw and Draw.io for generated maps (migration 0061).
            Provider::Bpmn => return Err(StatusCode::NOT_FOUND),
        };
        render(
            &EvidenceMap {
                claim_heading,
                claim: &self.text,
                quote_heading,
                quote: &self.quote,
                source: &source,
                relationship,
            },
            format,
        )
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)
        .and_then(|document| {
            if provider.validate(&document) {
                Ok(document)
            } else {
                Err(StatusCode::SERVICE_UNAVAILABLE)
            }
        })
    }
}

#[derive(Deserialize)]
struct SourceRead {
    status: String,
    source: Option<Source>,
}

async fn read_source(pool: &PgPool, token: &str, route: &DiagramRoute) -> Result<Source> {
    let payload: String = sqlx::query_scalar(
        "SELECT retrieval.verified_generation_claim($1,$2::uuid,$3::uuid,$4)::text",
    )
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
    let source = projection.source.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    if Locale::parse(&source.locale).is_none()
        || source.revision < 1
        || editorial::canonical_id(&source.source_id).as_deref() != Ok(source.source_id.as_str())
    {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(source)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    request_id: String,
    csrf: String,
    provider: String,
}

async fn open(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
) -> Result<Response> {
    let route = DiagramRoute::parse(path)?;
    let token = memory::token(&headers)?;
    let source = match read_source(&pool, token, &route).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let id: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let csrf = route.form_key(token, &id, &source.proof()?);
    Ok(route.page(&headers, source, id, csrf, None))
}

async fn save(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
    Form(form): Form<Confirm>,
) -> Result<Response> {
    let route = DiagramRoute::parse(path)?;
    let token = memory::token(&headers)?;
    let request_id = editorial::canonical_id(&form.request_id)?;
    let provider = Provider::parse(&form.provider)?;
    let source = match read_source(&pool, token, &route).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let proof = source.proof()?;
    authoring::validate_form_key(&form.csrf, &route.form_key(token, &request_id, &proof))?;
    provider.editor(&headers, &source.locale)?;
    // Use the source language for both the native document and its editor.
    let language = locale(&source.locale)?;
    let document = source.document(language, provider)?;
    let status: String = sqlx::query_scalar(
        "SELECT workspace.create_generation_diagram($1,$2::uuid,$3::uuid,$4,$5,$6::uuid,$7::jsonb,$8)",
    )
    .bind(token)
    .bind(&route.evidence)
    .bind(&route.receipt)
    .bind(i16::from(route.ordinal))
    .bind(&form.provider)
    .bind(&request_id)
    .bind(&proof)
    .bind(&document)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => Ok(Redirect::to(&format!(
            "/{}/lessons/{}/diagrams/{}",
            source.locale, source.source_id, form.provider
        ))
        .into_response()),
        "conflict" => Ok((
            StatusCode::CONFLICT,
            route.page(&headers, source, request_id, form.csrf, Some(form.provider)),
        )
            .into_response()),
        status => route.unavailable(super::retrieval_evidence::evidence_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagram_confirmation_seal_binds_source_to_the_preview() {
        let route = DiagramRoute {
            language: Locale::English,
            evidence: "evidence".into(),
            receipt: "receipt".into(),
            ordinal: 1,
        };
        let preview = route.form_key("session", "request", "first proof");
        assert_ne!(
            preview,
            route.form_key("session", "request", "changed proof")
        );
        assert_ne!(
            preview,
            route.form_key("session", "other request", "first proof")
        );
        assert_ne!(
            preview,
            route.form_key("other session", "request", "first proof")
        );
    }
}
