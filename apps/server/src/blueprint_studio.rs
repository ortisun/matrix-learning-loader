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
    blueprint_studio::{Draft, Item, Notice, Row as BlueprintRow, Screen},
    catalog_admin::ProgramRow,
};
use serde::Deserialize;
use sqlx::{PgPool, Row as SqlxRow, postgres::PgRow};
use std::collections::{HashMap, HashSet};
use uuid::{Builder, Uuid};

type Result<T> = std::result::Result<T, StatusCode>;

const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_POSITION_FIELDS: usize = 200;
const MAX_ITEMS: usize = 50;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/admin/programs/{program}/exams", get(index))
        .route(
            "/{locale}/admin/programs/{program}/exams/new",
            get(open_create).post(create),
        )
        .route(
            "/{locale}/admin/programs/{program}/exams/{blueprint}",
            get(detail),
        )
        .route(
            "/{locale}/admin/programs/{program}/exams/{blueprint}/availability",
            post(set_availability),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(axum::middleware::map_response(|response: Response| async {
            super::notebook::private(response)
        }))
}

fn base_path(lang: Locale, program: &str) -> String {
    format!("/{}/admin/programs/{program}/exams", lang.code())
}

fn new_request() -> Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Builder::from_random_bytes(random).into_uuid().to_string())
}

fn create_key(token: &str, program: &str, request: &str) -> String {
    authoring::form_key(token, "blueprint-create", program, request)
}

fn availability_key(
    token: &str,
    program: &str,
    blueprint: &str,
    version: i64,
    request: &str,
) -> String {
    authoring::form_key(
        token,
        "blueprint-availability",
        program,
        &format!("{blueprint}/{version}/{request}"),
    )
}

fn blueprint_row(row: &PgRow) -> BlueprintRow {
    BlueprintRow {
        id: row.get("blueprint_id"),
        curriculum: row.get("curriculum_version"),
        language: row.get("language"),
        title: row.get("title"),
        duration_seconds: row.get("duration_seconds"),
        access_profile: row.get("access_profile"),
        objective_minimum_bps: row.get("objective_minimum_bps"),
        available: row.get("available"),
        ever_released: row.get("ever_released"),
        visibility_version: row.get("visibility_version"),
        item_count: row.get("item_count"),
    }
}

fn item(row: &PgRow) -> Item {
    Item {
        id: row.get("item_uuid"),
        objective: row.get("objective_id"),
        code: row.get("item_id"),
        revision: row.get("revision"),
        stem: row.get("stem"),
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

async fn rows(pool: &PgPool, token: &str, program: &str) -> Result<Vec<BlueprintRow>> {
    let rows = sqlx::query(
        "SELECT blueprint_id::text AS blueprint_id,curriculum_version,language,title,
                duration_seconds,access_profile,objective_minimum_bps,available,ever_released,
                visibility_version,item_count
         FROM examination.author_blueprints($1,$2::uuid)",
    )
    .bind(token)
    .bind(program)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    Ok(rows.iter().map(blueprint_row).collect())
}

async fn candidates(
    pool: &PgPool,
    token: &str,
    program: &str,
    curriculum: &str,
    language: &str,
) -> Result<Vec<Item>> {
    let rows = sqlx::query(
        "SELECT item_uuid::text AS item_uuid,objective_id,item_id,revision,stem
         FROM examination.author_blueprint_candidates($1,$2::uuid,$3,$4)",
    )
    .bind(token)
    .bind(program)
    .bind(curriculum)
    .bind(language)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    Ok(rows.iter().map(item).collect())
}

async fn exact_blueprint(
    pool: &PgPool,
    token: &str,
    program: &str,
    blueprint: &str,
) -> Result<(BlueprintRow, Vec<Item>)> {
    let row = sqlx::query(
        "SELECT blueprint_id::text AS blueprint_id,curriculum_version,language,title,
                duration_seconds,access_profile,objective_minimum_bps,available,ever_released,
                visibility_version,item_count
         FROM examination.author_blueprint($1,$2::uuid,$3::uuid)",
    )
    .bind(token)
    .bind(program)
    .bind(blueprint)
    .fetch_optional(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let items = sqlx::query(
        "SELECT ordinal,item_uuid::text AS item_uuid,objective_id,item_id,revision,stem
         FROM examination.author_blueprint_items($1,$2::uuid,$3::uuid)",
    )
    .bind(token)
    .bind(program)
    .bind(blueprint)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    Ok((blueprint_row(&row), items.iter().map(item).collect()))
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
        Page::BlueprintStudio(Box::new(Screen::Index {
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
        access_profile: "timed-practice/1".to_owned(),
        objective_minimum: String::new(),
        positions: HashMap::new(),
        request: request.clone(),
        csrf: create_key(token, &program.public_id, &request),
        query: selection_query(&selection.curriculum, language.code()),
    };
    Ok(render(
        lang,
        Page::BlueprintStudio(Box::new(Screen::Create {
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
    objective_minimum: String,
    positions: HashMap<String, String>,
    request: String,
    csrf: String,
    structurally_valid: bool,
}

fn parse_create_form(body: &[u8]) -> CreateInput {
    let mut values = HashMap::new();
    let mut positions = HashMap::new();
    let mut seen = HashSet::new();
    let mut structurally_valid = true;
    let mut position_count = 0;
    for (name, value) in url::form_urlencoded::parse(body) {
        let name = name.into_owned();
        let mut value = value.into_owned();
        if !seen.insert(name.clone()) || value.contains('\0') {
            structurally_valid = false;
        }
        value.retain(|character| character != '\0');
        if let Some(id) = name.strip_prefix("p.") {
            position_count += 1;
            let canonical = Uuid::parse_str(id).ok().map(|id| id.to_string());
            if let Some(id) = canonical {
                if positions.insert(id, value).is_some() {
                    structurally_valid = false;
                }
            } else {
                structurally_valid = false;
            }
        } else if matches!(
            name.as_str(),
            "curriculum"
                | "language"
                | "title"
                | "duration_seconds"
                | "access_profile"
                | "objective_minimum"
                | "request"
                | "csrf"
        ) {
            values.entry(name).or_insert(value);
        } else {
            structurally_valid = false;
        }
    }
    if position_count > MAX_POSITION_FIELDS {
        structurally_valid = false;
    }
    for required in [
        "curriculum",
        "language",
        "title",
        "duration_seconds",
        "access_profile",
        "objective_minimum",
        "request",
        "csrf",
    ] {
        if !seen.contains(required) {
            structurally_valid = false;
        }
    }
    let mut take = |name: &str| values.remove(name).unwrap_or_default();
    CreateInput {
        curriculum: take("curriculum"),
        language: take("language"),
        title: take("title"),
        duration_seconds: take("duration_seconds"),
        access_profile: take("access_profile"),
        objective_minimum: take("objective_minimum"),
        request: take("request"),
        csrf: take("csrf"),
        positions,
        structurally_valid,
    }
}

fn canonical_id(value: &str) -> Option<String> {
    Uuid::parse_str(value).ok().map(|id| id.to_string())
}

fn decimal_bps(value: &str) -> Option<Option<i16>> {
    let value = value.trim();
    if value.is_empty() {
        return Some(None);
    }
    let (whole, fraction) = match value.split_once('.') {
        Some((_whole, "")) => return None,
        Some(parts) => parts,
        None => (value, ""),
    };
    if whole.is_empty()
        || whole.len() > 3
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole = whole.parse::<u16>().ok()?;
    let fraction = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<u16>().ok()?.checked_mul(10)?,
        2 => fraction.parse::<u16>().ok()?,
        _ => return None,
    };
    let bps = whole.checked_mul(100)?.checked_add(fraction)?;
    (1..=10_000).contains(&bps).then_some(Some(bps as i16))
}

fn valid_title(title: &str) -> bool {
    !title.trim().is_empty()
        && title.trim().chars().count() <= 512
        && !title.chars().any(char::is_control)
}

fn ordered_items(positions: &HashMap<String, String>) -> Option<Vec<String>> {
    let mut selected = Vec::new();
    for (id, raw_position) in positions {
        let raw_position = raw_position.trim();
        if raw_position.is_empty() {
            continue;
        }
        let canonical = canonical_id(id)?;
        if canonical != *id {
            return None;
        }
        let position = raw_position.parse::<usize>().ok()?;
        if !(1..=MAX_ITEMS).contains(&position) {
            return None;
        }
        selected.push((position, canonical));
    }
    if selected.is_empty() || selected.len() > MAX_ITEMS {
        return None;
    }
    selected.sort_unstable_by_key(|(position, _)| *position);
    if selected
        .iter()
        .enumerate()
        .any(|(index, (position, _))| *position != index + 1)
    {
        return None;
    }
    Some(selected.into_iter().map(|(_, id)| id).collect())
}

fn create_draft(input: &CreateInput, request: String, csrf: String, language: &str) -> Draft {
    Draft {
        curriculum: input.curriculum.clone(),
        language: language.to_owned(),
        title: input.title.clone(),
        duration_seconds: input.duration_seconds.clone(),
        access_profile: input.access_profile.clone(),
        objective_minimum: input.objective_minimum.clone(),
        positions: input.positions.clone(),
        request,
        csrf,
        query: selection_query(&input.curriculum, language),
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
    let language = Locale::parse(&input.language).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    exact_curriculum(&pool, token, &program.public_id, &input.curriculum).await?;
    let duration = input
        .duration_seconds
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|seconds| (1..=14_400).contains(seconds));
    let minimum = decimal_bps(&input.objective_minimum);
    let item_ids = ordered_items(&input.positions);
    let valid_profile = matches!(
        input.access_profile.as_str(),
        "timed-practice/1" | "strict-theory-closed-book/1"
    );
    let locally_valid = input.structurally_valid
        && valid_title(&input.title)
        && duration.is_some()
        && minimum.is_some()
        && item_ids.is_some()
        && valid_profile;
    let status = if locally_valid {
        // SQLx is intentionally built without its UUID feature in this crate. Pass the
        // already-canonical identifiers as a PostgreSQL array literal, then cast that
        // text to the function's uuid[] contract on the server.
        let item_ids = item_ids.expect("validated items");
        let item_array = format!("{{{}}}", item_ids.join(","));
        sqlx::query_scalar::<_, String>(
            "SELECT examination.author_create_blueprint(
                $1,$2::uuid,$3::uuid,$4,$5,$6,$7::integer,$8,$9::smallint,$10::text::uuid[])",
        )
        .bind(token)
        .bind(&program.public_id)
        .bind(&request)
        .bind(&input.curriculum)
        .bind(language.code())
        .bind(input.title.trim())
        .bind(duration.expect("validated duration"))
        .bind(&input.access_profile)
        .bind(minimum.expect("validated minimum"))
        .bind(item_array)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    match status.as_str() {
        "created" | "replayed" => Ok(Redirect::to(&format!(
            "{}/{}?created=true",
            base_path(lang, &program.public_id),
            request
        ))
        .into_response()),
        "invalid" | "conflict" => {
            let options = candidates(
                &pool,
                token,
                &program.public_id,
                &input.curriculum,
                language.code(),
            )
            .await?;
            let (http_status, notice, next_request) = if status == "conflict" {
                (StatusCode::CONFLICT, Notice::Conflict, new_request()?)
            } else {
                (StatusCode::UNPROCESSABLE_ENTITY, Notice::Invalid, request)
            };
            let csrf = create_key(token, &program.public_id, &next_request);
            let draft = create_draft(&input, next_request, csrf, language.code());
            Ok((
                http_status,
                render(
                    lang,
                    Page::BlueprintStudio(Box::new(Screen::Create {
                        program,
                        draft,
                        options,
                        notice: Some(notice),
                    })),
                ),
            )
                .into_response())
        }
        "not_found" => Err(StatusCode::NOT_FOUND),
        "forbidden" => Err(StatusCode::FORBIDDEN),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetailNotice {
    #[serde(default)]
    created: bool,
    #[serde(default)]
    changed: bool,
}

async fn detail_screen(
    pool: &PgPool,
    token: &str,
    program: ProgramRow,
    blueprint: &str,
    notice: Option<Notice>,
) -> Result<Screen> {
    let (row, items) = exact_blueprint(pool, token, &program.public_id, blueprint).await?;
    let request = new_request()?;
    let csrf = availability_key(
        token,
        &program.public_id,
        blueprint,
        row.visibility_version,
        &request,
    );
    Ok(Screen::Detail {
        program,
        row,
        items,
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
    if notice.created && notice.changed {
        return Err(StatusCode::BAD_REQUEST);
    }
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let blueprint = editorial::canonical_id(&blueprint)?;
    let notice = if notice.created {
        Some(Notice::Created)
    } else if notice.changed {
        Some(Notice::Changed)
    } else {
        None
    };
    let screen = detail_screen(&pool, token, program, &blueprint, notice).await?;
    Ok(render(lang, Page::BlueprintStudio(Box::new(screen))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AvailabilityInput {
    request: String,
    csrf: String,
    version: i64,
    available: bool,
    rationale: String,
}

fn lifecycle_error(status: &str) -> Result<(StatusCode, Notice)> {
    match status {
        "stale" | "conflict" => Ok((StatusCode::CONFLICT, Notice::Conflict)),
        "invalid" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::Invalid)),
        "needs_approval" => Ok((StatusCode::CONFLICT, Notice::NeedsApproval)),
        "program_unlisted" => Ok((StatusCode::CONFLICT, Notice::ProgramUnlisted)),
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
    axum::Form(input): axum::Form<AvailabilityInput>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let blueprint = editorial::canonical_id(&blueprint)?;
    let request =
        editorial::canonical_id(&input.request).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    authoring::validate_form_key(
        &input.csrf,
        &availability_key(
            token,
            &program.public_id,
            &blueprint,
            input.version,
            &request,
        ),
    )?;
    let status = if input.version >= 0 && editorial::valid_rationale(&input.rationale) {
        sqlx::query_scalar::<_, String>(
            "SELECT examination.author_set_blueprint_availability(
                $1,$2::uuid,$3::uuid,$4::bigint,$5::uuid,$6,$7)",
        )
        .bind(token)
        .bind(&program.public_id)
        .bind(&blueprint)
        .bind(input.version)
        .bind(&request)
        .bind(input.available)
        .bind(input.rationale.trim())
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    if matches!(status.as_str(), "changed" | "replayed") {
        return Ok(Redirect::to(&format!(
            "{}/{}?changed=true",
            base_path(lang, &program.public_id),
            blueprint
        ))
        .into_response());
    }
    if status == "no_change" {
        return Ok(Redirect::to(&format!(
            "{}/{}",
            base_path(lang, &program.public_id),
            blueprint
        ))
        .into_response());
    }
    let (http_status, notice) = lifecycle_error(&status)?;
    let screen = detail_screen(&pool, token, program, &blueprint, Some(notice)).await?;
    Ok((
        http_status,
        render(lang, Page::BlueprintStudio(Box::new(screen))),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_percentage_is_converted_exactly_to_basis_points() {
        assert_eq!(decimal_bps("0.01"), Some(Some(1)));
        assert_eq!(decimal_bps("75.2"), Some(Some(7_520)));
        assert_eq!(decimal_bps("100"), Some(Some(10_000)));
        assert_eq!(decimal_bps(""), Some(None));
        assert_eq!(decimal_bps("0"), None);
        assert_eq!(decimal_bps("100.01"), None);
        assert_eq!(decimal_bps("75.555"), None);
        assert_eq!(decimal_bps("75."), None);
        assert_eq!(decimal_bps("NaN"), None);
    }

    #[test]
    fn create_form_rejects_duplicates_unknown_fields_and_excess_positions() {
        let base = b"curriculum=v1&language=en-US&title=Exam&duration_seconds=60&access_profile=timed-practice%2F1&objective_minimum=&request=00000000-0000-4000-8000-000000000001&csrf=seal";
        assert!(parse_create_form(base).structurally_valid);

        let mut duplicate = base.to_vec();
        duplicate.extend_from_slice(b"&title=Other");
        assert!(!parse_create_form(&duplicate).structurally_valid);

        let mut unknown = base.to_vec();
        unknown.extend_from_slice(b"&program=other");
        assert!(!parse_create_form(&unknown).structurally_valid);

        let mut too_many = base.to_vec();
        for index in 0..=MAX_POSITION_FIELDS {
            too_many
                .extend_from_slice(format!("&p.00000000-0000-4000-8000-{index:012}=").as_bytes());
        }
        assert!(!parse_create_form(&too_many).structurally_valid);
    }

    #[test]
    fn recipe_positions_must_be_unique_contiguous_and_canonical_uuids() {
        let first = "00000000-0000-4000-8000-000000000001";
        let second = "00000000-0000-4000-8000-000000000002";
        let mut positions = HashMap::from([
            (first.to_owned(), "2".to_owned()),
            (second.to_owned(), "1".to_owned()),
        ]);
        assert_eq!(
            ordered_items(&positions),
            Some(vec![second.to_owned(), first.to_owned()])
        );

        positions.insert(first.to_owned(), "1".to_owned());
        assert_eq!(ordered_items(&positions), None);
        positions.insert(first.to_owned(), "3".to_owned());
        assert_eq!(ordered_items(&positions), None);
        positions.insert(first.to_owned(), String::new());
        assert_eq!(ordered_items(&positions), Some(vec![second.to_owned()]));
        positions.insert("not-a-uuid".to_owned(), "2".to_owned());
        assert_eq!(ordered_items(&positions), None);
    }

    #[test]
    fn csrf_scopes_distinguish_requests_blueprints_and_versions() {
        let create = create_key("token", "program", "request-a");
        assert_ne!(create, create_key("token", "program", "request-b"));
        let availability = availability_key("token", "program", "blueprint-a", 1, "request-a");
        assert_ne!(
            availability,
            availability_key("token", "program", "blueprint-b", 1, "request-a")
        );
        assert_ne!(
            availability,
            availability_key("token", "program", "blueprint-a", 2, "request-a")
        );
    }
}
