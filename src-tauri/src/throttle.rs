use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};

pub(super) struct RateLimiter {
    bytes_per_second: f64,
    budget: Mutex<(Instant, f64)>,
}

impl RateLimiter {
    pub(super) fn new(kib_per_second: u32) -> Self {
        let rate = f64::from(kib_per_second) * 1024.0;
        Self {
            bytes_per_second: rate,
            budget: Mutex::new((Instant::now(), rate * 0.5)),
        }
    }

    pub(super) async fn wait(&self, bytes: usize, stop: &AtomicBool) -> bool {
        if self.bytes_per_second == 0.0 {
            return stop.load(Ordering::SeqCst);
        }
        let delay = {
            let mut budget = self.budget.lock().unwrap();
            let now = Instant::now();
            budget.1 = (budget.1
                + now.duration_since(budget.0).as_secs_f64() * self.bytes_per_second)
                .min(self.bytes_per_second * 0.5);
            budget.0 = now;
            budget.1 -= bytes as f64;
            Duration::from_secs_f64((-budget.1 / self.bytes_per_second).max(0.0))
        };
        let deadline = Instant::now() + delay;
        while Instant::now() < deadline {
            if stop.load(Ordering::SeqCst) {
                return true;
            }
            tokio::time::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(100)),
            )
            .await;
        }
        stop.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn limiter_delays_over_budget_bytes() {
        let limiter = RateLimiter::new(64);
        let stop = AtomicBool::new(false);
        let start = Instant::now();
        assert!(!limiter.wait(64 * 1024, &stop).await);
        assert!(start.elapsed() >= Duration::from_millis(450));
    }
}
