use std::time::Duration;

const MAX_ATTEMPT: u8 = 5;

#[derive(Default)]
pub(super) struct SaveRetry {
    attempt: u8,
}

impl SaveRetry {
    pub(super) fn next_delay(&mut self) -> Duration {
        let delay = retry_delay(self.attempt);
        self.attempt = self.attempt.saturating_add(1).min(MAX_ATTEMPT);
        delay
    }

    pub(super) fn reset(&mut self) {
        self.attempt = 0;
    }
}

fn retry_delay(attempt: u8) -> Duration {
    Duration::from_secs(match attempt.min(MAX_ATTEMPT) {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        4 => 16,
        _ => 30,
    })
}

#[cfg(test)]
mod tests {
    use super::SaveRetry;
    use std::time::Duration;

    #[test]
    fn retry_delay_grows_and_is_capped() {
        let mut retry = SaveRetry::default();
        for seconds in [1, 2, 4, 8, 16, 30, 30] {
            assert_eq!(retry.next_delay(), Duration::from_secs(seconds));
        }
    }

    #[test]
    fn retry_delay_resets_after_success() {
        let mut retry = SaveRetry::default();
        assert_eq!(retry.next_delay(), Duration::from_secs(1));
        assert_eq!(retry.next_delay(), Duration::from_secs(2));

        retry.reset();

        assert_eq!(retry.next_delay(), Duration::from_secs(1));
    }
}
