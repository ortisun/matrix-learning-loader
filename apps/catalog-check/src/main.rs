mod blueprint;
mod deck;
mod essay;
mod lesson;
mod practice;
mod prerequisites;
mod scenario_package;
use learning_domain::authoring::Inventory;
use std::{env, error::Error, fs};

/// The `*.json` files of a package directory, in name order.
fn json_files(directory: &std::path::Path) -> Result<Vec<std::path::PathBuf>, Box<dyn Error>> {
    let mut files = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect::<Vec<_>>();
    files.sort();
    if files.is_empty() {
        return Err("expected JSON files in the directory".into());
    }
    Ok(files)
}

async fn import_inventory(matrix: &Inventory, document: &str) -> Result<(), Box<dyn Error>> {
    let pool = sqlx::PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let mut tx = pool.begin().await?;
    // Preserve the original document, including source metadata outside Inventory.
    let status =
        sqlx::query_scalar::<_, String>("SELECT curriculum.store_inventory($1,$2,$3::jsonb)")
            .bind(&matrix.program)
            .bind(&matrix.version)
            .bind(document)
            .fetch_one(&mut *tx)
            .await?;
    match status.as_str() {
        "created" | "replayed" => {}
        "conflict" => {
            return Err("this curriculum version already contains a different inventory".into());
        }
        "invalid" => return Err("invalid curriculum inventory".into()),
        _ => return Err("unexpected curriculum storage status".into()),
    }
    tx.commit().await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let first = args
        .next()
        .ok_or("usage: catalog-check [--import] <coverage.json>")?;
    if first == "--scenario-adopt" {
        let program = args.next().ok_or("expected a public program UUID")?;
        let curriculum = args.next().ok_or("expected a curriculum version")?;
        let scenario = args.next().ok_or("expected a legacy scenario UUID")?;
        let ttl = args
            .next()
            .ok_or("expected a scenario time limit in seconds")?;
        let document = args.next().ok_or("expected the exact scenario document")?;
        if args.next().is_some() {
            return Err("unexpected legacy scenario adoption arguments".into());
        }
        return scenario_package::adopt(
            program.to_str().ok_or("invalid public program UUID")?,
            curriculum.to_str().ok_or("invalid curriculum version")?,
            scenario.to_str().ok_or("invalid legacy scenario UUID")?,
            ttl.to_str().ok_or("invalid scenario time limit")?.parse()?,
            document.as_ref(),
        )
        .await;
    }
    if first == "--scenario-package" {
        let program = args.next().ok_or("expected a public program UUID")?;
        let manifest = args.next().ok_or("expected a scenario package manifest")?;
        if args.next().is_some() {
            return Err("unexpected scenario package arguments".into());
        }
        return scenario_package::import(
            program.to_str().ok_or("invalid public program UUID")?,
            manifest.as_ref(),
        )
        .await;
    }
    if first == "--blueprint" {
        let draft = args.next().ok_or("expected a blueprint draft file")?;
        if args.next().is_some() {
            return Err("unexpected blueprint draft arguments".into());
        }
        return blueprint::import(draft.as_ref()).await;
    }
    if first == "--prerequisite-draft" {
        let program = args.next().ok_or("expected a public program UUID")?;
        let draft = args.next().ok_or("expected a prerequisite draft file")?;
        if args.next().is_some() {
            return Err("unexpected prerequisite draft arguments".into());
        }
        return prerequisites::author(
            program.to_str().ok_or("invalid public program UUID")?,
            draft.as_ref(),
        )
        .await;
    }
    if first == "--review-prerequisites" {
        let program = args.next().ok_or("expected a public program UUID")?;
        let version = args.next().ok_or("expected a curriculum version")?;
        let revision = args.next().ok_or("expected a prerequisite revision")?;
        if args.next().is_some() {
            return Err("unexpected prerequisite review arguments".into());
        }
        return prerequisites::review(
            program.to_str().ok_or("invalid public program UUID")?,
            version.to_str().ok_or("invalid curriculum version")?,
            revision
                .to_str()
                .ok_or("invalid prerequisite revision")?
                .parse()?,
        )
        .await;
    }
    if first == "--approve-prerequisites" {
        let program = args.next().ok_or("expected a public program UUID")?;
        let version = args.next().ok_or("expected a curriculum version")?;
        let revision = args.next().ok_or("expected a prerequisite revision")?;
        let digest = args.next().ok_or("expected a prerequisite digest")?;
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("unexpected prerequisite approval arguments".into());
        }
        return prerequisites::approve(
            program.to_str().ok_or("invalid public program UUID")?,
            version.to_str().ok_or("invalid curriculum version")?,
            revision
                .to_str()
                .ok_or("invalid prerequisite revision")?
                .parse()?,
            digest.to_str().ok_or("invalid prerequisite digest")?,
            rationale.to_str().ok_or("invalid review rationale")?,
        )
        .await;
    }
    if first == "--deck" {
        let path = args.next().ok_or("expected a deck file")?;
        if args.next().is_some() {
            return Err("expected one deck file".into());
        }
        return deck::import(path.as_ref()).await;
    }
    if first == "--approve-deck" {
        let path = args.next().ok_or("expected a reviewed deck file")?;
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("unexpected approval arguments".into());
        }
        return deck::approve(
            path.as_ref(),
            rationale.to_str().ok_or("invalid rationale")?,
        )
        .await;
    }
    if first == "--essay" {
        let path = args.next().ok_or("expected an essay file")?;
        if args.next().is_some() {
            return Err("expected one essay file".into());
        }
        return essay::import(path.as_ref()).await;
    }
    if first == "--approve-essay" {
        let path = args.next().ok_or("expected a reviewed essay file")?;
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("unexpected approval arguments".into());
        }
        return essay::approve(
            path.as_ref(),
            rationale.to_str().ok_or("invalid rationale")?,
        )
        .await;
    }
    if first == "--lesson-dir" {
        let directory = args.next().ok_or("expected a lesson directory")?;
        if args.next().is_some() {
            return Err("expected one lesson directory".into());
        }
        return lesson::import_dir(directory.as_ref()).await;
    }
    if first == "--approve-lessons" {
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("expected edition UUIDs on stdin".into());
        }
        let editions = std::io::stdin()
            .lines()
            .collect::<std::io::Result<Vec<_>>>()?;
        return lesson::approve(
            editions.iter().map(String::as_str),
            rationale.to_str().ok_or("invalid rationale")?,
        )
        .await;
    }
    if first == "--practice-dir" {
        let directory = args.next().ok_or("expected a question directory")?;
        if args.next().is_some() {
            return Err("expected one question directory".into());
        }
        return practice::import_dir(directory.as_ref()).await;
    }
    if first == "--lesson-questions" {
        let package = args.next().ok_or("expected a package directory")?;
        if args.next().is_some() {
            return Err("expected one package directory".into());
        }
        return practice::link_lessons(package.as_ref()).await;
    }
    if first == "--lesson-order" {
        let package = args.next().ok_or("expected a package directory")?;
        if args.next().is_some() {
            return Err("expected one package directory".into());
        }
        return practice::order_lessons(package.as_ref()).await;
    }
    if first == "--retired-lessons" {
        let package = args.next().ok_or("expected a package directory")?;
        if args.next().is_some() {
            return Err("expected one package directory".into());
        }
        return practice::retire_lessons(package.as_ref()).await;
    }
    if first == "--lesson-labs" {
        let package = args.next().ok_or("expected a package directory")?;
        if args.next().is_some() {
            return Err("expected one package directory".into());
        }
        return practice::link_labs(package.as_ref()).await;
    }
    if first == "--approve-practice-dir" {
        let directory = args
            .next()
            .ok_or("expected a reviewed question directory")?;
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("unexpected approval arguments".into());
        }
        return practice::approve_dir(
            directory.as_ref(),
            rationale.to_str().ok_or("invalid rationale")?,
        )
        .await;
    }
    if first == "--approve-practice" {
        let draft = args.next().ok_or("expected a reviewed practice document")?;
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("unexpected approval arguments".into());
        }
        return practice::approve(
            draft.as_ref(),
            rationale.to_str().ok_or("invalid rationale")?,
        )
        .await;
    }
    if first == "--approve" {
        let edition = args.next().ok_or("expected an edition UUID")?;
        let rationale = args.next().ok_or("expected a review rationale")?;
        if args.next().is_some() {
            return Err("unexpected approval arguments".into());
        }
        let edition = edition.to_str().ok_or("invalid edition")?;
        lesson::approve([edition], rationale.to_str().ok_or("invalid rationale")?).await?;
        println!("Recorded approval for edition {edition}");
        return Ok(());
    }
    let import = first == "--import";
    let lesson = first == "--lesson";
    let practice = first == "--practice";
    let path = if import || lesson || practice {
        args.next().ok_or("expected inventory path")?
    } else {
        first
    };
    if args.next().is_some() {
        return Err("expected one inventory path".into());
    }
    if practice {
        return practice::import(path.as_ref()).await;
    }
    if lesson {
        return lesson::import(path.as_ref()).await;
    }
    let document = fs::read_to_string(path)?;
    let matrix: Inventory = serde_json::from_str(&document)?;
    let count = matrix.inventory()?;
    if import {
        import_inventory(&matrix, &document).await?;
    }
    println!(
        "{} {}: {} domains, {} mapped objectives",
        matrix.program,
        matrix.version,
        matrix.domains.len(),
        count
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const MATRIX: &str = include_str!("../../../content/programs/cncf/cks/coverage.json");

    #[test]
    fn initial_inventory_has_expected_objective_count() {
        let matrix: Inventory = serde_json::from_str(MATRIX).unwrap();
        assert_eq!(matrix.inventory().unwrap(), 26);
    }

    #[test]
    fn duplicate_objective_is_rejected_across_domains() {
        let mut matrix: Inventory = serde_json::from_str(MATRIX).unwrap();
        matrix.domains[1].objectives[0].id = matrix.domains[0].objectives[0].id.clone();
        assert!(matrix.inventory().is_err());
    }

    #[test]
    fn inventory_rejects_nul_before_postgres() {
        let mut matrix: Inventory = serde_json::from_str(MATRIX).unwrap();
        matrix.domains[0].objectives[0].competency.push('\0');
        assert!(matrix.inventory().is_err());
    }
}
