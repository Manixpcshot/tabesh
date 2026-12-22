//! Frame rate from the moments a game presented its frames.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frames {
    /// Average over the last second.
    pub fps: f32,
    /// "1% low": the rate of the slowest frames in the whole window.
    pub low: f32,
}

const SECOND: i64 = 10_000_000;

/// `presents` are timestamps in 100 ns units, oldest first. `None` until there
/// are two of them to measure between.
pub fn frame_stats(presents: &[i64]) -> Option<Frames> {
    let last = *presents.last()?;
    // The interval that straddles the one-second mark counts too, so even a
    // game below 1 FPS gets a figure.
    let start = presents
        .iter()
        .rposition(|&time| last - time >= SECOND)
        .unwrap_or(0);
    let recent = &presents[start..];
    let span = last - recent[0];
    if span <= 0 {
        return None;
    }
    let fps = (recent.len() - 1) as f32 * SECOND as f32 / span as f32;

    let mut intervals: Vec<i64> = presents.windows(2).map(|p| p[1] - p[0]).collect();
    intervals.sort_unstable();
    // The 99th percentile frame time.
    let slow = intervals[(intervals.len() - 1) * 99 / 100].max(1);
    Some(Frames {
        fps,
        low: (SECOND as f32 / slow as f32).min(fps),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_steady_rate_and_its_stutters() {
        assert_eq!(frame_stats(&[]), None);
        assert_eq!(frame_stats(&[5]), None);

        // 100 frames per second.
        let steady: Vec<i64> = (0..300).map(|i| i * 100_000).collect();
        let stats = frame_stats(&steady).unwrap();
        assert_eq!((stats.fps.round(), stats.low.round()), (100.0, 100.0));

        // The same with some 50 ms hitches long before the last second.
        let mut time = 0;
        let stutter: Vec<i64> = (0..300)
            .map(|i| {
                time += if i % 40 == 1 && i < 150 { 500_000 } else { 100_000 };
                time
            })
            .collect();
        let stats = frame_stats(&stutter).unwrap();
        assert_eq!((stats.fps.round(), stats.low.round()), (100.0, 20.0));
    }

    #[test]
    fn very_slow_games_still_get_a_figure() {
        let stats = frame_stats(&[0, 2 * SECOND]).unwrap();
        assert_eq!(stats.fps, 0.5);
    }
}
