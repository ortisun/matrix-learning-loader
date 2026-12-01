use std::{
    error::Error,
    fs::File,
    io::{Read, Write},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const MAX_DOCUMENT_BYTES: u64 = 64 * 1024;
const MAX_POLICIES: usize = 8;

fn document(path: &Path) -> Result<String> {
    if !path.metadata()?.is_file() {
        return Err("input must be a regular file".into());
    }
    let mut text = String::new();
    File::open(path)?
        .take(MAX_DOCUMENT_BYTES + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err("input exceeds 64 KiB".into());
    }
    Ok(text)
}

fn run() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let usage =
        "usage: kind-rbac-lab SCENARIO_JSON POLICY_JSON [POLICY_JSON ...] (up to eight policies)";
    let scenario_path = arguments.next().ok_or(usage)?;
    let policy_paths: Vec<_> = arguments.take(MAX_POLICIES + 1).collect();
    if policy_paths.is_empty() || policy_paths.len() > MAX_POLICIES {
        return Err(usage.into());
    }
    let scenario = document(Path::new(&scenario_path))?;
    let policies = policy_paths
        .iter()
        .map(|path| document(Path::new(path)))
        .collect::<Result<Vec<_>>>()?;
    let policy_refs = policies.iter().map(String::as_str).collect::<Vec<_>>();
    let report = kind_rbac_lab::cli_report(&scenario, &policy_refs)?;
    writeln!(std::io::stdout().lock(), "{report}")?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Kubernetes laboratory check failed: {error}");
        std::process::exit(1);
    }
}
