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

type Result<T> = std::result::Result<T, StatusCode>;
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Provider {
    Excalidraw,
    DrawIo,
}

impl Provider {
    pub(super) fn parse(value: &str) -> Result<Self> {
        match value {
            "excalidraw" => Ok(Self::Excalidraw),
            "drawio" => Ok(Self::DrawIo),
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
        }
    }
    pub(super) fn editor(self, headers: &HeaderMap, lang: &str) -> Result<String> {
        let key = match self {
            Self::Excalidraw => "EXCALIDRAW_ORIGIN",
            Self::DrawIo => "DRAWIO_ORIGIN",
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
                    ("noExitBtn", "1"),
                    ("saveAndExit", "0"),
                    ("offline", "1"),
                    ("lang", if lang == "pt-BR" { "pt-br" } else { "en" }),
                ]);
            }
            Self::Excalidraw => {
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

async fn current(
    tx: &mut Transaction<'_, Postgres>,
    edition: &str,
    provider: &str,
) -> Result<Option<(i32, String)>> {
    sqlx::query_as("SELECT revision,document FROM workspace.diagram_revision WHERE edition_id=$1::uuid AND provider=$2 ORDER BY revision DESC LIMIT 1")
        .bind(edition).bind(provider).fetch_optional(&mut **tx).await.map_err(|_|StatusCode::SERVICE_UNAVAILABLE)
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
    let (revision, document) = current(&mut tx, &edition, &name)
        .await?
        .unwrap_or_else(|| (0, provider.empty().into()));
    tx.commit()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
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
    let (_, document) = current(&mut tx, &edition, &name)
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let attachment = match provider {
        Provider::Excalidraw => "attachment; filename=diagram.excalidraw",
        Provider::DrawIo => "attachment; filename=diagram.drawio",
    };
    Ok(notebook::private(
        (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CONTENT_DISPOSITION, attachment),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            document,
        )
            .into_response(),
    ))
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
    if !bool::from(csrf.as_bytes().ct_eq(edit.csrf.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    let document: String =
        serde_json::from_str(&edit.document).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    if edit.revision < 0 || edit.revision == i32::MAX || !provider.validate(&document) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    // The per-owner composite primary key arbitrates concurrent inserts of the next revision.
    let (head, previous) = current(&mut tx, &edition, &name).await?.unwrap_or_default();
    if head == 0 || previous != document {
        let inserted = if head == edit.revision {
            sqlx::query("INSERT INTO workspace.diagram_revision(edition_id,provider,revision,document) VALUES($1::uuid,$2,$3,$4) ON CONFLICT DO NOTHING")
                .bind(&edition).bind(&name).bind(head+1).bind(&document).execute(&mut *tx).await.map_err(|_|StatusCode::SERVICE_UNAVAILABLE)?.rows_affected()
        } else {
            0
        };
        if inserted == 0 {
            let (latest, saved) = current(&mut tx, &edition, &name)
                .await?
                .ok_or(StatusCode::CONFLICT)?;
            if document != saved {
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
                            },
                        ),
                    )
                        .into_response(),
                ));
            }
        }
    }
    tx.commit()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/lessons/{edition}/diagrams/{name}")).into_response(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn providers_accept_their_own_native_document() {
        for provider in [Provider::Excalidraw, Provider::DrawIo] {
            assert!(provider.validate(provider.empty()));
        }
        assert!(!Provider::DrawIo.validate(Provider::Excalidraw.empty()));
        assert!(!Provider::DrawIo.validate(
            "<!DOCTYPE a [<!ENTITY s 'expanded'>]><mxfile><diagram>&s;</diagram></mxfile>"
        ));
    }
}
