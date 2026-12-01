use super::{catalog_admin, locale, render, session_token};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use catalog_admin::curriculum_scope;
use learning_domain::recall_calibration::{CalibrationInput, summarize};
use learning_web::{
    Page,
    learner_dashboard::{Dashboard, Evidence},
};
use serde::Deserialize;
use sqlx::PgPool;

#[derive(Deserialize)]
pub(super) struct Filters {
    scope: Option<String>,
    days: Option<i32>,
}

#[derive(Deserialize)]
struct EvidencePayload {
    #[serde(flatten)]
    evidence: Evidence,
    recall_calibration_input: Option<CalibrationInput>,
}

fn decode_evidence(payload: &str) -> Result<Evidence, StatusCode> {
    let EvidencePayload {
        mut evidence,
        recall_calibration_input,
    } = serde_json::from_str(payload).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    evidence.recall_calibration = recall_calibration_input
        .map(summarize)
        .transpose()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .unwrap_or_default();
    Ok(evidence)
}

pub(super) async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(filters): Query<Filters>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let days = filters.days.unwrap_or(30);
    if !matches!(days, 7 | 30 | 90) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let selected = curriculum_scope(filters.scope.as_deref())?;
    let payload: Option<String> =
        sqlx::query_scalar("SELECT analytics.learner_evidence($1,$2::uuid,$3,$4)::text")
            .bind(token)
            .bind(selected.map(|(program, _)| program.to_string()))
            .bind(selected.map(|(_, version)| version))
            .bind(days)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let data = decode_evidence(&payload.ok_or(StatusCode::NOT_FOUND)?)?;
    let scope = selected.map(|(program, version)| format!("{program}:{version}"));
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("days", &days.to_string());
    if let Some(scope) = &scope {
        serializer.append_pair("scope", scope);
    }
    let query = format!("?{}", serializer.finish());
    Ok(render(
        lang,
        Page::LearnerDashboard(Box::new(Dashboard {
            scope,
            days,
            query,
            data,
        })),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_preserves_the_exact_imported_version() {
        let scope = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb: Prévia:4 + release ";
        assert_eq!(
            curriculum_scope(Some(scope)).unwrap().unwrap().1,
            " Prévia:4 + release "
        );
        assert_eq!(curriculum_scope(Some("")).unwrap(), None);
        assert_eq!(
            curriculum_scope(Some("invalid:1")),
            Err(StatusCode::UNPROCESSABLE_ENTITY)
        );
    }

    #[test]
    fn dashboard_decodes_calibration_input_without_changing_older_reports() {
        let prior_report = serde_json::json!({
            "scopes": [],
            "practice": {"attempts": 0, "earned": 0, "possible": 0},
            "exam": {"attempts": 0, "earned": 0, "possible": 0},
            "practical": {"attempts": 0, "earned": 0, "possible": 0},
            "recall": {"reviews": 1, "again": 1, "due": 0},
            "recent": [],
            "recurring": []
        });
        let evidence = decode_evidence(&prior_report.to_string()).unwrap();
        assert_eq!(evidence.recall_calibration.total_reviews, 0);
        assert_eq!(evidence.recall.reviews, 1);

        let mut report = prior_report;
        report["recall_calibration_input"] = serde_json::json!({
            "total_reviews": 1,
            "total_cohorts": 1,
            "cohorts": [{
                "scheduler": "fsrs-rs/7.0.0",
                "parameters_sha256": "a".repeat(64),
                "reviews": 1,
                "cards": 1,
                "bands": [{
                    "decile": 9, "reviews": 1, "cards": 1, "recalled": 0,
                    "prediction_sum_ppm": 1_000_000,
                    "prediction_square_sum_ppm2": 1_000_000_000_000_u64,
                    "recalled_prediction_sum_ppm": 0
                }]
            }]
        });
        let evidence = decode_evidence(&report.to_string()).unwrap();
        assert_eq!(evidence.recall_calibration.total_reviews, 1);
        assert_eq!(evidence.recall_calibration.cohorts[0].brier_milli, None);

        report["recall_calibration_input"]["total_reviews"] = serde_json::json!(0);
        assert!(matches!(
            decode_evidence(&report.to_string()),
            Err(StatusCode::SERVICE_UNAVAILABLE)
        ));
    }
}
