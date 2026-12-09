use chrono::{DateTime, TimeDelta, Utc};
use std::time::Duration;

pub(super) const OBSERVATION_INTERVAL: Duration = Duration::from_secs(2);

/// An independent monitor keeps observing while the worker awaits long model calls.
/// A scheduling gap is treated conservatively; this is not OS sleep detection.
pub(super) struct TaskWakeGuard {
    last_observed: DateTime<Utc>,
    stable_after: DateTime<Utc>,
}

impl TaskWakeGuard {
    pub(super) fn new(now: DateTime<Utc>) -> Self {
        Self {
            last_observed: now,
            stable_after: now,
        }
    }

    pub(super) fn observe(&mut self, now: DateTime<Utc>) -> bool {
        let gap = now - self.last_observed;
        self.last_observed = now;
        if gap < TimeDelta::zero() || gap > TimeDelta::seconds(15) {
            self.stable_after = now + TimeDelta::seconds(30);
            tracing::warn!(
                unobserved_seconds = gap.num_seconds(),
                "检测到后台调度中断，连续稳定运行三十秒后再领取研究任务"
            );
        }
        now >= self.stable_after
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
    }

    #[test]
    fn test_normal_background_ticks_allow_claiming_without_startup_delay() {
        let mut guard = TaskWakeGuard::new(at(0));
        assert!(guard.observe(at(0)));
        for seconds in (2..=600).step_by(2) {
            assert!(guard.observe(at(seconds)));
        }
    }

    #[test]
    fn test_sleep_gap_waits_for_thirty_seconds_of_continuous_observation() {
        let mut guard = TaskWakeGuard::new(at(0));
        assert!(guard.observe(at(2)));
        assert!(!guard.observe(at(602)));
        for seconds in (604..632).step_by(2) {
            assert!(!guard.observe(at(seconds)));
        }
        assert!(guard.observe(at(632)));
    }

    #[test]
    fn test_repeated_short_maintenance_wakes_never_spend_another_attempt() {
        let mut guard = TaskWakeGuard::new(at(0));
        for wake in [600, 635, 670, 705] {
            for seconds in (wake..=wake + 8).step_by(2) {
                assert!(!guard.observe(at(seconds)));
            }
        }
        for seconds in (715..735).step_by(2) {
            assert!(!guard.observe(at(seconds)));
        }
        assert!(guard.observe(at(735)));
    }

    #[test]
    fn test_long_model_call_with_background_ticks_does_not_look_like_sleep() {
        let mut guard = TaskWakeGuard::new(at(0));
        for seconds in (2..=3600).step_by(2) {
            assert!(guard.observe(at(seconds)));
        }
        assert!(guard.observe(at(3601)));
    }

    #[test]
    fn test_a_second_sleep_resets_the_awake_grace_period() {
        let mut guard = TaskWakeGuard::new(at(0));
        assert!(!guard.observe(at(100)));
        assert!(!guard.observe(at(110)));
        assert!(!guard.observe(at(140)));
        assert!(!guard.observe(at(150)));
        assert!(!guard.observe(at(160)));
        assert!(guard.observe(at(170)));
    }

    #[test]
    fn test_backward_wall_clock_change_also_requires_a_stable_window() {
        let mut guard = TaskWakeGuard::new(at(100));
        assert!(!guard.observe(at(50)));
        assert!(!guard.observe(at(60)));
        assert!(!guard.observe(at(70)));
        assert!(guard.observe(at(80)));
    }
}
