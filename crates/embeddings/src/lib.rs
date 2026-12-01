//! Local text embeddings with a pinned model manifest and a bounded input pipeline.

mod deployment;
pub use deployment::Deployment;

use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use std::{fmt, time::Duration};
use url::{Host, Url};

pub const PREPROCESSING: &str = "lesson-mean-v1";
const MAX_DIMENSIONS: usize = 16_000;
const MAX_LESSON_BYTES: usize = 65_536;
const MAX_CHUNK_BYTES: usize = 480;
const MAX_BATCH: usize = 8;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub enum Error {
    Configuration,
    Input,
    Transport,
    Response,
    UnpinnedModel,
    Vector,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Configuration => "invalid local embedding configuration",
            Self::Input => "embedding input exceeds the configured bounds",
            Self::Transport => "local embedding service is unavailable",
            Self::Response => "invalid local embedding response",
            Self::UnpinnedModel => "installed embedding model does not match the pinned manifest",
            Self::Vector => "embedding vector has an invalid shape or norm",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Clone)]
pub struct LocalEmbedder {
    http: Client,
    origin: Url,
    model: String,
    digest: String,
    dimensions: usize,
}

#[derive(Deserialize)]
struct Models {
    models: Vec<InstalledModel>,
}

#[derive(Deserialize)]
struct InstalledModel {
    name: String,
    digest: String,
}

#[derive(Serialize)]
struct Embed<'a> {
    model: &'a str,
    input: &'a [&'a str],
    truncate: bool,
}

#[derive(Deserialize)]
struct Embedded {
    model: String,
    embeddings: Vec<Vec<f32>>,
}

pub struct Vector(Vec<f32>);

impl Vector {
    pub fn postgres_literal(&self) -> Result<String, Error> {
        serde_json::to_string(&self.0).map_err(|_| Error::Vector)
    }
}

impl LocalEmbedder {
    pub fn new(
        origin: &str,
        model: String,
        digest: String,
        dimensions: usize,
        timeout: Duration,
    ) -> Result<Self, Error> {
        let origin = Url::parse(origin).map_err(|_| Error::Configuration)?;
        let loopback = match origin.host() {
            Some(Host::Ipv4(address)) => address.is_loopback(),
            Some(Host::Ipv6(address)) => address.is_loopback(),
            _ => false,
        };
        let exact_model = model.split_once(':').is_some_and(|(name, tag)| {
            !name.is_empty()
                && !tag.is_empty()
                && !model.contains("://")
                && model
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.:/".contains(&byte))
                && !tag.to_ascii_lowercase().contains("cloud")
        });
        if !loopback
            || !matches!(origin.scheme(), "http" | "https")
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !(1..=MAX_DIMENSIONS).contains(&dimensions)
            || !exact_model
            || digest.len() != 64
            || !digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::Configuration);
        }
        let http = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_millis(750))
            .timeout(timeout)
            .build()
            .map_err(|_| Error::Configuration)?;
        Ok(Self {
            http,
            origin,
            model,
            digest,
            dimensions,
        })
    }

    pub fn model_digest(&self) -> &str {
        &self.digest
    }

    fn endpoint(&self, path: &str) -> Result<Url, Error> {
        self.origin.join(path).map_err(|_| Error::Configuration)
    }

    async fn attest(&self) -> Result<(), Error> {
        let response = self
            .http
            .get(self.endpoint("api/tags")?)
            .send()
            .await
            .map_err(|_| Error::Transport)?;
        let models: Models = decode(response).await?;
        if models
            .models
            .iter()
            .any(|item| item.name == self.model && item.digest == self.digest)
        {
            Ok(())
        } else {
            Err(Error::UnpinnedModel)
        }
    }

    async fn batch(&self, texts: &[&str]) -> Result<Vec<Vector>, Error> {
        let response = self
            .http
            .post(self.endpoint("api/embed")?)
            .json(&Embed {
                model: &self.model,
                input: texts,
                truncate: false,
            })
            .send()
            .await
            .map_err(|_| Error::Transport)?;
        let result: Embedded = decode(response).await?;
        if result.model != self.model || result.embeddings.len() != texts.len() {
            return Err(Error::Response);
        }
        result
            .embeddings
            .into_iter()
            .map(|values| {
                if values.len() != self.dimensions {
                    return Err(Error::Vector);
                }
                normalize(values)
            })
            .collect()
    }

    pub async fn query(&self, text: &str) -> Result<Vector, Error> {
        if text.trim().is_empty() || text.chars().count() > 2_000 {
            return Err(Error::Input);
        }
        self.attest().await?;
        let mut vectors = self.batch(&[text]).await?;
        self.attest().await?;
        vectors.pop().ok_or(Error::Response)
    }

    pub async fn lesson(&self, title: &str, body: &str) -> Result<Vector, Error> {
        let text = format!("{title}\n\n{body}");
        if text.len() > MAX_LESSON_BYTES || text.trim().is_empty() {
            return Err(Error::Input);
        }
        self.attest().await?;
        let parts = chunks(&text);
        let mut sum = vec![0_f32; self.dimensions];
        for batch in parts.chunks(MAX_BATCH) {
            for vector in self.batch(batch).await? {
                for (total, value) in sum.iter_mut().zip(vector.0) {
                    *total += value;
                }
            }
        }
        self.attest().await?;
        normalize(sum)
    }
}

async fn decode<T: serde::de::DeserializeOwned>(mut response: Response) -> Result<T, Error> {
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|size| size > MAX_RESPONSE_BYTES as u64)
    {
        return Err(Error::Response);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
        if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(Error::Response);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Error::Response)
}

fn normalize(mut values: Vec<f32>) -> Result<Vector, Error> {
    let norm = values
        .iter()
        .map(|&value| f64::from(value).powi(2))
        .sum::<f64>()
        .sqrt();
    if !norm.is_finite() || norm == 0.0 {
        return Err(Error::Vector);
    }
    values
        .iter_mut()
        .for_each(|value| *value = (f64::from(*value) / norm) as f32);
    Ok(Vector(values))
}

fn chunks(text: &str) -> Vec<&str> {
    let mut output = Vec::new();
    for paragraph in text.split("\n\n") {
        let mut remainder = paragraph.trim();
        while remainder.len() > MAX_CHUNK_BYTES {
            let boundary = remainder.floor_char_boundary(MAX_CHUNK_BYTES);
            let prefix = &remainder[..boundary];
            let split = prefix
                .rfind(char::is_whitespace)
                .filter(|&index| index >= MAX_CHUNK_BYTES / 2)
                .unwrap_or(boundary);
            let (part, tail) = remainder.split_at(split);
            output.push(part.trim_end());
            remainder = tail.trim_start();
        }
        if !remainder.is_empty() {
            output.push(remainder);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_and_utf8_chunks_remain_bounded() {
        let body = format!(
            "  Heading\n\n{}\n\n   \n\n{}",
            "áß🙌".repeat(100),
            "word ".repeat(200)
        );
        let parts = chunks(&body);
        assert_eq!(parts[0], "Heading");
        assert!(
            parts
                .iter()
                .all(|part| !part.is_empty() && part.len() <= MAX_CHUNK_BYTES)
        );
        assert_eq!(parts.concat().matches('🙌').count(), 100);
    }

    #[test]
    fn normalizes_usable_vectors_and_rejects_bad_numeric_values() {
        let normalized = normalize(vec![3., 4.]).unwrap();
        assert_eq!(normalized.0, vec![0.6, 0.8]);
        assert!(normalize(vec![0., 0.]).is_err());
        assert!(normalize(vec![f32::INFINITY, 1.]).is_err());
    }

    #[test]
    fn rejects_remote_origins_and_cloud_models() {
        let connect = |origin, model: &str| {
            LocalEmbedder::new(
                origin,
                model.to_owned(),
                "a".repeat(64),
                768,
                Duration::from_secs(1),
            )
        };
        assert!(connect("http://127.0.0.1:11434", "local:1").is_ok());
        assert!(connect("http://localhost:11434", "local:1").is_err());
        assert!(connect("https://example.test", "local:1").is_err());
        assert!(connect("http://127.0.0.1:11434", "local:cloud").is_err());
    }
}
