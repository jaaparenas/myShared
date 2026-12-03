//! Per-member token bucket rate limiter (`docs/SPEC.md` §8).

use crate::limits::{RATE_BURST, RATE_PER_SEC};

#[derive(Debug)]
pub struct TokenBucket {
    tokens: f64,
    last: tokio::time::Instant,
}

impl TokenBucket {
    pub fn new() -> Self {
        Self {
            tokens: RATE_BURST,
            last: tokio::time::Instant::now(),
        }
    }

    /// Refills up to `RATE_BURST` and takes one token if available.
    pub fn try_take(&mut self) -> bool {
        let now = tokio::time::Instant::now();
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * RATE_PER_SEC).min(RATE_BURST);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

impl Default for TokenBucket {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test(start_paused = true)]
    async fn token_bucket_burst_and_refill() {
        let mut b = TokenBucket::new();
        for i in 0..20 {
            assert!(b.try_take(), "burst token {i}");
        }
        assert!(!b.try_take(), "21st token must be denied");

        tokio::time::advance(Duration::from_millis(100)).await;
        assert!(b.try_take(), "one token after 100 ms");
        assert!(!b.try_take());

        tokio::time::advance(Duration::from_secs(10)).await;
        for i in 0..20 {
            assert!(b.try_take(), "refilled token {i}");
        }
        assert!(!b.try_take(), "refill is capped at the burst size");
    }
}
