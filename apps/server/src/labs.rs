use super::{error_notebook, locale, notebook, render, session_token};
use axum::{
    Extension, Form,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use learning_domain::practical::practical_assessment;
use learning_web::{LabOption, LabPolicyForm, LabPolicyLink, LabStatus, Locale, Page};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Row, Transaction};
use subtle::ConstantTimeEq;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;
const MAX_POLICY_BYTES: usize = 8 * 1024;

#[derive(Clone)]
pub(super) struct KubernetesBrowser;

fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}
fn token(headers: &HeaderMap) -> Result<&str> {
    session_token(headers).ok_or(StatusCode::UNAUTHORIZED)
}
fn verify(token: &str, scope: &str, value: &str) -> Result<()> {
    if notebook::form_key(token, scope)
        .as_bytes()
        .ct_eq(value.as_bytes())
        .into()
    {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

fn canonical_uuid(value: &str) -> Option<String> {
    Uuid::parse_str(value)
        .ok()
        .filter(|id| !id.is_nil())
        .map(|id| id.to_string())
}

fn policy_scope(code: &str, edition: &str, scenario: &str, request: &str) -> String {
    format!("kubernetes/submit/{code}/{edition}/{scenario}/{request}")
}

fn valid_policy_json(policy: &str) -> bool {
    !policy.is_empty()
        && policy.len() <= MAX_POLICY_BYTES
        && serde_json::from_str::<serde_json::Value>(policy).is_ok_and(|value| value.is_object())
}

fn invalid_policy_code(code: Option<&str>) -> bool {
    matches!(code, Some("22023" | "22P02" | "22P05" | "22003"))
}

struct PolicyContext {
    lesson_title: String,
    title: String,
    instructions: String,
}

async fn authorized_policy(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
    edition: &str,
    scenario: &str,
    lang: Locale,
) -> Result<PolicyContext> {
    let lesson_title = notebook::context(tx, edition, lang).await?;
    let (_, title, instructions): (String, String, String) = sqlx::query_as(
        "SELECT scenario_id::text,title,instructions
           FROM simulation.browser_kubernetes_labs($1,$2::uuid)
          WHERE scenario_id=$3::uuid",
    )
    .bind(token)
    .bind(edition)
    .bind(scenario)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or(StatusCode::NOT_FOUND)?;
    Ok(PolicyContext {
        lesson_title,
        title,
        instructions,
    })
}

fn policy_page(lang: Locale, form: LabPolicyForm) -> Response {
    notebook::private(render(lang, Page::LabPolicy(Box::new(form))))
}

struct InvalidPolicyPage {
    lang: Locale,
    edition: String,
    scenario: String,
    request: String,
    csrf: String,
    policy: String,
}

async fn invalid_policy_page(
    pool: &PgPool,
    token: &str,
    page: InvalidPolicyPage,
) -> Result<Response> {
    let mut tx = notebook::scoped(pool, token).await?;
    let context =
        authorized_policy(&mut tx, token, &page.edition, &page.scenario, page.lang).await?;
    tx.commit().await.map_err(db)?;
    Ok((
        StatusCode::UNPROCESSABLE_ENTITY,
        policy_page(
            page.lang,
            LabPolicyForm {
                edition: page.edition,
                lesson_title: context.lesson_title,
                scenario: page.scenario,
                title: context.title,
                instructions: context.instructions,
                request: page.request,
                csrf: page.csrf,
                policy: page.policy,
                invalid: true,
            },
        ),
    )
        .into_response())
}

pub async fn available(
    State(pool): State<PgPool>,
    browser: Option<Extension<KubernetesBrowser>>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    let labs=sqlx::query("SELECT id::text,gen_random_uuid()::text AS request_id,title,instructions FROM simulation.lesson_lab WHERE edition_id::text=$1 ORDER BY title,id")
        .bind(&edition).fetch_all(&mut *tx).await.map_err(db)?.into_iter().map(|r|{
            let scenario:String=r.get("id");let request:String=r.get("request_id");
            LabOption{csrf:notebook::form_key(token,&format!("launch/{edition}/{scenario}/{request}")),scenario,request,title:r.get("title"),instructions:r.get("instructions")}
        }).collect();
    let kubernetes = if browser.is_some() {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT scenario_id::text,title,instructions
               FROM simulation.browser_kubernetes_labs($1,$2::uuid)
              ORDER BY title,scenario_id",
        )
        .bind(token)
        .bind(&edition)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(scenario, title, _)| LabPolicyLink { scenario, title })
        .collect()
    } else {
        Vec::new()
    };
    let attempts=sqlx::query_as::<_,(String,String)>("SELECT id::text,title FROM simulation.my_attempt WHERE edition_id::text=$1 ORDER BY created_at DESC LIMIT 20")
        .bind(&edition).fetch_all(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(notebook::private(render(
        lang,
        Page::LabList {
            edition,
            title,
            labs,
            kubernetes,
            attempts: super::links(attempts),
        },
    )))
}
#[derive(Deserialize)]
pub struct Launch {
    scenario: String,
    request: String,
    csrf: String,
}
pub async fn launch(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Launch>,
) -> Result<Response> {
    locale(&code)?;
    let tok = token(&headers)?;
    verify(
        tok,
        &format!("launch/{edition}/{}/{}", form.scenario, form.request),
        &form.csrf,
    )?;
    let mut tx = notebook::scoped(&pool, tok).await?;
    let id: Option<String> =
        sqlx::query_scalar("SELECT simulation.request_lab($1::uuid,$2::uuid,$3::uuid)::text")
            .bind(form.request)
            .bind(edition)
            .bind(form.scenario)
            .fetch_one(&mut *tx)
            .await
            .map_err(
                |e| match e.as_database_error().and_then(|e| e.code()).as_deref() {
                    Some("P0001") => StatusCode::TOO_MANY_REQUESTS,
                    Some("23505") => StatusCode::CONFLICT,
                    Some("42501") => StatusCode::FORBIDDEN,
                    _ => db(e),
                },
            )?;
    let id = id.ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(db)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/labs/{id}")).into_response(),
    ))
}

pub async fn policy_form(
    State(pool): State<PgPool>,
    browser: Option<Extension<KubernetesBrowser>>,
    Path((code, edition, scenario)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let _ = browser.ok_or(StatusCode::NOT_FOUND)?;
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let edition = canonical_uuid(&edition).ok_or(StatusCode::NOT_FOUND)?;
    let scenario = canonical_uuid(&scenario).ok_or(StatusCode::NOT_FOUND)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let context = authorized_policy(&mut tx, token, &edition, &scenario, lang).await?;
    let request: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
    let request = canonical_uuid(&request).ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    tx.commit().await.map_err(db)?;
    let csrf = notebook::form_key(token, &policy_scope(&code, &edition, &scenario, &request));
    Ok(policy_page(
        lang,
        LabPolicyForm {
            edition,
            lesson_title: context.lesson_title,
            scenario,
            title: context.title,
            instructions: context.instructions,
            request,
            csrf,
            policy: String::new(),
            invalid: false,
        },
    ))
}

#[derive(Deserialize)]
pub struct PolicySubmission {
    request: String,
    csrf: String,
    policy: String,
}

pub async fn submit_policy(
    State(pool): State<PgPool>,
    browser: Option<Extension<KubernetesBrowser>>,
    Path((code, edition, scenario)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(form): Form<PolicySubmission>,
) -> Result<Response> {
    let _ = browser.ok_or(StatusCode::NOT_FOUND)?;
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let edition = canonical_uuid(&edition).ok_or(StatusCode::NOT_FOUND)?;
    let scenario = canonical_uuid(&scenario).ok_or(StatusCode::NOT_FOUND)?;
    let request = canonical_uuid(&form.request).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let csrf = notebook::form_key(token, &policy_scope(&code, &edition, &scenario, &request));
    verify(
        token,
        &policy_scope(&code, &edition, &scenario, &request),
        &form.csrf,
    )?;

    // Establish the private route scope before inspecting learner content.
    // The read transaction is released before admission takes its own locks;
    // the write procedure still authoritatively rechecks the same scope.
    let mut authorization = notebook::scoped(&pool, token).await?;
    let _ = authorized_policy(&mut authorization, token, &edition, &scenario, lang).await?;
    authorization.commit().await.map_err(db)?;

    if form.policy.len() > MAX_POLICY_BYTES {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }

    if !valid_policy_json(&form.policy) {
        return invalid_policy_page(
            &pool,
            token,
            InvalidPolicyPage {
                lang,
                edition,
                scenario,
                request,
                csrf,
                policy: form.policy,
            },
        )
        .await;
    }

    // The procedure owns session resolution, authorization and mutation order.
    // Calling it directly avoids taking a session-row lock in an outer web
    // transaction before the mutation's own locks.
    let submitted: std::result::Result<Option<String>, sqlx::Error> = sqlx::query_scalar(
        "SELECT simulation.submit_browser_kubernetes_lab(
                    $1,$2::uuid,$3::uuid,$4::uuid,$5::text::jsonb
                )::text",
    )
    .bind(token)
    .bind(&request)
    .bind(&edition)
    .bind(&scenario)
    .bind(&form.policy)
    .fetch_one(&pool)
    .await;

    let id = match submitted {
        Ok(Some(id)) => canonical_uuid(&id).ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
        Ok(None) => return Err(StatusCode::NOT_FOUND),
        Err(error)
            if invalid_policy_code(error.as_database_error().and_then(|e| e.code()).as_deref()) =>
        {
            return invalid_policy_page(
                &pool,
                token,
                InvalidPolicyPage {
                    lang,
                    edition,
                    scenario,
                    request,
                    csrf,
                    policy: form.policy,
                },
            )
            .await;
        }
        Err(error) => {
            return Err(
                match error.as_database_error().and_then(|e| e.code()).as_deref() {
                    Some("23505") => StatusCode::CONFLICT,
                    Some("P0001") => StatusCode::TOO_MANY_REQUESTS,
                    _ => db(error),
                },
            );
        }
    };
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/labs/{id}")).into_response(),
    ))
}

pub async fn status(
    State(pool): State<PgPool>,
    terminal: Option<Extension<super::terminal::TerminalOrigin>>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let tok = token(&headers)?;
    let mut tx = notebook::scoped(&pool, tok).await?;
    let row=sqlx::query("SELECT edition_id::text,(SELECT e.locale FROM content.approved_edition e WHERE e.edition_id=a.edition_id) AS edition_locale,title,instructions,state,to_char(expires_at AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI:SS') AS expires,
      result->>'score' AS score,result->>'maximum' AS maximum,(result->'criteria')::text AS criteria,
      result::text AS original_result, EXISTS(
          SELECT FROM simulation.my_practical_evidence evidence WHERE evidence.attempt_id=a.id
      ) AS has_practical_evidence
      FROM simulation.my_attempt a WHERE id::text=$1").bind(&id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(StatusCode::NOT_FOUND)?;
    let study = if row.get::<&str, _>("state") == "completed" {
        super::practical::record(&mut tx, &id, &code).await?
    } else {
        None
    };
    let reviewable_mistake = row.get::<&str, _>("state") == "completed"
        && row.get::<bool, _>("has_practical_evidence")
        && row
            .get::<Option<&str>, _>("original_result")
            .and_then(|result| practical_assessment(result).ok())
            .is_some_and(|result| !result.unmet.is_empty());
    tx.commit().await.map_err(db)?;
    let data = LabStatus {
        study,
        id: id.clone(),
        edition_locale: row.get("edition_locale"),
        edition: row.get("edition_id"),
        title: row.get("title"),
        state: row.get("state"),
        instructions: row.get("instructions"),
        expires: row.get("expires"),
        score: row.get("score"),
        maximum: row.get("maximum"),
        criteria: row
            .get::<Option<String>, _>("criteria")
            .map(|encoded| serde_json::from_str(&encoded))
            .transpose()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .unwrap_or_default(),
        csrf: notebook::form_key(tok, &format!("submit/{id}")),
        terminal_csrf: terminal
            .filter(|settings| settings.browser_enabled() && row.get::<&str, _>("state") == "ready")
            .map(|_| super::terminal::csrf(tok, &id)),
        mistake_csrf: reviewable_mistake.then(|| error_notebook::capture_csrf(tok, "lab", &id, 1)),
    };
    Ok(notebook::private(render(
        lang,
        Page::LabAttempt(Box::new(data)),
    )))
}
#[derive(Deserialize)]
pub struct Submit {
    csrf: String,
}
pub async fn submit(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Submit>,
) -> Result<Response> {
    locale(&code)?;
    let tok = token(&headers)?;
    verify(tok, &format!("submit/{id}"), &form.csrf)?;
    if Uuid::parse_str(&id).is_err() {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut tx = notebook::scoped(&pool, tok).await?;
    let accepted: bool = sqlx::query_scalar("SELECT simulation.submit_lab($1::uuid)")
        .bind(&id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
    if !accepted {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(db)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/labs/{id}")).into_response(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_scope_uses_only_canonical_route_and_request_ids() {
        let edition = canonical_uuid("550E8400-E29B-41D4-A716-446655440000").unwrap();
        let scenario = canonical_uuid("550e8400-e29b-81d4-a716-446655440001").unwrap();
        let request = canonical_uuid("550e8400-e29b-41d4-a716-446655440002").unwrap();

        assert_eq!(
            policy_scope("en-US", &edition, &scenario, &request),
            "kubernetes/submit/en-US/550e8400-e29b-41d4-a716-446655440000/550e8400-e29b-81d4-a716-446655440001/550e8400-e29b-41d4-a716-446655440002"
        );
        assert!(canonical_uuid("not-a-uuid").is_none());
        assert!(canonical_uuid("00000000-0000-0000-0000-000000000000").is_none());
    }

    #[test]
    fn policy_json_is_bounded_and_must_be_an_object() {
        let maximum = format!(r#"{{"value":"{}"}}"#, "x".repeat(MAX_POLICY_BYTES - 12));
        assert_eq!(maximum.len(), MAX_POLICY_BYTES);
        assert!(valid_policy_json(r#"{"rules":[]}"#));
        assert!(valid_policy_json(&maximum));
        assert!(!valid_policy_json("not-json"));
        assert!(!valid_policy_json("[]"));
        assert!(!valid_policy_json(&format!(
            r#"{{"rules":[],"padding":"{}"}}"#,
            "x".repeat(8192)
        )));
    }

    #[test]
    fn jsonb_and_policy_validation_codes_are_redisplayed_as_invalid() {
        for code in ["22023", "22P02", "22P05", "22003"] {
            assert!(invalid_policy_code(Some(code)));
        }
        assert!(!invalid_policy_code(Some("23505")));
        assert!(!invalid_policy_code(None));
    }
}
