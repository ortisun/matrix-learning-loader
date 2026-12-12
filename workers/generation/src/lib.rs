pub mod conversation;
pub mod essay;
pub mod explanation;
pub mod laboratory;
mod ollama;
pub mod openai;

pub use ollama::{Error as OllamaError, Ollama};
pub use openai::{Error as OpenAiError, OpenAi};
use std::time::Duration;

pub const PROVIDER_DEADLINE: Duration = Duration::from_secs(30);
