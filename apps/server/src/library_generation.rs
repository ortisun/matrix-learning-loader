use super::{
    authoring, catalog_admin, editorial, generation, library, notebook, render, retrieval_evidence,
    session_token,
};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, MatchedPath, Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::retrieval::validate_question;
use learning_web::{
    Locale, Page,
    agent_memory::Source,
    library_generation::{
        GenerationClaim, GenerationFailure, GenerationForm, GenerationPhase, GenerationProblem,
        GenerationReceipt, GenerationScreen, GenerationState, GenerationSummary,
        GenerationUnavailable, GenerationView,
    },
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

const COMPOSE_ROUTE: &str = "/{locale}/library/evidence/{evidence}/generate";
const RECEIPT_ROUTE: &str = "/{locale}/library/evidence/{evidence}/generations/{receipt}";

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            COMPOSE_ROUTE,
            get(open).post(enqueue).layer(DefaultBodyLimit::max(8192)),
        )
        .route(RECEIPT_ROUTE, get(receipt))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

pub(super) async fn protect_referrers(path: MatchedPath, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if super::agent_memory::private_path(path.as_str())
        || matches!(
            path.as_str(),
            COMPOSE_ROUTE
                | RECEIPT_ROUTE
                | super::generated_flashcards::ROUTE
                | super::generated_diagrams::ROUTE
                | super::generated_lessons::ROUTE
        )
    {
        response.headers_mut().insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    }
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmittedForm {
    csrf: String,
    request_id: String,
    question: String,
    consent: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Queued,
    Running,
    Completed,
    Failed,
}

impl From<Phase> for GenerationPhase {
    fn from(phase: Phase) -> Self {
        match phase {
            Phase::Queued => Self::Queued,
            Phase::Running => Self::Running,
            Phase::Completed => Self::Completed,
            Phase::Failed => Self::Failed,
        }
    }
}

#[derive(Deserialize)]
struct History {
    status: String,
    jobs: Option<Vec<HistoryItem>>,
}

#[derive(Deserialize)]
struct HistoryItem {
    id: String,
    state: Phase,
    created_at: String,
}

#[derive(Deserialize)]
struct Job {
    id: String,
    evidence_id: String,
    model_id: String,
    state: Phase,
    answer: Option<Answer>,
    failure: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Answer {
    Answered { claims: Vec<Claim> },
    InsufficientEvidence,
}

#[derive(Deserialize)]
struct Claim {
    text: String,
    citation: String,
    quote: String,
    source_id: String,
    revision: i32,
}

impl Job {
    fn receipt(self, evidence: &str, receipt: &str) -> Result<GenerationReceipt> {
        if self.id != receipt || self.evidence_id != evidence {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        let state = match self.state {
            Phase::Queued => GenerationState::Queued,
            Phase::Running => GenerationState::Running,
            Phase::Failed => GenerationState::Failed(match self.failure.as_deref() {
                Some("provider_unavailable") => GenerationFailure::ProviderUnavailable,
                Some("invalid_output") => GenerationFailure::InvalidOutput,
                Some("expired") => GenerationFailure::Expired,
                _ => GenerationFailure::Unavailable,
            }),
            Phase::Completed => match self.answer.ok_or(StatusCode::SERVICE_UNAVAILABLE)? {
                Answer::InsufficientEvidence => GenerationState::InsufficientEvidence,
                Answer::Answered { claims } if !claims.is_empty() => GenerationState::Answered(
                    claims
                        .into_iter()
                        .map(|claim| {
                            Ok(GenerationClaim {
                                citation: claim.citation,
                                text: claim.text,
                                quote: claim.quote,
                                source_id: trusted_id(&claim.source_id)?,
                                revision: claim.revision,
                            })
                        })
                        .collect::<Result<_>>()?,
                ),
                Answer::Answered { .. } => return Err(StatusCode::SERVICE_UNAVAILABLE),
            },
        };
        Ok(GenerationReceipt {
            id: self.id,
            model_id: self.model_id,
            state,
            can_create_lesson: false,
        })
    }
}

fn trusted_id(value: &str) -> Result<String> {
    Uuid::parse_str(value)
        .map(|id| id.to_string())
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

fn compose_path(locale: &str, evidence: &str) -> String {
    format!("/{locale}/library/evidence/{evidence}/generate")
}

fn receipt_path(locale: &str, evidence: &str, receipt: &str) -> String {
    format!("/{locale}/library/evidence/{evidence}/generations/{receipt}")
}

fn form_key(token: &str, locale: Locale, evidence: &str, receipt: &str) -> String {
    authoring::form_key(
        token,
        "library-generation",
        locale.code(),
        &format!("{evidence}/{receipt}"),
    )
}

fn page(locale: Locale, evidence: String, screen: GenerationScreen) -> Response {
    render(
        locale,
        Page::LibraryGeneration(Box::new(GenerationView {
            evidence_id: evidence,
            screen,
        })),
    )
}

pub(super) fn inaccessible(
    locale: Locale,
    evidence: String,
    status: StatusCode,
) -> Result<Response> {
    let notice = match status {
        StatusCode::CONFLICT => GenerationUnavailable::Stale,
        StatusCode::GONE => GenerationUnavailable::Gone,
        _ => return Err(status),
    };
    Ok((
        status,
        page(locale, evidence, GenerationScreen::Unavailable(notice)),
    )
        .into_response())
}

async fn history(pool: &PgPool, token: &str, evidence: &str) -> Result<Vec<GenerationSummary>> {
    let raw: String = sqlx::query_scalar("SELECT retrieval.library_generations($1,$2::uuid)::text")
        .bind(token)
        .bind(evidence)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let parsed: History =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if parsed.status != "found" {
        return Err(generation::status_error(&parsed.status));
    }
    parsed
        .jobs
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?
        .into_iter()
        .map(|job| {
            Ok(GenerationSummary {
                id: trusted_id(&job.id)?,
                state: job.state.into(),
                created_at: job.created_at,
            })
        })
        .collect()
}

async fn compose(
    pool: &PgPool,
    token: &str,
    locale: Locale,
    evidence: String,
    model: Option<&generation::GenerationModel>,
    submission_error: Option<(StatusCode, GenerationProblem, String)>,
    memory: Option<(String, Source)>,
) -> Result<Response> {
    let context = match retrieval_evidence::load_context(pool, token, &evidence).await {
        Ok(context) => context,
        Err(status) => return inaccessible(locale, evidence, status),
    };
    if context.locale != locale.code() {
        let mut target = compose_path(&context.locale, &evidence);
        if let Some((id, _)) = memory {
            target.push_str(&format!("?memory={id}"));
        }
        return Ok(Redirect::to(&target).into_response());
    }
    let recent = match history(pool, token, &evidence).await {
        Ok(recent) => recent,
        Err(status) => return inaccessible(locale, evidence, status),
    };
    let (status, mut problem, question) = match submission_error {
        Some((status, problem, question)) => (status, Some(problem), question),
        None => (
            StatusCode::OK,
            None,
            memory.as_ref().map_or_else(String::new, |(_, source)| {
                follow_up_question(locale, &source.title)
            }),
        ),
    };
    let has_public_lessons = context.has_public_lessons();
    let available = has_public_lessons && generation::model_available(pool, model).await;
    let form = if available {
        let request_id = library::new_request_id()?;
        Some(GenerationForm {
            csrf: form_key(token, locale, &evidence, &request_id),
            request_id,
            question,
            memory: memory.map(|(_, source)| source),
        })
    } else {
        if model.is_some() && !has_public_lessons && problem.is_none() {
            problem = Some(GenerationProblem::NoPublicSources);
        }
        None
    };
    Ok((
        status,
        page(
            locale,
            evidence,
            GenerationScreen::Compose {
                form,
                recent,
                problem,
            },
        ),
    )
        .into_response())
}

fn follow_up_question(locale: Locale, title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    match locale {
        Locale::English => format!("What should I practice after studying {title}?"),
        Locale::Portuguese => format!("O que devo praticar depois de estudar {title}?"),
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn memory_follow_up_uses_the_public_title_as_an_editable_question() {
        assert_eq!(
            follow_up_question(Locale::Portuguese, " Revisão\nde   integridade "),
            "O que devo praticar depois de estudar Revisão de integridade?"
        );
        let longest_title = "á".repeat(256);
        assert!(validate_question(&follow_up_question(Locale::English, &longest_title)).is_ok());
    }
}

#[derive(Deserialize)]
struct ComposeQuery {
    memory: Option<String>,
}

async fn open(
    State(pool): State<PgPool>,
    Path((language, evidence)): Path<(String, String)>,
    Query(query): Query<ComposeQuery>,
    model: Option<Extension<generation::GenerationModel>>,
    headers: HeaderMap,
) -> Result<Response> {
    let locale = super::locale(&language)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let evidence = editorial::canonical_id(&evidence)?;
    let memory = if let Some(id) = query.memory {
        let id = editorial::canonical_id(&id)?;
        match super::agent_memory::focus(&pool, token, &id, &evidence).await {
            Ok(source) => Some((id, source)),
            Err(status) => return inaccessible(locale, evidence, status),
        }
    } else {
        None
    };
    compose(
        &pool,
        token,
        locale,
        evidence,
        model.as_ref().map(|Extension(model)| model),
        None,
        memory,
    )
    .await
}

async fn enqueue(
    State(pool): State<PgPool>,
    Path((language, evidence)): Path<(String, String)>,
    model: Option<Extension<generation::GenerationModel>>,
    headers: HeaderMap,
    Form(form): Form<SubmittedForm>,
) -> Result<Response> {
    let locale = super::locale(&language)?;
    let token = retrieval_evidence::same_origin_token(&headers)?;
    let evidence = editorial::canonical_id(&evidence)?;
    let request_id =
        editorial::canonical_id(&form.request_id).map_err(|_| StatusCode::FORBIDDEN)?;
    authoring::validate_form_key(&form.csrf, &form_key(token, locale, &evidence, &request_id))?;

    let consent = form.consent.as_deref() == Some("yes");
    let question = form.question.trim();
    let model = model.as_ref().map(|Extension(model)| model);
    let (status, problem) = if !consent {
        (StatusCode::FORBIDDEN, GenerationProblem::ConsentRequired)
    } else if validate_question(question).is_err() {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            GenerationProblem::InvalidQuestion,
        )
    } else if model.is_none() {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            GenerationProblem::Unavailable,
        )
    } else {
        let outcome = generation::submit_job(
            &pool,
            token,
            &evidence,
            &request_id,
            question,
            model,
            consent,
        )
        .await?;
        match outcome.status.as_str() {
            "accepted" | "replayed" => {
                return Ok(
                    Redirect::to(&receipt_path(locale.code(), &evidence, &request_id))
                        .into_response(),
                );
            }
            "busy" => (StatusCode::CONFLICT, GenerationProblem::AlreadyQueued),
            "conflict" => (StatusCode::CONFLICT, GenerationProblem::RequestConflict),
            "unavailable" => (
                StatusCode::SERVICE_UNAVAILABLE,
                GenerationProblem::Unavailable,
            ),
            status => return inaccessible(locale, evidence, generation::status_error(status)),
        }
    };
    let retained_question = question
        .chars()
        .filter(|character| *character != '\0')
        .take(512)
        .collect();
    compose(
        &pool,
        token,
        locale,
        evidence,
        model,
        Some((status, problem, retained_question)),
        None,
    )
    .await
}

async fn receipt(
    State(pool): State<PgPool>,
    Path((language, evidence, receipt)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let locale = super::locale(&language)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let evidence = editorial::canonical_id(&evidence)?;
    let receipt = editorial::canonical_id(&receipt)?;
    let outcome = generation::load_job(&pool, token, &evidence, &receipt).await?;
    if outcome.status != "found" {
        return inaccessible(locale, evidence, generation::status_error(&outcome.status));
    }
    let context = match retrieval_evidence::load_context(&pool, token, &evidence).await {
        Ok(context) => context,
        Err(status) => return inaccessible(locale, evidence, status),
    };
    if context.locale != locale.code() {
        return Ok(
            Redirect::to(&receipt_path(&context.locale, &evidence, &receipt)).into_response(),
        );
    }
    let job: Job = outcome.job()?;
    let mut view = job.receipt(&evidence, &receipt)?;
    if matches!(view.state, GenerationState::Answered(_)) {
        view.can_create_lesson = catalog_admin::can_manage(&pool, token).await?;
    }
    Ok(page(locale, evidence, GenerationScreen::Receipt(view)))
}
