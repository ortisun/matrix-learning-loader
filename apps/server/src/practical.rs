use axum::http::StatusCode;
use learning_domain::practical::{
    PracticalRecord, PracticalSourceRow, PracticeNext, practical_record,
};
use sqlx::{Postgres, Row, Transaction};

type Tx<'a> = Transaction<'a, Postgres>;
type Result<T> = std::result::Result<T, StatusCode>;

pub(super) async fn record(
    tx: &mut Tx<'_>,
    attempt: &str,
    language: &str,
) -> Result<Option<(PracticalRecord, PracticeNext)>> {
    let row = sqlx::query(
        "SELECT e.attempt_id::text, to_char(e.sealed_at AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI') AS submitted,
                e.result::text, e.program_id,e.curriculum_version,e.objective_id,e.lesson_id,e.scenario_id::text,
                count(*) OVER () AS attempts
         FROM simulation.my_practical_evidence scope
         JOIN simulation.my_practical_evidence e
           USING (program_id,curriculum_version,objective_id,scenario_id,scenario_fingerprint,evaluator)
         WHERE scope.attempt_id=$1::uuid
         ORDER BY e.sealed_at DESC,e.attempt_id DESC LIMIT 1"
    ).bind(attempt).fetch_optional(&mut **tx).await.map_err(db)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let source = PracticalSourceRow {
        assessed_count: row.get("attempts"),
        latest_attempt_id: row.get("attempt_id"),
        submitted_at: row.get("submitted"),
        result: row.get("result"),
    };
    let Ok((record, unmet)) = practical_record(source) else {
        return Ok(None);
    };
    let program: &str = row.get("program_id");
    let version: &str = row.get("curriculum_version");
    let objective: &str = row.get("objective_id");
    let next = if let Some(criterion) = unmet {
        let destination = sqlx::query_as::<_, (String, String)>(
            "SELECT edition_id::text,locale FROM content.published_lesson
             WHERE program_id=$1 AND curriculum_version=$2 AND objective_id=$3
             ORDER BY (locale=$4) DESC, (lesson_id=$5) DESC, lesson_id,locale LIMIT 1",
        )
        .bind(program)
        .bind(version)
        .bind(objective)
        .bind(language)
        .bind(row.get::<&str, _>("lesson_id"))
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        destination.map_or(PracticeNext::None, |(edition, locale)| {
            PracticeNext::ReviewLesson {
                criterion: criterion.path,
                earned: criterion.earned,
                possible: criterion.possible,
                href: format!("/{locale}/lessons/{edition}"),
                locale,
            }
        })
    } else {
        let candidate = sqlx::query(
            "SELECT lab.id::text AS scenario,lab.title,l.edition_id::text,l.locale,
                    active.id::text AS active_id
             FROM content.published_lesson l JOIN simulation.lesson_lab lab USING(edition_id)
             LEFT JOIN LATERAL (
                 SELECT a.id FROM simulation.my_attempt a WHERE a.scenario_id=lab.id
                   AND (a.state='assessing' OR (a.state IN ('queued','provisioning','ready','capturing') AND a.expires_at>now()))
                 ORDER BY a.created_at DESC, a.id LIMIT 1
             ) active ON true
             WHERE l.program_id=$1 AND l.curriculum_version=$2 AND l.objective_id=$3
               AND lab.id<>$4::uuid AND NOT EXISTS (
                   SELECT FROM simulation.my_practical_evidence done WHERE done.scenario_id=lab.id
                     AND done.scenario_fingerprint=lab.scenario_fingerprint
               )
             ORDER BY (active.id IS NOT NULL) DESC,(l.locale=$5) DESC,lab.title,lab.id,l.edition_id LIMIT 1"
        ).bind(program).bind(version).bind(objective).bind(row.get::<&str,_>("scenario_id")).bind(language)
        .fetch_optional(&mut **tx).await.map_err(db)?;
        candidate.map_or(PracticeNext::None, |r| {
            match r.get::<Option<String>, _>("active_id") {
                Some(id) => PracticeNext::ResumeAttempt {
                    href: format!("/{language}/labs/{id}"),
                },
                None => PracticeNext::PracticeLab {
                    href: format!(
                        "/{}/lessons/{}/labs#lab-{}",
                        r.get::<&str, _>("locale"),
                        r.get::<&str, _>("edition_id"),
                        r.get::<&str, _>("scenario")
                    ),
                    title: r.get("title"),
                },
            }
        })
    };
    Ok(Some((record, next)))
}
fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}
