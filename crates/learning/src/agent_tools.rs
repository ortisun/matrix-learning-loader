//! Typed, deny-by-default tools available to internal learning workflows.
//!
//! The registry is an application contract, not a model/plugin API. Database
//! adapters remain responsible for rechecking the declared permissions at the
//! instant a tool executes.

use crate::generation::{self, Source};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fmt, time::Duration};

pub const READ_APPROVED_PASSAGES_ID: &str = "learning.read_approved_passages";
pub const READ_APPROVED_PASSAGES_VERSION: u16 = 1;
pub const READ_APPROVED_LESSON_ID: &str = "learning.read_approved_lesson";
pub const READ_APPROVED_LESSON_VERSION: u16 = 1;
/// Characters of lesson body released to a laboratory draft request.
pub const MAX_LESSON_EXCERPT_CHARS: usize = 6000;

const MAX_INPUT_BYTES: usize = 192;
const MAX_OUTPUT_BYTES: usize = 24 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    ConsentedGroundedDraftLease,
    StudyAccess,
    ConsentedLaboratoryDraftLease,
    CatalogAuthoring,
}

pub const REQUIRED_PERMISSIONS: &[Permission] = &[
    Permission::ConsentedGroundedDraftLease,
    Permission::StudyAccess,
];

pub const LABORATORY_DRAFT_PERMISSIONS: &[Permission] = &[
    Permission::ConsentedLaboratoryDraftLease,
    Permission::CatalogAuthoring,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideEffect {
    ReadOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approval {
    OriginalExplicitConsent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idempotency {
    PerLease,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceLimits {
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_items: usize,
    pub max_database_rows: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostEstimate {
    pub incremental_model_calls: u8,
    pub estimated_microunits: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolKind {
    ReadApprovedPassages,
    ReadApprovedLesson,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolError {
    UnknownTool,
    UnsupportedVersion,
    InputTooLarge,
    InvalidInput,
    PermissionDenied,
    AuthorityEnded,
    TimedOut,
    OutputTooLarge,
    InvalidOutput,
    ResourceLimitExceeded,
    Unavailable,
}

impl ToolError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownTool => "unknown_tool",
            Self::UnsupportedVersion => "unsupported_version",
            Self::InputTooLarge => "input_too_large",
            Self::InvalidInput => "invalid_input",
            Self::PermissionDenied => "permission_denied",
            Self::AuthorityEnded => "authority_ended",
            Self::TimedOut => "timed_out",
            Self::OutputTooLarge => "output_too_large",
            Self::InvalidOutput => "invalid_output",
            Self::ResourceLimitExceeded => "resource_limit_exceeded",
            Self::Unavailable => "unavailable",
        }
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for ToolError {}

const TOOL_ERRORS: &[ToolError] = &[
    ToolError::InputTooLarge,
    ToolError::InvalidInput,
    ToolError::PermissionDenied,
    ToolError::AuthorityEnded,
    ToolError::TimedOut,
    ToolError::OutputTooLarge,
    ToolError::InvalidOutput,
    ToolError::ResourceLimitExceeded,
    ToolError::Unavailable,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolDescriptor {
    kind: ToolKind,
    pub id: &'static str,
    pub version: u16,
    pub description: &'static str,
    pub required_permissions: &'static [Permission],
    pub side_effect: SideEffect,
    pub approval: Approval,
    pub idempotency: Idempotency,
    pub timeout_ms: u64,
    pub limits: ResourceLimits,
    pub cost: CostEstimate,
    pub errors: &'static [ToolError],
    pub model_callable: bool,
    pub publicly_advertised: bool,
}

impl ToolDescriptor {
    pub const fn timeout(self) -> Duration {
        Duration::from_millis(self.timeout_ms)
    }

    pub fn input_schema(self) -> Value {
        match self.kind {
            ToolKind::ReadApprovedPassages => json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["job_id", "lease_id"],
                "properties": {
                    "job_id": {"type": "string", "pattern": UUID_V4_PATTERN},
                    "lease_id": {"type": "string", "pattern": UUID_V4_PATTERN}
                }
            }),
            ToolKind::ReadApprovedLesson => json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["request_id", "lease_id"],
                "properties": {
                    "request_id": {"type": "string", "pattern": UUID_V4_PATTERN},
                    "lease_id": {"type": "string", "pattern": UUID_V4_PATTERN}
                }
            }),
        }
    }

    pub fn output_schema(self) -> Value {
        match self.kind {
            ToolKind::ReadApprovedPassages => json!({
                "type": "array",
                "maxItems": self.limits.max_items,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "citation", "source_id", "revision", "content_hash", "title", "excerpt"
                    ],
                    "properties": {
                        "citation": {"type": "string", "minLength": 1, "maxLength": 32},
                        "source_id": {"type": "string", "minLength": 1, "maxLength": 128},
                        "revision": {"type": "integer", "minimum": 1},
                        "content_hash": {
                            "type": "string", "pattern": "^[0-9a-f]{64}$"
                        },
                        "title": {"type": "string", "minLength": 1, "maxLength": 256},
                        "excerpt": {"type": "string", "minLength": 1, "maxLength": 1024}
                    }
                }
            }),
            ToolKind::ReadApprovedLesson => json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["title", "excerpt"],
                "properties": {
                    "title": {"type": "string", "minLength": 1, "maxLength": 512},
                    "excerpt": {
                        "type": "string", "minLength": 1, "maxLength": MAX_LESSON_EXCERPT_CHARS
                    }
                }
            }),
        }
    }
}

pub const READ_APPROVED_PASSAGES: ToolDescriptor = ToolDescriptor {
    kind: ToolKind::ReadApprovedPassages,
    id: READ_APPROVED_PASSAGES_ID,
    version: READ_APPROVED_PASSAGES_VERSION,
    description: "Read at most four approved public passages for the current consented grounded-draft lease.",
    required_permissions: REQUIRED_PERMISSIONS,
    side_effect: SideEffect::ReadOnly,
    approval: Approval::OriginalExplicitConsent,
    idempotency: Idempotency::PerLease,
    timeout_ms: 5_000,
    limits: ResourceLimits {
        max_input_bytes: MAX_INPUT_BYTES,
        max_output_bytes: MAX_OUTPUT_BYTES,
        max_items: 4,
        max_database_rows: 1,
    },
    cost: CostEstimate {
        incremental_model_calls: 0,
        estimated_microunits: 0,
    },
    errors: TOOL_ERRORS,
    model_callable: false,
    publicly_advertised: false,
};

pub const READ_APPROVED_LESSON: ToolDescriptor = ToolDescriptor {
    kind: ToolKind::ReadApprovedLesson,
    id: READ_APPROVED_LESSON_ID,
    version: READ_APPROVED_LESSON_VERSION,
    description: "Read the title and a bounded body excerpt of the approved lesson cited by the current consented laboratory-draft lease.",
    required_permissions: LABORATORY_DRAFT_PERMISSIONS,
    side_effect: SideEffect::ReadOnly,
    approval: Approval::OriginalExplicitConsent,
    idempotency: Idempotency::PerLease,
    timeout_ms: 5_000,
    limits: ResourceLimits {
        max_input_bytes: MAX_INPUT_BYTES,
        max_output_bytes: 32 * 1024,
        max_items: 1,
        max_database_rows: 1,
    },
    cost: CostEstimate {
        incremental_model_calls: 0,
        estimated_microunits: 0,
    },
    errors: TOOL_ERRORS,
    model_callable: false,
    publicly_advertised: false,
};

const REGISTRY: &[ToolDescriptor] = &[READ_APPROVED_PASSAGES, READ_APPROVED_LESSON];

pub fn descriptors() -> &'static [ToolDescriptor] {
    REGISTRY
}

pub fn resolve(id: &str, version: u16) -> Result<&'static ToolDescriptor, ToolError> {
    let descriptor = REGISTRY
        .iter()
        .find(|descriptor| descriptor.id == id)
        .ok_or(ToolError::UnknownTool)?;
    if descriptor.version != version {
        return Err(ToolError::UnsupportedVersion);
    }
    Ok(descriptor)
}

#[derive(Clone, PartialEq, Eq)]
pub struct ToolUuid(String);

impl fmt::Debug for ToolUuid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ToolUuid([redacted])")
    }
}

impl ToolUuid {
    fn parse(value: String) -> Result<Self, ToolError> {
        if canonical_uuid_v4(&value) {
            Ok(Self(value))
        } else {
            Err(ToolError::InvalidInput)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApprovedPassagesRequest {
    job_id: String,
    lease_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovedPassagesRequest {
    pub job_id: ToolUuid,
    pub lease_id: ToolUuid,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApprovedLessonRequest {
    request_id: String,
    lease_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovedLessonRequest {
    pub request_id: ToolUuid,
    pub lease_id: ToolUuid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolInvocation {
    ReadApprovedPassages(ApprovedPassagesRequest),
    ReadApprovedLesson(ApprovedLessonRequest),
}

/// Lesson material released to one laboratory draft attempt.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LessonSource {
    pub title: String,
    pub excerpt: String,
}

pub fn dispatch(id: &str, version: u16, raw: &str) -> Result<ToolInvocation, ToolError> {
    let descriptor = resolve(id, version)?;
    if raw.len() > descriptor.limits.max_input_bytes {
        return Err(ToolError::InputTooLarge);
    }
    match descriptor.kind {
        ToolKind::ReadApprovedPassages => {
            let request: RawApprovedPassagesRequest =
                serde_json::from_str(raw).map_err(|_| ToolError::InvalidInput)?;
            Ok(ToolInvocation::ReadApprovedPassages(
                ApprovedPassagesRequest {
                    job_id: ToolUuid::parse(request.job_id)?,
                    lease_id: ToolUuid::parse(request.lease_id)?,
                },
            ))
        }
        ToolKind::ReadApprovedLesson => {
            let request: RawApprovedLessonRequest =
                serde_json::from_str(raw).map_err(|_| ToolError::InvalidInput)?;
            Ok(ToolInvocation::ReadApprovedLesson(ApprovedLessonRequest {
                request_id: ToolUuid::parse(request.request_id)?,
                lease_id: ToolUuid::parse(request.lease_id)?,
            }))
        }
    }
}

pub fn parse_approved_lesson_output(raw: &str) -> Result<LessonSource, ToolError> {
    if raw.len() > READ_APPROVED_LESSON.limits.max_output_bytes {
        return Err(ToolError::OutputTooLarge);
    }
    let source: LessonSource = serde_json::from_str(raw).map_err(|_| ToolError::InvalidOutput)?;
    let title_chars = source.title.chars().count();
    let excerpt_chars = source.excerpt.chars().count();
    if source.title.trim().is_empty()
        || title_chars > 512
        || source.excerpt.trim().is_empty()
        || excerpt_chars > MAX_LESSON_EXCERPT_CHARS
        || source.title.contains('\0')
        || source.excerpt.contains('\0')
    {
        return Err(ToolError::InvalidOutput);
    }
    Ok(source)
}

pub fn parse_approved_passages_output(raw: &str) -> Result<Vec<Source>, ToolError> {
    if raw.len() > READ_APPROVED_PASSAGES.limits.max_output_bytes {
        return Err(ToolError::OutputTooLarge);
    }
    let sources: Vec<Source> = serde_json::from_str(raw).map_err(|_| ToolError::InvalidOutput)?;
    if sources.len() > READ_APPROVED_PASSAGES.limits.max_items {
        return Err(ToolError::ResourceLimitExceeded);
    }
    generation::validate_sources(&sources).map_err(|_| ToolError::InvalidOutput)?;
    Ok(sources)
}

const UUID_V4_PATTERN: &str =
    "^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";

fn canonical_uuid_v4(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[14] == b'4'
        && bytes[18] == b'-'
        && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
        && bytes[23] == b'-'
        && bytes.iter().enumerate().all(|(index, byte)| {
            matches!(index, 8 | 13 | 18 | 23)
                || byte.is_ascii_digit()
                || (b'a'..=b'f').contains(byte)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const JOB: &str = "11111111-1111-4111-8111-111111111111";
    const LEASE: &str = "22222222-2222-4222-8222-222222222222";

    fn source() -> Value {
        json!({
            "citation": "S1",
            "source_id": "33333333-3333-4333-8333-333333333333",
            "revision": 1,
            "content_hash": "a".repeat(64),
            "title": "Approved title",
            "excerpt": "Approved evidence for the grounded draft."
        })
    }

    #[test]
    fn descriptor_declares_the_bounded_internal_read_contract() {
        let descriptor = resolve(READ_APPROVED_PASSAGES_ID, 1).unwrap();

        assert_eq!(descriptor.id, "learning.read_approved_passages");
        assert_eq!(descriptor.version, 1);
        assert_eq!(descriptor.side_effect, SideEffect::ReadOnly);
        assert_eq!(descriptor.approval, Approval::OriginalExplicitConsent);
        assert_eq!(descriptor.idempotency, Idempotency::PerLease);
        assert!(!descriptor.model_callable);
        assert!(!descriptor.publicly_advertised);
        assert_eq!(descriptor.cost.incremental_model_calls, 0);
        assert_eq!(descriptor.timeout(), Duration::from_secs(5));
        assert_eq!(descriptor.limits.max_items, 4);
        assert_eq!(descriptor.required_permissions, REQUIRED_PERMISSIONS);
        assert_eq!(descriptor.input_schema()["additionalProperties"], false);
        assert_eq!(descriptor.output_schema()["maxItems"], 4);
    }

    #[test]
    fn dispatch_accepts_only_the_registered_version_and_exact_input() {
        let raw = format!(r#"{{"job_id":"{JOB}","lease_id":"{LEASE}"}}"#);
        let invocation = dispatch(READ_APPROVED_PASSAGES_ID, 1, &raw).unwrap();
        let ToolInvocation::ReadApprovedPassages(request) = invocation else {
            panic!("wrong invocation");
        };
        assert_eq!(request.job_id.as_str(), JOB);
        assert_eq!(request.lease_id.as_str(), LEASE);
        assert_eq!(format!("{:?}", request.lease_id), "ToolUuid([redacted])");

        assert_eq!(
            dispatch("learning.unknown", 1, &raw),
            Err(ToolError::UnknownTool)
        );
        assert_eq!(
            dispatch(READ_APPROVED_PASSAGES_ID, 2, &raw),
            Err(ToolError::UnsupportedVersion)
        );
        assert_eq!(
            dispatch(
                READ_APPROVED_PASSAGES_ID,
                1,
                &format!(r#"{{"job_id":"{JOB}","lease_id":"{LEASE}","extra":true}}"#)
            ),
            Err(ToolError::InvalidInput)
        );
    }

    #[test]
    fn laboratory_lesson_tool_has_its_own_permissions_and_bounded_output() {
        let descriptor = resolve(READ_APPROVED_LESSON_ID, 1).unwrap();
        assert_eq!(
            descriptor.required_permissions,
            LABORATORY_DRAFT_PERMISSIONS
        );
        assert!(!descriptor.model_callable && !descriptor.publicly_advertised);
        assert_eq!(descriptor.cost.incremental_model_calls, 0);
        assert_eq!(
            descriptor.output_schema()["properties"]["excerpt"]["maxLength"],
            MAX_LESSON_EXCERPT_CHARS
        );
        assert_eq!(descriptors().len(), 2);

        let raw = format!(r#"{{"request_id":"{JOB}","lease_id":"{LEASE}"}}"#);
        let ToolInvocation::ReadApprovedLesson(request) =
            dispatch(READ_APPROVED_LESSON_ID, 1, &raw).unwrap()
        else {
            panic!("wrong invocation");
        };
        assert_eq!(request.request_id.as_str(), JOB);
        assert_eq!(
            dispatch(
                READ_APPROVED_LESSON_ID,
                1,
                &format!(r#"{{"job_id":"{JOB}","lease_id":"{LEASE}"}}"#)
            ),
            Err(ToolError::InvalidInput),
            "the grounded input shape must not dispatch the laboratory tool"
        );

        let lesson =
            parse_approved_lesson_output(r#"{"title":"Verify","excerpt":"Body"}"#).unwrap();
        assert_eq!(lesson.title, "Verify");
        for invalid in [
            r#"{"title":"","excerpt":"Body"}"#.to_owned(),
            r#"{"title":"Verify","excerpt":"Body","extra":1}"#.to_owned(),
            format!(
                r#"{{"title":"Verify","excerpt":"{}"}}"#,
                "a".repeat(MAX_LESSON_EXCERPT_CHARS + 1)
            ),
        ] {
            assert!(
                parse_approved_lesson_output(&invalid).is_err(),
                "accepted {invalid}"
            );
        }
    }

    #[test]
    fn dispatch_rejects_noncanonical_or_oversized_input() {
        let invalid = format!(r#"{{"job_id":"not-a-uuid","lease_id":"{LEASE}"}}"#);
        assert_eq!(
            dispatch(READ_APPROVED_PASSAGES_ID, 1, &invalid),
            Err(ToolError::InvalidInput)
        );
        let oversized = "x".repeat(300);
        assert_eq!(
            dispatch(READ_APPROVED_PASSAGES_ID, 1, &oversized),
            Err(ToolError::InputTooLarge)
        );
    }

    #[test]
    fn output_parser_returns_exact_generation_sources() {
        let raw = json!([source()]).to_string();
        let sources = parse_approved_passages_output(&raw).unwrap();

        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].citation, "S1");
        assert_eq!(sources[0].revision, 1);
    }

    #[test]
    fn output_parser_rejects_unknown_fields_and_more_than_four_sources() {
        let mut unknown = source();
        unknown["lease_id"] = json!(LEASE);
        assert_eq!(
            parse_approved_passages_output(&json!([unknown]).to_string()),
            Err(ToolError::InvalidOutput)
        );

        let too_many = json!([source(), source(), source(), source(), source()]).to_string();
        assert_eq!(
            parse_approved_passages_output(&too_many),
            Err(ToolError::ResourceLimitExceeded)
        );
    }

    #[test]
    fn output_parser_rejects_oversized_or_semantically_invalid_sources() {
        assert_eq!(
            parse_approved_passages_output(&"x".repeat(25 * 1024)),
            Err(ToolError::OutputTooLarge)
        );
        let mut invalid = source();
        invalid["excerpt"] = json!("x".repeat(1025));
        assert_eq!(
            parse_approved_passages_output(&json!([invalid]).to_string()),
            Err(ToolError::InvalidOutput)
        );
    }
}
