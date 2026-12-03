//! Curated flashcard decks (ADR 0016): import a draft as an author, approve
//! the exact file as a reviewer.

use learning_domain::deck::Deck;
use sqlx::PgPool;
use std::{env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn load(path: &Path) -> Result<Deck> {
    let deck: Deck = serde_json::from_str(&fs::read_to_string(path)?)?;
    deck.validate()?;
    Ok(deck)
}

pub async fn import(path: &Path) -> Result<()> {
    let deck = load(path)?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String =
        sqlx::query_scalar("SELECT content.store_deck_draft($1,$2,$3,$4,$5,$6,$7,$8::jsonb)")
            .bind(&deck.program)
            .bind(&deck.curriculum_version)
            .bind(&deck.objective)
            .bind(&deck.deck)
            .bind(deck.revision)
            .bind(&deck.locale)
            .bind(&deck.title)
            .bind(serde_json::to_string(&deck.cards)?)
            .fetch_one(&pool)
            .await?;
    match status.as_str() {
        "created" | "replayed" => {}
        "conflict" => return Err("deck revision already contains different cards".into()),
        _ => return Err("invalid deck draft".into()),
    }
    println!(
        "Imported deck {} revision {} ({}, {} cards)",
        deck.deck,
        deck.revision,
        deck.locale,
        deck.cards.len()
    );
    Ok(())
}

pub async fn approve(path: &Path, rationale: &str) -> Result<()> {
    let deck = load(path)?;
    if rationale.trim().is_empty() {
        return Err("expected a review rationale".into());
    }
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let mut tx = pool.begin().await?;
    let matches: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM content.deck_version
          WHERE (program_id,curriculum_version,deck_id,locale,revision)=($1,$2,$3,$4,$5)
            AND objective_id=$6 AND title=$7 AND cards=$8::jsonb)",
    )
    .bind(&deck.program)
    .bind(&deck.curriculum_version)
    .bind(&deck.deck)
    .bind(&deck.locale)
    .bind(deck.revision)
    .bind(&deck.objective)
    .bind(&deck.title)
    .bind(serde_json::to_string(&deck.cards)?)
    .fetch_one(&mut *tx)
    .await?;
    if !matches {
        return Err("reviewed file does not match the imported deck draft".into());
    }
    let inserted = sqlx::query(
        "INSERT INTO content.deck_approval(program_id,curriculum_version,deck_id,locale,revision,rationale)
         VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
    )
    .bind(&deck.program)
    .bind(&deck.curriculum_version)
    .bind(&deck.deck)
    .bind(&deck.locale)
    .bind(deck.revision)
    .bind(rationale)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    println!(
        "{} deck {} revision {} ({})",
        if inserted == 1 {
            "Approved"
        } else {
            "Already approved:"
        },
        deck.deck,
        deck.revision,
        deck.locale
    );
    Ok(())
}
