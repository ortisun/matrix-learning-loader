pub mod laboratory;
mod ollama;

pub use ollama::{Error as OllamaError, Ollama};
use std::time::Duration;

pub const PROVIDER_DEADLINE: Duration = Duration::from_secs(30);
