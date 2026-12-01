use generation_worker::{Ollama, OllamaError, PROVIDER_DEADLINE};
use learning_domain::{
    generation,
    generation_eval::{self, Attempt, AttemptResult, Capture, Dataset, Report, ReviewSet},
};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    process::ExitCode,
};

const MAX_INPUT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_CAPTURED_RESPONSE_BYTES: usize = 16 * 1024;

type Result<T> = std::result::Result<T, &'static str>;

struct Input<T> {
    value: T,
    sha256: String,
}

fn load<T: DeserializeOwned>(path: &str, error: &'static str) -> Result<Input<T>> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| error)?
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error)?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(error);
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| error)?;
    Ok(Input {
        value,
        sha256: digest(&bytes),
    })
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn dataset(path: &str) -> Result<Input<Dataset>> {
    let input: Input<Dataset> = load(path, "invalid dataset file")?;
    generation_eval::validate_dataset(&input.value)
        .map_err(|_| "invalid dataset headings or case definitions")?;
    if input
        .value
        .cases
        .iter()
        .flat_map(|case| &case.sources)
        .any(|source| digest(source.excerpt.as_bytes()) != source.content_hash)
    {
        return Err("dataset source digest does not match its excerpt");
    }
    Ok(input)
}

fn write_json(mut output: impl Write, value: &impl Serialize) -> Result<()> {
    serde_json::to_writer_pretty(&mut output, value)
        .map_err(|_| "could not write the JSON result")?;
    writeln!(output).map_err(|_| "could not write the JSON result")
}

fn case_prompts(dataset: &Dataset) -> Result<Vec<(&str, Option<generation::Prompt>)>> {
    dataset
        .cases
        .iter()
        .map(|case| {
            let prompt = if case.sources.is_empty() {
                None
            } else {
                Some(
                    generation::prompt(&case.locale, &case.question, &case.sources)
                        .map_err(|_| "could not construct a case prompt")?,
                )
            };
            Ok((case.id.as_str(), prompt))
        })
        .collect()
}

fn prompt_digest(prompts: &[(&str, Option<generation::Prompt>)]) -> Result<String> {
    let exact: Vec<_> = prompts
        .iter()
        .map(|(id, prompt)| {
            (
                *id,
                prompt
                    .as_ref()
                    .map(|value| (&value.system, &value.user, &value.schema)),
            )
        })
        .collect();
    let bytes = serde_json::to_vec(&(
        generation::POLICY,
        Ollama::evaluation_configuration(),
        exact,
    ))
    .map_err(|_| "could not fingerprint the case prompts")?;
    Ok(digest(&bytes))
}

async fn capture(
    path: &str,
    origin: &str,
    model: &str,
    model_digest: &str,
    destination: &str,
) -> Result<()> {
    let dataset = dataset(path)?;
    let ollama =
        Ollama::new(origin, PROVIDER_DEADLINE).map_err(|_| "invalid local model origin")?;
    if !Ollama::valid_model_pin(model, model_digest) {
        return Err("invalid local model tag or manifest digest");
    }
    let prompts = case_prompts(&dataset.value)?;
    let prompt_sha256 = prompt_digest(&prompts)?;
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|_| "could not create a new capture file")?;
    let mut attempts = Vec::with_capacity(prompts.len());
    for (case_id, prompt) in prompts {
        let result = if let Some(prompt) = prompt {
            match tokio::time::timeout(
                PROVIDER_DEADLINE,
                ollama.generate(
                    model,
                    model_digest,
                    &prompt.system,
                    &prompt.user,
                    &prompt.schema,
                ),
            )
            .await
            {
                Ok(Ok(raw)) if raw.len() <= MAX_CAPTURED_RESPONSE_BYTES => {
                    AttemptResult::Generated { raw }
                }
                Ok(Ok(_)) | Ok(Err(OllamaError::InvalidResponse)) => {
                    AttemptResult::InvalidProviderOutput {}
                }
                Ok(Err(OllamaError::Configuration)) => {
                    return Err("invalid local model tag or generation configuration");
                }
                _ => AttemptResult::ProviderUnavailable {},
            }
        } else {
            AttemptResult::NoContext {}
        };
        attempts.push(Attempt {
            case_id: case_id.to_owned(),
            result,
        });
    }
    let capture = Capture {
        schema: "grounded-capture/1".to_owned(),
        dataset_id: dataset.value.id,
        dataset_sha256: dataset.sha256,
        model: model.to_owned(),
        model_digest: model_digest.to_owned(),
        prompt_policy: generation::POLICY.to_owned(),
        prompt_sha256,
        attempts,
    };
    serde_json::to_writer_pretty(&mut file, &capture)
        .map_err(|_| "could not write the capture file")?;
    writeln!(file).map_err(|_| "could not write the capture file")
}

fn evaluate(dataset_path: &str, capture_path: &str, reviews_path: Option<&str>) -> Result<Report> {
    let dataset = dataset(dataset_path)?;
    let capture: Input<Capture> = load(capture_path, "invalid capture file")?;
    if !Ollama::valid_model_pin(&capture.value.model, &capture.value.model_digest)
        || prompt_digest(&case_prompts(&dataset.value)?)? != capture.value.prompt_sha256
    {
        return Err("capture model or prompt binding does not match the current evaluator");
    }
    let reviews: Option<Input<ReviewSet>> = reviews_path
        .map(|path| load(path, "invalid review file"))
        .transpose()?;
    generation_eval::score(
        &dataset.value,
        &dataset.sha256,
        &capture.value,
        &capture.sha256,
        reviews.as_ref().map(|reviews| &reviews.value),
    )
    .map_err(|_| "invalid capture or assessment binding")
}

#[derive(Serialize)]
struct ApprovalEvidence<'report> {
    schema: &'static str,
    provider_model: &'report str,
    provider_digest: &'report str,
    prompt_policy: &'report str,
    prompt_sha256: &'report str,
    dataset_sha256: &'report str,
    capture_sha256: &'report str,
    report_sha256: String,
    reviewer: &'report str,
}

fn approval_evidence(dataset: &str, capture: &str, reviews: &str) -> Result<()> {
    let report = evaluate(dataset, capture, Some(reviews))?;
    let reviewer = report
        .reviewer
        .as_deref()
        .ok_or("missing reviewer manifest")?;
    if !report.meets_grounding_requirements() {
        return Err("evaluation did not meet the corpus grounding requirements");
    }
    let mut scored = Vec::new();
    write_json(&mut scored, &report)?;
    write_json(
        io::stdout().lock(),
        &ApprovalEvidence {
            schema: "grounded-approval-evidence/1",
            provider_model: &report.model,
            provider_digest: &report.model_digest,
            prompt_policy: &report.prompt_policy,
            prompt_sha256: &report.prompt_sha256,
            dataset_sha256: &report.dataset_sha256,
            capture_sha256: &report.capture_sha256,
            report_sha256: digest(&scored),
            reviewer,
        },
    )
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let result = match args.as_slice() {
        [command, data, origin, model, digest, destination] if command == "run" => {
            capture(data, origin, model, digest, destination).await
        }
        [command, data, attempts] if command == "score" => evaluate(data, attempts, None)
            .and_then(|report| write_json(io::stdout().lock(), &report)),
        [command, data, attempts, reviews] if command == "score" => {
            evaluate(data, attempts, Some(reviews))
                .and_then(|report| write_json(io::stdout().lock(), &report))
        }
        [command, data, attempts, reviews] if command == "approval-evidence" => {
            approval_evidence(data, attempts, reviews)
        }
        _ => Err(
            "usage: generation-eval run DATASET ORIGIN MODEL DIGEST OUTPUT | score DATASET CAPTURE [REVIEWS] | approval-evidence DATASET CAPTURE REVIEWS",
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("generation-eval {message}");
            ExitCode::FAILURE
        }
    }
}
