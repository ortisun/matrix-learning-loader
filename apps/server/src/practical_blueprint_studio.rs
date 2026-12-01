use super::{authoring, catalog_admin, editorial, locale, render, session_token};
use axum::{
    Router,
    extract::{DefaultBodyLimit, Path, Query, RawForm, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    catalog_admin::ProgramRow,
    practical_blueprint_studio::{
        CLOSED_BOOK_PROFILE, Candidate, Draft, Notice, Row as PracticalRow, Screen, TIMED_PROFILE,
    },
};
use serde::Deserialize;
use sqlx::{PgPool, Row as SqlxRow, postgres::PgRow};
use std::collections::{HashMap, HashSet};
use uuid::{Builder, Uuid};

type Result<T> = std::result::Result<T, StatusCode>;

const MAX_BODY_BYTES: usize = 32 * 1024;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/{locale}/admin/programs/{program}/practical-exams",
            get(index),
        )
        .route(
            "/{locale}/admin/programs/{program}/practical-exams/new",
            get(open_create).post(create),
        )
        .route(
            "/{locale}/admin/programs/{program}/practical-exams/{blueprint}",
            get(detail),
        )
        .route(
            "/{locale}/admin/programs/{program}/practical-exams/{blueprint}/availability",
            post(set_availability),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(axum::middleware::map_response(|response: Response| async {
            super::notebook::private(response)
        }))
}

fn base_path(lang: Locale, program: &str) -> String {
    format!("/{}/admin/programs/{program}/practical-exams", lang.code())
}

fn new_request() -> Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Builder::from_random_bytes(random).into_uuid().to_string())
}

fn create_key(token: &str, program: &str, request: &str) -> String {
    authoring::form_key(token, "practical-blueprint-create", program, request)
}

fn availability_key(
    token: &str,
    program: &str,
    blueprint: &str,
    version: i64,
    request: &str,
    available: bool,
) -> String {
    authoring::form_key(
        token,
        "practical-blueprint-availability",
        program,
        &format!("{blueprint}/{version}/{request}/{available}"),
    )
}

fn practical_row(row: &PgRow) -> PracticalRow {
    PracticalRow {
        id: row.get("blueprint_id"),
        curriculum: row.get("curriculum_version"),
        language: row.get("language"),
        title: row.get("title"),
        duration_seconds: row.get("duration_seconds"),
        edition_id: row.get("edition_id"),
        edition_title: row.get("edition_title"),
        edition_revision: row.get("edition_revision"),
        objective_id: row.get("objective_id"),
        scenario_id: row.get("scenario_id"),
        scenario_title: row.get("scenario_title"),
        scenario_fingerprint: row.get("scenario_fingerprint"),
        available: row.get("available"),
        ever_released: row.get("ever_released"),
        visibility_version: row.get("visibility_version"),
        eligible: row.get("eligible"),
        last_rationale: row.get("last_rationale"),
        access_profile: row.get("access_profile"),
    }
}

fn candidate(row: &PgRow) -> Candidate {
    Candidate {
        edition_id: row.get("edition_id"),
        edition_title: row.get("edition_title"),
        edition_revision: row.get("edition_revision"),
        objective_id: row.get("objective_id"),
        scenario_id: row.get("scenario_id"),
        scenario_title: row.get("scenario_title"),
        scenario_fingerprint: row.get("scenario_fingerprint"),
        ttl_seconds: row.get("ttl_seconds"),
    }
}

async fn curricula(pool: &PgPool, token: &str, program: &str) -> Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT version FROM curriculum.author_curricula($1,$2::uuid) ORDER BY version COLLATE \"C\"",
    )
    .bind(token)
    .bind(program)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)
}

async fn exact_curriculum(pool: &PgPool, token: &str, program: &str, selected: &str) -> Result<()> {
    if selected.is_empty() || selected.len() > 4096 || selected.contains('\0') {
        return Err(StatusCode::NOT_FOUND);
    }
    curricula(pool, token, program)
        .await?
        .iter()
        .any(|version| version == selected)
        .then_some(())
        .ok_or(StatusCode::NOT_FOUND)
}

async fn rows(pool: &PgPool, token: &str, program: &str) -> Result<Vec<PracticalRow>> {
    let rows = sqlx::query(
        "SELECT blueprint_id::text AS blueprint_id,curriculum_version,language,title,
                duration_seconds,edition_id::text AS edition_id,edition_title,edition_revision,
                objective_id,scenario_id::text AS scenario_id,scenario_title,scenario_fingerprint,
                available,ever_released,visibility_version,eligible,last_rationale,access_profile
         FROM examination.author_practical_blueprints_with_profile($1,$2::uuid)",
    )
    .bind(token)
    .bind(program)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    Ok(rows.iter().map(practical_row).collect())
}

async fn candidates(
    pool: &PgPool,
    token: &str,
    program: &str,
    curriculum: &str,
    language: &str,
) -> Result<Vec<Candidate>> {
    let rows = sqlx::query(
        "SELECT edition_id::text AS edition_id,edition_title,edition_revision,objective_id,
                scenario_id::text AS scenario_id,scenario_title,scenario_fingerprint,ttl_seconds
         FROM examination.author_practical_blueprint_candidates($1,$2::uuid,$3,$4)",
    )
    .bind(token)
    .bind(program)
    .bind(curriculum)
    .bind(language)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    Ok(rows.iter().map(candidate).collect())
}

async fn exact_blueprint(
    pool: &PgPool,
    token: &str,
    program: &str,
    blueprint: &str,
) -> Result<PracticalRow> {
    let row = sqlx::query(
        "SELECT blueprint_id::text AS blueprint_id,curriculum_version,language,title,
                duration_seconds,edition_id::text AS edition_id,edition_title,edition_revision,
                objective_id,scenario_id::text AS scenario_id,scenario_title,scenario_fingerprint,
                available,ever_released,visibility_version,eligible,last_rationale,access_profile
         FROM examination.author_practical_blueprint_with_profile($1,$2::uuid,$3::uuid)",
    )
    .bind(token)
    .bind(program)
    .bind(blueprint)
    .fetch_optional(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    Ok(practical_row(&row))
}

async fn index(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let (curricula, rows) = tokio::try_join!(
        curricula(&pool, token, &program.public_id),
        rows(&pool, token, &program.public_id),
    )?;
    Ok(render(
        lang,
        Page::PracticalBlueprintStudio(Box::new(Screen::Index {
            program,
            curricula,
            rows,
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    curriculum: String,
    language: String,
}

fn selection_query(curriculum: &str, language: &str) -> String {
    format!(
        "?curriculum={}&language={}",
        authoring::encode_query(curriculum),
        authoring::encode_query(language)
    )
}

async fn open_create(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    Query(selection): Query<Selection>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let language = Locale::parse(&selection.language).ok_or(StatusCode::NOT_FOUND)?;
    exact_curriculum(&pool, token, &program.public_id, &selection.curriculum).await?;
    let options = candidates(
        &pool,
        token,
        &program.public_id,
        &selection.curriculum,
        language.code(),
    )
    .await?;
    let request = new_request()?;
    let draft = Draft {
        curriculum: selection.curriculum.clone(),
        language: language.code().to_owned(),
        title: String::new(),
        duration_seconds: "3600".to_owned(),
        access_profile: TIMED_PROFILE.to_owned(),
        task: String::new(),
        request: request.clone(),
        csrf: create_key(token, &program.public_id, &request),
        query: selection_query(&selection.curriculum, language.code()),
    };
    Ok(render(
        lang,
        Page::PracticalBlueprintStudio(Box::new(Screen::Create {
            program,
            draft,
            options,
            notice: None,
        })),
    ))
}

#[derive(Debug)]
struct CreateInput {
    curriculum: String,
    language: String,
    title: String,
    duration_seconds: String,
    access_profile: String,
    task: String,
    request: String,
    csrf: String,
    structurally_valid: bool,
}

fn exact_fields(body: &[u8], required: &[&str]) -> (HashMap<String, String>, bool) {
    let allowed: HashSet<&str> = required.iter().copied().collect();
    let mut values = HashMap::new();
    let mut structurally_valid = true;
    for (name, value) in url::form_urlencoded::parse(body) {
        let name = name.into_owned();
        let mut value = value.into_owned();
        if !allowed.contains(name.as_str()) || values.contains_key(&name) || value.contains('\0') {
            structurally_valid = false;
        }
        value.retain(|character| character != '\0');
        values.entry(name).or_insert(value);
    }
    if required.iter().any(|name| !values.contains_key(*name)) {
        structurally_valid = false;
    }
    (values, structurally_valid)
}

fn parse_create_form(body: &[u8]) -> CreateInput {
    let (mut values, structurally_valid) = exact_fields(
        body,
        &[
            "curriculum",
            "language",
            "title",
            "duration_seconds",
            "access_profile",
            "task",
            "request",
            "csrf",
        ],
    );
    let mut take = |name: &str| values.remove(name).unwrap_or_default();
    CreateInput {
        curriculum: take("curriculum"),
        language: take("language"),
        title: take("title"),
        duration_seconds: take("duration_seconds"),
        access_profile: take("access_profile"),
        task: take("task"),
        request: take("request"),
        csrf: take("csrf"),
        structurally_valid,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct TaskSelection {
    edition: String,
    scenario: String,
    fingerprint: String,
}

fn canonical_id(value: &str) -> Option<String> {
    Uuid::parse_str(value)
        .ok()
        .map(|id| id.to_string())
        .filter(|canonical| canonical == value)
}

fn parse_task(value: &str) -> Option<TaskSelection> {
    let mut parts = value.split('/');
    let edition = canonical_id(parts.next()?)?;
    let scenario = canonical_id(parts.next()?)?;
    let fingerprint = parts.next()?;
    if parts.next().is_some()
        || fingerprint.len() != 64
        || !fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    Some(TaskSelection {
        edition,
        scenario,
        fingerprint: fingerprint.to_owned(),
    })
}

fn valid_title(title: &str) -> bool {
    !title.trim().is_empty()
        && title.trim().chars().count() <= 512
        && !title.chars().any(char::is_control)
}

fn parse_duration(value: &str) -> Option<i32> {
    value
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|seconds| (5..=7_200).contains(seconds))
}

fn parse_access_profile(value: &str) -> Option<&'static str> {
    [TIMED_PROFILE, CLOSED_BOOK_PROFILE]
        .into_iter()
        .find(|profile| *profile == value)
}

fn parse_available(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn create_draft(
    input: &CreateInput,
    request: String,
    csrf: String,
    curriculum: &str,
    language: &str,
) -> Draft {
    Draft {
        curriculum: curriculum.to_owned(),
        language: language.to_owned(),
        title: input.title.trim().to_owned(),
        duration_seconds: input.duration_seconds.trim().to_owned(),
        access_profile: parse_access_profile(&input.access_profile)
            .unwrap_or(TIMED_PROFILE)
            .to_owned(),
        task: parse_task(&input.task).map_or_else(String::new, |task| {
            format!("{}/{}/{}", task.edition, task.scenario, task.fingerprint)
        }),
        request,
        csrf,
        query: selection_query(curriculum, language),
    }
}

async fn create(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    RawForm(body): RawForm,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let input = parse_create_form(&body);
    let request = canonical_id(&input.request).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    authoring::validate_form_key(
        &input.csrf,
        &create_key(token, &program.public_id, &request),
    )?;

    let curriculum = input.curriculum.trim();
    let language = input.language.trim();
    let parsed_language = Locale::parse(language);
    let duration = parse_duration(&input.duration_seconds);
    let task = parse_task(&input.task);
    let profile = parse_access_profile(&input.access_profile);
    let locally_valid = input.structurally_valid
        && profile.is_some()
        && !curriculum.is_empty()
        && curriculum.len() <= 4096
        && !curriculum.chars().any(char::is_control)
        && parsed_language.is_some()
        && valid_title(&input.title)
        && duration.is_some()
        && task.is_some();

    let status = if locally_valid {
        let task = task.as_ref().expect("validated task");
        sqlx::query_scalar::<_, String>(
            "SELECT examination.author_create_practical_blueprint_with_profile(
                $1,$2::uuid,$3::uuid,$4,$5,$6::uuid,$7::uuid,$8,$9,$10::integer,$11)",
        )
        .bind(token)
        .bind(&program.public_id)
        .bind(&request)
        .bind(curriculum)
        .bind(parsed_language.expect("validated language").code())
        .bind(&task.edition)
        .bind(&task.scenario)
        .bind(&task.fingerprint)
        .bind(input.title.trim())
        .bind(duration.expect("validated duration"))
        .bind(profile.expect("validated access profile"))
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };

    if matches!(status.as_str(), "created" | "replayed") {
        return Ok(Redirect::to(&format!(
            "{}/{}?saved=created",
            base_path(lang, &program.public_id),
            request
        ))
        .into_response());
    }
    let (http_status, notice) = create_error(&status)?;
    let language = parsed_language
        .map(|language| language.code().to_owned())
        .unwrap_or_else(|| language.to_owned());
    // Candidate membership is deliberately queried only after the authoritative write
    // outcome. An exact replay must remain valid after its candidate TTL has expired.
    let options = if !curriculum.is_empty() && Locale::parse(&language).is_some() {
        candidates(&pool, token, &program.public_id, curriculum, &language).await?
    } else {
        Vec::new()
    };
    let next_request = if status == "conflict" {
        new_request()?
    } else {
        request
    };
    let csrf = create_key(token, &program.public_id, &next_request);
    let draft = create_draft(&input, next_request, csrf, curriculum, &language);
    Ok((
        http_status,
        render(
            lang,
            Page::PracticalBlueprintStudio(Box::new(Screen::Create {
                program,
                draft,
                options,
                notice: Some(notice),
            })),
        ),
    )
        .into_response())
}

fn create_error(status: &str) -> Result<(StatusCode, Notice)> {
    match status {
        "conflict" => Ok((StatusCode::CONFLICT, Notice::Conflict)),
        "invalid" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::Invalid)),
        "needs_approval" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::NeedsApproval)),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "forbidden" => Err(StatusCode::FORBIDDEN),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetailNotice {
    saved: Option<String>,
}

async fn detail_screen(
    pool: &PgPool,
    token: &str,
    program: ProgramRow,
    blueprint: &str,
    notice: Option<Notice>,
) -> Result<Screen> {
    let row = exact_blueprint(pool, token, &program.public_id, blueprint).await?;
    let request = new_request()?;
    let desired_availability = !row.available;
    let csrf = availability_key(
        token,
        &program.public_id,
        blueprint,
        row.visibility_version,
        &request,
        desired_availability,
    );
    Ok(Screen::Detail {
        program,
        row,
        request,
        csrf,
        notice,
    })
}

async fn detail(
    State(pool): State<PgPool>,
    Path((code, id, blueprint)): Path<(String, String, String)>,
    Query(notice): Query<DetailNotice>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let blueprint = editorial::canonical_id(&blueprint)?;
    let notice = match notice.saved.as_deref() {
        None => None,
        Some("created") => Some(Notice::Created),
        Some("visibility") => Some(Notice::Changed),
        Some(_) => return Err(StatusCode::BAD_REQUEST),
    };
    let screen = detail_screen(&pool, token, program, &blueprint, notice).await?;
    Ok(render(
        lang,
        Page::PracticalBlueprintStudio(Box::new(screen)),
    ))
}

#[derive(Debug)]
struct AvailabilityInput {
    request: String,
    csrf: String,
    version: String,
    available: String,
    rationale: String,
    structurally_valid: bool,
}

fn parse_availability_form(body: &[u8]) -> AvailabilityInput {
    let (mut values, structurally_valid) = exact_fields(
        body,
        &["request", "csrf", "version", "available", "rationale"],
    );
    let mut take = |name: &str| values.remove(name).unwrap_or_default();
    AvailabilityInput {
        request: take("request"),
        csrf: take("csrf"),
        version: take("version"),
        available: take("available"),
        rationale: take("rationale"),
        structurally_valid,
    }
}

fn lifecycle_error(status: &str) -> Result<(StatusCode, Notice)> {
    match status {
        "stale" | "conflict" => Ok((StatusCode::CONFLICT, Notice::Conflict)),
        "invalid" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::Invalid)),
        "needs_approval" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::NeedsApproval)),
        "program_unlisted" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::ProgramUnlisted)),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "forbidden" => Err(StatusCode::FORBIDDEN),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn set_availability(
    State(pool): State<PgPool>,
    Path((code, id, blueprint)): Path<(String, String, String)>,
    headers: HeaderMap,
    RawForm(body): RawForm,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let blueprint = editorial::canonical_id(&blueprint)?;
    let input = parse_availability_form(&body);
    let request = canonical_id(&input.request).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let version = input.version.trim().parse::<i64>().ok();
    let available = parse_available(&input.available);
    if let (Some(version), Some(available)) = (version, available) {
        authoring::validate_form_key(
            &input.csrf,
            &availability_key(
                token,
                &program.public_id,
                &blueprint,
                version,
                &request,
                available,
            ),
        )?;
    }
    let locally_valid = input.structurally_valid
        && version.is_some_and(|version| version >= 0)
        && available.is_some()
        && editorial::valid_rationale(&input.rationale);
    let status = if locally_valid {
        sqlx::query_scalar::<_, String>(
            "SELECT examination.author_set_practical_blueprint_availability(
                $1,$2::uuid,$3::uuid,$4::bigint,$5::uuid,$6,$7)",
        )
        .bind(token)
        .bind(&program.public_id)
        .bind(&blueprint)
        .bind(version.expect("validated version"))
        .bind(&request)
        .bind(available.expect("validated availability"))
        .bind(input.rationale.trim())
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    if matches!(status.as_str(), "changed" | "replayed" | "no_change") {
        return Ok(Redirect::to(&format!(
            "{}/{}?saved=visibility",
            base_path(lang, &program.public_id),
            blueprint
        ))
        .into_response());
    }
    let (http_status, notice) = lifecycle_error(&status)?;
    let screen = detail_screen(&pool, token, program, &blueprint, Some(notice)).await?;
    Ok((
        http_status,
        render(lang, Page::PracticalBlueprintStudio(Box::new(screen))),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUEST: &str = "00000000-0000-4000-8000-000000000001";
    const EDITION: &str = "00000000-0000-4000-8000-000000000002";
    const SCENARIO: &str = "00000000-0000-4000-8000-000000000003";
    const FINGERPRINT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn create_request_accepts_only_the_exact_form_contract() {
        let base = format!(
            "curriculum=v1&language=en-US&title=Practical&duration_seconds=300&access_profile=strict-practical-closed-book%2F1&task={EDITION}%2F{SCENARIO}%2F{FINGERPRINT}&request={REQUEST}&csrf=seal"
        );
        let parsed = parse_create_form(base.as_bytes());
        assert!(parsed.structurally_valid);
        assert_eq!(
            parse_access_profile(&parsed.access_profile),
            Some(CLOSED_BOOK_PROFILE)
        );
        let without_profile = base.replace("&access_profile=strict-practical-closed-book%2F1", "");
        assert!(!parse_create_form(without_profile.as_bytes()).structurally_valid);

        let duplicate = format!("{base}&task={EDITION}%2F{SCENARIO}%2F{FINGERPRINT}");
        assert!(!parse_create_form(duplicate.as_bytes()).structurally_valid);
        let unknown = format!("{base}&scenario_title=forged");
        assert!(!parse_create_form(unknown.as_bytes()).structurally_valid);
        let missing = base.replace("&csrf=seal", "");
        assert!(!parse_create_form(missing.as_bytes()).structurally_valid);
    }

    #[test]
    fn access_profile_accepts_only_practical_identifiers() {
        assert_eq!(
            parse_access_profile("timed-practice/1"),
            Some(TIMED_PROFILE)
        );
        assert_eq!(parse_access_profile("strict-theory-closed-book/1"), None);
        assert_eq!(
            parse_access_profile(" strict-practical-closed-book/1"),
            None
        );
    }

    #[test]
    fn task_is_one_canonical_opaque_selection() {
        let task = format!("{EDITION}/{SCENARIO}/{FINGERPRINT}");
        assert_eq!(
            parse_task(&task),
            Some(TaskSelection {
                edition: EDITION.to_owned(),
                scenario: SCENARIO.to_owned(),
                fingerprint: FINGERPRINT.to_owned(),
            })
        );
        assert!(parse_task(&task.to_uppercase()).is_none());
        assert!(parse_task(&format!("{task}/arbitrary-data")).is_none());
        assert!(parse_task(&format!(" {task}")).is_none());
    }

    #[test]
    fn local_scalar_contracts_are_bounded_and_exact() {
        assert_eq!(parse_duration(" 5 "), Some(5));
        assert_eq!(parse_duration("7200"), Some(7_200));
        assert_eq!(parse_duration("4"), None);
        assert_eq!(parse_duration("7201"), None);
        assert!(valid_title(" Practical task "));
        assert!(!valid_title("   "));
        assert!(!valid_title(&"x".repeat(513)));
        assert_eq!(parse_available("true"), Some(true));
        assert_eq!(parse_available("false"), Some(false));
        assert_eq!(parse_available("TRUE"), None);
        assert_eq!(parse_available(" true "), None);
    }

    #[test]
    fn availability_request_accepts_only_exact_boolean_and_fields() {
        let base = format!("request={REQUEST}&csrf=seal&version=7&available=true&rationale=Ready");
        let parsed = parse_availability_form(base.as_bytes());
        assert!(parsed.structurally_valid);
        assert_eq!(parsed.available, "true");

        let duplicate = format!("{base}&available=false");
        assert!(!parse_availability_form(duplicate.as_bytes()).structurally_valid);
        let unknown = format!("{base}&blueprint={EDITION}");
        assert!(!parse_availability_form(unknown.as_bytes()).structurally_valid);
    }

    #[test]
    fn action_scopes_separate_operations_objects_versions_requests_and_values() {
        let create = create_key("token", "program", "request-a");
        assert_ne!(create, create_key("token", "program", "request-b"));

        let availability =
            availability_key("token", "program", "blueprint-a", 1, "request-a", true);
        assert_ne!(create, availability);
        assert_ne!(
            availability,
            availability_key("token", "program", "blueprint-b", 1, "request-a", true)
        );
        assert_ne!(
            availability,
            availability_key("token", "program", "blueprint-a", 2, "request-a", true)
        );
        assert_ne!(
            availability,
            availability_key("token", "program", "blueprint-a", 1, "request-b", true)
        );
        assert_ne!(
            availability,
            availability_key("token", "program", "blueprint-a", 1, "request-a", false)
        );
    }
}
