pub const SEEK_STEP_SECONDS: f64 = 10.0;

pub fn next_seek_position(progress: f64, delta_seconds: f64, duration: f64) -> f64 {
    let current = if progress.is_finite() { progress } else { 0.0 };
    let delta = if delta_seconds.is_finite() {
        delta_seconds
    } else {
        0.0
    };
    let next = current + delta;
    if duration.is_finite() && duration > 0.0 {
        next.clamp(0.0, duration)
    } else {
        next.max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_forward_and_backward() {
        assert_eq!(next_seek_position(20.0, SEEK_STEP_SECONDS, 180.0), 30.0);
        assert_eq!(next_seek_position(20.0, -SEEK_STEP_SECONDS, 180.0), 10.0);
    }

    #[test]
    fn clamps_to_track_bounds() {
        assert_eq!(next_seek_position(4.0, -SEEK_STEP_SECONDS, 180.0), 0.0);
        assert_eq!(next_seek_position(175.0, SEEK_STEP_SECONDS, 180.0), 180.0);
    }

    #[test]
    fn unknown_duration_only_clamps_zero() {
        assert_eq!(next_seek_position(4.0, -SEEK_STEP_SECONDS, 0.0), 0.0);
        assert_eq!(next_seek_position(20.0, SEEK_STEP_SECONDS, 0.0), 30.0);
    }
}
