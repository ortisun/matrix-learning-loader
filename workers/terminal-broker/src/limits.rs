use std::{future::Future, time::Duration};
use terminal_protocol::CloseReason;
use tokio::time::{Instant, timeout_at};

pub const AUTH_BOUND: Duration = Duration::from_secs(5);
pub const SQL_BOUND: Duration = Duration::from_millis(1500);
pub const IO_BOUND: Duration = Duration::from_secs(1);
pub const RENEW_EVERY: Duration = Duration::from_secs(2);
pub const IDLE_BOUND: Duration = Duration::from_secs(300);
pub const MAX_SOCKETS: usize = 32;
pub const RETENTION_BOUND: Duration = Duration::from_secs(30);

/// One database-backed authorization for exactly one provider operation.
/// Consuming `self` prevents an admission from being reused for another input,
/// resize, or attach call.
pub struct OperationAdmission {
    deadline: Instant,
}

impl OperationAdmission {
    pub fn new(
        sampled: Instant,
        micros: i64,
        prior_authority: Instant,
        applicable_bound: Instant,
    ) -> Result<Self, CloseReason> {
        if micros <= 0 || micros as u128 > IO_BOUND.as_micros() {
            return Err(CloseReason::AuthorizationFailed);
        }
        let deadline = authority_deadline(sampled, micros)?
            .min(prior_authority)
            .min(applicable_bound);
        if Instant::now() >= deadline {
            return Err(CloseReason::AttemptExpired);
        }
        Ok(Self { deadline })
    }

    pub async fn run<T>(
        self,
        operation: impl Future<Output = Result<T, CloseReason>>,
    ) -> Result<T, CloseReason> {
        bounded(self.deadline, IO_BOUND, operation).await
    }
}

/// Sample before pool acquisition/query execution. Never use the receiving clock
/// or an absolute wall-clock conversion to extend a PostgreSQL authority grant.
pub fn authority_deadline(sample: Instant, micros: i64) -> Result<Instant, CloseReason> {
    deadline_from_sample(sample, micros, Duration::from_secs(10))
}

pub fn retained_deadline(sample: Instant, micros: i64) -> Result<Instant, CloseReason> {
    deadline_from_sample(sample, micros, RETENTION_BOUND)
}

fn deadline_from_sample(
    sample: Instant,
    micros: i64,
    maximum: Duration,
) -> Result<Instant, CloseReason> {
    let micros = u64::try_from(micros).map_err(|_| CloseReason::AuthorizationFailed)?;
    let remaining = Duration::from_micros(micros);
    if remaining.is_zero() || remaining > maximum {
        return Err(CloseReason::AuthorizationFailed);
    }
    let deadline = sample + remaining;
    if Instant::now() >= deadline {
        return Err(CloseReason::AuthorizationFailed);
    }
    Ok(deadline)
}

/// Tokio can poll a ready inner future at its deadline. Check both sides so a
/// late successful callback never reopens input or establishes a connection.
pub async fn within<T>(
    deadline: Instant,
    operation: impl Future<Output = Result<T, CloseReason>>,
) -> Result<T, CloseReason> {
    if Instant::now() >= deadline {
        return Err(CloseReason::AttemptExpired);
    }
    let result = timeout_at(deadline, operation)
        .await
        .map_err(|_| CloseReason::AttemptExpired)?;
    if Instant::now() >= deadline {
        return Err(CloseReason::AttemptExpired);
    }
    result
}

pub async fn bounded<T>(
    authority: Instant,
    maximum: Duration,
    operation: impl Future<Output = Result<T, CloseReason>>,
) -> Result<T, CloseReason> {
    within(authority.min(Instant::now() + maximum), operation)
        .await
        .map_err(|reason| {
            if reason == CloseReason::AttemptExpired && Instant::now() < authority {
                CloseReason::ServiceFailure
            } else {
                reason
            }
        })
}

/// Integer token bucket: byte/event credits are represented in nanoseconds.
pub struct Bucket {
    capacity: u128,
    credit: u128,
    per_second: u128,
    last: Instant,
}

impl Bucket {
    pub fn new(burst: usize, per_second: usize) -> Self {
        let capacity = burst as u128 * 1_000_000_000;
        Self {
            capacity,
            credit: capacity,
            per_second: per_second as u128,
            last: Instant::now(),
        }
    }

    pub fn take(&mut self, amount: usize) -> bool {
        let now = Instant::now();
        let refill = now.duration_since(self.last).as_nanos() * self.per_second;
        self.credit = self.capacity.min(self.credit.saturating_add(refill));
        self.last = now;
        let required = amount as u128 * 1_000_000_000;
        if required > self.credit {
            return false;
        }
        self.credit -= required;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn authority_counts_query_delay_and_rejects_late_callback() {
        let sampled = Instant::now();
        tokio::time::advance(Duration::from_secs(3)).await;
        let deadline = authority_deadline(sampled, 10_000_000).unwrap();
        assert_eq!(deadline - Instant::now(), Duration::from_secs(7));
        tokio::time::advance(Duration::from_secs(7)).await;
        assert!(authority_deadline(sampled, 10_000_000).is_err());
        assert!(authority_deadline(sampled, 10_000_001).is_err());
        assert!(authority_deadline(sampled, 0).is_err());
        assert_eq!(
            within(deadline, async { Ok(()) }).await,
            Err(CloseReason::AttemptExpired)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn detached_authority_starts_at_the_local_sample_and_is_bounded() {
        let sample = Instant::now();
        tokio::time::advance(Duration::from_secs(5)).await;
        let deadline = retained_deadline(sample, 30_000_000).unwrap();
        assert_eq!(deadline - Instant::now(), Duration::from_secs(25));
        assert!(retained_deadline(sample, 30_000_001).is_err());
        tokio::time::advance(Duration::from_secs(25)).await;
        assert!(retained_deadline(sample, 30_000_000).is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn blocked_callback_is_canceled_at_authority_deadline() {
        let start = Instant::now();
        let result: Result<(), _> =
            within(start + Duration::from_secs(2), std::future::pending()).await;
        assert_eq!(result, Err(CloseReason::AttemptExpired));
        assert_eq!(Instant::now() - start, Duration::from_secs(2));
    }

    #[tokio::test(start_paused = true)]
    async fn operation_timeout_does_not_claim_the_attempt_expired() {
        let result: Result<(), _> = bounded(
            Instant::now() + Duration::from_secs(10),
            IO_BOUND,
            std::future::pending(),
        )
        .await;
        assert_eq!(result, Err(CloseReason::ServiceFailure));
    }

    #[tokio::test(start_paused = true)]
    async fn operation_admission_uses_the_shortest_authority_boundary() {
        let start = Instant::now();
        let admission = OperationAdmission::new(
            start,
            900_000,
            start + Duration::from_millis(500),
            start + Duration::from_millis(700),
        )
        .unwrap();
        let result: Result<(), _> = admission.run(std::future::pending()).await;
        assert_eq!(result, Err(CloseReason::AttemptExpired));
        assert_eq!(Instant::now() - start, Duration::from_millis(500));
    }

    #[tokio::test(start_paused = true)]
    async fn operation_admission_accepts_but_never_exceeds_the_one_second_cap() {
        let start = Instant::now();
        let admission = OperationAdmission::new(
            start,
            1_000_000,
            start + Duration::from_secs(10),
            start + Duration::from_secs(10),
        )
        .unwrap();
        let result: Result<(), _> = admission.run(std::future::pending()).await;
        assert_eq!(result, Err(CloseReason::AttemptExpired));
        assert_eq!(Instant::now() - start, IO_BOUND);
    }

    #[test]
    fn operation_admission_rejects_a_database_horizon_over_one_second() {
        let start = Instant::now();
        assert!(
            OperationAdmission::new(
                start,
                1_000_001,
                start + Duration::from_secs(10),
                start + Duration::from_secs(10),
            )
            .is_err()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn input_burst_and_sustained_rate_are_independent() {
        let mut bucket = Bucket::new(32 * 1024, 16 * 1024);
        assert!(bucket.take(32 * 1024));
        assert!(!bucket.take(1));
        tokio::time::advance(Duration::from_millis(500)).await;
        assert!(bucket.take(8 * 1024));
        assert!(!bucket.take(1));
        tokio::time::advance(Duration::from_secs(60)).await;
        assert!(!bucket.take(32 * 1024 + 1));
        assert!(bucket.take(32 * 1024));
    }
}
