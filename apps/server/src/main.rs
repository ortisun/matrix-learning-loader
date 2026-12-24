mod agent_memory;
mod agents;
mod assessment;
mod authoring;
mod blueprint_studio;
mod catalog_admin;
mod connections;
mod conversation;
mod dev_login;
mod diagrams;
mod documents;
mod editorial;
mod error_notebook;
mod essays;
mod exam_access;
mod examination;
mod explanation;
mod generated_diagrams;
mod generated_flashcards;
mod generated_laboratory;
mod generated_lessons;
mod generation;
mod highlights;
mod home;
mod http_telemetry;
mod knowledge_map;
mod labs;
mod learner_dashboard;
mod lesson_assets;
mod lesson_completion;
mod lesson_context;
mod lesson_decks;
mod library;
mod library_generation;
mod mcp_connections;
mod memory;
mod notebook;
mod personal_graph;
mod practical;
mod practical_blueprint_studio;
mod practical_exam_review;
mod practical_examination;
mod question_assets;
mod question_bank;
mod question_studio;
mod readiness;
mod retrieval_evidence;
mod review_techniques;
mod scenario_studio;
mod search;
mod session;
mod speaking;
mod study_plan;
mod study_time;
mod terminal;
mod today;
mod topics;
mod tracks;
mod visual_cards;
mod visual_png;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use learning_web::{Link, Locale, Page};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower_http::services::ServeDir;

fn locale(code: &str) -> Result<Locale, StatusCode> {
    Locale::parse(code).ok_or(StatusCode::NOT_FOUND)
}

fn links(rows: Vec<(String, String)>) -> Vec<Link> {
    rows.into_iter()
        .map(|(id, title)| Link { id, title })
        .collect()
}

async fn page(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<today::Query>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let locale = locale(&code)?;
    let programs = sqlx::query_as(
        "SELECT public_id::text,name FROM catalog.public_program ORDER BY name,program_id",
    )
    .fetch_all(&pool)
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let (can_manage, can_review) = match session_token(&headers) {
        Some(token) => tokio::try_join!(
            catalog_admin::can_manage(&pool, token),
            editorial::can_review(&pool, token)
        )?,
        None => (false, false),
    };
    let programs = links(programs);
    // Signed-in learners get Today, their session for the time they have;
    // visitors and sessions that cannot read it (for example during a strict
    // exam) get the catalog.
    if let Some(token) = session_token(&headers)
        && let Some(mut today) = today::load(&pool, token, locale, query).await
    {
        today.programs = programs;
        today.can_manage = can_manage;
        today.can_review = can_review;
        return Ok(notebook::private(render(
            locale,
            Page::Today(Box::new(today)),
        )));
    }
    Ok(render(
        locale,
        Page::Catalog {
            programs,
            can_manage,
            can_review,
        },
    ))
}

async fn program(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
) -> Result<Response, StatusCode> {
    let locale = locale(&code)?;
    let (program_id, title): (String, String) = sqlx::query_as(
        "SELECT program_id,name FROM catalog.public_program WHERE public_id::text=$1",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let lessons = sqlx::query_as("SELECT edition_id::text,title FROM content.published_lesson WHERE program_id=$1 AND locale=$2 ORDER BY title,edition_id")
        .bind(program_id).bind(locale.code()).fetch_all(&pool).await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(render(
        locale,
        Page::Program {
            title,
            lessons: links(lessons),
        },
    ))
}

/// `?question=` names the lesson question to show, set after an answer so the
/// page opens on its feedback.
#[derive(serde::Deserialize)]
struct LessonQuery {
    question: Option<String>,
}

async fn lesson(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    Query(query): Query<LessonQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let locale = locale(&code)?;
    let (program_id,program_name,title,body,sources,revision): (String,String,String,String,Vec<String>,i32) = sqlx::query_as(
        "SELECT p.public_id::text,p.name,l.title,l.body,l.source_urls,l.revision FROM content.approved_edition l JOIN catalog.public_program p USING (program_id) WHERE l.edition_id::text=$1 AND l.locale=$2")
        .bind(&id).bind(locale.code()).fetch_optional(&pool).await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?.ok_or(StatusCode::NOT_FOUND)?;
    let study = match session_token(&headers) {
        Some(token) => study_time::totals(&pool, token, &id).await,
        None => None,
    };
    let highlights = session_token(&headers).map(highlights::key);
    let mut context = match session_token(&headers) {
        Some(token) => lesson_context::load(&pool, token, &id).await,
        None => Default::default(),
    };
    context.quiz_focus = query
        .question
        .filter(|item| context.quiz.iter().any(|question| &question.item == item));
    Ok(render(
        locale,
        Page::Lesson {
            edition: id,
            program: Link {
                id: program_id,
                title: program_name,
            },
            title,
            body,
            sources,
            revision,
            study,
            highlights,
            context: Box::new(context),
        },
    ))
}

fn render(locale: Locale, page: Page) -> Response {
    let scripts = match &page {
        Page::CreateVisualCard { .. }
        | Page::Lesson { study: Some(_), .. }
        | Page::Lesson {
            highlights: Some(_),
            ..
        } => r#"<script type="module" src="/bootstrap.js"></script>"#.to_owned(),
        Page::ExamSession(session) if session.state == "active" => {
            r#"<script type="module" src="/bootstrap.js"></script>"#.to_owned()
        }
        Page::Speaking(_) => r#"<script type="module" src="/speaking.js"></script>"#.to_owned(),
        Page::Session(_) => r#"<script type="module" src="/session.js"></script>"#.to_owned(),
        Page::SpeakingRecording(_) => String::new(),
        Page::Conversation(_) => {
            r#"<script type="module" src="/conversation.js"></script>"#.to_owned()
        }
        Page::Conversations(_) => String::new(),
        Page::ExamIndex(_)
        | Page::ExamSession(_)
        | Page::ExamAccess { .. }
        | Page::MistakeIndex(_)
        | Page::MistakeDetail(_)
        | Page::MistakeCard(_)
        | Page::LearnerDashboard(_)
        | Page::Topic(_)
        | Page::Tracks(_)
        | Page::QuestionPractice(_)
        | Page::QuestionNotebook(_)
        | Page::EssayList(_)
        | Page::Essay(_)
        | Page::Agents(_)
        | Page::Readiness(_)
        | Page::PersonalGraph(_)
        | Page::ConnectionsGraph(_)
        | Page::Library(_)
        | Page::LibraryGeneration(_)
        | Page::AgentMemory(_)
        | Page::McpConnections(_)
        | Page::GeneratedDiagram(_)
        | Page::GeneratedFlashcard(_)
        | Page::GeneratedLesson(_)
        | Page::StudyPlan(_)
        | Page::StudyCalendar(_)
        | Page::PlannedReviews(_)
        | Page::CreateCard { .. }
        | Page::ReviewQueue { .. }
        | Page::ReviewHistory(_)
        | Page::Highlights(_)
        | Page::Today(_)
        | Page::KnowledgeMap(_)
        | Page::Explanation(_)
        | Page::Notebook(_)
        | Page::CatalogAdmin(_)
        | Page::ContentStudio(_)
        | Page::AuthorCurriculum(_)
        | Page::AuthorLesson(_)
        | Page::PreviewLesson(_)
        | Page::EditorialQueue(_)
        | Page::ReviewEdition(_)
        | Page::CatalogListing(_)
        | Page::QuestionBank(_)
        | Page::QuestionForm(_)
        | Page::QuestionDetail(_)
        | Page::BlueprintStudio(_)
        | Page::PracticalBlueprintStudio(_)
        | Page::ScenarioStudio(_)
        | Page::GeneratedLaboratory(_)
        | Page::LabPolicy(_)
        | Page::QuestionReviewQueue(_) => String::new(),
        Page::PracticalExam(exam)
            if !matches!(exam.state.as_str(), "queued" | "provisioning" | "ready") =>
        {
            String::new()
        }
        _ => {
            let state = serde_json::to_string(&page)
                .expect("page is serializable")
                .replace('<', "\\u003c");
            format!(
                r#"<script type="application/json" id="catalog-data">{state}</script><script type="module" src="/bootstrap.js"></script>"#
            )
        }
    };
    let content = learning_web::render(locale, page);
    Html(format!(r#"<!doctype html><html lang="{}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Matrix Learning Loader</title><link rel="stylesheet" href="/style.css">{scripts}</head><body>{content}</body></html>"#, locale.code())).into_response()
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    let mut tokens = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split(';'))
        .filter_map(|part| part.trim().strip_prefix("__Host-matrix="));
    let token = tokens.next()?;
    (tokens.next().is_none() && token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(token)
}

async fn session(State(pool): State<PgPool>, headers: HeaderMap) -> Response {
    let Some(token) = session_token(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let result =
        sqlx::query_scalar::<_, String>("SELECT tenant_id::text FROM identity.resolve_session($1)")
            .bind(token)
            .fetch_optional(&pool)
            .await;
    match result {
        Ok(Some(tenant)) => {
            ([(header::CACHE_CONTROL, "private, no-store")], tenant).into_response()
        }
        Ok(None) => StatusCode::UNAUTHORIZED.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn notes(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, StatusCode> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let notes = sqlx::query_scalar::<_, String>(
        "SELECT body FROM workspace.note ORDER BY note_id LIMIT 100",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    tx.commit()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(notes)).into_response())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(exam_access::database_options(&std::env::var(
            "DATABASE_URL",
        )?)?)
        .await?;
    let origin = terminal::TerminalOrigin::from_environment()?;
    let lab_routes = Router::new()
        .route(
            "/{locale}/lessons/{id}/labs",
            get(labs::available).post(labs::launch),
        )
        .route("/{locale}/labs/{id}", get(labs::status).post(labs::submit));
    let lab_routes = match std::env::var("LAB_KUBERNETES_BROWSER_ENABLED").as_deref() {
        Ok("true") => lab_routes
            .route(
                "/{locale}/lessons/{id}/labs/kubernetes/{scenario}",
                get(labs::policy_form)
                    .post(labs::submit_policy)
                    .layer(axum::extract::DefaultBodyLimit::max(32 * 1024)),
            )
            .layer(axum::Extension(labs::KubernetesBrowser)),
        Ok("false") | Err(std::env::VarError::NotPresent) => lab_routes,
        _ => return Err("LAB_KUBERNETES_BROWSER_ENABLED must be true or false".into()),
    };
    let router = Router::new()
        .route(
            "/{locale}",
            get(page).layer(axum::middleware::map_response(|response: Response| async {
                notebook::private(response)
            })),
        )
        .route(
            "/{locale}/programs/{id}",
            get(program).layer(axum::middleware::map_response(|response: Response| async {
                notebook::private(response)
            })),
        )
        .route(
            "/{locale}/admin/programs",
            get(catalog_admin::open)
                .post(catalog_admin::create)
                .layer(axum::extract::DefaultBodyLimit::max(8192))
                .layer(axum::middleware::map_response(|response: Response| async {
                    notebook::private(response)
                })),
        )
        .merge(authoring::router())
        .merge(blueprint_studio::router())
        .merge(practical_blueprint_studio::router())
        .merge(scenario_studio::router())
        .merge(generated_laboratory::router())
        .merge(editorial::router())
        .merge(error_notebook::router())
        .merge(examination::router())
        .merge(practical_examination::router())
        .merge(question_studio::router())
        .merge(study_plan::router())
        .merge(personal_graph::router())
        .merge(library::router())
        .merge(library_generation::router())
        .merge(agent_memory::router())
        .merge(mcp_connections::router())
        .merge(study_time::router())
        .merge(highlights::router())
        .merge(lesson_completion::router())
        .merge(lesson_decks::router())
        .merge(documents::router())
        .merge(connections::router())
        .merge(lesson_assets::router())
        .merge(question_assets::router())
        .merge(generated_diagrams::router())
        .merge(tracks::router())
        .merge(topics::router())
        .merge(session::router())
        .merge(knowledge_map::router())
        .merge(explanation::router())
        .merge(question_bank::router())
        .merge(agents::router())
        .merge(speaking::router())
        .merge(conversation::router())
        .merge(essays::router())
        .merge(practical_exam_review::router())
        .merge(generated_flashcards::router())
        .merge(generated_lessons::router())
        .route(
            "/{locale}/dashboard",
            get(learner_dashboard::open).layer(axum::middleware::map_response(
                |response: Response| async { notebook::private(response) },
            )),
        )
        .route(
            "/{locale}/dashboard/export.csv",
            get(learner_dashboard::export),
        )
        .route(
            "/{locale}/readiness",
            get(readiness::open).layer(axum::middleware::map_response(
                |response: Response| async { notebook::private(response) },
            )),
        )
        .route(
            "/{locale}/lessons/{id}",
            get(lesson).layer(axum::middleware::map_response(|response: Response| async {
                notebook::private(response)
            })),
        )
        .route(
            "/{locale}/lessons/{id}/note",
            get(notebook::open).post(notebook::save),
        )
        .route(
            "/{locale}/lessons/{id}/diagrams/{provider}",
            get(diagrams::open)
                .post(diagrams::save)
                .layer(axum::extract::DefaultBodyLimit::max(13 * 1024 * 1024)),
        )
        .route(
            "/{locale}/notebook/drawings/new/{provider}",
            get(diagrams::new_drawing),
        )
        .route(
            "/{locale}/notebook/drawings/{id}",
            get(diagrams::open_drawing)
                .post(diagrams::save_drawing)
                .layer(axum::extract::DefaultBodyLimit::max(13 * 1024 * 1024)),
        )
        .route(
            "/{locale}/notebook/drawings/{id}/native",
            get(diagrams::download_drawing),
        )
        .route(
            "/editor-bridge.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../../integrations/bridge.js"),
                )
            }),
        )
        .route(
            "/{locale}/lessons/{id}/diagrams/{provider}/native",
            get(diagrams::download),
        )
        .route(
            "/{locale}/lessons/{id}/cards/new",
            get(memory::new_card).post(memory::create),
        )
        .route("/{locale}/reviews", get(memory::queue))
        .route(
            "/{locale}/reviews/{id}",
            axum::routing::post(memory::grade).layer(axum::middleware::map_response(
                |response: Response| async { notebook::private(response) },
            )),
        )
        .route("/{locale}/reviews/history", get(memory::history))
        .route(
            "/{locale}/reviews/preferences",
            axum::routing::post(review_techniques::save_preferences),
        )
        .route(
            "/{locale}/reviews/pomodoro",
            axum::routing::post(review_techniques::pomodoro),
        )
        .merge(visual_cards::router())
        .merge(
            lab_routes.layer(axum::middleware::map_response(|response: Response| async {
                notebook::private(response)
            })),
        )
        .route(
            "/{locale}/lessons/{id}/assessments",
            get(assessment::list)
                .post(assessment::start)
                .layer(axum::extract::DefaultBodyLimit::max(4096))
                .layer(axum::middleware::map_response(|response: Response| async {
                    notebook::private(response)
                })),
        )
        .route(
            "/{locale}/lessons/{id}/questions",
            axum::routing::post(assessment::answer_in_lesson)
                .layer(axum::extract::DefaultBodyLimit::max(4096)),
        )
        .route(
            "/{locale}/assessments/{id}",
            get(assessment::open)
                .post(assessment::submit)
                .layer(axum::extract::DefaultBodyLimit::max(4096))
                .layer(axum::middleware::map_response(|response: Response| async {
                    notebook::private(response)
                })),
        )
        .route(
            "/api/search",
            axum::routing::post(search::find)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024)),
        )
        .merge(retrieval_evidence::router())
        .merge(generation::router())
        .route("/api/notes", get(notes));
    let router = if let Some(origin) = origin {
        router
            .route(
                "/api/lab-attempts/{id}/terminal-tickets",
                axum::routing::post(terminal::issue)
                    .layer(axum::extract::DefaultBodyLimit::max(1024)),
            )
            .layer(axum::Extension(origin))
    } else {
        router
    };
    let router = match std::env::var("RETRIEVAL_GRAPH_ENABLED").as_deref() {
        Ok("true") => router.layer(axum::Extension(search::GraphSearch)),
        Ok("false") | Err(std::env::VarError::NotPresent) => router,
        _ => return Err("RETRIEVAL_GRAPH_ENABLED must be true or false".into()),
    };
    let router = if let Some(deployment) =
        semantic_embeddings::Deployment::from_environment(&pool, std::time::Duration::from_secs(5))
            .await?
    {
        router.layer(axum::Extension(search::SemanticSearch::new(deployment)))
    } else {
        router
    };
    let router = if let Some(model) = generation::GenerationModel::from_environment()? {
        router.layer(axum::Extension(model))
    } else {
        router
    };
    let router = router.layer(axum::Extension(
        speaking::SpeechTranscription::from_environment()?,
    ));
    let router = if let Some(model) = conversation::ConversationModel::from_environment()? {
        router.layer(axum::Extension(model))
    } else {
        router
    };
    let router = if let Some(model) = essays::EssayGradingModel::from_environment()? {
        router.layer(axum::Extension(model))
    } else {
        router
    };
    let router =
        if let Some(model) = generated_laboratory::LaboratoryGenerationModel::from_environment()? {
            router.layer(axum::Extension(model))
        } else {
            router
        };
    let router = examination::with_grader(router)
        .await?
        .route_layer(axum::middleware::from_fn_with_state(
            pool.clone(),
            exam_access::enforce,
        ))
        .route_layer(axum::middleware::from_fn(
            library_generation::protect_referrers,
        ))
        // Keep product routes above the examination gate. This surface only
        // serves the redirect, session identity, and public application assets.
        .route("/", get(|| async { Redirect::temporary("/en-US") }))
        .route("/api/session", get(session))
        .merge(
            if dev_login::enabled(
                &std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into()),
            ) {
                dev_login::router()
            } else {
                Router::new()
            },
        )
        .route(
            "/conversation.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/conversation.js"),
                )
            }),
        )
        .route(
            "/session.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/session.js"),
                )
            }),
        )
        .route(
            "/speaking.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/speaking.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../../web/style.css"),
                )
            }),
        )
        .route(
            "/bootstrap.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/bootstrap.js"),
                )
            }),
        )
        .nest_service("/pkg", ServeDir::new("target/site/pkg"))
        .with_state(pool);
    let telemetry = http_telemetry::HttpTelemetry::from_environment()?;
    let router = if let Some(telemetry) = &telemetry {
        router.layer(axum::middleware::from_fn_with_state(
            telemetry.instrument(),
            http_telemetry::measure,
        ))
    } else {
        router
    };
    let address = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Listening on {}", listener.local_addr()?);
    let served = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await;
    if let Some(telemetry) = telemetry {
        telemetry.shutdown().await;
    }
    served?;
    Ok(())
}
