use super::{locale, notebook, render, session_token};
use axum::{
    Form,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use learning_web::Page;
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Transaction};
use subtle::ConstantTimeEq;
use url::Url;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Provider {
    Excalidraw,
    DrawIo,
    /// BPMN 2.0 process models (ADR 0031), edited with bpmn-js.
    Bpmn,
}

impl Provider {
    pub(super) fn parse(value: &str) -> Result<Self> {
        match value {
            "excalidraw" => Ok(Self::Excalidraw),
            "drawio" => Ok(Self::DrawIo),
            "bpmn" => Ok(Self::Bpmn),
            _ => Err(StatusCode::NOT_FOUND),
        }
    }
    fn empty(self) -> &'static str {
        match self {
            Self::Excalidraw => {
                r#"{"type":"excalidraw","version":2,"elements":[],"appState":{},"files":{}}"#
            }
            Self::DrawIo => {
                r#"<mxfile><diagram name="Page-1"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/></root></mxGraphModel></diagram></mxfile>"#
            }
            Self::Bpmn => EMPTY_BPMN,
        }
    }
    pub(super) fn editor(self, headers: &HeaderMap, lang: &str) -> Result<String> {
        let key = match self {
            Self::Excalidraw => "EXCALIDRAW_ORIGIN",
            Self::DrawIo => "DRAWIO_ORIGIN",
            Self::Bpmn => "BPMN_ORIGIN",
        };
        let mut url = Url::parse(&std::env::var(key).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let authority = headers
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
            .ok_or(StatusCode::BAD_REQUEST)?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if url
            .host_str()
            .is_none_or(|host| host.eq_ignore_ascii_case(authority.host()))
            || !(url.scheme() == "https" || local && url.scheme() == "http")
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        match self {
            Self::DrawIo => {
                url.query_pairs_mut().extend_pairs([
                    ("embed", "1"),
                    ("proto", "json"),
                    ("spin", "1"),
                    ("libraries", "1"),
                    ("libs", DRAWIO_LIBRARIES),
                    ("noExitBtn", "1"),
                    ("saveAndExit", "0"),
                    ("offline", "1"),
                    ("lang", if lang == "pt-BR" { "pt-br" } else { "en" }),
                ]);
            }
            Self::Excalidraw | Self::Bpmn => {
                url.query_pairs_mut().append_pair("lang", lang);
            }
        }
        Ok(url.into())
    }
    pub(super) fn validate(self, raw: &str) -> bool {
        if raw.is_empty() || raw.len() > MAX_BYTES {
            return false;
        }
        match self {
            Self::Excalidraw => serde_json::from_str::<serde_json::Value>(raw).is_ok_and(|doc| {
                doc["type"] == "excalidraw"
                    && doc["version"] == 2
                    && doc["elements"].is_array()
                    && doc["appState"].is_object()
                    && (doc["files"].is_null() || doc["files"].is_object())
            }),
            Self::DrawIo => valid_xml(raw),
            Self::Bpmn => valid_bpmn(raw),
        }
    }
}

fn xml(raw: &str) -> Option<roxmltree::Document<'_>> {
    roxmltree::Document::parse_with_options(
        raw,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 150_000,
            ..Default::default()
        },
    )
    .ok()
}

fn valid_xml(raw: &str) -> bool {
    use base64::Engine;
    use std::io::Read;
    let Some(doc) = xml(raw) else {
        return false;
    };
    let root = doc.root_element();
    if root.has_tag_name("mxGraphModel") {
        return true;
    }
    if !root.has_tag_name("mxfile") {
        return false;
    }
    let mut pages = 0;
    let mut remaining = MAX_BYTES;
    for page in root.children().filter(|n| n.is_element()) {
        pages += 1;
        if !page.has_tag_name("diagram") || pages > 256 {
            return false;
        }
        if let Some(model) = page.first_element_child() {
            if !model.has_tag_name("mxGraphModel")
                || page.children().filter(|n| n.is_element()).count() != 1
            {
                return false;
            }
            continue;
        }
        // Draw.io compresses URL-encoded XML using raw DEFLATE followed by base64.
        let Ok(bytes) =
            base64::engine::general_purpose::STANDARD.decode(page.text().unwrap_or("").trim())
        else {
            return false;
        };
        let stream = flate2::read::DeflateDecoder::new(bytes.as_slice());
        let mut encoded = Vec::new();
        if stream
            .take(remaining as u64 + 1)
            .read_to_end(&mut encoded)
            .is_err()
            || encoded.len() > remaining
        {
            return false;
        }
        remaining -= encoded.len();
        let Ok(text) = percent_encoding::percent_decode(&encoded).decode_utf8() else {
            return false;
        };
        if !xml(&text).is_some_and(|doc| doc.root_element().has_tag_name("mxGraphModel")) {
            return false;
        }
    }
    pages > 0
}

const BPMN_MODEL: &str = "http://www.omg.org/spec/BPMN/20100524/MODEL";

/// A new process: one start event in an executable-neutral process, with its
/// diagram interchange so every BPMN 2.0 tool can draw it.
const EMPTY_BPMN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" id="Definitions_1" targetNamespace="http://bpmn.io/schema/bpmn">
  <bpmn:process id="Process_1" isExecutable="false">
    <bpmn:startEvent id="StartEvent_1"/>
  </bpmn:process>
  <bpmndi:BPMNDiagram id="BPMNDiagram_1">
    <bpmndi:BPMNPlane id="BPMNPlane_1" bpmnElement="Process_1">
      <bpmndi:BPMNShape id="StartEvent_1_di" bpmnElement="StartEvent_1">
        <dc:Bounds x="180" y="160" width="36" height="36"/>
      </bpmndi:BPMNShape>
    </bpmndi:BPMNPlane>
  </bpmndi:BPMNDiagram>
</bpmn:definitions>
"#;

/// A BPMN 2.0 document: well-formed XML without a DTD whose root is the
/// `definitions` element of the BPMN 2.0 model namespace, holding at least a
/// process or a collaboration.
fn valid_bpmn(raw: &str) -> bool {
    let Some(doc) = xml(raw) else {
        return false;
    };
    let root = doc.root_element();
    root.tag_name().namespace() == Some(BPMN_MODEL)
        && root.tag_name().name() == "definitions"
        && root.children().any(|child| {
            child.tag_name().namespace() == Some(BPMN_MODEL)
                && matches!(child.tag_name().name(), "process" | "collaboration")
        })
}

/// Shape libraries shown in the Draw.io sidebar: the general shapes, flow,
/// UML (sequence and state), entity relationship, BPMN 2.0, C4, Kubernetes,
/// AWS, Azure, Google Cloud, networking, data flow and threat modelling. Draw.io
/// ignores unknown keys, so each one was checked against the pinned image
/// (BPMN is `bpmn2`, the 2025 network shapes `network2`). The learner can add
/// others from "More shapes".
const DRAWIO_LIBRARIES: &str = "general;basic;arrows2;flowchart;uml;er;bpmn2;c4;kubernetes;aws4;azure;gcp2;network2;dfd;threatModeling";

/// Whose drawing a revision belongs to: a lesson's, or a notebook drawing.
#[derive(Clone, Copy)]
enum Owner<'a> {
    Lesson { edition: &'a str, provider: &'a str },
    Drawing { id: &'a str },
}

fn unavailable(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

async fn current(
    tx: &mut Transaction<'_, Postgres>,
    owner: Owner<'_>,
) -> Result<Option<(i32, String)>> {
    match owner {
        Owner::Lesson { edition, provider } => sqlx::query_as(
            "SELECT revision,document FROM workspace.diagram_revision WHERE edition_id=$1::uuid AND provider=$2 ORDER BY revision DESC LIMIT 1",
        )
        .bind(edition)
        .bind(provider),
        Owner::Drawing { id } => sqlx::query_as(
            "SELECT revision,document FROM workspace.drawing_revision WHERE drawing_id=$1::uuid ORDER BY revision DESC LIMIT 1",
        )
        .bind(id),
    }
    .fetch_optional(&mut **tx)
    .await
    .map_err(unavailable)
}

async fn insert(
    tx: &mut Transaction<'_, Postgres>,
    owner: Owner<'_>,
    revision: i32,
    document: &str,
) -> Result<u64> {
    match owner {
        Owner::Lesson { edition, provider } => sqlx::query(
            "INSERT INTO workspace.diagram_revision(edition_id,provider,revision,document) VALUES($1::uuid,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(edition)
        .bind(provider),
        Owner::Drawing { id } => sqlx::query(
            "INSERT INTO workspace.drawing_revision(drawing_id,revision,document) VALUES($1::uuid,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(id),
    }
    .bind(revision)
    .bind(document)
    .execute(&mut **tx)
    .await
    .map(|done| done.rows_affected())
    .map_err(unavailable)
}

enum Recorded {
    /// A new revision was added.
    Saved,
    /// The latest revision already holds this document.
    Unchanged,
    /// Another revision with a different document was saved after `seen`.
    Conflict { latest: i32 },
}

/// The revision rule of every drawing: the document becomes the revision
/// after `seen`, the one the form was opened at. The per-owner composite
/// primary key arbitrates concurrent inserts of the next revision.
async fn record(
    tx: &mut Transaction<'_, Postgres>,
    owner: Owner<'_>,
    seen: i32,
    document: &str,
) -> Result<Recorded> {
    let (head, previous) = current(tx, owner).await?.unwrap_or_default();
    if head > 0 && previous == document {
        return Ok(Recorded::Unchanged);
    }
    if head == seen && insert(tx, owner, head + 1, document).await? == 1 {
        return Ok(Recorded::Saved);
    }
    match current(tx, owner).await? {
        Some((_, saved)) if saved == document => Ok(Recorded::Unchanged),
        Some((latest, _)) => Ok(Recorded::Conflict { latest }),
        None => Err(StatusCode::CONFLICT),
    }
}

/// The posted document: the bridge sends the editor's native text as a JSON
/// string, checked against the provider's format.
fn posted_document(provider: Provider, raw: &str, revision: i32) -> Result<String> {
    let document: String =
        serde_json::from_str(raw).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    if revision < 0 || revision == i32::MAX || !provider.validate(&document) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(document)
}

fn checked(expected: &str, posted: &str) -> Result<()> {
    if bool::from(expected.as_bytes().ct_eq(posted.as_bytes())) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

fn native(provider: Provider, file: &str, document: String) -> Response {
    let extension = match provider {
        Provider::Excalidraw => "excalidraw",
        Provider::DrawIo => "drawio",
        Provider::Bpmn => "bpmn",
    };
    notebook::private(
        (
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename={file}.{extension}"),
                ),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
            ],
            document,
        )
            .into_response(),
    )
}

pub async fn open(
    State(pool): State<PgPool>,
    Path((code, edition, name)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let lang = locale(&code)?;
    let provider = Provider::parse(&name)?;
    let editor = provider.editor(&headers, &code)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    let owner = Owner::Lesson {
        edition: &edition,
        provider: &name,
    };
    let (revision, document) = current(&mut tx, owner)
        .await?
        .unwrap_or_else(|| (0, provider.empty().into()));
    tx.commit().await.map_err(unavailable)?;
    let csrf = notebook::form_key(token, &format!("{edition}/{name}"));
    Ok(notebook::private(render(
        lang,
        Page::Diagram {
            edition,
            title,
            provider: name,
            editor,
            csrf,
            revision,
            document,
            conflict: false,
            drawing: None,
        },
    )))
}

pub async fn download(
    State(pool): State<PgPool>,
    Path((code, edition, name)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let lang = locale(&code)?;
    let provider = Provider::parse(&name)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    notebook::context(&mut tx, &edition, lang).await?;
    let owner = Owner::Lesson {
        edition: &edition,
        provider: &name,
    };
    let (_, document) = current(&mut tx, owner)
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(native(provider, "diagram", document))
}

#[derive(Deserialize)]
pub struct Edit {
    revision: i32,
    csrf: String,
    document: String,
}

pub async fn save(
    State(pool): State<PgPool>,
    Path((code, edition, name)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(edit): Form<Edit>,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let lang = locale(&code)?;
    let provider = Provider::parse(&name)?;
    let editor = provider.editor(&headers, &code)?;
    let csrf = notebook::form_key(token, &format!("{edition}/{name}"));
    checked(&csrf, &edit.csrf)?;
    let document = posted_document(provider, &edit.document, edit.revision)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    let owner = Owner::Lesson {
        edition: &edition,
        provider: &name,
    };
    if let Recorded::Conflict { latest } = record(&mut tx, owner, edit.revision, &document).await? {
        return Ok(notebook::private(
            (
                StatusCode::CONFLICT,
                render(
                    lang,
                    Page::Diagram {
                        edition,
                        title,
                        provider: name,
                        editor,
                        csrf,
                        revision: latest,
                        document,
                        conflict: true,
                        drawing: None,
                    },
                ),
            )
                .into_response(),
        ));
    }
    tx.commit().await.map_err(unavailable)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/lessons/{edition}/diagrams/{name}")).into_response(),
    ))
}

/// The form key of a notebook drawing, bound to the session and the drawing.
fn drawing_key(token: &str, id: &str) -> String {
    notebook::form_key(token, &format!("drawing/{id}"))
}

fn drawing_id(id: &str) -> Result<String> {
    Uuid::parse_str(id)
        .map(|id| id.to_string())
        .map_err(|_| StatusCode::NOT_FOUND)
}

/// A new notebook drawing: the editor opens empty and the first save creates
/// the drawing under a fresh id.
pub async fn new_drawing(
    Path((code, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let lang = locale(&code)?;
    let provider = Provider::parse(&name)?;
    let editor = provider.editor(&headers, &code)?;
    let id = Uuid::new_v4().to_string();
    Ok(notebook::private(render(
        lang,
        Page::Diagram {
            edition: String::new(),
            title: String::new(),
            provider: name,
            editor,
            csrf: drawing_key(token, &id),
            revision: 0,
            document: provider.empty().into(),
            conflict: false,
            drawing: Some(id),
        },
    )))
}

async fn drawing(tx: &mut Transaction<'_, Postgres>, id: &str) -> Result<(String, Option<String>)> {
    sqlx::query_as("SELECT provider,title FROM workspace.drawing WHERE drawing_id=$1::uuid")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(unavailable)?
        .ok_or(StatusCode::NOT_FOUND)
}

pub async fn open_drawing(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let lang = locale(&code)?;
    let id = drawing_id(&id)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let (name, title) = drawing(&mut tx, &id).await?;
    let provider = Provider::parse(&name)?;
    let editor = provider.editor(&headers, &code)?;
    let (revision, document) = current(&mut tx, Owner::Drawing { id: &id })
        .await?
        .unwrap_or_else(|| (0, provider.empty().into()));
    tx.commit().await.map_err(unavailable)?;
    Ok(notebook::private(render(
        lang,
        Page::Diagram {
            edition: String::new(),
            title: title.unwrap_or_default(),
            provider: name,
            editor,
            csrf: drawing_key(token, &id),
            revision,
            document,
            conflict: false,
            drawing: Some(id),
        },
    )))
}

pub async fn download_drawing(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    locale(&code)?;
    let id = drawing_id(&id)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let (name, title) = drawing(&mut tx, &id).await?;
    let provider = Provider::parse(&name)?;
    let (_, document) = current(&mut tx, Owner::Drawing { id: &id })
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(unavailable)?;
    let file =
        learning_domain::notebook::file_stem(title.as_deref().unwrap_or_default(), "drawing");
    Ok(native(provider, &file, document))
}

#[derive(Deserialize)]
pub struct DrawingEdit {
    revision: i32,
    csrf: String,
    document: String,
    provider: String,
    #[serde(default)]
    title: String,
}

pub async fn save_drawing(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(edit): Form<DrawingEdit>,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let lang = locale(&code)?;
    let id = drawing_id(&id)?;
    let csrf = drawing_key(token, &id);
    checked(&csrf, &edit.csrf)?;
    let provider = Provider::parse(&edit.provider)?;
    let editor = provider.editor(&headers, &code)?;
    let document = posted_document(provider, &edit.document, edit.revision)?;
    let title = learning_domain::notebook::parse_title(&edit.title)
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    sqlx::query(
        "INSERT INTO workspace.drawing(drawing_id,provider,title) VALUES($1::uuid,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(&id)
    .bind(&edit.provider)
    .bind(&title)
    .execute(&mut *tx)
    .await
    .map_err(unavailable)?;
    let (stored, saved_title) = drawing(&mut tx, &id).await?;
    if stored != edit.provider {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let touch = match record(
        &mut tx,
        Owner::Drawing { id: &id },
        edit.revision,
        &document,
    )
    .await?
    {
        Recorded::Conflict { latest } => {
            return Ok(notebook::private(
                (
                    StatusCode::CONFLICT,
                    render(
                        lang,
                        Page::Diagram {
                            edition: String::new(),
                            title: title.unwrap_or_default(),
                            provider: edit.provider,
                            editor,
                            csrf,
                            revision: latest,
                            document,
                            conflict: true,
                            drawing: Some(id),
                        },
                    ),
                )
                    .into_response(),
            ));
        }
        Recorded::Saved => true,
        Recorded::Unchanged => saved_title != title,
    };
    // A new revision or a new title moves the drawing up the notebook.
    if touch {
        sqlx::query("UPDATE workspace.drawing SET title=$2 WHERE drawing_id=$1::uuid")
            .bind(&id)
            .bind(&title)
            .execute(&mut *tx)
            .await
            .map_err(unavailable)?;
    }
    tx.commit().await.map_err(unavailable)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/notebook/drawings/{id}")).into_response(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn providers_accept_their_own_native_document() {
        for provider in [Provider::Excalidraw, Provider::DrawIo, Provider::Bpmn] {
            assert!(provider.validate(provider.empty()));
        }
        assert!(!Provider::Bpmn.validate(Provider::DrawIo.empty()));
        assert!(!Provider::DrawIo.validate(Provider::Bpmn.empty()));
        assert!(
            !Provider::Bpmn.validate(
                r#"<definitions xmlns="http://example.com/other"><process id="p"/></definitions>"#
            ),
            "another namespace is not BPMN"
        );
        assert!(
            !Provider::Bpmn
                .validate(r#"<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL"/>"#),
            "definitions without a process or collaboration"
        );
        assert!(Provider::Bpmn.validate(
            r#"<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL"><collaboration id="c"/></definitions>"#
        ));
        assert!(!Provider::Bpmn.validate(
            r#"<!DOCTYPE d [<!ENTITY x 'y'>]><definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL"><process id="&x;"/></definitions>"#
        ));
        assert!(!Provider::DrawIo.validate(Provider::Excalidraw.empty()));
        assert!(!Provider::DrawIo.validate(
            "<!DOCTYPE a [<!ENTITY s 'expanded'>]><mxfile><diagram>&s;</diagram></mxfile>"
        ));
    }

    #[test]
    fn the_drawio_editor_opens_on_its_own_host_with_bpmn_shapes() {
        // The only test that reads DRAWIO_ORIGIN.
        unsafe { std::env::set_var("DRAWIO_ORIGIN", "http://127.0.0.1:3341") };
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "localhost:3330".parse().unwrap());
        let url = Url::parse(&Provider::DrawIo.editor(&headers, "pt-BR").unwrap()).unwrap();
        let libs = url
            .query_pairs()
            .find(|(key, _)| key == "libs")
            .map(|(_, value)| value.into_owned())
            .unwrap();
        for library in [
            "bpmn2",
            "uml",
            "er",
            "c4",
            "kubernetes",
            "aws4",
            "azure",
            "gcp2",
        ] {
            assert!(libs.split(';').any(|key| key == library), "{library}");
        }
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "lang" && value == "pt-br")
        );
        headers.insert(header::HOST, "127.0.0.1:3330".parse().unwrap());
        assert_eq!(
            Provider::DrawIo.editor(&headers, "en-US"),
            Err(StatusCode::SERVICE_UNAVAILABLE),
            "the editor never shares the platform's host"
        );
    }
}
