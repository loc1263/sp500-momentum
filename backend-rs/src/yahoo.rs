// Cliente de Yahoo Finance (rohoo) con la política de tráfico del proyecto: ritmo de requests, reintentos ante rate limit con espera
// creciente (y su aviso TOP-NET-006) y clasificación de errores.
//
// Autor: Luis Oyanader C + Claude
// Fecha: 2026-12-18

use std::sync::Arc;
use std::time::Duration;

use rohoo::{Client, IntervalLimiter, RateLimitPolicy, RetryPolicy};

use crate::errs;

pub const RATE_LIMIT_RETRIES: u32 = 3;
pub const RATE_LIMIT_WAIT: Duration = Duration::from_secs(10);
const MIN_INTERVAL: Duration = Duration::from_millis(40);

pub async fn new(user_agent: &str) -> rohoo::Result<Client> {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay: Duration::from_millis(500),
        rate_limit: Some(RateLimitPolicy {
            max_retries: RATE_LIMIT_RETRIES,
            base_delay: RATE_LIMIT_WAIT,
            jitter: Duration::from_secs(1),
            honor_retry_after: true,
            ..Default::default()
        }),
        on_retry: Some(Arc::new(|_attempt, err, delay| {
            if err.is_rate_limit() {
                log::warn!("{}", errs::NET_RATE_RETRY.msg(format!("Yahoo limitó las solicitudes; reintento en {}s", delay.as_secs())));
            }
        })),
        ..Default::default()
    };
    let mut b = Client::builder().lazy_bootstrap().retry_policy(policy).limiter(IntervalLimiter::new(MIN_INTERVAL));
    if !user_agent.is_empty() && user_agent != "Mozilla/5.0" {
        b = b.user_agent(user_agent);
    }
    b.build().await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Other,
    Absent,
    RateLimit,
}

const EXPECTED_ABSENCE: &[&str] = &[
    "possibly delisted",
    "no price data",
    "no data found",
    "no timezone found",
    "quote not found",
    "http error 404",
    "not found",
    "sin datos",
    "data doesn't exist",
];

pub fn classify(err: &rohoo::Error) -> Kind {
    if err.is_rate_limit() {
        return Kind::RateLimit;
    }
    if err.is_not_found() {
        return Kind::Absent;
    }
    let lower = err.to_string().to_lowercase();
    if EXPECTED_ABSENCE.iter().any(|s| lower.contains(s)) {
        Kind::Absent
    } else {
        Kind::Other
    }
}
