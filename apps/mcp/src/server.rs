use rmcp::{
    RoleServer, ServerHandler, ServiceExt,
    model::{
        CacheScope, ErrorData, Implementation, JsonRpcMessage, ListResourcesResult,
        PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse,
        ReadResourceResult, Resource, ResourceContents, ServerCapabilities, ServerConfig,
        ServerResult,
    },
    service::{QuitReason, RequestContext, RxJsonRpcMessage, TxJsonRpcMessage},
    transport::{Transport, async_rw::AsyncRwTransport, stdio},
};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Transaction};
use std::{future::Future, io, sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::timeout};
use uuid::Uuid;

use crate::{MAX_FRAME_BYTES, canonical_uuid, lesson_edition, lesson_uri};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(3);
const TRANSPORT_FLUSH_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_PAGE_SIZE: usize = 20;
const MAX_TITLE_CHARS: usize = 256;
const MAX_BODY_BYTES: usize = 60 * 1024;
const MAX_SOURCES: usize = 20;
const MAX_SOURCE_BYTES: usize = 2 * 1024;
const FRAME_OVERHEAD_BYTES: usize = 4 * 1024;
const MIME_JSON: &str = "application/json";

#[derive(Clone)]
struct LessonResources {
    pool: PgPool,
    token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListingProjection {
    resources: Vec<ListedLessonProjection>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListedLessonProjection {
    edition_id: String,
    title: String,
    revision: i64,
}

struct ListingPage {
    resources: Vec<ListedLesson>,
    next_cursor: Option<Uuid>,
}

struct ListedLesson {
    edition_id: Uuid,
    title: String,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LessonProjection {
    edition_id: String,
    program_id: String,
    curriculum: String,
    locale: String,
    title: String,
    body: String,
    revision: i64,
    sources: Vec<String>,
}

fn parse_listing(raw: &str) -> Result<ListingPage, ()> {
    let projection = serde_json::from_str::<ListingProjection>(raw).map_err(|_| ())?;
    if projection.resources.len() > MAX_PAGE_SIZE {
        return Err(());
    }

    let mut resources = Vec::with_capacity(projection.resources.len());
    for item in projection.resources {
        let edition_id = canonical_uuid(&item.edition_id).ok_or(())?;
        if item.title.trim().is_empty()
            || item.title.chars().count() > MAX_TITLE_CHARS
            || item.revision <= 0
        {
            return Err(());
        }
        resources.push(ListedLesson {
            edition_id,
            title: item.title,
            revision: item.revision,
        });
    }
    if resources
        .windows(2)
        .any(|pair| pair[0].edition_id >= pair[1].edition_id)
    {
        return Err(());
    }

    let next_cursor = match projection.next_cursor {
        Some(cursor) => Some(canonical_uuid(&cursor).ok_or(())?),
        None => None,
    };
    if next_cursor
        .is_some_and(|cursor| resources.last().map(|item| item.edition_id) != Some(cursor))
    {
        return Err(());
    }

    Ok(ListingPage {
        resources,
        next_cursor,
    })
}

fn project_lesson(raw: &str, requested_edition: Uuid) -> Result<ReadResourceResult, ()> {
    let lesson = serde_json::from_str::<LessonProjection>(raw).map_err(|_| ())?;
    let edition = canonical_uuid(&lesson.edition_id).ok_or(())?;
    canonical_uuid(&lesson.program_id).ok_or(())?;
    if edition != requested_edition
        || lesson.curriculum.trim().is_empty()
        || !matches!(lesson.locale.as_str(), "en-US" | "pt-BR")
        || lesson.title.trim().is_empty()
        || lesson.title.chars().count() > MAX_TITLE_CHARS
        || lesson.body.trim().is_empty()
        || lesson.body.len() > MAX_BODY_BYTES
        || lesson.revision <= 0
        || lesson.sources.is_empty()
        || lesson.sources.len() > MAX_SOURCES
        || lesson.sources.iter().any(|source| {
            source.len() > MAX_SOURCE_BYTES
                || source.trim() != source
                || !source.starts_with("https://")
                || source["https://".len()..].is_empty()
                || source.chars().any(char::is_control)
        })
    {
        return Err(());
    }

    let result = ReadResourceResult::new(vec![
        ResourceContents::text(raw, lesson_uri(edition)).with_mime_type(MIME_JSON),
    ])
    .with_ttl_ms(0)
    .with_cache_scope(CacheScope::Private);
    let encoded = serde_json::to_vec(&result).map_err(|_| ())?;
    if encoded.len() > MAX_FRAME_BYTES.saturating_sub(FRAME_OVERHEAD_BYTES) {
        return Err(());
    }
    Ok(result)
}

impl ServerHandler for LessonResources {
    fn get_info(&self) -> ServerConfig {
        server_config()
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let cursor = request.and_then(|params| params.cursor);
        if cursor
            .as_deref()
            .is_some_and(|value| canonical_uuid(value).is_none())
        {
            return Err(ErrorData::invalid_params("Invalid resource cursor", None));
        }

        let query = sqlx::query_scalar::<_, Option<String>>(
            "SELECT agent_tools.list_mcp_lessons($1,$2::uuid)::text",
        )
        .bind(&self.token)
        .bind(cursor.as_deref())
        .fetch_one(&self.pool);
        let raw = match timeout(DATABASE_TIMEOUT, query).await {
            Ok(Ok(Some(raw))) => raw,
            Ok(Ok(None)) => return Err(resource_unavailable()),
            Ok(Err(_)) | Err(_) => return Err(resources_unavailable()),
        };
        let page = parse_listing(&raw).map_err(|_| resources_unavailable())?;
        let resources = page
            .resources
            .into_iter()
            .map(|lesson| {
                Resource::new(
                    lesson_uri(lesson.edition_id),
                    format!("lesson-{}", lesson.edition_id),
                )
                .with_title(lesson.title)
                .with_description(format!("Approved lesson revision {}", lesson.revision))
                .with_mime_type(MIME_JSON)
            })
            .collect();
        let mut result = ListResourcesResult::with_all_items(resources)
            .with_ttl_ms(0)
            .with_cache_scope(CacheScope::Private);
        result.next_cursor = page.next_cursor.map(|cursor| cursor.to_string());
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let edition = lesson_edition(&request.uri)
            .ok_or_else(|| ErrorData::invalid_params("Invalid lesson resource URI", None))?;
        let query = sqlx::query_scalar::<_, Option<String>>(
            "SELECT agent_tools.read_mcp_lesson($1,$2::uuid)::text",
        )
        .bind(&self.token)
        .bind(edition.to_string())
        .fetch_one(&self.pool);
        let raw = match timeout(DATABASE_TIMEOUT, query).await {
            Ok(Ok(Some(raw))) => raw,
            Ok(Ok(None)) => return Err(resource_unavailable()),
            Ok(Err(_)) | Err(_) => return Err(resource_unavailable()),
        };
        let result = project_lesson(&raw, edition).map_err(|_| resource_unavailable())?;
        Ok(result.into())
    }
}

fn server_config() -> ServerConfig {
    ServerConfig::new(ServerCapabilities::builder().enable_resources().build())
        .with_server_info(Implementation::new("matrix-learning-lessons", "0.1.0"))
        .with_instructions("Read-only access to lessons approved by the active learner grant.")
}

fn resources_unavailable() -> ErrorData {
    ErrorData::internal_error("Resources unavailable", None)
}

fn resource_unavailable() -> ErrorData {
    ErrorData::resource_not_found("Resource unavailable", None)
}

struct DeliveryGuardTransport {
    reader: AsyncRwTransport<RoleServer, tokio::io::Stdin, tokio::io::Sink>,
    writer: Arc<Mutex<AsyncRwTransport<RoleServer, tokio::io::Empty, tokio::io::Stdout>>>,
    pool: PgPool,
    token: String,
}

impl DeliveryGuardTransport {
    fn new(
        reader: AsyncRwTransport<RoleServer, tokio::io::Stdin, tokio::io::Sink>,
        writer: AsyncRwTransport<RoleServer, tokio::io::Empty, tokio::io::Stdout>,
        pool: PgPool,
        token: String,
    ) -> Self {
        Self {
            reader,
            writer: Arc::new(Mutex::new(writer)),
            pool,
            token,
        }
    }
}

impl Transport<RoleServer> for DeliveryGuardTransport {
    type Error = io::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let protected = protected_delivery(&item);
        let writer = self.writer.clone();
        let pool = self.pool.clone();
        let token = self.token.clone();

        async move {
            let mut writer = match timeout(TRANSPORT_FLUSH_TIMEOUT, writer.lock()).await {
                Ok(writer) => writer,
                Err(_) => return Err(timeout_error()),
            };
            let Some((id, editions)) = protected else {
                return bounded_flush(writer.send(item)).await;
            };
            let Ok(editions) = editions else {
                return bounded_flush(writer.send(delivery_denied(id))).await;
            };
            match authorize_delivery(&pool, &token, &editions).await {
                Ok(Some(transaction)) => {
                    guarded_flush_or_exit(writer.send(item), transaction).await
                }
                Ok(None) | Err(()) => bounded_flush(writer.send(delivery_denied(id))).await,
            }
        }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        self.reader.receive().await
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        let reader_result = match timeout(TRANSPORT_FLUSH_TIMEOUT, self.reader.close()).await {
            Ok(result) => result,
            Err(_) => Err(timeout_error()),
        };
        let writer_result = match timeout(TRANSPORT_FLUSH_TIMEOUT, self.writer.lock()).await {
            Ok(mut writer) => match timeout(TRANSPORT_FLUSH_TIMEOUT, writer.close()).await {
                Ok(result) => result,
                Err(_) => Err(timeout_error()),
            },
            Err(_) => Err(timeout_error()),
        };
        reader_result.and(writer_result)
    }
}

fn protected_delivery(
    item: &TxJsonRpcMessage<RoleServer>,
) -> Option<(rmcp::model::RequestId, Result<Vec<String>, ()>)> {
    let JsonRpcMessage::Response(response) = item else {
        return None;
    };
    let editions = match &response.result {
        ServerResult::ListResourcesResult(result) => {
            if result.resources.len() > MAX_PAGE_SIZE {
                Err(())
            } else {
                result
                    .resources
                    .iter()
                    .map(|resource| {
                        if resource.mime_type.as_deref() != Some(MIME_JSON) {
                            return Err(());
                        }
                        lesson_edition(&resource.uri)
                            .map(|edition| edition.to_string())
                            .ok_or(())
                    })
                    .collect()
            }
        }
        ServerResult::ReadResourceResult(result) => {
            if result.contents.len() != 1 {
                Err(())
            } else {
                match &result.contents[0] {
                    ResourceContents::TextResourceContents { uri, mime_type, .. }
                        if mime_type.as_deref() == Some(MIME_JSON) =>
                    {
                        lesson_edition(uri)
                            .map(|edition| vec![edition.to_string()])
                            .ok_or(())
                    }
                    _ => Err(()),
                }
            }
        }
        _ => return None,
    };
    Some((response.id.clone(), editions))
}

fn delivery_denied(id: rmcp::model::RequestId) -> TxJsonRpcMessage<RoleServer> {
    TxJsonRpcMessage::<RoleServer>::error(
        ErrorData::internal_error("Resource unavailable", None),
        Some(id),
    )
}

async fn authorize_delivery(
    pool: &PgPool,
    token: &str,
    editions: &[String],
) -> Result<Option<Transaction<'static, Postgres>>, ()> {
    let pool = pool.clone();
    let token = token.to_owned();
    let editions = editions.to_vec();
    let authorization = timeout(DATABASE_TIMEOUT, async move {
        let mut transaction = pool.begin().await?;
        let allowed = sqlx::query_scalar::<_, bool>(
            "SELECT agent_tools.authorize_mcp_lesson_delivery($1,$2::text[]::uuid[])",
        )
        .bind(token)
        .bind(editions)
        .fetch_one(&mut *transaction)
        .await?;
        Ok::<_, sqlx::Error>((transaction, allowed))
    })
    .await;
    match authorization {
        Ok(Ok((transaction, true))) => Ok(Some(transaction)),
        Ok(Ok((_transaction, false))) => Ok(None),
        Ok(Err(_)) | Err(_) => Err(()),
    }
}

async fn guarded_flush_or_exit<F>(
    send: F,
    transaction: Transaction<'static, Postgres>,
) -> Result<(), io::Error>
where
    F: Future<Output = Result<(), io::Error>>,
{
    match timeout(TRANSPORT_FLUSH_TIMEOUT, send).await {
        Ok(Ok(())) => {
            drop(transaction);
            Ok(())
        }
        Ok(Err(_)) | Err(_) => std::process::exit(1),
    }
}

async fn bounded_flush<F>(send: F) -> Result<(), io::Error>
where
    F: Future<Output = Result<(), io::Error>>,
{
    match timeout(TRANSPORT_FLUSH_TIMEOUT, send).await {
        Ok(result) => result,
        Err(_) => Err(timeout_error()),
    }
}

fn timeout_error() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "MCP transport flush timed out")
}

pub async fn serve(pool: PgPool, token: String) -> Result<(), &'static str> {
    let (reader, writer) = stdio();
    let reader = AsyncRwTransport::<RoleServer, _, _>::new_server(reader, tokio::io::sink())
        .with_max_line_length(MAX_FRAME_BYTES);
    let writer = AsyncRwTransport::<RoleServer, _, _>::new_server(tokio::io::empty(), writer)
        .with_max_line_length(MAX_FRAME_BYTES);
    let transport = DeliveryGuardTransport::new(reader, writer, pool.clone(), token.clone());
    let running = LessonResources { pool, token }
        .serve(transport)
        .await
        .map_err(|_| "MCP protocol initialization failed")?;
    match running.waiting().await {
        Ok(QuitReason::Closed | QuitReason::Cancelled) => Ok(()),
        Ok(_) | Err(_) => Err("MCP server transport failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDITION: &str = "a1234567-0000-4000-a000-000000000001";

    #[test]
    fn listing_projection_preserves_canonical_pagination() {
        let raw = format!(
            r#"{{"resources":[{{"edition_id":"{EDITION}","title":"Pointers","revision":3}}],"next_cursor":"{EDITION}"}}"#
        );

        let page = parse_listing(&raw).unwrap();

        assert_eq!(page.resources.len(), 1);
        assert_eq!(page.resources[0].edition_id.to_string(), EDITION);
        assert_eq!(page.resources[0].title, "Pointers");
        assert_eq!(page.resources[0].revision, 3);
        assert_eq!(page.next_cursor.unwrap().to_string(), EDITION);
    }

    #[test]
    fn listing_projection_rejects_noncanonical_identifiers() {
        let raw = r#"{"resources":[{"edition_id":"A1234567-0000-4000-A000-000000000001","title":"Pointers","revision":3}],"next_cursor":null}"#;

        assert!(parse_listing(raw).is_err());
    }

    #[test]
    fn lesson_projection_is_returned_as_exact_json_text() {
        let raw = format!(
            r#"{{"edition_id":"{EDITION}","program_id":"b1234567-0000-4000-a000-000000000001","curriculum":"2026.1","locale":"en-US","title":"Pointers","body":"Approved lesson","revision":3,"sources":["https://example.test/reference"]}}"#
        );
        let edition = crate::canonical_uuid(EDITION).unwrap();

        let result = project_lesson(&raw, edition).unwrap();

        let rmcp::model::ResourceContents::TextResourceContents {
            uri,
            mime_type,
            text,
            ..
        } = &result.contents[0]
        else {
            panic!("lesson must be text content");
        };
        assert_eq!(uri, &crate::lesson_uri(edition));
        assert_eq!(mime_type.as_deref(), Some("application/json"));
        assert_eq!(text, &raw);
    }

    #[test]
    fn lesson_projection_rejects_cross_resource_or_non_https_content() {
        let other = "c1234567-0000-4000-a000-000000000001";
        let wrong_edition = format!(
            r#"{{"edition_id":"{other}","program_id":"b1234567-0000-4000-a000-000000000001","curriculum":"2026.1","locale":"en-US","title":"Pointers","body":"Approved lesson","revision":3,"sources":["https://example.test/reference"]}}"#
        );
        let non_https = format!(
            r#"{{"edition_id":"{EDITION}","program_id":"b1234567-0000-4000-a000-000000000001","curriculum":"2026.1","locale":"en-US","title":"Pointers","body":"Approved lesson","revision":3,"sources":["http://example.test/reference"]}}"#
        );
        let edition = crate::canonical_uuid(EDITION).unwrap();

        assert!(project_lesson(&wrong_edition, edition).is_err());
        assert!(project_lesson(&non_https, edition).is_err());
    }

    #[test]
    fn server_advertises_only_read_only_resources() {
        let config = server_config();

        assert!(config.capabilities.resources.is_some());
        assert!(config.capabilities.tools.is_none());
        assert!(config.capabilities.prompts.is_none());
        assert!(config.capabilities.completions.is_none());
        assert!(config.capabilities.logging.is_none());
    }

    #[test]
    fn delivery_guard_extracts_only_native_lesson_editions() {
        let edition = crate::canonical_uuid(EDITION).unwrap();
        let resource =
            Resource::new(crate::lesson_uri(edition), "lesson").with_mime_type(MIME_JSON);
        let response = TxJsonRpcMessage::<RoleServer>::response(
            ServerResult::ListResourcesResult(ListResourcesResult::with_all_items(vec![resource])),
            rmcp::model::RequestId::Number(7),
        );

        let (_, editions) = protected_delivery(&response).unwrap();

        assert_eq!(editions.unwrap(), vec![EDITION]);

        let foreign = Resource::new(format!("https://example.test/{EDITION}"), "lesson")
            .with_mime_type(MIME_JSON);
        let malformed = TxJsonRpcMessage::<RoleServer>::response(
            ServerResult::ListResourcesResult(ListResourcesResult::with_all_items(vec![foreign])),
            rmcp::model::RequestId::Number(8),
        );
        assert!(protected_delivery(&malformed).unwrap().1.is_err());
    }
}
