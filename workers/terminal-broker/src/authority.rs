use crate::limits::{
    OperationAdmission, SQL_BOUND, authority_deadline, bounded, retained_deadline,
};
use sha2::{Digest, Sha256};
use sqlx::{
    ConnectOptions, PgPool, Row,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{str::FromStr, time::Duration};
use terminal_local::Origin;
use terminal_protocol::{CloseReason, Ticket};
use tokio::time::Instant;
use uuid::Uuid;

#[derive(Clone)]
pub struct Authority {
    pool: PgPool,
    pub host: Uuid,
    origin: Origin,
}

#[derive(Clone)]
pub struct Grant {
    pub attempt: Uuid,
    pub container: String,
    pub connection: Uuid,
    pub expires_at: String,
    pub deadline: Instant,
    pub runtime_generation: Uuid,
    pub session_scope: String,
    ticket_hash: [u8; 32],
}

impl Authority {
    #[cfg(test)]
    pub fn disconnected_fixture() -> Self {
        Self {
            pool: PgPoolOptions::new()
                .connect_lazy("postgresql://unused:unused@127.0.0.1:1/unused")
                .unwrap(),
            host: Uuid::new_v4(),
            origin: Origin::parse("https://study.example.test", false).unwrap(),
        }
    }

    pub async fn connect(url: &str, host: Uuid, origin: Origin) -> Result<Self, &'static str> {
        let options = PgConnectOptions::from_str(url)
            .map_err(|_| "invalid broker database configuration")?
            .application_name("terminal-broker")
            .options([("statement_timeout", "1200ms"), ("lock_timeout", "1000ms")])
            .disable_statement_logging();
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .min_connections(0)
            .acquire_timeout(SQL_BOUND)
            .idle_timeout(Some(Duration::from_secs(60)))
            .connect_with(options)
            .await
            .map_err(|_| "broker database unavailable")?;
        Ok(Self { pool, host, origin })
    }

    pub async fn consume(
        &self,
        ticket: &Ticket,
        auth_deadline: Instant,
    ) -> Result<Grant, CloseReason> {
        let sampled = Instant::now();
        let connection = Uuid::new_v4();
        let ticket_hash: [u8; 32] = Sha256::digest(ticket.as_str().as_bytes()).into();
        let row = bounded(auth_deadline, SQL_BOUND, async {
            sqlx::query(
                "SELECT attempt_id::text, generation::text, container_id,
                        floor(extract(epoch FROM (lease_expires_at-authority_time))*1000000)::bigint AS micros,
                        to_char(attempt_expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS expires_at
                 FROM simulation.consume_terminal_ticket($1,$2,$3::uuid,$4::uuid)",
            )
            .bind(&ticket_hash[..])
            .bind(self.origin.as_str())
            .bind(self.host.to_string())
            .bind(connection.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| CloseReason::ServiceFailure)?
            .ok_or(CloseReason::AuthorizationFailed)
        }).await?;
        let attempt = parse_uuid(row.try_get("attempt_id"))?;
        let runtime_generation = parse_uuid(row.try_get("generation"))?;
        let container: String = row
            .try_get("container_id")
            .map_err(|_| CloseReason::ServiceFailure)?;
        if !lowercase_digest(&container) {
            return Err(CloseReason::ServiceFailure);
        }
        let micros = row
            .try_get("micros")
            .map_err(|_| CloseReason::ServiceFailure)?;
        let deadline = authority_deadline(sampled, micros)?;
        let (session_scope, _) = self
            .read_retention(
                &ticket_hash,
                attempt,
                runtime_generation,
                auth_deadline.min(deadline),
            )
            .await?;
        Ok(Grant {
            attempt,
            container,
            connection,
            expires_at: row
                .try_get("expires_at")
                .map_err(|_| CloseReason::ServiceFailure)?,
            deadline,
            runtime_generation,
            session_scope,
            ticket_hash,
        })
    }

    pub async fn retention_deadline(&self, grant: &Grant) -> Result<Instant, CloseReason> {
        let (scope, deadline) = self
            .read_retention(
                &grant.ticket_hash,
                grant.attempt,
                grant.runtime_generation,
                Instant::now() + SQL_BOUND,
            )
            .await?;
        if scope != grant.session_scope {
            return Err(CloseReason::AuthorizationFailed);
        }
        Ok(deadline)
    }

    async fn read_retention(
        &self,
        ticket_hash: &[u8; 32],
        attempt: Uuid,
        generation: Uuid,
        outer_deadline: Instant,
    ) -> Result<(String, Instant), CloseReason> {
        let sampled = Instant::now();
        let (scope, micros): (String, i64) = bounded(outer_deadline, SQL_BOUND, async {
            sqlx::query_as(
                "SELECT session_scope,
                        floor(extract(epoch FROM (retention_expires_at-authority_time))*1000000)::bigint
                 FROM simulation.read_terminal_retention($1,$2::uuid,$3::uuid,$4::uuid)",
            )
            .bind(&ticket_hash[..])
            .bind(attempt.to_string())
            .bind(generation.to_string())
            .bind(self.host.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| CloseReason::ServiceFailure)?
            .ok_or(CloseReason::AuthorizationFailed)
        })
        .await?;
        if !lowercase_digest(&scope) {
            return Err(CloseReason::ServiceFailure);
        }
        Ok((scope, retained_deadline(sampled, micros)?))
    }

    pub async fn release(&self, grant: &Grant) -> Result<(), CloseReason> {
        let released: bool = bounded(Instant::now() + SQL_BOUND, SQL_BOUND, async {
            sqlx::query_scalar(
                "SELECT simulation.release_terminal_lease($1::uuid,$2::uuid,$3::uuid)",
            )
            .bind(grant.attempt.to_string())
            .bind(grant.connection.to_string())
            .bind(self.host.to_string())
            .fetch_one(&self.pool)
            .await
            .map_err(|_| CloseReason::ServiceFailure)
        })
        .await?;
        if released {
            Ok(())
        } else {
            Err(CloseReason::AuthorizationFailed)
        }
    }

    pub async fn renew(
        &self,
        grant: &Grant,
        outer_deadline: Instant,
    ) -> Result<Instant, CloseReason> {
        let sampled = Instant::now();
        let micros: i64 = bounded(outer_deadline.min(grant.deadline), SQL_BOUND, async {
            sqlx::query_scalar(
                "SELECT floor(extract(epoch FROM (lease_expires_at-authority_time))*1000000)::bigint
                 FROM simulation.renew_terminal_lease($1::uuid,$2::uuid,$3::uuid)",
            )
            .bind(grant.attempt.to_string())
            .bind(grant.connection.to_string())
            .bind(self.host.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| CloseReason::ServiceFailure)?
            .ok_or(CloseReason::AuthorizationFailed)
        })
        .await?;
        authority_deadline(sampled, micros)
    }

    pub async fn admit(
        &self,
        grant: &Grant,
        applicable_bound: Instant,
    ) -> Result<OperationAdmission, CloseReason> {
        let sampled = Instant::now();
        // The PostgreSQL executor drains fetch_optional through ReadyForQuery.
        // Start provider I/O only after the implicit transaction commits.
        let micros: i64 = bounded(applicable_bound.min(grant.deadline), SQL_BOUND, async {
            sqlx::query_scalar(
                "SELECT floor(extract(epoch FROM (io_expires_at-authority_time))*1000000)::bigint
                     FROM simulation.admit_terminal_io($1::uuid,$2::uuid,$3::uuid)",
            )
            .bind(grant.attempt.to_string())
            .bind(grant.connection.to_string())
            .bind(self.host.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| CloseReason::ServiceFailure)?
            .ok_or(CloseReason::AuthorizationFailed)
        })
        .await?;
        OperationAdmission::new(sampled, micros, grant.deadline, applicable_bound)
    }
}

fn parse_uuid(value: Result<String, sqlx::Error>) -> Result<Uuid, CloseReason> {
    value
        .ok()
        .and_then(|value| Uuid::parse_str(&value).ok())
        .filter(|id| !id.is_nil())
        .ok_or(CloseReason::ServiceFailure)
}

fn lowercase_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
