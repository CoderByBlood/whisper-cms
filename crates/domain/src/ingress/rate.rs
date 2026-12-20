//! How often one visitor may ask (specs/019-ingress-controller research R4).

use std::time::Duration;

use crate::configuration::InvalidValue;

/// The most requests a minute, and at once, that a limit may allow.
pub const MAX_REQUESTS: u32 = 1_000_000;

/// How often one visitor may ask: so many requests a minute, and so many at once after a rest.
///
/// Only one instant is kept for each visitor: when their allowance will be full again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RateLimit {
    requests_per_minute: u32,
    burst: u32,
}

impl Default for RateLimit {
    /// 1,200 requests a minute, and 600 at once.
    fn default() -> Self {
        Self {
            requests_per_minute: 1_200,
            burst: 600,
        }
    }
}

/// `value` as a number of requests.
fn requests(value: i64) -> Result<u32, InvalidValue> {
    u32::try_from(value)
        .ok()
        .filter(|value| (1..=MAX_REQUESTS).contains(value))
        .ok_or(InvalidValue::OutOfRange {
            min: 1,
            max: u64::from(MAX_REQUESTS),
        })
}

impl RateLimit {
    /// A limit of `requests_per_minute`, and of `burst` at once: half of the first, rounded up,
    /// when `None`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::OutOfRange`] for a number outside 1–1,000,000.
    pub fn new(requests_per_minute: i64, burst: Option<i64>) -> Result<Self, InvalidValue> {
        requests(requests_per_minute).and_then(|requests_per_minute| {
            burst
                .map_or(Ok(requests_per_minute.div_ceil(2)), requests)
                .map(|burst| Self {
                    requests_per_minute,
                    burst,
                })
        })
    }

    /// The requests allowed a minute.
    #[must_use]
    pub const fn requests_per_minute(&self) -> u32 {
        self.requests_per_minute
    }

    /// The requests allowed at once.
    #[must_use]
    pub const fn burst(&self) -> u32 {
        self.burst
    }

    /// Asks for a request at `now` from a visitor whose allowance is full again at `full_at`, both
    /// since any one moment; a visitor who has not asked has a full allowance from the start. Gives
    /// when it will be full again after this request.
    ///
    /// In any span, no more than the burst and what the rate gives for that span are admitted, and
    /// whoever asks no more often than the rate always is.
    ///
    /// ```
    /// # use std::time::Duration;
    /// # use domain::ingress::RateLimit;
    /// let limit = RateLimit::new(60, Some(1))?;
    /// let now = Duration::from_secs(100);
    /// let full_at = limit.admit(Duration::ZERO, now).unwrap();
    /// assert_eq!(limit.admit(full_at, now), Err(Duration::from_secs(1)));
    /// assert!(limit.admit(full_at, now + Duration::from_secs(1)).is_ok());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// How long to wait, when the allowance is used up. `full_at` still holds then: a refused
    /// request uses nothing.
    pub fn admit(&self, full_at: Duration, now: Duration) -> Result<Duration, Duration> {
        // Rounded up to whole nanoseconds, so the rate is never exceeded.
        let interval =
            Duration::from_nanos(60_000_000_000_u64.div_ceil(self.requests_per_minute.into()));
        let latest = now.saturating_add(interval.saturating_mul(self.burst.saturating_sub(1)));
        if full_at <= latest {
            Ok(full_at.max(now).saturating_add(interval))
        } else {
            Err(full_at.saturating_sub(latest))
        }
    }
}
