const MIN_RESUME_SECONDS: f64 = 3.0;
const END_MARGIN_SECONDS: f64 = 10.0;

pub fn resume_offset_seconds(progress: f64, duration: Option<f64>) -> f64 {
    if !progress.is_finite() || progress <= MIN_RESUME_SECONDS {
        return 0.0;
    }
    if let Some(duration) = duration {
        if duration.is_finite() && duration > 0.0 && duration - progress < END_MARGIN_SECONDS {
            return 0.0;
        }
    }
    progress
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_short_progress() {
        assert_eq!(resume_offset_seconds(2.0, Some(180.0)), 0.0);
    }

    #[test]
    fn keeps_mid_track() {
        assert_eq!(resume_offset_seconds(40.0, Some(180.0)), 40.0);
    }

    #[test]
    fn skips_near_end() {
        assert_eq!(resume_offset_seconds(175.0, Some(180.0)), 0.0);
    }
}
