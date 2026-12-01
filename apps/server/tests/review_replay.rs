//! Run by the disposable database harness after two synthetic review occasions.
use fsrs::{FSRS, MemoryState};
use sqlx::{PgPool, Row};

#[tokio::test]
#[ignore = "requires the authenticated two-review fixture created by infrastructure/web/verify.sh"]
async fn reproduce_reviews_from_their_recorded_parameters() {
    let db = PgPool::connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SELECT set_config('learning.tenant',tenant_id::text,true),set_config('learning.user',user_id::text,true) FROM identity.resolve_session($1)")
        .bind(std::env::var("TEST_SESSION").unwrap()).fetch_one(&mut *tx).await.unwrap();
    let events=sqlx::query("SELECT r.*,due_at=reviewed_at+interval '24 hours'*interval_days AS correct_due FROM memory.review r JOIN memory.card c ON c.id=r.card_id WHERE c.edition_id IS NOT NULL AND c.target=0.93::real ORDER BY sequence")
        .fetch_all(&mut *tx).await.unwrap();
    assert_eq!(events.len(), 2);
    let mut prior: Option<MemoryState> = None;
    for (index, event) in events.iter().enumerate() {
        let elapsed = event.get::<i32, _>("elapsed_days");
        assert_eq!(elapsed, [0, 30][index]);
        assert_eq!(event.get::<String, _>("scheduler"), "fsrs-rs/7.0.0");
        let model = FSRS::new(&event.get::<Vec<f32>, _>("parameters")).unwrap();
        let states = model
            .next_states(prior, event.get("target"), elapsed as u32)
            .unwrap();
        let observed = event.get::<i16, _>("rating");
        assert_eq!(observed, [3, 1][index]);
        let replay = if observed == 1 {
            states.again
        } else {
            states.good
        };
        assert_eq!(event.get::<f32, _>("stability"), replay.memory.stability);
        assert_eq!(event.get::<f32, _>("difficulty"), replay.memory.difficulty);
        assert_eq!(
            event.get::<f32, _>("stability_fast"),
            replay.memory.stability_fast
        );
        assert_eq!(
            event.get::<i32, _>("interval_days"),
            replay.interval.round().max(1.) as i32
        );
        assert!(event.get::<bool, _>("correct_due"));
        assert_eq!(
            event.get::<Option<f32>, _>("predicted_recall"),
            prior.map(|s| model.current_retrievability(s, elapsed as f32))
        );
        prior = Some(replay.memory);
    }
}
