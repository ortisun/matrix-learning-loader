pub(super) use learning_telemetry::HttpTelemetry;

use axum::{
    extract::{MatchedPath, Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
};
use opentelemetry::{KeyValue, metrics::Histogram};
use std::time::Instant;

pub(super) async fn measure(
    State(duration): State<Histogram<u64>>,
    request: Request,
    next: Next,
) -> Response {
    let start = Instant::now();
    let operation = operation_group(
        request
            .extensions()
            .get::<MatchedPath>()
            .map(MatchedPath::as_str),
    );
    let method = method_label(request.method());
    let response = next.run(request).await;
    let elapsed = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
    duration.record(
        elapsed,
        &[
            KeyValue::new("matrix.operation", operation),
            KeyValue::new("http.request.method", method),
            KeyValue::new("matrix.http.status_class", status_class(response.status())),
        ],
    );
    response
}

fn operation_group(route: Option<&str>) -> &'static str {
    let Some(route) = route else {
        return "unmatched";
    };
    if route == "/" {
        return "catalog";
    }
    let mut parts = route.split('/').skip(1);
    match (parts.next(), parts.next()) {
        (Some("{locale}"), None | Some("programs")) => "catalog",
        (Some("{locale}"), Some("lessons")) => match parts.nth(1) {
            Some("assessments") => "assessment",
            Some("labs") => "laboratory",
            Some("note" | "diagrams") => "workspace",
            Some("cards") => "study",
            _ => "lesson",
        },
        (Some("{locale}"), Some("exams")) => "examination",
        (Some("{locale}"), Some("assessments")) => "assessment",
        (Some("{locale}"), Some("labs")) | (Some("api"), Some("lab-attempts")) => "laboratory",
        (Some("{locale}"), Some("library")) | (Some("api"), Some("retrieval" | "search")) => {
            "library"
        }
        (Some("{locale}"), Some("study-plan" | "reviews" | "dashboard" | "readiness")) => "study",
        (Some("{locale}"), Some("mistakes" | "knowledge-map")) | (Some("api"), Some("notes")) => {
            "workspace"
        }
        (Some("{locale}"), Some("admin" | "review")) => "authoring",
        (Some("api"), Some("session")) => "account",
        _ => "other",
    }
}

fn method_label(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::HEAD => "HEAD",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::OPTIONS => "OPTIONS",
        _ => "OTHER",
    }
}

fn status_class(status: StatusCode) -> &'static str {
    match status.as_u16() / 100 {
        1 => "1xx",
        2 => "2xx",
        3 => "3xx",
        4 => "4xx",
        5 => "5xx",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_templates_map_to_fixed_operational_groups() {
        assert_eq!(
            operation_group(Some("/{locale}/lessons/{id}/assessments")),
            "assessment"
        );
        assert_eq!(
            operation_group(Some("/{locale}/assessments/{id}")),
            "assessment"
        );
        assert_eq!(
            operation_group(Some("/{locale}/lessons/{id}/labs")),
            "laboratory"
        );
        assert_eq!(
            operation_group(Some("/{locale}/exams/{attempt}/submit")),
            "examination"
        );
        assert_eq!(
            operation_group(Some("/{locale}/library/evidence/{id}")),
            "library"
        );
        assert_eq!(operation_group(Some("/api/session")), "account");
        assert_eq!(operation_group(None), "unmatched");
        assert_eq!(
            method_label(&Method::from_bytes(b"CUSTOM").unwrap()),
            "OTHER"
        );
        assert_eq!(status_class(StatusCode::SERVICE_UNAVAILABLE), "5xx");
        assert_eq!(status_class(StatusCode::NOT_FOUND), "4xx");
    }
}
