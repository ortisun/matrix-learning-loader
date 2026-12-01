use super::{Result, Scenario};
use learning_domain::authoring::is_https_reference;
use serde_json::Value;

pub const MAX_DRAFT_BYTES: usize = 64 * 1024;
// PostgreSQL adds spacing when rendering its canonical JSONB text.
pub const MAX_STORED_DOCUMENT_BYTES: usize = 128 * 1024;

pub struct Document {
    pub id: String,
    pub version: u32,
    pub objective: String,
    pub value: Value,
}

impl Document {
    pub fn load(text: &str) -> Result<Self> {
        if text.len() > MAX_STORED_DOCUMENT_BYTES {
            return Err("scenario document is too large".into());
        }
        let scenario = Scenario::load(text).map_err(|_| "invalid artifact-integrity scenario")?;
        if !valid_scope(&scenario.objective)
            || scenario.title.trim().is_empty()
            || scenario.title.chars().count() > 512
            || scenario.title.chars().any(char::is_control)
            || scenario.instructions.trim().is_empty()
            || !is_https_reference(&scenario.source)
        {
            return Err("invalid scenario scope, title, instructions or source".into());
        }

        let value = serde_json::from_str(text).map_err(|_| "invalid scenario document")?;
        if contains_nul(&value) {
            return Err("scenario document contains a null character".into());
        }
        Ok(Self {
            id: scenario.id,
            version: scenario.version,
            objective: scenario.objective,
            value,
        })
    }
}

pub fn valid_scope(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control)
}

fn contains_nul(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains('\0'),
        Value::Array(values) => values.iter().any(contains_nul),
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| key.contains('\0') || contains_nul(value)),
        _ => false,
    }
}
