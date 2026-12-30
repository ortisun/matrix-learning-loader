use axum::{
    extract::Request,
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use learning_web::{Locale, Page};

use super::{notebook, render};

/// Handlers report a failure with a status and no body. A person who opens a
/// page gets an explanation and a way to try again; other clients keep the
/// bare status.
pub(super) async fn explain(request: Request, next: Next) -> Response {
    let destination = opens_page(&request)
        .then(|| destination(request.uri()))
        .flatten();
    let response = next.run(request).await;
    let Some((locale, address)) = destination else {
        return response;
    };
    explained(response, locale, address)
}

fn explained(response: Response, locale: Locale, address: String) -> Response {
    let status = response.status();
    let missing = matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND);
    if !(missing || status.is_server_error())
        || response.headers().contains_key(header::CONTENT_TYPE)
    {
        return response;
    }
    let page = render(locale, Page::Unavailable { address, missing });
    notebook::private((status, page).into_response())
}

/// Whether a browser asks for a document, rather than a script for data.
pub(super) fn opens_page(request: &Request) -> bool {
    request.method() == Method::GET
        && request
            .headers()
            .get(header::ACCEPT)
            .and_then(|accept| accept.to_str().ok())
            .is_some_and(|accept| accept.contains("text/html"))
}

/// The language of an address and the rest of it, query included.
fn destination(uri: &axum::http::Uri) -> Option<(Locale, String)> {
    let address = uri.path_and_query()?.as_str().strip_prefix('/')?;
    let end = address.find(['/', '?']).unwrap_or(address.len());
    Some((Locale::parse(&address[..end])?, address[end..].to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn request(method: Method, accept: Option<&str>) -> Request {
        let mut request = axum::http::Request::builder().method(method).uri("/pt-BR");
        if let Some(accept) = accept {
            request = request.header(header::ACCEPT, accept);
        }
        request.body(Body::empty()).unwrap()
    }

    #[test]
    fn recognizes_only_visits_to_pages() {
        let page = Some("text/html,application/xhtml+xml,*/*;q=0.8");
        assert!(opens_page(&request(Method::GET, page)));
        assert!(!opens_page(&request(Method::POST, page)));
        assert!(!opens_page(&request(Method::GET, Some("application/json"))));
        assert!(!opens_page(&request(Method::GET, None)));
    }

    #[test]
    fn explains_only_a_failure_without_a_body() {
        let explained = |response: Response| {
            let response = explained(response, Locale::Portuguese, "/exams".into());
            let page = response.headers().contains_key(header::CONTENT_TYPE);
            (response.status().as_u16(), page)
        };
        let status = |status: StatusCode| status.into_response();
        assert_eq!(explained(status(StatusCode::GATEWAY_TIMEOUT)), (504, true));
        assert_eq!(explained(status(StatusCode::NOT_FOUND)), (404, true));
        assert_eq!(explained(status(StatusCode::CONFLICT)), (409, false));
        assert_eq!(explained(status(StatusCode::OK)), (200, false));
    }

    #[test]
    fn keeps_the_address_the_reader_asked_for() {
        let of = |uri: &str| {
            destination(&uri.parse().unwrap()).map(|(locale, address)| (locale.code(), address))
        };
        assert_eq!(
            of("/pt-BR/session?run=1&plan=b"),
            Some(("pt-BR", "/session?run=1&plan=b".to_owned()))
        );
        assert_eq!(of("/en-US?day=2"), Some(("en-US", "?day=2".to_owned())));
        assert_eq!(of("/en-US"), Some(("en-US", String::new())));
        assert_eq!(of("/api/session"), None);
    }
}
