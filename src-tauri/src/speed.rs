use std::time::Duration;

#[derive(Default)]
pub(super) struct SpeedMeter {
    smoothed: Option<f64>,
}

impl SpeedMeter {
    pub(super) fn sample(&mut self, bytes: u64, elapsed: Duration) -> u64 {
        let seconds = elapsed.as_secs_f64();
        if seconds <= 0.0 {
            return self.smoothed.unwrap_or(0.0) as u64;
        }
        let current = bytes as f64 / seconds;
        // Roughly a two-second smoothing window, adjusted for irregular ticks.
        let alpha = (seconds / 2.0).clamp(0.05, 1.0);
        let next = match self.smoothed {
            Some(previous) => previous * (1.0 - alpha) + current * alpha,
            None => current,
        };
        self.smoothed = Some(next);
        next as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_quiet_interval_does_not_zero_displayed_speed() {
        let mut meter = SpeedMeter::default();
        assert_eq!(meter.sample(1_000_000, Duration::from_secs(1)), 1_000_000);
        let next = meter.sample(0, Duration::from_millis(500));
        assert!(next > 0 && next < 1_000_000);
    }
}
