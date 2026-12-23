//! Movements: a value that goes to its end, fast then slow. A new end in the
//! middle of the way changes its course without a jump.

use colony_ui::effects_enabled;
use iced::time::{Duration, Instant};

/// The part of the way to go for a frame that comes `past` after the last one,
/// when 95 % of it takes `lasts`. The whole way when the user wants no motion.
pub fn part(past: Duration, lasts: Duration) -> f32 {
    if !effects_enabled() {
        return 1.0;
    }
    // The first frame after a rest does not count the time of the rest.
    let past = past.min(Duration::from_millis(34));
    1.0 - (-3.0 * past.as_secs_f32() / lasts.as_secs_f32()).exp()
}

/// Moves `value` by a part of its way to `end`. `false` once it is there, or
/// closer than `close`.
pub fn step(value: &mut f32, end: f32, part: f32, close: f32) -> bool {
    *value += (end - *value) * part;
    if (end - *value).abs() <= close {
        *value = end;
        false
    } else {
        true
    }
}

/// The time between two frames.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock(Option<Instant>);

impl Clock {
    pub fn tick(&mut self, now: Instant) -> Duration {
        let last = self.0.replace(now);
        last.map_or(Duration::ZERO, |last| now.saturating_duration_since(last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;

    #[test]
    fn a_value_arrives_in_time_and_at_once_without_motion() {
        with_globals(|| {
            let frame = Duration::from_millis(16);
            let lasts = Duration::from_millis(160);
            let (mut value, mut frames) = (0.0, 1);
            while step(&mut value, 100.0, part(frame, lasts), 0.5) {
                frames += 1;
            }
            assert_eq!(value, 100.0);
            assert!((12..24).contains(&frames), "{frames} frames");

            colony_ui::set_reduced_motion(true);
            let mut value = 0.0;
            assert!(!step(&mut value, 100.0, part(Duration::ZERO, lasts), 0.5));
            assert_eq!(value, 100.0);
        });
    }
}
